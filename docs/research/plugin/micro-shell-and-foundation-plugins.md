# 极简主体和基座插件：把浮屿拆到只剩空岛，要动哪些地方

> 日期：2026-12-14。审查基线：`main` 的 `c508f4bbc`（0.3.18-beta.1 已发）。
>
> 问题：主体能不能只留「岛的外壳、插件内核、市场、系统原语」，其余功能全部变成市场插件；桌面组件等大块能不能做成「基座插件」给别的插件用；macOS 原生小组件怎么接。
>
> 范围：通读 `src/desktop/ui/features/`（36 个目录加 `builtins.json`，共 37 项）、`src/desktop/ui/windows/`（13 个）、`src/desktop/tauri/src/` 和 `crates/`、`packages/plugin-*`、`plugins/v3/official/`；用现有正式构建产物量体积；联网查 Apple、Microsoft、VS Code、Raycast、Seelen UI、Obsidian 的文档（来源在文末）。只读调研，没改业务代码。
>
> 已有文档只引用，不重复：[同权审查](everything-plugin-parity-audit.md)、[差距分析](plugin-developer-gap-analysis.md)、[桌面组件 SDK](desktop-widget-sdk-and-market.md)、[GPUI 版方案](../../architecture/history/gpui-shell-plan.md)、[按需加载](../../architecture/plugins/lazy-activation.md)。

标注说明：**实测**是这次量的或仓库里记着测法的数；**估计**是由实测推出来的，没有真拆过；**未核实**是没找到可靠依据的。

> **2026-12-15 用户已定 6 项决策：A B C C A B**（和第七节的推荐有三处不同）：
>
> 1. **A**：功能全部移出安装包，装什么下载什么。
> 2. **B**：基座管数据和布局，渲染器留主体；新卡片优先用 `fuyu-view/v1`。
> 3. **C**：全部做成公开服务，官方插件和第三方同权，不设授予表。
> 4. **C**：业务 Rust 大规模改写进 Node。
> 5. **A**：新用户首启是空岛加市场。
> 6. **B**：macOS 做一个通用小组件扩展，先花 1 周验证。
>
> 由此要多处理的风险：1A + 5A 下断网首启和老用户升级都依赖网络，迁移必须「新插件装好并跑起来之前不删旧的」；3C 要把约 500 个内部命令逐个设计成公开接口并过安全审查；4C 和刚完成的 E123 内核搬迁、GPUI 方案相冲，改写要按模块逐个做、保留 Rust 测试对照。分步计划见 [micro-shell-plan.md](../../architecture/history/micro-shell-plan.md)。

---

## 一、结论

### 先更正题目里的 6 个前提

题目写的时候，有些事已经变了。不先说清楚，方案会做重。

| 题目的说法 | 现在的代码 | 影响 |
|---|---|---|
| 收起条、呼吸灯、悬浮卡仅限内置直调 | 已有公开服务 `island.surface/v1`（E122.5），19 种贡献覆盖了 6 种 | 不用从零设计，补剩下的 13 种 |
| `EXTENSION_POINTS` 全写死在白名单 | 已有 `ctx.extensions`，插件能自己定义扩展点（E122.9）。**写死的只剩 `SLOTS`** | 「动态扩展点」只差界面插槽这一半 |
| 复用 `surface-card/v1` | 这个协议不存在，只在旧方案里当过暂名。落地的是 `fuyu-view/v1`（`packages/plugin-view/`），而且已经定义了 `desktop-card` 这个表面，只是还没有渲染器 | WidgetKit 直接接 `fuyu-view/v1` |
| 依赖基座要做自动连带安装 | 市场安装器已经会按 `fuyu.requires` 连带安装（`src/desktop/ui/features/updater/host/marketDependencies.mjs:12`）。只是市场 31 个插件里**没有一个用过** | 缺的是卸载提示、软依赖和真实验证 |
| Rust 模块都在 `src/desktop/tauri/src/` | 12-13 的 E123.4 已把大部分业务搬进 `crates/fuyu-kernel`（约 12.9 万行，含内联测试），不依赖 Tauri | 「下沉到 Node」要和刚做完的这件事一起算账 |
| 桌面画布长期是 WebView | 12-12 已拍板：岛、剪贴板、侧边翼、桌面组件都换成 GPUI，网页写的界面不再直接放在岛上（`docs/architecture/history/gpui-shell-plan.md`「已拍板的决定」） | **影响最大**：照现在的 React 画布做基座，到 GPUI 阶段 3 要重写一遍 |

### 直接回答四个问题

**1. 离真正的「万物皆插件」还差哪几块？五块，按硬度排：**

1. **界面是一次性全打包的。** `src/desktop/ui/windows/island/slots/pluginFiles.ts:1-6` 用 6 条 `import.meta.glob(..., { eager: true })` 把所有功能的岛上代码静态拉进来，岛、侧边翼、桌面组件三个窗口都 import 它。这是最大的一处耦合，比任何一个特权接口都关键。
2. **内置界面绕开服务直连 Rust。** 36 个功能目录里有 462 处 `invoke` 调用；全仓 `#[tauri::command]` 约 650 个，给插件宿主用的 `#[host_service]` 只有约 150 个。剪贴板界面用 55 个命令，插件能用的只有 5 个。
3. **身份认的是「是不是内置」，不是「有没有被授权」。** `ctx.rust`、无作用域的服务名、主宿主运行层、安全模式里的保留资格，都按 `source === "builtin"` 判断。功能一搬到市场，四样一起丢。
4. **插槽不能由插件定义**，插件窗口也只画自己的界面（`src/desktop/ui/windows/plugin-window/PluginWindowApp.tsx:26-40` 按 `owner` 过滤）。
5. **13 种岛体贡献还没公开**，消息横幅、刘海双翼提示、封面染色都在里面。

**2. 主体能瘦到多轻？比期待的少，而且有一项会变重：**

| | 现在 | 功能全部拆出后 | 依据 |
|---|---|---|---|
| Windows 安装包 | 21.5 MB | 只拆界面约 19–20 MB；连业务 Rust 一起拆约 16 MB | 现值实测，其余估计 |
| Mac dmg | 28.6 MB | 约 26–27 MB；约 21 MB | 同上 |
| 岛首屏脚本 | 2.13 MB（压缩后 770 KB） | 约 1.25–1.35 MB | 现值实测，其余估计 |
| 冷启动到岛出现 | 约 724 ms | 最多快 20–40 ms | 载入窗口代码只占 76–80 ms，且和别的步骤并行 |
| 闲置内存 | 约 362 MB（Windows 正式包，0.3.16-beta.10） | 功能界面约省 20–40 MB；**但插件若照市场默认跑在线程池里，反而多约 100 MB** | 线程池那一项实测 |

安装包的大头是 Rust 程序本体（Mac 上 60 MB 未压缩），不是前端（压缩后 4.1 MB）。内存的大头是 WebView（362 MB 里占 265 MB），不是功能。**想让主体真正变轻，靠的是 GPUI 换壳（GPUI 方案按另一套口径估计，从 500–565 MB 降到 170–290 MB），不是拆插件。** 拆插件的收益在别处：功能能独立更新、能被替换、故障不连累主体。

**3. 基座模式怎么转？** 基座是「拥有一块画面或一类资源、给别的插件用」的官方插件。它靠主体里一张**写死的授予表**拿到特权，而不是靠自己声明。画布和窗口层级这种渲染能力留在主体休眠，基座拿走布局、数据、设置页和对外服务。这样换 GPUI 时只换渲染器，基座和所有桌面组件插件不用动。

**4. macOS 原生小组件怎么做？** 能做，走双轨。`Fuyu.app` 里带一个通用的 SwiftUI 扩展，读浮屿写好的 `fuyu-view/v1` 快照，画成原生控件；插件作者不写 Swift。它只适合「看一眼」和「点一下」的卡片，一天约 40–70 次刷新，替代不了现在的自由画布。

### 总的建议

**拆所有权，不急着拆安装包。** 把功能做成独立包、独立版本、可卸载，但安装包里带一份离线种子。这样断网首启、老用户升级、回退三件事都不依赖网络，代价是安装包暂时不变小。等 GPUI 换壳完成，再决定要不要出「不带种子」的极简版。

---

## 二、现状解剖

### 2.1 功能怎么挂进主程序

```mermaid
flowchart LR
  F["36 个功能目录<br/>features/*/plugin/*.tsx"] -->|"6 条 eager glob<br/>pluginFiles.ts:1-6"| B["slots/builtins.ts"]
  B --> I["岛窗口"]
  B --> S["侧边翼<br/>SideDockWindow.tsx:27"]
  B --> D["桌面组件画布<br/>DesktopWidgetsApp.tsx:53"]
  F -->|"eager glob<br/>featureSettings.ts:1"| ST["设置窗口"]
  R["lib.rs setup + 延后启动<br/>:287-307、:490-553"] --> T["约 20 个模块初始化"]
```

- **关掉一个内置功能，代码照样进首屏。** 开关只让插槽不显示（`src/desktop/ui/features/plugin-kernel/slots.ts:224` 的 `setDisabledOwners`），不影响打包和加载。
- **每块屏的桌面画布都把全部功能载一遍。** 用 esbuild 按来源归因（实测，口径见 2.6）：画布的首屏脚本里有约 620 KB 来自 AI 会话、消息、截图等功能，画布自己的代码只有约 50 KB。
- Rust 一侧，`src/desktop/tauri/src/lib.rs:383-446` 把 62 个模块的命令编进同一张表，`:294-307` 和 `:490-553` 逐个调用初始化。

### 2.2 功能目录去留表

