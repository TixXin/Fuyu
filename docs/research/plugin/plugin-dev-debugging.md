# 插件开发调试：别家怎么做、浮屿缺什么

> 第一轮：2026-12-03。问题：群里有人反馈第三方作者调试浮屿插件不方便，全网看别家插件平台怎么支持开发调试，盘点浮屿现有能力，给出缺口和要做的事。范围：VS Code、Raycast、Obsidian、uTools、Quicker、Chrome MV3、Figma、Stream Deck、Tauri、Electron、Zed 的官方开发文档（来源见文末）；浮屿仓库 `packages/plugin-cli/`、`packages/plugin-base/src/host/`、`docs/plugins/`、`src/desktop/tauri/src/plugin_kernel/`，并用脚本实测了开发插件的热重载。相关任务：E89（issue 见任务文件）。

> 第二轮：2026-12-04。问题：E89 系列（热重载、开发日志、`logs`、`--inspect`、窗口侧日志、设置里的日志和重新加载按钮、`data`）做完以后，从各个方面再看插件开发调试还能怎么完善。范围：重新盘点仓库里作者能用的全部工具（`packages/plugin-cli`、`create-plugin`、`plugin-base/src/host`、`docs/plugins`、官方插件的测试写法）；联网看了第一轮没看的方面：给作者的测试工具（VS Code、Koishi、Cordis、Grafana、JetBrains、WordPress、Obsidian 社区）、兼容和迁移（JetBrains Verifier、Raycast `ray migrate`、Grafana `create-plugin update`、Obsidian `versions.json`）、静态审核（Obsidian ESLint 和每版本扫描、Stream Deck `validate`、WordPress Plugin Check）、AI 辅助开发（llms.txt、文档 MCP、Next.js / Expo / Grafana / Obsidian 模板里的 AGENTS.md、Chrome DevTools for agents、Tauri MCP）、宿主内检查器（Home Assistant 开发者工具、Koishi 沙盒、`@cordisjs/insight`、CrabNebula DevTools、Angular 注入树）、发布后的反馈（Raycast、JetBrains、Chrome Web Store）。来源在文末「第二轮来源」。

## 第二轮结论（2026-12-04）

**先修两处：作者现在就会碰到的问题。**

1. **脚手架新建的项目装不进任何一版浮屿。** `packages/create-plugin/src/versions.mjs:7` 写死 `ENGINE = ">=0.4.0"`（2026-11-15 建模板时以为第 3 版随 0.4.0 发），现在浮屿是 `0.3.16-beta.2`，semver 上 0.3.x 不满足 `>=0.4.0`。`dev` 时宿主对 `source: dev` 跳过 engines 检查，所以作者开发时看不出来，打包上架后所有用户都装不上。`docs/plugins/package.md` 的示例也写 `>=0.4.0`。
2. **E89 的调试能力还没到作者手里。** npm 上的 SDK 还是 2.2.0，`logs`、`data`、`--inspect`、窗口侧日志都在 `changelog.md`「下一版（未发布）」里；模板的 `AGENTS.md` 和 `.claude/skills/fuyu-plugin/SKILL.md` 没提这几个命令，也没指向 `debugging.md`；npm 包 README 的命令表缺 preview、shots、icon、publish、logs、data；`cli.md`「待补」里还挂着已做完的窗口侧日志。

**之后的方向，按价值排：**

