# Plugins for Fuyu Next

> These docs cover plugins for **Fuyu Next** (pure Rust + GPUI), also called v4 plugins. For **Fuyu** (the stable version, Tauri + WebView), see [the other docs](../README.md), in Chinese. A plugin for one does not run in the other.

A plugin adds a page to the island, a reading to the closed bar, a command or a desktop widget. You write state and actions and return a tree of components, which Fuyu draws. There is no permission list.

## Four ways to draw

| Way | You give | Where it goes | Extra memory |
|---|---|---|---|
| Content | text, an icon, buttons | closed bar, banners, hover card, settings | almost none |
| Components | a tree of 36 kinds of ready-made components | pages, widgets, windows, nearly everywhere | almost none |
| Native page (trial) | a page in TSX, drawn with system controls | your own normal window | 27 MB on a Mac, 69 MB on Windows |
| Web window | HTML, CSS and JS | your own normal window | 52 MB on a Mac, 165 MB on Windows |

Use components unless you need your own layout in a window. The memory was measured with a page that shows a plain list, and it is given back when the window closes.

## Pick a language

Write it in Rust or in Node (TypeScript or JavaScript). Both can do the same things. The full guides are in Chinese and English for [Node](../../../src/fuyu/sdk/node/GUIDE.md), and in Chinese for [Rust](../../../src/fuyu/sdk/GUIDE.md).

## Your first plugin

Install the command line (it needs [Rust](https://rustup.rs) 1.88 or newer):

```bash
cargo install --git https://github.com/TixXin/fuyu fuyu-command --locked
```

**Rust**

```bash
rustup target add wasm32-wasip1
```

```bash
fuyu plugin new my-count --author me
```

**Node** (22.12 or newer)

```bash
fuyu plugin new my-count --author me --runtime node
```

```bash
cd my-count && npm install --ignore-scripts && cd ..
```

Then, for either one:

```bash
fuyu plugin build my-count --out out/my-count
```

```bash
fuyu plugin pack out/my-count --out out/my-count.fuyu
```

Open the package with Fuyu Next. On Windows (PowerShell):

```powershell
& "$env:LOCALAPPDATA\Fuyu Next\fuyu-next.exe" "$PWD\out\my-count.fuyu"
```

On a Mac:

```bash
open -a "Fuyu Next" out/my-count.fuyu
```

Double-clicking works only when Fuyu Next is the one version installed; with both, the system hands the file to Fuyu, which cannot install it. Check the name on the island and confirm. Click the island to open it: the header has a new icon for the plugin's page. Installing the first Node plugin also downloads Node. The prompt says the file has not been reviewed, because it did not come from the market.

To see your edits at once, turn on developer mode under Settings → More → Developer in Fuyu Next, and run `fuyu plugin dev my-count --app <path to Fuyu Next>`. Saving rebuilds the plugin and swaps it in.

The market does not take submissions yet.
