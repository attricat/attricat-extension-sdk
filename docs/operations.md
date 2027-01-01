# Operations and connectors

Long-running, checkpointed extension operations for imports, exports, and file transfers, with schedules and blueprint connector jobs.

An **operation** is long-running server work, such as exporting 200,000 products to CSV or importing a supplier feed. Operations run in batches in the background, save a checkpoint after each batch, and survive restarts.

## Declare an operation

```json
"server": {
  "operations": [{
    "id": "export",
    "handler": "export",
    "request_schema": {
      "type": "object",
      "properties": { "profile": { "type": "object" } },
      "required": ["profile"]
    }
  }]
}
```

The component implements `prepare`, `start`, `process-batch`, `checkpoint`, `finish`, and `cancel`. Each call receives an `operation-request` with the run ID, the operation's `handler` as `operation-id`, the configuration snapshot, the validated input, the last checkpoint, and a **batch key**. The configuration, input, and checkpoint are JSON strings.

Attricat runs one batch at a time:

1. On the first batch, it calls `prepare`, then `start`. If the worker stops before the first batch completes, they are called again, so keep them free of side effects you cannot repeat.
2. It calls `process-batch`. Do a bounded amount of work and return `{checkpoint, progress, done}`. `checkpoint` and `progress` must be JSON objects; the checkpoint is at most 64 KiB, so store cursors and counters in it, not data.
3. It saves the checkpoint and calls `checkpoint` with it.
4. When `done` is true, it calls `finish`. Otherwise the next batch gets the saved checkpoint and a new batch key.

The checkpoint starts as `{}`. When someone cancels a running operation, the next batch calls `cancel` instead of `process-batch`, and the run ends.

## Defer and fail batches (1.1)

