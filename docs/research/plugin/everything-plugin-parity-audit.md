# 浮屿（Fuyu）v3 插件系统「万物皆插件」代码级穿透审查报告

> **日期**：2026-12-12  
> **审查基线**：仓库 `HEAD`（`5c76c3db0`），涵盖 2026-12-10 至 12-12 期间已合入的 E119 绝大部分能力（声明式命令视图、`selection/v1`、`windows.manage/v1`、`notifications/v1`、`input/v1`、`mcp.client/v1`、`ctx.storage`、`ctx.uri`、`ctx.process` 伴生二进制与 Python 运行时、`ctx.keys`、9 种 `activation`、`idleUnload`、`fuyu.fileHandlers`、团队私有源、`FuyuPortal`、CSS 作用域构建、托盘卡片等）。  
> **要回答的问题**：站在一位挑剔的资深插件架构师与第三方外部开发者（无权改 Fuyu 仓库源码，仅能使用公开 SDK、清单协议、服务与插槽）的视角，**距离真正的「万物皆插件（Everything is a Plugin）」，当前的 v3 插件系统还缺什么、还差哪几步？**  
> **审查范围**：`packages/plugin-*`、`packages/create-plugin`、`src/desktop/ui/features/`、`src/desktop/ui/windows/`、`src/desktop/tauri/src/`、`plugins/v3/official/`、`src/mobile/`、`scripts/plugins-v3/`；前置核对文档：`v3-boundary.md`、`v3-services.md`、`roadmap.md`、`kernel-plan.md`、`long-term-capabilities.md`、`gpui-shell-plan.md`、`plugin-developer-gap-analysis.md`。  
> **相关任务**：[E122](/docs/tasks/0-archive/E/E122.md)（[#2014](https://github.com/TixXin/fuyu/issues/2014)，子任务 `E122.1`–`E122.18` / `#2015`–`#2032`），分步实施计划与 Todo 总表见 [everything-plugin-plan.md](/docs/architecture/history/everything-plugin-plan.md)。  
> **性质**：只读源码审计，不修改业务代码。

---

## 核心结论（先说大实话）

1. **浮屿 v3 插件系统的「横向工具箱」已处于桌面效率工具第一梯队，但「纵向同权度」仍停留在「半开放宿主 + 特权内置层」阶段。**  
   截至 `HEAD`，平台已拥有 **45 个服务**（42 稳定 + 3 实验）、**20 个插槽**（19 窗口插槽 + 1 宿主托盘卡片槽）、**14 个 `ctx.*` 成员**、**9 个扩展接缝**、**19 项细粒度权限**、**9 种激活条件**、**`IdleUnload`**、**签名市场 + 团队源 + 访问记录 + 受限宿主**。E119 补齐了此前差距分析里绝大部分启动器与系统能力缺口（`S1` 越权也已确认修复）。
2. **如果把任意重度内置功能删掉、要求第三方仅用公开 SDK 重写并通过 `replaces` 接管，开发者会在四堵硬墙前彻底撞死**：
   - **墙一（岛体呼吸感特权）**：内置功能靠 19 种私有 `islandContributions`（`line`/`trail`/`preview`/`summary.grow`/`glow`/`playback`/`reveal`/`hold`/`popup`/`style`/`hoverCard` 等）与岛体融为一体；公开 `SLOTS` 中有 **4 个插槽对第三方完全是死槽/默认死槽**（`island.line/v1`、`island.alert/v1`、`island.side/v1`、`island.collapsed-center/v1`），另有 1 个陷阱槽（`island.notice/v1`）。第三方只能做「岛里的一个页面/小组件」，做不出「岛本身的一部分」。
   - **墙二（假同权直连与 `replaces` 空转）**：仓库实际有 **29 个内置插件 + 5 个未入 `builtins.json` 的无开关特权目录**；30 个非基建功能目录的 72 个文件里藏着 **417 次**直接 `@tauri-apps/api` 的 `invoke` 调用。更致命的是，`replaces` 在实战中存在 4 处断层：独立翻译/截图窗口从未连 `pluginRuntime` 导致第三方替换被 100% 静默遮蔽；`windowServices.has()` 只查本地不查宿主导致替换后调用方直接跳过；6 大核心内置 UI 根本不走 `windowServices`；替换服务后旧内置仍霸占 `EXTENSION_POINTS` 私有闭包，造成接缝孤儿化。
   - **墙三（壳层单向垄断与文本扁平管道）**：9 个 `EXTENSION_POINTS` 写死在宿主白名单，第三方无法给其他第三方开一等扩展点；壳层手势、主题/皮肤、水母吉祥物、音效包仍全部硬化在宿主里；跨插件编排被 `.fuyu-action.json` 的「纯文本输入/输出压扁」和 `command-view` 的「同插件 `push` 锁死」掐断。
   - **墙四（弹性生命周期漏水 + 跨壳层分裂）**：`IdleUnload` 已落地但 0 个官方/内置插件启用、无状态快照恢复，且 `kernel.mjs:94` 把 `dormant` 插件判成 `active=true` 导致 **WebView 仍然预先加载全部休眠插件的客户端 JS 并建满 WebSocket**；同时，声明式命令视图、手机卡片、托盘卡片与自由 React 插槽已裂成 **4 套互不兼容的词汇**，与仓库已拍板的 GPUI 原生壳层规划存在正面撞车。
3. **此外在第三方开发者的「最后一公里」中，查出多个足以立刻劝退外部作者的隐藏 P0/P1 缺陷**（如 `pack-npm-sdk.mjs:255` 发布脚本漏打 3 个新脚手架模板、`plugin-config.mjs:197-200` 首次 `set()` 静默销毁升版旧配置键、`installer.mjs:186` 每次升级手动 `.fuyu` 包静默抹掉 `trusted: true`、`peer.mjs:9` 漏列 `tray`/`uri` 导致受限插件永久 `waiting` 挂死、跨边界错误堆栈全丢且客户端 dev 永远关闭 sourcemap 等）。

---

## 一、全景判定：当前「万物皆插件」完成度矩阵

| 维度 | 评分 | 截至 `HEAD` 的已落地基线（不复读） | 一句话点破核心瓶颈 |
|---|---:|---|---|
| **1. 内核与生命周期** | **6.5 / 10** | Cordis 内核、双进程分层宿主（主/受限）、9 种激活条件、`IdleUnload`、访问记录、自动停用、安全模式、二分排查、V8 堆采样 | 休眠无状态且 0 采纳，更致命的是 **WebView 对 `dormant` 插件照常全量预加载**；主宿主与岛 WebView 仍为单进程/单 Realm 共享故障域，计量无配额执行 |
| **2. 内置 vs 第三方同权度** | **4.0 / 10** | 29 个内置插件进 `builtins.json`、42 个稳定服务、12 个窗口本地服务带 `replacedOnHost` 让出机制、跨 feature 零直接 import | 30 个内置目录仍存在 **417 次直连 Tauri `invoke`**；11 个内置无服务、12 个服务禁替换；`replaces` 在独立窗口被遮蔽、在主 UI 被绕过、在接缝层被架空 |
| **3. 界面与岛体融合度** | **4.5 / 10** | 20 个插槽（含桌面组件与托盘卡片）、17 个 `fuyu-plugin/ui` 共享组件 + `FuyuPortal`、36 个主题变量、构建期 CSS 作用域 | 内置独占 **19 种 `islandContributions`** 控制收起条/呼吸灯/探出/防收起/悬浮卡/玻璃染色；公开插槽里 **4 个死槽 + 1 个陷阱槽**；主题/水母/音效/手势全硬编码在壳层 |
| **4. 系统与窗口能力** | **7.0 / 10** | `system-context/v1`、`system-control/v1`、`selection/v1`、`windows.manage/v1`、`notifications/v1`、`input/v1`、`pointer-monitor/v1`、`accounts/v1`、`ctx.process` 伴生二进制、`fileHandlers`、`ctx.windows` | `ctx.windows` 仍缺 **macOS `NSPanel`（全屏上浮/无激活/跨 Space）**、无框交互叠层、区域点击穿透、防截屏、任务栏嵌入与光标锚定；全局热键无法像内置一样原子捕选区或聚岛 |
| **5. 插件间组合编排** | **3.5 / 10** | 第三方可按 `<scope>.<name>/vN` 提供服务、`fuyu.requires`、`inject.optional`、`extends:` 激活、`.fuyu-action.json` 11 种步骤 | 第三方 **无法定义自己的扩展点/插槽**；无能力发现与语义化类型载荷总线；`.fuyu-action` 输入/输出全压扁成纯文本，`command-view` 锁死同插件内 `push` |
| **6. 跨端与多表面抽象** | **5.0 / 10** | 声明式命令视图（4 种视图）、手机端 3 种卡片 + `ViewSurfaces` 桥、托盘 3 种数据卡片、`gpui-shell-plan.md` 蓝图 | **4 套表面词汇分裂**（Tone 枚举、动作分发、组件子集全不统一）；23/26 官方插件强绑 WebView React ESM；连托盘卡片点击都反向唤醒 `main` WebView |
| **7. DX 与生态闭环** | **6.0 / 10** | 25+ CLI 子命令、5 套脚手架模板、`fuyu-plugin/testing`、ESLint 规则、`plugin-review` 试运行、`.fuyu-profile`、团队私有源 | **最后一公里暗坑密集**：发包脚本丢 3 个模板、跨边界栈全丢+客户端无 sourcemap、热重载毁状态关窗口、CSS 漏 `@keyframes`/误伤 `.island-*`/破 Portal 浅色、升版静默删旧配置、受限宿主降级引导断层 |

> **综合完成度**：**5.2 / 10**（底座与系统服务 **7/10**，真正的「万物皆插件」同权与可组合架构 **4/10**）。

---

## 二、内置特权解剖表（Builtin Privilege Audit）

> **事实修正**：当前 `src/desktop/ui/features/builtins.json:1-34` 共有 **29 个**内置插件（28 `builtin` + 1 `essential` `updater`，其中 10 个 `defaultOff: true`），另有 **5 个面向用户的功能目录完全未进入 `builtins.json`**（`daily-widgets`、`desktop-widgets`、`peripheral-battery`、`sync`、`system-widgets`），无法作为插件启停。29 个内置插件中，**12 个的 `host/index.mjs` 只是 3 行空壳**，**11 个 `provides` 为空**，另有 **2 个私有服务**（`cc-connect/v1`、`island-notices/v1`）未进 `@fuyu/plugin-services`。

### 2.1 岛体外壳与交互特权（19 种贡献 + 3 条私有总线 + 4 个死槽）

| 特权类别 | 精确代码位置 | 享用的内置插件 | 第三方受阻场景 | 解耦方案 |
|---|---|---|---|---|
| **19 种 `islandContributions`**（`line`/`trail`/`alert`/`notice`/`preview`/`summary`/`reveal`/`hold`/`side`/`status`/`popup`/`style`/`busy`/`hint`/`page`/`badge`/`glow`/`playback`/`hoverCard`） | `src/desktop/ui/features/plugin-kernel/islandContributions.ts:1-71, 97-120`；消费点遍布 `windows/island/IslandApp.tsx`、`IslandShell.tsx`、`IslandCollapsedBar.tsx`、`IslandHoverPreview.tsx`、`NotchAlert.tsx`、`IslandSideColumn.tsx`（共 24 处内置调用） | `media`（歌词/进度环/玻璃染色）、`agent-status`（插话/呼吸灯/防收起/悬浮卡）、`calendar`（会前倒计时/探出）、`messages`（消息摘要长高变宽/红点/预览）、`timer`（响铃提示/弹出）、`screenshot`、`actions`、`device-use`（摄像头/麦克风发光）等 | 第三方完全写不出「歌词条」「进度环」「刘海 RGB 呼吸灯」「贴边自动探出与防收起」「消息长高变宽预览」「玻璃染色」「富交互悬浮预览卡」（即便 `hoverCard` 在 `L41` 预留了 `category: "plugin"`，也无任何公开 API 可发）。`ctx.activities`（`app/activities.mjs:67-154`）仅能借道 `local-api/plugin/runners.tsx:15` 映射为两条固定优先级的纯文本行（`30`/`52`），且强依赖 `messages` 开启 | 新增受控公开服务 `island.surface/v1`（或扩展 `ctx.island` 声明式贡献 API）：开放白名单子集（`line`/`trail`/`glow`/`progress`/`hoverCard`/`reveal`/`hold`/`badge`），优先级按固定档位（第三方最高档低于系统硬件/紧急提醒）、速率受限、用户可在设置里按插件关闭 |
| **3 条私有岛体总线**（`useIslandAction`、`islandDecor`、`createRunnerStore`） | `useIslandContributions.ts:57-76`、`islandDecor.ts:1-61`、`runnerStore.ts:9-32` | `center-pattern`、`agent-status`、`media`、`messages`、`timer` 等 | 第三方无法在收起条/悬浮卡上挂可点击动作回跳自身逻辑，也无法向外壳注入中心区/状态灯装饰 | 公开的岛体贡献里，动作统一绑定插件已声明的 `commandId`（走 `commands/v1`），不暴露原始全局函数总线 |
| **`ctx.island` 内部特权门禁** | `packages/plugin-base/src/app/island.mjs:17, 32-47`；`island-service.mjs:12-29` | 内置 `messages`、`updater`、`actions` 等 | `notify()` / `onNoticeAction()` 用 `if (!ownedByApp(caller))` 锁死仅限内置；`openBuiltin` 写死 6 个页面白名单且带 1 秒冷却 | 合并 `island-notices/v1` 与公开提示通道，为第三方提供带配额与防打扰策略的岛内交互提示卡 API |
| **4 个死槽 + 1 个陷阱槽** | `protocol.mjs:50, 57-60`；`IslandCollapsedBar.tsx:183,272`；`NotchAlert.tsx:12-16`；`IslandSideColumn.tsx:38-42`；`center-pattern/useCenterDecor.tsx:18` + `builtins.json:20`；`islandNotice.tsx:169-176` | 内置各功能（通过 `islandContributions` 激活） | 第三方往 `island.line/v1`、`island.alert/v1`、`island.side/v1` 注册成功不报错，但因无法写 `islandContributions`，**永远不会渲染**；`island.collapsed-center/v1` 绑定在默认关闭的 `center-pattern` runner 上，**开箱即死**；`island.notice/v1` 漏传 `actions` 元数据直接传入 `component: undefined` 崩溃 | 要么把这几个槽标记 `builtinOnly` 并在 `check`/文档中剔除，要么接入新的声明式贡献协议使其真正对第三方可用；将 `island.collapsed-center/v1` 消费逻辑从 `center-pattern` 迁到壳层本身 |
| **特权插槽渲染不对称与内部 Props 泄漏** | `SlotView.tsx:27-34`；`collapsedBarItems.tsx:47-48`；`useCollapsedGauges.tsx:34-39`；`IslandRunners.tsx:22-47, 95-103`；`slots/header.tsx:27` | 全部内置插槽项 | 第三方收起条项被排除出 `sideWidth`（`entry.external ? 0`）；第三方 `island.header/v1` 只能放左侧 `leadActions`；`island.runner/v1` / `collapsed` / `header` 直接把未文档化的内部对象（含 `setSettings`、`host`、`features`、`t`）传给第三方组件，构成脆弱的隐式依赖 | 清洗第三方插槽 props 边界，只传 `slot-props.d.mts` 正式契约；统一 `sideWidth` 计算与头部定位元数据 |

### 2.2 绕过服务层的直连特权（30 目录 / 72 文件 / 417 次 `invoke`）

| 内置功能 | 精确代码位置 | 私有能力（公开服务完全缺失或被阉割） | 第三方受阻场景 | 解耦方案 |
|---|---|---|---|---|
| **截图与录屏** | `features/screenshot/api.ts:35-265`；`screenshot/recording/api.ts:64-114` | **30+ Tauri 命令**：多屏抓取（原始 RGBA）、窗口元素自动探测、原生 OCR 词框、二维码解码、滚动长截图拼接、悬浮贴图 `pin-*`、原生文件拖出、直接粘贴到前台应用、全套音视频录屏（MP4/GIF + 系统音频/麦克风） | 公开 `screenshot.actions/v1` 只能挂截后按钮；第三方写不出替代截图工具、自定义标注器、屏幕取色/测距、录屏转码或贴图插件 | 拆出受权限门控的 `capture/v1`（屏幕/窗口抓帧 + 窗口几何）、`ocr/v1`（本地 OCR 词框与二维码）、`drag/v1`（原生文件/图片拖出） |
| **剪贴板富历史** | `features/clipboard/api.ts:123-394` vs `clipboard/host/index.mjs:94-106` | **35+ Tauri 命令**：`clipboard/v1` 把历史阉割成最多 50 条纯文字/基础图，剥离了 `files`、`html`、`note`、`tags`、`ocrText`、`source`、`pinOrder`、`fileImage`、多模式粘贴（纯文本/路径/逐字键入/序列粘贴）、原生拖出、`fuyu-clip://` 协议与增删改清 | 第三方写不出「高级剪贴板管理器」「HTML/富文本片段库」「图片 OCR 搜索」「序列粘贴助手」 | 扩充 `clipboard/v2`（或 `clipboard/v1` 增量方法）按权限暴露富条目类型（`html`/`files`/`metadata`）、增删收藏与变更事件 |
| **媒体与任务栏歌词** | `features/media/api.ts:19-106` vs `media/host/index.mjs:26-44`；`taskbar_lyrics/mod.rs:28-51` | `media/v1` 剥离了 **专辑封面 `thumbnail`**、系统音量、实时音频电平 `audioPeak`、多播放器会话列表 `sessions`、随机/循环状态、`trackId`、指定播放器控制及 Windows 任务栏歌词宿主 | 第三方写不出「迷你专辑封面卡片」「音乐频谱可视化」「多播放器切换器」「桌面/任务栏歌词插件」 | `media/v1` 补齐 `coverDataUrl` / `sessions` / `activeSessionId` / `shuffle` / `repeat` 及按 `sessionId` 控制；另建受控 `audio-meter/v1` |
| **硬件/系统/全局热键特权** | `src/desktop/tauri/src/plugin_kernel/keybindings.rs:169-212`；`features/voice-input/api.ts:34-80`；`features/translation/api.ts:8-50`；`features/ssh-tunnel/api.ts:13-33` | Rust `keybindings.rs:169-183` 硬编码 `FOCUSES_ISLAND`（`search`/`ask`）、`CAPTURES_SELECTION`（`text-actions`）、`TEXT_ACTION_PREFIX`（`actions:text:`）；语音输入录音/转写、独立翻译窗、SSH 隧道均无公开服务 | 第三方命令注册全局快捷键时，无法要求「按下热键同步聚焦岛」或「按下热键先原子抓取选中文本再传给命令」（`keybindings.rs:210` 对第三方恒传 `None`） | 在清单 `fuyu.commands[]` 开放声明式触发行为字段（如 `focusIsland?: boolean`、`captureSelection?: boolean`，后者绑定 `selection:read` 权限） |
| **直连 `localStorage` 与未入清单功能** | 8 个非基建目录 11 文件直写 `localStorage`；`daily-widgets` / `desktop-widgets` / `peripheral-battery` / `sync` / `system-widgets` 未入 `builtins.json` | 115 个 `fuyu-*` 设置键仍以 WebView `localStorage` 为真相源（`gpui-shell-plan.md:118-119`）；5 个功能连内置插件身份证都没有 | 第三方无法替换外设电量监测、系统小组件、或通过统一配置服务读取宿主主题/外观设置 | 随 `gpui-shell-plan` 将权威配置迁入 Rust `settings.json`，并将剩余 5 个目录补入内置插件注册表或拆成官方插件 |

### 2.3 窗口级特权落差（内置 10+ 窗口 vs 第三方 `ctx.windows`）

| 能力 | 内置窗口实现（铁证） | 第三方 `ctx.windows` / `desktop.widget/v1` 现状 | 第三方被卡死的插件类型 |
|---|---|---|---|
| **macOS `NSPanel`（全屏上浮 + 无激活 + 跨 Space）** | `src/desktop/tauri/src/macos/island_panel.rs:13-41, 90-120` 将 `main`/`clipboard`/`translation`/`screenshot-*`/`pin-*`/`drag-grid`/`side-*`/`tray-menu` 全部转为 `NSPanel`（`nonactivating_panel`、`PanelLevel::MainMenu + 3`、`full_screen_auxiliary`、`can_join_all_spaces`） | `src/desktop/tauri/src/plugin_kernel/plugin_windows_driver.rs:111-133` 创建普通 `WebviewWindowBuilder`，**从未转 `NSPanel`**；在 macOS 全屏应用（如全屏 IDE/视频）上无法浮起，点击也会抢前台应用焦点 | 划词气泡、提词器（在全屏 PPT/会议上浮起）、快捷悬浮工具条、贴图窗 |
| **无强制标题栏的交互式叠层窗** | `translation`、`clipboard`、`pin-*`、`tray-menu` 均无强制外框 | `PluginWindowApp.tsx:82-92` 对 `kind: "overlay"` **写死渲染 `<header className="plugin-window__header">`** 和 Escape 关闭；只有 `kind: "widget"` 无外框但 `plugin_windows_driver.rs:119-120` 强设 `focused(false)` + `skip_taskbar(true)` | 鼠标跟随划词气泡、无框迷你浮窗、环形径向菜单 |
| **局部区域穿透（Hit-test）与透明/防截屏** | `desktop-widgets/runtime.rs:52-55` 与 `side_dock/mod.rs:33-83` 按矩形列表动态切换点击穿透；`screenshot/capture_macos.rs:63-82` 与 `clipboard` 支持 `hideFromCapture`；`pin-*` 支持窗口级 `opacity` 与最小边 `16px`（`screenshot/pin.rs:28,42-45`） | `plugin_windows.rs:17-21` 仅支持全窗布尔 `clickThrough`，最小边 `48px`，**无 `opacity`、`contentProtected`（防录屏/截屏）、`shadow`、`minWidth/minHeight`、`dragDropEnabled`** | 透明标注层、录屏避让提词器、不规则形状悬浮窗、迷你屏幕贴图 |
| **多屏全覆盖 / 光标锚定 / 兄弟停靠 / 任务栏嵌入** | `screenshot-<n>` 每屏一覆盖层；`clipboard` 光标定位、`clipboard-preview` `place_beside(anchor)`（`preview_window.rs:49-75`）+ `emitTo` 直连；`taskbar-lyrics` 嵌入 Windows 任务栏（`taskbar_lyrics/mod.rs:28-51`） | `ctx.windows` 只接收静态逻辑 `(x, y)`，无显示器 ID 定位、无光标锚定、无父子窗联动、无窗口间直连事件、无任务栏嵌入 | 区域截屏遮罩、拖拽分屏热区遮罩、多屏标尺、划词跟随气泡、任务栏嵌入工具 |

### 2.4 `replaces` 的真实可用性：四重实战断层

| 断层 | 精确源码铁证 | 后果（第三方替换内置服务时发生什么） |
|---|---|---|
| **1. 独立窗口 100% 静默遮蔽** | `windowServicesMap.ts:26-45,56-61` 在 `translation` 与 `screenshot` 窗口挂载了内置本地 `translatorV1` / `aiV1` / `fileShelfV1`；全仓 `pluginRuntime(` 调用检查证实 **`TranslationWindow.tsx` 和 `ScreenshotOverlay` 从未调用 `pluginRuntime()`**，因此 `window-services.mjs:30-34` 的 `host` 恒为 `null`，`replacedOnHost()` 恒为 `false` | 第三方用 `replaces: ["translator/v1"]` 或 `["ai/v1"]` 后，独立翻译窗与截图快问仍悄悄调用被替换掉的内置实现 |
| **2. `windowServices.has()` 致命 Bug** | `packages/plugin-base/src/client/window-services.mjs:244`：`has: (name) => current(name) !== null` **只查本地提供者，完全不查 `host?.has(name)`** | 第三方替换 `reminders/v1` 让本地提供者让出后，`has()` 变 `false`，5 个内置调用方（`useNextWaitingJump.ts:36`、`useHolidayEve.ts:15`、`stagedReminders.ts:235` 等）全部静默跳过 |
| **3. 内置主 UI 根本不走 `windowServices`** | `git grep windowServices.get` 显示：`clipboard` / `media` / `todos` / `agents` / `file-shelf` / `messages` 的主面板全部直连各自的 `api.ts`，仅跨功能消费者走 `windowServices` | 第三方 `replaces` 了 `clipboard/v1`、`todos/v1`、`media/v1`、`agents/v1` 后，浮屿岛上对应的主页面照样画旧内置的数据，完全无感 |
| **4. 幽灵服务与孤儿接缝（Orphaned Seams）** | ① `reminders/v1` 登记在 `builtins.json:13` 与 `@fuyu/plugin-services`，但 `features/timer/host/index.mjs` **从未 `provide` 它**，第三方调必报 `not-ready`；② `services.mjs:149-159` 让出服务时，原内置插件继续运行并霸占 `ctx.provide("translator.engines", ...)` 等私有闭包（`ai-services/host/index.mjs:113`、`media/host/index.mjs:95-96` 等）；③ 设置窗口完全没有 `replaces` 冲突裁决与接管状态页（`git grep replaces windows/settings/` 仅在市场卡片有一枚静态徽章 `PluginCapabilities.tsx:9`） | 替换 `translator/v1` 后，用户装的其他第三方翻译引擎插件全部继续注册进「被架空的内置闭包」，新翻译服务一个引擎也收不到；两个第三方同时 `replaces` 同一服务时用户在设置里无从切换 |

---

## 三、核心架构缺口深挖（按根因分层）

### A. 架构级断层（不改底层设计做不到）

#### A1. 岛体外壳控制权私有化，且缺乏面向第三方的受控贡献协议
- **现状证据**：`src/desktop/ui/features/plugin-kernel/islandContributions.ts:1-71`（19 种贡献）、`useIslandContributions.ts:57-76`（`useIslandAction`）、`islandDecor.ts:1-61`、`packages/plugin-base/src/app/island.mjs:32-47`（`ownedByApp` 门禁）；以及 4 个死槽（`IslandCollapsedBar.tsx:183,272`、`NotchAlert.tsx:12-16`、`IslandSideColumn.tsx:38-42`、`center-pattern/useCenterDecor.tsx:18` + `builtins.json:20`）。
- **开发者撞墙场景**：外部作者想写一个「极客番茄钟 / 股票盯盘 / CI 构建监控 / 外部播放器歌词」插件——希望在构建失败时让刘海红光呼吸 5 秒、有紧急告警时把贴边收起的岛自动探出并防收起、平时在收起条显示滚动歌词或倒计时并在鼠标悬停时弹出带封面和「暂停/重试」按钮的富卡片。用现有 SDK 完全做不到，只能干巴巴塞进一个固定宽度的 `island.collapsed/v1` 小格或依赖打开 `messages` 的纯文本 `ctx.activities`。
- **破局设计建议**：
  - **位置**：`@fuyu/plugin-services` 新增 `island.surface/v1`（宿主侧调用，纯 JSON，天然兼容未来 GPUI 原生壳层）；`packages/plugin-base/src/app/islandSurface.mjs` + `src/desktop/ui/features/plugin-kernel/islandSurfaceBridge.ts`。
  - **对外契约**：提供 `setLine`（限长文字 + 图标名 + 点击 `command` + 语义级别 `ambient | active | urgent`）、`setGlow`（预设语义色 + 呼吸开关，优先级强制封顶在系统硬件之下）、`setProgress`（`0..1` 或 `startedAt/durationMs` 进度环）、`setHoverCard`（复用统一卡片结构，主/副动作绑定已声明 `command`）、`requestReveal`（带冷静期与防滥用配额，受用户全局「允许插件探出岛」设置总控）。同时将 `island.line/v1`、`island.alert/v1`、`island.side/v1` 移出公开 `SLOTS`（或明确标 `internal`），把 `island.collapsed-center/v1` 从 `center-pattern` 解耦。
  - **安全与性能代价**：纯 JSON 数据驱动避免了第三方 React 在收起条频繁触发整岛重排；需引入按插件防抖（≥250 ms）与优先级分层仲裁（系统硬件 > 内置紧急 > 第三方 urgent > 第三方 active），并在设置页增加「岛面显示权限」开关防止流氓插件霸屏。

#### A2. 扩展接缝（Extension Points）与插槽定义的宿主单向垄断
- **现状证据**：`packages/plugin-base/src/protocol.mjs:30-31`（9 个写死的 `EXTENSION_POINTS` 与 `INJECTABLE`）、`packages/plugin-cli/src/check.mjs:50-110`（拒绝任何非白名单 `slot` 和非 `SERVICE_NAME` / `INJECTABLE` 注入名）、`packages/plugin-manifest/src/names.mjs:20-23`（强制 `<scope>.<name>/vN`）、`packages/plugin-base/src/client/slot-service.mjs:3-16`（隐藏 `registry.define`）、`packages/plugin-base/src/host/services.mjs:282`（`caller` 无 `onDispose` 生命周期绑定）。
- **开发者撞墙场景**：外部作者写了一个重度「笔记 / 知识库插件（`@alice/notes`）」或「AI 工作流引擎（`@bob/flow`）」，想开放「笔记保存目标」「Markdown 渲染块」「工作流节点动作」扩展点让社区其他插件挂进来。今天他无法声明清单级扩展点，无法定义子插槽，即使用 `ctx.services.provide("alice.notes-sinks/v1")` 绕路，也因为 JSON-only RPC 无法接受受限插件/窗口的回调函数、无法在贡献者停用/崩溃时自动清理注册项，且所有内置扩展点在被 `replaces` 时还会孤儿化。
- **破局设计建议**：
  - **位置**：`@fuyu/plugin-manifest` 新增 `fuyu.extensionPoints`（宿主方声明）与 `fuyu.contributes`（贡献方声明）；`packages/plugin-base/src/host/extensions.mjs` 提供统一 `ctx.extensions.define(pointName, spec)` / `ctx.extensions.contribute(pointName, handler)`。
  - **对外契约**：扩展点命名沿用作用域规则 `<scope>.<point>/v<N>`（内置为无作用域如 `translator.engines/v1`）。贡献分两类：**声明式贡献**（纯 JSON 写在 `package.json` 的 `fuyu.contributes["alice.notes-sinks/v1"]`，宿主按扩展点附带的 JSON Schema 校验，贡献者无需启动即可被发现，触发时经 `command` 或 `extends:<point>` 按需唤醒）与 **运行时注册**（内核按调用方 fiber 自动绑定 `caller.effect` 清理，解决崩溃/卸载泄漏；跨进程/受限宿主通过内核反向 RPC 回调，无需传裸 JS 函数）。同时让 9 个内置接缝全部迁到同一套 `ctx.extensions` 底座，并在 `replaces` 发生时将接缝消费权移交给新服务提供者。
  - **安全与性能代价**：声明式贡献让 100 个扩展插件在未触发时保持 0 内存休眠；需限制每插件声明的扩展点数与 Schema 深度，避免清单校验开销膨胀。

#### A3. 缺乏语义化数据类型总线与跨插件组合编排（Intent / Pipeline 断层）
- **现状证据**：`packages/plugin-base/src/host/services.mjs:384-388`（`services.list()` 仅返回方法名字符串，无类型/能力元数据）；`packages/plugin-market/src/actions/validate.mjs:14`（`.fuyu-action.json` 仅认 `INPUTS = ["none", "text"]`）；`src/desktop/ui/features/actions/host/runner.mjs:26-32` + `transform.mjs:7-12`（所有步骤输出被 `asText()` 强制压扁成字符串，且仅支持 11 种写死步骤，不支持条件/循环/任意服务）；`src/desktop/ui/features/search/command-view/useCommandView.ts:102`（`result.push` 写死 `plugin: level.plugin`，禁止跨插件跳转）；`src/desktop/ui/features/clipboard/host/actionService.mjs:53-56`（`clipboard.actions/v1` 结果恒压扁为 `{ text }`）。
- **开发者撞墙场景**：用户装了三个互不认识的插件——`@a/ocr`（图片 → 文字）、`@b/prompt-studio`（文字 → 结构化 Markdown）、`@c/obsidian-sync`（Markdown + 附件 → 写入仓库）。用户想把「截图 → OCR → 润色 → 存 Obsidian」串成一条自动化流水线，或者在搜索结果/剪贴板/截图卡片上按 `Ctrl+K` 把任意产物「发送给其他能处理该类型数据的插件」（类似 Alfred Universal Actions / iOS Shortcuts）。当前完全无法做到：作者必须两两硬编码 `fuyu.requires` + 手抄 `defineService`，或者被迫把图片转成巨型文本硬塞进 `.fuyu-action.json`。
- **破局设计建议**：
  - **位置**：`@fuyu/plugin-manifest` 扩展 `fuyu.commands[]` 的 `accepts` / `produces`；`packages/plugin-services` 新增 `intents/v1`；`src/desktop/ui/features/actions/` 与 `search/command-view/` 接入。
  - **对外契约**：定义一小组内核级**语义载荷类型（Semantic Payload）**：`text/plain`、`text/markdown`、`url`、`file`、`files`、`image`（以受控临时路径或句柄传递，不塞大 Base64 进 JSON）、`json/<schema>`。命令在清单里声明 `accepts: ["image"]`、`produces: ["text/markdown"]`。内核据此提供：① `intents/v1.find({ accepts })` 与统一「发送到…」二级动作面板（跨搜索、剪贴板、截图、命令视图通用）；② 允许 `command-view` 的 `push` / `handoff` 跳转到其他插件兼容该载荷的命令；③ 升级 `.fuyu-action.json` v2，步骤间传递带 `kind` 的 `TypedValue` 而非一律 `asText()`，并新增 `service` / `branch` 步骤。
  - **安全与性能代价**：文件/图片跨插件流转必须走类似 `fileHandlers` 的单次只读临时路径授权（防路径遍历），避免把任意路径读写权扩散给下游插件；跨插件触发时沿用首次确认与访问记录。

#### A4. 弹性生命周期漏水：休眠形同虚设 + WebView 全量预加载 + 单进程故障域
- **现状证据**：
  1. **WebView 预加载击穿按需加载**：`packages/plugin-base/src/host/kernel.mjs:94` 在计算 `sourcesOf` 的 `active` 时，写的是 `entry.innerFiber?.state === ACTIVE || (entry.options.disabled !== true && gate.verdict(entry)?.state === "dormant")`。结果所有处于 `dormant` 或刚被 `IdleUnload` 卸载的主宿主插件，其 `fuyu.client` 仍被下发给窗口，在 `runtime.ts:57-90, 115-148` 和 `loader.mjs:109-165` 中被 **提前 `import()`、构造 Cordis Context 并打开独立 WebSocket**！更糟的是，`DesktopWidgetsApp.tsx:121-123` 调用 `pluginRuntime("island")`（因 `slots.ts:193` 把 `desktop` 归入 `island`），导致**每多一块显示器，就再全量加载一遍所有岛侧客户端代码和 WebSocket**。
  2. **`IdleUnload` 现状残缺**：`idle-unload.mjs:76-91, 115-126` 仅支持 opt-in，29 个内置插件中仅 1 个有 `activation`、0 个有 `idleUnload`（`builtins.mjs:78-101` 甚至没透传 `idleUnload`），26 个官方插件仅 2 个有 `activation`、0 个有 `idleUnload`；无 `beforeUnload` 状态脱水/复水契约；`keeps()` 漏查打开中的 `CommandViews.open`（`command-views-host.mjs:47`），会中途杀掉用户正在看的视图；而 1 个 `ctx.setInterval` 就让插件永不休眠。
  3. **单进程/单 Realm 共享故障域与无强制配额**：主宿主所有内置+市场+开发插件共享一个 192 MB Node 进程（`plugin_kernel/mod.rs:175-213`），未归属的 `uncaughtException` 直接 `stop(1)` 拖死全宿（`main.mjs:101`）；死循环需连续 3 次心跳超时（11–15 秒）后整进程强杀（`supervisor.rs:361-416`）；`MemorySampler` 仅在打开设置窗口时每 5 秒采样且无配额上限（`main.mjs:175, 239-242`）；`DevPerf` 事件循环滞后检测只管 `source === "dev"`（`perf.mjs:81`）；主宿主中直接调 `globalThis.fetch`/`node:net` 可绕过 `fuyu.network` 校验（仅异步记日志）；受限宿主里所有手动插件仍共享同一个进程与同一组 `--allow-fs-read/write` 标志，**插件 A 可读写插件 B 的 `data/<B>` 目录**（`restricted.rs:139-144`）；WebView 侧所有插件共享 `main` 岛屿的单一 JS Realm（连 `window.__TAURI_INTERNALS__` 都裸露在同一全局作用域），`ItemBoundary` 只能兜同步 React 渲染报错，无法防 UI 线程死循环或全局监听器泄漏。
- **开发者撞墙场景**：用户装了 80 个插件（含 30 个带岛页/桌面组件的轻工具 + 几个重度数据处理插件）。虽然作者按规范写了 `activation: ["command:..."]` 和 `idleUnload: 10`，实际运行中 80 个插件的客户端 JS 和 80 条 WebSocket 在启动瞬间全部塞进岛 WebView（双屏变 160 条），内存居高不下；同时某个小插件一次未捕获异步错误或内存泄漏，直接导致整个浮屿的计时器、翻译、Agent 状态和所有已开插件窗全部重启崩溃。
- **破局设计建议**：
  - **近端止血**：
    1. 拆分**清单级静态插槽元数据**（`fuyu.slots` 里的标题、图标、页头圆点、桌面组件目录卡片）与**客户端代码加载**：窗口仅在用户真正切换到该岛页/放置该桌面组件/打开该设置分节时才按需下发并 `import()` 对应客户端 bundle；拆分 `desktop` 与 `island` 的 runtime，避免桌面组件窗口重复加载全量岛侧插件。
    2. 给 `IdleUnload` 补上 `keeps()` 对 `CommandViews.open` 的检查、透传内置 `idleUnload`、新增可选 `ctx.lifecycle.onSuspend` / `onResume`（或小体积序列化快照存入 `ctx.storage` 临时区），并把默认审核策略改为「纯命令/视图类插件默认声明 `activation` + `idleUnload`」。
  - **中远期隔离**：
    1. 受限宿主按插件隔离 `--allow-fs-write`（至少为高风险/带独立数据要求的插件提供每插件独立 `worker_threads` 或轻量隔离池，并把 `--allow-net` 替换为自定义 `http`/`undici` 代理网关实现域名级真拦截）。
    2. 主宿主引入分级故障域：内置必需与核心服务留主宿主；第三方插件按 `isolation: "worker" | "process"` 进 `worker_threads`（带 V8 `resourceLimits` 堆上限与独立事件循环心跳）或复用 `PeerLink` 独立进程，单插件 OOM/死循环仅摘除该插件而不波及全局。

#### A5. 四套多表面 UI 词汇分裂，且重度耦合 WebView，与 GPUI 原生壳层路线冲突
- **现状证据**：
  1. **4 套分裂词汇**：Command Views（`command-views.mjs:2`：`list/grid/detail/form`，tone=`default/success/warning/danger/info`，动作走 `onAction`） vs Mobile Cards（`src/mobile/src/core/surfaces.ts:5`：`status/list/controls`，tone=`neutral/accent/success/warning/danger`，动作走 `surfaces.call`） vs Tray Cards（`packages/plugin-base/src/app/tray.mjs:7-69`、`tray_menu/cards.rs:5-52`：`status/list/controls(仅按钮)`，静默丢弃 `toggle`/`slider`/`icon`/`staleAfterMs`/多语言对象） vs 自由 React 插槽（19 个 `SLOTS`，23/26 官方插件依赖浏览器 ESM + `react-dom` `createPortal` + 36 个 CSS 变量）。
  2. **有损桥接与隐蔽 WebView 绑架**：`mobile-bridge/src/viewSurface.ts:98-100` 把 `grid/detail/form` 全拒掉（`UNSUPPORTED_VIEW`），把 `list` 扁平化截断并丢弃副动作与 `confirm`；甚至纯数据驱动的托盘卡片，点击按钮后 `tray_menu/commands.rs:51-56` 竟要**反向唤醒 `main` 岛 WebView** 发 `"tray-menu-command"` 事件；`tray_menu/mod.rs:133-140` 还在用 `window.eval(localStorage.setItem(...))`！
  3. **与已拍板的 GPUI 蓝图正面冲突**：`docs/architecture/history/gpui-shell-plan.md`（12-12）已定下用原生 GPUI 壳层替换所有常驻 WebView 窗口（岛、剪贴板、侧边翼、桌面组件、托盘），并设想未来 `fuyu-view/v1`，但 `HEAD` 中 `fuyu-view/v1` 尚为 0 行代码，而当前所有第三方 UI 指南仍在引导作者写 `island.tsx` + `fuyu-plugin/ui` + CSS。
- **开发者撞墙场景**：开发者想做一个「多端一致」插件（岛页 + 收起条 + 托盘卡片 + 桌面组件 + 手机卡片），不得不写 3 份几乎重复的 UI 代码（一份 React TSX、一份 `commands.view`、一份 `tray.card` + `mobile.register`）；更糟的是，如果浮屿在半年后切到 GPUI 原生岛，今天用 `island.tsx` 写的 23 个官方插件和所有第三方岛插件要么退化为慢速弹窗 WebView，要么被迫重写。
- **破局设计建议**：
  - **位置**：新建独立包 `@fuyu/plugin-view`（由 `fuyu-plugin/view` 导出），作为统一声明式表面协议 `fuyu-view/v1`；Rust 侧直接实现 `tray_menu` → `plugin_kernel` 的 `service.call` 通道，砍掉「唤醒 `main` WebView 中转命令」的歪路。
  - **对外契约**：收敛一套跨端原语（统一 Tone 枚举、`ViewText` 多语言、统一动作描述符 `{ id, label, shortcut?, confirm?, kind: "command" | "copy" | "openUrl" | "intent" }`），按表面能力声明分级视图块：`metric/status`、`list`、`grid`、`detail`、`form`、`controls`、`stack/row`（给未来 GPUI 岛页与桌面组件用）。托盘、手机、快速面板、未来 GPUI 岛都作为 `fuyu-view/v1` 的不同渲染器（Renderer），各自声明 `capabilities` 并在 SDK 层提供清晰的降级规则；同时明确告知外部作者「自由 React 仅用于富图形/画布/复杂交互窗口，标准面板一律优先声明式视图」。
  - **安全与性能代价**：彻底消除 WebView 多实例内存爆炸，插件逻辑 100% 留在 Node/Worker，天然免疫 DOM/CSS 注入；代价是前期需要投入一套高质量的跨渲染器协议设计与预览器。

---

### B. 契约 / 协议缺口（需扩充 Service / Slot / Manifest）

#### B1. 主题、视觉皮肤、吉祥物与音效包完全未插件化
- **现状证据**：
  - 主题：`ThemeFile`（`src/desktop/ui/lib/theme/theme.ts:11-62`）只是固定设置键的 JSON 预设；`theme_market.rs:8-54` 写死单一 GitHub RAW URL；`appearance/v1`（`packages/plugin-services/src/services/appearance.d.mts:8-27`）**只暴露 `{ jellyfishStyle, at }`**，连当前深浅模式、主题色、毛玻璃模式都读不到；`AppearanceMode`/`IslandForm`/`IslandCornerShape` 全为硬编码联合类型（`settings/types.ts:18-31`）。
  - 吉祥物：`JellyfishMark.tsx:11,130-135` 写死 7 套风格、8 种仅限 Agent 的心情（`centerSettings.ts:67-76`），硬编码散落在收起条状态灯、首页图标、侧边翼、设置页与 macOS 菜单栏；自定义像素宠物仅扫磁盘目录 `<fuyu_home>/pets`（`pets/mod.rs:21-22,83-92`）。
  - 音效：`agent_status/sound_packs.rs:36,134-144` 留着 v2 死桩 `PLUGIN_PACK_PREFIX = "plugin:"` 直接返回 `soundPack.pluginGone`；全仓仅有 Agent 的 10 个写死音效事件，计时器/番茄钟静态 import WAV，待办内联 WebAudio，无统一音效总线。
- **开发者撞墙场景**：设计师/社区作者想在市场里发布「赛博霓虹岛主题 + 配套小猫像素吉祥物 + 机械键盘/木鱼反馈音效包」，像 VS Code / Obsidian 主题插件一样一键安装切换。今天必须分别手工丢文件进不同目录，无法通过 `.fuyu` 插件包和市场签名分发，也无法响应除 Agent 之外的事件（如音乐播放、计时结束、专注模式）。
- **破局设计建议**：
  - 在 `@fuyu/plugin-manifest` 增加纯声明式资产插件类型（`kind: "theme" | "mascot" | "sound-pack"` 或 `fuyu.contributes.themes / mascots / sounds`，无需任何 JS 宿主代码即可安装、0 内存、天然安全绿档）。
  - 扩充 `appearance/v1`（开放只读 `themeMode`/`accentColor`/`appearanceMode`/`islandForm` + 变更事件）与 `sound/v1`（统一事件音效播放与音效包注册），给吉祥物增加语义状态机接缝（允许音乐、专注、提醒等插件上报心情权重）。

#### B2. 壳层交互触发器与手势层硬化，插件无法扩展或定制触发姿势
- **现状证据**：
  - 拖放耦合：`useFileShelfDrop.ts:50,66,72` 写死在 `file-shelf` 开关下——**用户关掉「文件中转」会连带杀死所有第三方插件的拖放 `fileHandlers`**！且拖入任何文件都会无条件切到 `shelf` 页并先塞进文件中转；`listenFileDrop`（`file-shelf/api.ts:120-128`）只给文件路径，不支持拖入选中文字、URL、网页图片或文件夹（`shell_open.rs:76` 拒目录）。
  - 手势缺失：收起条/刘海零 `onDoubleClick` / `onAuxClick`（中键），滚轮与触控板滑动仅在 `mode === "expanded"` 时写死用于翻页（`usePageSwipe.ts:20-93`）；悬停展开（`useHoverExpand.ts:37-177`）、贴边探出（`useTuckedHoverOpen.ts:20-86`）无法拦截或加条件。
  - 热键缺口：`keybindings.rs:169-212` 仅支持单组合键，无键序（chord）、无修饰键双击、无按前台应用生效的 `when` 条件，且 `FOCUSES_ISLAND` / `CAPTURES_SELECTION` 硬编码只给 3 个内置插件用。
- **开发者撞墙场景**：想做「收起条滚轮调音量/切歌」「中键点刘海一键静音」「双击修饰键呼出自定义快速面板」「拖一段网页文字或图片上岛直接翻译/存图床」「仅在 VS Code 前台时生效的专属快捷键」，全部卡在壳层硬编码上。
- **破局设计建议**：将岛屿拖放网关从 `file-shelf` 抽离为壳层独立服务（同时支持 `files` / `directories` / `text` / `url` / `image` 落点）；开放可配置的壳层手势槽（收起条双击/中键/滚轮/左右滑绑定到任意命令）；在 `fuyu.commands[].keybinding` 增加 `when: { app?: string[] }`、`focusIsland`、`captureSelection` 字段。

#### B3. `ctx.windows` 缺失专业桌面叠层与系统级窗口属性
- **现状证据**：`plugin_windows.rs:17-227`、`plugin_windows_driver.rs:108-271`、`PluginWindowApp.tsx:55-92`、`macos/island_panel.rs:13-41`。
- **开发者撞墙场景**：写「全屏会议上浮的透明提词器」「跟随鼠标的划词翻译/AI 气泡」「可自由贴屏且防截屏的密码/参考图贴图」「类 Magnet 拖拽分屏热区遮罩」，在 macOS 全屏下直接被踢出屏幕或抢焦，在 Windows/macOS 下 `overlay` 被强塞一条系统标题栏，`clickThrough` 无法做局部按钮可点而空白穿透。
- **破局设计建议**：在 `ctx.windows.create()` 增加受权限/审核门控的可选属性：`nonActivating`（macOS 自动转 `NSPanel`）、`aboveFullscreen`（需权限声明，审核标黄）、`frameless`（允许 `overlay` 隐藏默认标题栏，但宿主强制保留兜底关闭快捷键/托盘管理）、`contentProtected`、`opacity`、`displayId` / `anchor: "cursor"`、`interactiveRects`（区域穿透），并补齐窗口间点对点消息或 `plugin-window` 直接复用 `ctx.host` 事件。

#### B4. `replaces` 契约半成品化，缺少冲突裁决、窗口联动与接缝移交
- **现状证据**：`windowServicesMap.ts:26-61`（独立窗不连 `pluginRuntime`）、`window-services.mjs:244`（`has()` 不查 `host`）、`timer/host/index.mjs`（漏 `provide` `reminders/v1`）、`builtins.mjs:12`（12 个禁替换服务含漏填 `builtins.json` 的 `input/v1`）、`PluginCapabilities.tsx:9`（设置页无管理界面）。
- **开发者撞墙场景**：作者认真实现了完整的 `translator/v1` 或 `timers/v1` 替换插件，用户在设置页装完启用后，发现独立翻译窗还在用旧引擎、定时提醒被静默跳过、之前装的 `ecdict` 词典引擎突然消失，且设置页里连「当前是谁在提供翻译服务」都看不到。
- **破局设计建议**：① 让所有挂载了 `windowServices` 的独立窗口（`translation`、`screenshot`）接入轻量 `hostProxy`（只订阅 `services` 与发 `service.call`，不加载 UI 插件）；② 修复 `windowServices.has()` 检查 `Boolean(current(name) || host?.has(name))`；③ 补齐 `reminders/v1` 宿主提供方；④ 在设置 → 插件页增加「服务提供者接管表」，展示每个被 `replaces` 的服务当前归属并支持多候选切换；⑤ 将内置 UI 的核心读写逐步迁至 `windowServices`（与 GPUI 迁出 WebView 同步推进）。

---

### C. 工程、安全与 DX 补齐（最后一公里暗坑清单）

#### C1. [P0 发版级 Bug] `pack-npm-sdk.mjs` 遗漏 3 个官方新模板
- **现状证据**：`packages/create-plugin/src/templates.mjs:131-132` 与 `package.json:18` 声明了 5 个模板（`island`、`command`、`search-source`、`clipboard-action`、`desktop-widget`），但发布打包脚本 `scripts/plugins-v3/pack-npm-sdk.mjs:255` 的 `files` 白名单和 `L340-341` 的 `cpSync` **只拷了 `template` 和 `template-desktop-widget`**！
- **开发者撞墙场景**：外部开发者按文档跑 `npm create fuyu-plugin@latest -- --template command`（或 `search-source` / `clipboard-action`），脚手架在 `scaffold.mjs:105` 直接因目录不存在 `ENOENT` 崩溃。
- **破局设计建议**：`pack-npm-sdk.mjs` 从 `packages/create-plugin/package.json` 的 `files` 字段动态读取模板清单，并在 SDK 打包单测中对所有模板执行一次真实解包 `scaffold` 冒烟测试。

#### C2. [P0 数据丢失风险] 无升版迁移钩子，且 `plugin-config/v1` 首次 `set()` 静默抹杀旧配置键
- **现状证据**：`packages/plugin-base/src/host/plugin-config.mjs:125-204`、`plugin-storage.mjs:111-115, 185`、`src/desktop/ui/features/updater/host/marketInstall.mjs:43-156`。
- **开发者撞墙场景**：插件从 `1.x` 升到 `2.0` 重构了 `configSchema`（如把 `city: string` 改为 `locations: object[]`）。浮屿后台静默自动更新后：`ctx.config.get()` 过滤掉所有旧键导致插件拿不到旧值；只要用户在设置页改任意一个毫不相干的开关，`PluginConfig.set()`（`L197-200`）就会把过滤后的 `current` 覆写回 `config.json`，**永久销毁用户的旧版配置**，而设置表单（`PluginSchemaForm.tsx`）全程零提示！此外云同步调用 `pluginStorageV1.replace()` 时还可能用旧设备 v1 快照覆盖新设备 v2 数据。
- **破局设计建议**：① 清单与运行时新增 `onUpgrade({ fromVersion, toVersion, rawConfig, storage })` 生命周期钩子（宿主持久化每个插件的 `lastRunVersion`，在版本变更后、首次 `apply` 前触发）；② `PluginConfig.set()` 保留未知键到 `_orphaned` 或仅按 key merge 而非全量抹除，并提供 `ctx.config.readRaw()` 只读迁移通道；③ `ctx.storage` 记录插件 `schemaVersion` 供同步冲突判断。

#### C3. [P1 调试黑洞] 跨边界错误堆栈全丢、客户端零 sourcemap、未捕获 RPC 异常从日志静默消失
- **现状证据**：
  1. `packages/plugin-base/src/host/services.mjs:10-19`、`sockets.mjs:25-27`、`rpc.mjs:33-37`、`peer.mjs:130,231,267`、`command-views-host.mjs:22-25` 在所有边界（**甚至进程内宿主到宿主的服务调用**）一律剥离 `error.stack` 与 `error.cause`；窗口端 `connection.mjs:76` 在 WS 回调里新构造 `HostCallError`，栈帧只剩 Fuyu 内部文件。
  2. `packages/plugin-cli/src/build.mjs:107-116` 与 `bundle.mjs:68, 177-206` 对客户端构建**永不生成 sourcemap**，且硬编码 `NODE_ENV="production"`（哪怕在 `fuyu-plugin dev` 下），导致 DevTools 只有混淆/打包行号与生产态精简 React 报错。
  3. `src/desktop/tauri/src/plugin_kernel/mod.rs:197-214` 启动宿主 Node 时未传 `--enable-source-maps`；`source-map.mjs` 仅被 `perf.mjs` 使用，异常日志 `dev-log.mjs:184-192` 打印的仍是打包后 `dist/host.js` 行号。
  4. `packages/plugin-base/src/client/dev-log.mjs:48-51, 111-116` 靠检查 `.stack` 里是否含 `/dev/@scope/name/` 来归属未捕获 Promise 拒绝；由于 `HostCallError` 的栈里不含插件 URL，**窗口侧未捕获的 `ctx.host.call` / 服务报错全部被 `fuyu-plugin logs` 静默丢弃**！
- **开发者撞墙场景**：外部开发者在 `fuyu-plugin dev` 里写了一个复杂插件，点了按钮没反应，`fuyu-plugin logs` 一片空白，开 DevTools 看到 `HostCallError: failed at connection.mjs:76`，完全不知道是前端哪一行调的、也不知道后端哪一行抛的。
- **破局设计建议**：`dev` 模式下客户端构建默认开启 inline sourcemap 并设 `NODE_ENV="development"`；宿主 Node 在 `--dev` 下附加 `--enable-source-maps` 且在 `dev` 错误响应 `data.__devStack` 中附带源码映射后的堆栈；窗口端在发起 `host.call` / `service.call` 前捕获轻量异步调用点（或用 `AsyncContext`/闭包标记插件 id），确保 `dev-log` 100% 归属并打印双端栈。

#### C4. [P1 热重载痛点] 改一行 CSS 竟重启整个宿主并关闭所有插件窗，且伴随模块缓存泄漏
- **现状证据**：`packages/plugin-base/src/host/versioned.mjs:26-30, 61-67`（`packageToken` 对 `build/package/` 全量文件哈希）+ `dev-reload.mjs:5-6`（500 ms 轮询 + 400 ms settle + 120 ms debounce ≈ 1 秒延迟）+ `windows.mjs:125-134`（宿主 fiber 销毁时关闭所有插件窗）+ `client/react.mjs:72`（以递增 `seq` 做 React `key` 强制全树卸载重建）+ `dev.mjs:179-185`（漏监听根目录 `config.schema.json`，改 `package.json` 的 `name` 不更新 `plugins.yml`）。
- **开发者撞墙场景**：开发者正在调一个 `plugin-window.view/v1` 独立窗口的按钮间距，改了一行 CSS 保存——等 1 秒后整个窗口被强行关掉、宿主内存状态全清空、重新打开窗口后表单与滚动条全回原点；连续调样式 50 次后，Node 与 WebView 的 ESM 模块表堆积 50 份永不释放的历史模块。
- **破局设计建议**：把 `hostToken` 与 `clientToken` 彻底拆开（只改客户端或 CSS 时绝不重启宿主 fiber，更不关插件窗）；CSS-only 变更支持直接替换 `<style data-plugin>` 节点而不重新挂载 React 树；把根目录 `fuyu.config` 指向的 schema 文件纳入 `dev.mjs` 监听器。

#### C5. [P1 CSS 隔离与 `FuyuPortal` 漏洞] `@keyframes` 全局污染、`.island-*` 误杀、Portal 浅色断层
- **现状证据**：
  1. `packages/plugin-cli/src/scopeCss.mjs:1, 179-182`：`@keyframes`、`@font-face`、`@property`、`@counter-style`、`@scope` 全未被加作用域，插件写 `@keyframes pulse {}` 会直接覆盖浮屿宿主或其他插件的同名动画。
  2. `scopeCss.mjs:3, 150-155`：`HOST_ANCESTOR` 正则把插件自己的 `.island-card` / `.side-dock-btn` 误判成宿主祖先，错改写成 `.island-card :where(.plugin-slot)[data-plugin="..."]`，直接导致插件样式彻底失效。
  3. `packages/plugin-base/src/client/ui/portal.mjs:34-46, 65-82`：全仓只有 `DesktopWidgetsApp.tsx:280` 设置了 `[data-fuyu-overlay-root]`；在岛、设置、侧边翼、插件窗里 `FuyuPortal` 退回到 `document.body`，脱离了内层 `.island-light` 容器，导致**所有 `.island-light .my-xxx` 插件样式与插件自定义 CSS 变量在 Popover/Menu/Dialog 里全部失效**！
- **破局设计建议**：给 `@keyframes` / `@property` 自动加短哈希前缀并重写 `animation-name` 引用；收紧 `HOST_ANCESTOR` 仅匹配精确的宿主根类（如 `.island-light`、`[data-theme]`）；在岛、设置、侧边翼、插件窗的 `.island-light` 同级容器上统一挂 `data-fuyu-overlay-root` 并在 `portal.mjs` 同步浅色类。

#### C6. [P1 受限宿主降级断层与 4 个隐蔽 Bug]
- **现状证据**：
  1. **`ctx.tray` / `ctx.uri` 永久挂死**：`packages/plugin-base/src/host/peer.mjs:9` 的 `UNAVAILABLE` 放着过时的 `"secrets"` 死桩，却漏列了 `tray` 和 `uri`；而 `kernel.mjs:258` 在受限模式下跳过所有 `APP_HOST_EXTENSIONS`——使用 `tray`/`uri` 的手动插件**不报错、而是永远卡死在 `waitingFor: ["tray"|"uri"]`**！
  2. **`secrets/v1` 与 `accounts/v1` 报错误导**：受限宿主把调用经 `PeerLink` 转给主宿主时带了 `window: "peer"`（`peer.mjs:144`），撞上 `secrets.mjs:26` / `accounts.mjs:18` 的 `if (caller?.window)` 检查，返回极具误导性的错误：「*only a plugin's host part keeps secrets*」，让开发者百思不得其解。
  3. **升级静默抹掉 `trusted: true`**：`packages/plugin-cli/src/installer.mjs:186` 在 `commitStaged` 里传 `trusted: item.trusted === true`（始终 `false`），直接绕过了 `L65` 原本写好的 `trusted === undefined` 保留逻辑——**用户每次更新已信任的手动 `.fuyu` 包，都会被静默降级回受限宿主**！
  4. **信任模型与引导错位**：团队私有源硬编码 `source: "market"`（`marketInstall.mjs:65-74`），绕过受限宿主直接进主宿主；而即便是经过密码学验签（`verified-market`）的手动 `.fuyu` 包仍强进受限宿主；`mobileGrantsHost.mjs:109` 甚至连**已信任的手动插件**都永久排除在手机端之外；安装确认弹窗（`PluginInstallConfirmModal.tsx:84-128`）不预告受限后哪些能力会失效，而 `PluginInstallGrantPrompt.tsx` 甚至会引导用户先授 `system:audio` 权，授完权后插件在受限宿主里依然报 `forbidden`！
  5. **静默失效通道**：受限宿主里 `fuyu.provides`/`replaces`、9 个 `EXTENSION_POINTS`、`onProgress` 流式回调（`services.mjs:254` 丢弃 `options`）、`ctx.commands.update`（`command-views-host.mjs:211-218` 返回 `true` 但不推窗口）均静默无效果；`ctx.storage` 在云同步后缓存永不失效。
- **破局设计建议**：修复 `peer.mjs:9` 补全 `tray`/`uri` 删死桩、修复 `secrets`/`accounts` 区分 `window === "peer"` 报 `restricted`、修复 `installer.mjs:186` 保留既有 `trusted`；在手动安装确认弹窗直接展示「受限模式将禁用的能力清单」与一键「信任并安装」开关，对受限插件禁止弹出无效的 `PluginInstallGrantPrompt`。

#### C7. [P2 公开 `.d.mts` 类型误导与漏导出]
- **现状证据**：
  1. `packages/plugin-base/src/index.d.mts:184-337` 把宿主专有 API（`dataDir`、`config`、`storage`、`http`、`process`、`windows`）与窗口专有 API（`host`、`keys`、`slots`）揉进同一个 `Context` 接口，导致在 `island.tsx` 调 `ctx.storage.get()` 或在 `host.ts` 调 `ctx.slots.add()` 编译全绿、运行秒崩。
  2. `packages/plugin-base/src/slot-props.d.mts:151,153,159,160,198,210` 把 4 个插槽元数据的回调参数类型写成了 `never`（不写 `as any` 根本编译不过）；`protocol.mjs:47-48,55` 与 `slot-props.d.mts:142-147,177-179` 存在元数据字段漂移；`ctx.clients.handle` / `ctx.host.on` 缺少强类型 RPC 泛型辅助。
  3. `scripts/plugins-v3/pack-npm-sdk.mjs:180` 跳过 `client/` 目录，导致极高频的 `usePluginLocale`（`client/react.mjs:14`）未从 `fuyu-plugin` / `fuyu-plugin/ui` 导出。
- **破局设计建议**：拆出 `HostContext` 与 `WindowContext`（`fuyu-plugin/host` 与 `fuyu-plugin/client` 分别导出，保留原 `Context` 作兼容别名并标弃用）；补齐插槽回调真实上下文类型（或明确隐藏内部回调）；从 `fuyu-plugin/ui` 正式导出 `usePluginLocale` 与 `HostCallError`。

---

## 四、通往真正「万物皆插件」的三阶段演进路线图

### Stage 1：抹平特权与止血（目标：第三方能写出与内置同质感的重度插件）
> **周期目标**：先修 P0/P1 暗坑，再打通「岛体呼吸感 + `NSPanel`/无框窗口 + `replaces` 真可用」。

1. **P0 止血包（1 周内可独立落地）**：
   - 修复 `pack-npm-sdk.mjs:255` 补全 5 个脚手架模板；修复 `installer.mjs:186` 升级保留 `trusted`；修复 `peer.mjs:9`（补 `tray`/`uri`）与 `secrets`/`accounts` 的 `peer` 错误码；修复 `windowServices.has()` 检查 `host`；补全 `reminders/v1` 宿主提供方。
   - 补齐 `onUpgrade` 钩子与 `plugin-config/v1` 升版不删旧键机制。
   - 修复 `dev` 模式体验：拆分 `hostToken`/`clientToken` 防止改 CSS 重启宿主关窗、客户端开启 sourcemap + `NODE_ENV="development"`、宿主加 `--enable-source-maps`、修复 `HostCallError` 在 `dev-log` 归属、`scopeCss` 补 `@keyframes` 与收紧 `HOST_ANCESTOR`、修复 `FuyuPortal` 浅色根容器。
2. **岛体融合度破冰**：
   - 落地受控的 `island.surface/v1`（收起条文本、刘海呼吸灯、进度环、悬浮预览卡、受控探出与防收起），让第三方正式拥有「灵动岛质感」。
   - 清理 4 个死槽与 1 个陷阱槽：将 `island.collapsed-center/v1` 从 `center-pattern` 解耦，其余内部槽正式从公开清单下架或接入 `island.surface/v1`。
3. **窗口与系统同权补齐**：
   - `ctx.windows` 支持 macOS `NSPanel`（`nonActivating` / `aboveFullscreen`）、无框 `overlay`、`contentProtected`、`opacity`、`anchor: "cursor"`、局部 `interactiveRects`。
   - `fuyu.commands[]` 开放 `focusIsland` / `captureSelection`；`media/v1` 补封面/会话列表，`clipboard/v1` 补富条目类型；将 `translation`/`screenshot` 独立窗口接入轻量 `hostProxy`，并在设置页上线「服务接管（`replaces`）管理表」。

### Stage 2：开放编排与去壳层硬化（目标：插件生态产生网络效应）
> **周期目标**：打破宿主单向垄断，让「插件扩展插件」「数据跨插件流动」「视觉与交互全面可插拔」。

1. **一等第三方扩展点（`ctx.extensions` + `fuyu.extensionPoints` / `fuyu.contributes`）**：
   - 允许第三方声明带 JSON Schema 的声明式扩展点与自动清理的运行时扩展点。
   - 将 9 个内置接缝迁至同一底座，实现 `replaces` 时的接缝消费权自动移交，彻底消灭孤儿接缝。
2. **语义化数据总线与组合流水线（`intents/v1` + `.fuyu-action` v2）**：
   - 引入 `Text` / `Markdown` / `Url` / `File` / `Files` / `Image` / `Json` 统一语义载荷与 `accepts`/`produces` 命令声明。
   - 打通跨插件 `command-view` `push/handoff`、统一「发送到…」二级动作面板（跨搜索/剪贴板/截图/文件拖放），升级 `.fuyu-action` 支持结构化数据传递、条件分支与任意服务步骤。
3. **壳层去硬化（主题、吉祥物、音效、拖放与手势全面插件化）**：
   - 推出零代码的声明式资产插件规范（主题皮肤 / 像素与矢量吉祥物 / 统一音效包），扩充 `appearance/v1` 与 `sound/v1`。
   - 把岛屿拖放网关从 `file-shelf` 解耦并支持文本/URL/图片/目录拖入；开放收起条双击/中键/滚轮手势绑定与带 `when.app` 条件的上下文热键。

### Stage 3：弹性内核与跨壳层统一表面（目标：100+ 插件低内存稳运行、平滑迈入 GPUI 原生时代）
> **周期目标**：把架构底座推向长期护城河。

1. **真·按需加载与有状态休眠**：
   - 修复 `kernel.mjs:94`，将窗口插槽元数据改为静态清单驱动，实现**客户端 bundle 与 WebSocket 按需惰性加载**；彻底拆离 `desktop-widgets` 与 `island` 运行时。
   - 落地 `onSuspend` / `onResume` 脱水快照协议，把 `IdleUnload` 推成命令/工具类插件的默认行为，补齐 `keeps()` 对 `CommandViews.open` 的保护。
2. **插件级故障与资源隔离**：
   - 受限宿主升级为按插件隔离文件系统写边界 + 代理级域名网络拦截（封死 `--allow-net` 通配口子）。
   - 主宿主引入可选 `worker_threads` 池（带 `resourceLimits` 内存上限与单插件事件循环看门狗）与重型插件独立进程模式，把 OOM、死循环与未捕获异常的爆炸半径从「全岛重启」缩小到「单插件自动摘除」。
3. **统一表面协议 `fuyu-view/v1` 与去 WebView 化**：
   - 收敛 Command Views、Mobile Cards、Tray Cards 为单一 `fuyu-view/v1` 协议（统一 Tone、Action、布局原语）；砍掉托盘卡片借道 `main` WebView 执行命令的历史债（改由 Rust 直调宿主 `service.call`）。
   - 配合 `gpui-shell-plan.md`，让内置 UI 逐步脱离直连 `invoke` 与 `localStorage`，使新插件默认以声明式视图同时原生运行于 GPUI 岛、桌面小组件、托盘与手机端，自由 React 退守为按需隔离的富画布逃生舱。

---

## 五、需要架构师（用户）拍板的 Top 5 核心取舍题

以下 5 个决策无法无脑全做，必须在「安全性 / 内存性能 / 架构复杂度 / 作者自由度」之间明确取舍：

### 决策 1：第三方插件能否控制灵动岛的「注意力资源」（呼吸灯、自动探出、收起条主行）？
- **矛盾**：不开放，第三方永远做不出与歌词、Agent、会议同级的灵动岛体验；完全开放，劣质或激进插件会互相抢占收起条、疯狂弹窗探出、破坏浮屿克制优雅的核心审美。
- **选项**：
  - **A（推荐）**：开放声明式 `island.surface/v1`，实行**严格分层配额制**——第三方视觉优先级硬封顶在系统硬件与内置紧急事件之下，禁止第三方自定义自由像素动画（只能用宿主预设语义色/呼吸/进度环），且默认需用户在设置里允许某插件使用「探出岛」与「呼吸灯」。
  - **B**：保守维持现状，第三方只停留在 `island.collapsed/v1` 固定小格、`island.page/v1` 和 `ctx.activities`，把岛体呼吸感永久留给内置。
  - **C**：开放自由 React 渲染进 `island.line/v1` / `island.alert/v1`（高自由度，但会彻底摧毁岛体排版一致性且与 GPUI 原生壳层背道而驰）。
- **推荐理由**：**选 A**。纯 JSON 语义化贡献既能兑现「同权质感」并天然兼容未来的 GPUI 原生岛，又把排版、防打扰与优先级仲裁权牢牢握在宿主手里。

### 决策 2：向 GPUI 原生壳层演进前，自由 React 插槽（`fuyu.client`）与声明式视图（`fuyu-view/v1`）如何定位？
- **矛盾**：现在市场与文档仍在鼓励作者写 `island.tsx` 自由 React，如果半年后切 GPUI 原生岛，这些插件将面临降级或重写；但如果现在就停更 React 插槽、强推尚未写完的 `fuyu-view/v1`，短期会打击现有作者热情。
- **选项**：
  - **A（推荐）**：**冻结扩张、双轨并行**——不再新增 WebView 专属的自由 React 插槽，只修已有 Bug（`FuyuPortal`、sourcemap、CSS 隔离）；把新投入全部押在统一的 `fuyu-view/v1`（先打通快速面板 + 托盘 + 手机 + 简单岛页/桌面卡片），对外明确宣称「标准界面写声明式视图可原生跑全端，复杂画布才用 WebView 窗口」。
  - **B**：继续重投自由 React 插槽生态，未来在 GPUI 上为每个插件嵌入 WebView 兼容（内存代价极高，违背切换 GPUI 的初衷）。
  - **C**：强硬废弃 `fuyu.client` 自由 React，强制全部迁移声明式（破坏既有生态，且图表/画布/视频类插件写不了）。
- **推荐理由**：**选 A**。和 `gpui-shell-plan.md` 严丝合缝，把未来迁移债务在生态起量前锁死。

### 决策 3：内置 29 个功能还要不要彻底「服务化 + 去直连 `invoke`」以实现真正的 `replaces`？
- **矛盾**：当前 30 个内置目录有 417 次直连 `invoke`，且 6 大核心主 UI 不走 `windowServices`。全部重构为「UI 只调公开服务、Rust 命令只由服务提供方调」工程量巨大（数周工作量），且会带来一跳 IPC 延迟（对截图/实时音频电平尤其敏感）。
- **选项**：
  - **A（推荐）**：**分层同权（核心可换，底层能力开放而非强拆）**——只对高替换价值的领域（`translator`、`ai`、`lyrics`、`calendar`、`timers`、`reminders`、`search`、`clipboard` 读写）做彻底的 `replaces` 闭环（修独立窗遮蔽、修 `has()`、移交 `EXTENSION_POINTS`、加设置接管表）；对重性能/强系统的内置（截图捕获、录屏、音频电平）不强求整个 UI 被 `replaces`，改为把底层原语（`capture/v1`、`ocr/v1`、`drag/v1`）拆成受权限保护的公开服务，让第三方可以独立造一个同级甚至更强的插件并把内置关掉。
  - **B**：教条式全量重写 29 个内置插件，禁止任何 UI 调 Tauri `invoke`（工期极长，截图/录屏延迟恶化）。
  - **C**：放弃 `replaces`，只保留 `EXTENSION_POINTS` 增量扩展（违背「万物皆插件」可替换承诺）。
- **推荐理由**：**选 A**。用户想要的是「能换掉翻译/日历/歌词，或者关掉内置截图换用更好的第三方截图」，而不是为了一纸教条让截图掉帧。

### 决策 4：主宿主的进程/线程隔离要做到多深（单进程 vs `worker_threads` 池 vs 每插件独立进程）？
- **矛盾**：同进程 Cordis 最省内存（100 插件约 37 MB）、零序列化延迟、支持进程内回调扩展点；但一个插件 OOM 或死循环会拖垮全岛。拆成 `worker_threads` 后，V8 每个 Worker 都有额外固定内存开销（通常 8–15 MB/Worker），且 Cordis 上下文跨线程必须彻底 JSON 化。
- **选项**：
  - **A（推荐）**：**按需分级隔离，先做「惰性加载 + 休眠」，再给重插件开隔离池**——① 优先修完 `kernel.mjs:94` 的 WebView 预加载漏洞与 `IdleUnload` 普及，把常驻活跃插件压到 5–10 个以内；② 不给每个小插件无脑开 Worker，而是分成 3 个固定故障域：**内置核心宿主** + **第三方轻量工作池（1–2 个 Worker，崩了不影响内置与核心功能）** + **受限/重型插件独立进程（按 `isolation: "process"` 或受限分级按需拉起，按插件隔离写路径）**。
  - **B**：一插件一 `worker_threads`（100 个活跃插件内存轻松破 GB，与浮屿轻量低内存定位冲突）。
  - **C**：维持单一主宿主进程不变，仅靠 60 秒 5 次自动停用与安全模式兜底（随着外部插件增多，一次第三方死循环导致全岛断联 15 秒的体验风险会持续放大）。
- **推荐理由**：**选 A**。先消除「内置核心被第三方连坐」的最大痛点，同时把内存增量锁定在常数级（而非随插件数线性爆炸）。

### 决策 5：团队私有源与手动 `.fuyu` 包的信任边界该怎么划？
- **矛盾**：目前源码里存在明显倒挂——未经过官方审核的「团队私有源」因为硬编码 `source: "market"` 直接进了**无沙箱的主宿主**，而经过官方密码学验签（`verified-market`）的离线 `.fuyu` 手动安装包反而被关进**功能残缺的受限宿主**，且每次升级已信任手动包还会因 Bug 失去信任状态。
- **选项**：
  - **A（推荐）**：**按「可验证信任根 + 用户显式授权」而非「安装渠道」分级**——官方市场源与经过官方签名验证的离线 `.fuyu` 包进主宿主；未审团队源与未签名手动 `.fuyu` 包默认进受限宿主，但在**安装确认弹窗**直接清晰列出受限项并提供一键「信任该组织/该插件并进主宿主」，且升级同签名包时严格保留信任状态。
  - **B**：所有非官方市场来源（含团队源与所有手动包）一律强进受限宿主，禁止一键信任（最安全，但企业团队内网分发重度工具插件体验极差）。
  - **C**：弱化受限宿主，让团队源与手动包默认全进主宿主，仅靠安装确认与访问记录（放弃了 E88.3.3 辛苦建起的纵深防御）。
- **推荐理由**：**选 A**。逻辑自洽、堵住团队源静默提权口子的同时，彻底解决手动包开发者与团队用户的降级挫败感。

---

## 六、拍板记录与任务拆解

> **2026-12-12 用户拍板**：「都做，先建 issue 和计划 todo 文档」。以上 5 项取舍全部按推荐选项 A 执行，已建父任务 [E122](/docs/tasks/0-archive/E/E122.md)（[#2014](https://github.com/TixXin/fuyu/issues/2014)）及 18 项子任务 `E122.1`–`E122.18`（`#2015`–`#2032`），完整分阶段 Todo、依赖图与并行波次见 [everything-plugin-plan.md](/docs/architecture/history/everything-plugin-plan.md)。
