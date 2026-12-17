import { inWorker, startWorker } from './runtime.js';

export { register, type ContributionComponent } from './registry.js';
export {
  useAttricat,
  useCapabilities,
  useConfiguration,
  useConfigurationEditor,
  useDeployment,
  useEditor,
  useFormatLocale,
  useLocale,
  useOutletContext,
  useTheme,
  useTimeZone,
  useUiKitVersion,
  type ConfigurationEditor,
  type Editor,
} from './hooks.js';
export type * from './client.js';
export type * from './contexts.js';
export type { ColorMode, Deployment, NativeMountInit } from './protocol.js';

// In the extension's Worker, take over the port the frame hands over.
if (inWorker()) startWorker();