读法：「命令」是界面里直接 `invoke` 的不同 Rust 命令数；「岛体特权」列出这个功能用到、而第三方**现在用不了**的贡献；难度 1 到 5，5 最难。目录都在 `src/desktop/ui/features/` 下。

| 目录（清单 id） | TS 行数 | 命令 | 岛体特权 | 归属 | 难度 | 主要阻碍 |
|---|---:|---:|---|---|---:|---|
| `plugin-kernel` | 5434 | — | 聚合器本身 | L0 | — | 插槽表、宿主连接、授权界面，不拆 |
| `updater`（必需） | 7382 | 15 | badge | L0 | — | 市场客户端和应用更新。市场逻辑跑在 Node 里，见 5.1 |
| `device-events` | 1853 | 0 | alert | L0 + L2 | 3 | 一个插件提供了 11 个系统服务（`src/desktop/ui/features/builtins.json:23`），要拆成「系统服务」和「设备提示」 |
| `island-bridge` | 278 | 1 | — | L0 | 2 | 本地接口到岛的应答回路，岛没了也得在 |
| `desktop-widgets`（未进清单） | 1834 | 12 | — | L1 | 4 | 见第四节 |
| `clipboard` | 8761 | 55 | notice | L1 | 5 | 专用双窗口、图片协议 `fuyu-clip://`（`src/desktop/tauri/src/lib.rs:185`）、顺序粘贴 |
| `screenshot` | 5615 | 56 | line（最高档、下垂）、notice、busy | L1 | 5 | 每屏一个遮罩窗、贴图窗、录屏；原始像素不能走 JSON |
| `agent-status`（`agents`） | 21206 | 69 | status、popup、side、alert、line 插话 | L1 | 5 | 体量最大；审批服务不可替换；收起条状态灯 |
| `messages` | 8606 | 24 | summary、preview、popup、side、page、reveal 强制 | L1 | 5 | 用到的特权种类最多，横幅全靠它们 |
| `search` | 4172 | 0 | — | L1 | 2 | 界面零直连，适合当第二个试点 |
| `ai-services` | 2334 | 17 | — | L1 | 3 | `mcp.client/v1` 不可替换；翻译窗和截图都 import 它 |
| `sync`（未进清单） | 2427 | 21 | — | L0 引擎 + L2 界面 | 3 | 没有 `plugin/` 目录，由设置页直接 import |
| `todos` | 13460 | 17 | line、side | L2 | 4 | `main.tsx` 里 `TodosGate` 包住岛、侧边翼、画布三个窗口 |
| `calendar` | 4520 | 8 | line（会议档）、trail | L2 | 3 | 行尾「入会」按钮没有公开对应 |
| `media`（`music`） | 5274 | 16 | line、side、style（封面染色） | L2 | 4 | 封面、玻璃染色、音频电平、任务栏歌词窗 |
| `timer` | 3429 | 6 | notice | L2 | 3 | 到点提醒靠 `island.notice/v1` |
| `file-shelf` | 1775 | 16 | side | L2 | 3 | 原生拖出、系统分享 |
| `translation` | 1120 | 8 | line（最高档、下垂）、busy | L2 | 3 | 独立翻译窗；70 档速览条 |
| `voice-input` | 863 | 8 | notice | L2 | 3 | 录音波形条；模型已按需下载 |
| `actions` | 7794 | 2 | notice、busy、reveal 强制 | L2 | 2 | `.fuyuaction` 文件关联在主体 |
| `ask` | 888 | 3 | — | L2 | 2 | 截图追问面板反向 import 它 |
| `text-actions` | 568 | 0 | — | L2 | 1 | 无 |
| `claude-usage` | 1551 | 8 | hint | L2 | 2 | 收起条要放 2 个以上用量环，超过每插件 2 个的上限 |
| `session-ring` | 447 | 0 | 私有装饰通道 | L2 | 2 | 走 `useProvideIslandDecor`，没有公开对应 |
| `center-pattern` | 1130 | 2 | 私有装饰通道 | L2 | 2 | 同上 |
| `cc-connect` | 869 | 16 | — | L2 | 2 | 引导页静态 import 它 |
| `ssh-tunnel` | 383 | 4 | — | L2 | 2 | 同上 |
| `local-api` | 1165 | 9 | line、notice | L0 服务 + L2 界面 | 3 | **公开接口 `ctx.activities` 的岛上显示写在这个目录里**（`plugin/activityContributions.ts`），要先搬进 `plugin-kernel` |
| `app-notices` | 364 | 4 | — | L2 | 2 | 系统通知监听是共享采集器 |
| `system-levels` | 435 | 4 | alert | L2 | 3 | 隐藏系统音量条；刘海双翼 |
| `caps-lock` | 617 | 2 | alert、style | L2 | 2 | 刘海双翼 |
| `device-use` | 148 | 1 | side、glow（90/80 档） | L0 | 2 | 摄像头、麦克风占用提示属于隐私指示，不该能被卸载 |
| `theme-market` | 645 | 1 | — | L2 | 2 | 提供 `appearance/v1`，读取部分留主体 |
| `daily-widgets`（未进清单） | 1760 | 4 | notice | L2 | 2 | 6 个小组件混在一起，拆成几个 |
| `system-widgets`（未进清单） | 1577 | 6 | — | L2 | 2 | 设置页预览反向 import |
| `peripheral-battery`（未进清单） | 608 | 4 | alert | L2 | 2 | 同上 |

合计约 12.1 万行 TS、3.3 万行 CSS。**真正难的只有 4 个：剪贴板、截图、AI 会话、消息。** 它们占行数的 36%，占直连命令的近一半。

另外，壳层自己也直接 import 了功能：引导页和托盘卡片一共引了 9 个（`agent-status`、`cc-connect`、`calendar`、`clipboard`、`ssh-tunnel`、`media`、`screenshot`、`file-shelf`、`updater`）；设置页的布局预览引了 10 个功能的 `page.ts`（`src/desktop/ui/windows/settings/island-layout/builtinPages.ts:2-11`）。

### 2.3 窗口去留表

`tauri.conf.json` 里预定义的窗口全是 `"create": false`，都由 Rust 按需创建。Rust 路径省略 `src/desktop/tauri/src/`。

| 窗口 | 谁创建 | 常驻吗 | 归属 | 拆分要补的原语 |
|---|---|---|---|---|
| `island` | `island/lifecycle.rs:141` | 默认常驻，可整个关掉 | L0 | — |
| `settings` | `settings_window/mod.rs:193` | 关掉即销毁 | L0 | — |
| `plugin-window`、`plugin-try` | 插件窗口管理、试用 | 按需 | L0 | 让窗口能画别的插件的界面（3.3） |
| `onboarding` | `onboarding_window/` | 按需 | L0 | 去掉对功能目录的静态引用 |
| `tray-menu` | `tray_menu/window.rs:101` | 隐藏 2 分钟后销毁 | L0 | 功能块改走 `tray-menu.card/v1` |
| `drag-grid` | `island/drag_grid_window.rs:128` | 只在拖岛时 | L0 | — |
| `desktop-widgets-<n>` | `desktop_widgets/runtime.rs:308` | 开着就常驻，每屏一个 | L1 用，渲染器留 L0 | 第四节 |
| `side-left`、`side-right` | `side_dock/mod.rs:326` | 开着就常驻 | L1 用，渲染器留 L0 | 同一套「表面宿主」 |
| `clipboard`、`clipboard-preview` | `clipboard_history/background.rs:216` | Windows 默认预热 | L1 | 预热和隐藏保活；跟随另一个窗口停靠 |
| `screenshot-<n>`、`pin-*` | `screenshot/session.rs:448`、`screenshot/pin.rs:77` | 用完销毁，Windows 留 3 分钟 | L1 用，遮罩留 L0 | 每屏全覆盖、独占键盘、原始像素共享；贴图最小边 16，插件窗口最小 48 |
| `translation` | `translation/background.rs:71` | 隐藏 3 分钟后销毁 | L2 | 现有 `ctx.windows` 基本够，缺隐藏保活 |
| `taskbar-lyrics` | `taskbar_lyrics/mod.rs` | 开着就常驻，仅 Windows | L2 用，嵌入留 L0 | 任务栏槽位：`ctx.windows` 没有 `layer: "taskbar"` |

`ctx.windows` 已经有的（**不是缺口**）：不抢焦点、全屏上浮、无框、防截屏、透明度、光标锚定、指定显示器、区域穿透（最多 64 个矩形）、桌面层（`packages/plugin-base/src/app/context.d.mts` 的 `PluginWindowSpec`）。上限是每插件 8 个、全局 24 个（`crates/fuyu-kernel/src/plugin_kernel/plugin_windows/mod.rs:22-23`）。

**还缺 6 样**：① 画别的插件的界面；② 隐藏保活和预热；③ 停靠到另一个窗口旁边；④ 最小边降到 16；⑤ 任务栏槽位；⑥ 截图用的「每屏冻结画面加选区」会话。第 ⑥ 样不建议做成通用窗口能力：多屏高分辨率的原始画面走 JSON 会很慢，应该由主体做完选区，只把结果交给插件。

### 2.4 内置独享的特权，逐条