| # | 方向 | 现在缺什么 | 要做的 | 参照 | 优先级 |
|---|---|---|---|---|---|
| 1 | AI 当开发者 | 模板里有 AGENTS.md，但老项目拿不到更新；agent 只能读文档，看不到插件跑得怎样；`fuyu-plugin mcp` 只给 Local API，和写插件无关 | ① AGENTS.md 加「受管区块」，`dev` 启动时按当前 SDK 写回，区块外归作者，指向 `node_modules/fuyu-plugin/docs/`（与已装版本一致的文档）；② 开发用的 agent 工具：读日志、看状态和「为什么没启动」、重新加载、截图（复用 shots）、调服务、发事件，命令行和 MCP 各一份，只在 dev 插件上开放；③ 文档站出 `llms.txt`、`llms-full.txt` 和每页 `.md`；④ `check` 的每条报错有编号，带文档链接和修法 | Next.js 受管 AGENTS.md（Vercel 自测通过率 100%，单给 skill 最高 79%）、Grafana「先脚手架再交给 AI」、Next.js `/_next/mcp`、Chrome DevTools for agents（MCP 和命令行并出）、Raycast / Stripe / Cloudflare 的 llms.txt | 高 |
| 2 | 测试 | 作者基本没有测试工具：没有模拟 ctx、假服务、假时钟，模板没有 `test` 脚本；`fuyu-plugin/host` 的 `startHost` 说是「集成测试宿主」但没有用法；官方插件的测试在仓库根 `tests/unit/`，至少 6 个文件各手写一份 `fakeContext` | `fuyu-plugin/testing`：在内存里起 Cordis 上下文，挂假的存储、设置、通知、`fetch`、`clients`、`windows`、时钟；`await host.idle()` 等异步收尾；`expectStatus`、`expectNotified` 这类断言。`fuyu-plugin test` 用 `node --test` 跑 `tests/`，模板带一个示例测试。官方插件的测试改用它，顺便删掉 6 份手写的 fakeContext | Koishi `@koishijs/plugin-mock`（`client.shouldReply`、内存数据库），VS Code `@vscode/test-cli`；Cordis 自己没有对外的测试工具，这块是空白 | 高 |
| 3 | 「为什么没启动」和依赖图 | 用了旧浮屿上没有的服务，插件一直显示 `waiting for …`，不说原因；看不到谁依赖谁 | `fuyu-plugin diag [插件]` 和设置里插件详情的「诊断」：缺哪个服务、提供方是否装了或挂了、engines 不满足、配置不合格、权限被拒，每条带修法。依赖图照 `@cordisjs/insight` 的算法：节点是 fiber，按状态上色，实线是父子，虚线是 inject | OSGi `diag`、`@cordisjs/insight`（已适配 Cordis 4 的 Fiber，宿主 `status.mjs` 已经订阅了它用的 `internal/status`、`internal/plugin`）、Angular DevTools 注入树 | 高 |
| 4 | 兼容和演进 | 不知道每个服务、插槽、ctx 方法从哪版浮屿开始有；`check` 不拿用到的接口去核对 `engines.fuyu` 的下限；没有弃用提示；实验接口转正靠 `check.mjs` 里手写的 `GRADUATED` 名单；没有升级已有项目的命令 | ① 接口表加 `since`、`experimental`、`deprecated`，`.d.mts` 的 JSDoc 同步写 `@since`、`@deprecated`，`check` 据此报「用到的 X 要浮屿 ≥ Y，你的下限是 Z」，`GRADUATED` 名单由接口表生成；② dev 插件也检查 engines，只警告不拒绝；③ `fuyu-plugin upgrade`：升 SDK、刷新模板受管的文件、按顺序跑迁移，工作区不干净就拒绝 | JetBrains `@ApiStatus` 和 Plugin Verifier、Grafana `create-plugin update --commit`、Raycast `ray migrate`、Obsidian `versions.json`、Chrome `minimum_chrome_version` | 高（①），中（②③） |
| 5 | 运行时调试台 | 能看日志、断点，但不能手动触发：想看插件对「剪贴板变了」「Agent 进入等待」怎么反应，只能真去做一遍 | dev 插件专用：`fuyu-plugin call <服务.方法> --json`、`fuyu-plugin emit <事件> --data`、`fuyu-plugin trigger <场景>`（预置剪贴板变化、Agent 状态、岛展开收起等，`--set path=value` 改字段）；调用记录写进 dev-logs，终端 `dev --calls` 看谁调了什么、耗时多少、有没有报错 | Home Assistant 开发者工具的 Actions 和 Events 页、Stripe `stripe trigger --override`、M365 Agents Playground 的 Mock an Activity、CrabNebula 的 IPC 调用瀑布图 | 中 |
| 6 | 界面开发 | `preview` 和 `shots` 只覆盖岛上页面和收起条，设置分节、提醒、独立窗口都预览不了；外观只有默认的一套 | `preview` 补设置分节和提醒；加深浅、中英、窄宽三组开关，`shots --matrix` 一次截全组合，对上「窄窗口不溢出」这条硬规则 | Storybook globals 和 toolbar、Chromatic modes | 中 |
| 7 | 性能 | 设置页有累计 CPU、`apply` 耗时、计时器和监听器个数；dev 终端看不到；剖析只能自己摸索 `--inspect`；按插件分的内存在单宿主进程里拿不到 | `dev` 终端出启动耗时、慢调用（单次同步超过 50 ms）和事件循环卡顿；`debugging.md` 加一节用 `--inspect` 录 CPU profile；启动时间线（每个插件从加载到运行的耗时） | VS Code Running Extensions、Obsidian 启动计时和 load-time 指南、Figma「冻结插件」 | 中 |
| 8 | CI 和审核规则 | 模板没有 CI；审核规则散在 `check` 和市场 CI 里，作者只有跑一遍才知道 | 模板生成 GitHub Actions：typecheck、lint、test、check，推 tag 后打包签名并 `publish --dry-run`；模板里的 ESLint 规则抽成 `eslint-plugin-fuyu`，和审核用同一份规则 | JetBrains 插件模板、Obsidian 发布工作流和 `eslint-plugin-obsidianmd`、Stream Deck `validate`；Obsidian 的教训是规则不公开时作者只能推一版才知道哪里挂 | 中 |
| 9 | 隔离开发环境和跨机调试 | 作者在主力数据上开发；Mac 上调 Windows 浮屿里的插件没有现成做法 | 文档写清「用 `dev --data-dir` 单独一份数据开发」；`--inspect` 只绑 127.0.0.1，文档给出 `ssh -L 9229:localhost:9229` 的做法 | Obsidian「不要在主 vault 开发」、Node 调试文档、VS Code `--profile-temp` | 低 |
| 10 | 发布后的反馈 | 作者不知道自己的插件在用户那里有没有出错、有多少人在用 | 插件出错回传给作者（去掉敏感信息，按插件聚合出现次数、受影响人数、堆栈、版本）；测试版渠道（市场版本加 `channel: beta`，用户按插件订阅）；作者看下载和版本分布 | Raycast 扩展错误报告、JetBrains Exception Analyzer、VS Code `isTelemetryEnabled` 规则、VS Code 预发布版、Chrome 灰度 | 低，要你定 |

