# Native UI

Build tabs, panels, dialogs, settings and attribute editors from Attricat UI kit components, with your logic in an isolated Worker.

Native UI is the middle tier of [the three ways to draw UI](build.md#three-ways-to-draw-ui). Your code runs in an isolated Worker and composes components from the **Attricat UI kit**. Attricat checks what you render and draws it with its own components, so it looks and behaves like the rest of the app: it follows the theme and language, uses the same keyboard behavior and focus handling, and keeps working when Attricat's design changes.

Use native UI for record tabs, panels, action dialogs, attribute settings and attribute editors. Use [Frame UI](client.md) for full pages and tools the UI kit cannot build, such as a canvas or a custom editor.

## Get started

Scaffold an extension with the CLI:

```sh
acli extension new inventory --id acme.inventory --name "Inventory"
cd inventory
pnpm install
pnpm test
pnpm package
```

It creates a manifest with one `client_native` artifact, a blueprint panel and an attribute editor, a Vite configuration, a component for each contribution, and a test. Add `--with-server` for a [server component](server.md) too. The SDK packages come from its [GitHub releases](https://github.com/attricat/attricat-extension-sdk/releases), not from npm, and the project already points at them. Side-load the archive from `dist/` through **Manage → Extensions → Upload archive**, grant its permissions and enable it.

### The manifest

Declare one `client_native` artifact and point contributions at it:

```json
"artifacts": [
  { "id": "ui", "kind": "client_native", "path": "dist/ui.js", "ui_kit": "^1.0" }
],
"ui": [
  { "id": "stock", "version": 1, "kind": "tab", "artifact": "ui", "outlet": "record_tab", "view": "detail", "title": "Stock" }
]
```

`ui_kit` is the range of UI kit versions your bundle works with. Everything else about a contribution — its kind, outlet, title, translations, `when` and the capability its outlet needs — is the same as for Frame UI. Native UI is available at `record_tab`, `blueprint_attribute_configuration`, `blueprint_detail_panel`, `blueprint_panel`, `data_health_card`, `export_mapping`, `action_dialog`, `attribute_editor` and `extension_configuration`. All native contributions of a release share one Worker. See the [manifest reference](manifest.md#artifacts).

### Components

Register one Preact component per native contribution, under the contribution's `id`:

```tsx
import { register, useAttricat, useOutletContext } from '@attricat/extension';
import { Button, Stack, Table, Text } from '@attricat/ui-kit';
import { useEffect, useState } from 'preact/hooks';

type RecordContext = { record_id: string };
type Row = { id: string; cells: { warehouse: string; quantity: number } };

const Stock = () => {
  const { record_id } = useOutletContext<RecordContext>();
  const attricat = useAttricat();
  const [rows, setRows] = useState<Row[]>([]);
  const load = () =>
    attricat.command({ command_id: 'stock', payload: { record_id } }).then((answer) => setRows(answer.rows));
  useEffect(() => void load(), [record_id]);
  return (
    <Stack gap="sm">
      <Text tone="muted">Stock by warehouse</Text>
      <Table
        columns={[
          { key: 'warehouse', label: 'Warehouse', sortable: true },
          { key: 'quantity', label: 'Quantity', align: 'end', sortable: true },
        ]}
        label="Stock"
        rows={rows}
      />
      <Button icon="refresh" onPress={load}>Refresh</Button>
    </Stack>
  );
};

register('stock', Stock);
```

The hooks give each mounted contribution what it needs:

| Hook | Returns |
| --- | --- |
| `useOutletContext<T>()` | The outlet's context, for example the record or blueprint revision. It updates in place when the context changes. |
| `useLocale()` | The viewer's language, such as `en` or `pl`. Localize your own text with it. |
| `useFormatLocale()` | The locale whose conventions format numbers for the viewer, such as `pl-PL`: their number format preference, otherwise their language. Pass it to `Intl.NumberFormat`; keep values you send to Attricat plain. |
| `useTimeZone()` | The IANA zone Attricat shows instants in for the viewer, such as `Europe/Warsaw`. Pass it as `timeZone` to `Intl.DateTimeFormat`. |
| `useDeployment()` | `{ web_url }`: the origin people open Attricat at, for links and QR codes, or `null` when the deployment hasn't set it. See [`attricat.deployment`](client.md#the-attricat-api). Host API 1.8. |
| `useTheme()` | `{ color_mode: 'light' \| 'dark' }`. You rarely need it: Attricat already draws your components in the current mode. |
| `useConfiguration()` | The installation's saved configuration, when the extension has `configuration.read`. |
| `useCapabilities()` | The capabilities granted to the extension. |
| `useAttricat()` | The same calls as the [Frame UI `attricat` API](client.md#the-attricat-api): `request`, `command`, `storage`, `operations`, `navigate`, `notify`, `refresh` and `dialog.close`, each checked against your grants. |
| `useUiKitVersion()` | The UI kit version Attricat negotiated. |
| `useEditor()` | In an attribute editor: the field's value, attribute, props, required and read-only state, errors, `recordId` (`null` while a new record is being entered), `contextId`, and `propose(value)`. |
| `useConfigurationEditor()` | In a configuration editor: the draft configuration, the manifest's schema, read-only state, errors, and `propose(configuration)`. |

When the context, language or color mode changes, Attricat sends the new values to your mounted component instead of starting it again, so its state survives.

### Build, test and develop

The SDK's Vite preset builds one self-contained Worker bundle, enforces the 1 MiB size budget and records the UI kit version it was built against beside the bundle:

```ts
import { defineConfig } from 'vite';
import { attricatExtension } from '@attricat/extension/vite';

export default defineConfig(attricatExtension({ entry: 'src/main.tsx' }));
```

`attricat-pack` packs `manifest.json`, the bundle and its build record into the archive Attricat installs. See [the preset](#the-vite-preset) and [the packer](#the-packer) for their options.

Test a contribution with Vitest and the SDK's harness, which runs your component the way Attricat would and lets you check what it draws and which calls it makes:

```ts
import { renderContribution } from '@attricat/extension/testing';
import { Stock } from './Stock';

const view = await renderContribution(Stock, {
  context: { record_id: '…' },
  broker: { command: async () => ({ rows: [] }) },
});
```

See [the test harness](#the-test-harness) for everything `view` offers.

While you develop against a local Attricat started with `ATTRICAT_DEVTOOLS=true`, `acli extension dev acme.inventory --build "pnpm build" --watch src` rebuilds on every change and swaps your Worker in the running server, without uploading a new release or granting permissions again. Open pages pick up the new build within 15 seconds.

## The UI kit

The [UI kit reference](ui-kit.md) lists every component with its props, events and limits. In short:

- **Layout:** `Stack`, `Grid`, `Divider`.
- **Text:** `Text`, `Heading`, `Badge`, `Link`.
- **Actions:** `Button`, `IconButton`.
- **Inputs:** `TextField`, `NumberField`, `Select`, `Checkbox`, `Switch`.
- **Data:** `Table`, `EmptyState`.

Styling is not free-form. Spacing, size, tone and emphasis are fixed choices that Attricat maps to its design, status tones are `info`, `success`, `warning` and `error`, and icons are Attricat's [host icons](ui-kit.md#host-icons). Inputs need a `label`, and icon buttons need one too: Attricat uses it as the accessible name. Large content is data, not children: pass a table's `rows`, a select's `options` and a text field's `suggestions`, and Attricat sorts, pages and lists them.

## Attribute editors

An attribute editor replaces the default input of a blueprint field. Declare it in the manifest (see [Attribute editors](manifest.md#attribute-editors)), and a blueprint names it on a field of its `detail` view.

Attricat keeps the field's label, help text, errors and saving. Your editor only proposes values:

```tsx
import { register, useEditor } from '@attricat/extension';
import { TextField } from '@attricat/ui-kit';

const FormulaEditor = () => {
  const editor = useEditor();
  return (
    <TextField
      hideLabel
      label={editor.attribute.name}
      monospace
      onChange={({ value }) => editor.propose(value)}
      value={typeof editor.value === 'string' ? editor.value : ''}
    />
  );
};

register('formula', FormulaEditor);
```

An input that sets `hideLabel` draws the field's label on its outline, at the size of the other fields, so the editor looks like any field on the page.

Attricat checks each proposal against the attribute's type and constraints and saves it like any other field, with the person's own permissions: when they leave the field or press Enter. Escape restores the saved value. While your extension is disabled, lacks the grant, fails or is still starting, the field shows its default control, so a blueprint never depends on your extension being available. Editors are used only on the record page; Explorer tables keep using [table cells](manifest.md#table-cells).

## Configuration editors

A configuration editor is a form for your extension's configuration, on the **Configuration** tab of its management page. Without one, people edit the configuration as JSON. Declare it as a native `panel` at `extension_configuration` (see [Configuration editors](manifest.md#configuration-editors)); a release may have one, and only when it declares `configuration`.

Attricat keeps the **Save configuration** button and a **Form / JSON** switch beside your form. Both views edit one draft: your form receives it and proposes the whole next configuration.

```tsx
import { register, useConfigurationEditor } from '@attricat/extension';
import { Stack, TextField } from '@attricat/ui-kit';

type Settings = { region?: string };

const SettingsForm = () => {
  const editor = useConfigurationEditor<Settings>();
  return (
    <Stack>
      <TextField
        disabled={editor.readOnly}
        error={editor.errors[0]}
        label="Region"
        onChange={({ value }) => editor.propose({ ...editor.configuration, region: value || undefined })}
        value={editor.configuration.region ?? ''}
      />
    </Stack>
  );
};

register('settings', SettingsForm);
```

Spread the draft into every proposal, so that settings your form doesn't show, which someone may have added as JSON, are kept. Attricat checks the draft against your schema when the person saves; `errors` then holds why a save was refused.

Your form is shown whatever the installation's state, including before the extension is enabled or granted and while its configuration is invalid, because that is when people configure it. It therefore runs in a Worker of its own with no capabilities: `useAttricat()` calls, storage and commands are all refused, and `useConfiguration()` is empty. If it fails to start or render, the tab shows the JSON editor instead.

## SDK reference

The details of `@attricat/extension` and `@attricat/ui-kit` that the sections above leave out. Install them as described in the [SDK README](../README.md#install).

### Components and events

```tsx
import { useState } from 'preact/hooks';
import { Button, EmptyState, Stack, Text, TextField } from '@attricat/ui-kit';
import { register, useAttricat, useLocale, useOutletContext, type RecordTabContext } from '@attricat/extension';

export const Summary = () => {
  const { record_id } = useOutletContext<RecordTabContext>();
  const locale = useLocale();
  const attricat = useAttricat();
  const [note, setNote] = useState<string>();

  if (note === undefined)
    return (
      <EmptyState
        title={locale === 'pl' ? 'Brak notatki' : 'No note yet'}
        action={
          <Button
            onPress={async () => {
              // A server command of this extension; its answer is yours to define.
              const { note } = await attricat.command<{ note: string }>({
                command_id: 'load-note',
                payload: { record_id },
              });
              setNote(note);
            }}
          >
            Load
          </Button>
        }
      />
    );
  return (
    <Stack gap="sm">
      <Text tone="muted">{`Record ${record_id}`}</Text>
      <TextField
        label="Note"
        value={note}
        onChange={({ value }) => setNote(value)}
        onSubmit={({ value }) =>
          attricat.command({ command_id: 'save-note', payload: { record_id, note: value } })
        }
      />
    </Stack>
  );
};

register('summary', Summary);
```

- **`register(id, Component)`** at module top level, once per native contribution in the manifest. The SDK announces the registered IDs to Attricat after the module has run; later registrations are ignored.
- **Events**: `onX` props receive Attricat's payload, not a DOM event: `onPress()`, `onChange({ value })` or `onChange({ checked })`, `onSubmit({ value })`, `onRowPress({ id })`.
- **Slots**: pass the slotted element as a prop (`<EmptyState action={<Button …/>} />`) or as a child with `slot="action"`. Only UI kit elements are drawn: plain HTML tags, unknown props and text outside text elements (`Text`, `Heading`, `Button`, `Badge`, `Link`) are dropped.
- **Methods**: elements that declare `focus` expose it on their ref (`ref.current?.focus()`).
- **Errors**: an error while rendering one contribution stops only that contribution.

### Hook types

- `useOutletContext<T>()` has a type for each outlet: `RecordTabContext`, `BlueprintRevisionContext`, `ActionContext`, `AttributeEditorContext` and `ConfigurationEditorContext`.
- `useConfiguration<T>()`, `useConfigurationEditor<T>()` and `useEditor<Props>()` take the shape of your configuration or of the editor's declared `props`.
- Every `useAttricat()` call that Attricat refuses rejects with an `Error`.
- `useEditor()` returns `{ value, attribute, props, required, readOnly, errors, recordId, contextId, propose(value) }`. `propose` sends `{ value }`.
- `useConfigurationEditor()` returns `{ configuration, schema, readOnly, errors, propose(configuration) }`. `propose` sends `configuration.propose` with `{ configuration }`.

### The Vite preset

`attricatExtension({ entry, outFile = 'dist/ui.js', budgetBytes = 1048576, uiKitVersion?, minify = true })`, from `@attricat/extension/vite`, returns a full Vite config that builds **one self-contained classic script** (IIFE). Attricat starts it as a classic Worker from a `blob:` URL, so there is no ES module syntax, no code splitting and nothing loaded at run time. The preset:

- aliases `react` and `react-dom` to `preact/compat` and deduplicates Preact;
- fails the build when the script exceeds `budgetBytes` (Attricat accepts at most 1 MiB) or imports stylesheets or assets;
- writes `<outFile>.build.json` with the version of the installed `@attricat/ui-kit`, such as `{"ui_kit":"1.0.0"}`. Attricat requires this file beside every `client_native` artifact.

A minimal bundle (Preact, Remote DOM, the runtime and the UI kit) is about 88 kB minified.

### The test harness

```tsx
import { expect, it } from 'vitest';
import { renderContribution } from '@attricat/extension/testing';
import { Summary } from './Summary';

it('saves the note', async () => {
  const view = await renderContribution(Summary, {
    context: { context_version: 1, record_id: 'r1' },
    broker: { command: ({ command_id }: { command_id: string }) => (command_id === 'load-note' ? { note: 'hello' } : null) },
  });
  await view.fire(view.getByText('Load'), 'press');
  expect(view.getByLabel('Note').props.value).toBe('hello');
  await view.fire(view.getByLabel('Note'), 'submit', { value: 'new' });
  expect(view.calls.at(-1)).toEqual({
    method: 'command',
    payload: { command_id: 'save-note', payload: { record_id: 'r1', note: 'new' } },
  });
  expect(view.warnings()).toEqual([]);
});
```

`renderContribution(Component, { context, configuration, capabilities, locale, formatLocale, timeZone, deployment, theme, uiKit, broker })` renders in-process the way the Worker runtime does, and collects the tree Attricat would receive. It returns:

- `root`, `getByText` / `queryAllByText`, `getByElement` / `queryAllByElement`, `getByLabel` and `text(node)`, to find what was drawn;
- `fire(element, event, payload)`, to act as the person;
- `calls` (broker calls), `proposals()` (editor values), `configurationProposals()` (configuration editor proposals) and `methodCalls`;
- `update(init)`, `unmount()`, `settle()` and `debug()`;
- `warnings()`, listing what Attricat would drop or not draw.

`broker` is either a function `(method, payload) => answer` or a map from method to an answer or a function. A method missing from the map is refused. Prop values are not checked against their JSON Schema; Attricat does that. Run these tests in Vitest's `node` environment, which the preset's config sets.

### The packer

`attricat-pack [--root <dir>] [--out-dir <dir>]` reads `manifest.json` and writes `dist/<attricat.id>-<version>.tar.zst`. The archive holds the manifest, `README.md`, the icons and `assets/` when present, every declared artifact path, and each `client_native` artifact's `.build.json`. The packer refuses a missing artifact or build record, and a native artifact over 1 MiB. Add it to your scripts as `"package": "attricat-pack"`, not as `pack`, which is pnpm's own command. `pack({ root, outDir })` from `@attricat/extension/pack` does the same from code.

## Limits

- **No DOM, no CSS.** Your components render UI kit elements only. There is no `document`, no HTML element, no stylesheet, SVG or canvas; anything else you render is dropped.
- **Events are asynchronous.** An event reaches your Worker after the person acted, and what you render in response is drawn a moment later. Inputs are owned by Attricat and send their changes once typing pauses, and again when the input loses focus.
- **Draw only in your box.** Native UI cannot open overlays, popovers or windows. Only Attricat opens dialogs, through an action that opens your `dialog` contribution.
- **No network.** The Worker cannot reach the network or load code. Reach your server through `command` and Attricat through `request`.
- **Budgets.** The bundle may be at most 1 MiB. Attricat limits how many elements you draw, how often you change them and how large each message is, and stops a Worker that stops responding. A stopped Worker shows Attricat's error message in each of its contributions; other extensions keep running.

## Security model

Each extension's native code runs in its own dedicated Worker, inside a hidden frame that Attricat creates with an opaque origin and a Content Security Policy that denies network access. The Worker has no access to Attricat's page, cookies, storage or credentials, and never shares a realm with another extension. It talks to Attricat only through its own message channel, and that channel identifies the extension: every call is checked against that extension's grants and the contribution's context, never against identifiers in the message. Attricat validates every element, property and event against the UI kit before drawing anything.