| 特权 | 判断写在哪 | 搬到市场后会怎样 |
|---|---|---|
| `ctx.rust.call` / `on` | `packages/plugin-base/src/host/rust.mjs:8,20-31`，只认 `source === "builtin"` | 抛 `forbidden`。11 个内置插件约 57 处调用立刻失败 |
| 提供 `todos/v1` 这类不带作用域的服务 | `host/service-policy.mjs:190-202` 的 `mayProvide` | 抛 `service-scope`，只能叫 `fuyu.<名字>/v1` |
| 18 个不可替换的服务 | `host/builtins.mjs:12` | 写进 `replaces` 也会被去掉，没有人能提供 `approvals/v1` |
| 在主宿主里跑 | `host/tiers.mjs:46-68` | 默认进线程池，堆上限 48 MB；多一跳调用 |
| 三种岛上通知：`ctx.island.notify`、`offer`、`onNoticeAction` | `app/island.mjs:25,54` | 方法不存在 |
| 4 个只给内置的插槽：`island.alert`、`notice`、`line`、`side` | `packages/plugin-base/src/protocol.mjs:57-60`，执行在 `src/client/slots.mjs:110` | 抛 `forbidden` |
| 插槽组件能拿到完整的内部参数 | `features/plugin-kernel/externalSlotProps.ts` | 参数被清洗，`island.page` 只收到空对象 |
| 每个插槽不限条数 | `client/slots.mjs:120-126` | 收起条最多 2 项，设置分类最多 2 个（AI 会话现在登记了 11 个） |
| 第三方安全模式里保留 | `packages/plugin-base/src/host/gate.mjs:7` | 连着崩两次，剪贴板和 AI 会话一起停掉 |
| 后台启停 | `builtins.json` 的 `background` 对应 Rust 里约 20 处 `builtins::register` | 没有登记入口，监听线程起不来 |

表里没写全的路径都在 `packages/plugin-base/src/` 下。

**存储**：5 个功能目录仍直接读写 `localStorage`：`caps-lock`、`desktop-widgets`、`media`、`messages`（邮件、QQ、微信三处）、`agent-status`。另有 `todos` 的项目编辑草稿。这些键以后归谁，迁移时要逐个登记。

### 2.5 启动时哪些后台不听插件开关

约 20 处后台听开关。下面这些**不听**，是「关了功能还在跑」的来源：

| 线程 | 位置 | 间隔 | 该怎么办 |
|---|---|---|---|
| `foreground-fullscreen` | `src/desktop/tauri/src/system/fullscreen.rs:67` | 固定 800 ms | 留主体，但没有岛和勿扰需求时该停 |
| `fuyu-calendar` | `calendar/background.rs:295` | 关着也每 60 秒醒一次 | 改成关着时不起线程 |
| `fuyu-sync` | `src/desktop/tauri/crates/fuyu-kernel/src/sync/engine.rs:125` | 没配同步时阻塞等待 | 没配就不起 |
| `fuyu-todos`、`fuyu-timer`、`fuyu-agent-background` | 内核各自的 `worker.rs`、`service.rs`、`quota/runner.rs` | 关着时挂起 | 改成第一次启用再起 |
| `im-sources-installed` | `src/desktop/tauri/src/im_sources/mod.rs:254` | 启动时一次 | 改成打开来源设置时再查 |
| `fuyu-reminders`、`fuyu-update-bg` | `src/desktop/tauri/crates/fuyu-kernel/src/outlet.rs:135`、`system/update_background.rs:189` | 挂起或 60 秒 | 留主体 |

挂起的线程几乎不占资源，这张表的意义在于规矩：**主体里不该有任何一个业务线程在没人用时存在。** 做成休眠原语之前要先满足它。

### 2.6 体积和内存的测算

**怎么量的**：体积用 12-13 的正式构建产物（`src/desktop/ui/dist`、`target/release`）和 0.3.18-beta.1 的发布文件。脚本归因用 esbuild 从窗口入口做依赖分析。Rust 归因读 12-14 调试版的符号表：正式版去掉了符号，所以**只能看比例，不能当正式版的精确值**。

安装包里有什么（Mac）：

| 部分 | 大小 | 说明 |
|---|---:|---|
| 主程序 `fuyu` | 60.5 MB 未压缩 | 代码段 56.8 MB，里面已含压缩过的前端 |
| 前端产物 | 11.4 MB，压缩后约 4.1 MB | JS 2.6、字体 0.67、提示音 0.5、CSS 0.24、图片 0.15 |
| 插件宿主 + 29 个内置宿主脚本 | 3.1 MB 未压缩 | 内置部分 1.3 MB，其中 `updater` 占 369 KB、`actions` 177 KB |

Rust 代码按模块占比（调试版符号，合计 64.3 MB）：

| 模块 | 占比 |
|---|---:|
| 浮屿自己的代码（内核 + 壳 + 平台层） | 约 36% |
| 其中可算业务的：AI 会话 5.2%、同步 2.1%、剪贴板 1.7%、待办 1.2%、截图 0.9%、用量 0.8%、日历 0.8%、审批 0.6%、歌词 0.6%、邮件 0.6% 等 | 合计约 19% |
| 只被业务用到的依赖（邮件协议、局域网发现、GIF 编码、日历规则等） | 约 4% |
| `tokio`、`tauri`、`serde_json`、TLS、图像解码等公共依赖 | 其余大半 |

所以就算把所有业务 Rust 连依赖一起拿走，主程序也只小约 23%。

岛窗口首屏脚本：功能目录合计约 620 KB，占 2.13 MB 的 30%；`i18n-core` 354 KB 里大部分是功能文案，跟着功能走还能再少 200 KB 左右（估计）。

**内存上要当心的一笔账**（实测，见 [measurements.md](../../architecture/plugins/v3-progress/measurements.md)「三域故障隔离」）：

| 情况 | Windows | Mac |
|---|---:|---:|
| 内置都在主宿主，没有第三方插件 | 34.4 MB | 40.0 MB |
| 8 个市场插件占满 4 个线程 | 134.3 MB | 145.0 MB |

市场插件默认进线程池，每个线程约 25 MB。28 个内置功能原样搬到市场，宿主会多约 100 MB，比省下来的还多。**基座和官方插件必须能留在主宿主**，这是 3.2 授予表的一个硬理由。

顺带一个没查清的事：Windows 安装包从 0.3.9-beta.1（11-14 发布）的 10.2 MB 涨到了 0.3.18-beta.1（12-14 发布）的 21.5 MB，正好一个月翻倍。原因没有拆开查，值得单独看。

---

## 三、三层架构和契约

### 3.1 总图

```mermaid
flowchart TB
  subgraph L2["L2 业务插件：随便装、随便卸"]
    direction LR
    T["待办 · 日历 · 计时 · 音乐"]
    U["翻译 · 随手问 · 语音 · 用量环"]
    X["天气 · 股票 · 第三方……"]
  end
  subgraph L1["L1 基座插件：拥有一块画面或一类资源"]
    direction LR
    DW["桌面组件"]
    SE["搜索面板"]
    CP["截图贴图"]
    CB["剪贴板"]
    AI["AI 服务"]
    AG["AI 会话"]
    MS["消息"]
    SD["侧边翼"]
    CN["连接（手机、同步界面）"]
  end
  subgraph L0["L0 主体"]
    direction LR
    SH["岛外壳 + 空面板<br/>表面渲染器"]
    PK["插件内核 + 市场"]
    HAL["休眠的系统原语<br/>和领域引擎"]
  end
  L2 -->|"requires / enhances<br/>插槽 · 扩展点 · 服务"| L1
  L1 -->|"授予表里的原语"| L0
  L2 -->|"公开服务"| L0
```

**什么算 L1**，两条都要满足：① 别的插件往它这里放东西，或离了它就没意义；② 它独占一块画面、一个系统资源或一条数据流。只提供服务、不独占东西的留在 L2，L2 也可以 `provides`。

### 3.2 归属表

**L0 主体**

| 部分 | 内容 |
|---|---|
| 岛外壳 | 收起条、展开面板、拖放网关、手势、悬浮卡、岛面仲裁器、主题读取、隐私指示灯 |
| 表面渲染器 | 岛、桌面画布、侧边翼、任务栏槽位、截图遮罩。平时不创建窗口，基座启用才唤醒 |
| 内核 | 插件宿主、市场客户端（`updater`）、授权、凭据、命令、意图、`reminders/v1` 出口 |
| 系统服务 | 现在挂在 `device-events` 名下的 11 个：`system-context`、`system-control`、`pointer-monitor`、`selection`、`mobile-grants`、`computer-control`、`windows.manage`、`notifications`、`capture`、`ocr`、`drag`，改由主体直接提供 |
| 固定窗口 | 设置、引导、托盘、插件窗口、插件试用 |

**L1 基座插件**（都是官方插件）

| 插件 | 接管的目录和窗口 | 对外服务 | 插槽和扩展点 | 用到的 L0 原语 |
|---|---|---|---|---|
| `@fuyu/base-desktop-widgets` | `features/desktop-widgets`、`windows/desktop-widgets` | `fuyu.desktop-widgets/v1`（新） | `desktop.widget/v1` | 桌面层、命中区、遮挡检测、壁纸、媒体授权 |
| `@fuyu/base-search` | `features/search` | `search/v1` | `search.sources/v1` | 聚焦岛的全局热键 |
| `@fuyu/base-capture` | `features/screenshot`、`windows/screenshot`（编辑和贴图部分） | `screenshot.actions/v1` | `screenshot.actions/v1` | 选区会话、抓屏、识字、原生拖出、录屏 |
| `@fuyu/base-clipboard` | `features/clipboard`、`windows/clipboard` | `clipboard/v1`、`clipboard.actions/v1` | `clipboard.actions/v1` | 剪贴板监听、粘贴、`Win+V` 接管、图片协议 |
| `@fuyu/base-ai` | `features/ai-services` | `ai/v1`、`translator/v1`、`mcp.client/v1` | `translator.engines/v1` | 凭据、代理 |
| `@fuyu/base-agents` | `features/agent-status`、审批 | `agents/v1`、`agents.control/v1`、`agents.transcript/v1`、`approvals/v1` | `agents.sources/v1`、`agents.controls/v1` | 会话采集引擎、审批端口、终端聚焦 |
| `@fuyu/base-messages` | `features/messages` | `messages/v1`、`island-notices/v1` | `messages.sources/v1` | 系统通知采集、Dock 角标、窗口激活 |
| `@fuyu/base-side-dock` | `windows/side-dock` | `fuyu.side-dock/v1`（新） | `side-dock.action/v1` | 边缘窗口、悬停检测 |
| `@fuyu/base-connect` | `features/sync` 的界面、官方插件 `mobile-bridge` | `fuyu.mobile/v1` | 手机卡片 | 同步引擎、配对、`mobile-grants/v1` |

