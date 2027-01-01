# Attricat host ABI (WIT)

The `attricat:host` WIT packages a server component is built against, one file
per released ABI version. Each is a verbatim copy of the frozen snapshot in the
Attricat core repository (`crates/extension-runtime/wit-released/`), which
defines the ABI; a released version never changes, and later versions only add.

Copy the version your manifest's `attricat.host_api` targets into your
component's `wit/` directory and generate bindings from it, for example with
`wit_bindgen::generate!({ path: "wit", world: "outcome-extension" })`, the
1.2 `webhook-extension` world to also receive inbound webhooks, or the 1.3
`command-extension` world for commands that can refuse with a message for the
person who invoked them. Since 1.4 every world also imports `viewer`, which
tells a command how that person reads numbers and time. 1.5 and 1.6 change
only the client API (`records.pick`; `blueprints.get` and `blueprints.pick`),
so their WIT is 1.4's under a new version. 1.7 adds `transfer.exchange-v1`
and `artifacts.publish-input`. 1.8 adds `deployment`, the web app's address. 1.9
adds `blueprint-records` for imports and exports. A
component must import nothing but `attricat:host` at that version.

`pnpm check-wit` compares these files with a core checkout
(`ATTRICAT_CORE_DIR`, default `../attricat/main`); it fails when a released
snapshot is missing or differs.
