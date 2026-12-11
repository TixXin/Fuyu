# 插件开发者视角的差距分析与演进方案：让浮屿成为新电脑第一个装的软件

> 日期：2026-12-10。问题：站在第三方插件作者的位置，对照 Raycast、uTools、PowerToys Command Palette、Alfred、VS Code、Obsidian 这些成熟生态，第 3 版插件平台离「万物皆插件、新电脑第一个装浮屿、靠插件配齐整机工作流」还差什么，按什么顺序补。范围：仓库 `packages/plugin-*`、`packages/create-plugin`、`plugins/v3/official/`、`src/desktop/`（插件内核、插槽、搜索、同步、设置窗口）、`docs/architecture/plugins/`、`docs/plugins/`；`gh api` 读 `TixXin/fuyu-plugins` 的 `index.v3.json`（2026-12-10T18:12Z 生成）；联网读了 Raycast、Alfred、PowerToys、Flow Launcher、uTools、ZTools、Quicker、VS Code、Obsidian、Homebrew Bundle、winget configure 的官方文档（见文末来源）。相关任务：E119（#1904）。
>
> 已有的调研只引用不重复：[同类插件架构](plugin-architectures.md)（清单字段）、[同权插件的安全](plugin-security.md)、[插件开发调试](plugin-dev-debugging.md)、[插件窗口](plugin-windows.md)、[市场精选](plugin-market-curation.md)、[单插件内存](per-plugin-memory-monitoring.md)、[桌面组件 SDK](desktop-widget-sdk-and-market.md)。

## 结论

1. **地基已经比大多数对手厚，缺的是能把地基变成插件的几块东西。** 浮屿现在有 36 个公开服务、9 个扩展接缝、19 个界面插槽，还有签名市场、按版本审核、冷静期、撤销、受限宿主、访问记录、MCP 工具、套装和先试再装。Raycast 至今没有权限声明，没有静态安全分析，所有扩展也跑在同一个进程里。但作者一动手写新机刚需插件，就会卡在下面三处：
   - **快速面板只能放一行结果。** 统一搜索 `search.sources` 的条目只有标题和副标题，回车只能 `run`。没有列表、详情、表单、动作面板这类二级界面（[search.md](../../architecture/plugins/search.md) 206–210 行明写第一版不做）。Raycast、Command Palette、Alfred 这三家的高频心智，全靠这种声明式二级界面撑起来。
   - **系统能力缺一大块。** 管不了别的应用的窗口，读不到当前选中的文字，不能模拟键鼠，发不了系统通知，挂不进资源管理器或访达的右键菜单，插件没有自己的深链，也不能被系统事件唤醒。
   - **带不了二进制和外部运行时。** 包里禁带可执行文件和 `.node`（[package.md](../../plugins/package.md) 153–160 行），多语言运行时明确不做。ffmpeg、自写的 Rust/Go CLI、Python 脚本这一整类「本地工具桥接」插件，现在都写不了。
2. **新机闭环做了一半。** 已装的市场插件名单和非密钥配置会随设置同步，新电脑上点一下就能全部装回（`PluginRosterBanners.tsx`）。缺的有四样：
   - 插件数据目录、密钥、手动安装的包，都不进备份和同步。
   - 没有能导出成文件的「配置包」，也没有命令行。winget configure 或 Brewfile 这类装机清单接不进来。
   - 首次引导只推荐 1 个套装。
   - 没有「按身份选一套插件」的入口。
3. **作者侧的飞轮没转起来，主要是运营欠账，不是代码欠账。** 市场里有 30 个插件，其中第三方 8 个，来自 3 位作者。具体欠账：
   - 索引里的 `stats`（安装量）和 `curation`（精选）都是 0 条。
   - 没有评分。作者拿不到下载量和错误回传。
   - SDK 自 `sdk-v2.3.0`（12-04）以来有 66 个提交没发，桌面组件模板也在里面。
   - 市场仓库的 `CONTRIBUTING.md` 还是第 2 版的写法。
   - 官网插件列表是手工维护的 26 条。

   这几项每项都不大，但它们决定了外部作者愿不愿意来写插件。
4. **建议的顺序：**
   - **近期（约 6 周）**：先还运营欠账、修一个越权问题（第 5 条），同时做「命令 + 声明式视图」和最常用的五项系统能力。这一档决定作者能不能写出像样的启动器类插件。
   - **中期**：做伴生二进制和运行时、配置包与装机清单、作者反馈闭环、组件库扩充。这一档把生态放大。
   - **长期**：做按插件隔离与配额、组织私有源、跨端（手机）界面、收益分成。这一档是护城河。
5. **顺带发现一个安全问题，该先修。** `plugin-config/v1` 的 `get` / `set` / `reset` 只看参数里的 `id`，不看调用方是谁（`packages/plugin-base/src/host/plugin-config.mjs` 154–200 行；分发层其实已经把 `caller` 当第二个参数传进来了，`host/services.mjs` 283 行）。在主宿主里这不算新问题，因为主宿主的插件本来就能直接读文件。但受限宿主的设计是「只能读写自己的数据目录」，受限插件经主宿主转发调这个服务时，能读写别的插件的配置，这个边界就被绕过了。

## 一、标杆生态怎么平衡四件事

这四件事是：开发门槛低、系统能力多、交互质感统一、安全可控又有高频入口。查询日期都是 2026-12-10。会变的数字标了来源，没核实的写「未核实」。

### 1.1 逐家对比