**L2 官方业务插件**

| 来自 | 插件 | 依赖 |
|---|---|---|
| `todos`、`calendar`、`timer`、`media`、`file-shelf` | 各一个，继续提供 `todos/v1`、`calendar/v1`、`timers/v1`、`media/v1`、`file-shelf/v1` | 无 |
| `translation`、`ask`、`text-actions` | 各一个 | 必须有 `base-ai` |
| `claude-usage`、`session-ring`、`cc-connect`、`ssh-tunnel` | 各一个 | 必须有 `base-agents` |
| 邮件、微信、QQ、`app-notices`、其余聊天来源 | 每个来源一个 | 必须有 `base-messages` |
| `daily-widgets`、`system-widgets` | 拆成世界时钟、倒数日、习惯、番茄钟、系统状态、快捷启动。前两个和番茄钟已有同名官方插件，合并即可 | 有 `base-desktop-widgets` 时多出桌面卡片 |
| `voice-input`、`actions`、`caps-lock`、`system-levels`、设备提示、`peripheral-battery`、`center-pattern`、`theme-market`、`local-api` 界面 | 各一个 | 无 |

`同步` 的引擎留在主体，只把界面给 `base-connect`。理由：新电脑要靠它把插件名单和配置拉回来，这时基座可能还没装上。

### 3.3 动态插槽：只差界面这一半

**现状**（都在 `packages/plugin-base/src/`）：

| | 扩展点 | 插槽 |
|---|---|---|
| 插件能自己定义吗 | 能，`ctx.extensions.define`（`app/extensions.mjs`） | 不能，`SLOTS` 是常量（`packages/plugin-base/src/protocol.mjs:46`） |
| 命名 | `<作用域>.<名字>/v<N>`，抢别人的名字会被拒 | 无 |
| 先贡献、后定义 | 能，先存着，定义后补发 | 不能，先 `add` 会抛 `no-slot`（`client/slots.mjs:102`） |
| 校验 | 清单里带 JSON Schema，最大 16 KB、深 6 层 | 只有固定字段 |
| 能传什么 | 只有 JSON 和回调 | React 组件 |
| 卸载清理 | 自动 | 贡献方自动；没有「插槽主人卸载」这件事 |

底层注册表其实已经有 `define`（`client/slots.mjs:97`），只是没开放给插件（`client/slot-service.mjs` 只有 `add`）。所以这是补齐，不是重写。

**协议**：清单加 `fuyu.slotPoints`，和 `fuyu.extensionPoints` 对称：

```json
{
  "name": "@fuyu/base-desktop-widgets",
  "fuyu": {
    "slotPoints": {
      "desktop.widget/v1": {
        "surface": "desktop",
        "kind": "list",
        "perPlugin": 8,
        "accepts": ["view", "react"],
        "meta": { "type": "object", "properties": { "sizes": { "type": "array" } } },
        "props": ["instanceId", "size", "width", "height", "visible", "config"],
        "permission": null
      }
    }
  }
}
```

| 要点 | 定法 |
|---|---|
| 归属窗口 | 写在 `surface` 里。现在靠名字第一段猜窗口（`client/slots.mjs` 的 `slotWindow`），第三方的 `alice.notes/v1` 会被当成叫 `alice` 的窗口 |
| 命名 | 第三方只能用自己的作用域。`desktop.widget/v1` 这种老名字走授予表，保证已发布的插件不用改 |
| 先后顺序 | 先 `add` 的进等待区，主人启用后补上；主人停用时界面收起、登记保留 |
| 界面形式 | `view`（`fuyu-view/v1`）优先，`react` 是过渡。GPUI 换壳后 `react` 项只显示「打开」入口 |
| 安全 | 参数按 `props` 白名单过滤，沿用 `externalSlotProps.ts` 的做法；每项一层错误边界；主人读不到贡献方的数据，只拿到可渲染的节点 |
| 类型 | 基座发一个只含类型的 npm 包，用 `declare module` 扩充 `SlotPropsMap`。插件作者装它当开发依赖 |
| 校验 | `fuyu-plugin check` 遇到不认识的插槽，去 `requires` / `enhances` 指向的插件清单里找；找不到才报错 |

要改的地方（按依赖顺序）：

1. `packages/plugin-manifest`：字段、校验、JSON Schema。
2. `packages/plugin-base/src/client/slots.mjs`：规则加 `surface` 和主人；等待区；主人卸载时收起。
3. `packages/plugin-base/src/client/slot-service.mjs`：开放 `define` 和渲染组件。
4. `src/desktop/ui/features/plugin-kernel/slots.ts:192-218`：5 张写死的表改成按 `surface` 查。
5. `packages/plugin-base/src/host/clients.mjs`：现在硬编码 `desktop.widget/v1` 来判断桌面窗口，改成读 `surface`。
6. `features/plugin-kernel/DormantSlotHost.tsx`：休眠占位现在只认两个插槽，改成通用。
7. `packages/plugin-cli/src/check.mjs:20,50-80`、`compat.mjs`、预览、截图，和 `packages/plugin-review`。
8. `PluginWindowApp.tsx:26-40`：窗口主人是基座时，允许画登记在它插槽里的别家界面。

**外部参照**：Seelen UI 的做法几乎一样：插件按组件 id 声明目标，核心只负责转发、不校验内容，格式由目标组件自己定 [S1]。我们多做一步校验，因为要在安装前就告诉用户「装了也用不上」。

### 3.4 依赖模型：硬依赖、软依赖、授予表

**硬依赖已经有了**，`fuyu.requires` 键是插件名、值是版本范围（`packages/plugin-manifest/src/manifest.mjs:156`），缺了就停在 `waiting`（`packages/plugin-base/src/host/gate.mjs:92-96`）。要补四处：

| 缺口 | 现在 | 补法 |
|---|---|---|
| 卸载或停用基座时不提醒 | `market.mjs` 的 `uninstall` 没有反查，下游只是悄悄变成 `waiting` | 弹窗列出受影响的插件，给「一起停用」「取消」 |
| 手动装 `.fuyu` 不拉依赖 | 只有市场安装会 | 提示缺哪个，联网时给一键补装 |
| 基座升大版本 | 不检查下游 | 有下游不兼容时挂起这次更新，和现有的「待确认」合并 |
| 循环依赖 | 安装时有防重，没有明确报错 | `check` 和市场审核都拒绝 |

**软依赖是新东西**，加 `fuyu.enhances`：

```json
{ "fuyu": { "enhances": { "@fuyu/base-desktop-widgets": "^1.0" } } }
```

- 不装、不等、不报错。装了且版本对，对应的插槽和客户端代码才下发。
- 市场详情写「装上桌面组件后，还能放到桌面」，给一键安装。
- 基座后来才装：已装插件自动多出桌面卡片，通知里说一次。

VS Code 用 `extensionDependencies` 表示真依赖、`extensionPack` 表示「一起装」，文档明确要求两者不混用 [V1]。浮屿的 `requires` 和套装正好对应，`enhances` 是它没有的第三种。Obsidian 的清单没有依赖字段，插件只能在运行时摸别人的对象 [O1]，是反面例子。

**授予表**解决 2.4 里那些「只认内置」的判断。放在主体里，跟着程序发布：

```js
export const FOUNDATIONS = Object.freeze({
  "@fuyu/base-clipboard": {
    tier: "main",
    services: ["clipboard/v1", "clipboard.actions/v1"],
    rust: ["clipboard.*"],
    backgrounds: ["listener", "windows"],
    slots: [],
    lane: "foundation",
    safeMode: true
  }
});
```

- 只有「官方发布 + 市场签名核对通过 + 名字在表里」三条都满足才生效。插件自己声明没用。
- 原来写 `source === "builtin"` 的地方，改问 `grantOf(entry)`。内置插件也走这张表，两条路合成一条，过渡期不分叉。
- 用户从别的源装了同名插件，拿不到授予。
- 表要加权限，必须发新版主体。这是故意的：市场签名被攻破时，攻击者也拿不到新的底层权限。

第三方能不能做基座？**能定义插槽、扩展点、服务，拿不到授予表里的底层权限。** `@alice/notes` 完全可以是笔记领域的基座。

### 3.5 岛面协议：补完剩下的 13 种

现有的 `island.surface/v1` 护栏很完整，直接沿用：

| 护栏 | 现值 | 位置 |
|---|---|---|
| 主行优先级 | 25 / 32 / 48，硬封顶在 AI 插话（50）之下 | `app/islandSurfaceValidate.mjs`、`islandSurfaceBridge.ts:26` |
| 呼吸灯优先级 | 常亮 35、呼吸 42，硬封顶在「AI 做完了」（50）之下 | 同上 |
| 限速 | 250 毫秒合并；10 秒最多 30 次；探出冷却 30 秒；停留最多 10 秒 | `app/islandSurface.mjs:19-23` |
| 用户开关 | 每个插件三个：显示、呼吸灯、探出。**探出默认关** | `lib/plugin-surface-prefs/prefs.ts` |

19 种贡献逐个对：