**为什么这样排：** 1、2、3 是作者每天写插件都要用的。1 对浮屿尤其划算：`first-plugin.md` 已经把「让 AI 来写」当成正式路线，模板也带了 AGENTS.md 和 skill，再补上「看得到运行结果」和「文档随版本更新」就是闭环。2 是唯一一块从零开始的空白，而且官方插件自己就需要它。3 直接解决「一直 waiting」这个最费解的现象，依赖图的数据宿主已经有了。4 的 ① 和 P0 的 engines 错误是同一类问题：现在是靠人记版本。5–8 是锦上添花，单项小，可以拆给不同会话。10 要服务器、隐私声明和市场后台，牵扯面最大，要你先定做不做、做到哪一步。

**仍然不做的：** 正式版不打开 WebView 开发者工具（理由同第一轮）；不做专门的网络和权限面板，访问记录（E88.3.1）加上第 5 项的调用记录已经够用。新增一条：不做官方 UI 组件工作台的独立产品（VS Code 的 Webview UI Toolkit 2025 年弃用归档，给生态的 UI 套件要长期维护），矩阵预览放进现有的 `preview`。

**建议的分批：**

- 第一批（小，马上做）：修 engines 默认值，并让 `check` 在 engines 下限高于最新正式版时报错；发一版 npm SDK；模板 AGENTS.md、SKILL.md、npm README、`cli.md` 跟上 E89。
- 第二批：方向 1 的 ①②、方向 2、方向 3。三项互不依赖，可以三个会话并行。
- 第三批：方向 4–8。
- 方向 10 等你定。

