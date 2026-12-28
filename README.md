# Attricat extension SDK

Everything needed to write an Attricat extension: the packages and Rust crate
an extension builds on, the host ABI its server code targets, and the guides
to every contract it relies on.

An extension's native UI is Preact code that runs in a dedicated Web Worker
inside a hidden, sandboxed frame with no network access. It composes elements
of the **Attricat UI kit**; Attricat validates the tree and draws it with its
own components, so the extension looks and behaves like the rest of the app in
both themes. Its event handlers, commands, durable operations, connectors and
inbound webhooks run on the server as one WebAssembly component.

| Package | What it is |
| --- | --- |
| [`@attricat/ui-kit`](packages/ui-kit) (1.0.0) | One Preact component per UI kit element (`Stack`, `Text`, `TextField`, `Button`, `Table`, …), generated from the UI kit contract, plus `UI_KIT_VERSION`. |
| [`@attricat/extension`](packages/extension) (0.1.10) | `register()`, the hooks, the Worker runtime, the Vite preset (`/vite`), the packer (`attricat-pack`, `/pack`) and the test harness (`/testing`). |
| [`@attricat/frame-theme`](packages/frame-theme) (0.1.0) | Design tokens, an MUI theme and light/dark helpers for Frame UI (`client_frame`) contributions. |
| [`attricat-extension`](crates/attricat-extension) (Rust) | Typed calls to the host for server components: storage, batches, network, export mappings, form assists. |
| [`attricat-pdf`](crates/attricat-pdf) (Rust) | A PDF writer for server components: embedded Unicode fonts, drawing, JPEG images, wrapped text and tables, and documents written over several operation batches. See [PDF documents](docs/pdf.md). |
| [`wit/`](wit) | Every released `attricat:host` server ABI (1.0.0–1.9.0), to generate a server component's bindings from. |

The Worker, Remote DOM, the DOM polyfill and the message port stay inside the
SDK; extension code only registers components and uses hooks.

## Get started

```sh
acli extension new inventory --id acme.inventory --name "Inventory" --with-server
cd inventory
pnpm install
pnpm test
pnpm package
```

This scaffolds a native UI with a test and a Rust server component, already
pointing at this SDK's release tarballs. [Build an extension](docs/build.md)
walks through the rest: the manifest, building the server component,
packaging, testing against a local workspace, and publishing.

## Guides

How to write an extension, and every contract it relies on:

| Guide | What it covers |
| --- | --- |
| [Build an extension](docs/build.md) | The parts of an extension, how they are packaged, and how to test one against a local workspace. Start here. |
| [Manifest reference](docs/manifest.md) | Every field of `manifest.json`: capabilities, host permissions, contributions and declarations. |
| [Server runtime](docs/server.md) | Server components: catalog events, catalog reads and writes, external calls, published events and webhooks, and typed calls with the Rust crate. |
| [Native UI](docs/native.md) | Tabs, panels, dialogs, settings and attribute editors drawn from UI kit components, and the reference for the SDK packages: hooks, the Vite preset, the test harness and the packer. |
| [UI kit reference](docs/ui-kit.md) | Every UI kit element, with its props, events and limits. Generated from the contract. |
| [Client contributions](docs/client.md) | Pages, panels and actions in sandboxed frames, table cells, and the catalog client API. |
| [Operations and connectors](docs/operations.md) | Long-running, checkpointed operations for imports, exports and file transfers, with schedules and blueprint connector jobs. |
| [Export connectors](docs/exports.md) | Keeping a marketplace or storefront in sync with the catalog. |
| [PDF documents](docs/pdf.md) | Rendering PDFs in a server component with the `attricat-pdf` crate, and writing them as operation outputs. |

Installing and managing extensions in a workspace is covered in the
[Attricat documentation](https://docs.attricat.com/builders/extensions/).
## Install

The packages are not on npm. Each [GitHub release](https://github.com/attricat/attricat-extension-sdk/releases)
carries their built tarballs; depend on them directly:

```json
"@attricat/extension": "https://github.com/attricat/attricat-extension-sdk/releases/download/v0.1.10/attricat-extension-0.1.10.tgz",
"@attricat/ui-kit": "https://github.com/attricat/attricat-extension-sdk/releases/download/v0.1.10/attricat-ui-kit-1.0.0.tgz",
"preact": "10.29.8"
```

`@attricat/ui-kit` and `preact` are peer dependencies of `@attricat/extension`:
install them in the extension, so it draws with exactly one copy of each. The
preset deduplicates Preact for builds and tests, and its config types do not
depend on which copy of Vite resolves.

Frame UI contributions (`client_frame`) can use `@attricat/frame-theme` for
Attricat's tokens, MUI theme and light/dark handling; it needs
`@mui/material` 6 in the extension:

```json
"@attricat/frame-theme": "https://github.com/attricat/attricat-extension-sdk/releases/download/v0.1.10/attricat-frame-theme-0.1.0.tgz"
```

To work against a local checkout instead, run
`pnpm install && pnpm build` in it and use `link:` paths such as
`link:../attricat-extension-sdk/packages/extension`.

## Work on the SDK

```sh
pnpm install
pnpm build            # tsc to packages/*/dist
pnpm test             # vitest in both packages
pnpm typecheck
pnpm check-contract   # vendored contract vs. the core repository (skips when absent)
pnpm check-wit        # released WIT vs. the core repository
cargo test --manifest-path crates/attricat-extension/Cargo.toml
cargo test --manifest-path crates/attricat-pdf/Cargo.toml
```

CI runs all of these against the core repository's `main`.

### A new UI kit contract

The UI kit contract is defined in the Attricat core repository
(`contracts/ui-kit-v1.schema.json`, generated from
`scripts/ui-kit/definition.ts`). To adopt a new version:

1. Copy it to `packages/ui-kit/contract/ui-kit-v1.schema.json` and update the
   source note in [`packages/ui-kit/README.md`](packages/ui-kit/README.md).
2. Run `pnpm generate`. It rewrites `packages/ui-kit/src/generated/`
   (`elements.ts`, `components.ts`, `version.ts`) and the
   [UI kit reference](docs/ui-kit.md); the staleness test fails until you do
   (or run `UPDATE=1 pnpm test`).
3. Set `packages/ui-kit/package.json` `version` to the contract's `version`.
4. `ATTRICAT_CORE_DIR=/path/to/attricat pnpm check-contract` confirms the copy;
   by default it looks at `../attricat/main`.

### Protocol

The runtime implements the host side in the core repository's
`apps/web/src/features/extensions/native/`:

- The sandbox frame posts `{ type: 'attricat:native-init.v1' }` to the Worker
  with the extension's `MessagePort` in `event.ports[0]`.
- Over that port a `@quilted/threads` thread exports `mount(mountId,
  contributionId, connection, init)`, `update(mountId, init)`,
  `unmount(mountId)` and `ping()`, and imports the host's `ready(ids)` and
  `request(mountId, method, payload)`.
- Each mount renders into a Remote DOM root connected to the host's
  `RemoteConnection`; mutation records are batched per microtask and split
  well below the host's 1 MiB message limit.
- Broker methods and payloads match `extensionBroker.ts`; `editor.propose`
  carries `{ value }`.

## Server ABI (WIT)

`wit/` holds every released `attricat:host` ABI as WIT, for server components:
copy the version your manifest targets into your component and generate
bindings from it. See [`wit/README.md`](wit/README.md).

## License

MIT. See [LICENSE](LICENSE).
