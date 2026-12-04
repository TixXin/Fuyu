# 插件开发调试：别家怎么做、浮屿缺什么

> 日期：2026-12-03。问题：群里有人反馈第三方作者调试浮屿插件不方便，全网看别家插件平台怎么支持开发调试，盘点浮屿现有能力，给出缺口和要做的事。范围：VS Code、Raycast、Obsidian、uTools、Quicker、Chrome MV3、Figma、Stream Deck、Tauri、Electron、Zed 的官方开发文档（来源见文末）；浮屿仓库 `packages/plugin-cli/`、`packages/plugin-base/src/host/`、`docs/plugins/`、`src-tauri/src/plugin_kernel/`，并用脚本实测了开发插件的热重载。相关任务：E89（issue 见任务文件）。

## 结论

**原始反馈没找到原话。** 查过的地方：浮汐整理好的 49 条群反馈（`fuxi-fb list --days 90`，逐条 `show` 搜「调试 / 开发者 / 控制台 / 热重载 / 插件日志」）没有这一条；GitHub issue 和 Discussions 按「调试、debug、devtools、日志、热重载」搜，只有内核任务，没有作者提的；机房上浮汐的原始聊天库这次会话没有权限读（`ssh jifang` 被拦）。所以按「第三方作者在正式版浮屿上调试自己的插件」这个需求来做。

**实测发现一个真问题：正式版浮屿里，`fuyu-plugin dev` 改了代码后插件的宿主部分不会重新加载。** 文档（`first-plugin.md`「改了自动重新构建，浮屿跟着重新加载」）和官方插件 skill 都说会。用宿主进程脚本实测（2026-12-03，`node packages/plugin-base/src/host/main.mjs --watch`，开发插件登记在 `plugins.yml`，反复改 `dist/host.js` 8 秒）：

| 宿主启动方式 | 构建产物在数据目录外（`fuyu-plugin dev` 的默认 `build/package`） | 产物在数据目录里 |
|---|---|---|
| 正式版（`--watch`，无 `--dev`） | 不重载 | 不重载 |
| 开发版（`--dev --expose-internals`） | 不重载 | 重载 |

原因：正式版不开 Cordis 的 HMR；开发版的 HMR 只盯数据目录（`DEV_WATCHED` 以 `plugins-v3/` 为根），而 `dev` 的产物在插件自己的文件夹里。`plugins.yml` 内容没变，宿主也不会重读。作者只能重启浮屿或在插件页关开一次。

**第二大缺口：作者看不到自己插件的日志。** 宿主把插件的 `console.*` 转到自己的标准错误，Rust 那边 `eprintln!` 掉（`plugin_kernel/mod.rs` 的 `Event::Stderr`），正式版没有控制台；宿主里有 200 条的日志缓冲（`host/logs.mjs`），只拿来给插件页拼「启动失败」的原因。正式版也没有 WebView 开发者工具。别家 11 个平台里 9 个能在终端或 DevTools 里实时看日志。

**推荐做的事**（按价值排，前四项本次做完，后面的建了任务）：

| # | 做什么 | 对应别家的做法 | 本次 |
|---|---|---|---|
| 1 | 修好开发插件的热重载：宿主盯开发插件的产物，变了就换新地址重新导入，正式版和开发版都生效 | Raycast `ray develop`、Figma Hot reload、Obsidian Hot-Reload、Stream Deck `streamdeck restart` | 做 |
| 2 | `fuyu-plugin dev` 终端里实时出这个插件的日志、报错和状态（运行中 / 启动失败和原因 / 重新加载） | Raycast、Stream Deck、Tauri、Zed：开发时日志直接进终端 | 做 |
| 3 | 新命令 `fuyu-plugin logs`：没开着 `dev` 时也能翻最近的日志，`--follow` 跟着看 | Zed `open log`、Stream Deck 的日志文件 | 做 |
| 4 | `fuyu-plugin dev --inspect`：给正在跑的插件宿主打开 Node 调试口，用 Chrome `chrome://inspect` 或 VS Code 附加打断点 | Electron `--inspect`、VS Code 扩展宿主、Raycast 连 Node 调试器 | 做 |
| 5 | 文档「调试插件」一页：日志、报错、断点、界面在 `preview --watch` 里用浏览器 DevTools 调、示例数据模拟、访问记录看权限和网络 | 各家都有 Debugging 一页 | 做 |
| 6 | 窗口侧（岛上页面、设置页）插件代码的 `console` 和未捕获错误也进同一份开发日志 | Chrome 扩展的 Errors 页、Raycast 错误遮罩 | 任务 E89.1 |
| 7 | 设置 → 插件里开发插件一行加「日志」和「重新加载」，出错时红点 | Chrome `chrome://extensions` 的 Errors 按钮和刷新按钮 | 任务 E89.2 |
| 8 | 插件数据检查器：`fuyu-plugin data` 看、清插件的数据目录和设置，重置成刚装好的样子 | Chrome DevTools 的 Extension Storage、Obsidian 建议用空 vault | 任务 E89.3 |