**落地（2026-12-04）：** 用户定「都做，按推荐来」，建了 [E92](/docs/tasks/0-archive/E/E92.md)（#1440），方向 1–9 当天全部提交到本地 `main`，方向 10 没做。

| 方向 | 任务 | 提交 |
|---|---|---|
| 先修的两处 | E92.1（#1441） | 300b361c5 |
| 2 测试 | E92.2（#1442） | a2c1bb3e5、ddd8eea0c、9200a1ae5 |
| 3 为什么没启动 | E92.3（#1443） | e3debad13 |
| 1 AI：受管区块、llms.txt、报错编号 | E92.4（#1444） | 4c26ef54d |
| 4 兼容：接口版本表、`upgrade` | E92.5（#1445） | e8dfdd95d |
| 5 运行时调试台 | E92.6（#1446） | d46af568c |
| 6 界面预览矩阵 | E92.7（#1447） | cf15e3657 |
| 7 开发时的性能 | E92.8（#1448） | 4f75db3ce |
| 8 CI 模板和 ESLint 规则 | E92.9（#1449） | 8117e06d7 |
| 1 AI：开发用 MCP 工具 `dev-mcp` | E92.10（#1450） | 2e687cdf9 |
| 官方插件改用共享 ESLint 规则 | E92.12（#1457） | 见任务 |
| SDK 2.3.0 | E92.11（#1451） | b0d6726c6，合入后打 `sdk-v2.3.0` 标签发布 |

方向 9 的文档部分（单独数据目录、`ssh -L`）随 E92.1 写进了 `debugging.md`。

## 第一轮结论（2026-12-03）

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
| 设置 → 插件：状态、启动失败原因、CPU、定时器、监听器、未声明的服务和网络、安全模式、二分排查 | `src/desktop/ui/windows/settings/`、`host/status.mjs` | 能看到「失败了」和一段错误，看不到插件自己打的日志 |
| 插件详情的访问记录（服务、域名、路径、程序） | E88.3.1 | 看权限和网络够用 |
| `pnpm lab` 实验台、`pnpm plugin:dev` | 仓库内部 | 只给浮屿自己的开发者，第三方用不到 |
| 宿主日志缓冲（200 条）、`log` 通知（只转 warn / error） | `host/logs.mjs`、`host/main.mjs` | Rust 只 `eprintln!`，正式版看不到；插件的 `console.log` 进宿主标准错误后同样丢掉 |
| WebView 开发者工具 | Tauri 正式版没开 | 作者在正式版里调不了窗口侧代码 |

### 本次怎么做

- **热重载**：开发插件的宿主入口也用 `versionedUrl`（和市场包一样，按产物里每个文件的大小、修改时间算出 `?fuyu-v=` 令牌，相对导入跟着带上），宿主每 0.5 秒看一次各开发插件产物里 `package.json` 的修改时间（`fs.watchFile`，构建会先删掉整个产物文件夹，盯文件夹本身会断），变了等 0.4 秒让构建写完，再让 `plugins.yml` 重新套用一遍：地址变了，Cordis 就停掉旧的、导入新的。只在 `--watch`（浮屿一直带）的主宿主里开，没有开发插件时不盯任何文件。
- **开发日志**：宿主给每个开发插件写 `plugins-v3/dev-logs/<编码后的插件名>.jsonl`，一行一条：插件的 `console.*`（靠宿主已有的 `AsyncLocalStorage` 判断是哪个插件在跑）、`ctx.logger` 的输出、未捕获的错误、状态变化（运行中、启动失败和原因、等服务、重新加载）。只给 `source: dev` 的插件写，普通用户不落盘；超过 1 MB 换新文件。宿主自己的信息（进程号、Node 版本）写 `dev-logs/host.json`，给 `--inspect` 用。
- **命令行**：`dev` 登记后跟着读这个文件，按级别上色打印；10 秒没动静就提示「浮屿没在运行，或者这个版本的浮屿还不写开发日志」。`logs [文件夹] [--follow] [--lines <n>] [--json]` 单独读。`dev --inspect` 读 `host.json` 的进程号，调 `process._debugProcess`，打印怎么用 Chrome 和 VS Code 连。调试口开到浮屿退出为止，命令会提醒这一点。