| 贡献 | 谁在用 | 公开了吗 | 建议 |
|---|---|---|---|
| `line` | 歌词、会议、AI 标题、译文 | 部分：一行纯文本 | 加 `segments`（图标、进度、倒计时）；下垂和「总是显示」只给基座档 |
| `glow` | 消息、AI、隐私 | 有，只能选 5 种语义色 | 够用 |
| `playback` | 音乐 | 有，`setProgress` | 够用 |
| `hoverCard` | 6 个功能 | 有，缺封面和分类 | 加 `cover`（走授权过的图片地址） |
| `reveal` | 消息、截图、动作 | 有，只有「允许时」一档 | 「强制探出」只给基座档 |
| `hold` | 音乐、待办、消息 | 部分：只能跟着探出，最多 10 秒 | 加「进行中」状态，用户能按插件关 |
| `trail` | 日历「入会」 | 无 | 新增 `setTrail`：一个图标按钮，绑一条命令 |
| `side` | 7 个功能 | 无 | 新增 `setSideRow`：图标 + 短文字，固定高 28 |
| `notice` | 8 个功能 | 无 | 新增 `showBanner`，把这三种合成一个声明：标题、正文、两个按钮、时长 |
| `preview` | 消息 | 无 | 同上 |
| `summary` | 消息 | 无 | 同上，`grow` 只允许三档大小 |
| `alert` | 音量、大写锁定、设备 | 无 | 新增 `flashWings`：左右各一个图标或数值，最多 2 秒 |
| `popup` | AI 审批、消息 | 无 | 新增 `requestPage`：请求展开自己的页。紧急档只给基座 |
| `badge` | 更新提醒 | 无 | 新增 `setBadge`：只能标自己的页 |
| `status` | AI 会话 | 无 | 留给基座档，全岛只有一个状态灯 |
| `style` | 封面染色、大写锁定 | 无 | 只开放 `tint`：一个颜色，主体负责保证对比度。不开放类名和 CSS 变量 |
| `busy`、`hint`、`page` | 内部协调 | 无 | 不公开。改由上面几种自动推出来 |

**仲裁**按车道排，同一车道内新的优先：

| 车道 | 谁 | 主行 | 呼吸灯 |
|---|---|---:|---:|
| 隐私和系统 | 主体：摄像头、麦克风、更新 | — | 80–90 |
| 基座 | 授予表里 `lane: "foundation"` 的 | 50–79 | 50–79 |
| 进行中 | 任何插件 | 30–48 | 35–42 |
| 背景 | 任何插件 | 1–29 | — |

**防霸屏**再加三条：

1. **必须有期限。** 除背景档外，不写时长就用默认值，插件停用立即清掉。
2. **注意力额度。** 横幅和探出合计 10 分钟最多 3 次。用户点了按钮就还一次；连着 3 次被直接关掉，降到背景档并在插件页说明。
3. **尊重勿扰。** 统一走主体的 `notice_pause`（全屏游戏、演示），插件绕不过。

这套全是 JSON，Tauri 版和 GPUI 版能用同一份。

### 3.6 Rust 怎么处置

先说和题目不同的判断：**不建议大规模下沉到 Node。** 理由有三个：

- 业务 Rust 12-13 刚搬进 `fuyu-kernel`，不依赖 Tauri，GPUI 版直接用。改写成 JS 等于把这件事作废。
- 省不了多少：业务代码占 19%，而 Node 那边同样的逻辑要占堆内存。
- 整个 Rust 侧约 3000 个测试，多数守着这些业务逻辑，重写的回归风险很大。

所以在三种策略之外，把「休眠」分成两类：**系统原语**（没有业务含义）和**领域引擎**（有业务，但没人启用时不起线程、不开文件）。

| 处置 | 模块 | 说明 |
|---|---|---|
| **留在主体，一直在** | `island`、`tray*`、`settings_window`、`plugin_kernel`、`kernel`、`home_dir`、`system` 的更新和自启、`webview_*`、`dev_lane`、`coexist` | 外壳自己要用 |
| **休眠原语** | `win32`、`macos`、`platform`、`media_control`、`device_events`、`device_use`、`system_levels`、`system_widgets`、`toast_notifications`、`caps_lock`、`wallpaper`、`taskbar_host`、`logitech`、`computer_control`、`shell_integration`、`shortcut_capture`、`desktop_widgets` 的窗口层、`side_dock` 的窗口层、截图的抓屏和选区 | 每个对应一条授予或一个公开服务 |
| **休眠领域引擎** | `agent_status`、`agent_approval`、`todos`、`clipboard_history`、`sync`、`calendar`、`claude_usage`、`timer`、`file_shelf`、`messages`、`im_sources`、`wechat_reminders`、`qq_notifications` | 代码留在内核，启停交给对应插件 |
| **伴生二进制** | `recording`（带 `gifski` 编码）、`voice_input`、`mail`（带 4 个邮件协议库） | 吃内存大、会崩、只有部分人用；`fuyu.binaries` 机制已有，但要补长驻和流式，见下 |
| **下沉 Node** | `lyrics` 的抓取和解析、`theme_market`、`reset_feed`、`pets` 扫描、`phone_push`、`translation` 的流式请求、剪贴板链接预览 | 纯联网或读配置，量小，Node 里写更短。用到凭据和锁屏状态时调原语 |
| **已经是外部的** | `sherpa` 语音引擎、`cc-connect`、Node 本身 | 早就按需下载 |

几个要拍板前知道的细节：

- **录屏适合做伴生二进制，截图不适合。** 截图要求按下就出画面；录屏是长任务，崩了不该拖垮主体。文字识别现在已经是自己的子进程（`src/desktop/tauri/src/lib.rs:120-131`），维持原样。
- **`ssh_tunnel`、`local_api` 看着像 Node 的活，建议先不动。** 隧道要在宿主崩溃重启时不断；本地接口是 `fuyu` 命令行的入口，宿主没起来时也得能答。
- **现在的伴生二进制只能「跑一次、拿结果」。** `ctx.process.run` 最长 30 分钟，没有流式输出，也不能长驻（`docs/architecture/plugins/companion-binaries.md`「流式输出」一条）。录屏要能中途停、语音要边说边送、收邮件要一直挂着，都得先加 `ctx.process.spawn`。
- **伴生二进制有隐藏成本**：Windows 杀毒误报、Mac 要逐个签名公证、每个平台各发一份。所以只挑三个。
- 领域引擎要「真休眠」，先改掉 2.5 那张表里的几处。

---

## 四、桌面组件专项

### 4.1 已有的能力（不是缺口）

- **外观**：四种材质（纯色、液态玻璃、图片、无框）、8 向缩放、16 像素网格、防重叠、对齐线、单图和文件夹轮播。
- **多屏**：每屏一个画布；拔屏自动回退，插回归位；能跨屏拖。
- **插件接口**：多实例、`requestBounds`（10 秒最多 10 次，需要 `desktop:bounds` 权限）、`configSchema`、默认尺寸和锚点。
- **省电**：遮挡 92% 以上暂停动画；Windows 满 30 秒挂起网页；关掉后窗口和线程都释放。
- **休眠**：插件没启动时也能按清单显示卡片，需要时再唤醒。

三处名不副实，动手前先修：

| 问题 | 位置 |
|---|---|
| `allowCustomBackdrop` 只有类型，运行时没人读 | `packages/plugin-base/src/slot-props.d.mts` |
| `configSchema` 的设置界面只画布尔和枚举，最多 8 项，其余类型静默不显示 | `src/desktop/ui/windows/desktop-widgets/DesktopWidgetAppearancePopover.tsx:35-45,245-288` |
| Mac 上液态玻璃拿不到壁纸（`get_wallpapers` 恒为空），退化成普通模糊 | `src/desktop/tauri/src/wallpaper/unsupported.rs` |

### 4.2 缺的宿主侧接口

现在插件的后台代码**完全碰不到**桌面组件。逐项核对：

| 能力 | 有没有 | 最接近的内部入口 |
|---|---|---|
| 查询自己的实例 | 没有 | `storage.ts` 的 `loadDesktopWidgetsSettings` |
| 增、删实例 | 没有 | `layout.ts` 的 `addDesktopWidgetInstance`、`removeDesktopWidgetInstance` |
| 后台移动、缩放 | 没有（只有卡片自己能 `requestBounds`） | `bounds.ts` |
| 枚举显示器 | 有，走 `system-control/v1` 的 `displays()`，但**它的 id 和画布用的 `monitorKey` 不是一套** | `src/desktop/tauri/src/desktop_widgets/runtime.rs:89` 的 `monitor_key_of` |
| 投放到指定屏 | 没有 | `monitors.ts` 的 `setDesktopWidgetMonitor` |
| 布局预设 | 没有，只有「重置」 | `layout.ts` 的 `resetDesktopWidgetLayout` |
| 锁定、显隐、材质 | 没有 | 设置页 |
| 实例生命周期事件 | 没有 | — |
| 给某个实例推数据 | 部分：`ctx.clients.publish` 是广播 | — |

布局也不参与同步和新电脑档案：同步白名单里标的是 `local`（`crates/fuyu-kernel/src/sync/settings_whitelist.json:358`）。这对坐标是对的，但「放了哪些、怎么配的」不该丢。

### 4.3 `fuyu.desktop-widgets/v1` 服务草案

名字带 `fuyu.` 是因为服务名规则只允许官方作用域用这个前缀，不需要占用授予表。

