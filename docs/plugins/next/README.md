# 十分钟写出第一个插件

| 怎么选 | Rust 插件 | Node 插件 |
|---|---|---|
| 改完多久能看 | 要重编 Wasm，第一次还要编依赖 | TypeScript 检查后打包，改一行通常更快 |
| 运行速度 | 适合多做计算。要算上启动和传数据的时间 | 调库方便。首次使用要起 Node 和工作线程 |
| 内存花在哪 | Wasm 实例和线性内存 | 另有 Node 进程和每个插件的工作线程 |
| 开发机装什么 | Rust、Cargo、`wasm32-wasip1` | Node ≥ 22.12、npm。模板带 TypeScript 和 esbuild |
| 可用的库 | 能编到这个目标、只用宿主支持接口的 crate | Node 内置模块和能打进单个 ESM 文件的 JS 库 |
| 适合什么 | 常驻小工具、解析和计算 | 已有 JS 逻辑、要复用 npm 库或从第 3 版迁移 |

[English](README.en.md) · [放在哪](points.md) · [调服务](services.md) · [做设置](settings.md) · [发布](publish.md) · [从第 3 版迁移](from-v3.md)

十分钟从工具装好算起。Rust 插件直接在岛上看效果。Node 当前能自动重编，用模拟宿主看按钮，桌面端加载模板还有一处接口没接上。表里是选型建议，没查到同一任务的速度和内存对比实测。两种插件都交给浮屿画界面，都不用填插件权限表。

