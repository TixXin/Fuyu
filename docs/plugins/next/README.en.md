# Your first Fuyu plugin in ten minutes

> These docs cover v4 plugins for **Fuyu Next** (pure Rust + GPUI) only. For v3 plugins for **Fuyu** (the stable version, Tauri + WebView), see [the other docs](../README.md), in Chinese. A plugin for one does not run in the other.

| Choosing a runtime | Rust plugin | Node plugin |
|---|---|---|
| Edit cycle | Recompile Wasm. The first build also compiles dependencies | Type-check and bundle. Small edits are usually quicker |
| Runtime speed | A good fit for computation. Allow for startup and data transfer | Convenient for library calls. First use starts Node and a worker |
| Memory | Wasm instance and linear memory | A separate Node process and a worker per plugin |
| Developer tools | Rust, Cargo and `wasm32-wasip1` | Node ≥ 22.12 and npm. The template includes TypeScript and esbuild |
| Libraries | Crates compatible with the target and the host interfaces | Node built-ins and JS libraries that bundle into one ESM file |
| Good for | Small persistent tools, parsing, computation | Existing JS logic, npm libraries, migration from v3 |

[中文](README.md) · More in Chinese — [Surfaces](points.md), [Services](services.md), [Settings](settings.md), [Publishing](publish.md), [Migrating from v3](from-v3.md)

Allow ten minutes after setup. Use the island for Rust. For Node, preview rebuilds in the fake host first; running in Fuyu also requires a usable Node runtime on the app side. These are practical trade-offs. We have no head-to-head speed or memory measurements. Fuyu renders both kinds of plugins. Neither needs a plugin permission list.

