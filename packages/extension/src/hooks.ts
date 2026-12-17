import { createContext } from 'preact';
import { useContext, useMemo } from 'preact/hooks';
import type { AttricatClient } from './client.js';
import type { AttributeEditorContext, ConfigurationEditorContext } from './contexts.js';
import { brokerMethods, type ColorMode, type Deployment, type NativeMountInit, type Requester } from './protocol.js';

/** One mount's state, as its components see it. */
export type MountState = {
  mountId: string;
  contributionId: string;
  init: NativeMountInit;
  client: AttricatClient;
  request: Requester;
};

export const MountContext = createContext<MountState | undefined>(undefined);

const useMount = () => {
  const mount = useContext(MountContext);
  if (!mount)
    throw new Error('Attricat hooks work only inside a component passed to register()');
  return mount;
};

/** The outlet's context, such as `{ record_id }`; it changes while mounted. */
export const useOutletContext = <T = Record<string, unknown>>() =>
  useMount().init.context as T;

/** The viewer's language, such as `en` or `pl`. */
export const useLocale = () => useMount().init.locale;

/**
 * The BCP 47 locale whose conventions format numbers for the viewer, such as
 * `pl-PL`: their number format preference, otherwise their language. Pass it
 * to `Intl.NumberFormat`, and keep values you send to Attricat plain.
 */
export const useFormatLocale = () => {
  const { format_locale, locale } = useMount().init;
  return format_locale ?? locale;
};

/**
 * The IANA zone Attricat shows instants in for the viewer, such as
 * `Europe/Warsaw`: their time zone preference, otherwise the browser's.
 */
export const useTimeZone = () =>
  useMount().init.time_zone ?? new Intl.DateTimeFormat().resolvedOptions().timeZone;

const unknownDeployment: Deployment = { web_url: null };

/**
 * The deployment's own address, for links and QR codes that leave the app,
 * such as `${web_url}/records/${record_id}`. `web_url` is `null` when the
 * deployment has not set it, and on hosts older than 1.8.
 */
export const useDeployment = (): Deployment => useMount().init.deployment ?? unknownDeployment;

/** The host theme. */
export const useTheme = (): { color_mode: ColorMode } => useMount().init.theme;

/**
 * The saved installation configuration (needs `configuration.read`). A
 * configuration editor reads its draft with `useConfigurationEditor` instead.
 */
export const useConfiguration = <T = unknown>() => useMount().init.configuration as T;

/** The capabilities this contribution holds. */
export const useCapabilities = () => useMount().init.capabilities;

/** The UI kit version the host negotiated for this mount. */
export const useUiKitVersion = () => useMount().init.ui_kit;

/** Host calls on behalf of this mount. The client is stable while mounted. */
export const useAttricat = () => useMount().client;

export type Editor<Props = Record<string, unknown>> = {
  value: AttributeEditorContext['value'];
  attribute: AttributeEditorContext['attribute'];
  props: Props;
  required: boolean;
  readOnly: boolean;
  errors: string[];
  /** Null while the field is entered for a record not yet created. */
  recordId: string | null;
  contextId: string | null;
  /** Proposes the field's next value; the host validates and saves it. */
  propose(value: string | number | boolean | null): Promise<void>;
};

/**
 * An attribute editor's field. The host owns the label, errors, focus and
 * saving; the editor proposes values.
 */
export const useEditor = <Props = Record<string, unknown>>(): Editor<Props> => {
  const { init, request } = useMount();
  const context = init.context as AttributeEditorContext;
  const propose = useMemo(
    () => async (value: string | number | boolean | null) => {
      await request(brokerMethods.editorPropose, { value });
    },
    [request],
  );
  return {
    value: context.value,
    attribute: context.attribute,
    props: (context.props ?? {}) as Props,
    required: context.required,
    readOnly: context.read_only,
    errors: context.errors ?? [],
    recordId: context.record_id,
    contextId: context.context_id,
    propose,
  };
};

/** A configuration editor's draft and how to change it. */
export type ConfigurationEditor<Configuration = Record<string, unknown>> = {
  /** The draft; the saved configuration until someone changes it. */
  configuration: Configuration;
  /** The manifest's configuration schema. */
  schema: Record<string, unknown> | null;
  readOnly: boolean;
  /** Why the last save was refused. */
  errors: string[];
  /**
   * Proposes the whole next configuration. The host replaces the draft with
   * it and saves it, after validating it against the schema, when the person
   * chooses Save.
   */
  propose(configuration: Configuration): Promise<void>;
};

/**
 * The installation's configuration, for the `extension_configuration` outlet.
 * The host owns saving and the JSON editor beside it; the editor proposes.
 */
export const useConfigurationEditor = <
  Configuration = Record<string, unknown>,
>(): ConfigurationEditor<Configuration> => {
  const { init, request } = useMount();
  const context = init.context as ConfigurationEditorContext;
  const propose = useMemo(
    () => async (configuration: Configuration) => {
      await request(brokerMethods.configurationPropose, { configuration });
    },
    [request],
  );
  return {
    configuration: (context.configuration ?? {}) as Configuration,
    schema: context.schema,
    readOnly: context.read_only,
    errors: context.errors ?? [],
    propose,
  };
};