A component built for the `outcome-extension` [world](server.md#host-api-version) exports `deferrable-operations` instead of `operations`. Its `process-batch` returns `result<batch-outcome, failure>`.

`batch-outcome` adds `resume-after-ms` to the 1.0 result. Attricat saves the checkpoint, releases the run, and queues it again after the delay (at most 24 hours) instead of at once. Use it to wait for a destination to process a feed, to poll a long-running job, or to back off after throttling. The run list shows `resume_at` while the run waits.

`failure` is one of:

- `rejected { code, message, record-id?, connection? }`: when it names a record and the extension has `exports.mappings`, the record's export status becomes `rejected` and the batch runs again a second later. The mapping now reads as settled, so the component moves past the record and the rest of the run continues. Each newly rejected record is progress, so a batch may reject any number of records; repeating a rejection, or rejecting a record another worker holds, counts like a retry delay, at most 100 times in a row. A record another worker holds is replayed once that worker's lease ends. A rejection that cannot be recorded, for example for an unknown connection or a record outside the run, and any other rejection make the run a dead letter with code `rejected`, without retries.
- `retry { message, after-ms? }`: the batch runs again with the same batch key after the delay. With `after-ms` it waits without spending the run's failure budget, up to 100 times in a row before a batch completes; past that, and without `after-ms`, each retry counts against the budget.
- `fault(message)`: the run fails and the installation is quarantined.

Traps, fuel or memory exhaustion, timeouts, and invalid batch results are faults too. An error returned by `prepare`, `start`, `checkpoint`, `finish`, or `cancel` fails the run without quarantining the installation.

A run whose release is disabled, quarantined, or loses a grant during a batch pauses instead of failing.

## How runs are durable

- A run is created once per workspace, release, operation, and idempotency key. Starting it again with the same key returns the same run.
- A run is pinned to the release it started on and never switches to new code. Disabling, quarantining, or revoking a grant pauses it until that release is authorized again; upgrading cancels it.
- After each batch, the checkpoint is saved. The batch key changes only once the checkpoint is saved.
- If a worker crashes before the checkpoint, the batch runs again with the **same batch key**. If your component writes to the catalog or an external system, make those writes idempotent on the batch key.
- Cancelling a queued run ends it immediately. Cancelling a running one asks the component to stop at the next batch.
- A run that keeps failing becomes a dead letter, and records it leased but did not settle become `retrying` with an error. An operator can replay it; the replayed run starts with a fresh failure budget and 100 new deferrals.

## Start, watch, and download

```sh
acli extension operation start acme.export --operation-id export \
  --input '{"profile":{"version":1}}' --idempotency-key export-2026-03-01
acli extension operation list
acli extension operation get <run-id>
acli extension operation artifacts <run-id>
acli extension operation download <run-id> <artifact-id> --output products.csv
acli extension operation cancel <run-id>
acli extension operation replay <run-id>
```

`--input-file-id` attaches a ready workspace file as the operation's input. The component opens it as `open-input("source")`; it never sees file IDs or storage keys.

Run lists never include inputs, configuration, or checkpoints. Values in configuration and diagnostics whose names suggest secrets, credentials, passwords, tokens, keys, or authorization are replaced with `[redacted]`. This includes `progress`, whatever the value is: a field called `unique_key` reaches your dialog as `[redacted]`, so name it something else. A failure's text is kept, and shown to the person who started the run and to operators, with every value of the extension's secrets replaced with `[redacted]`. Still, write failure messages for people and never put credentials in them.

## Outputs

With `artifacts.write`, a component builds output files in pieces:

- `artifacts.append-output(name, media-type, batch-key, bytes)` adds 1 to 65,536 bytes for the current batch. Repeating the same bytes for the same batch key is ignored; different bytes are rejected.
- `artifacts.finalize-output(name)` assembles the pieces into one checksummed file.

Limits are 1 GiB per output, 2 GiB per run, and 8 GiB per workspace. Outputs can be downloaded once the run completes and are kept for 30 days.

## Interactive operations

Add `interactive` to an operation to let signed-in users start it for a record or a selection, from the [action dialog](client.md#action-dialog) one of your actions opens, or directly from an [operation action](client.md#actions) with fixed input:

```json
{"id": "generate", "handler": "generate", "request_schema": {"type": "object"}, "interactive": {"version": 1, "max_selection": 50}}
```

It needs `client.operations.start`. Build the component against a [world](server.md#host-api-version) that exports `operations` or `deferrable-operations`; its `selection` interface works inside an interactive run.

When a run starts, Attricat checks that the user can read every selected record and freezes the user, release, input, context, and the ordered selection. Then:

- `selection.describe()` returns the count, blueprint revision, and context.
- `selection.page(cursor, limit)` returns 1 to 10 members with their saved values resolved in the run's context, the stored values of reusable attributes attached to them (`reusable_values`, with each value's `context_id`), your own annotations, and `read_at`. Members the user can no longer read come back as `unavailable`, deleted ones as `deleted`.
- `attricat-data.read` reads what the selection links to, as far as the user can still read it:
  - `record` returns a selected record, a record whose relationship points at one (such as an order's lines), or a record reached from those through at most three relationship values (such as a line's product's unit). When more than 10,000 relationship values point at the selection, only the selected records can be read this way.
  - `incoming` lists the records linking to a selected record, without the ones the user cannot read.
  - `blueprint` and `context` look up codes.

  Other reads, and the connector `attricat` calls, are refused.
- `attricat-data.batch` accepts `update`, `relationships`, and `annotate` intents for selected records only, checked against the user's current permissions.
- If the user leaves the workspace, the run stops with a safe reason rather than continuing with the extension's own grants.

Capture what you need from each record once and keep it in the checkpoint, so a retried batch renders the same bytes. Report progress as `{"completed": n, "total": n, "outcome": {"succeeded": n, "failed": n, "skipped": n}}`; Attricat shows these counts separately from the run status, so a run can complete with some records failed. To say why, add `"results": [{"record_id": "...", "outcome": "failed", "message": "..."}]` (`outcome` is `succeeded`, `failed` or `skipped`; `record_id` and `message` are optional). The run page lists the failed records with their messages, the notification of a run that completed with failed records is a warning that quotes the first message, and the run appears under **Manage → Extensions → Failures**. Keep `results` within the progress size limit; the counts can cover more records than it lists.

Users see their runs under **Profile → Extension runs**. Only the user who started a run and people with `extensions.manage` can see it. The user who started it can always cancel it, but can open it and download its results only while they can still read every selected record. People with `extensions.manage` can open, cancel, and download any run.

## Blueprint operations

An import starts from a blueprint, not from records. Set `scope` to `blueprint` to let a toolbar action start the operation for one blueprint revision:

```json
{"id": "import", "handler": "import", "request_schema": {"type": "object"}, "interactive": {"version": 1, "scope": "blueprint"}}
```

Starting one needs a workspace-wide `records.write` grant, because the run can create records. The run has no selection, and is limited to less than a person filling in the same values:

- `attricat-data.batch` accepts only `create` and `upsert` intents for the run's blueprint revision, without system tags or metadata, checked against the initiator's current permissions. Other intents make the call fail.
- Record reads are refused. `attricat.schema` works for the run's own revision, so you can map codes to attribute IDs.
- `selection.describe()` returns `scope: "blueprint"`, a `count` of 0, the blueprint revision and `context_id`, and `default_context_id` for when the action was started in the default context. Name a context on each value you write.

### Importing many records

Since host API 1.9 a blueprint run can import the `blueprint-records` interface, which does what a file import needs in bulk. It needs `attricat.read` (`describe`, `resolve`) and `attricat.write` (`write`), and acts as the person who started the run.

- `describe()` returns the revision's writable attributes with their names in every workspace language, `value_type`, `contextual`, `choices` and, for relationships, how targets can be named (`matches`); the workspace's `contexts`, the default first; and the blueprint's `unique_keys`.
- `resolve({attribute_code, match, texts})` finds the records that up to 500 texts name in a relationship attribute, by `label` or by the target's unique `key`. It answers `{matches: [{text, record_ids}]}`: none, one or several per text. Resolve each distinct text once; a label lookup reads every target's label and is refused past 50,000 targets.
- `write({batch_key, dry_run, update_key?, rows: [{key, values, links}]})` creates or updates 1 to 50 records, with at most 1,000 values and 1 MiB of JSON, in one transaction. A value is `{attribute_code, context_code?, value}` and a link `{attribute_code, context_code?, record_ids}`. With `update_key`, the code of a unique key, a row whose key matches a record updates it.

`write` answers a list with one outcome per row, in order: `key`, `status` (`applied`, `already_applied`, `validated` or `rejected`), `effect` (`create` or `update`), `record_id`, and an `error` with `code`, `message` and `details`. A rejected row is undone alone. Your dialog can show the errors in the viewer's language with [`errors.describe`](client.md#the-attricat-api).

Send the current batch key with each `write`, and give each row a `key` that is unique within the batch: a batch that runs again gets `already_applied` for rows already written. A dry run writes nothing, so it can't see rows of other calls. Check for values repeated within the file yourself.

## Search operations

An export starts from what the person searched for. Set `scope` to `search` (host API 1.9) to run on everything the Explorer's search finds, up to 50,000 records, or on a selection of any size:

```json
{"id": "export", "handler": "export", "request_schema": {"type": "object"}, "interactive": {"version": 1, "scope": "search"}}
```

Only `explorer_action` and `explorer_bulk_action` actions start one: directly with `invoke.operation`, or from their dialog with `operations.start({ …, search: true })`. Attricat runs the search and freezes the list of records. The run can only read:

- `blueprint-records.describe()` answers as in a blueprint run, plus `record_count` and `used_contexts`, the contexts that hold their own values, by attribute.
- `blueprint-records.page({cursor, limit})` returns up to 200 records in the search's order: each context's own `values`, with a number's `exact` text, and `links` with the linked records' `names`, named the way `resolve` finds them. `skipped` counts the page's records that were deleted, can no longer be read or are too large. Follow `next_cursor` until it is null.

A batch may append up to 64 chunks of 64 KiB to an output since host API 1.9: the first under the batch key, the next ones under the batch key with `/1` to `/63` added.

## File input

Add `accepts` to an operation [action](client.md#actions) to make Attricat ask for a file when the user chooses it:

```json
{ "id": "import-csv", "version": 1, "kind": "action", "outlet": "explorer_action", "view": "table", "title": "Import CSV…",
  "accepts": ["text/csv"], "invoke": { "operation": { "id": "import", "input": {} } } }
```

It needs `client.files.upload` and `artifacts.read`, and the person needs `records.write`. Attricat uploads the file and starts the run. To ask for more than a file first, such as a column mapping, use a dialog that [asks for the file](client.md#asking-for-a-file). Your component opens it with `artifacts.open-input("source")`, and `describe-input` gives its size, media type, and checksum. Parse it in batches and keep your position in the checkpoint. `artifacts.read` goes forward from the start, up to 64 KiB at a time; since host API 1.9 `read-range` reads up to 4 MiB from any offset, so a batch can continue where the last one stopped.

Attricat decides the media type from the file itself, and refuses a file `accepts` doesn't list. It recognizes PNG, JPEG, GIF, WebP, PDF, DOCX, XLSX, and PPTX by their contents. Text is named by its file extension: `text/csv`, `text/tab-separated-values`, `application/json`, `application/xml`, or `text/plain` for any other. Text must be valid UTF-8. The usual upload size limit applies.

A file can only be used by the person who uploaded it, for your extension, within an hour of uploading it. Attricat deletes it some time after the run ends, so copy what you need to keep. It isn't shown anywhere in Attricat and isn't searchable.

## Record annotations

With `attricat.annotations.write`, add `annotate` intents to a batch to store facts on a record in your own namespace: tags `<extension-id>:<tag>` and the object at `system_metadata[<extension-id>]`. Intents identify the record by `record_id`.

```json
{"kind": "annotate", "intent_key": "doc-<run>-<record>", "record_id": "…",
 "add_tags": ["document-generated"], "set_metadata": {"last_document": {"template_version": 2}},
 "remove_tags": [], "remove_metadata": [], "expected_revision": null}
```

You name local tags and keys only; Attricat adds the namespace. A patch has 1 to 32 operations. Setting a key replaces its value (`null` is allowed). `expected_revision` rejects the write if the namespace changed since you read it; a retried intent key is reported as `already_applied` first. Other writers, including users editing the record, cannot change your namespace, and your writes do not change the record's `updated_at`.

If records already have data under your extension ID, an operator must adopt the namespace before your first write. Do not store signed URLs or secrets in annotations, and do not treat a tag as proof that a file is still downloadable: outputs expire.

## File transfers

With `network.request` and a host permission that sets `max_transfer_bytes`, a component can move large files over HTTPS without passing bytes through JSON:

- `transfer.fetch-input` downloads one byte range, up to 16 MiB, into an input artifact. Follow-up ranges require an ETag so the source cannot change between ranges.
- `transfer.deliver-output` streams a finished output with `PUT`, or with `POST` if the host permission declares `idempotent_delivery: true`. Each delivery carries a stable `Idempotency-Key` header.

A delivery attempt is recorded before any network traffic. After a timeout or crash the result is `uncertain` and it is never resent automatically. `acli extension operation deliveries <run-id>` shows the delivery history.

Host API 1.1 adds versions that fit marketplace and cloud storage uploads:

- `transfer.fetch-input-v2` and `transfer.deliver-output-v2` take the v1 fields plus `headers` (headers you control, such as the exact `Content-Type` a presigned URL was signed for) and `connection` (adds the [connection's](exports.md#connections) token). They accept query strings, such as presigned S3 or GCS URLs, when the rule sets `allow_query`. When a fetch with a `connection` gets a 401, the token is discarded and the call answers `{"outcome": "failed", "status": 401}`, so you can retry with a fresh token. A `deliver-output-v2` whose connection or TLS handshake fails answers `{"outcome": "unreachable"}`: nothing was sent, and the same delivery key may be sent again.
- A v2 delivery sends `Idempotency-Key` only when you pass `idempotency_key`. A `PUT` to a presigned URL is idempotent by itself. A `POST` still needs `idempotent_delivery: true` on its rule.
- `multipart: {"fields": [{"name", "value"}], "file_field", "filename"?}` sends a `multipart/form-data` form with the artifact as its file part, for form-style staged uploads.
- A v2 delivery can upload a completed input artifact of the run as well as an output.
- `transfer.open-record-file({"record_id", "file_id", "variant"?})` copies a file a live record references, up to 16 MiB, into an input artifact of the run and returns its artifact ID, so you can upload it directly. `variant` picks an image variant instead of the original. Records that share a file get the same artifact. It needs `attricat.read`, `attricat.files.read`, and `artifacts.read`. Connector runs can only open files of the records they export and of the live records those link to (the related records `page-v2` expands), and interactive runs only of their selection.

To keep a document on a record, attach an artifact of the run to one of the record's file attributes with `api.call("files.attach.v1", …)`:

```json
{ "record_id": "…", "attribute_code": "invoice_pdf", "context_id": null, "artifact_id": "…", "filename": "FV 1/11/2026.pdf" }
```

`artifact_id` names either kind of artifact, up to 16 MiB:

- a completed input artifact, such as an invoice PDF fetched with `transfer.fetch-input` or a document a render service returned to `transfer.exchange-v1`;
- an output the run produced, such as a datasheet or an offer it rendered: pass the ID `artifacts.finalize-output(name)` returns. The output must be finalized first. Attaching an output needs no network permission.

Input and output IDs never collide, so the request does not say which kind it is. Only artifacts of the current run can be attached. The attached file is a copy with its own storage: it stays on the record after the run's output expires.

A `/` or `\` in the name becomes `_`, so this file is stored as `FV 1_11_2026.pdf`. It returns `{"file": {id, filename, mime_type, byte_size, sha256, status}, "replayed": false}`. The file's type comes from its contents and must be one the attribute accepts; a one-file attribute's file is replaced, and a many-file attribute gets one more. When the attribute already holds a file with the same contents and name, the call returns that file with `"replayed": true` and writes nothing, so a retried batch attaches it once. It works only during an operation run and needs `attricat.write` and `artifacts.read`. A selection run attaches only to its selected records, as the user who started it, who needs `records.write`; connector and blueprint runs cannot attach files; other runs write as the extension.

### Exchanges and published inputs (1.7)

Many services answer a request with the result itself: a render service answers with the PDF. `transfer.exchange-v1` sends a completed artifact of the run and keeps the response:

```json
{ "host_permission_id": "render", "url": "https://render.internal/v1/render", "method": "POST",
  "artifact_id": "…", "exchange_key": "datasheet-3",
  "secret_headers": [{ "secret": "render-token", "header": "authorization", "prefix": "Bearer " }] }
```

It takes the `deliver-output-v2` fields (`headers`, `idempotency_key`, `multipart`, `connection`) with `exchange_key` in place of `delivery_key`, and needs `network.request` and `artifacts.read`. A `POST` needs `idempotent_delivery: true` on the rule. Every exchange sends `Idempotency-Key`: yours, or `<run_id>:<exchange_key>`.

The response body, whatever its status, is streamed into an input artifact of the run, up to the rule's `max_transfer_bytes`. The call answers `{"outcome": "response", "status", "headers", "artifact_id", "length", "replayed"}`; `headers` are `content-type`, `etag`, `retry-after` and the rule's `response_headers`, and `artifact_id` is `null` for an empty body. Like a delivery, the exchange is recorded before any traffic and never resent automatically:

- `{"outcome": "uncertain"}`: the connection broke or timed out, also after the response began, or the service redirected. The request may have been applied.
- `{"outcome": "uncertain", "reason": "response_too_large", "status"}`: the body was larger than `max_transfer_bytes` and nothing was kept.
- `{"outcome": "unreachable"}`: nothing was sent; the same key may be sent again. `rate_limited`, `connection_unavailable` and a connection's `{"outcome": "failed", "status": 401}` work as for v2 transfers.

Calling again with the same `exchange_key` and the same request returns the recorded result with `"replayed": true` and sends nothing, so a replayed batch never renders twice. The same key with a different request is an error.

`artifacts.publish-input(artifact_id, name)` makes such an input (an exchange's or fetch's response, an opened record file) the run output `name` without reading it through the component, and returns the output's artifact ID. It needs `artifacts.read` and `artifacts.write`, counts against the output and run size limits like any output, and returns the same output when called again with the same input and name. To keep the result on a record as well, pass the input's ID to `files.attach.v1`.

Every request a transfer makes counts against its rule's [request budget](manifest.md#request-budgets).

## Attricat access in operations

Operations can call `attricat-data.read` and `attricat-data.batch` (the same JSON as `attricat.read.v1` and `attricat.command.v1`), plus connector-shaped `schema`, `page`, and `upsert-batch` calls. Pages hold up to 100 records and batches up to 100 intents. Batches must carry the current batch key, and each intent key is recorded, so a replayed batch returns `already_applied` instead of writing twice.

A run reads one record with the `record` read operation, which returns what `api.read` does, so it can compare a record with an external system and write only the fields that changed. The `blueprint` and `context` operations find a blueprint's current revision and a context by code. See [Read and write the catalog](server.md#read-and-write-the-catalog).

Page cursors resolve values as of the first page, using value history, and expire after 30 days. This is not a database snapshot: records created, deleted, or migrated during a long export can still change which records appear. Freeze the source if you need an exact export.

In a connector run, `attricat-data.batch` also accepts annotation-only batches on records of the job's blueprint, so an exporter can [annotate](#record-annotations) records with external IDs or sync state where checks and the Explorer can see them. Export runs still cannot write values.

Export runs read records with the 1.1 `attricat.page-v2` and `attricat.withdrawn` calls instead. See [Export connectors](exports.md#read-records-to-export).

## Schedules

```sh
acli extension schedule create acme.export --operation-id export \
  --input '{"profile":{"version":1}}' --interval-seconds 86400
acli extension schedule update <schedule-id> --enabled false --interval-seconds 86400
```

A schedule runs an operation every 60 seconds to 30 days. Missed intervals and overlapping runs are skipped. A schedule pauses while its release is disabled, quarantined, or missing a grant. An upgrade moves it to the new release, unless its operation, input or configuration no longer fits; it then stays paused until you recreate it.

## Blueprint connector jobs

A connector job ties an operation to a blueprint. It is declared in the blueprint's YAML, so it is versioned and reviewed with the data model:

```yaml
connector_jobs:
  - code: csv_export
    direction: export
    extension_id: attricat-connector-csv
    operation_id: export
    interval_seconds: 3600
    input:
      profile:
        version: 1
        columns:
          - {header: SKU, attribute: sku, kind: string}
          - {header: Title, attribute: title, kind: string}

  - code: csv_import
    direction: import
    extension_id: attricat-connector-csv
    operation_id: import
    context: default
    input:
      profile:
        version: 1
        business_key: sku
        columns:
          - {header: SKU, attribute: sku, kind: string}
```

- Jobs are validated against the enabled extension when the blueprint revision is published. An invalid job blocks publication.
- An **export** job creates one run per enabled [publication channel](https://docs.attricat.com/guides/publishing/), or only for the channel it names as `context`. Each run reads values in that channel's context and includes only records published to it.
- An **import** job creates one run that writes to its `context`.
- A later revision matches jobs by `code`. A job left out of the new revision is disabled; its history stays.
- Set `enabled: false` to pause a job.
- An export job can name the `connection` it pushes to. Without one, it uses the extension's default destination.
- For the CSV connector, Attricat fills the profile's blueprint ID, revision, and context in for each run, so the YAML only needs the columns (and `business_key` for imports).

Run a job by hand:

```sh
acli extension connector-job list <blueprint-id>
acli extension connector-job run <job-id> --idempotency-key manual-2026-03-01
```

Managing connector jobs needs `extensions.manage`.

Export jobs can also run when records change, push to a named connection, and be resynced. See [Export connectors](exports.md).