**为什么这样排：** 1 是 bug，不修的话 2–5 都白搭，作者每改一行要重启浮屿。2、3 补的是「看日志」这个几乎所有平台都有的基本功，而且不用改 Rust、不用发新的窗口代码：宿主写文件、命令行读文件，老版本浮屿配新命令行时命令行能提示「这个版本的浮屿还不写开发日志」。4 只要命令行和宿主各几行（Node 自带 `process._debugProcess`），断点调试是 VS Code、Electron、Raycast 的标配。6、7 要改窗口侧的插件桥和设置窗口，是内核线（E88.3）的文件，改动面大，单独做。8 有用但不是缺口里最痛的。

**刻意没做的：** 不给正式版打开 WebView 开发者工具（Tauri 正式版关着 devtools，打开要改 Rust 特性并影响所有用户）；界面部分用 `fuyu-plugin preview --watch` 在真浏览器里调，那里有完整的 DevTools，示例数据就是模拟数据，这条路已经有了，只是文档没讲。不做专门的网络、权限面板：别家也都没有，靠 DevTools 和越权时的明确报错；浮屿已有插件详情里的访问记录（E88.3.1）。

## 详细

### 别家怎么做

| 平台 | 热重载 | 日志去向 | 断点调试 | 错误怎么呈现 | 开发开关、沙箱、模拟 | 特色检查器 |
|---|---|---|---|---|---|---|
| VS Code | Developer: Reload Window；watch 由模板提供 | Output 面板（OutputChannel，可分级的 LogOutputChannel）、Debug Console | F5 启动 Extension Development Host，launch.json 里 `extensionHost` 类型直接打断点 | 通知；Webview 的错误在 Toggle Developer Tools 里 | `--profile-temp`、`--disable-extensions` 得到干净环境 | Webview 开发者工具 |
| Raycast | `ray develop` 存盘自动重载 | 终端实时输出 | VS Code 插件连 Node 调试器 | 错误遮罩（开发态带堆栈、跳源码）；构建失败图标变红并保留上次成功的构建 | `environment.isDevelopment` | React DevTools（⌘⌥D） |
| Obsidian | `npm run dev` 监听构建，手动关开插件；社区 Hot-Reload 插件自动关开 | DevTools 控制台（Ctrl+Shift+I） | DevTools Sources | Notice 提示 | 官方建议用空 vault 开发 | 控制台里 `app.plugins.plugins[id]` |
| uTools | `plugin.json` 的 `development.main` 指向 Vite，HMR | 插件自己的 DevTools | DevTools | 控制台 | `utools.isDev()`；开发者工具安装 | 无 |
| Quicker | 官方没有开发文档；社区资料提到调试运行 | 调试运行的执行日志（每步输入、输出、耗时，未核实） | 调试运行 | 调试输出 | 无 | 无 |
| Chrome MV3 | 扩展页刷新按钮、`runtime.reload()` | 每个上下文各自的 DevTools（service worker 单独检查） | DevTools | Errors 按钮变红，有错误列表；清单错误弹窗 | 打开 DevTools 时 service worker 常驻 | Application 面板看、改 `chrome.storage` |
| Figma | Development 菜单的 Hot reload | 控制台（Plugins → Development → Open Console） | `debugger;`，要开 Developer VM | 控制台；越权域名报 CSP 错误 | `devAllowedDomains` 只在开发时放行 localhost | 控制台里求值 `figma.currentPage` |
| Stream Deck | `npm run watch` 重建后 `streamdeck restart` | `streamDeck.logger` 分级，同时进终端、控制台和轮转的日志文件 | `streamdeck dev` 后 VS Code 连 Node；属性面板在 `localhost:23654` | 日志 | `streamdeck dev` 开关开发者模式 | 无 |
| Tauri | `tauri dev` | Rust 进终端；WebView 用各平台 inspector | LLDB / GDB；WebView DevTools | 终端、`RUST_BACKTRACE` | `tauri::is_dev()` | 官方推 CrabNebula DevTools |
| Electron | 无官方 | 主进程进终端，渲染进程 DevTools | `--inspect` / `--inspect-brk`（9229），`chrome://inspect` 连 | 无官方 | 无 | 无 |
| Zed | Install Dev Extension | `zed: open log`、`--foreground` | 无文档 | 日志 | 开发扩展覆盖已装的同名扩展并标出 | 无 |