| | Raycast | PowerToys Command Palette | Alfred | uTools / ZTools | VS Code | Obsidian |
|---|---|---|---|---|---|---|
| **写插件用什么** | TS + React + Node，可用 npm 包。App 里运行「Create Extension」，再 `npm run dev`，大约 5 步，带热重载 [R3][R4] | .NET / WinRT，SDK 是 NuGet 包。要装 VS 和 WinUI 工作负载、打开开发者模式；改完要重新 Deploy 再手动 Reload，没有热重载 [W2][W4] | 图形化编排 workflow，脚本用任意语言。Script Filter 输出 JSON 结果列表 [A1] | `plugin.json` 加 HTML 页面，`preload.js` 里能直接用 Node 和 Electron 渲染进程的 API [U1] | TS，扩展宿主是 Node [V1] | TS 加 Obsidian API [O1] |
| **系统能力** | 有 AI、OAuth、加密 LocalStorage、密码型偏好；没有沙箱，Node 的 fs 和子进程随便用 [R5] | 独立进程，WinRT 和 .NET 能做的都能做 [W2] | 脚本能做的都能做；Gallery 里的依赖能经 Homebrew 自动补装 [A5] | Node 全权限；有模拟键鼠、截图、开窗口这类 API。uTools 的具体 API 签名这次没打开官方页，**未核实** [U1][Z1] | 和 VS Code 本身同权：读写文件、联网、开进程 [V2] | 和 Obsidian 同权，官方明说「无法可靠限制」[O2] |
| **外观统一** | **强**：只能用内置的 List、Detail、Form、Grid、ActionPanel，不能写自己的 HTML 和 CSS [R3] | **强**：List、Detail、Form、Markdown、Grid 五类页面，加 Fallback 命令和右键项，不能自绘 [W2] | **强**：结果列表由 JSON 声明 [A1] | **弱**：每个插件自带网页，各画各的 | 强：扩展只能经贡献点；Webview 例外 | 中：有组件，也能随便改 DOM |
| **隔离与审核** | 所有扩展在同一个子 Node 进程里，每个扩展一个 V8 isolate，有堆上限；文件和网络不隔离。开源 monorepo 走 PR，CI 加人审；静态安全分析写着「计划中」[R5][R11] | **每个扩展一个进程**（out-of-process COM）；经 WinGet 或微软商店分发，WinGet 团队审 manifest [W2][W5] | 没有沙箱；Gallery 要求能审计、不另外下载软件、二进制必须签名并公证 [A3] | 上架要审核；preload 有没有沙箱**未核实** | 每个包和每次更新都做多引擎扫描，再放沙箱 VM 里跑；签名；2025 年审了 136 个扩展，下架 110 个 [V3] | 2026-05-12 起每个版本都自动审，热门的再人工审，并给出安全评分卡；默认「受限模式」不跑第三方代码 [O1][O2] |
| **高频入口** | 全局热键加根搜索；别名、Quicklinks、Fallback Commands、深链；AI Extensions 能被 @ 调用；既是 MCP 客户端也是 MCP 服务端 [R6][R7] | 全局热键；面板里就能「Search WinGet」，直接搜到并安装扩展 [W5] | 热键、关键词、Universal Action [A2] | 一个全局呼出框，输入内容按文本或正则匹配 `cmds` [U1] | 命令面板、侧栏、右键菜单 | 命令面板、侧栏、右键菜单 |
| **分发与新机** | 应用内商店一键装；云同步列的是 Quicklinks、Snippets、Notes、AI 对话、主题，扩展清单是否同步**未核实**；组织私有商店只要 `npm run publish` [R7][R8] | WinGet 加 tag，或走微软商店；Gallery 只放链接 [W5][W6] | 设置靠 Dropbox 这类网盘同步 [A2] | 账号同步插件数据（`onDbPull`）[U2]；非会员最多装 10 个插件（V2EX 转述，**未核实**）[U3] | **Profiles**：设置、快捷键、MCP、片段、扩展打成一个 `.code-profile`，或一条 gist 链接；机器相关的设置不导出 [V4] | Sync 默认不同步社区插件，要手动打开 [O3] |
| **规模与激励** | `raycast/extensions` 7.9k star、8.1k fork、386 个开放 PR [R9]；商店总数「2800+」出自第三方抓取，**未核实** | 未核实 | Gallery 总数未核实；Powerpack £40 起 [A2] | uTools 付费插件抽成 30%（推广期 15%），累计 1000 次有效下载才能申请；出自搜索摘要，**未核实原页** [U4] | 发布者蓝勾要域名验证，再加 6 个月良好记录 [V2] | 4000 多个插件和主题，累计下载 1.2 亿多 [O1] |

另外两家：Flow Launcher 支持 C#、F#、Python、Node.js 四种语言写插件，商店约 387 个，能用 `pm install` 在启动器里装 [F1][F2]。Quicker 的动作网址复制后，在面板空白格右键粘贴就装好了 [Q1]。

### 1.2 它们各自怎么取舍

| 取舍 | 做法 | 代价 | 对浮屿的意思 |
|---|---|---|---|
| 「低门槛 + 统一质感」用声明式界面换 | Raycast、Command Palette、Alfred：作者只交数据，外观由宿主画 | 做不了自由布局，复杂界面要等官方加组件 | 浮屿的插槽是自由 React，质感靠自觉。**快速面板需要一层声明式视图**，岛和桌面组件继续用自由 React |
| 「低门槛」用全权限换 | uTools 的 preload、Raycast 的 Node、Obsidian | 安全只能靠审核；Obsidian 和 VS Code 都在补每个版本的扫描 | 浮屿已经比它们多一层受限宿主和访问记录，**方向对，接着把声明和真拦对齐** |
| 「强隔离」用门槛换 | Command Palette 每个扩展一个进程，但要 VS、WinRT，还要手动 Deploy | 作者少 | 浮屿不该为隔离牺牲 Node + React 的门槛；**按需上隔离**：在共享进程里按插件分 worker，重插件单独一个进程 |
| 「装机即用」靠运行时自举加清单 | Raycast 自带并校验 Node；Alfred 用 Homebrew 补依赖；VS Code 用 Profiles；Brewfile 里一行 `vscode "扩展ID"` | 要维护运行时和清单格式 | 浮屿已经能自举 Node，**缺二进制和运行时、缺能导出的配置包** |
| 「飞轮」靠公开数据加低摩擦发布 | Raycast 的 monorepo PR、Obsidian 的评分卡、uTools 的分成 | 审核人力 | 浮屿的审核 CI 很强，**缺的是给作者回数据，也缺展示** |

## 二、浮屿现状一览（作者能用的东西）

| 层 | 已有 | 在哪 |
|---|---|---|
| 服务 | 36 个，含 `system-control`、`system-context`、`commands`、`clipboard`、`search`、`secrets`、`accounts`（通用 OAuth2 + PKCE）、`ai`、`timers`、`media`、`pointer-monitor`、`plugin-windows` 等 | `packages/plugin-base/src/app/interfaces.mjs` 4–40 行；[services-and-slots.md](../../plugins/services-and-slots.md) 第一节 |
| 接缝 | 9 个：翻译引擎、歌词、日历、AI 代理接入、剪贴板动作（含划词）、截图后动作、消息来源、搜索来源、代理控制 | services-and-slots.md 第二节 |
| 插槽 | 19 个：岛页、收起条、面板组件、桌面组件、提醒、通知、浮条、侧栏、覆盖层、侧边翼按钮、设置分类和分节、独立窗口视图等 | `packages/plugin-base/src/protocol.mjs` 43–67 行 |
| 入口 | 统一搜索 `Ctrl+Alt+Space`（Mac 是 ⌃⌥⌘Space）；插件命令能带全局快捷键，能挂进托盘和岛的右键菜单（最多 8 条） | [search.md](../../architecture/plugins/search.md) 166–170 行；`plugin_kernel/keybindings.rs` |
| 激活 | 5 种：`startup`、`service:`、`command:`、`window:`、`schedule:` | `packages/plugin-manifest/src/activation.mjs` 3 行 |
| 安全 | 签名索引（防回退、7 天过期）、每个版本都审（绿 / 黄 / 红三档）、冷静期 3 天、撤销；手动安装的进受限宿主（`--permission`，堆 96 MB）；访问记录；自动停用 | [v3-market.md](../../architecture/plugins/v3-market.md)；[kernel-plan.md](../../architecture/plugins/kernel-plan.md) E88.3.1、E88.3.3 |
| DX | `create-fuyu-plugin` 生成 AGENTS.md、skill、CI、测试和截图样例；`fuyu-plugin` 有 25 个子命令（dev 热重载、`--inspect`、preview、check、review、logs、diag、data、call、emit、mcp……）；`fuyu-plugin/testing` 提供假宿主、假 fetch、假时钟；错误码体系；文档站和 `llms.txt` | `packages/plugin-cli/src/cli.mjs` 30–34 行；[cli.md](../../plugins/cli.md)；[errors.md](../../plugins/errors.md) |
| 新机 | 市场插件名单和配置随设置导出，也走 WebDAV、文件夹、局域网同步；新电脑上一键装回；`fuyu://market/install/...` 深链；没有 Node 时自动下载并校验 | `src/desktop/tauri/src/sync/categories/plugin_roster.rs`；[sync.md](../../features/sync.md) 24 行；`plugin_kernel/market_link.rs`；[v3-node-runtime.md](../../architecture/plugins/v3-node-runtime.md) |