[市场](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/shell/settings/src/window/shop.rs#L202)和[已装列表](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/shell/settings/src/window/plugins.rs#L133)都会标出「Rust 插件」或「Node 插件」。对照[编译目标](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/cli/src/package.rs#L13)、[Node 版本与依赖](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/examples/counter/package.json#L7-L12)和[工作线程的内存设置](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/sandbox/src/node/host.mjs#L179-L195)。

## 先准备两个程序

在仓库外找个空目录。下面的 `fuyu` 指新版命令行，放进 PATH。`APP` 指新版**调试版主程序的可执行文件**，`SDK` 指源码里的 `src/fuyu/sdk`，都用绝对路径。[命令行](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/cli/Cargo.toml#L10-L12)和[主程序](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/fuyu/Cargo.toml#L9-L11)都叫 `fuyu`，别把命令行传给 `--app`。没有现成命令行时，可把每条命令开头的 `fuyu` 换成 `cargo run --manifest-path "/你的路径/fuyu/src/fuyu/Cargo.toml" -p fuyu-command --`，这时还需要 Rust。

用 macOS 终端或 Bash 时先设 `SDK`、`APP` 两个变量。PowerShell 用 `$SDK`、`$APP`。需要用到路径的终端都要设变量。Rust 路线先另开终端启动主程序，退出安全模式。Node 的模拟预览不用开主程序。

## Rust 插件

```sh
rustup target add wasm32-wasip1
fuyu plugin new rust-count --author me --sdk "$SDK"
fuyu plugin check rust-count
fuyu plugin dev rust-count --app "$APP"
```

1. 首次编好，展开岛，打开「rust-count」。点「加一」看数字变化，点「清零」重置。
2. 保持命令运行。把 `rust-count/text/zh.toml` 的 `counted = "数到"` 改成 `counted = "点击次数"`。英文界面改 `en.toml` 的同一个键。保存，等终端再次报出包路径，在原页看数字旁的字变了。
3. 按 Ctrl+C 停止监听。执行 `fuyu plugin build rust-count --out out/rust-count`。输出里有 `plugin.toml`、`plugin.wasm` 和 `assets/`。按下文压成 `rust-count.fuyu`，交给主程序装。

对照[计数器的界面和动作](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/cli/template/lib.rs.tmpl#L22-L34)、[文案](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/cli/template/zh.toml.tmpl#L1-L4)和[清单](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/cli/template/metadata.toml.tmpl#L1-L10)。`Cargo.toml` 的 `[package.metadata.fuyu]` 写 `runtime = "rust"`。清单省略这个键也按 Rust 读。

## Node 插件

**先用模拟宿主看效果。** [打包工具](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/cli/src/bundle.mjs#L87-L92)默认导出插件定义，要调 [`createRuntime`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/runtime.mjs#L295-L301) 才能拿到 `turn`。[当前桌面宿主](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/sandbox/src/node/host.mjs#L140-L145)却直接找函数或 `turn`。所以模板能打包，不能靠 `--app` 在岛上看热重载。

在开发目录执行下面几步。这个终端不要设 `FUYU_APP`，只让 `dev` 监听并重编。

```sh
fuyu plugin new node-count --author me --runtime node --sdk "$SDK"
cd node-count
npm install --ignore-scripts
fuyu plugin check
fuyu plugin dev
```

等第一次打包完成。在 `node-count` 下新建 `preview.mjs`。这里沿用 [SDK 的模拟点击](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/GUIDE.md#L78-L90)和[取按钮文字的样例](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/test/runtime.test.mjs#L39-L49)。

```js
import { page } from '@fuyu/plugin'
import { fake } from '@fuyu/plugin/fake'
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
3. 在两个终端按 Ctrl+C。执行 `cd ..` 回到开发目录，执行 `fuyu plugin build node-count --out out/node-count`。按下文压成 `node-count.fuyu`，可检查文件安装提示。受上面的入口差异影响，不能据此确认插件能启动。

**想在真岛上看一次 Node 换包**，可以单独用[源码里的底层计数样例](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/sandbox/tests/node/counter/plugin.mjs#L3-L23)。把源码中 `src/fuyu/app/sandbox/tests/node/counter` 整个复制到开发目录，别改原件。该样例直接导出 `turn`，与脚手架不同。

- 先退出已开的主程序。macOS 在终端用 `FUYU_NODE_PATH="$(command -v node)" "$APP"` 启动。PowerShell 先执行 `$env:FUYU_NODE_PATH = (Get-Command node.exe).Source`，再执行 `& $APP`。调试版[要求 Node 可执行文件的绝对路径](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/sandbox/src/node/mod.rs#L135-L171)。没查到主程序接通首次安装自动下载的入口。
- 在开发目录另开终端，macOS 用 `"$APP" --dev-plugin "$PWD/counter"`，PowerShell 用 `& $APP --dev-plugin "$PWD/counter"`。[调试版接收包目录](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/fuyu/src/start.rs#L126-L131)。打开「计数」，点一下。把副本 `plugin.mjs` 第 13 行的「已点」改成「累计」，保存，再执行一次同一条换包命令。这里要手动通知，主程序不用重启。
- 要从文件试装这份样例，把副本里的内容压成 `counter.fuyu`。确认提示里的 id 是 [`@demo/counter`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/sandbox/tests/node/counter/plugin.toml#L1-L8)。

对照[按钮和计数](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/examples/counter/src/index.ts#L5-L13)、[文案](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/examples/counter/text/zh.toml#L1)和[清单](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/examples/counter/package.json#L1-L23)。Node 必须在 `package.json` 写 `"type": "module"`，在 `fuyu` 里写 `"runtime": "node"`。

## 从文件装

打开刚才的输出目录。**全选里面的内容**，用系统压缩功能生成普通 ZIP，放在输出目录外。打开压缩包，第一层要直接看到 `plugin.toml`。把扩展名从 `.zip` 换成 `.fuyu`，确认末尾没有多一个 `.zip`。

用「打开方式」选新版主程序，或把文件的绝对路径作为参数传给主程序。岛上会问要不要装。同一 id 已经调试过，会问要不要替换。核对包名和版本，点「装上」。Rust 计数器和 Node 底层样例装好后再点一次。只装来源可信的包。见[读包](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/fuyu/src/offer.rs#L89-L110)和[安装确认](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/fuyu/src/offer.rs#L161-L201)。

**保存后没变化？** 先看终端有没有报错，再核对界面语言。省略 `--app` 且没设 `FUYU_APP` 时只重编。[监听器](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/cli/src/dev.rs#L183-L208)会把成功的包交给主程序，[正式版和安全模式跳过换包](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/fuyu/src/engine.rs#L425-L455)。看到「要先下载 Node」时，重新检查启动主程序时的 `FUYU_NODE_PATH`。