**共通做法**，按普遍程度：

1. 复用 Chromium DevTools 当控制台、断点和网络面板（9/11）。平台很少自己做网络或权限面板。
2. 监听重建后只重载插件，不重启宿主（Raycast、Figma、Stream Deck、Hot-Reload、uTools、Chrome）。
3. 开发版和正式版分开：有开发态判断，开发安装和商店安装分开，开发态才放宽权限。
4. 开发时日志直接流到终端（Raycast、Stream Deck、Tauri、Zed），正式态降成文件或关掉。
5. 报错在宿主界面上有显眼的入口（Raycast 错误遮罩、Chrome 红色 Errors 按钮），最好带堆栈；构建失败时保留上一个能用的版本。
6. 隔离的开发环境（独立窗口、临时 profile、空 vault、开发版覆盖正式版）。
7. 按插件分级的日志对象，宿主里统一调级（Stream Deck logger、VS Code LogOutputChannel）。
8. 存储、状态检查器（Chrome Extension Storage、React DevTools），只有少数平台有。

### 浮屿现有的

| 能力 | 在哪 | 对作者够不够 |
|---|---|---|
| `fuyu-plugin dev`：构建、登记成 `source: dev`、改了重新构建 | `packages/plugin-cli/src/dev.mjs` | 重新构建有，**浮屿不重新加载**（见上）；终端里只有「rebuilt」，看不到插件跑得怎样 |
| `fuyu-plugin preview --watch`：不装浮屿在浏览器里点岛上页面，示例数据应答调用 | `packages/plugin-cli/src/preview/` | 界面调试够用：真浏览器有 DevTools、改了自动刷新。文档没把它当调试工具讲 |
| `fuyu-plugin shots`、示例数据 `shots/sample.ts` | `docs/plugins/screenshots.md` | 就是模拟数据，能推事件 |
| `fuyu-plugin check` | 清单、试构建、审核扫描 | 静态检查够用 |
| 设置 → 插件：状态、启动失败原因、CPU、定时器、监听器、未声明的服务和网络、安全模式、二分排查 | `src/windows/settings/`、`host/status.mjs` | 能看到「失败了」和一段错误，看不到插件自己打的日志 |
| 插件详情的访问记录（服务、域名、路径、程序） | E88.3.1 | 看权限和网络够用 |
| `pnpm lab` 实验台、`pnpm plugin:dev` | 仓库内部 | 只给浮屿自己的开发者，第三方用不到 |
| 宿主日志缓冲（200 条）、`log` 通知（只转 warn / error） | `host/logs.mjs`、`host/main.mjs` | Rust 只 `eprintln!`，正式版看不到；插件的 `console.log` 进宿主标准错误后同样丢掉 |
| WebView 开发者工具 | Tauri 正式版没开 | 作者在正式版里调不了窗口侧代码 |

### 本次怎么做