## 三、真实插件开发推演

假设一位作者要写下面 8 类新电脑上最常用的插件。档位的意思：✅ 现在能做，⚠️ 能做但成本高，❌ 做不到。

| 类 | 典型插件 | 现在怎么写 | 卡在哪 | 档 |
|---|---|---|---|---|
| **1. 全局启动与搜索** | 书签、快捷链接、Emoji、密码库查询、GitHub 仓库跳转、单位换算 | `search.sources` 提供条目，回车 `run` | ① 条目只有标题、副标题和固定图标，不能放图片和缩略图（[search.md](../../architecture/plugins/search.md) 75–93 行）；② 每条只有一个动作，右键菜单固定为「运行」「固定」（`features/search/SearchPanel.tsx` 133–139 行）；③ 不能进二级列表，不能输入参数，也没有预览；④ `run` 返回的 `page` 只认 10 个内置页（`features/search/useSearchRun.ts` 8 行 `OPENABLE_PAGES`），跳不到插件自己的页；⑤ 没有 fallback 命令（「用 X 搜这段文字」） | ⚠️ 一级能做，二级做不到 |
| **2. 系统、窗口、硬件控制** | 窗口平铺、分屏、多显示器搬窗；一键关机或睡眠；蓝牙和 Wi-Fi 开关；显示器亮度 | `system-control/v1`：音量、静音、输出设备、亮度、防休眠、启动应用、内存整理 | ① 没有列举、移动、平铺其他应用窗口的接口；② 电源动作、蓝牙、Wi-Fi、显示器排布都不在写方法名单里（`plugin-services/src/services/systemControl.mjs` 3–35 行）；③ `system-context` 只给前台程序名，没有窗口标题；`displays` 只有数量和主屏，拿不到每块屏的矩形 | ❌ 窗口管理这一类做不了 |
| **3. 剪贴板与文件流转** | 剪贴板规则、片段展开、文件快传、拖进来的文件转格式、右键「用 X 打开」 | `clipboard/v1`（只有文字）、`clipboard.actions`（能处理图片和文件条目）、`file-shelf/v1` | ① 读不到当前选中的文字，只能等用户主动划词时被动收到；② 模拟键鼠只有 `pasteText({enter})`；③ 往岛上拖放文件的事件只给内置文件中转站用（`features/file-shelf/api.ts` 121 行）；④ 挂不进资源管理器或访达的右键菜单，也做不了文件关联 | ⚠️ / ❌ |
| **4. AI、本地模型与 MCP** | 本地 Ollama 问答、「选中文字问 AI」、把插件当 MCP 工具给 Claude Code 用 | `ai/v1`（流式 `ask`）、`ctx.mcp` 注册工具、`agents.*` | ① 读不到选中文字（同上）；② 快速面板没有对话视图，只能开插件自己的岛页；③ 插件不能当 **MCP 客户端**去接用户已有的 MCP server，内置也没有统一的 MCP 客户端服务；④ 窗口里调服务拿不到流式 `progress`（[v3-services.md](../../architecture/plugins/v3-services.md) 258–261 行，宿主的 `sockets.mjs` 里没有推 progress 的代码），宿主代码里能拿到 | ⚠️ |
| **5. 桌面组件与侧边翼** | 日历周视图、系统状态面板、桌面便签、侧边翼快捷条 | `desktop.widget/v1`、`island.widget/v1`、`side-dock.action/v1`、`ctx.windows` | ① 桌面组件改不了自己的尺寸（`requestBounds` 没实现，E116.2）；② UI 组件只有 8 个，没有弹层、Tabs、Slider、图表、虚拟列表（`packages/plugin-base/src/client/ui.mjs` 165 行）；③ 窗口代码不能 import `react-dom`（`plugin-cli/src/bundle.mjs` 136–137 行），所以用不了 Portal，弹层出不了插槽；④ 没有任何官方插件用到 `desktop.widget`、`plugin-window.view`、`side-dock.action`、`island.overlay`，作者没有样例可抄 | ✅ 能做，质感难统一 |
| **6. 音视频与通知联动** | 会议静音键、录屏后转码、下载完成弹系统通知、播放器歌词 | `media/v1`、`messages/v1.notify`、`ctx.activities`、`system-context` 的 `app` 事件 | ① 发不了系统原生通知，只能自己用子进程调 `osascript` 或 PowerShell；② 摄像头和麦克风是否占用、全局静音键都没有接口；③ 转码要 ffmpeg，但包里不能带二进制 | ⚠️ / ❌ |
| **7. 本地 CLI、脚本、二进制桥接** | 包装 `yt-dlp`、`ffmpeg`、自写的 Go 工具；运行 Python 脚本；「Script Commands」那样的脚本目录 | 宿主代码用 `child_process` 调系统里已有的程序（审核标黄，`plugin-review/src/rules.mjs` 41 行） | ① 不能带可执行文件和 `.node`，市场直接判红（[market-rules.md](../../plugins/market-rules.md) 10–13 行）；② 没有按平台和 CPU 架构分包（清单只有 `platforms`，`plugin-manifest/src/manifest.mjs` 10 行）；③ 没有运行时声明（Python、uv）；④ 手动安装的插件在受限宿主里，子进程直接被拦；⑤ 唯一的变通是让用户自己装一个伴生服务，插件经 127.0.0.1 去连（[system-control.md](../../architecture/plugins/system-control.md) 36–42 行） | ❌ 这一类基本写不了 |
| **8. 开发运维工具** | Docker 容器面板、k8s 上下文切换、端口占用、SSH 跳板、CI 状态 | 宿主里跑子进程加岛页 | ① 同第 7 类；② 想用 `fuyu://plugin/<id>/...` 从终端或浏览器回调插件，内核会拒绝（`plugin_kernel/market_link.rs` 159 行的测试明确拒掉）；③ 激活条件里没有事件和深链，插件只能常驻 | ⚠️ |

**推演的结论**：岛上能常驻的「看」类插件（状态、计数、提醒）现在写得很顺。新电脑上最高频的「做」类插件写不顺：启动并操作、窗口、选中文字、二进制桥接，要么做不到，要么得绕路。

## 四、全维度短板清单