## 来源

浮屿仓库（2026-12-03，`main` 在 b849c2ef0）：`packages/plugin-cli/src/dev.mjs`、`packages/plugin-base/src/host/{kernel,logs,main,reload,sources,versioned,status,access}.mjs`、`vendor/cordis/hmr/lib/index.js`（`_watch` 只盯 `baseDir`）、`src/desktop/tauri/src/plugin_kernel/mod.rs`、`docs/plugins/{cli,first-plugin}.md`。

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

## 第二轮详细（2026-12-04）

### 浮屿现状盘点

| 方面 | 现状 | 在哪 |
|---|---|---|
| 命令行 | build、pack、check（`--market`、`--strict`、`--json`）、icon、preview（`--watch`、`--png`）、shots、review、keygen、sign、dev（`--inspect`、`--once`、`--clean`、`--data-dir`）、logs、data、publish（`--dry-run`、`--out`）、mcp（Local API，和写插件无关） | `packages/plugin-cli/src/cli.mjs` |
| 脚手架 | 一套计时器模板：宿主、岛上页面、设置页、示例数据、strict 的 tsconfig、ESLint（禁裸 `setTimeout`、`addEventListener`、注入样式）、`AGENTS.md`（262 行）、`CLAUDE.md`、`.claude/skills/fuyu-plugin/SKILL.md`。没有测试、没有 CI、没有升级命令 | `packages/create-plugin/` |
| 测试 | 作者侧没有。官方插件测试在仓库根，靠各自手写的 fakeContext 和替换 `globalThis.fetch` | `tests/unit/plugin/official-plugins-v3.test.mjs`、`tests/unit/e66-*.test.mjs` 等 |
| 类型和文档 | 手写 `.d.mts`，没有生成的 API 参考；VitePress 文档站只有中文，没有 `llms.txt`；npm 包里带一份 `docs/` | `packages/plugin-base/src/index.d.mts`、`docs/plugins/` |
| 兼容 | `engines.fuyu` 必填，市场按它挑版本，宿主按它校验（dev 插件跳过）；服务和插槽靠名字里的 `/v1` 区分；没有 `since` 记录，没有弃用提示 | `packages/plugin-manifest/src/manifest.mjs`、`packages/plugin-market/src/select.mjs`、`packages/plugin-base/src/host/sources.mjs` |
| 预览和截图 | 只覆盖 `island.page/v1`、`island.collapsed/v1`，宿主部分不跑，外观只有默认值 | `packages/plugin-cli/src/preview/`、`docs/plugins/screenshots.md` |
| 性能 | 插件详情有累计 CPU、`apply` 耗时、计时器、监听器、连接数、错误数；诊断页有宿主进程的内存和 CPU、按插件排序；设置里有安全模式和插件二分 | `src/desktop/ui/windows/settings/PluginDetailTabs.tsx`、`PluginDiagnosticsPage.tsx`、`pluginBisect.ts`、`packages/plugin-base/src/host/usage.mjs` |
| VS Code 扩展 | 只处理 `vscode://tixxin.fuyu/focus` 链接，把 agent 会话的终端切到前面，和写插件无关 | `packages/vscode-extension/` |
| 其他毛糙处 | `--inspect` 在 Windows 打包的 Node 上没验过；`migrate-from-v2.md` 对照表都是「待补」；换签名密钥「待补」；文档中文而 AGENTS.md 和命令行输出是英文 | E89 交接、`docs/plugins/cli.md` |

