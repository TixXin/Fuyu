# Your first Fuyu plugin in ten minutes

| Choosing a runtime | Rust plugin | Node plugin |
|---|---|---|
| Edit cycle | Recompile Wasm. The first build also compiles dependencies | Type-check and bundle. Small edits are usually quicker |
| Runtime speed | A good fit for computation. Allow for startup and data transfer | Convenient for library calls. First use starts Node and a worker |
| Memory | Wasm instance and linear memory | A separate Node process and a worker per plugin |
| Developer tools | Rust, Cargo and `wasm32-wasip1` | Node ≥ 22.12 and npm. The template includes TypeScript and esbuild |
| Libraries | Crates compatible with the target and the host interfaces | Node built-ins and JS libraries that bundle into one ESM file |
| Good for | Small persistent tools, parsing, computation | Existing JS logic, npm libraries, migration from v3 |

[中文](README.md) · More in Chinese — [Surfaces](points.md), [Services](services.md), [Settings](settings.md), [Publishing](publish.md), [Migrating from v3](from-v3.md)

Allow ten minutes after setup. Use the island for Rust. For Node, use a fake host to preview rebuilds while the desktop entry points differ. These are practical trade-offs. We have no head-to-head speed or memory measurements. Fuyu renders both kinds of plugins. Neither needs a plugin permission list.

Both the [market](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/shell/settings/src/window/shop.rs#L202) and [installed list](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/shell/settings/src/window/plugins.rs#L133) label each entry as a Rust plugin or a Node plugin. See the [Rust target](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/cli/src/package.rs#L13), [Node version and dependencies](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/examples/counter/package.json#L7-L12) and [worker memory settings](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/sandbox/src/node/host.mjs#L179-L195).

## Prepare the CLI and the app

Start in an empty directory outside the repository. Put the new `fuyu` CLI on PATH. Set `APP` to the absolute path of the **debug desktop executable** and `SDK` to the absolute path of `src/fuyu/sdk` in the source tree. Both the [CLI](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/cli/Cargo.toml#L10-L12) and the [app](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/fuyu/Cargo.toml#L9-L11) are named `fuyu`. Give `--app` the desktop executable. If you need to run the CLI from source, replace the leading `fuyu` with `cargo run --manifest-path "/path/to/fuyu/src/fuyu/Cargo.toml" -p fuyu-command --`. This also requires Rust.

Use shell variables `SDK` and `APP` in Bash or macOS Terminal, or `$SDK` and `$APP` in PowerShell. Set the variables in each terminal that needs them. For Rust, start the app in a separate terminal with safe mode off. The Node preview can run without the app.

## Rust plugin

```sh
rustup target add wasm32-wasip1
fuyu plugin new rust-count --author me --sdk "$SDK"
fuyu plugin check rust-count
fuyu plugin dev rust-count --app "$APP"
```

1. After the first build, expand the island and open **rust-count**. Click **Add one**, then **Reset**.
2. Leave the watcher running. In `rust-count/text/en.toml` change `counted = "Counted"` to `counted = "Clicks"`. For Chinese, edit the same key in `zh.toml`. Save and wait for the next output path in the terminal. Check the caption beside the number.
3. Press Ctrl+C. Run `fuyu plugin build rust-count --out out/rust-count`. Expect `plugin.toml`, `plugin.wasm` and `assets/`. Follow the file installation steps below to create and install `rust-count.fuyu`.

See the [view and actions](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/cli/template/lib.rs.tmpl#L22-L34), [labels](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/cli/template/en.toml.tmpl#L1-L4) and [manifest](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/cli/template/metadata.toml.tmpl#L1-L10). In `Cargo.toml`, `runtime = "rust"` goes under `[package.metadata.fuyu]`. Rust is the manifest default.

## Node plugin

**Preview the template in the fake host first.** The [bundler](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/cli/src/bundle.mjs#L87-L92) exports a plugin definition. Calling [`createRuntime`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/runtime.mjs#L295-L301) produces an instance with `turn`. The [desktop host](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/sandbox/src/node/host.mjs#L140-L145) looks directly for a function or `turn` on the default export. The template can be bundled, but `--app` cannot currently reload it on the island.

Start in the development directory. Leave `FUYU_APP` unset in this terminal so `dev` only watches and rebuilds.

```sh
fuyu plugin new node-count --author me --runtime node --sdk "$SDK"
cd node-count
npm install --ignore-scripts
fuyu plugin check
fuyu plugin dev
```

Wait for the first build. Save this as `preview.mjs` in `node-count`. It uses the SDK examples for [clicking](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/GUIDE.md#L78-L90) and [reading labels](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/test/runtime.test.mjs#L39-L49).

```js
import { page } from '@fuyu/plugin'
import { fake } from '@fuyu/plugin/fake'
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
3. Press Ctrl+C in both terminals. Run `cd ..` to return to the parent directory, then run `fuyu plugin build node-count --out out/node-count`. Create `node-count.fuyu` as described below to check the install prompt. That prompt does not establish that the template can start.

**To see a Node reload on the island**, try the [low-level host sample](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/sandbox/tests/node/counter/plugin.mjs#L3-L23) separately. Copy `src/fuyu/app/sandbox/tests/node/counter` from the source tree to your development directory. This sample exports `turn` directly. Edit only the copy.

- Quit the running app. Start it with `FUYU_NODE_PATH="$(command -v node)" "$APP"` on macOS. In PowerShell, run `$env:FUYU_NODE_PATH = (Get-Command node.exe).Source` and then `& $APP`. The debug app [requires an absolute Node executable path](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/sandbox/src/node/mod.rs#L135-L171). There is no apparent first-install download wired into the app.
- From a second terminal in the development directory, run `"$APP" --dev-plugin "$PWD/counter"` on macOS or `& $APP --dev-plugin "$PWD/counter"` in PowerShell. The [debug app accepts a package directory](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/fuyu/src/start.rs#L126-L131). Open **Count** and click once. Change “Clicks” to “Total” on line 13 of the copied `plugin.mjs`, save, then repeat the same command. This sends a manual reload without restarting the app.
- For file installation, zip the contents of the copy as `counter.fuyu`. Check for [`@demo/counter`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/sandbox/tests/node/counter/plugin.toml#L1-L8) in the prompt.

See the [button and counter](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/examples/counter/src/index.ts#L5-L13), [label](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/examples/counter/text/en.toml#L1) and [manifest](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/examples/counter/package.json#L1-L23). Set `"type": "module"` in `package.json` and `"runtime": "node"` inside `fuyu`.

## Install from a file

Open the build output directory. **Select its contents** and create a regular ZIP outside that directory. Open the ZIP and check that `plugin.toml` is at its root. Change the extension to `.fuyu`. Make sure there is no trailing `.zip`.

Use **Open With** to choose the new desktop app, or pass the absolute file path as an argument to that executable. The island prompts you to install or replace the development copy. Check the id and version, then click **Install**. For the Rust counter and low-level Node sample, reopen the page and click again. Only install files you trust. See [package loading](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/fuyu/src/offer.rs#L89-L110) and [confirmation](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/fuyu/src/offer.rs#L161-L201).

**No change after saving?** Check the terminal for errors and confirm the active language. Without `--app` or `FUYU_APP`, the [watcher](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/cli/src/dev.rs#L183-L208) only rebuilds. [Release builds and safe mode skip reloads](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/fuyu/src/engine.rs#L425-L455). If Fuyu says “Download Node first”, check `FUYU_NODE_PATH` in the terminal that started the app.