编号后面接演进方案用。优先级：**P0** 近期必补，**P1** 中期放大器，**P2** 长期护城河。

### 4.1 能力与服务层

| 编号 | 缺口 | 仓库里的位置 | 怎么补 | 优先级 |
|---|---|---|---|---|
| S1 | 插件配置不看调用方，受限插件能借它越权 | `packages/plugin-base/src/host/plugin-config.mjs` 154–200 行 | `get` / `set` / `reset` 用第二个参数里的 `caller.plugin`，只放行三种调用方：插件自己、`host`、设置窗口；`list` 只给内核和设置窗口 | **P0** |
| S2 | 读不到当前选中的文字 | 只有 `clipboard.actions` 的 `surfaces: ["selection"]` 被动接收 | 新服务 `selection/v1`：`get()`。Windows 用 UIA，Mac 用 AX，取不到时退回模拟复制并还原剪贴板；要用户逐项授权，和 `system-control` 一样 | P0 |
| S3 | 管不了别的应用的窗口 | `system-context` 只给 `app`；`ctx.windows` 只管自己开的窗口 | 新服务 `windows.manage/v1`：`list()`（标题、进程、矩形、所在显示器）、`focus`、`move`、`resize`、`minimize`、`snap(layout)`；读放在 `system:windows.read` 授权下，写放在 `system:windows.write` 下，都默认关（照 [system-control.md](../../architecture/plugins/system-control.md) 的授权模式） | P0 |
| S4 | 发不了系统原生通知 | 只有岛内的 `messages/v1.notify` | `notifications/v1`：`show({ title, body, actions })`，事件 `action`；底下复用 Rust 已有的 `toast_notifications` 模块 | P0 |
| S5 | 激活条件太少 | `plugin-manifest/src/activation.mjs` 3 行 | 加三种：`event:<service>#<event>`（如 `system-context/v1#app`）、`uri:`（深链）、`cron:`（周期，替掉只跑一次的 `schedule:`） | P0 |
| S6 | 插件没有自己的深链 | `plugin_kernel/market_link.rs` 159 行拒绝 `fuyu://plugin/...` | `fuyu://plugin/<scope>/<name>/<path>?…` 交给插件的 `ctx.uri.onOpen`；首次打开要用户确认；内核核对插件已装且已启用 | P0 |
| S7 | 不能带二进制，也不能声明运行时 | [package.md](../../plugins/package.md) 128、153–160 行；[market-rules.md](../../plugins/market-rules.md) 10–13 行 | 「伴生二进制」规范，见 5.3 | P1 |
| S8 | 电源、蓝牙、Wi-Fi、显示器的写操作 | `systemControl.mjs` 5–13 行 | `system-control/v1` 加 `power(action)`、`setRadio({ bluetooth, wifi })`；显示器先只给读：每块屏的矩形、缩放、刷新率 | P1 |
| S9 | 模拟键鼠 | 没有 | `input/v1`：`typeText`、`keyTap`，按插件授权，每次调用都记进访问记录。审核时判黄，必须写明理由 | P1 |
| S10 | 资源管理器和访达右键、文件关联、拖进岛 | 拖放只给内置文件中转（`file-shelf/api.ts` 121 行） | 清单 `fuyu.fileHandlers`（扩展名加动作名）。拖进岛和岛页里的放下事件先做；系统右键要装 Shell 扩展（Windows 是 IExplorerCommand，Mac 是 Finder Sync），成本高，放 P2 | P1 / P2 |
| S11 | 插件当不了 MCP 客户端 | 只有 `ctx.mcp` 往外提供工具 | `mcp.client/v1`：列出用户在设置里配好的 MCP server，按插件授权调用工具 | P1 |
| S12 | 窗口里调服务拿不到流式 progress；Rust 不能调服务 | [v3-services.md](../../architecture/plugins/v3-services.md) 258–261 行 | 给 `host/sockets.mjs` 加 `progress` 帧，快速面板的流式 AI 输出要靠它 | P1 |
| S13 | 运行时没有按插件的 CPU 和内存上限 | `host/perf.mjs` 9 行和 `memory.mjs` 只计量；整个主宿主共用 192 MB 堆（`plugin_kernel/mod.rs` 160–200 行） | 见 5.4：每个插件一个 worker 并设 `resourceLimits`，超限就停用并提示 | P2 |
| S14 | 插件数据没有统一的、能同步的存储 | `ctx.dataDir` 是普通目录（`host/data.mjs` 7 行） | `ctx.storage`（KV，单个插件有上限），随同步走；插件自己写的文件仍然不同步 | P1 |
| S15 | `accounts/v1` 不支持 client secret，没有事件，没在真实服务上验过 | services-and-slots.md 559 行 | 拿 Google 日历、GitHub 两家各写一个真插件验证；加 `changed` 事件；需要 secret 的服务走「作者自建中转」的写法，并写进文档 | P1 |

### 4.2 界面与交互层

| 编号 | 缺口 | 仓库里的位置 | 怎么补 | 优先级 |
|---|---|---|---|---|
| U1 | 快速面板没有声明式视图，也没有动作面板 | [search.md](../../architecture/plugins/search.md) 206–210 行；`SearchPanel.tsx`；`useSearchRun.ts` 8 行 | 「命令 + 声明式视图」，见 5.1 | **P0** |
| U2 | UI 组件只有 8 个 | `packages/plugin-base/src/client/ui.mjs` 165 行 | 扩到大约 25 个：Toast、Popover、Menu、Dialog、Tabs、Textarea、Slider、Checkbox、Tooltip、Progress、虚拟列表、Grid、Badge、Kbd、Markdown、图标集（共享 lucide）、迷你图表 | P0 / P1 |
| U3 | 弹层出不了插槽，用不了 Portal | `plugin-cli/src/bundle.mjs` 136–137 行 | 宿主出一个 `<FuyuPortal>`（挂到窗口的 overlay 根节点），`ui` 包里的 Popover 和 Menu 都走它，不放开 `react-dom` | P0 |
| U4 | CSS 不隔离 | `bundle.mjs` 144–161 行全局注入；颜色门禁只管仓库里的插件 | 构建时自动加作用域前缀，用 `[data-plugin="<id>"]` 包住插件的选择器；`check` 报出没加前缀的全局选择器 | P1 |
| U5 | 插槽的 props 没有类型，大部分插槽没有文档 | `packages/plugin-base/src/index.d.mts` 205、252 行（`component: unknown`）；`island.header`、`alert`、`notice`、`overlay`、`line`、`side` 都没写 | 每个插槽出一份 `XxxSlotProps`，写进 `.d.mts`，文档按插槽补齐 | P0 |
| U6 | 没有「只在插槽里生效」的快捷键 | 只能自己写 `onKeyDown`；宿主占用 `Alt+数字` 和 `Ctrl+Tab` | `ctx.keys.bind(combo, fn, { when: "focused" })`，和宿主的保留键冲突时 `check` 报错 | P1 |
| U7 | 主题令牌只有深浅两档，14 个 | `packages/plugin-base/src/tokens.mjs` 3–18 行 | 加强调色（跟着用户设置）、玻璃和模糊、圆角档、动效时长令牌 | P1 |
| U8 | 声明式设置表单只支持扁平的基本类型 | `windows/settings/PluginSchemaForm.tsx` 191–245 行 | 加 `array`、`object`、`secret`（存进 `secrets/v1`）、`file`、`if` 条件显示；配合 S1 | P1 |
| U9 | 桌面组件改不了自己的尺寸，多屏几何拿不到 | E116.2；`system-context` 的 `displays` | 做完 `requestBounds`；见 S8 | P1 |
| U10 | 托盘和右键菜单只能放命令，没有子菜单 | [kernel-plan.md](../../architecture/plugins/kernel-plan.md) 118 行 | 托盘卡片插槽 `tray-menu.card/v1`（计划里有，没做） | P2 |
| U11 | 手机端没有插件界面 | [mobile-surface.md](../../architecture/plugins/mobile-surface.md)；E113.12–14 待做 | 照方案做 status、list、controls 三种卡片，复用 5.1 的声明式视图 | P2 |
| U12 | 有 4 个插槽没有官方样例 | 官方插件都没用 `desktop.widget`、`plugin-window.view`、`side-dock.action`、`island.overlay` | 各补一个官方插件或模板 | P0 |