### 别家：测试和兼容

| 平台 | 测试 | 兼容和迁移 |
|---|---|---|
| VS Code | `@vscode/test-cli` 加 `@vscode/test-electron`，`.vscode-test.mjs` 里可以同时配几个 VS Code 版本（`stable`、`insiders`、具体版本号），CI 三平台矩阵加 xvfb | `engines.vscode`；`vsce publish --pre-release` 出预发布版 |
| Koishi | `@koishijs/plugin-mock`：`app.mock.client(userId, channelId)` 的 `receive`、`shouldReply`、`shouldNotReply`，`mock.receive(event)` 发事件，内存数据库。文档自己写明异步监听和没 await 的操作断言可能不准 | — |
| Cordis | 没有对外的测试工具；仓库内部用 vitest 假时钟和不导出的 `MockLoader` | — |
| Grafana | `@grafana/plugin-e2e`（Playwright 夹具、页面模型、axe 无障碍扫描），CI 用 `e2e-version` 生成 Grafana 版本矩阵，每个版本起一个 Docker | `create-plugin update --commit` 按顺序跑迁移；`is-compatible` 用类型比对插件和最新 SDK；`bundle-size` 在 PR 下评论体积变化 |
| JetBrains | 主推不开界面、用真实组件的模型级测试 | `since-build`、`until-build`；`@ApiStatus.Internal / Experimental / ScheduledForRemoval`；Plugin Verifier 拿推荐的 IDE 版本逐个验，市场也会拿新 IDE 自动验已上架的插件 |
| WordPress | `wp-env` 钉 WP 和 PHP 版本跑 phpunit | Plugin Check 插件（安全、国际化、无障碍、性能），上架要求「Plugin repo」类全过 |
| Obsidian | 官方没有；社区 `wdio-obsidian-service` 能下载多个版本跑端到端（未核实） | `minAppVersion` 加 `versions.json`（插件版本到最低 Obsidian 版本），旧版 Obsidian 拿它能用的旧版插件；`eslint-plugin-obsidianmd`；2026-05 起每个版本自动扫描，后台能对任意分支预扫 |
| Raycast | 官方没有 | 安装时按扩展实际依赖的 API 版本对比用户的 App；`npx ray migrate` 基于 jscodeshift，自动套用之后所有迁移 |
| Stream Deck | 没找到 | manifest 的 `$schema` 让编辑器补全和校验；`streamdeck validate` 规则每天更新 |

### 别家：AI 辅助开发

| 做法 | 谁在做 |
|---|---|
| 文档出 `llms.txt`、`llms-full.txt`、每页 `.md` | Raycast（另有 GitBook 生成的文档 MCP）、Stripe、Cloudflare、Next.js（`Accept: text/markdown`）；Obsidian 没有 |
| 文档 MCP 或命令行 | Shopify Dev MCP（本地、免登录）、Microsoft Learn MCP 和 `@microsoft/learn-cli`、Cloudflare docs MCP、Context7（库作者放 `context7.json` 认领） |
| 模板自带 AGENTS.md | create-next-app（受管区块，`next dev` 自动写回，指向 `node_modules/next/dist/docs/`）、create-expo-app（加 `.claude/settings.json`）、Grafana create-plugin（AGENTS、CLAUDE、GEMINI 三份，并有《Build a plugin with AI》教程）、Obsidian sample-plugin |
| 让 agent 驱动正在跑的程序 | Chrome DevTools for agents 1.0（2026-05，MCP 和命令行）、Next.js `/_next/mcp`（路由、日志、编译问题，`compile_route`）、社区 `mcp-server-tauri`（只在 debug 构建注册的桥，点击、截图、执行 JS、IPC、日志） |
| 错误给 agent 读 | Next.js 每个错误码一页，固定写标准修法、取舍、坑；错误浮层有「Copy prompt」 |
| 打包分发 | Agent Skills（SKILL.md，已捐给 Linux 基金会下的 AAIF）；Agent Plugins 1.0（2026-08，skills 加 `mcp.json` 一起装） |

