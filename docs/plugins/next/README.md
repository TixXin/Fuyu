# 十分钟写出第一个插件

> 这一套文档只讲 **Fuyu Next**（纯 Rust + GPUI）的第 4 版插件。给 **Fuyu**（正式版，Tauri + WebView）写第 3 版插件，看[另一套文档](../README.md)。两边的插件不通用。

| 怎么选 | Rust 插件 | Node 插件 |
|---|---|---|
| 改完多久能看 | 要重编 Wasm，第一次还要编依赖 | TypeScript 检查后打包，改一行通常更快 |
| 运行速度 | 适合多做计算。要算上启动和传数据的时间 | 调库方便。首次使用要起 Node 和工作线程 |
| 内存花在哪 | Wasm 实例和线性内存 | 另有 Node 进程和每个插件的工作线程 |
| 开发机装什么 | Rust、Cargo、`wasm32-wasip1` | Node ≥ 22.12、npm。模板带 TypeScript 和 esbuild |
| 可用的库 | 能编到这个目标、只用宿主支持接口的 crate | Node 内置模块和能打进单个 ESM 文件的 JS 库 |
| 适合什么 | 常驻小工具、解析和计算 | 已有 JS 逻辑、要复用 npm 库或从第 3 版迁移 |

[English](README.en.md) · [放在哪](points.md) · [调服务](services.md) · [做设置](settings.md) · [发布](publish.md) · [从第 3 版迁移](from-v3.md)

十分钟从工具装好算起。Rust 插件直接在岛上看效果。Node 先用模拟宿主看重编结果；放进主程序跑还要主程序侧先有可用的 Node 环境。表里是选型建议，没查到同一任务的速度和内存对比实测。两种插件都交给浮屿画界面，都不用填插件权限表。