### 4.3 开发者体验

| 编号 | 缺口 | 仓库里的位置 | 怎么补 | 优先级 |
|---|---|---|---|---|
| D1 | SDK 有 66 个提交没发（含 `pointer-monitor/v1`、桌面组件模板） | `git log sdk-v2.3.0..HEAD -- packages/plugin-*` 有 66 条；[changelog.md](../../plugins/changelog.md) 没有「下一版」一节 | 发 SDK 2.4，以后每发一个浮屿测试版就跟着评估要不要发 SDK（[sdk-release.md](../../architecture/plugins/sdk-release.md)） | **P0** |
| D2 | 市场仓库的 `CONTRIBUTING.md` 还是第 2 版的写法 | `TixXin/fuyu-plugins` 根目录：写的是 `validate`、`.package/*.zip`、`index.json` | 改写成第 3 版流程，指向文档站；`review.md` 55 行「等 #59 合入」这类过时说法一起清掉（#59 已于 12-03 合入） | **P0** |
| D3 | 脚手架只有 2 个模板，交互里不问选哪个 | `packages/create-plugin/src/main.mjs` 14、49–52 行 | 加 `command`（5.1 的声明式视图）、`search-source`、`desktop-widget`、`clipboard-action`、`bridge`（伴生二进制）5 个模板，交互里让作者选 | P0 |
| D4 | 没有给插件作者用的 IDE 扩展 | `packages/vscode-extension` 只做 Agent 终端聚焦 | 同一个扩展加作者功能：清单补全（`plugin-manifest/src/schema.mjs` 65 行已有 JSON Schema）、片段、调试启动配置（`dev --inspect`）、`check` 结果进问题面板 | P1 |
| D5 | 窗口代码没有组件测试 | [testing.md](../../plugins/testing.md) 68 行 | `fuyu-plugin/testing` 加 `renderSlot()`（jsdom 加假服务），快照和交互都能测 | P1 |
| D6 | `preview` 不跑宿主代码，也不画独立窗口 | [cli.md](../../plugins/cli.md) 234 行 | `preview --host` 起一个只有假服务的宿主；把 `plugin-window.view` 画出来 | P1 |
| D7 | 作者拿不到任何反馈：错误、下载量、版本分布、beta 渠道 | [plugin-dev-debugging.md](plugin-dev-debugging.md) 第二轮方向 10 没做；[publish.md](../../plugins/publish.md) 128 行 | 见 5.6 | P1 |
| D8 | 没有面向用户和作者的「安全模式、二分排查」操作页 | [debugging.md](../../plugins/debugging.md) 142 行只有一句 | 补一页图文 | P1 |
| D9 | 接口版本怎么演进没写 | `INTERFACES` 有 since 和 deprecated，但没写 `/v1` 到 `/v2` 的规则 | 写清楚：新旧版本至少并存 2 个正式版，`check` 提前一个版本警告 | P1 |
| D10 | 换签名密钥没有命令 | [cli.md](../../plugins/cli.md) 582–585 行 | `fuyu-plugin rotate-key`（市场索引已经支持 `endorsedBy`） | P2 |

### 4.4 市场分发与新机闭环

| 编号 | 缺口 | 仓库里的位置 | 怎么补 | 优先级 |
|---|---|---|---|---|
| M1 | 安装统计和精选在索引里是 0 条 | `index.v3.json` 的 `stats`、`curation`；统计 Worker 已写好（[v3-install-stats.md](../../architecture/plugins/v3-install-stats.md)） | 部署统计 Worker 并让它回写索引；维护者签发第一批精选（这是对外动作，先问） | **P0** |
| M2 | 安装确认不列能力，索引摘要里没有 `inject` | `plugin-market/src/index-format.mjs` 34 行；[kernel-plan.md](../../architecture/plugins/kernel-plan.md) 143 行；`v3-market.md` 把 `inject` 写成必填，和代码对不上 | 索引带上 `inject`、`permissions`、`network` 摘要；安装确认翻译成人话（「能看到你在用哪个应用」「能调音量」） | P0 |
| M3 | 只有 1 个套装，首次引导只推它 | `index.v3.json` 里的 `pomodoro-flow`；`windows/onboarding/ReleaseAct.tsx` 5 行 | 「按身份装机」：开发者、设计、学生、办公、AI 重度用户各一个套装，首次引导里可以多选（见 5.5） | P0 |
| M4 | 官网插件页是手工维护的 | `src/website/src/data/pluginsData.ts` 26 条，市场里有 30 个 | 从 `index.v3.json` 生成；每个插件一页，带「在浮屿中安装」按钮（`fuyu://market/install/...`） | P1 |
| M5 | 新机同步不含插件数据、密钥和手动安装的包 | [data-storage.md](../../architecture/data-storage.md) 58 行；`plugin_roster.rs`；名字像密钥的字段和超过 16 KB 的设置会被丢 | `ctx.storage` 随同步走（S14）；密钥用同步加密口令（`sync/crypto` 已有）加密后选择性同步；手动包只提示「去哪儿重新下载」 | P1 |
| M6 | 没有能导出的配置包，也没有命令行 | 只有整份设置导出 | 见 5.5：`.fuyu-profile` 文件、`fuyu profile apply` 命令，接 winget configure 和 Brewfile | P1 |
| M7 | 没有评分和评论 | `marketDetails.mjs` 220 行只认 `likes` / `stars`；[publish.md](../../plugins/publish.md) 161 行待补 | 第一步只做「装了的人点赞」，计数由统计 Worker 汇总；评论先指到插件仓库的 Discussions | P1 |
| M8 | 离线包第二步（插件加 Node 打成一个文件）没做 | [offline-bundle.md](../../architecture/plugins/offline-bundle.md)；代码里搜不到 `.fuyu-offline` | 并进配置包：`.fuyu-profile --offline` 把插件包和 Node 一起带上 | P2 |
| M9 | 没有组织私有源 | 只有一个官方市场 | 允许加第二个签名索引（团队自己签），界面上标「来自 X 组织」；照 Raycast Teams | P2 |
| M10 | 社区飞轮：没有作者主页、不展示下载量、没有赞助和分成 | 清单认 `funding` 字段，但界面不用 | 先做作者主页、下载量展示、赞助按钮；分成放长期再评估 | P1 / P2 |
| M11 | 市场规则里三项没定：改名迁移、作者主动下架、私密报告漏洞 | [market-rules.md](../../plugins/market-rules.md) 118–122 行 | 定下来写进规则 | P1 |