### 别家：宿主内检查器

| 平台 | 做法 |
|---|---|
| Home Assistant 开发者工具 | States 手动改状态测自动化；Actions 用表单或 YAML 调任意服务，看返回值，历史可复制、可重放；Events 手动发事件、监听最近 100 条；Template 实时渲染 |
| Koishi 沙盒 | 控制台里发消息，后端在隐藏的 SandboxBot 上造出真 session 再 dispatch，插件收到的和真平台一样；bot 的 API 请求转给前端应答 |
| `@cordisjs/insight` | 监听 `internal/plugin`、`internal/replace`、`internal/service`、`internal/status`，防抖重算依赖图：节点是 fiber（状态、提供的服务），实线父子、虚线 inject |
| CrabNebula DevTools（Tauri） | 每次 IPC 一条瀑布：入参、返回值、span 分解、执行线程；建议只在 debug 构建开 |
| Angular DevTools | 注入树：选中一个 injector 高亮它解析到根的路径 |
| VS Code | Inspect Context Keys；Show Running Extensions 看激活耗时、录 CPU profile；Extension Bisect |

### 别家：发布后的反馈

| 平台 | 做法 |
|---|---|
| Raycast | 公开扩展在正式版的未处理异常自动上报（尽量去掉敏感信息），作者在 extension-issues 页看次数、受影响人数、堆栈、操作记录、版本；也能手动 `captureException` |
| JetBrains | Exception Analyzer：市场页 Exceptions、Freezes 两个标签，2026 年起所有作者自动开通 |
| Chrome Web Store | 安装卸载、曝光、按国家系统版本的周用户数，可导出 CSV；Trusted Testers、按百分比灰度 |
| VS Code | 扩展遥测必须服从全局 `isTelemetryEnabled`，扩展自己的设置不能覆盖 |
| Grafana | 协议禁止插件自己收集安装和用户统计 |

## 第二轮来源（2026-12-04 读过）

浮屿仓库（2026-12-04，`main` 在 d8ab0c72b）：`packages/create-plugin/src/versions.mjs`、`packages/create-plugin/template/`、`packages/plugin-cli/src/`、`packages/plugin-base/src/host/{sources,status,usage}.mjs`、`packages/plugin-manifest/src/manifest.mjs`、`packages/plugin-market/src/select.mjs`、`scripts/plugins-v3/npm-sdk-texts.mjs`、`docs/plugins/{cli,package,debugging,changelog,screenshots}.md`、`tests/unit/plugin/official-plugins-v3.test.mjs`。

外部：