```ts
export type DesktopWidgetsMethods = {
  status(): { enabled: boolean; locked: boolean; visible: boolean; displays: DesktopDisplay[] };
  list(): DesktopWidgetInstance[];
  add(p: {
    widget: string;
    size?: "s" | "m" | "l" | "w" | "xl";
    display?: string;
    anchor?: "top-left" | "top-right" | "bottom-left" | "bottom-right" | "center";
    config?: Record<string, unknown>;
  }): { instanceId: string; placed: boolean; reason?: "no-space" | "denied" };
  update(p: {
    instanceId: string;
    bounds?: { x?: number; y?: number; width?: number; height?: number };
    display?: string;
    hidden?: boolean;
    config?: Record<string, unknown>;
  }): DesktopWidgetInstance;
  remove(p: { instanceId: string }): { removed: boolean };
  setView(p: { instanceId: string; view: ViewDocument }): { accepted: boolean };
  push(p: { instanceId?: string; topic: string; data: unknown }): { delivered: number };
  presets(): { id: string; name: string; widgets: number }[];
  savePreset(p: { name: string }): { id: string };
  applyPreset(p: { id: string }): { applied: number; missing: string[] };
  exportPreset(p: { id: string }): { json: string };
};

export type DesktopWidgetsEvents = {
  instanceAdded: { instanceId: string; widget: string };
  instanceRemoved: { instanceId: string; widget: string };
  instanceChanged: { instanceId: string; change: "bounds" | "display" | "config" | "visibility" };
  displaysChanged: { displays: DesktopDisplay[] };
  stateChanged: { enabled: boolean; locked: boolean; visible: boolean };
};
```

| 规则 | 定法 |
|---|---|
| 能看到谁 | `list` 和事件只含调用方自己的实例。看全部要 `desktop:layout` 权限，默认关 |
| `add` | 第一次要用户同意一次；每插件最多 8 个；放不下返回 `no-space`，不挤别人 |
| 预设 | 只有基座和有 `desktop:layout` 的插件能存取。按**相对位置**存（锚点加比例），不存像素，换屏也能用 |
| 锁定 | 用户锁了，`update` 的位置和尺寸一律拒绝，和 `requestBounds` 一致 |
| `setView` | 最重要的一个：后台直接交 `fuyu-view/v1`，不需要任何界面代码。GPUI 和 WidgetKit 都接在这里 |
| 显示器 id | 统一成 `system-control/v1` 的 `id`，画布内部再换算 |

### 4.4 哪些归基座，哪些留主体

题目里设想画布整个进基座。**我的判断是画布渲染器要留在主体**：GPUI 是编译进主程序的，插件包里放不了；放进基座，半年后要搬回来。分法如下：

| 部分 | 归谁 | 文件 |
|---|---|---|
| 实例清单、布局、显示器归属、预设、配置 | 基座后台 | `layout.ts`、`monitors.ts`、`storage.ts`、`appearance.ts` |
| 防重叠、缩放、吸附的算法 | 共享模块，基座和渲染器都用 | `arrange.ts`、`resize.ts`、`bounds.ts`、`frame.ts`。拖动时每帧要算，不能跨进程 |
| `fuyu.desktop-widgets/v1`、`desktop.widget/v1` | 基座 | 新写 |
| 设置页「桌面组件」 | 基座界面 | `plugin/settings.tsx` |
| React 画布、卡片外框、手柄、外观弹窗 | 过渡期在基座的界面包里，GPUI 阶段 3 后由主体渲染器取代 | `windows/desktop-widgets/` 下 16 个文件 |
| 桌面层、穿透、遮挡、挂起 | 主体休眠原语 | `win32/desktop_layer.rs`（377 行）、`macos/desktop_layer.rs`（116 行）、`desktop_widgets/runtime.rs`、`geometry.rs` |
| 图片授权和降采样 | 主体休眠原语 | `desktop_widgets/media.rs`，路径授权不能交给插件 |
| 壁纸裁切 | 共享 | `lib/theme/wallpaperSlice.ts`，岛的玻璃效果也用 |

动手前要先拆掉的硬耦合：

1. `DesktopWidgetsApp.tsx:53`、`DesktopWidgetsRunners.tsx:11` 引入全部内置功能。改成按已放置的卡片加载。
2. `DesktopWidgetsApp.tsx` 拦截 `.todo-widget__add` 的点击跳待办页。改成卡片自己调 `ctx.island.open`。
3. `main.tsx` 的 `desktop-widgets` 分支外面包了 `TodosGate`。移进待办的小组件。
4. `src/desktop/ui/features/desktop-widgets/types.ts:99-106` 的 6 个起步组件、`DesktopWidgetsRunners.tsx:15-21` 的后台对照表、`src/desktop/tauri/src/desktop_widgets/runtime.rs:767` 起的可打开页白名单，都写死了功能名。改成从清单读。

设置里「桌面上显示什么」那一组（灵动岛、桌面组件、侧边翼）也要跟着变：没装基座时，「桌面组件」「侧边翼」那一行从开关变成「安装」，装好自动打开。

### 4.5 两类插件在清单里怎么写

```json
{
  "name": "@alice/desktop-clock",
  "fuyu": {
    "kind": "desktop-widget",
    "requires": { "@fuyu/base-desktop-widgets": "^1.0" },
    "slots": ["desktop.widget/v1"]
  }
}
```

```json
{
  "name": "@fuyu/weather",
  "fuyu": {
    "kind": "hybrid",
    "enhances": { "@fuyu/base-desktop-widgets": "^1.0" },
    "slots": ["island.page/v1", "island.collapsed/v1", "desktop.widget/v1"]
  }
}
```

| 时刻 | 纯桌面组件 | 两栖插件 |
|---|---|---|
| 市场点安装 | 确认框写「还会装：桌面组件」，一起下载、一起落盘 | 只装自己；确认框里一个可选勾「同时装桌面组件」 |
| 装完 | 基座启用，问要不要现在放到桌面 | 岛上功能立即可用 |
| 没有基座 | `waiting`，插件页写清缺什么 | 正常；桌面那部分代码不下发 |
| 后来装了基座 | — | 自动多出桌面卡片 |
| 卸载基座 | 提示会停掉哪些插件 | 只少桌面卡片，实例配置保留 |

### 4.6 macOS 原生小组件

#### 为什么 React 组件塞不进去

| | 浮屿桌面画布 | WidgetKit |
|---|---|---|
| 怎么画 | 网页一直活着，想怎么重画都行 | 扩展按时间线交一组画面，系统存成档案再画。画的时候**你的代码不在运行** [A2] |
| 能用什么 | HTML、CSS、任意脚本 | 只有一部分 SwiftUI 视图。**包装过的 AppKit 视图不能用** [A3]，所以网页视图进不去 |
| 刷新 | 随时 | 常看的小组件一天约 40–70 次，条目至少隔约 5 分钟 [A1] |
| 交互 | 任意 | 只有按钮和开关，各绑一个 `AppIntent` [A2]。没有输入框、拖动、滑杆、悬停 |
| 大小 | 自由 | 小、中、大、特大四档 |
| 内存 | 无单独上限 | 开发者论坛里 iOS 是 30 MB [A5]；**Mac 的上限没找到官方说法** |
| 种类 | 运行时增减 | 编译时写死。插件不能自己往系统小组件库里加一种 |

最后一行最容易被忽略：系统的「添加小组件」面板里只会有「浮屿卡片」这一类，不会有「天气」「股票」各一项。具体显示哪张卡，由用户添加后在「编辑小组件」里选。

12-08 的桌面组件方案写过「不走 WidgetKit」（`docs/architecture/history/desktop-widgets-plan.md:64`）。那个结论针对的是**用它替换画布**，仍然成立。这里是多加一个出口。

#### 做法：一个通用扩展，读浮屿的快照

```mermaid
flowchart LR
  P["插件后台<br/>setView(fuyu-view/v1)"] --> K["浮屿主程序<br/>校验、按表面裁剪"]
  K -->|"写文件"| G["App Group 共享目录<br/>index.json + 每张卡一份"]
  K -->|"小段 Swift 桥<br/>通知系统刷新"| W["WidgetKit"]
  W --> E["FuyuWidgets.appex<br/>通用 SwiftUI 渲染"]
  G --> E
  E -->|"点按钮：写一条请求<br/>再发系统通知"| K
  E -->|"浮屿没开：fuyu:// 链接"| K
```

| 部分 | 定法 |
|---|---|
| 协议 | `fuyu-view/v1` 加一个表面 `macos-widget`：支持 `metric`、`list`、`controls`、`stack`；控件只有按钮和开关；列表按大小 3 / 4 / 10 条；不支持的自动降级，这套降级代码现成（`packages/plugin-view/src/capabilities.mjs`） |
| 选卡 | 一个 `AppIntentConfiguration`，选项由 `EntityQuery.suggestedEntities()` 在运行时给出 [A4]，内容来自 `index.json` |
| 时间线 | 视图文档加可选的 `timeline`：插件一次交未来几小时的画面（天气、日程）。倒计时用系统自带的动态日期文字，不消耗刷新次数 [A1] |
| 刷新 | 主程序合并同一张卡 5 分钟内的更新。用户点按钮触发的刷新不计入额度 [A1] |
| 点击 | `AppIntent` 默认在扩展进程里跑 [A2]，扩展有沙盒、调不到浮屿。所以写一条请求到共享目录再叫醒主程序；浮屿没开时用链接打开 |
| 图片 | 主程序先缩好、存成文件，扩展不解码大图 |
| 进出 | 插件清单写 `surfaces: ["macos-widget"]` 才会出现在选项里；插件卸载后卡片显示「已移除」 |

浮屿最低支持 macOS 15（`tauri.macos.conf.json` 的 `minimumSystemVersion`），桌面小组件和按钮交互从 14 就有，不用写兼容分支。

#### 打包和签名的代价

