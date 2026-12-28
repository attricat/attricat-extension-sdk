import { brokerMethods, storageMethodPrefix, type Requester } from './protocol.js';

export type NotificationSeverity = 'success' | 'info' | 'warning' | 'error';

export type StorageGetRequest = { key: string };
export type StorageSetRequest = { key: string; value: unknown; expected_revision?: number };
export type StorageDeleteRequest = { key: string; expected_revision?: number };
export type StorageListRequest = { prefix?: string; cursor?: string; limit?: number };

export type StartOperationRequest = {
  operation_id: string;
  input: Record<string, unknown>;
  /** Visible ASCII, at most 64 characters. */
  idempotency_key: string;
  /** A file from `files.pick`, for the run to read as its `source` input (host API 1.9). */
  input_file_id?: string;
  /**
   * Runs a search operation on the search the dialog was opened for, or on the
   * selected records when it was opened from a selection (host API 1.9).
   */
  search?: boolean;
  /**
   * `false` leaves out the host's own notifications about the run, for a dialog
   * that shows its progress and outcome itself (host API 1.9).
   */
  announce?: boolean;
};
export type RunReference = { run_id: string };

/** What the host's record picker asks the person (host API 1.5). */
export type RecordPickRequest = {
  /** The dialog's title, at most 120 characters; the host's own by default. */
  title?: string;
  /** A blueprint code to restrict the picker to; without it the person picks a blueprint first. */
  blueprint?: string;
  /** Also asks which context the record is seen from. */
  context?: boolean;
};
/** The record the person chose in the host's record picker. */
export type RecordPick = {
  record_id: string;
  /** The record's blueprint, at the revision the record belongs to. */
  blueprint: { id: string; code: string; version: number; name: string };
  /** The record's display label, as Attricat shows it. */
  label: string;
  /** Present only when the request asked for a context. */
  context_id?: string;
};
/** The file the person chose with `files.pick`; its content never reaches the dialog. */
export type FilePick = {
  /** For `operations.start`'s `input_file_id`, within an hour. */
  id: string;
  name: string;
  byte_size: number;
};
/** An error in the shape the API and `blueprint-records.write` report it. */
export type ApiError = { code: string; message: string; details?: unknown };
/** What the host's blueprint picker asks the person (host API 1.6). */
export type BlueprintPickRequest = {
  /** The dialog's title, at most 120 characters; the host's own by default. */
  title?: string;
};
/** The blueprint the person chose in the host's blueprint picker. */
export type BlueprintPick = {
  id: string;
  code: string;
  /** The blueprint's name, as Attricat shows it to the person. */
  name: string;
  /** Its current published revision. */
  version: number;
};
/** One attribute of a blueprint's current published revision. */
export type BlueprintAttribute = {
  code: string;
  /** As Attricat shows it to the person; the code with spaces when unnamed. */
  name: string;
  description: string | null;
  /** `string`, `number`, `integer`, `boolean`, `date`, `datetime`, `time`, `json`, `file`, `relationship` or `owned_records`. */
  value_type: string;
  /** `one` or `many`; `null` when the attribute doesn't set it. */
  cardinality: string | null;
  /** `all` or `default`; `null` when the attribute doesn't set it. */
  context_editable: string | null;
};
/** A blueprint's current published revision, narrowed to its attributes (host API 1.6). */
export type BlueprintSummary = BlueprintPick & { attributes: BlueprintAttribute[] };
export type ArtifactReference = { run_id: string; artifact_id: string };

/**
 * The host calls a contribution may make, mirroring the frame `attricat` API.
 * Each is checked against the contribution's grants and context; a refused
 * call rejects with an Error whose message does not reveal why.
 */