- 测试：<https://code.visualstudio.com/api/working-with-extensions/testing-extension>、<https://code.visualstudio.com/api/working-with-extensions/continuous-integration>、<https://github.com/koishijs/docs>（`zh-CN/plugins/develop/mock.md`、`zh-CN/cookbook/practice/testing.md`；koishi.chat 对应页 404）、<https://github.com/cordiverse/cordis>、<https://grafana.com/developers/plugin-tools/e2e-test-a-plugin/>、<https://plugins.jetbrains.com/docs/intellij/testing-plugins.html>、<https://developer.wordpress.org/block-editor/reference-guides/packages/packages-env/>、<https://developers.raycast.com/basics/prepare-an-extension-for-store>、<https://nodejs.org/api/test.html#class-mocktimers>
- 兼容和审核：<https://plugins.jetbrains.com/docs/intellij/verifying-plugin-compatibility.html>、<https://plugins.jetbrains.com/docs/intellij/build-number-ranges.html>、<https://developer.chrome.com/docs/extensions/reference/manifest/minimum-chrome-version>、<https://github.com/obsidianmd/obsidian-sample-plugin>、<https://developers.raycast.com/information/versioning>、<https://developers.raycast.com/migration>、<https://grafana.com/developers/plugin-tools/how-to-guides/updating-a-plugin>、<https://github.com/grafana/plugin-actions>、<https://backstage.io/docs/getting-started/keeping-backstage-updated>、<https://docs.elgato.com/streamdeck/sdk/references/manifest>、<https://docs.elgato.com/streamdeck/cli/commands/validate>、<https://github.com/obsidianmd/eslint-plugin>、<https://obsidian.md/blog/future-of-plugins/>、<https://developers.raycast.com/information/developer-tools/eslint>、<https://wordpress.org/plugins/plugin-check/>
- 性能：<https://github.com/microsoft/vscode/wiki/Performance-Issues>、<https://code.visualstudio.com/blogs/2021/02/16/extension-bisect>、<https://docs.obsidian.md/plugins/guides/load-time>、<https://developers.figma.com/docs/plugins/frozen-plugins/>
- CI：<https://docs.obsidian.md/Plugins/Releasing/Release+your+plugin+with+GitHub+Actions>、<https://github.com/JetBrains/intellij-platform-plugin-template>
- AI：<https://developers.raycast.com/llms.txt>、<https://docs.stripe.com/building-with-llms>、<https://developers.cloudflare.com/docs-for-agents/>、<https://nextjs.org/docs/app/guides/ai-agents>、<https://shopify.dev/docs/apps/build/ai-toolkit>、<https://github.com/MicrosoftDocs/mcp>、<https://context7.com/docs/howto/claiming-libraries.md>、<https://developer.chrome.com/blog/devtools-for-agents-v1>、<https://hypothesi.github.io/mcp-server-tauri/>、<https://docs.expo.dev/agents>、<https://grafana.com/developers/plugin-tools/tutorials/build-ai-plugin>、<https://www.anthropic.com/news/donating-agent-skills-to-the-agentic-ai-foundation>、<https://vercel.com/blog/introducing-agent-plugins>、<https://code.visualstudio.com/api/extension-guides/ai/ai-extensibility-overview>
- 检查器和模拟：<https://www.home-assistant.io/docs/tools/dev-tools/>、<https://github.com/koishijs/webui/tree/main/plugins/sandbox>、<https://github.com/cordiverse/webui/tree/main/packages/insight>、<https://docs.crabnebula.dev/devtools/tabs/calls/>、<https://github.com/electron/devtron>、<https://angular.dev/tools/devtools/injectors>、<https://docs.stripe.com/cli/trigger>、<https://learn.microsoft.com/en-us/microsoftteams/platform/toolkit/debug-your-agents-playground>、<https://storybook.js.org/docs/essentials/toolbars-and-globals>、<https://www.chromatic.com/docs/modes/>、<https://github.com/microsoft/vscode-webview-ui-toolkit>、<https://nodejs.org/en/learn/getting-started/debugging>
- 发布后：<https://developers.raycast.com/basics/debug-an-extension>、<https://plugins.jetbrains.com/docs/marketplace/exception-analyzer.html>、<https://developer.chrome.com/docs/webstore/metrics>、<https://code.visualstudio.com/api/extension-guides/telemetry>、<https://developer.chrome.com/docs/extensions/develop/migrate/publish-mv3>、<https://grafana.com/developers/plugin-tools/how-to-guides/add-anonymous-usage-reporting>

只看过搜索摘要、未打开原页（未核实）：Obsidian 社区的 `wdio-obsidian-service`；Grafana `plugin-validator` 细节；Raycast AI Extensions 的 Evals 字段；Shopify `store graphiql --allow-mutations`；VS Code 扩展宿主无响应时自动录 profile；Visual Studio Marketplace 报表是否适用于 VS Code 扩展。