| 项 | 现在 | 要加 |
|---|---|---|
| 扩展 | 桌面端没有任何 Swift 代码（手机端有） | 一个 Xcode 工程，编出 `.appex`，放进 `Contents/PlugIns/` |
| 签名 | `Developer ID` 加公证已经跑通 | 先签扩展、再签主程序，顺序不能反 |
| 沙盒 | 主程序不进沙盒 | **扩展必须进沙盒**，主程序维持不变 |
| 共享目录 | 没有 | 两边都加 App Group。用 `<团队 ID>.` 开头的命名，系统按签名里的团队 ID 核对 [A6] |
| 本地开发 | 默认临时签名 | 临时签名没有团队 ID，共享目录用不了，要有一条开发用的备用路径 |
| 刷新接口 | — | WidgetKit 只有 Swift 接口，Rust 调不到，要一小段 Swift 桥 |
| 更新器 | 整包替换 `.app` | 论坛上有「换了签名身份后小组件一直显示灰色占位」的案例 [A7]。我们不换身份，但更新后要实测 |

Tauri 没有官方做法。社区有个 `tauri-plugin-widgets`（0.4.3，2026-12-08 更新，累计下载 762 次）[T1]，思路一样：单独的 Xcode 工程、打包前编好、用 `bundle.macOS.files` 拷进去。**建议照它的打包步骤，不引入依赖**：太新，而且它有自己的一套视图格式。

工作量（估计）：技术验证 1 周，做成可发布 2–3 周，主要在签名、更新和真机验证。

#### Windows 的小组件面板值不值得

**现在不值得。** 三个原因：

- 只有**打包过的**桌面程序或网页应用能当提供方 [M1]。我们的主力渠道是 NSIS 安装包，没有包身份；只有商店版能用。
- 内容是 Adaptive Cards，要再写一个渲染映射。
- 它在一个要主动打开的面板里，不在桌面上。我们自己的桌面画布已经更好。

协议上留好位置即可：`fuyu-view/v1` 转 Adaptive Cards 是机械活，商店版用户多了再做。

---

## 五、落地：首启、迁移、性能

### 5.1 首启的 30 秒

**先说一个容易踩的坑：市场客户端自己跑在 Node 里。** `market/v1` 由 `updater` 的宿主部分提供，而安装包不带 Node（决定 16）。电脑上没有 Node 22.15 以上时，要先下约 30–40 MB 才能打开市场。「主体只剩空岛加市场」在断网或慢网下，就是一个什么都干不了的空岛。

好在 Node 已有三个下载源（nodejs.org、npmmirror、腾讯云），也能导入离线包。市场包本身的国内镜像要在 Phase 2 前实测，这次没测。

| 方案 | 断网 | 第一印象 | 安装包 |
|---|---|---|---|
| A 预装 0 个 | 空岛，没法用 | 差 | 最小 |
| **B 安装包带种子，按身份启用（推荐）** | 能用全部核心功能 | 和现在一样好 | 和现在差不多 |
| C 种子全部启用 | 能用 | 功能太多，收起条拥挤 | 同 B |

种子就是普通的 `.fuyu` 包，放在安装包资源里，校验值写死在主体里。第一次启动时从本地安装，不联网；之后由市场正常更新。

30 秒怎么走：

1. **0–1 秒**：空岛出现，显示问候。这一步不等 Node。
2. **1–5 秒**：选身份。现成的 4 个（写代码、办公、学习、娱乐，`src/desktop/ui/windows/onboarding/personas.ts:56`）能直接用，只要把「打开内置开关」换成「装种子」。
3. **5–15 秒**：从种子装好，岛上一个个亮起来。
4. **15–30 秒**：有网时，给市场里对应身份的套装。市场已有 5 个身份套装，其中没有种子的才需要下载。

Node 下载和第 2 步并行；没下完时，已选好的插件排队，界面写清楚「正在准备运行环境」。

现在点推荐套装是跳到设置窗口的市场页（`OriginPicker.tsx`），改成在引导里直接装完。

### 5.2 老用户升级

不能让任何人升级后发现功能没了，也不能要求联网。

**会对不上的东西**（以 `todos` 变成 `@fuyu/todos` 为例）：

| 东西 | 现在 | 变了会怎样 | 处理 |
|---|---|---|---|
| `plugins.yml` 的开关 | `id: todos`，只有 `disabled`、`config` | 内置清单里没有它后，被当成无主的旧开关留着、不起作用（`plugins-file.mjs:14`） | 按对照表改写成新 id，原条目留一份 |
| 插件数据目录 | `plugins-v3/data/todos/` | 新的是 `data/@fuyu/todos/`（`host/data.mjs:7`） | 复制、核对、换名，旧的留两个版本 |
| 系统凭据 | 条目名是 `com.tixxin.fuyu.plugin.<id>`（`src/desktop/tauri/crates/fuyu-kernel/src/plugin_kernel/secrets.rs:12,94`） | 读不到 | 读新的，没有就读旧的并补写。**不批量搬**，免得 Mac 连着弹授权框 |
| 业务数据（待办库、剪贴板库、AI 记录） | 在家目录，由 Rust 引擎管 | 不受影响 | 不动，这是领域引擎留在主体的又一个好处 |
| `localStorage` 的 `fuyu-*` | 全窗口共用 | 同一个窗口来源，仍然读得到 | 键名不改（它们是对外契约）；给每个键登记归哪个插件 |
| 快捷键 | 内置的在 `fuyu-settings` 里，插件的在清单加覆盖表里 | 不生效 | 读旧值写成覆盖项；新旧同时在会抢键，必须同一步切换 |
| 别的插件 `requires`、`replaces` 它 | 引用服务名的不受影响 | 没人能引用裸 id（格式不允许） | 无 |
| 系统授权（辅助功能、录屏） | 给的是 `Fuyu.app` | 不受影响 | 无 |
| 伴生二进制的权限 | — | **录屏搬到独立程序后，Mac 可能重新要权限** | 实测后再决定录屏要不要拆 |

**做法**：主体里放一张别名表，一处定义、宿主和 Rust 都读：

```js
export const RENAMED = { todos: "@fuyu/todos", clipboard: "@fuyu/base-clipboard" };
```

每个功能的切换分三个版本走：

1. **版本 N，装上但不接管。** 种子装好，内置版照常跑。后台核对数据能读、配置能转。
2. **版本 N+1，接管。** 启动时在宿主加载前完成改写，写完成标记。新插件 60 秒内没起来就自动退回内置版，并记下原因。
3. **版本 N+2，删内置代码。** 旧数据再留一个版本。

有现成的先例可抄：第 2 版迁移就是「扫描、写记录文件、提示、可忽略」（`crates/fuyu-kernel/src/plugin_kernel/v2_migration.rs`）；市场更新已有失败回滚和整批落盘。

**硬规矩**：迁移可以重复跑；中途断电重来结果一样；任何一步失败都保持旧版可用；降级回旧版时，旧条目还在。

### 5.3 装 50 个插件还要轻

已经有的，比题目设想的多：休眠插件不加载界面代码（E122.14）、空闲卸载带状态快照（E122.15）、线程池和独立进程隔离（E122.16）、9 种激活条件。实测在 Windows 上装 100 个休眠插件，宿主就绪只晚约 55 毫秒，内存多约 4 MB。

还缺的：

| 缺口 | 现状 | 补法 |
|---|---|---|
| 用的人太少 | 26 个官方插件里 8 个写了按需和空闲卸载；29 个内置里只有 `file-shelf` | 市场审核改成默认要求：没写按需的要说明理由 |
| 没有「看到才启动」 | 激活条件里没有插槽这一种（`packages/plugin-manifest/src/activation.mjs:3`），天气、股票只能常驻 | 加 `slot:<插槽名>`：卡片或收起条项真正显示时才启动 |
| 官方插件也进线程池 | 4 个线程约多 100 MB | 授予表里的基座和官方 L2 留主宿主；线程池只给第三方 |
| 线程池满了会挤 | 4 × 8 = 32 个，超过后挤进已有线程 | 按堆用量而不是个数分配；一段时间没活的线程整个关掉 |
| 界面代码只进不出 | 载入后到窗口重载前一直在 | 岛收起 10 分钟后，清掉没显示的插件界面。GPUI 换壳后这个问题消失 |
| 多屏重复载入 | 每块屏的画布各载一遍 | 先去掉 620 KB 无关代码，再谈共用 |
| 批量更新 | 每 6 小时检查一次，各更各的 | 攒到空闲时一批做，只重启一次宿主 |
| 没有预算 | 只计量，不设线 | 定一条：50 个插件、收起闲置，宿主 ≤ 80 MB，就绪 ≤ 1 秒，写进 `packages/plugin-base/bench/` |

### 5.4 风险护栏

| 风险 | 护栏 |
|---|---|
| 基座坏了，一片功能一起没 | 基座更新先给测试版用户；启动失败自动退回上一个可用版本；种子是最后的底 |
| 安全模式把基座也停了 | 加一档 `foundation`：第一档停第三方，第二档停 L2 和第三方，第三档只留 `updater` |
| 攻破市场签名就能拿底层权限 | 授予表写在主体里，不从市场读 |
| 审批、凭据、电脑操控被别的插件冒充 | 18 个不可替换服务的规则不变，只是主人从「内置」改成「表里那一个」 |
| 插件更新频率变高，审核跟不上 | 官方 L1、L2 走本仓库 CI 和测试，不进第三方审核队列 |
| 版本组合爆炸（主体 × 基座 × 插件） | 基座跟主体同一个仓库、同一批测试；主体只保证兼容基座最近两个小版本 |
| 用户觉得「怎么什么都要装」 | 种子默认装好；插件页把官方的和第三方的分开 |

---

## 六、分阶段路线

时间是一个人全职的粗估，没按多会话并行折算。

### Phase 1：先拆耦合，用户看不出变化（约 3–4 周）

**不管后面怎么定都值得做**，GPUI 换壳也需要这些。