## 五、演进方案

### 5.1 命令与声明式视图（U1，P0，最关键）

**要解决的问题**：作者在快速面板里只能放一行结果。Raycast、Command Palette、Alfred 的经验很一致：作者交数据、宿主来画，既能降低门槛，又能统一质感。

**做法**：

- 清单的 `fuyu.commands[]` 加 `mode: "view"`。这样的命令出现在统一搜索里，回车后不执行 `run`，而是进到这个命令的视图。
- 视图由**宿主代码**返回纯数据，窗口那边用 `fuyu-plugin/ui` 画出来。宿主代码就是 Node，作者不用写 React：

```ts
ctx.commands.view("bookmarks.search", async ({ query, args, signal }) => ({
  type: "list",
  searchBar: { placeholder: { "zh-CN": "搜书签", en: "Search bookmarks" }, throttle: true },
  sections: [{ title: "最近", items: [{ id, title, subtitle, icon: { url }, accessories: [{ text: "3 天前" }],
    actions: [{ id: "open", title: "打开", primary: true }, { id: "copy", title: "复制链接", shortcut: "mod+c" }],
    detail: { markdown: "..." } }] }],
}));
ctx.commands.onAction("bookmarks.search", async ({ item, action }) => ({ push: { command: "bookmarks.edit", args: { id: item.id } } }));
```

- **视图种类**：`list`（可分组、带右侧详情）、`grid`、`detail`（Markdown 加元数据）、`form`（字段类型和 U8 共用），一共四种。**动作面板**统一用 `Ctrl/⌘+K` 打开，`push` / `pop` 管导航栈。参数输入复用 `.fuyu-action.json` 已有的 `needs-params` 声明。
- **fallback 命令**：清单写 `fallback: true` 的命令，在没有结果时出现在列表底部，并收到当前输入的文字。
- **流式更新**：视图数据可以 `ctx.commands.update(id, patch)`，这要先做 S12 的 progress 帧。AI 回答能逐字出来。
- **和现有接缝的关系**：`search.sources` 照旧保留，它就是 `list` 视图的一级入口。`run` 返回的 `page` 放开到插件自己的 `island.page`，清单里声明过的才行，用来修 `OPENABLE_PAGES` 的限制。
- **跨端红利**：同一份视图数据可以画在手机端（U11）、托盘卡片、AI 工具的结果里。MCP 工具返回 `list` 时，Claude 那边看到的是结构化数据。

**放在哪个包**：服务定义放 `packages/plugin-services`（`commands/v1` 加 `view` / `action` 两个方法）；渲染放 `src/desktop/ui/features/search/`；组件放 `packages/plugin-base/src/client/ui.mjs`；清单校验放 `packages/plugin-manifest`。这几处都是公共定义，按 [v3-workflow.md](../../architecture/plugins/v3-workflow.md)「几个会话一起做」由一个会话负责，定义先单独提交。

### 5.2 系统能力的第一批（S2–S6，P0）

照 `system-control/v1` 已经跑通的那套来：清单 `fuyu.permissions` 声明，写操作默认关，用户逐项授权，限速，记进访问记录。每一项都先挂成实验接口，至少一个官方插件用上、两台机器验过之后再转正。建议的「用它验证」插件：

| 能力 | 验证插件 | Rust 底子 |
|---|---|---|
| `selection/v1` | 「选中文字问 AI」「划词搜索」 | `src/desktop/tauri/src/translation/selection.rs` 已经在取选区 |
| `windows.manage/v1` | 窗口分屏（左右半屏、四角、搬到下一块屏） | `win32/`、`macos/` 已有前台窗口和焦点 |
| `notifications/v1` | 下载完成、CI 失败提醒 | `toast_notifications/` |
| 激活 `event:` / `uri:` / `cron:` | 「接上公司 Wi-Fi 就切换代理」 | `device_events/` |
| `fuyu://plugin/...` | 终端 `open fuyu://plugin/ann/k8s/ctx?name=prod` | `plugin_kernel/market_link.rs` |

### 5.3 伴生二进制与运行时（S7，P1）

**要解决的问题**：本地工具桥接类插件现在写不了。市场禁止二进制，是为了防止「审过的源码」和「跑起来的东西」对不上。这个目标可以用别的办法达到，不必一刀切。

**做法**：

- 清单加 `fuyu.binaries`：

```json
"binaries": {
  "ffmpeg": {
    "source": "https://github.com/BtbN/FFmpeg-Builds/releases/download/<tag>/<file>",
    "targets": { "win32-x64": { "sha256": "..." }, "darwin-arm64": { "sha256": "..." } },
    "license": "GPL-3.0"
  }
}
```

  - 二进制不进插件包。安装时由**浮屿**按哈希下载到 `plugins-v3/bin/<sha256>/`，几个插件共用同一份。
  - 自写的 CLI：`source` 必须指向插件仓库自己的 Release，并且由 GitHub Actions 的 artifact attestation 证明它来自哪个提交。审核 CI 核对这个提交和插件源码是同一个仓库。
- 插件只能经 `ctx.process.run(name, args, { cwd, env, timeoutMs, stdin })` 运行**声明过的**二进制。调用都进访问记录，审核 CI 列出新增的二进制和参数模式。直接用 `child_process` 调别的程序，照旧判黄。
- **运行时**：`fuyu.runtimes: { "python": ">=3.11" }` 由浮屿经 uv 准备一个隔离环境，路径交给插件。第一版只做 Python，Node 已有。
- **受限宿主**：手动装的插件照旧不能跑子进程。「信任它」之后才放行。
- **代价**：要改市场规则（「禁止带可执行文件」改成「禁止**未声明、未固定哈希**的可执行文件」），这是用户要拍板的事。

### 5.4 隔离与配额（S1、S13，P0 加 P2）

- **P0**：先修 S1，补一条测试：受限插件调 `plugin-config/v1.get({ id: 别人 })` 要被拒。
- **P2**：主宿主里每个插件一个 `worker_threads`，设 `resourceLimits`（堆上限按清单的 `fuyu.resources` 申报，审核核对）。慢回调和死循环只停掉那个 worker，不会拖垮整个宿主。这正是 Raycast 每个扩展一个 isolate 的做法 [R5]。
  - 代价：Cordis 的上下文要跨 worker，服务调用要多一跳序列化。
  - 建议先拿 20 个和 100 个插件分别量内存，再定做不做（`docs/architecture/plugins/v3-progress/measurements.md` 的口径）。
  - 写明 `isolation: "process"` 的重插件可以单独一个进程，复用受限宿主那套连线（`host/peer.mjs`）。