Both the [market](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/shell/settings/src/fresh/market.rs#L281) and [installed list](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/shell/settings/src/fresh/plugins/row.rs#L103) label each entry as a Rust plugin or a Node plugin. See the [Rust target](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/cli/src/package.rs#L13), [Node version and dependencies](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/examples/counter/package.json#L7-L12) and [worker memory settings](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/sandbox/src/node/host.mjs#L222-L238).

## Prepare the CLI and the app

Start in an empty directory outside the repository. Put the new `fuyu` CLI on PATH. Set `APP` to the absolute path of the **debug desktop executable** and `SDK` to the absolute path of `src/fuyu/sdk` in the source tree. Both the [CLI](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/cli/Cargo.toml#L10-L12) and the [app](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/fuyu/Cargo.toml#L9-L11) are named `fuyu`. Give `--app` the desktop executable. If you need to run the CLI from source, replace the leading `fuyu` with `cargo run --manifest-path "/path/to/fuyu/src/fuyu/Cargo.toml" -p fuyu-command --`. This also requires Rust.

Use shell variables `SDK` and `APP` in Bash or macOS Terminal, or `$SDK` and `$APP` in PowerShell. Set the variables in each terminal that needs them. For Rust, start the app in a separate terminal with safe mode off. The Node preview can run without the app.

**Without a source checkout**, a Rust author can install the CLI like this (Rust required; the SDK is not on crates.io yet):

```sh
cargo install --git https://github.com/TixXin/fuyu fuyu-command --locked
```

Then run `fuyu plugin new` without `--sdk`: the project takes the SDK straight from this repository, and `Cargo.lock` records the version, so commit it. You can drop `--sdk "$SDK"` from the commands below. Node plugins need no source tree either: the generated project installs [`@fuyu-app/plugin`](https://www.npmjs.com/package/@fuyu-app/plugin) from npm.

## Rust plugin

```sh
rustup target add wasm32-wasip1
fuyu plugin new rust-count --author me --sdk "$SDK"
fuyu plugin check rust-count
fuyu plugin dev rust-count --app "$APP"
```

1. After the first build, expand the island and open **rust-count**. Click **Add one**, then **Reset**.
2. Leave the watcher running. In `rust-count/text/en.toml` change `counted = "Counted"` to `counted = "Clicks"`. For Chinese, edit the same key in `zh.toml`. Save and wait for the next output path in the terminal. Check the caption beside the number.
3. Press Ctrl+C to stop watching. Still in the development directory, build and pack the plugin:

   ```sh
   fuyu plugin build rust-count --out out/rust-count
   fuyu plugin pack out/rust-count --out out/rust-count.fuyu
   ```

   `out/rust-count` is outside the source directory and holds `plugin.toml`, `plugin.wasm` and `assets/` at its root. `out/rust-count.fuyu` is outside the build directory, and existing files are not overwritten. Install it from a file as shown below.

See the [view and actions](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/cli/template/lib.rs.tmpl#L22-L34), [labels](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/cli/template/en.toml.tmpl#L1-L4) and [manifest](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/cli/template/metadata.toml.tmpl#L1-L10). In `Cargo.toml`, `runtime = "rust"` goes under `[package.metadata.fuyu]`. Rust is the manifest default.

## Node plugin

**Preview the template in the fake host first.** The [bundler](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/cli/src/bundle.mjs#L87-L93) writes the [`definePlugin`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/runtime.mjs#L388-L399) definition as the default export of `plugin.mjs`. When the [desktop Node host](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/sandbox/src/node/host.mjs#L169-L185) sees `createRuntime`, it creates an instance and dispatches via `turnJson` (or `turn`), while still accepting a direct function or `turn` export. However, [debug reload](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/fuyu/src/engine.rs#L475-L506) only swaps the package and does not download Node on first use; until Fuyu has a usable Node runtime on the app side, `--app` reloads still report “Download Node first”. Start with the local fake host so you can verify rebuilds independently of the app’s Node setup.

Start in the development directory. Leave `FUYU_APP` unset in this terminal so `dev` only watches and rebuilds.

```sh
fuyu plugin new node-count --author me --runtime node --sdk "$SDK"
cd node-count
npm install --ignore-scripts
fuyu plugin check
fuyu plugin dev
```

Wait for the first build. Save this as `preview.mjs` in `node-count`. It uses the SDK examples for [clicking](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/GUIDE.md#L479-L492) and [reading labels](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/test/runtime.test.mjs#L79-L90).

```js
import { page } from '@fuyu-app/plugin'
import { fake } from '@fuyu-app/plugin/fake'
import counter from './target/fuyu/node-count/plugin.mjs'

const host = fake(counter).locale('en').start()
host.show(page())
const [label] = host.texts()
host.click(page(), label)
console.log(label, host.texts()[0])
host.stop()
```

1. In another terminal, enter `node-count` and run `node --watch preview.mjs`. Expect `Clicks: 0 Clicks: 1`.
2. Change `text/en.toml` to `count = "Total: {n}"`. Save to rebuild. The preview should reload and print `Total: 0 Total: 1`. If the watcher loses track when the directory is replaced, run `node preview.mjs` again. Each run starts a fresh instance.
3. Press Ctrl+C in both terminals. Return to the development directory and run `build` and `pack` from that working directory:

   ```sh
   cd ..
   fuyu plugin build node-count --out out/node-count
   fuyu plugin pack out/node-count --out out/node-count.fuyu
   ```

   `out/node-count` is outside the source directory and holds `plugin.toml`, `plugin.mjs`, `assets/` and `THIRD_PARTY_NOTICES` at its root. `out/node-count.fuyu` is outside `out/node-count`, and existing files are not overwritten. Open it as shown below to verify the install prompt; whether the plugin starts on first install still depends on Fuyu having a ready Node runtime or completing on-demand setup.

**To see a Node reload on the island**, once Fuyu has a usable Node runtime you can run `fuyu plugin dev node-count --app "$APP"` directly for `node-count`; if you want to test host communication without npm dependencies, you can also use the [low-level host sample](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/sandbox/tests/node/counter/plugin.mjs#L3-L23) separately. Copy `src/fuyu/app/sandbox/tests/node/counter` from the source tree to your development directory and edit only the copy. This sample exports `turn` directly instead of `createRuntime`.

- Once Fuyu connects to the market in normal mode, it [uses only the market-managed verified Node](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/fuyu/src/engine.rs#L223-L239), so `FUYU_NODE_PATH` does not override it and Node must be prepared in Fuyu first. Only in debug runs where the market has not taken over the Node provider does the debug app read `FUYU_NODE_PATH`, [requiring an absolute Node executable path](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/sandbox/src/node/mod.rs#L136-L172): quit the running app, then start it with `FUYU_NODE_PATH="$(command -v node)" "$APP"` on macOS, or run `$env:FUYU_NODE_PATH = (Get-Command node.exe).Source` and `& $APP` in Windows PowerShell.
- From a second terminal in the development directory, run `"$APP" --dev-plugin "$PWD/counter"` on macOS or `& $APP --dev-plugin "$PWD/counter"` in Windows PowerShell. The [debug app accepts a package directory](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/fuyu/src/start.rs#L126-L132). Open **Count** and click once. Change “Clicks” to “Total” on line 13 of the copied `plugin.mjs`, save, then repeat the same command. This sends a manual reload without restarting the app.
- To pack this standalone sample into a `.fuyu` file, check that the copy satisfies the packing checklist first: the raw test fixture puts `icon.svg` at the root and omits `categories` in [`plugin.toml`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/sandbox/tests/node/counter/plugin.toml#L1-L8), which `pack` rejects. Create `counter/assets/`, move `counter/icon.svg` to `counter/assets/icon.svg`, set `icon = "assets/icon.svg"` and add `categories = ["tools"]` in `counter/plugin.toml`. From the development directory, verify with `fuyu plugin check counter`, then run `fuyu plugin pack counter --out counter.fuyu` (outside `counter`, without overwriting an existing file), and check for `@demo/counter` in the install prompt.

See the [button and counter](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/examples/counter/src/index.ts#L5-L13), [label](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/examples/counter/text/en.toml#L1) and [manifest](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/examples/counter/package.json#L1-L23). Set `"type": "module"` in `package.json` and `"runtime": "node"` inside `fuyu`.

## Install from a file

Use [`fuyu plugin pack`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/cli/src/pack.rs#L47-L68) to turn a `build` directory into a `.fuyu` archive instead of zipping files manually or renaming `.zip`. `--out` must point to a [new `.fuyu` file outside the build directory](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/cli/src/pack/archive.rs#L23-L52) inside an existing parent folder, and existing files are never overwritten. At its root, the build directory needs `plugin.toml` and the single entry matching `runtime`: `plugin.wasm` (up to 1 MiB, with `runtime` omitted or set to `"rust"`) for Rust plugins, or `plugin.mjs` (up to 5 MiB, with `runtime = "node"`) for Node plugins. Put icons and static files under `assets/`, with no source directories, `node_modules`, scripts, executables or signature files. `pack` validates and archives offline (up to 20 MiB compressed) without compiling, running, signing or uploading, producing an **unreviewed local package**; third-party ids cannot use the reserved `@fuyu/` prefix, and **resource-only packages** (themes, fonts, sounds or mascots without a code entry) are not supported by `pack` yet and keep their existing installation workflow. See [entry and resource-only checks](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/cli/src/pack.rs#L116-L152), [host entry loading](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/kernel/src/package.rs#L111-L142) and [Checking, packing and publishing](publish.md).

Use **Open With** to choose the new desktop app, or pass the absolute `.fuyu` path to the app executable (`"$APP" "$PWD/out/rust-count.fuyu"` on macOS, or `& $APP "$PWD\out\rust-count.fuyu"` in Windows PowerShell). On the island prompt, verify **the title, `id`, plugin type (“Rust plugin” or “Node plugin”), version (or replacement notice if the same `id` was already installed or debugged), the Node runtime status note for Node plugins, and the unreviewed local file warning** (“Unreviewed local file. Check the source.”). Only install files you trust, then click **Install**. In safe mode, installed plugins stay disabled; for Node plugins, Fuyu attempts on-demand Node preparation when the market is running, so installation or first launch can still fail if offline, without the market or if runtime setup fails. Once installed with a ready runtime, open the plugin page on the island and click again to verify. See [package loading](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/fuyu/src/offer.rs#L127-L151), [preview and prompt details](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/fuyu/src/offer/preview.rs#L62-L116) and [confirmation](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/fuyu/src/offer.rs#L229-L253).

**No change after saving?** Check the terminal for errors and confirm the active language. Without `--app` or `FUYU_APP`, the [watcher](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/cli/src/dev.rs#L183-L209) only rebuilds. [Release builds and safe mode skip reloads](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/fuyu/src/engine.rs#L475-L506). If Fuyu says “Download Node first”, Fuyu does not yet have a usable Node runtime: debug reloads do not download Node automatically, and once [connected to the market](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/fuyu/src/engine.rs#L223-L239) Fuyu uses only the market-managed verified Node (`FUYU_NODE_PATH` applies only to debug runs where the market has not taken over the Node provider).