- **热重载**：开发插件的宿主入口也用 `versionedUrl`（和市场包一样，按产物里每个文件的大小、修改时间算出 `?fuyu-v=` 令牌，相对导入跟着带上），宿主每 0.5 秒看一次各开发插件产物里 `package.json` 的修改时间（`fs.watchFile`，构建会先删掉整个产物文件夹，盯文件夹本身会断），变了等 0.4 秒让构建写完，再让 `plugins.yml` 重新套用一遍：地址变了，Cordis 就停掉旧的、导入新的。只在 `--watch`（浮屿一直带）的主宿主里开，没有开发插件时不盯任何文件。
- **开发日志**：宿主给每个开发插件写 `plugins-v3/dev-logs/<编码后的插件名>.jsonl`，一行一条：插件的 `console.*`（靠宿主已有的 `AsyncLocalStorage` 判断是哪个插件在跑）、`ctx.logger` 的输出、未捕获的错误、状态变化（运行中、启动失败和原因、等服务、重新加载）。只给 `source: dev` 的插件写，普通用户不落盘；超过 1 MB 换新文件。宿主自己的信息（进程号、Node 版本）写 `dev-logs/host.json`，给 `--inspect` 用。
- **命令行**：`dev` 登记后跟着读这个文件，按级别上色打印；10 秒没动静就提示「浮屿没在运行，或者这个版本的浮屿还不写开发日志」。`logs [文件夹] [--follow] [--lines <n>] [--json]` 单独读。`dev --inspect` 读 `host.json` 的进程号，调 `process._debugProcess`，打印怎么用 Chrome 和 VS Code 连。调试口开到浮屿退出为止，命令会提醒这一点。

## 来源

浮屿仓库（2026-12-03，`main` 在 b849c2ef0）：`packages/plugin-cli/src/dev.mjs`、`packages/plugin-base/src/host/{kernel,logs,main,reload,sources,versioned,status,access}.mjs`、`vendor/cordis/hmr/lib/index.js`（`_watch` 只盯 `baseDir`）、`src-tauri/src/plugin_kernel/mod.rs`、`docs/plugins/{cli,first-plugin}.md`。

外部（2026-12-03 读过的官方页面）：

- VS Code：<https://code.visualstudio.com/api/get-started/your-first-extension>、<https://code.visualstudio.com/api/working-with-extensions/testing-extension>、<https://code.visualstudio.com/api/extension-capabilities/common-capabilities>、<https://code.visualstudio.com/api/advanced-topics/extension-host>、<https://code.visualstudio.com/api/extension-guides/webview>
- Raycast：<https://developers.raycast.com/basics/debug-an-extension>、<https://developers.raycast.com/basics/create-your-first-extension>、<https://developers.raycast.com/information/developer-tools/cli>、<https://developers.raycast.com/information/developer-tools/vscode>
- Obsidian：<https://docs.obsidian.md/Plugins/Getting+started/Build+a+plugin>、<https://github.com/pjeby/hot-reload>
- uTools：<https://www.u-tools.cn/docs/getting-started/run-debug.html>、<https://www.u-tools.cn/docs/api-reference/system.html>、<https://www.u-tools.cn/docs/development/plugin-json.html>
- Chrome：<https://developer.chrome.com/docs/extensions/get-started/tutorial/debug>、<https://developer.chrome.com/docs/extensions/reference/api/runtime>
- Figma：<https://developers.figma.com/docs/plugins/debugging/>、<https://developers.figma.com/docs/plugins/plugin-quickstart-guide>、<https://developers.figma.com/docs/plugins/making-network-requests/>
- Stream Deck：<https://docs.elgato.com/streamdeck/sdk/introduction/getting-started/>、<https://docs.elgato.com/streamdeck/cli/commands/dev>、<https://docs.elgato.com/streamdeck/sdk/guides/logging>、<https://docs.elgato.com/streamdeck/sdk/guides/ui/>
- Electron：<https://www.electronjs.org/docs/latest/tutorial/debugging-main-process>
- Tauri：<https://v2.tauri.app/develop/debug/>
- Zed：<https://zed.dev/docs/extensions/developing-extensions>

只看过搜索摘要、未打开原页（未核实）：Chrome Extension Storage 面板 <https://developer.chrome.com/docs/devtools/storage/extensionstorage>；Quicker 社区问答 <https://www.getquicker.net/QA/Question/12708>；VS Code `--inspect-extensions`、LogOutputChannel 调级的第三方资料。