### 5.5 新电脑闭环：配置包与装机清单（M3、M5、M6，P0 加 P1）

目标体验：**新电脑上装好浮屿，3 分钟后整机工作流就回来了。**

| 步骤 | 做法 | 位置 |
|---|---|---|
| 首次启动问「从哪来」 | 四个选项：从旧电脑同步（WebDAV、局域网，已有）、导入配置包、按身份选套装、跳过 | `windows/onboarding/`；`features/sync/` |
| 按身份选套装 | 开发者、设计、学生、办公、AI 重度用户五个官方套装，可以多选；先试再装的插件当场能点 | `index.v3.json` 的 `bundles`；`features/updater/useOnboardingBundle.ts` |
| 配置包 `.fuyu-profile` | 一个 JSON 文件（可以 diff）：插件 id 和版本范围、插件配置、`ctx.storage` 快照（可选）、岛布局、快捷键、启用的内置功能；机器相关的项（路径、设备令牌）标出来，不导出，照 VS Code Profiles [V4]；可以附带签名 | 新模块，放在 `src/desktop/tauri/src/sync/` 旁边 |
| 命令行 | `fuyu profile export <file>`、`fuyu profile apply <file\|url>`（先列出要装什么，等用户确认）；`fuyu plugins install @a/b` | Tauri 主程序的命令行参数；单实例转发给已在运行的浮屿 |
| 接装机工具 | 文档给出现成写法：winget configure 的 YAML 先用 `WinGetPackage` 装浮屿，再用一个 PowerShell DSC 步骤跑 `fuyu profile apply`；Brewfile 里 `cask "fuyu"` 加一行 `system "fuyu profile apply …"`。winget 没有官方的「应用内扩展」资源，只能这样接 [W7][B1] | `docs/features/` 新页 |
| 密钥 | 默认不同步；用户打开「同步插件密钥」后，用同步加密口令加密 | `sync/crypto/` |
| 离线 | `fuyu profile export --offline` 把插件包和 Node 一起打进去，顺带把 M8 做了 | [offline-bundle.md](../../architecture/plugins/offline-bundle.md) |

### 5.6 作者飞轮（D1、D2、D7、M1、M4、M7、M10）

| 环节 | 做法 |
|---|---|
| 写 | 发 SDK 2.4；`create-fuyu-plugin` 出 5 个模板；VS Code 作者扩展 |
| 发 | 改写市场仓库的 CONTRIBUTING；`fuyu-plugin publish` 一步开 PR（已有），PR 上自动贴「试运行截图 + 访问记录」 |
| 被看见 | 官网插件页从索引生成；精选每周签一次；作者主页（按作者筛选）；展示下载量 |
| 拿反馈 | 用户同意后上报错误：只报错误码、插件版本、系统，不带内容，作者在 `fuyu-plugin stats` 里看；下载量和版本分布也从统计 Worker 读；按插件订阅 beta 版 |
| 被回报 | 赞助按钮（清单的 `funding`）；分成放长期评估（uTools 的 30% 抽成加门槛，在「第一个装的软件」这个定位下不宜照搬 [U4]） |

## 六、分阶段

| 阶段 | 内容 | 做完的标准 |
|---|---|---|
| **近期：必补基础**（约 6 周） | S1 越权修复；D1 发 SDK、D2 改 CONTRIBUTING；M1 统计和精选上线；M2 安装确认列出能力；U5 插槽类型；U12 补齐样例；**U1 命令加声明式视图**（list、detail、form、动作面板）；U2 和 U3 组件加 Portal 的第一批；**S2 选区、S3 窗口管理、S4 系统通知、S5 激活、S6 深链**（先作为实验接口）；D3 新模板；M3 按身份装机 | 作者能写出「书签搜索」「窗口分屏」「选中文字问 AI」三个插件，外观和内置一样；市场显示安装量和精选 |
| **中期：生态放大器** | S7 伴生二进制和运行时；S8、S9、S11、S12、S14、S15；U4 CSS 作用域、U6–U9；D4–D9；M4–M7、M10、M11 | 有「ffmpeg 转码」「Docker 面板」「Google 日历」三个真插件上架；配置包能经 winget 和 Brewfile 一键恢复；第三方作者到 10 位以上 |
| **长期：新机必装护城河** | S10 系统右键和文件关联；S13 每个插件一个 worker 加配额；U10 托盘卡片；U11 手机端卡片（复用声明式视图）；M8 离线配置包；M9 组织私有源；分成 | 插件出问题只影响自己；同一个插件在岛、桌面、快速面板、手机、AI 里都能用；企业能用私有源分发 |

## 七、要用户拍板的取舍点

1. **快速面板要不要走声明式视图。** 推荐走，按 5.1 做。代价是多一套视图协议要维护。另一条路是放开 `run` 跳到插件自己的岛页，作者用自由 React 画。那样改动小，但质感和跨端都拿不到。
2. **市场规则要不要放开二进制。** 推荐放开：二进制必须声明、固定哈希、来源证明和插件仓库是同一个。不放开的话，第 7、8 类插件基本写不了。
3. **输入模拟和窗口管理这类高危能力给不给第三方。** 推荐给，但要满足四条：默认关、逐项授权、审核判黄、调用进访问记录。另一种做法是只给官方插件，这会和「第三方和内置同权」的原则冲突。
4. **主宿主要不要按插件拆 worker。** 推荐先量 20 个和 100 个插件的内存和启动时间再定。这个改动大，涉及 Cordis 上下文跨线程。
5. **插件密钥能不能同步。** 推荐默认不同步，用户打开后加密同步。
6. **新电脑配置包的入口放在哪。** 推荐首次引导和命令行都做。命令行要在主程序里加参数，会影响单实例和启动逻辑。
7. **付费和分成。** 推荐近期只做赞助按钮，分成放长期，先不碰支付。
8. **新服务的名字和版本。** `selection/v1`、`windows.manage/v1`、`notifications/v1`、`input/v1`、`mcp.client/v1`、`commands/v1` 加 `view` / `action`。改服务定义是公共定义，要指定一个会话负责。

## 八、建议的任务

> 2026-12-10 用户定：第七节 8 个取舍点都按推荐来，已建父任务 E119（#1904），下表第 N 行就是子任务 E119.N（#1905–#1928）；另加 E119.25（#1929）：E119.1 修复时发现 `plugin-config/v1` 的 `changed` 事件会广播给所有连接。第 22 行在建任务时并进了 S8、S9。

建议开一个父任务「插件平台：新电脑必装路线」，下面挂这些子任务。顺序就是建议的先后，同一档里没有依赖的可以并行。