| # | 做什么 | 验收 |
|---|---|---|
| 1.1 | `pluginFiles.ts` 的全量引入改成按功能、按窗口的懒加载清单；关掉的功能不加载 | 桌面画布首屏脚本少 500 KB 以上；岛首屏不变慢 |
| 1.2 | 5 个没进清单的功能（`desktop-widgets`、`daily-widgets`、`system-widgets`、`peripheral-battery`、`sync`）补进 `builtins.json`；`island-bridge` 并入主体 | 每个都能在插件页开关 |
| 1.3 | 2.5 那张表：关着就不起线程 | 全部功能关掉后，线程清单只剩主体的 |
| 1.4 | 引导、托盘、设置预览去掉对功能目录的静态引用；`ctx.activities` 的显示搬进 `plugin-kernel` | 加一条检查：壳层不许 import 功能目录 |
| 1.5 | 卸载、停用时提示下游；`fuyu.enhances` 字段 | 用一对真实插件在两台机器上跑通 |
| 1.6 | 画布逻辑和渲染分开，加 `fuyu.desktop-widgets/v1` | 官方插件用它放一张卡、收到删除事件 |

### Phase 2：基座协议 + 桌面组件试点（约 5–7 周）

| # | 做什么 |
|---|---|
| 2.1 | 授予表，替换所有 `source === "builtin"` 判断；安全模式加 `foundation` 档 |
| 2.2 | `fuyu.slotPoints` 和动态插槽 |
| 2.3 | 岛面协议补齐：横幅、行尾按钮、侧栏行、双翼、角标、染色、车道和额度 |
| 2.4 | 种子机制：安装包带 `.fuyu`，首启和升级都从本地装 |
| 2.5 | **试点**：`@fuyu/base-desktop-widgets` 独立成包，走完三版迁移。选它是因为默认关着，出事影响小 |
| 2.6 | WidgetKit 技术验证：一张天气卡，走通签名、公证、更新、点击 |

**停下来看的点**：试点两周后看启动失败率、退回率、内存。任何一项比内置版差，先修再往下。

### Phase 3：分批搬（约 3–5 个月，和 GPUI 阶段 3 并行）

顺序按难度和影响面：

1. `base-search`、`text-actions`、`ask`、`actions`、`caps-lock`、`theme-market`，练手。
2. `todos`、`calendar`、`timer`、`media`、`file-shelf`，用户最多，但数据在引擎里。
3. `base-ai`、`translation`、`voice-input`。
4. `base-clipboard`、`base-side-dock`。
5. `base-messages` 和各来源。
6. `base-capture`、`base-agents`，最难，放最后。

每一个都和 GPUI 的对应页一起排：**先定好服务和岛面声明，界面只写一次**。已经排进 GPUI 的窗口，不再为它做 React 版的拆分。

### Phase 4：真正变小（换壳之后）

- 给伴生二进制加长驻和流式（`ctx.process.spawn`），再把录屏、语音、邮件搬出去。
- WidgetKit 通用小组件正式发布。
- 视数据决定要不要出「不带种子」的极简安装包。
- 删掉内置插件这条路，`builtins.json` 只剩主体自己的。

---

## 七、需要你定的 6 件事

### 决策 1：拆到什么程度

| 选项 | 好处 | 代价 |
|---|---|---|
| A 全部移出安装包，装什么下载什么 | 概念最干净；安装包约 16–21 MB | 断网首启是空岛；老用户升级要联网；省下的只有几 MB |
| **B 独立成插件，安装包带离线种子（推荐）** | 能独立更新、替换、卸载；断网和升级都不受影响 | 安装包暂时不变小 |
| C 只在仓库里拆模块，不变成插件包 | 最省事 | 功能不能独立更新，基座生态无从谈起 |

### 决策 2：基座的界面怎么写

| 选项 | 好处 | 代价 |
|---|---|---|
| A 画布整个放进基座，用 React | 眼下最快，和题目设想一致 | GPUI 阶段 3 要重写，插件作者被折腾两次 |
| **B 基座管数据和布局，渲染器留主体；新卡片优先用 `fuyu-view/v1`（推荐）** | 换壳时基座和插件不动；WidgetKit、手机共用一份卡片 | 现在要多做一次分层；自由网页卡片以后要单独开窗口 |
| C 等 GPUI 做完再拆 | 只做一次 | 8–11 个月内没有进展 |

### 决策 3：搬出去的官方插件怎么拿到底层能力

| 选项 | 好处 | 代价 |
|---|---|---|
| A 官方插件一律开放 `ctx.rust` | 改动最小 | 任何一个官方插件出漏洞就是全部底层权限 |
| **B 主体里一张写死的授予表，逐个插件逐条列（推荐）** | 最小权限；市场签名被攻破也扩不了权 | 加权限要发主体新版 |
| C 全部做成公开服务，官方和第三方完全一样 | 最纯粹 | 约 500 个内部命令要逐个设计成公开接口并长期维护 |

### 决策 4：业务 Rust 去哪

| 选项 | 好处 | 代价 |
|---|---|---|
| A 全部留在主体休眠 | 零风险，GPUI 直接用 | 安装包不变 |
| **B 引擎留主体，只把录屏、语音、邮件做成伴生二进制，7 个纯联网的小模块下沉 Node（推荐）** | 去掉最重、最容易崩的部分 | 三个二进制要签名、公证、防误报；要先补长驻进程接口 |
| C 大规模改写进 Node | 主体最小 | 推翻刚完成的内核搬迁；回归风险最大；程序体积最多少约 23% |

### 决策 5：新用户第一次打开，默认有什么

| 选项 | 好处 | 代价 |
|---|---|---|
| A 空岛加市场 | 最轻 | 第一印象差；没 Node 又没网时打不开市场 |
| **B 选身份，从种子启用 4–6 个（推荐）** | 30 秒内能用，不依赖网络 | 要改引导流程 |
| C 和现在一样全开 | 不用改 | 「轻」体现不出来 |

### 决策 6：macOS 原生小组件

| 选项 | 好处 | 代价 |
|---|---|---|
| A 不做 | 省 3–4 周 | 少一个很显眼的卖点 |
| **B 一个通用扩展读 `fuyu-view/v1`；先花 1 周验证（推荐）** | 所有插件自动受益，作者不写 Swift | 系统库里只有「浮屿卡片」一类；刷新有上限 |
| C 每个官方插件各写一个原生小组件 | 体验最好，系统库里能看到「天气」 | 每个都要 Swift，第三方用不上，加一个就要发版 |

如果只做一件事，先做 **1.1**：它不依赖任何决定，两个壳都受益，而且能直接量出效果。

---

## 八、没有核实的

- 拆分后的体积和内存都是推算，没有真拆过。Rust 的占比来自调试版符号，和正式版会有出入。
- 去掉功能界面能省 20–40 MB 内存，是按脚本体积估的，没有实测。
- WidgetKit 扩展在 macOS 上的内存上限、更新后会不会显示旧内容、扩展叫醒主程序的延迟。
- 市场包下载在国内的实际成功率和速度。
- 录屏搬到独立程序后，Mac 会不会重新要录屏权限。
- 「线程池多占约 100 MB」用的是测试插件；真实官方插件可能更多。
- 各阶段时间是粗估。

## 来源

仓库内：代码位置已在正文标出，都按 `c508f4bbc` 核对。测量口径见 [measurements.md](../../architecture/plugins/v3-progress/measurements.md)、[startup-profile.md](../../investigations/performance/startup-profile.md)、[plugin-scale-and-workers.md](../../investigations/plugins/plugin-scale-and-workers.md)。发布文件大小和市场索引（31 个插件、6 个套装、0 个用 `requires`）用 `gh` 查询。

外部（查询日期都是 2026-12-14）：

- [A1] Apple，[Keeping a widget up to date](https://developer.apple.com/documentation/widgetkit/keeping-a-widget-up-to-date)
- [A2] Apple，[Adding interactivity to widgets and Live Activities](https://developer.apple.com/documentation/widgetkit/adding-interactivity-to-widgets-and-live-activities)
- [A3] Apple，[SwiftUI views for widgets](https://developer.apple.com/documentation/widgetkit/swiftui-views)
- [A4] Apple，[Making a configurable widget](https://developer.apple.com/documentation/widgetkit/making-a-configurable-widget)
- [A5] Apple 开发者论坛，[小组件超过 30 MB 崩溃](https://developer.apple.com/forums/thread/713561)（iOS，非正式文档）
- [A6] Apple，[Configuring app groups](https://developer.apple.com/documentation/xcode/configuring-app-groups)
- [A7] Apple 开发者论坛，[换签名后小组件一直是灰色占位](https://developer.apple.com/forums/thread/853030)（只看了搜索摘要，帖子没有答案）
- [T1] [tauri-plugin-widgets 的 macOS 说明](https://docs.rs/crate/tauri-plugin-widgets/0.4.3/source/docs/guide/setup/macos.md)，下载量查自 crates.io
- [M1] Microsoft，[Widget providers](https://learn.microsoft.com/en-us/windows/apps/develop/widgets/widget-providers)
- [V1] VS Code，[Extension Manifest](https://code.visualstudio.com/api/references/extension-manifest)
- [S1] Seelen UI，[Plugin Guidelines](https://seelen.io/docs/plugin-guidelines)、[Widget Guidelines](https://seelen.io/docs/widget-guidelines)
- [O1] Obsidian 论坛，[FR: Add plugin dependencies](https://forum.obsidian.md/t/fr-add-plugin-dependencies/88254)（只看了搜索摘要）
- Raycast 的跨扩展调用（[Command API](https://developers.raycast.com/api-reference/command)）也看了：它按名字启动别的扩展的命令，没有依赖安装，对基座模式参考不大