export interface AttricatClient {
  /** `GET` an allowed catalog path (needs `attricat.read`). */
  request<T = unknown>(path: string): Promise<T>;
  /** Calls one of the extension's server commands (needs `client.commands`). */
  command<T = unknown>(detail: { command_id: string; payload?: unknown }): Promise<T>;
  /** The extension's key-value storage (needs `storage.extension`). */
  storage: {
    get<T = unknown>(detail: StorageGetRequest): Promise<T>;
    set<T = unknown>(detail: StorageSetRequest): Promise<T>;
    delete<T = unknown>(detail: StorageDeleteRequest): Promise<T>;
    list<T = unknown>(detail?: StorageListRequest): Promise<T>;
  };
  /** Opens a record, or one of this extension's record tabs on it. */
  navigate(detail: { record_id: string; tab?: string }): Promise<void>;
  /** Shows a host notification (needs `client.notification`). */
  notify(detail: { message: string; severity?: NotificationSeverity }): Promise<void>;
  records: {
    /**
     * Asks the person to choose a record in Attricat's own picker (needs
     * `client.records.pick`). Resolves to `null` when they cancel. Read the
     * record with `request('/api/records/' + record_id)`.
     */
    pick(detail?: RecordPickRequest): Promise<RecordPick | null>;
  };
  files: {
    /**
     * Asks the person for a file of the types the dialog `accepts` and uploads
     * it (needs `client.files.upload`; action dialogs only). Resolves to `null`
     * when they cancel. Call it from a button's press.
     */
    pick(): Promise<FilePick | null>;
  };
  errors: {
    /**
     * The text Attricat shows for each error, in the viewer's language; an
     * unknown code keeps its `message`. At most 1,000 errors.
     */
    describe(detail: { errors: ApiError[] }): Promise<{ texts: string[] }>;
  };
  blueprints: {
    /**
     * A blueprint's current published revision, narrowed to its attributes
     * (needs `attricat.read`). Refused when the person may not read its
     * records. The ID comes from a pick, a record read or your storage.
     */
    get(detail: { id: string }): Promise<BlueprintSummary>;
    /**
     * Asks the person to choose a blueprint in Attricat's own picker (needs
     * `client.blueprints.pick`). Resolves to `null` when they cancel.
     */
    pick(detail?: BlueprintPickRequest): Promise<BlueprintPick | null>;
  };
  /** Reloads the current record's views (needs `client.refresh`). */
  refresh(detail?: { target: 'current_record' }): Promise<void>;
  /** Action dialogs only. */
  dialog: { close(): Promise<void> };
  operations: {
    start(detail: StartOperationRequest): Promise<{ run_id: string }>;
    get<T = unknown>(detail: RunReference): Promise<T>;
    list<T = unknown>(): Promise<T>;
    cancel(detail: RunReference): Promise<void>;
    download(detail: ArtifactReference): Promise<void>;
  };
}

/** A client whose every call goes to the host as one mount's request. */
export const createClient = (request: Requester): AttricatClient => {
  const call = <T>(method: string, payload: unknown) => request(method, payload) as Promise<T>;
  const storage = (operation: string, detail: unknown) =>
    call<never>(`${storageMethodPrefix}${operation}`, detail ?? {});
  return Object.freeze({
    request: (path: string) => call<never>(brokerMethods.attricatRead, { path }),
    command: (detail: unknown) => call<never>(brokerMethods.command, detail),
    storage: Object.freeze({
      get: (detail: unknown) => storage('get', detail),
      set: (detail: unknown) => storage('set', detail),
      delete: (detail: unknown) => storage('delete', detail),
      list: (detail?: unknown) => storage('list', detail),
    }),
    navigate: (detail: unknown) => call<void>(brokerMethods.navigate, detail),
    notify: (detail: unknown) => call<void>(brokerMethods.notify, detail),
    records: Object.freeze({
      pick: (detail: unknown = {}) => call<RecordPick | null>(brokerMethods.recordsPick, detail),
    }),
    files: Object.freeze({
      pick: () => call<FilePick | null>(brokerMethods.filesPick, {}),
    }),
    errors: Object.freeze({
      describe: (detail: unknown) => call<{ texts: string[] }>(brokerMethods.errorsDescribe, detail),
    }),
    blueprints: Object.freeze({
      get: (detail: unknown) => call<BlueprintSummary>(brokerMethods.blueprintsGet, detail),
      pick: (detail: unknown = {}) =>
        call<BlueprintPick | null>(brokerMethods.blueprintsPick, detail),
    }),
    refresh: (detail: unknown = { target: 'current_record' }) =>
      call<void>(brokerMethods.refresh, detail),
    dialog: Object.freeze({ close: () => call<void>(brokerMethods.dialogClose, {}) }),
    operations: Object.freeze({
      start: (detail: unknown) => call<{ run_id: string }>(brokerMethods.operationsStart, detail),
      get: (detail: unknown) => call<never>(brokerMethods.operationsGet, detail),
      list: () => call<never>(brokerMethods.operationsList, {}),
      cancel: (detail: unknown) => call<void>(brokerMethods.operationsCancel, detail),
      download: (detail: unknown) => call<void>(brokerMethods.operationsDownload, detail),
    }),
  }) as AttricatClient;
};