[市场](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/shell/settings/src/fresh/market.rs#L281)和[已装列表](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/shell/settings/src/fresh/plugins/row.rs#L103)都会标出「Rust 插件」或「Node 插件」。对照[编译目标](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/cli/src/package.rs#L13)、[Node 版本与依赖](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/examples/counter/package.json#L7-L12)和[工作线程的内存设置](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/sandbox/src/node/host.mjs#L222-L238)。

## 先准备两个程序

在仓库外找个空目录。下面的 `fuyu` 指新版命令行，放进 PATH。`APP` 指新版**调试版主程序的可执行文件**，`SDK` 指源码里的 `src/fuyu/sdk`，都用绝对路径。[命令行](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/cli/Cargo.toml#L10-L12)和[主程序](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/fuyu/Cargo.toml#L9-L11)都叫 `fuyu`，别把命令行传给 `--app`。没有现成命令行时，可把每条命令开头的 `fuyu` 换成 `cargo run --manifest-path "/你的路径/fuyu/src/fuyu/Cargo.toml" -p fuyu-command --`，这时还需要 Rust。

用 macOS 终端或 Bash 时先设 `SDK`、`APP` 两个变量。PowerShell 用 `$SDK`、`$APP`。需要用到路径的终端都要设变量。Rust 路线先另开终端启动主程序，退出安全模式。Node 的模拟预览不用开主程序。

**不想下载源码时**，Rust 插件这样装命令行（要先装好 Rust；开发包还没发到 crates.io）：

```sh
cargo install --git https://github.com/TixXin/fuyu fuyu-command --locked
```

之后 `fuyu plugin new` 不带 `--sdk`，生成的项目直接从这个仓库取开发包，版本记在 `Cargo.lock` 里，记得一起提交。下面命令里的 `--sdk "$SDK"` 可以去掉。Node 插件也一样不用下载源码：生成的项目从 npm 装 [`@fuyu-app/plugin`](https://www.npmjs.com/package/@fuyu-app/plugin)。

## Rust 插件

```sh
rustup target add wasm32-wasip1
fuyu plugin new rust-count --author me --sdk "$SDK"
fuyu plugin check rust-count
fuyu plugin dev rust-count --app "$APP"
```

1. 首次编好，展开岛，打开「rust-count」。点「加一」看数字变化，点「清零」重置。
2. 保持命令运行。把 `rust-count/text/zh.toml` 的 `counted = "数到"` 改成 `counted = "点击次数"`。英文界面改 `en.toml` 的同一个键。保存，等终端再次报出包路径，在原页看数字旁的字变了。
3. 按 Ctrl+C 停止监听。仍在当前开发目录执行构建和本地打包：

   ```sh
   fuyu plugin build rust-count --out out/rust-count
   fuyu plugin pack out/rust-count --out out/rust-count.fuyu
   ```

   `out/rust-count` 在源码目录外，根目录里有 `plugin.toml`、`plugin.wasm` 和 `assets/`。`out/rust-count.fuyu` 在构建目录外，已有同名文件不会覆盖。按下文交给主程序安装。

对照[计数器的界面和动作](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/cli/template/lib.rs.tmpl#L22-L34)、[文案](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/cli/template/zh.toml.tmpl#L1-L4)和[清单](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/cli/template/metadata.toml.tmpl#L1-L10)。`Cargo.toml` 的 `[package.metadata.fuyu]` 写 `runtime = "rust"`。清单省略这个键也按 Rust 读。

## Node 插件

**先用模拟宿主看效果。** [打包工具](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/cli/src/bundle.mjs#L87-L93)把 [`definePlugin`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/runtime.mjs#L388-L399) 生成的插件定义作为 `plugin.mjs` 默认导出；[桌面 Node 宿主](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/sandbox/src/node/host.mjs#L169-L185)见到 `createRuntime` 会创建实例（优先走 `turnJson`，否则调 `turn`），见到直接导出函数或 `turn` 的底层入口也能加载。不过[调试版开发换包](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/fuyu/src/engine.rs#L475-L506)只换包、不会替首次环境自动下载 Node；主程序侧还没备好 Node 时，带 `--app` 重载仍会提示「要先下载 Node」。先在本地模拟宿主里验证重编，不依赖主程序里的 Node 环境。

在开发目录执行下面几步。这个终端不要设 `FUYU_APP`，只让 `dev` 监听并重编。

```sh
fuyu plugin new node-count --author me --runtime node --sdk "$SDK"
cd node-count
npm install --ignore-scripts
fuyu plugin check
fuyu plugin dev
```

等第一次打包完成。在 `node-count` 下新建 `preview.mjs`。这里沿用 [SDK 的模拟点击](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/GUIDE.md#L479-L492)和[取按钮文字的样例](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/test/runtime.test.mjs#L79-L90)。

```js
import { page } from '@fuyu-app/plugin'
import { fake } from '@fuyu-app/plugin/fake'
import counter from './target/fuyu/node-count/plugin.mjs'

const host = fake(counter).locale('zh-CN').start()
host.show(page())
const [label] = host.texts()
host.click(page(), label)
console.log(label, host.texts()[0])
host.stop()
```

1. 另开终端，进入 `node-count`，执行 `node --watch preview.mjs`。终端应显示「已点 0 次 已点 1 次」。
2. 把 `text/zh.toml` 改成 `count = "累计 {n} 次"`。保存后 `dev` 会重编。预览重新加载时应显示「累计 0 次 累计 1 次」。若目录替换后监听中断，执行 `node preview.mjs` 重看。每次预览都是新实例。
3. 在两个终端按 Ctrl+C。回到开发目录，从当前工作目录执行构建和本地打包：

   ```sh
   cd ..
   fuyu plugin build node-count --out out/node-count
   fuyu plugin pack out/node-count --out out/node-count.fuyu
   ```

   `out/node-count` 在源码目录外，根目录里有 `plugin.toml`、`plugin.mjs`、`assets/` 和 `THIRD_PARTY_NOTICES`。`out/node-count.fuyu` 在构建目录外，已有同名文件不会覆盖。按下文可打开该包核对安装提示；装好后能否首次启动，仍取决于主程序侧的 Node 环境是否已就绪或能否按需完成准备。

**想在真岛上看一次 Node 换包**，等主程序侧已有可用的 Node 后，可以直接对上面的 `node-count` 执行 `fuyu plugin dev node-count --app "$APP"`；想跳过 npm 依赖单独验证宿主通信，也可以用[源码里的底层计数样例](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/sandbox/tests/node/counter/plugin.mjs#L3-L23)。把源码中 `src/fuyu/app/sandbox/tests/node/counter` 整个复制到开发目录，别改原件。该样例直接导出 `turn`，不走 `createRuntime`。

- 主程序正常接入市场后，[只用市场管理并校验的 Node](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/fuyu/src/engine.rs#L223-L239)，这时设 `FUYU_NODE_PATH` 不会覆盖它；需先让主程序备好 Node。只有在市场未接管运行环境的调试启动下，调试版才会读取 `FUYU_NODE_PATH`，并[要求 Node 可执行文件的绝对路径](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/sandbox/src/node/mod.rs#L136-L172)：先退出已开的主程序，macOS 在终端用 `FUYU_NODE_PATH="$(command -v node)" "$APP"` 启动，Windows PowerShell 先执行 `$env:FUYU_NODE_PATH = (Get-Command node.exe).Source`，再执行 `& $APP`。
- 在开发目录另开终端，macOS 用 `"$APP" --dev-plugin "$PWD/counter"`，Windows PowerShell 用 `& $APP --dev-plugin "$PWD/counter"`。[调试版接收包目录](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/fuyu/src/start.rs#L126-L132)。打开「计数」，点一下。把副本 `plugin.mjs` 第 13 行的「已点」改成「累计」，保存，再执行一次同一条换包命令。这里要手动通知，主程序不用重启。
- 要把这份独立样例打成 `.fuyu` 试装，先核对目录是否满足打包清单：原测试目录把 `icon.svg` 放在根目录，且 [`plugin.toml`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/sandbox/tests/node/counter/plugin.toml#L1-L8) 没写 `categories`，直接 `pack` 会被拦下。先在副本里建 `counter/assets/`，把 `counter/icon.svg` 移到 `counter/assets/icon.svg`，再把 `counter/plugin.toml` 的 `icon` 改成 `"assets/icon.svg"` 并补一行 `categories = ["tools"]`。在开发目录执行 `fuyu plugin check counter` 通过后，执行 `fuyu plugin pack counter --out counter.fuyu`（输出在 `counter` 外，已有文件不覆盖），打开后确认提示里的 id 是 `@demo/counter`。

对照[按钮和计数](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/examples/counter/src/index.ts#L5-L13)、[文案](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/examples/counter/text/zh.toml#L1)和[清单](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/examples/counter/package.json#L1-L23)。Node 必须在 `package.json` 写 `"type": "module"`，在 `fuyu` 里写 `"runtime": "node"`。

## 从文件装

用 [`fuyu plugin pack`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/cli/src/pack.rs#L47-L68) 把 `build` 生成的目录打成 `.fuyu`，不要手工压 ZIP 或改扩展名。`--out` 必须指向[构建目录外的 `.fuyu` 新文件](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/cli/src/pack/archive.rs#L23-L52)，父目录要先建好，已有文件不会被覆盖。构建目录根目录必须有 `plugin.toml` 和与 `runtime` 对应的唯一入口：Rust 插件用 `plugin.wasm`（`runtime` 省略或写 `"rust"`，最多 1 MiB），Node 插件写 `runtime = "node"` 并用 `plugin.mjs`（最多 5 MiB）；图标和静态资源放 `assets/`，不能混入源码目录、`node_modules`、脚本、可执行程序或签名文件。`pack` 只做离线校验与封包（成包最多 20 MiB），不编译、不运行插件，也不签名或上传，生成的是**本地未审核包**；第三方不能用 `@fuyu/` 官方前缀，且 `pack` **暂不支持纯资源包**（只有主题、字体、音效、吉祥物而无代码入口的包沿用原方式）。详见[入口与纯资源包检查](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/cli/src/pack.rs#L116-L152)、[宿主读入口](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/kernel/src/package.rs#L111-L142)和[检查、打包和发布](publish.md#打出本地未审核包)。

用系统的「打开方式」选新版主程序，或在终端把 `.fuyu` 的绝对路径作为参数传给主程序（macOS 用 `"$APP" "$PWD/out/rust-count.fuyu"`，Windows PowerShell 用 `& $APP "$PWD\out\rust-count.fuyu"`）。岛上弹出提示时，逐项确认**标题、`id`、插件类型（「Rust 插件」或「Node 插件」）、版本号（同一 `id` 已调试或已安装时会问要不要替换）、Node 插件的运行环境提示，以及「本地文件未审核，请确认来源可信」**，只装来源可信的包，再点「装上」。安全模式下装好会保持停用；Node 插件在市场已启动时会尝试按需准备 Node，离线、市场未启动或准备失败时仍可能无法安装或首次启动。装好且运行环境就绪后，可在岛上打开插件页再点一次验证。见[读包](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/fuyu/src/offer.rs#L127-L151)、[预览与确认项](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/fuyu/src/offer/preview.rs#L62-L116)和[安装确认](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/fuyu/src/offer.rs#L229-L253)。

**保存后没变化？** 先看终端有没有报错，再核对界面语言。省略 `--app` 且没设 `FUYU_APP` 时只重编。[监听器](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/cli/src/dev.rs#L183-L209)会把成功的包交给主程序，[正式版和安全模式跳过换包](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/fuyu/src/engine.rs#L475-L506)。看到「要先下载 Node」时，说明主程序侧还没有可用的 Node：开发换包不会自动下载 Node，[主程序接入市场后](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/fuyu/src/engine.rs#L223-L239)也只用市场管理并校验的 Node（`FUYU_NODE_PATH` 仅在市场未接管运行环境的调试启动下生效）。