| # | 子任务 | 对应缺口 | 档 | 依赖 |
|---|---|---|---|---|
| 1 | `plugin-config/v1` 核对调用方，补受限插件的越权测试 | S1 | P0 | 无 |
| 2 | 发 SDK 2.4，补 changelog | D1 | P0 | 无（对外动作，先问） |
| 3 | 改写 `fuyu-plugins` 的 CONTRIBUTING，清理过时文档 | D2 | P0 | 无（对外动作，先问） |
| 4 | 部署安装统计 Worker，签发第一批精选 | M1 | P0 | 无（对外动作，先问） |
| 5 | 安装确认列出能力：索引摘要带上 `inject` 和 `permissions` | M2 | P0 | 无 |
| 6 | 插槽 props 类型化，补齐 6 个插槽的文档 | U5 | P0 | 无 |
| 7 | 命令加声明式视图：协议和服务定义 | U1 | P0 | 无 |
| 8 | 命令加声明式视图：搜索面板渲染、动作面板、导航栈、fallback | U1 | P0 | 7 |
| 9 | `ui` 组件第一批（Popover、Menu、Dialog、Toast、Tabs、Textarea、Slider、Checkbox）加 `FuyuPortal` | U2、U3 | P0 | 无 |
| 10 | 实验接口 `selection/v1` 加官方插件「选中文字问 AI」 | S2 | P0 | 无 |
| 11 | 实验接口 `windows.manage/v1` 加官方插件「窗口分屏」 | S3 | P0 | 无 |
| 12 | `notifications/v1`、激活 `event:` / `uri:` / `cron:`、`fuyu://plugin/` 深链 | S4–S6 | P0 | 无 |
| 13 | 脚手架加 `command`、`search-source`、`desktop-widget`、`clipboard-action` 模板，补 4 个插槽的官方样例 | D3、U12 | P0 | 8 |
| 14 | 首次引导「按身份装机」加 5 个官方套装 | M3 | P0 | 无 |
| 15 | 伴生二进制和运行时：方案、市场规则修订、`ctx.process.run` | S7 | P1 | 用户定第 2 点 |
| 16 | 配置包 `.fuyu-profile` 加 `fuyu profile` 命令行，接 winget 和 Brewfile 的文档 | M6、M8 | P1 | 用户定第 6 点 |
| 17 | `ctx.storage` 可同步 KV，插件密钥加密同步 | S14、M5 | P1 | 用户定第 5 点 |
| 18 | 作者反馈：错误上报、`fuyu-plugin stats`、beta 订阅 | D7 | P1 | 4 |
| 19 | 官网插件页从索引生成，加作者主页、点赞 | M4、M7、M10 | P1 | 4 |
| 20 | VS Code 作者扩展，`renderSlot` 组件测试，`preview --host` | D4–D6 | P1 | 无 |
| 21 | CSS 作用域、插槽内快捷键、主题令牌扩充、设置表单扩到复杂类型 | U4、U6–U8 | P1 | 9 |
| 22 | `mcp.client/v1`、窗口侧流式 progress、`accounts` 拿两家真服务验证 | S11、S12、S15 | P1 | 无 |
| 23 | 量 20 个和 100 个插件的内存和冷启动，评估每个插件一个 worker | S13 | P2 | 用户定第 4 点 |
| 24 | 系统右键和文件关联、托盘卡片插槽、手机端卡片、组织私有源 | S10、U10、U11、M9 | P2 | 8 |

## 来源

仓库内的位置都写在正文表格里，下面只列外部来源。查询日期都是 2026-12-10。

- [R3] Raycast 开发者文档首页：https://developers.raycast.com/
- [R4] Raycast：Create your first extension：https://developers.raycast.com/basics/create-your-first-extension
- [R5] Raycast：Security：https://developers.raycast.com/information/security
- [R6] Raycast：Lifecycle：https://developers.raycast.com/information/lifecycle
- [R7] Raycast 手册：AI Extensions、MCP、Cloud Sync：https://manual.raycast.com/ai/ai-extensions 、https://manual.raycast.com/ai/model-context-protocol 、https://manual.raycast.com/cloud-sync
- [R8] Raycast Teams：https://developers.raycast.com/teams/getting-started
- [R9] raycast/extensions 仓库：https://github.com/raycast/extensions
- [R11] Raycast：Prepare an extension for Store：https://developers.raycast.com/basics/prepare-an-extension-for-store
- [W2] Command Palette 扩展概览：https://learn.microsoft.com/en-us/windows/powertoys/command-palette/extensibility-overview
- [W4] Command Palette：Creating an extension：https://learn.microsoft.com/en-us/windows/powertoys/command-palette/creating-an-extension
- [W5] Command Palette：Publish via WinGet：https://learn.microsoft.com/en-us/windows/powertoys/command-palette/publish-extension-winget
- [W6] Command Palette：Publish to Store、Extension Gallery：https://learn.microsoft.com/en-in/windows/powertoys/command-palette/publish-extension-store
- [W7] winget configure：https://learn.microsoft.com/windows/package-manager/winget/configure
- [A1] Alfred Script Filter JSON：https://www.alfredapp.com/help/workflows/inputs/script-filter/json/
- [A2] Alfred Powerpack：https://www.alfredapp.com/powerpack/
- [A3] Alfred Gallery 提交规则：https://alfred.app/submit/
- [A5] Alfred 依赖：https://www.alfredapp.com/help/kb/dependencies
- [F1] Flow Launcher：https://github.com/Flow-Launcher/Flow.Launcher
- [F2] Flow Launcher 插件：https://flowlauncher.com/plugins
- [U1] uTools preload：https://www.u-tools.cn/docs/developer/information/preload.html
- [U2] uTools 团队 API（`onDbPull`）：https://www.u-tools.cn/docs/developer/api-reference/team.html
- [U3] V2EX 转述 uTools 非会员插件数量限制（二手）：https://v2ex.com/t/1129804
- [U4] uTools 付费插件 FAQ（这次只读到搜索摘要）：https://www.u-tools.cn/docs/developer/payment/faq.html
- [Z1] ZTools README：https://raw.githubusercontent.com/ZToolsCenter/ZTools/main/README.md
- [Q1] Quicker 动作分享：https://www.getquicker.net/Share/SubPrograms
- [V1] VS Code 扩展宿主：https://code.visualstudio.com/api/advanced-topics/extension-host
- [V2] VS Code 扩展运行时安全：https://code.visualstudio.com/docs/configure/extensions/extension-runtime-security
- [V3] Visual Studio Marketplace 的安全与信任：https://developer.microsoft.com/blog/security-and-trust-in-visual-studio-marketplace/
- [V4] VS Code Profiles：https://code.visualstudio.com/docs/configure/profiles
- [O1] Obsidian：The future of plugins：https://obsidian.md/blog/future-of-plugins/
- [O2] Obsidian：Plugin security：https://obsidian.md/help/plugin-security
- [O3] Obsidian Sync 设置：https://obsidian.md/help/sync/settings
- [B1] Homebrew Bundle 与 Brewfile：https://docs.brew.sh/Brew-Bundle-and-Brewfile
