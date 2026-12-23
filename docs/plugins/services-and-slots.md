# 服务、接缝与插槽参考

本文档列出插件平台已转正的全部**公开服务**、**9 个扩展接缝（Seam）**与**窗口界面插槽（`SLOTS`）**。第三方插件作者从 npm 包 `fuyu-plugin` 导入：`fuyu-plugin/services`（服务定义）和 `fuyu-plugin/protocol`（插槽与主题常量）；其余子路径是 `fuyu-plugin/ui`、`/ui.css`（界面组件，见第九节）、`/testing`（见[测试插件](testing.md)）、`/eslint`（见[自动检查](ci.md)）和 `/host`；在本仓库内部对应 `@fuyu/plugin-services` 与 `@fuyu/plugin-base/protocol`。

---

## 一、公开服务（`fuyu-plugin/services` / 仓内 `@fuyu/plugin-services`）

在宿主插件中通过 `ctx.services.get(serviceDef)` 调用（并在 `package.json` 的 `fuyu.inject.required` 或 `optional` 中声明服务名）；在窗口插件中通过 `ctx.services.get(serviceDef)` 调用。想要整体替换某项内置服务的插件，在 `package.json` 中声明 `fuyu.provides` 与 `fuyu.replaces`，并在宿主调用 `ctx.services.provide(serviceDef, impl)`。插件自己提供给别的插件的服务，名字要以包名的作用域开头（`@someone/fuyu-weather` 提供 `someone.weather/v1`），写在 `fuyu.provides` 里；`replaces` 里的内置服务名不受这条限制。

| 服务名 | 导出常量 | 默认提供者 | 方法 | 事件 | 说明 |
|---|---|---|---|---|---|
| `accounts/v1` | `accountsV1` | 宿主内核 | `signIn({ provider, account? })`、`status({ account? })`、`request({ account?, url, method?, headers?, body? })`、`signOut({ account? })` | `changed`（只发给登录的那个插件） | 用系统浏览器登录用户在某个网站的账号，凭据留在系统凭据里，以这个账号的身份发请求；只给宿主代码，见下面「十、登录账号」 |
| `agents/v1` | `agentsV1` | `agents` | `sessions()`、`usage()`、`focus({ provider, sessionId?, cwd?, title? })`、`remoteHosts()` | `changed`、`nextWaiting` | AI 代理会话列表、额度用量、跳到对应终端或编辑器窗口、SSH 远程电脑列表；会话的 `title`、`cwd`、`lastReply` 要声明 `"agents:transcript"` 且用户打开「读取 AI 会话内容」才给（浮屿自己的窗口、内置插件和手机远控不用），否则为 `null`、其余状态照常（C309 起，此前只对受限插件置空）；会话或状态变化时实时发 `changed`（`{ count, running?, waiting?, failed? }`），用户按「跳到下一个等回复的会话」快捷键时发 `nextWaiting` |
| `agents.control/v1` | `agentsControlV1` | `agents` | `capabilities({ provider, sessionId })`、`sendPrompt({ provider, sessionId, text, effort?, model?, permissionMode?, allowForegroundFallback? })`、`interrupt({ provider, sessionId })`、`slashCommands({ provider, sessionId })`、`listAdapters()` | `changed` | 三层 AI 代理会话控制路由（L1 静默终端/CLI 注入、L2 经 `agents.controls` 扩展接缝注册的原生桌面适配器、L3 仅查看降级），审批复用 `approvals/v1`；不可被第三方 `replaces`，详见下表补充 |
| `agents.transcript/v1` | `agentsTranscriptV1` | `agents` | `tail({ provider, sessionId, limit?, cursor?, before? })`、`subscribe({ provider, sessionId, cursor? })`、`unsubscribe({ provider, sessionId })`、`toolOutput({ provider, sessionId, callId, maxBytes? })` | `appended`、`stream` | 统一增量读取本地 AI 代理会话历史（规范化 Session IR：`text` / `thinking` / `toolUse` / `toolResult` / `approval` / `error`），自动脱敏敏感凭据并将单条工具输出截断在 8 KB 内；需声明 `"agents:transcript"` 且用户在插件详情打开「读取 AI 会话内容」（默认关闭，手机远控不用另开），事件只发给订阅了该会话的插件；不可被第三方 `replaces`，受限宿主禁用，详见下表补充 |
| `ai/v1` | `aiV1` | `ai-services` | `ask({ messages, system?, engine? })`（流式 `progress`）、`status({ engine? })` | 无 | 多轮 AI 问答，用「设置 › AI 服务」里的服务和模型；关闭快捷翻译不影响 `ai/v1`；`messages` 里 `user` 可带 PNG / JPEG / WebP 的 data URL 图片（要模型支持看图），回答带 `local` 表示是不是本机模型；`status` 说模型配没配好（`ready`）、是不是本机（`local`）、用户有没有把它标成能看图（`images`），不发请求 |
| `appearance/v1` | `appearanceV1` | `theme-market` | `get()` | `changed` | 岛的外观，现在只有水母画风：`{ jellyfishStyle, at }`，`jellyfishStyle` 是 `vector`、`flat`、`sticker`、`mono`、`neon`、`chunky`、`fine` 之一，`at` 是岛上次报来的时刻（毫秒，岛还没报过时是 `0`，画风按 `vector`）；用户换画风时发 `changed`。只读：`report` 只有浮屿自己的岛窗口能调，插件调回 `forbidden`。「主题市场」关着时调用回 `not-ready`，建议在 `fuyu.inject.optional` 中声明 |
| `approvals/v1` | `approvalsV1` | `agents` | `list()`、`decide({ id, decision, message?, sessionAllowId?, answers? })`、`permission()` | `arrived`、`closed` | AI 代理待审批队列、到达/结束实时事件与代为裁决（`"allow"` / `"deny"` / `"allowSession"` / `"answer"`）；需在 `fuyu.permissions` 声明 `approvals:read` / `approvals:decide`，`decide` 仅宿主可调且默认拒绝、需用户在插件详情显式分档授权（手机远控另可在装完后的「允许」框里勾选并点允许，见下文三档授权一条），不可被第三方 `replaces`，受限宿主禁用，详见下表补充 |
| `ask/v1` | `askV1` | `ask` | `open({ text? })` | `open` | 打开岛上的快问页，`text` 填进输入条（最多 4000 字）；快问默认关，关着时调用回 `not-ready` |
| `biometrics/v1` | `biometricsV1` | 宿主内核 | `permissions()`、`available()`、`authenticate({ reason, allowDevicePasscode? })` | 无 | 调用系统原生生物识别验证（0.3.18-beta.4 起，macOS `LocalAuthentication` Touch ID / Face ID / Optic ID，默认允许系统密码回退；Windows 暂不支持、返回 `available: false`）：须在 `fuyu.permissions` 声明 `"biometrics:authenticate"` 且用户在插件详情显式开启授权（默认关闭，可随时撤销）；系统弹窗由宿主标明插件 ID 和显示名，理由最多 120 个字符，撤权后在途结果失效。提示格式为 `插件 <插件 ID> (<显示名>)：<reason>`，10 秒限 5 次且 60 秒内被拒或取消满 3 次自动冷却 60 秒（`rate-limited`，剩余毫秒数见 `error.data.retryAfterMs`）并记入审计；仅主宿主代码可调，受限宿主与窗口直调拒绝，审核标黄，不可被第三方 `replaces` |
| `text-actions/v1` | `textActionsV1` | `text-actions` | `open({ text? })`、`actions({ text, locale? })`、`run({ id, text, locale? })` | `open` | 划词动作条：打开岛上的「划词」页，列出、执行插件加的文本动作（见上面第 5 个接缝的 `surfaces`）；默认关，关着时调用回 `not-ready` |
| `actions/v1` | `actionsV1` | `actions` | `list()`、`get({ id })`、`save({ doc, from? })`、`remove({ id })`、`setEnabled({ id, enabled })`、`setRevoked({ id, revoked })`、`run({ id, input?, params?, surface?, runId?, confirmed? })`、`cancel({ runId })`、`secrets({ id })`、`setSecret({ id, name, value })`、`removeSecret({ id, name })` | `changed`、`run` | 动作：读写、执行用户建的步骤文件（格式见 [actions.md](../architecture/plugins/actions.md)）；要确认、填参数或密钥时 `run` 先回 `needs-*`，问完再调。`from: "market"` 和 `setRevoked` 给市场（`updater`）用，被撤销的动作 `run`、`setEnabled(true)` 回 `revoked`。插件只能改、删自己建的动作，动别人的回 `not-owner`；插件发起的运行（包括经搜索、剪贴板、划词转一手的）要用户确认，回 `needs-confirm` |
| `clipboard.actions/v1` | `clipboardActionsV1` | `clipboard` | `actions({ item, surface?, locale? })`、`run({ id, item, surface?, locale? })` | `changed` | 列出、执行在宿主里注册的剪贴板动作（下面第 5 个接缝），剪贴板窗口用它 |
| `calendar/v1` | `calendarV1` | `calendar` | `events({ refresh? })`、`sources()` | `changed` | 读取上月初至下月底的日程列表与失败源诊断（`problems`），不含订阅链接与密码 |
| `capture/v1` | `captureV1` | 宿主内核 | `permissions()`、`displays()`、`targets()`、`capture({ displayId?, rect?, maxWidth?, format?, quality? })` | 无 | 读取显示器与可捕获窗口几何并抓取屏幕/区域图像（0.3.18-beta.1 起）：需声明 `"capture:screen"` 且用户在插件详情显式授权（默认关闭）；受限宿主与窗口直调一律 `forbidden`，锁屏拒捕，抓帧 10 秒限 10 次并写入审计，审核标黄；关掉内置「截图和录屏」或「设备提示」时仍可用，不可被第三方 `replaces` |
| `clipboard/v1` | `clipboardV1` | `clipboard` | `history({ limit?, images?, includeRich? })`、`image({ id, size?, maxBytes? })`、`copyText({ text })`、`pasteText({ text, enter? })` | `captured`、`changed` | 读取最近复制的文本记录（第三方插件的 `history` / `image` 要声明 `"clipboard:read"` 并经用户在插件详情打开，`pasteText` 要 `"computer:control"` 授权，受限宿主一律拒；内置插件与手机远控不受限；1–50 条，`images: true` 时连图片条目一起，`includeRich: true` 需 `"clipboard:rich"` 且受限宿主拒绝，补充 `files`/`html`/`note`/`sourceApp`/`pinned` 与 `kind: "files" \| "html"`，打码敏感条目绝不泄露明文）、按 id 取图片的缩略图或原图、写入剪贴板历史、向当前前台窗口粘贴文本；新捕获发 `captured`，历史发生任意变更时按订阅兴趣发 `changed`（`{ at, count?, latestId? }`，不含明文） |
| `commands/v1` | `commandsV1` | 宿主内核 | `list()`、`run({ plugin, command, args? })`、`setKeybinding({ plugin, command, keybinding })`、`view({ plugin, command, args?, query?, viewId?, locale? })`、`action({ plugin, command, viewId, action, item?, values?, query? })`、`closeView({ viewId })` | `changed`、`viewUpdated` | 列出已声明与运行中注册的插件命令、执行命令、修改或恢复全局快捷键及查询冲突状态；清单里写了 `menus` 的命令，`list()` 的条目带 `menus`，写了 `mode: "view"`、`fallback`、`keywords` 的带上同名字段。`view` / `action` / `closeView` 给统一搜索画插件的声明式视图（列表、网格、详情、表单，协议见 [命令视图](../architecture/plugins/command-views.md)）：宿主按上限表校验插件给的视图，超出报 `bad-view`，非视图命令报 `not-view`；`action` 回的 `push.view` 由宿主分配新 `viewId` 一起带回；插件 `ctx.commands.update(viewId, patch)` 推来的增量经 `viewUpdated` 发出。`setKeybinding` 只给浮屿自己的窗口用；手动安装、未信任的插件只能 `run` / `view` / `action` / `closeView` 自己的命令和视图，也不能订阅 `viewUpdated`。所有插件的 `closeView` 只关得了自己打开的视图和自己命令的视图，别的回 `{ closed: false }` |
| `computer-control/v1` | `computerControlV1` | 宿主内核 | `permissions()`、`listWindows()`、`snapshot({ windowId, maxDepth?, interactiveOnly? })`、`act({ generationId, windowId, ref, action, value? })`、`captureWindow({ windowId, maxWidth?, quality? })`、`stop()` | | 原生桌面无障碍与窗口截屏（Mac 走 AXUIElement，Electron 窗口自动开 `AXManualAccessibility`；Windows 走 UI Automation）：快照给出带 `@ref` 的骨架节点和 `generationId`，界面变了或代数过期时 `act` 回 `STALE_REF`、不执行（`act` 按快照时的位置找回控件后，还要核对角色、名字、相对窗口的位置和系统给的元素身份，任何一项对不上都算界面变了，例如计算器的「全部清除」变成「清除」后要重新快照）；读需 `computer:read`，`act` 需 `computer:control` 且用户在插件详情打开「桌面操控」（与 `system-control/v1` 共用授权表、审计和 10 秒 20 次限速），只限主宿主调用、受限宿主一律拒绝；密码管理器、钥匙串、系统设置、UAC / 凭据框和浮屿自己的窗口在 Rust 里写死拒绝（`RESTRICTED_APP`），锁屏时 `snapshot` 和 `act` 都回 `SCREEN_LOCKED`；审计按原因分开记（未授权、锁屏、受保护应用、急停、限速、界面已变），`stop()` 由浮屿窗口或声明了 `computer:control` 的插件调用时作废全部 `@ref` 并暂停写操作 30 秒，只有读权限的插件只作废自己的；`pasteText` / `keyCombo` 暂回 `UNSUPPORTED`，打字和按键用 `input/v1`；不可被第三方 `replaces` |
| `desktop.canvas/v1` | `desktopCanvasV1` | 宿主内核 | `displays()`、`state()`、`syncOwnedWidgets({ ownedWidgets })`、`grantStatus({ pluginId? }?)`、`ensureAddGrant({ pluginId, prompt? })`、`pickMedia({ mode })`、`listMedia({ grantId })`、`removeMedia({ grantId })` | `grantDecision` | L0 桌面画布与受控媒体原语（0.3.19-beta.6 起）：`displays()` 需 `("desktop:bounds" \| "desktop:layout") && "system:read"`；查询自身 `grantStatus()` 需 `"desktop:bounds"`（或 `"desktop:layout"`）；`ensureAddGrant()` 替自身申请需 `"desktop:layout"`；全局画布状态 `state()`、组件属主同步 `syncOwnedWidgets()`、查询/代他人申请的 `grantStatus()` / `ensureAddGrant()` 除声明 `"desktop:layout"`（`state()` 另需 `"system:read"`）外还要求调用方为基座层（`essential` / `foundation`），第三方即使声明权限也回 `forbidden`；`grantDecision` 事件仅定向发给基座层和对应 `pluginId` 本人；`pickMedia({ mode: "file" \| "folder" })`、`listMedia({ grantId })`、`removeMedia({ grantId })` 需 `"desktop:media"`（非阻塞异步对话框、全应用单框、仅前台活跃窗口可唤起、标题注明插件来源、单插件 10 秒限 3 次、60 秒超时后迟到选择不落盘，授权号由本机随机密钥 + 插件 ID + 路径 HMAC 生成并绑定插件，仅返回 16 位十六进制 `grantId` 与 `/desktop-media/<grantId>/<index>` 相对协议路径，绝不泄露宿主真实磁盘路径）；仅主宿主代码可调，受限宿主与窗口直调一律 `forbidden`，记入访问记录，不可被第三方 `replaces` |
| `drag/v1` | `dragV1` | 宿主内核 | `permissions()`、`start({ paths })` | 无 | 从当前活跃窗口发起原生系统文件拖出（0.3.18-beta.1 起，1–20 个存在路径，返回 `{ dropped }`）：需声明 `"drag:files"` 且用户在插件详情显式授权（默认关闭）；受限宿主与窗口直调一律 `forbidden`，10 秒限 10 次并写入审计，审核标黄；关掉内置「文件中转」或「设备提示」时仍可用，不可被第三方 `replaces` |
| `input/v1` | `inputV1` | 宿主内核 | `permissions()`、`typeText({ text })`、`keyTap({ key, modifiers? })` | | 往最前面的应用里模拟打字和按键（0.3.17-beta.6 起）：需 `input:simulate`，装好后默认关，用户在插件详情打开「模拟键盘输入」；与 `computer-control/v1` 共用授权表、访问记录、急停和 10 秒 20 次限速，只限主宿主调用，详见下面补充；不可被第三方 `replaces` |
| `mcp.client/v1` | `mcpClientV1` | `ai-services` | `servers({ tools? })`、`call({ server, tool, arguments? })` | `changed` | 调用户在「设置 › AI 服务 › MCP 服务器」里配好的 MCP 服务器（stdio 或 Streamable HTTP，0.3.18-beta.1 起）：需 `mcp:client`，只列出、只能调用户在插件详情里逐个打开的服务器；`call` 支持窗口侧 `onProgress`，详见下面补充；不可被第三方 `replaces` |
| `file-shelf/v1` | `fileShelfV1` | `file-shelf` | `list()`、`add({ paths })`、`drag({ paths })` | 无 | 读取文件中转列表、将 1–20 个本地绝对路径加入文件中转，或从岛窗口直接发起原生系统文件拖出（返回 `{ dropped }`） |
| `fuyu.countdown/v1` | `fuyuCountdownV1` | `@fuyu/countdown`（官方插件） | `list()`、`primary()` | `changed` | 只读复用用户在官方倒数日插件中配置好的纪念日/倒数日及预计算的公历/农历剩余天数；`repeat` 只表示每年重复，每月、每周重复看可选字段 `repeatRule`（倒数日 1.5.0 起），`effectiveDate`、`daysLeft` 已经按它算好；建议在 `fuyu.inject.optional` 中声明并做未装降级 |
| `fuyu.mobile/v1` | `fuyuMobileV1` | `@fuyu/mobile-bridge`（官方插件） | `register({ surface, card? })`、`unregister({ surface })`、`respond({ id, result?, error? })`、`publish({ surface, event, data? })` | `call`（只发给登记了该面板的插件） | 把插件放到已配对的手机上（插件上手机，E113.12）：先在清单 `fuyu.mobile.surfaces` 声明面板的 `id`、档位（`read` / `write` / `control`）、方法和事件，宿主代码 `register` 后收 `call` 事件、用 `respond` 回结果；超出清单的方法和事件一律被拒，每一档要用户在电脑的设置里打开，见 [插件上手机](../architecture/plugins/mobile-surface.md) |
| `fuyu.pomodoro/v1` | `fuyuPomodoroV1` | `@fuyu/pomodoro`（官方插件） | `status()`、`today()` | `changed` | 只读复用用户在官方番茄钟插件中的专注/休息阶段、运行态、剩余时间基准与今日完成轮数；建议在 `fuyu.inject.optional` 中声明并做未装降级 |
| `fuyu.stock/v1` | `fuyuStockV1` | `@fuyu/stock`（官方插件） | `watchlist()`、`quotes()` | `changed` | 只读复用用户在官方自选股插件中配置好的自选列表、涨跌配色与最新缓存/实时行情；建议在 `fuyu.inject.optional` 中声明并做未装降级 |
| `fuyu.weather/v1` | `fuyuWeatherV1` | `@fuyu/weather`（官方插件） | `current()`、`forecast()`、`location()` | `changed` | 只读复用用户在官方天气插件中配置好的城市、实时温度、空气质量与逐小时/每日预报；建议在 `fuyu.inject.optional` 中声明并做未装降级 |
| `fuyu.world-clock/v1` | `fuyuWorldClockV1` | `@fuyu/world-clock`（官方插件） | `cities()`、`focused()` | `changed` | 只读复用用户在官方世界时钟插件中配置好的城市列表、关注城市与时间格式；建议在 `fuyu.inject.optional` 中声明并做未装降级 |
| `lyrics/v1` | `lyricsV1` | `music` | `lookup(query)`、`sources()` | `changed` | 查询当前曲目的 LRC 同步歌词与双语翻译、列出已登记的歌词来源 |
| `macos-widgets/v1` | `macosWidgetsV1` | 宿主内核 | `setView({ cardId?, title?, subtitle?, view })`、`removeView({ cardId? })`、`clear()` | 无 | 向 macOS 原生 WidgetKit 通用小组件扩展发布声明式 `fuyu-view/v1` 快照（`0.3.19-beta.6` 起，仅主宿主/受管子宿主插件代码可调，受限宿主与窗口直调均回 `forbidden`；非 macOS 平台返回 `supported: false`）：插件须在 `fuyu.surfaces` 声明 `"macos-widget"`，且小组件动作绑定的命令须在自身 `fuyu.commands[].surfaces` 显式声明 `"macos-widget"`；带 `confirm` 或破坏性/控制级的动作在回传执行前由主程序弹原生确认框；每插件最多 8 张卡、全局最多 64 张卡，源图标限 ≤ 1024×1024 且 ≤ 512 KB 并预缩放为 ≤ 128×128 PNG；快照与动作参数以明文 JSON 存于共享容器，请勿写入密钥、令牌或敏感隐私数据，详见 [macos-widgetkit-prototype.md](../architecture/plugins/macos-widgetkit-prototype.md) |
| `market/v1` | `marketV1` | `updater` | `catalog()`、`refresh()`、`details({ name, locale? })`、`media({ url })`、`inspectPackage({ base64 })`、`installMarket({ name, version? })`、`installBundle({ id })`、`installFile({ base64, expectedSha256? })`、`setManualAllowed({ allowed })`、`setEnabled({ id, enabled })`、`uninstall({ id, removeData? })`、`dismissAutoUpdated({ at })`、`actionDetails({ id, version? })`、`installAction({ id, version? })`、`uninstallAction({ id })`、`tryPackage({ name, version? })`、`inspectSource(…)`、`addSource(…)`、`removeSource({ id })`、`refreshSource({ id })` | `changed`、`installProgress` | 插件市场索引拉取与验签、3 天冷静期筛选、详情页的资料、`.fuyu` 包预检与安装、撤销停用、第三方插件启停与卸载、自动更新的记录；市场上的动作也从这里列出、装、更新和卸载 |
| `media/v1` | `mediaV1` | `music` | `nowPlaying({ sessionId?, includeCover? }?)`、`sessions()`、`playPause({ sessionId? }?)`、`next({ sessionId? }?)`、`previous({ sessionId? }?)`、`seek({ positionMs, sessionId? })` | `changed` | 读取当前或指定播放器媒体状态与控制播放/上曲/下曲/跳转进度，支持返回专辑封面 `coverDataUrl`（限 512 KB）、`activeSessionId`、`shuffleActive`/`canShuffle`、`repeatMode`（`off`/`one`/`all`）/`canRepeat`、`trackId` 与多播放器 `sessions` 列表；换歌或播放状态变化时发 `changed` |
| `messages/v1` | `messagesV1` | `messages` | `sources()`、`notify(notice)`、`clear({ source? })` | `changed`、`arrived`、`action` | 查询各消息来源未读状态、推送结构化新消息通知（进收起条预览、横幅与到达面板）、清理未读。`notify` 返回 `{ shown, receivedAt }`：`shown` 是真的显示了这条通知才为 `true`。岛开着时在岛上显示；用户把岛关掉时改发系统通知（`layout: "inline"` 又没有 `actions` 的短提示除外，它只在岛上显示，这时回 `false`；标题前加插件名，`actions` 最多带前 3 个，点了照样发 `action`；0.3.18-beta.1 起，之前直接丢掉）。岛展开着、用户关了插件通知、开着勿扰或暂停提醒、一分钟超过 20 条、系统没授权通知、岛 3 秒内没回话时都是 `false`，不报错。宿主代码和窗口代码调用的结果一样，`shown: false` 时可以换别的方式提醒 |
| `mobile-grants/v1` | `mobileGrantsV1` | 宿主内核 | `surfaces()`、`grants()`、`audit()`、`authorize({ plugin, device, level, method, bucket? })`、`record({ plugin, device, level, method, outcome })`、`revoke({ plugin, level })` | `changed` | 手机网关的授权关口，第三方插件用不了：`authorize` / `record` / `revoke` 只给 `@fuyu/mobile-bridge` 的宿主代码，浮屿自己的窗口只能读。授权表存 `<fuyuHome>/mobile-surface-grants.json`，只有设置窗口能打开一档；写和控制操作限速（10 秒连续 40 次、离散 5 次）并记最近 100 条审计，控制档在岛上提示，不可被第三方 `replaces` |
| `ocr/v1` | `ocrV1` | 宿主内核 | `recognize({ imageDataUrl \| path })`、`readQr({ imageDataUrl \| path })` | 无 | 本地系统 OCR 文字与词框识别及二维码解码（0.3.18-beta.1 起）：需声明 `"ocr:read"`，仅限宿主代码调用，每插件 10 秒限 20 次、输入限 20 MB，审核标黄；受限宿主禁止传本地 `path`（报 `forbidden`），仅允许传 `imageDataUrl`；关掉内置「截图和录屏」或「设备提示」时仍可用，不可被第三方 `replaces` |
| `plugin-config/v1` | `pluginConfigV1` | 宿主内核 | `list()`、`get({ id })`、`set({ id, values })`、`reset({ id })` | `changed` | 按插件 `fuyu.config` JSON Schema 读取、校验、持久化与重置插件配置（`<dataDir>/<id>/config.json`）。插件（主宿主、受限宿主和插件窗口里的代码）只能 `get` / `set` / `reset` 自己的 `id`，碰别的插件或调 `list()` 回 `forbidden`；宿主内核和浮屿自己的窗口（设置窗口、岛）不受这条限制，内置的 `updater` 可以 `get` 别的插件的设置（用来维护插件名单，不能写）。`changed` 事件带新值，只送给被改的那个插件（含它的插件窗口）、宿主内核、内置的 `updater` 和浮屿自己的窗口，别的插件订阅了也收不到。插件读写自己的设置用 `ctx.config` 更省事 |
| `plugin-storage/v1` | `pluginStorageV1` | 宿主内核 | `list()`、`get({ id })`、`replace({ id, values })` | `changed`（`{ id, origin }`） | 插件 `ctx.storage` 背后的存储（`<dataDir>/<id>/storage.json`）。插件只能 `get` 自己的；`list()` 和 `replace()` 只给宿主内核和浮屿自己的窗口（岛用它把各插件的存储镜像进设置同步，再把别的设备同步来的写回）。插件读写自己的存储用 `ctx.storage` |
| `plugin-windows/v1` | `pluginWindowsV1` | 宿主内核 | `getRules({ id })`、`setRules({ id, disallowAlwaysOnTop?, disallowClickThrough?, hideAll? })`、`list({ id? })` | `changed` | 查询当前独立插件窗口状态，以及读写「禁止置顶 / 禁止点击穿透 / 隐藏全部窗口」护栏规则。`setRules` 只给浮屿自己的窗口用；插件调 `list` / `getRules` 只看得到自己的；`changed` 带 `{ plugin, items, rules? }`，`items` 只有 `plugin` 的窗口，只发给它自己和浮屿的窗口 |
| `pointer-monitor/v1` | `pointerMonitorV1` | 宿主内核 | `permissions()`、`setRegions({ regions })`、`subscribe({ throttleMs? })`、`unsubscribe()` | `regionEnter`、`regionLeave`、`move`、`paused` | L2 级受控鼠标热区与节流全局坐标监听（绝不含键盘输入）；仅主宿主代码可调且受限宿主拒绝，需声明 `pointer:region` / `pointer:global` 并在插件详情逐项手动授权（默认关闭），锁屏与密码管理器/系统授权窗/设置页自动静默暂停，活跃监听时岛上常驻提示并支持一键急停撤销，不可被第三方 `replaces` |
| `reminders/v1` | `remindersV1` | `timer`（主窗口） | `push({ id, source, icon, title, detail?, snoozable? })` | 无 | 往主窗口提醒队列推送一条提醒卡片 |
| `screenshot.actions/v1` | `screenshotActionsV1` | `screenshot` | `list()`、`run({ id, context })` | `changed` | 列出、运行宿主里登记的截图后动作；截图卡片和截图历史面板经它显示宿主插件的动作 |
| `search/v1` | `searchV1` | `search` | `open({ query? })`、`sources()`、`catalog({ locale? })`、`query({ seq, text, source?, locale? })`、`run({ source, id, text?, locale? })` | `changed`、`results`、`open` | 统一搜索：列出已登记的搜索来源、取目录型来源的全部条目、问查询型来源（250 毫秒内答上的先回，晚到的经 `results` 补）、执行一条结果（返回 `{ keepOpen, message, page, copy }`）；`open` 在快捷键要岛打开搜索页时发（`{ query }`），方法 `open({ query? })` 让岛带着文字打开搜索页（C191.3）。第三方插件要声明 `"clipboard:read"` 并经用户打开，`catalog` 才带剪贴板条目，没有时不带；`run` 剪贴板条目回 `permission-undeclared` 或 `forbidden`；手动安装、未信任的插件只能 `run` 自己的命令。设计见 [search.md](../architecture/plugins/search.md) |
| `secrets/v1` | `secretsV1` | 宿主内核 | `list()`、`get({ name })`、`set({ name, value })`、`remove({ name })` | 无 | 插件自己的密钥，存在系统凭据里（Windows 凭据管理器、macOS 钥匙串），见下面「存密钥」 |
| `settings.kv/v1` | `settingsKvV1` | 宿主内核 | `keys()`、`get({ key })`、`cas({ key, before?, expectedVersion?, after })` | `changed`（按插件权限定向投递） | L0 白名单设置键值读写与版本化 CAS 同步原语（0.3.19-beta.6 起）：按设置键绑定独立权限（当前开放 `fuyu-desktop-widgets` → `"settings:desktop-widgets"`，审核标黄；单次写入上限 256 KiB 且要求合法 JSON 对象；`fuyu-settings`、`fuyu-market-plugins`、`fuyu-agent-approval` 等主体私有键双端写死拒绝 `forbidden`）；访问桌面组件设置键与订阅 `changed` 除声明权限外还要求调用方为基座层（`essential` / `foundation`），第三方即使声明也回 `forbidden`；仅主宿主代码可调，受限宿主与窗口直调一律 `forbidden`，记入访问记录，不可被第三方 `replaces` |
| `system-context/v1` | `systemContextV1` | 宿主内核 | `snapshot()` | `app`、`idle`、`lock`、`sleep`、`power`、`network`、`displays` | 前台应用（只有程序名）、空闲、锁屏、醒来、电源和电量、网络、显示器；有人订阅才开始看，载荷见表下 |
| `system-control/v1` | `systemControlV1` | 宿主内核 | `permissions()`、`snapshot()`、`levels()`、`audioOutputs()`、`stats()`、`topMemoryApps({ limit? })`、`keepAwakeStatus()`、`setVolume({ level })`、`setMuted({ muted })`、`setAudioOutput({ id })`、`setBrightness({ level })`、`setKeepAwake({ active, keepDisplay? })`、`launchApp({ target \| path })`、`trimMemoryApps()`、`displays()`、`radios()`、`power({ action })`、`setRadio({ bluetooth?, wifi? })` | `changed` | 系统硬件状态读取与分级受控系统调控（音量/静音/音频设备切换、亮度、防休眠托管与锁屏睡眠关屏、蓝牙和 Wi-Fi 开关、应用启动与内存整理，每块屏的矩形）；需声明 `system:read` 及对应写权限（`system:audio` / `system:display` / `system:power` / `system:apps` / `system:radio`），写操作仅主宿主可调且默认关闭、需用户在插件详情显式授权，不可被第三方 `replaces`，详见下表补充 |
| `timers/v1` | `timersV1` | `timer` | `list()`、`start({ kind, durationMs?, hidden? })`、`pause({ id })`、`resume({ id })`、`extend({ id, byMs? })`、`remove({ id })`、`dismissRinging()`、`adopt({ timers })` | `changed`、`due` | 倒计时、番茄钟与秒表的增删改查及到点事件。插件建的计时带 `owner`（宿主按调用方填，传了也不认；用户建的没有），不隐藏的在计时器页标出插件名；`hidden: true` 的不进计时器页和收起条，到点不响铃、不弹提醒，只发 `due`。插件只能 `pause`、`resume`、`extend`、`remove` 自己建的计时（`owner` 是它），别人的当作不存在：前三个报 `not-found`，`remove` 返回 `{ removed: false }`；插件调 `dismissRinging()` 只删它自己在响的计时（含隐藏的），用户关提醒时删在响且不隐藏的。`list()` 和事件照旧给全部计时；`adopt` 只加进新 id，已有的计时原样不动 |
| `todos/v1` | `todosV1` | `todos` | `list({ date? })`、`days({ from, to })`、`add({ title, date?, project?, note? })`、`update({ id, title?, completed?, addFocusMinutes? })`、`remove({ id })`、`note({ date? })`、`setNote({ note } \| { append })` | `changed` | 今日待办、未来排期、历史归档与每日笔记读写 |
| `translator/v1` | `translatorV1` | `ai-services` | `translate(params)`、`rewrite(params)`（流式 `progress`）、`engines()` | `changed` | 文本翻译、流式 AI 改写、查询已配置引擎列表（不含密钥与自定义地址）；关闭快捷翻译不影响 `translator/v1`；第三方声明 `replaces: ["translator/v1"]` 时 `ai-services` 仅让出此服务，`ai/v1` 照常提供 |

插件自己的少量数据想跟着用户换电脑，用 `ctx.storage`（浮屿 0.3.17-beta.6 起，只在宿主代码里）：一个只属于这个插件的键值表，随「设置」类别跨设备同步，也进设置备份。键是 1–128 个字符，值是 JSON，一个插件最多 32 KB，超了 `set` 报 `too-large`；`get` / `keys` / `all` 同步读，`set` / `delete` / `clear` 返回 Promise；`onChange` 收到 `{ values, origin }`，`origin` 是 `"sync"` 时是别的设备同步来的。两台设备都改了同一个插件的存储时，按插件整份取本机后写的那份，不逐键合并。密钥别放这里，用 `secrets/v1`：插件密钥默认不同步，用户在同步设置里打开「插件密钥」并开了端到端加密后，才用同步加密口令加密后同步。`ctx.dataDir` 下插件自己写的文件不同步。老版本浮屿没有 `ctx.storage`，用前判断 `typeof ctx.storage?.get === "function"`。

```js
export function apply(ctx) {
  const pinned = ctx.storage.get("pinned") ?? [];
  ctx.storage.onChange(({ values, origin }) => {
    if (origin === "sync") render(values.pinned ?? []);
  });
  ctx.commands.register("pin", async ({ city }) => ctx.storage.set("pinned", [...pinned, city]));
}
```

声明了 `fuyu.idleUnload` 的按需插件，如需在空闲休眠前后保留少量会话态（如上次查询词或最近一次问答），可用 `ctx.lifecycle`（只在宿主代码里，主宿主与受限宿主均可用）：`onSuspend(({ reason, idleMinutes, at }) => snapshot)` 在空闲卸载前触发，限时 2000 ms，返回值须可 JSON 序列化且 UTF-8 不超过 64 KB（返回 `undefined` 跳过；超时、抛错或超限均只记警告并按原逻辑继续卸载）；下次唤醒时在 `apply(ctx)` 里通过 `onResume((state, { suspendedAt, resumedAt, reason }) => ...)` 一次性恢复（异步回调在激活完成前等待，同样受 2000 ms 限时保护）。快照仅存于宿主内存，禁用插件或宿主重启即失效；持久化数据仍应写入 `ctx.storage` 或 `ctx.dataDir`。浮屿 0.3.18-beta.1 起才有 `ctx.lifecycle`：更老的浮屿上读它就抛错（`cannot get property "lifecycle" without inject`），`?.` 和 `typeof` 都挡不住，所以用了它就把 `engines.fuyu` 写成 `>=0.3.18-beta.1`，`fuyu-plugin check` 会核对。

```js
export function apply(ctx) {
  let lastQuery = "";
  ctx.lifecycle.onResume((saved) => {
    if (typeof saved?.lastQuery === "string") lastQuery = saved.lastQuery;
  });
  ctx.lifecycle.onSuspend(() => (lastQuery ? { lastQuery } : undefined));
}
```

数据目录里的 `config.json` 会跟着用户走：从市场装的插件，这个文件的内容进用户的设置备份和跨设备同步，换电脑后在插件页一键装回时带过去。所以设置放 `config.json`（用 `fuyu.config` 表单，或自己读写这个文件都行），别的数据放别的文件。三条要知道的：字段名含 `password`、`passwd`、`token`、`secret`、`authcode`、`apikey`、`credential` 的不带，密钥请起这样的名字；整份超过 16 KB 就不带；用户选了「用那边的设置」时，声明了 `fuyu.config` 的插件按字段收到 `ctx.config.onChange`，没声明的会在文件写好后被重启一次，所以启动时要重新读这个文件。

`market/v1` 补充（类型以 `packages/plugin-services/src/services/market.d.mts` 为准）：

- `catalog()` / `refresh()` 返回的每个插件带 `keywords`（清单顶层的搜索别名，没有时不带）、`icon` 和 `screenshots`（都是 GitHub 上的地址，`screenshots` 每项 `{ url, caption? }`）、`firstPublishedAt`。快照另有 `lastSource`（上一次下载走的哪个源，`{ name, at }`）和 `autoUpdated`（最近一次自动更新了哪些插件，`{ at, plugins: [{ name, displayName?, from, to }] }`，没有或已经知道了时是 `null`）。
- `details({ name, locale? })`：详情页的资料，含 README 和更新记录的正文（`readme`、`changelog`，取不到是 `null`）、截图、命令、用到的插槽和能力、版本列表。装了的插件读本机文件，但本机版本比市场上的旧时先从 GitHub 取新版的（更新时看得到新版写了什么），取不到再用本机的；没装的从 GitHub 取，索引里带文档哈希的版本可以走下载镜像并校验，不带的只从 GitHub 直连（见 [市场](../architecture/plugins/v3-market.md) 的「详情页的文档」）。
- `media({ url })`：把图标或截图的地址换成 `data:` 地址（`{ url, data }`，取不到时 `data` 是 `null`），窗口不直接连 GitHub。只认索引里登记了 SHA-256 的图（`catalog()` 给出的图标和截图都是），取回来校验哈希后缓存在数据目录的 `media/`；别的地址 `data` 是 `null`。
- `installProgress`：`installMarket`、`installBundle` 装一个市场插件时的进度，只发给设置窗口用。`name` 是要装的插件，`plugin`、`version` 是这一步在装的包（先装依赖，`step` / `steps` 从 1 数），`phase` 依次是 `download`（`received` / `total` 是字节数，`total` 取索引里的大小，不知道时是 `null`）、`install`（校验并解包）、`start`（装好了，等插件重新加载）。下载中大约每 100 毫秒发一次。
- `dismissAutoUpdated({ at })`：用户看过「已自动更新」的提示后调，`at` 是快照里 `autoUpdated.at`；之后快照的 `autoUpdated` 回到 `null`，直到下一次自动更新。
- `setBeta({ name, enabled })`（只应答设置窗口）：按插件订阅测试版。快照里每个插件有 `beta: { subscribed, available }`，`available` 是比当前正式版更新、本机装得上的最新测试版（预发布版本号，如 `1.3.0-beta.1`），没有时是 `null`；订阅后这个插件的安装、更新和自动更新都把预发布版本算进候选。订阅记在 `market-state.json` 的 `beta`。
- `errorReports()`、`setErrorReports({ enabled?, endpoint? })`、`exportErrorReports()`、`clearErrorReports()`（只应答设置窗口）：用户同意后收集第三方插件出错的记录，见[契约](../architecture/contracts.md)「插件错误反馈」。
- 团队源（E119.24.4，规则见[团队源](team-source.md)）：`installMarket({ name, version?, source? })` 多一个 `source`（团队源 id，或 `"official"`），同名插件由几个团队源提供时必须指定，不指定回 `source-conflict`。快照多 `sources`（`[{ id, name, official, status: "ok" | "error" | "pending", error, serial, updatedAt, pluginCount, ignored }]`，官方市场在第一个；`ignored` 是被忽略的条目，`reason` 为 `official-name` 或 `conflict`），团队源的插件多 `origin: { id, name }`（官方插件没有），装在本机的多 `origin: { id, name, state: "ok" | "error" | "removed" }`；插件装自别的来源时多 `sourceMismatch: { pinned }`，这时 `install`、`manual`、`autoUpdate` 都是 `null`。团队源插件的 `confirmation.unreviewed` 恒为 `true`，并带 `origin`。没经过审核的插件（团队源的、从文件装的）装过并被用户信任时，`confirmation.alreadyTrusted` 是 `true`：装这一版会保留信任，不受限运行。`inspectSource({ name, indexUrl, indexPublicKey, revokedUrl?, revocationPublicKey? })` 只检查、不联网，回 `{ id, name, indexUrl, revokedUrl, index, revocation }`（`index.fingerprint` 是要给用户核对的指纹）；`addSource({ …同上, confirmKeyId })` 的 `confirmKeyId` 必须等于那把索引公钥的 `keyId`（用户核对指纹之后才有），回 `{ id, loaded }`；`removeSource({ id })` 回 `{ id, removed: true, installed }`（`installed` 是仍装着、钉在它上面的插件名）；`refreshSource({ id })` 回 `{ id, ok, error }`。这四个只应答设置窗口。错误码：`source-insecure`（不是 https）、`source-untrusted`（公钥已属于官方或别的源，或源没加载）、`source-duplicate`、`source-unconfirmed`、`source-official-name`、`source-conflict`，验签和格式沿用 `bad-signature`、`bad-trust`、`invalid`。
- 动作（E84.6）：快照多 `actions`（市场上的动作，每项带 `installed: "market" | "other" | null`、`candidate`、`blocked`、`revoked`）和 `actionsAvailable`（`actions` 插件关着时是 `false`）。`actionDetails({ id, version? })` 下载并校验那个版本的文件，返回 `doc`、`summary`（它会做什么）和 `versions`；`installAction`、`uninstallAction` 只应答设置窗口，文件经 `actions/v1` 保存。自动更新过的动作和插件一起记进 `autoUpdated`。格式见[市场](../architecture/plugins/v3-market.md#动作actions)。

**`system-context/v1`**（2026-12-03 起，E88.3.6；2026-12-04 转正，不用再写进 `fuyu.experimental`，写了的 `fuyu-plugin check` 提示 `not-experimental`，市场照收）：方法 `snapshot()` 返回 `{ app, idle, locked, power, network, displays }`；事件 `app`（前台应用切换：`{ name, id }`，`id` 是程序文件名，Mac 上是 `Safari.app` 这样的应用包名，Windows 上是 `chrome.exe` 这样的程序名；不给窗口标题）、`idle`（`{ idle, seconds }`，没有输入满 60 秒算空闲，开始、结束各发一次）、`lock`（`{ locked }`）、`sleep`（`{ asleep, since }`，现在只在醒来后发一次 `asleep: false`；`since` 是睡前最后一次看到电脑醒着的时刻，毫秒时间戳，误差在 2 秒内，不知道时是 `null`）、`power`（`{ onBattery, percent, saver }`，`saver` 现在总是 `null`）、`network`（`{ online, kind, metered }`，`kind` 是 `wifi`、`ethernet`、`cellular`、`other`）、`displays`（`{ count, primary }`）。读不到的字段是 `null`。只有在有人订阅时浮屿才开始监听对应的事。类型见 `packages/plugin-services/src/services/systemContext.d.mts`。

`media/v1` 的 `changed`：载荷和 `nowPlaying()` 的返回值同一个形状（带 `playing`）。系统媒体会话换歌、暂停或继续、换了播放器时发；短时间里连续来的几次变化合并成一次（约 150 ms），曲目、播放状态、播放器和可用的控制都没变时不发，所以只跳了进度不会收到。要显示进度的插件用载荷里的 `positionMs` 和 `updatedAt` 自己往前推，跳转后再 `nowPlaying()` 一次。

`agents/v1` 的 `changed`：载荷 `{ count, running?, waiting?, failed? }`，窗口与插件宿主两侧均实时推送（宿主侧仅在有插件订阅时开启按需监听）。AI 代理会话开始运行、等待确认、完成、失败、退出，外部上报的状态变化或外部 `agentSources` 增删时触发，短时间内的连续变化合并成一次（约 150 ms），仅时间戳变化时不重复发送；需要各代理详情（如 `provider`、`title`、`phase`、`light`）时再调一次 `sessions()`。插件宿主里的 `sessions()` 列的时间范围跟岛上 Agent 列表的设置一致（默认 24 小时），`others` 和岛上一样只含外部上报的状态。

**`agents.control/v1`**（`0.3.17-beta.2` 起，由内置 `agents` 提供，不允许第三方 `replaces`；E113.19.18 起受限宿主完全禁用，手动安装且没被信任的插件调用和订阅 `changed` 都回 `forbidden`）：
- **三层控制路由与能力探测**：`capabilities({ provider, sessionId })` 如实返回 `{ controlTier: "L1" | "L2" | "L3", canReadHistory, canApprove, canSendPrompt, canSwitchEffort, effortOptions?, permissionModes?, canInterrupt?, needsUnlock, channel?, adapterId?, bringsToFront? }`；`bringsToFront: true` 表示这个 L2 适配器发消息时会把桌面 App 拉到前台（例如内置的 Claude 桌面版适配器 `fuyu.claude-desktop`，只在 macOS 上），调用方要传 `allowForegroundFallback: true` 才会真的发；`sendPrompt` 和 `interrupt`（各层都一样）只有手机远控和拿到「能控制电脑」授权（声明 `computer:control`）的插件宿主部分能用，别的调用方在 `capabilities` 里看到的是 L3、不能发，`sendPrompt` 回 `DESKTOP_CONTROL_NOT_GRANTED`，`interrupt` 回 `stopped: false` 和同一个码；`permissionModes` 只在 `claude-cli` 通道给（`default` / `acceptEdits` / `plan`，不提供跳过权限），`sendPrompt` 的 `permissionMode` 只接受这三个；`interrupt` 停下正在跑的这一轮（结束手机经 CLI 通道起的子进程，或给 tmux / WezTerm 窗格发 Esc），返回 `{ stopped, mode?, errorCode?, message? }`；`sendPrompt` 优先走 L1 静默通道（`tmux`、`wezterm`、VS Code 扩展回环桥接、以及非运行中本地会话的 `claude-cli` / `codex-cli` 协议恢复，不抢焦点、锁屏可用），无 L1 或显式允许 `allowForegroundFallback: true` 时路由至按 `priority` 排序的 L2 适配器，仍无匹配时返回 `NO_CONTROL_CHANNEL`。审批统一复用 `approvals/v1`。
- **可热更新 L2 适配器接缝**：宿主插件通过 `agents.controls` 扩展接缝（`ctx.agentControls.register(spec)` / `registerAdapter(spec)`）注册 `{ id?, provider, priority?, match?, sendPrompt, switchEffort?, effortOptions?, needsUnlock? }`，插件卸载或热重载时自动撤除并触发 `changed` 事件；登记它的插件也要声明 `computer:control` 并拿到授权，适配器才参与匹配。类型见 `packages/plugin-services/src/services/agentsControl.d.mts`。

**`agents.transcript/v1`**（`0.3.17-beta.2` 起，由内置 `agents` 提供，不允许第三方 `replaces`；E113.19.17 起受限宿主完全禁用，手动安装且没被信任的插件调用和订阅事件都回 `forbidden`）：
- **要用户授权**（E113.19.34 起）：第三方插件在 `fuyu.permissions` 声明 `"agents:transcript"`，用户在插件详情打开「读取 AI 会话内容」后，`tail`、`toolOutput`、`subscribe` 才放行；没声明回 `permission-undeclared`，声明了没打开回 `forbidden`，`fuyu-plugin check` 也会报 `agents-transcript-permission`。浮屿自己的窗口、内置插件和从市场或开发目录装的手机远控 `@fuyu/mobile-bridge` 不用授权。`appended` / `stream` 只发给调过 `subscribe` 订阅了该会话、且仍有授权的插件，光 `on("appended")` 收不到别人订阅的会话；撤销授权后下一条事件起不再发，订阅也随之清掉。
- **统一 Session IR 与按优先级覆盖**：原生支持 Claude（CLI 与 Desktop，`claudeCode`）、Antigravity（`antigravity`）、Codex（`codex`）、DeepSeek（`dsh`）、WorkBuddy（`workbuddy`）与 Cursor（`cursor`）的本地会话转录增量读取，统一规整为 `{ id, seq, role, blocks, model?, effort?, timestamp }`；其余暂未接入转录文件格式的代理或尚无本地转录文件的会话优雅降级返回 `mode: "summary"`（基于既有会话摘要）或 `mode: "unavailable"`。
- **游标分页、按需监听与脱敏截断**：`tail({ provider, sessionId, limit?, cursor? })` 支持尾部窗口与 `cursor` 增量读取（`limit` 默认 50、上限 200）；`subscribe` / `unsubscribe` 配合 `appended` 事件按需推送新增消息，无活跃订阅时 Rust 侧零后台轮询线程，订阅方宿主断开或插件停用时自动回收；单条 `toolResult.output` 按 UTF-8 字符边界截断在 8 KB 内并标记 `truncated: true`，所有文本块均经过密钥/令牌/环境变量脱敏。`tail` 的 `before`（只含数字的字符串，和 `cursor` 二选一）取 `seq` 比它小的最后 `limit` 条，用来往前翻历史；`seq` 是消息在整份记录里的序号，翻页和文件变长都不变，超过 1 MB 的记录按块建行数索引、只读用到的块。`stream` 事件（手机经 `claude-cli` 发消息时才有）把正在写的回复按 `{ provider, sessionId, streamId, phase: "delta" | "done" | "abort", seq, messageId?, text?, thinking?, mode?: "append" | "replace" }` 推给订阅了该会话的订阅方，每 100 ms 最多一次、累计原文脱敏后才发，前文被打码时 `mode` 为 `replace`。类型见 `packages/plugin-services/src/services/agentsTranscript.d.mts`。
- **结构化工具调用与取完整输出**（2026-12-11 起）：会话记录里有的才给，都是可选字段。`toolUse.edit`（`{ path, oldText?, newText?, patch? }`，改前改后各最多 2 KB）：Claude 的 `Edit` / `MultiEdit` / `Write`、Codex 的 `apply_patch`；`toolResult` 的 `exitCode`、`durationMs`、`added`、`removed`：Claude 取自记录里的 `toolUseResult`（命令成功记 0、失败读输出首行的 `Exit code N`；加减行数来自 `structuredPatch`；耗时是调用和结果两条记录的时间差），Codex 取自 `exec_command_end` 和命令、改文件事件，同一时间只有一个调用在跑时才对得上号，对不上就不给。`toolOutput({ provider, sessionId, callId, maxBytes? })` 只读取回一个工具结果的完整输出（脱敏后按 `maxBytes` 截断，默认 64 KB、上限 1 MB），返回 `{ provider, sessionId, callId, found, output, totalBytes, truncated }`；目前支持 Claude 和 Codex，其他代理回 `found: false`。

**`approvals/v1`**（`0.3.17-beta.1` 起，由内置 `agents` 提供，不允许第三方 `replaces`，受限宿主完全禁用）：
- **权限声明与三档授权**：调用 `list()` 或订阅 `arrived` / `closed` 必须在清单 `fuyu.permissions` 声明 `"approvals:read"`（未声明返回 `permission-undeclared`）；调用 `decide({ id, decision, message?, sessionAllowId? })` 必须同时声明 `"approvals:decide"`，且仅限宿主代码调用（窗口代码直接调返回 `forbidden`，应经 `ctx.clients.call` 委托自己的宿主）。`decide` 安装与更新后默认关闭，需用户在「插件详情 › 概览」显式授权，分为「只允许拒绝（`deny-only`，弹窗默认选中）」、「允许和拒绝（`allow-and-deny`，仅单次允许与拒绝）」和「允许按会话放行和拒绝（`allow-session-and-deny`，0.3.18-beta.1 起，额外允许对带 `sessionAllow` 的待审项传 `"allowSession"`）」三档，已获前两档授权的插件不会自动升级；2026-12-17 起用户定：手机远控（`@fuyu/mobile-bridge`，来源是市场、开发或内置）装完后的「允许」框列五项（审批最高档 `allow-session-and-deny`、桌面操控、不休眠、音量和声音输出、屏幕亮度），默认都勾选、可逐项取消，用户点「允许选中的 N 项」才授予；没点就仍是未授权，已有的授权不升级，设置页的批量「一键允许全部」不带审批，其他插件不变。未授权返回 `permission-denied`，档位不足（如持 `deny-only` 调 `"allow"`，或持 `allow-and-deny` 调 `"allowSession"`）返回 `not-permitted` 并记入审计；可调用 `permission()` 查询 `{ readDeclared, decideDeclared, decideGrant }`。插件卸载时自动清除授权。
- **限速、裁决校验与回执归属**：同一插件 10 秒滑动窗口内最多调用 5 次 `decide`，超限返回 `rate-limited` 并写入审计；`decision` 接受 `"allow"`、`"deny"`、`"allowSession"` 或 `"answer"`（0.3.18-beta.1 起：传 `"allowSession"` 时须同时传非空的 `sessionAllowId`，与队头待审项的 `sessionAllow.id` 对不上或该项无 `sessionAllow` 时返回 `scope-mismatch` 拒绝；传 `"answer"` 时须传覆盖每题的 `answers: Record<string, string>`，要求 `"allow-and-deny"` 或 `"allow-session-and-deny"` 档位，仅接受带 `questions` 的已归一提问），`message` 最长 500 字符且滤除控制字符；仅 `canDecide === true`（`kind === "permission"` 且 `agent !== "cursor"`，或带已归一 `questions` 的 `kind === "question"`）的队头待审项可裁决，重复裁决返回 `already-decided`。待审项可选字段 `sessionAllow`（`{ id, kind, summary: { "zh-CN", en }, rule? }`）只对 Claude Code、Qoder CLI 在名单内的请求由电脑给出，`questions` 只对 Claude Code、OpenCode、MiMo、ZCode 的已归一提问给出（细则见 [mobile-agent-protocol.md](../architecture/plugins/mobile-agent-protocol.md)）。插件裁决权限请求后，岛上会展示 4 秒回执卡片（若用户正查看原卡则直接覆盖原卡），标明插件名、命令预览并提供一键「撤销授权」。
- **替没有审批钩子的代理提交审批**（`submit`，`0.3.17-beta.4` 起，B117 / issue #1880）：`submit({ agent, sessionId, cwd?, toolName, toolInput })` 把一条命令以该代理的名义放进岛上的原生审批队列，等用户在岛上处理后返回 `{ id, decision: "allow" | "deny" | "ask", reason, message? }`；交回、超时（2 分钟）、浮屿退出都返回 `"ask"`，插件应据此让代理按它自己的设置处理（fail-open）。须在清单声明 `"approvals:submit"`（同时含 `"approvals:read"`），只限宿主代码调用；`agent` 只接受没有原生审批钩子的代理，目前只有 `"antigravity"`，其他返回 `unsupported-agent`；同一插件同时在审最多 4 条、10 秒内最多提交 10 次，超出返回 `rate-limited`；`sessionId`、`toolName`、`cwd` 最长 256 字符，`toolInput` 最大 16 KB。岛上卡片在标题前写「经插件『<插件名>』」，快捷键、「等你」状态和手机远控照常可用；其他声明了 `approvals:decide` 并获授权的插件也能裁决这类卡片。官方插件 `@fuyu/antigravity-approval` 是这个接口的实验用法。
- **岛关着时说明有没有人能处理**（`attend`，`0.3.18-beta.1` 起）：用户关掉岛窗口后，审批与提问只在有人能处理时才继续等，否则立刻交回终端。能代用户审批的插件在「现在有人能处理」时调 `attend({ attending: true })`（例如配对的手机连上了），没人了马上调 `attend({ attending: false })`；插件停掉自动当作 `false`。须声明 `"approvals:decide"`，只限宿主代码；用户给的授权是 `allow-and-deny` 或 `allow-session-and-deny` 才算数。更老的浮屿没有这个方法，调用会报 `no-method`，接住即可。岛开着时调不调都一样。
- **按订阅推送与 `whenInFront`**：仅在至少有一个合法订阅者监听 `arrived` / `closed` 时开启 Rust 侧推送；当用户关闭「终端在前台时也在岛上弹出（`whenInFront === false`）」且对应终端在前台时，保持既有行为立即交回终端（插件收到 `closed({ reason: "handedBack" })`）。类型见 `packages/plugin-services/src/services/approvals.d.mts`。

**`system-control/v1`**（`0.3.17-beta.1` 起，E125.8 起上移至宿主内核常驻 `plugin-kernel` 提供，关掉内置「设备提示」不影响本服务，不允许第三方 `replaces`）：
- **分级权限声明与默认拒绝**：只读方法与 `changed` 事件必须在 `fuyu.permissions` 声明 `"system:read"`（受限宿主声明后也可只读）；写操作按域细分为 `"system:audio"`（`setVolume`、`setMuted`、`setAudioOutput`）、`"system:display"`（`setBrightness`）、`"system:power"`（`setKeepAwake`、`power`）、`"system:apps"`（`launchApp`、`trimMemoryApps`）和 `"system:radio"`（`setRadio`，0.3.17-beta.6 起），清单声明任何写权限时须同时声明 `"system:read"`。写操作仅限主宿主中的插件宿主代码调用（窗口与桌面小组件代码直接调回 `forbidden`，须经 `ctx.host.call` 委托自己的宿主；受限宿主一律回 `forbidden`），且安装与更新后默认关闭，需用户在「插件详情 › 概览」显式授权并可按域随时撤销。
- **限速、托管回收与审计**：`setVolume` / `setBrightness` 10 秒最多 40 次；离散控制 10 秒最多 5 次；`trimMemoryApps` 额外 30 秒冷却；`setKeepAwake` 按 `pluginId` 独立托管防休眠持有者，插件停用、权限撤销、卸载或宿主断开时自动释放；所有写操作尝试写入 Rust 审计记录（最近 50 条，插件详情可见），卸载自动清权。类型见 `packages/plugin-services/src/services/systemControl.d.mts`。
- **电源、无线和显示器**（0.3.17-beta.6 起，E119.22）：`power({ action })` 的 `action` 是 `lock`（锁屏）、`sleep`（睡眠，回答先发出去再睡）或 `displayOff`（关掉屏幕），不提供关机和重启。`radios()` 回 `{ bluetooth, wifi }`，没有这块无线或读不到时是 `null`（Mac 上浮屿没拿到蓝牙权限时蓝牙是 `null`）；`setRadio({ bluetooth?, wifi? })` 至少给一个，回改完后的状态，Windows 上要在「设置 › 隐私和安全性 › 无线电收发器」允许应用控制。`displays()` 回每块屏的 `{ id, name, primary, bounds, workArea, scaleFactor }`，矩形是系统桌面上的物理像素，`id` 只在这次接法里稳定，换了显示器会变；单屏或所有屏幕缩放相同时，矩形除以 `scaleFactor` 就是逻辑像素，但在 Windows 多屏混合缩放下不能把副屏原点直接按 `bounds.x / scaleFactor` 当成 `ctx.windows` 的逻辑坐标（参见下方「十一、独立窗口（`ctx.windows`）」），跨屏摆放插件窗口请优先使用 `displayId` / `anchor`。`power` 走离散限速，`setRadio` 超时 20 秒。
- **桌面层独立窗口**：`ctx.windows.create` / `update` 支持可选 `layer?: "normal" | "desktop"`（默认 `"normal"`，与 `alwaysOnTop: true` 互斥）。普通层级（`"normal"`）窗口在 Windows 上按 `Win+D` / `Win+M` 会随普通应用一起被系统收起，这是系统行为；需要常驻桌面时请用 `layer: "desktop"`，浮屿会将其置于壁纸之上、普通窗口之下，在 Windows 上纳入桌面层巡检与宿主迁移重挂，并统一受「桌面组件」总开关（关闭时隐藏、打开后恢复）与 `plugin-windows/v1` 的 `hideAll` 护栏管控。

**`input/v1`**（0.3.17-beta.6 起，E119.22，E125.8 起由宿主内核常驻 `plugin-kernel` 提供，不允许第三方 `replaces`）：
- `typeText({ text })` 一次最多 2000 个字，换行按回车；`keyTap({ key, modifiers? })` 的 `key` 是字母、数字、`enter`、`tab`、`space`、`escape`、`backspace`、`delete`、方向键（`up` / `down` / `left` / `right`）、`home`、`end`、`pageUp`、`pageDown` 和 `f1`–`f12`，`modifiers` 是 `ctrl`、`shift`、`alt`、`meta`（Mac 的 Command、Windows 键）。都打到最前面的应用里，成功回 `{ ok: true }`。
- 被拦下时回 `{ ok: false, errorCode }`，代码和 `computer-control/v1` 的 `act` 一样：`NO_PERMISSION`（没授权、手动安装，或桌面操控「停止」后的 30 秒）、`SCREEN_LOCKED`、`RESTRICTED_APP`（密码管理器、钥匙串、系统授权框、浮屿自己在前面）、`RATE_LIMITED`、`WINDOW_GONE`（前面没有窗口）。参数不对回 `invalid-params`，没声明回 `permission-undeclared`，窗口或受限宿主调用回 `forbidden`。Mac 上浮屿要有「辅助功能」权限。
- 每次调用按「谁、做了什么、打给哪个应用、结果」记进插件详情的访问记录，打的内容不记。审核时判黄，插件说明里写清为什么要模拟按键。

**`mcp.client/v1`**（0.3.18-beta.1 起，E119.26，由内置 `ai-services` 提供，不允许第三方 `replaces`）：
- **用户先配、再逐个授权**：服务器在「设置 › AI 服务 › MCP 服务器」里加，或点「从 Claude Code / Codex / Cursor 导入」读这几家的配置（点了才读，导入的一律先关着）。插件在 `fuyu.permissions` 声明 `"mcp:client"`、在 `fuyu.inject` 要 `mcp.client/v1`；装好后看不到任何服务器，要用户在插件详情里按服务器逐个打开。手动安装或没信任的插件（受限宿主）一律回 `forbidden`；没声明回 `permission-undeclared`。审核时判黄，插件说明里写清会调哪些工具、做什么。
- **`servers({ tools? })`** 回 `{ servers: [{ id, name, transport, tools, error? }] }`，只含已授权且在设置里开着的服务器；`tools` 是服务器 `tools/list` 的结果（`name`、`title?`、`description?`、`inputSchema`）。连不上的服务器 `tools` 为空、带 `error: { code, message }`，不影响别的；传 `tools: false` 只列服务器、不连接。
- **`call({ server, tool, arguments? })`** 回服务器 `tools/call` 的结果 `{ content, structuredContent?, isError? }`，工具自己报错时 `isError: true`、不抛异常。窗口里调用时传 `onProgress`，能逐条收到服务器的 `notifications/progress`（`{ progress, total?, message? }`）。调用最长 5 分钟；连不上回 `connect-failed`，协议错误回 `mcp-error`，超时回 `timeout`，没授权的服务器回 `not-granted`。
- 连接按需起、空闲 5 分钟关；用户改了服务器或授权时关掉全部连接并发 `changed`，插件重新 `servers()`。stdio 服务器由浮屿按用户配的命令拉起（Mac 上带登录 shell 的 PATH，Windows 上 `npx` 这类 `.cmd` 经 `cmd.exe` 运行）；HTTP 只发到用户存的地址，不跟重定向，只支持 Streamable HTTP（旧的 SSE 传输不支持）。环境变量和请求头里标成密钥的值只存在系统凭据管理器，插件拿不到。
- 每次调用按「谁、哪个服务器、哪个工具、结果」记进插件详情的「可调用的 MCP 服务器」下的最近调用，参数不记。类型见 `packages/plugin-services/src/services/mcpClient.d.mts`。

**实验接口：`selection/v1`、`windows.manage/v1`、`notifications/v1`、`ctx.uri`**（E119，`0.3.17-beta.6` 起定义，宿主实现分别在 E119.10、E119.11、E119.12 做；要在 `fuyu.experimental` 里写上名字才能用，市场不收，官方插件用上、两台机器验过后转正）：
- **共同规则**：照 `system-control/v1` 的做法，在 `fuyu.inject` 里要服务、在 `fuyu.permissions` 声明权限，只限主宿主里的宿主代码调用（窗口代码经 `ctx.clients.handle` 委托自己的宿主），第三方不能 `replaces`。每个服务都有 `permissions()` 返回 `{ declared, granted, osReady }`，`osReady` 是系统那边的授权（Mac 的辅助功能、通知）是否到位。没授权回 `permission-denied`，没声明回 `permission-undeclared`，系统不支持回 `unsupported`。调用记进插件详情的访问记录。
- **`selection/v1`**（权限 `"selection:read"`，默认关，用户在插件详情打开）：`get({ fallback? })` 读前台应用里选中的文字，返回 `{ text, truncated, source, app, at }`。先用系统的无障碍接口（Windows 的 UI Automation、Mac 的 AX，`source: "accessibility"`）；取不到且 `fallback` 不是 `false` 时模拟一次复制再读剪贴板（`source: "clipboard"`），读完把剪贴板还原。没选中东西时 `text` 是 `null`。超过 100000 个字符的截断并标 `truncated`。5 秒超时。宿主实现在 E119.10：每插件 10 秒最多 10 次（超出回 `rate-limited`），前台是密码管理器、系统授权窗或焦点在密码框时不读，返回 `text: null`；Mac 没开辅助功能时 `get` 回 `not-ready`。官方插件「选中文字问 AI」（`plugins/v3/official/selection-ask/`）是它的示例。
- **`windows.manage/v1`**（读 `"windows:read"`、写 `"windows:write"`，写要同时声明读；两档都默认关，分开授权）：`list({ includeMinimized? })` 返回别的应用的顶层窗口 `{ id, title, app, pid, rect, display, focused, minimized, maximized }` 和显示器 `{ id, rect, workArea, scale, primary }`；坐标是逻辑像素、以主显示器左上角为原点，`id` 在窗口关掉之前不变。写方法 `focus({ id })`、`move({ id, x, y })`、`resize({ id, width, height })`、`minimize({ id })`、`snap({ id, layout, display? })` 都返回改完的窗口；`layout` 是 `SNAP_LAYOUTS` 之一（左右上下半屏、四角、`maximize`、`center`），`display` 写 `"current"`（默认）、`"next"`、`"previous"` 或显示器 `id`，按目标显示器的工作区摆。浮屿自己的窗口和系统窗口不在列表里，也不能被移动。
- **`notifications/v1`**（权限 `"notifications:show"`，声明后默认开，用户能在插件详情关掉）：`show({ id?, title, body?, actions?, silent? })` 发一条系统通知，最多 3 个按钮（`{ id, title }`），返回 `{ id, shown }`；同一 `id` 再发就替换上一条。用户点通知或按钮时发 `action` 事件 `{ id, action, at }`，点通知本身时 `action` 是 `null`。`close({ id })` 收回。勿扰模式下系统不显示也算 `shown: true`；用户关了这个插件的通知时 `shown: false`，不报错。
- **`ctx.uri`**（`ctx` 成员 `uri`，在 `inject` 里要它）：`fuyu://plugin/<作用域>/<名字>/<路径>?<参数>` 交给这个插件，`ctx.uri.onOpen((event) => ...)` 收到 `{ path, query, url }`。插件没装或停用时浮屿拒绝，不会因为一条链接把它打开；休眠的插件只有写了对应 `uri:` 激活条件才会被叫起来；外面第一次打开某个插件的链接要用户确认；整条链接最长 2048 个字符。插件跑在工作线程或独立进程里时，0.4.2-beta.1 起才收得到。`path`、`query` 是谁都能构造的输入，按不可信数据处理。
- **`fuyu.desktop-widgets/v1`**（导出常量 `fuyuDesktopWidgetsV1`，`0.3.18-beta.3` 起，由内置 `desktop-widgets` 提供，禁止第三方 `replaces`，须在 `fuyu.experimental` 与 `fuyu.inject` 声明 `"fuyu.desktop-widgets/v1"`，设计见 [desktop-widgets-service.md](../architecture/plugins/desktop-widgets-service.md)）：方法 `status()` 返回 `{ supported, enabled, visible, locked, displays? }`（仅在清单声明 `"system:read"` 时返回 `displays`，其显示器 `id` 与 `system-control/v1` 的 `displays()` 一致，无窗口或岛关闭时照常应答）、`list()` 返回 `{ instances }`、`add({ widgetId, size?, display?, anchor?, position?, dimensions?, config?, chrome? })` 返回 `{ placed: true, instanceId, instance }` 或 `{ placed: false, reason: "limit" | "no-space" | "denied" | "not-foreground" | "unknown-widget" }`、`update({ instanceId, bounds?, display?, config?, hidden? })` 返回 `{ updated, reason?, instance? }`（`reason` 为 `"locked" | "not-found" | "no-space"`；用户锁定桌面布局时拒绝改 `bounds` 与 `display` 并返回 `reason: "locked"`，`config` 与 `hidden` 仍可更新）、`remove({ instanceId })` 返回 `{ removed }`；事件 `instanceAdded`（`{ instanceId, widgetId, ownerPlugin, instance }`）、`instanceRemoved`（`{ instanceId, widgetId, ownerPlugin }`）、`instanceChanged`（`{ instanceId, instance, change: "bounds" | "display" | "config" | "visibility" }`）。调用方未声明 `"system:read"` 时，`list()`、`add()` / `update()` 返回值及 `instanceAdded` / `instanceChanged` 事件中的 `instance.display` 为同一显示器稳定的不透明 ID（不可反推分辨率和坐标，可原样传回 `add` / `update` 的 `display`）。默认无需额外权限即可查询、增删改和接收调用方自身实例的事件；声明 `"desktop:layout"`（审核标黄，受限宿主不生效）后可查看与调整全局桌面组件实例。`add()` 服务端仅按清单 `fuyu.desktopWidgets.widgets` 声明与画布/岛运行时槽位注册表登记校验 `widgetId` 属于调用方自身（第三方插件应在清单 `fuyu.desktopWidgets.widgets` 中声明自己的组件 `id`，否则要等画布或岛加载并登记了槽位后才能 `add()`；禁止内置 ID），不强制打开桌面组件总开关（保留用户当前 `enabled`），单卡 `config` 上限 16 KiB、单插件 `config` 总预算 32 KiB、整份布局上限 256 KiB（超限抛 `too-large`），单插件上限 8 个（超出回 `reason: "limit"`），无空位时绝不挤压已有卡片（回 `reason: "no-space"`）；首次投放需用户一次性同意（非阻塞异步确认框挂在前台聚焦的主/设置父窗口、注明第三方插件及包名 ID、清洗截断显示名，全应用最多单框，同一插件并发调用立即报 `pending-confirmation`；应用不在前台时回 `reason: "not-foreground"` 且不计冷却；用户拒绝或设置页撤权落盘并有 5 分钟冷却，设置页显式授予解除冷却；存 `<fuyuHome>/desktop-widgets-plugin-grants.json`，卸载自动清理授权与该插件的桌面卡片，受限宿主未获事先授权时静默回 `reason: "denied"`）。类型见 `packages/plugin-services/src/services/desktopWidgets.d.mts`，最小示例见 `packages/plugin-base/examples/desktop-widgets/`。
- **激活条件**：`fuyu.activation` 加三种（见[清单和安装包](package.md#什么时候启动activation)）：`event:<服务>/v<n>#<事件>`（如 `event:system-context/v1#app`，服务发这个事件时启动，服务要写进 `inject`）、`uri:<路径>` 或 `uri:*`（打开指向这个插件、路径以它开头的深链时启动）、`cron:<分> <时> <日> <月> <周>`（本地时间，标准 5 段 cron，周日写 0 或 7）。类型见 `packages/plugin-services/src/services/selection.d.mts`、`windowsManage.d.mts`、`notifications.d.mts`、`desktopWidgets.d.mts` 和 `@fuyu/plugin-base` 的 `PluginUriOpenEvent`。

---

## 二、9 个扩展接缝（Seam：多加一个来源 / 引擎 / 动作）

除了通过 `provides` / `replaces` 整体替换上述服务外，插件还可以只往内置功能里**多加一个来源、引擎或动作**，插件停用时注册项自动撤除：

用接缝的插件必须把接缝名写进 `package.json` 的 `fuyu.inject`（`optional` 或 `required`）。接缝只在主插件宿主里有，所以写了接缝的插件留在主宿主，不进 Worker 故障池；没写的会先在 Worker 里启动一次，再被搬到主宿主重新启动，`fuyu-plugin check` 会报告警 `undeclared-seam`（见[报错编号](errors.md#undeclared-seam)）。不要同时写 `isolation: "process"`：独立进程和受限进程里够不到接缝，插件照常运行，但加在接缝里的内容不出现，诊断报 `seam-out-of-reach`（见[清单和安装包](package.md)的 `isolation` 一行）。

| 接缝 | 宿主注入名（`inject`） | 宿主访问器 | 注册项要点 |
|---|---|---|---|
| **1. 翻译引擎** | `translator.engines` | `ctx.translatorEngines.register(spec)` | `{ engine, label: { "zh-CN", en }, defaultModel, hasSecret?, translate(params), rewrite?(params, onPiece) }`，自动出现在「设置 › AI 服务」的服务商下拉框 |
| **2. 歌词来源** | `lyrics.sources` | `ctx.lyricsSources.register(spec)` | `{ id, label, order?, beforeBuiltin?, lookup(query) }`，按 `order` 优先级参与歌词查找 |
| **3. 日历来源** | `calendar.sources` | `ctx.calendarSources.register(spec)` | `{ id, name, host?, events({ refresh }) }`，日程与内置 ICS/CalDAV 合并去重，单源抛错隔离进 `problems` |
| **4. AI 代理接入** | `agents.sources` | `ctx.agentSources.register(spec)` | `{ provider, sessions?, others?, focus?, usage? }`，外部 Agent 会话、窗口聚焦器与额度汇入 `agents/v1` |
| **5. 剪贴板动作** | `clipboard.actions` | `ctx.clipboardActions.register(spec)` | `{ id, label: { zh, en }, note?, keywords?, group?, surfaces?, kinds?, match?(item), run(context) }`，出现在剪贴板弹窗 `Ctrl+K` 面板与岛内剪贴板行菜单；`kinds` 缺省 `["text"]`，写 `"image"`、`"files"` 的也出现在图片、文件条目上，那时 `item.path` 是浮屿存的原图 PNG、`item.files` 是复制的路径（最多 100 个），打码的条目不给插件动作；`surfaces` 缺省 `["clipboard"]`，写 `["clipboard", "selection"]` 或 `["selection"]` 的出现在划词动作条（C191.3），那里 `context.surface` 是 `"selection"`、`item` 是 `{ id: "selection", kind: "text", text }`，`run` 返回字符串或 `{ text }` 时显示在动作条下面；例子见 [text-actions.md](../features/text-actions.md) |
| **6. 截图后动作** | `screenshot.actions` | `ctx.screenshotActions.register(spec)` | `{ id, label: { "zh-CN", en }, icon?, order?, keeps?, run({ path, saved, thumbnail, source, locale }) }`，出现在截图完成通知卡与截图历史面板；`source` 是截图开始时前台的 `{ app, title, url }` 或 `null`；`keeps: true` 时交给 `run` 的是复制进 `screenshots/kept/` 的那份（不被历史清理），适合要长期引用图片的动作；例子见官方插件「截图图床」（`plugins/v3/official/image-host/src/host.ts`） |
| **7. 消息来源** | `messages.sources` | `ctx.messageSources.register(spec)` | `{ id, label, order?, status?, clear?, open? }`，可新增消息来源标签或按同名 `id`（如 `qqMail`）替换单个内置来源 |
| **8. 搜索来源** | `search.sources` | `ctx.searchSources.register(spec)`、`ctx.searchSources.changed(id)` | `{ id, label: { "zh-CN", en }, icon?, keyword?, order?, items?({ locale }), search?({ text, locale }, { signal, limit }), minLength?, timeoutMs?, cacheMs?, run?(item, { locale, text }) }`，`items`（目录型，岛上按拼音和首字母本地匹配）和 `search`（查询型，每次输入都问，800 毫秒超时）至少给一个；条目 `{ id, title, subtitle?, icon?, keywords?, keyword?, score?, dedupe?, copy? }`，回车时调 `run`，没有 `run` 时复制 `copy`；出现在统一搜索（默认 `Ctrl+Alt+Space`，Mac 上是 ⌃⌥⌘Space）里。**要用 `ctx.inject(["search.sources"], (inner) => inner.searchSources.register(...))` 注册**，不要在导出的 `inject` 里写可选的 `search.sources`，否则统一搜索关着或旧版浮屿上插件会一直等着；例子见官方插件「应用启动台」（`plugins/v3/official/launcher/src/searchSource.ts`），字段细节见 [search.md](../architecture/plugins/search.md) |
| **9. AI 代理控制适配器** | `agents.controls` | `ctx.agentControls.register(spec)` | `{ id?, provider, priority?, match?(session), sendPrompt(params), switchEffort?(params), effortOptions?, needsUnlock? }`，为 `agents.control/v1` 注册可热更新的 L2 控制适配器（按 `priority` 降序匹配，`provider` 可写具体代理名或 `"*"`；只有声明 `computer:control` 并拿到授权的插件登记的才参与匹配），插件停用时自动撤除 |

---

## 三、窗口界面插槽（`fuyu-plugin/protocol` / 仓内 `@fuyu/plugin-base/protocol` 的 `SLOTS`）

在窗口代码中通过 `ctx.slots.add(slotName, entry)` 注册，并在 `package.json` 的 `fuyu.slots` 中声明插槽名。插件停用时所有插槽项自动卸载。

| 插槽名 | 所在窗口 | 类型 | 每插件上限 | 元数据字段（`meta`） | 用途 |
|---|---|---|---|---|---|
| `island.page/v1` | `island` | `list` | 2 | `title`, `icon`, `shortcutOrder`, `headerDot`, `enabled`, `fallback`, `fold` | 悬浮岛展开态的独立页面，插件的页面在页头有按钮（见下面「插件的岛页面」） |
| `island.header/v1` | `island` | `list` | 1 | `enabled` | 悬浮岛展开态顶栏右侧操作按钮 |
| `island.collapsed/v1` | `island` | `list` | 2 | `group`, `width`, `hideable`, `shown`, `opens`, `label` | 悬浮岛收起条左翼 / 右翼状态项；`label`（字符串或 `{ "zh-CN", en }`）是这一项在右键清单和 外观 →「收起条上的项目」里的名字，不写时用插件名，一个插件有两项时建议写 |
| `island.collapsed-center/v1` | `island` | `single` | 1 | `width`, `shown` | 悬浮岛收起条正中央图案 / 宠物 |
| `island.widget/v1` | `island` | `list` | 8 | `sizes`, `label`, `group`, `icon` | 自定义面板里的组件（C156.3，C156.4 起第三方插件也能加）：`sizes` 是 `"bar"`、`"s"`（1×1）、`"m"`（2×1）、`"l"`（2×2）、`"w"`（4×1）的子集，格子 120px、间距 8px，组件拿到 `{ size, width, height }`（像素）；`"bar"` 表示同 id 的 `island.collapsed/v1` 项就是它在收起条上的样子，没有组件的收起条项目宿主当成只有 `"bar"` 的组件。`label` 是名字（字符串或 `{ "zh-CN", en }`），`icon` 是只画一个 `<svg>`、用 `currentColor`、收 `size` 的组件：设置窗口不加载插件代码，岛把它画成 SVG 报给设置，设置的「可以添加」里按插件分组、标「插件」。面板「自己摆」时框可以比尺寸档大，排版看 `width`、`height`，不只看 `size`。在桌面画布上渲染时额外传入可选 `{ surface: "desktop", visible, reducedMotion, powerMode }`。示例：官方插件天气（`@fuyu/weather` 1.8.0） |
| `desktop.widget/v1` | `island`（渲染在桌面画布） | `list` | 8 | `label`, `description`, `icon`, `sizes`, `defaultSize`, `defaultDimensions`, `defaultAnchor`, `resizable`, `defaultChrome`, `lockChrome`, `allowCustomBackdrop`, `multipleInstances`, `configSchema` | 桌面组件专槽（E109，`0.3.17-beta.1` 起）：仅出现在桌面画布与「设置 → 外观 → 桌面组件」，不占岛展开页网格；支持同组件多实例、8 向边缘自由拉伸、`"card" \| "glass" \| "frameless"` 外壳（`"frameless"` 为 0 内边距/0 圆角/0 边框彻底空白容器；搭配 `lockChrome: true` 锁定不被宿主材质覆盖、非锁定态外置浮动工具条、锁定态隐藏工具条，内容节点可标 `data-fuyu-drag-handle` 自定义拖动手柄）、宿主托管单卡透明度/真壁纸液态玻璃/单图与本地文件夹轮播背景、单卡 `configSchema` 配置与 `{ instanceId, width, height, size, surface: "desktop", visible, reducedMotion, powerMode, chrome, config, updateConfig, x, y, locked, requestBounds }` 生命周期属性；桌面被遮挡时自动传 `visible: false` 并暂停卡片内 CSS 动画。同一块屏上的卡片绝不重叠（C233，0.3.17-beta.6 起）：用户拖动、改尺寸和新加卡片落到别的卡片上时，浮屿把它挪到最近的空位并保留 16px 间距。`defaultDimensions: { width, height }` 是新加卡片的初始尺寸（受 `resizable` 和宿主上下限约束），`defaultAnchor: "top-right" \| "top-left" \| "bottom-right" \| "bottom-left" \| "center"` 是它第一次出现时停靠的位置（E116.2）；用户拖过、改过之后不再套用。`requestBounds({ x?, y?, width?, height? })` 让插件改自己的位置和尺寸，要在 `fuyu.permissions` 写 `"desktop:bounds"`，同步返回 `{ applied, reason?, rect }`：`reason` 为 `"permission-undeclared"`、`"locked"`（用户锁定了桌面位置）、`"rate-limited"`（每张卡片 10 秒最多 10 次）、`"overlap-rejected"`（没有不重叠的空位）时什么都没改；`"clamped"` 表示改了，但因 16px 网格、屏幕边缘、尺寸上下限或避开别的卡片，`rect` 和请求的不一样 |
| `island.alert/v1` | `island` | `list` | 1 | `trailing`, `popup` | 刘海双翼提醒与收起态临时提示（音量、设备、额度等） |
| `island.notice/v1` | `island` | `list` | 1 | `active`, `actions` | 收起态通知横条（计时到点、截图完成等） |
| `island.line/v1` | `island` | `list` | 2 | 无 | 悬浮岛下方附加浮条（同步歌词行、选区翻译条等） |
| `island.side/v1` | `island` | `list` | 2 | 无 | 竖向贴边侧栏状态项 |
| `island.overlay/v1` | `island` | `list` | 1 | 无 | 悬浮岛下方的浮动气泡 / 消息横幅 |
| `island.runner/v1` | `island` | `list` | 1 | 无 | 主窗口无界面常驻挂钩（事件监听、状态同步） |
| `island.dev/v1` | `island` | `list` | 1（总上限 3） | 无 | 展开态顶部的演示 / 开发调试条 |
| `side-dock.action/v1` | `island`（显示在侧边翼） | `list`（总上限 6） | 2（内置插件 `actions` 是用户挑的 4 个） | `label`, `run` | 侧边翼快捷条上的按钮，排在快捷条的页面后面（见下面「侧边翼快捷条的按钮」） |
| `tray-menu.card/v1` | 无窗口代码：宿主代码用 `ctx.tray.card` 推数据，托盘窗口只画 | 数据 | 1（全部插件合计 4） | 无 | 托盘卡片（Mac 是菜单栏卡片）里的插件状态卡片，用户在设置里逐个打开（见「十二、托盘卡片」）；只在 `fuyu.slots` 里声明，不用 `ctx.slots.add` |
| `settings.category/v1` | `settings` | `list` | 2 | `group`, `icon`, `tabs`, `available`, `feature`, `aliases` | 设置窗口左侧导航栏的一级分类 |
| `settings.section/v1` | `settings` | `list` | 4 | `category`（按 `category` 分组） | 设置窗口某个分类页内的配置分组卡片 |
| `settings.runner/v1` | `settings` | `list` | 1 | 无 | 设置窗口无界面挂钩 |
| `settings.layout/v1` | `settings` | `list` | 2 | `title`, `description`, `defaultSize`, `initialCategory` | 设置窗口整体布局外壳（实验接口，须在 `fuyu.experimental` 声明 `"settings.layout/v1"`，禁止替换内置 `"classic"`）：组件收到 `SettingsLayoutProps`（`children`、`categories`、`groupLabels`、`activeCategory`、`onSelectCategory`、`onFocusRow`、`search`、`layoutSwitch`、`titleAction`、`windowControls`、`devBar`、`featureSwitches`、`whatsNew`、`env`）；给搜索框加 `data-settings-search` 可自动接入 `Cmd/Ctrl+F` 与 `Cmd/Ctrl+K` 聚焦；宿主内置独立崩溃降级、`Cmd/Ctrl+Shift+L` 逃生快捷键、漏渲染 `layoutSwitch` 兜底浮钮与安全模式锁定；审核红线禁止探测密码/密钥框、捕获级窃听键盘输入、使用 `MutationObserver` 或隐藏宿主护栏 |
| `plugin-window.view/v1` | `plugin-window` | `list` | 8 | `windowId`, `title` | 独立插件窗口（宿主代码用 `ctx.windows` 打开）的内容视图插槽。2026-12-04 转正，不用再在 `fuyu.experimental` 里写 `"windows/v1"`，写了的 `fuyu-plugin check` 提示 `not-experimental`，市场照收 |

### 插件的岛页面（`island.page/v1`）

```ts
ctx.slots.add("island.page/v1", {
  id: "world-clock",
  title: { "zh-CN": "世界时钟", en: "World Clock" },
  icon: GlobeIcon,
  component: WorldClockPage,
});
```

- 插件注册的页面在岛的页头有一个按钮，排在内置页面后面、按注册顺序；按钮的提示是标题加 `Alt+数字`，点它或按 `Alt+数字` 打开这页，`Ctrl+Tab` 切页也会经过它。
- `title`：字符串，或按语言给的 `{ "zh-CN": "…", en: "…" }`（按界面语言取，缺哪种用另一种）。不写时用插件 `package.json` 里 `fuyu.displayName`，再没有就用包名去掉作用域的部分。
- `icon`：接受 `size`、`strokeWidth` 的组件（lucide 图标或自己的 SVG）。不写或渲染出错时显示标题的第一个字，页头照常显示。
- `headerDot: false`：不进页头，只能用 `Alt+数字` 和切页到达。
- `shortcutOrder`：只在插件页面之间排序，插件页面总在内置页面之后。
- **页面布局与无滚动条**：岛内面板默认尺寸紧凑（宽约 560–752px、高约 274–306px），且宿主会隐藏 `.island__content` 内全部原生滚动条。插件页面根容器应设为 `box-sizing: border-box; height: 100%; min-height: 0; display: flex; flex-direction: column; overflow: hidden;`，工具栏 `flex: none`，主列表 `flex: 1; min-height: 0; overflow-y: auto; overscroll-behavior: contain; scrollbar-width: none;` 并配 `::-webkit-scrollbar { display: none; }`，不要给列表写死 `max-height` 造成双重滚动，也不要声明可见滚动条样式；完整约束见[展开面板页面布局与无滚动条规范](../design/panel-layout.md)。
- 收起条上的 `island.collapsed/v1` 项写 `opens: "<页面 id>"`，点它就打开那一页：宿主把整项做成一个可以聚焦的按钮，有焦点时按 Enter 或空格也能打开。只能指向同一个插件注册的 `island.page/v1`，写了别的插件或内置页的 id 时忽略，控制台记一条告警；项里插件自己的按钮、链接照常收到点击，不会顺带打开页面。不写 `opens` 时和以前一样。

  ```ts
  ctx.slots.add("island.collapsed/v1", { id: "world-clock-bar", opens: "world-clock", component: WorldClockChip });
  ```

- 收起条上的 `island.collapsed/v1` 项按实际渲染出来的宽度算进岛宽（写不写 `group` 都一样）：宿主把项放进一个不压缩内容的容器，量它的宽度，加在岛自己的宽度上。所以内容会变的项（读数、时间、倒计时）不用写 `width`，也不会被截断。
  - `width`（像素数，或按收起条上下文算的函数）是下限：内容更窄时也按它留位置，量到之前也先按它算。只在想给变化的内容预留固定位置时写。写成非正数、非数字或函数出错时当作没写。
  - 防抖：项变宽时岛马上跟着变宽（按 8px 取整）；变窄要窄出 32px 以上才收回。所以每秒刷新的读数只会让岛涨一次，不会来回改窗口大小；不用自己补空格或固定位数。
  - 上限：收起条自动撑到 520px 为止；用户在「外观 → 位置与尺寸」或拖收起条边缘拉长过的，按拉长后的宽度算，最宽到岛所在显示器的可用宽度（÷ 收起缩放，C192），原生窗口按同一套钳；放在任务栏里的收起条仍是 520px。收起条上的长消息（C124）用的是同一个上限。放不下时先压岛自己的文字，插件项最后在右端淡出裁掉（开了「放不下的项目收进「+N」」就收进 +N），所以重要的读数放在前面。
  - 项内不要写 `width: 100%`、`flex: 1` 这类撑满剩余空间的样式，容器按内容的 `max-content` 量，撑满写法会量不准；要省略号自己用 `max-width` 限定。

### 面板里的组件（`island.widget/v1`）

用户往岛上的「Fuyu」页面（自定义面板）里放组件：在岛上点面板右上角「调整布局」，或在设置 → 岛屿布局 → 展开的面板里加。插件登记了组件，就出现在这两处的「添加组件 / 可以添加」清单里，按插件分组、标「插件」。

```tsx
function WeatherWidget({ size, width, height }: { size: "s" | "m" | "l" | "w"; width: number; height: number }) {
  const wide = width >= 200;
  const extraWide = width >= 340;
  const tall = height >= 190;
  return (
    <div className="my-weather" data-size={size}>
      {tall ? <ForecastList width={width} height={height} /> : extraWide ? <HourlyStrip /> : wide ? <SummaryWithStats /> : <CompactTemp />}
    </div>
  );
}

ctx.slots.add("island.widget/v1", {
  id: "@me/weather",
  sizes: ["bar", "s", "m", "l", "w"],
  label: { "zh-CN": "天气", en: "Weather" },
  icon: WeatherIcon,
  component: WeatherWidget,
});
```

#### 尺寸档与像素约定

面板网格固定为单格 `120 × 120` px、格间距 `8` px（标准 4 列总宽 `504` px）。格子容器自带左右各 `12` px、上下各 `11` px 内边距，宿主传给组件的 `{ width, height }` 是**扣除内边距后的可用内容像素**：

| `size` | 格数（列×行） | 网格外框（px） | 传入组件的 `{ width, height }`（px） | 建议内容 |
|---|---|---|---|---|
| `"bar"` | — | — | 不走本组件渲染（复用同 `id` 的 `island.collapsed/v1`） | 收起条芯片形态 |
| `"s"` | `1 × 1` | `120 × 120` | `96 × 98` | 单指标、图标加主读数、紧凑状态卡 |
| `"m"` | `2 × 1` | `248 × 120` | `224 × 98` | 横向主次信息（主读数 + 2–3 条副指标） |
| `"l"` | `2 × 2` | `248 × 248` | `224 × 226` | 顶部摘要 + 多行列表或趋势条 |
| `"w"` | `4 × 1` | `504 × 120` | `480 × 98` | 通栏横条（逐小时曲线、歌词、快捷操作行） |

- `sizes` 只写画得好的那几档；写了 `"bar"` 时，同 `id` 的 `island.collapsed/v1` 项就是它在收起条上的样子。没有对应组件的收起条项目，宿主视作仅支持 `"bar"` 的组件。
- **按 `width`、`height` 响应式排版，不只看 `size`**：面板支持「自己摆（自由摆放）」模式（按 `8` px 步进拉伸），用户可以把组件拉得比原档位更大或改变宽高比，后续复用同一插槽的桌面小组件形态也可能给出非基准像素。参考官方天气插件（`plugins/v3/official/weather/src/widget.tsx`），用像素断点切换布局（例如 `width >= 200` 展开副指标、`width >= 340` 展示横向时段、`height >= 190` 展开列表并按 `height` 计算可见行数），根容器写 `width: 100%; height: 100%; min-width: 0; overflow: hidden` 防溢出。
- `icon` 要只画一个 `<svg>`、颜色用 `currentColor`、收 `size`：设置窗口不加载插件代码，岛把它画一次，把 SVG 文本报给设置。不写 `icon` 时设置里显示拼图块。
- 缺配置或点击进入完整视图时，可直接调 `ctx.settings.open()` / `ctx.island.open()`。
- 一个插件最多 8 个组件。旧版本的浮屿不收第三方组件，登记时会抛 `forbidden`，想兼容旧版本就包一层 `try`，官方插件天气就是这样写的（`plugins/v3/official/weather/src/island.tsx`）。

### 侧边翼快捷条的按钮（`side-dock.action/v1`）

侧边翼窗口会运行插件的岛侧代码（插件的岛页面就是这样放进侧边翼的），所以在岛侧代码里注册；主岛不显示这一项。

```ts
ctx.slots.add("side-dock.action/v1", {
  id: "quick-note",
  label: { "zh-CN": "记一笔", en: "Quick note" },
  component: NotebookPenIcon,
  run: ({ edge }) => openQuickNote(edge),
});
```

- `component` 是按钮的图标：收 `size`、`strokeWidth` 的组件（lucide 图标或自己的 SVG）。渲染出错时显示名字的第一个字。
- `label`：字符串，或 `{ "zh-CN": "…", en: "…" }`，用作按钮的提示和读屏名；快捷条选了「图标 + 文字」时也显示在图标下面。不写时用插件的 `fuyu.displayName`。
- `run({ edge })`：点按钮时调，`edge` 是 `"left"` 或 `"right"`，表示点的是哪一侧的侧边翼；可以返回 Promise，出错只记在控制台。按钮不会选中、不会打开抽屉，要显示界面就自己打开岛页面（`ctx.island.open(page)`）或独立窗口。
- 只有三段式（把手 → 快捷条 → 抽屉）的侧边翼有快捷条；用户关了侧边翼或只用两段式时按钮不显示，插件照常运行。
- 一个插件最多 2 个按钮，快捷条上一共最多 6 个，按 `order`、再按注册先后排。插件停用、卸载或出错停下时按钮随之撤掉。
- 例外（E84.3，2026-12-01 起，用户定）：内置插件 `actions`（动作）最多 4 个按钮，是用户在岛上「动作」页里挑的动作，存在 `fuyu-actions-island` 的 `dock`；它的按钮 id 是 `action:<动作 id>`，`order` 从 500 起。第三方插件仍是 2 个，快捷条一共仍最多 6 个，所以 `actions` 放满 4 个时只剩 2 个位置给别的插件。
- 老版本的浮屿没有这个插槽，注册时抛 `no-slot`，想兼容就包一层 `try`。

### 插槽组件拿到的 props（`XxxSlotProps`）

`ctx.slots.add(name, item)` 按插槽名推出 `component` 和元数据的类型：每个插槽有一个 `XxxSlotProps`（组件拿到的 props）和元数据类型，都从 `fuyu-plugin`（仓内 `@fuyu/plugin-base`）导出，按插槽名查用 `SlotPropsMap[name]`、`SlotMetaMap[name]`。

| 插槽 | props 类型 | 组件拿到什么 |
|---|---|---|
| `island.page/v1` | `IslandPageSlotProps` | 无 |
| `island.header/v1` | `IslandHeaderSlotProps` | `page`：岛当前展开的页面 |
| `island.collapsed/v1` | `IslandCollapsedSlotProps` | `visible`：收起条现在看不看得见（0.4.1-beta.3 起，见下） |
| `island.collapsed-center/v1` | `IslandCollapsedCenterSlotProps` | `paused`、`size` |
| `island.widget/v1` | `IslandWidgetSlotProps` | `size`、`width`、`height`，桌面画布上另有 `surface`、`visible`、`reducedMotion`、`powerMode` |
| `desktop.widget/v1` | `DesktopWidgetSlotProps` | 见上表 `desktop.widget/v1` 一行 |
| `island.alert/v1`、`island.notice/v1`、`island.line/v1`、`island.side/v1`、`island.overlay/v1`、`island.runner/v1`、`island.dev/v1` | 同名 `XxxSlotProps` | 无 |
| `side-dock.action/v1` | `SideDockActionSlotProps` | 图标的 `size`、`strokeWidth`、`absoluteStrokeWidth`、`className` |
| `settings.category/v1`、`settings.section/v1`、`settings.runner/v1` | 同名 `XxxSlotProps` | 无 |
| `settings.layout/v1` | `SettingsLayoutSlotProps` | `SettingsLayoutProps`，见上表 |
| `plugin-window.view/v1` | `PluginWindowViewSlotProps` | `windowId`、`kind`、`title` |

**收起条看不见时停下来**（0.4.1-beta.3 起）：`island.collapsed/v1` 的组件拿到 `visible`。岛展开、贴边隐藏、在屏幕侧边竖排、窗口隐藏、屏幕休眠时是 `false`；写了 `group: "gauges"` 的项在竖排里也画出来，那时仍是 `true`。这时照常渲染同样的内容，但只为收起条做的事（采样、轮询、动画）停掉，变回 `true` 时马上刷新一次。旧版浮屿不传它，没有值就当作看得见：

```tsx
function Chip({ visible = true }: { visible?: boolean }) {
  useEffect(() => {
    if (!visible) return;
    void ctx.host.call("watch", { active: true });
    return () => void ctx.host.call("watch", { active: false });
  }, [visible]);
  return <span>…</span>;
}
```

- 「无」表示宿主不保证传任何 props：宿主为内置功能传的内部字段可能出现在组件的 props 里，但随时会改，不要读。状态从 `ctx`、插件自己的宿主方法或服务里拿。
- 组件写了插槽不给的必填 props，`tsc` 会报错，例如给 `island.page/v1` 的组件要 `width`。
- 元数据少了必填字段也会报错：`island.widget/v1` 的 `sizes`、`island.alert/v1` 的 `popup`、`island.notice/v1` 的 `actions`、`side-dock.action/v1` 的 `run`、`settings.section/v1` 的 `category`。

### 展开岛页头的按钮（`island.header/v1`）

展开的岛页头右侧、设置按钮左边的一排小按钮。一个插件 1 个。

- **尺寸**：按钮区高 26px，内置按钮宽 28–34px；图标用 16px、`strokeWidth` 1.5。按钮自己写，`aria-label` 和 `title` 都要给（窄窗口下只剩图标）。
- **props**：`IslandHeaderSlotProps`，只有 `page`（当前展开的页面：内置页的名字，或插件 `island.page/v1` 页面的 id）。可以按它只在自己的页面上显示按钮。
- **现状**：第三方插件的按钮一直显示；元数据 `enabled` 是内置功能用的，插件要隐藏按钮就让组件返回 `null`。

```tsx
function RefreshButton({ page }: IslandHeaderSlotProps) {
  if (page !== "world-clock") return null;
  return (
    <button type="button" aria-label="刷新" title="刷新" onClick={(event) => { event.stopPropagation(); void ctx.host.call("refresh"); }}>
      <RefreshIcon size={16} strokeWidth={1.5} />
    </button>
  );
}

ctx.slots.add("island.header/v1", { id: "world-clock-refresh", component: RefreshButton });
```

### 刘海提醒（`island.alert/v1`）

收起的岛临时把两翼换成一条提醒（音量、设备接入、额度），点开时在岛下面弹出详情。一个插件 1 个。

- **尺寸**：`component` 画左翼、`trailing` 画右翼，和收起条同高（约 28px），宽度按内容；`popup`（必填）是岛下面的详情框，宽度跟岛走。
- **props**：三个组件都拿 `IslandAlertSlotProps`，没有字段。
- **现状**：过渡期弃用（`builtinOnly` + `deprecated`，自 `0.3.19-beta.4` 起），仅保留给尚未迁出的内置功能使用；第三方声明会被 `fuyu-plugin check` 与 `@fuyu/plugin-review` 拦下，请改用 `island.surface/v1.flashWings`。

```tsx
ctx.slots.add("island.alert/v1", { id: "quota", component: QuotaWing, trailing: QuotaPercent, popup: QuotaDetails });
```

### 收起条通知横条（`island.notice/v1`）

收起的岛整条换成一行通知（计时到点、截图完成），右端带按钮。一个插件 1 个。

- **尺寸**：和收起条同高（约 28px）。`component` 是左边的文字，建议 14px 图标加一行字，放不下时省略号；`actions`（必填）是右端的按钮，图标 13px。
- **props**：两个组件都拿 `IslandNoticeSlotProps`，没有字段。
- **现状**：过渡期弃用（`builtinOnly` + `deprecated`，自 `0.3.19-beta.4` 起），仅保留给尚未迁出的内置功能使用；第三方声明会被 `fuyu-plugin check` 与 `@fuyu/plugin-review` 拦下，请改用 `island.surface/v1.showBanner`。

```tsx
ctx.slots.add("island.notice/v1", { id: "sync-done", active: () => store.done, component: SyncDoneText, actions: SyncDoneButtons });
```

### 收起条上的整行（`island.line/v1`）

收起条中间整行换成一段内容（同步歌词行、选区翻译、会议提醒、消息摘要）。一个插件 2 个。

- **尺寸**：收起条的文字区，高约 28px，宽度跟收起条（最宽 520px 或用户拉宽后的宽度）。内容只占一行，放不下用省略号。
- **props**：`IslandLineSlotProps`，没有字段。
- **现状**：过渡期弃用（`builtinOnly` + `deprecated`，自 `0.3.19-beta.4` 起），仅保留给尚未迁出的内置功能使用；第三方声明会被 `fuyu-plugin check` 与 `@fuyu/plugin-review` 拦下；要在收起条主行展示文本请用 `island.surface/v1.setLine`，要在收起条放小格请用 `island.collapsed/v1`。

```tsx
ctx.slots.add("island.line/v1", { id: "lyric-line", component: LyricLine });
```

### 贴边竖条（`island.side/v1`）

岛竖着贴在屏幕左右边时的那一列状态项（未读数、文件中转）。一个插件 2 个。

- **尺寸**：竖条宽 44px，每项默认高 28px，项之间 6px，整列最高 300px；放不下的收成「+N」。
- **props**：`IslandSideSlotProps`，没有字段。
- **现状**：过渡期弃用（`builtinOnly` + `deprecated`，自 `0.3.19-beta.4` 起），仅保留给尚未迁出的内置功能使用；第三方声明会被 `fuyu-plugin check` 与 `@fuyu/plugin-review` 拦下；侧栏行与贴边提示请用 `island.surface/v1`。

```tsx
ctx.slots.add("island.side/v1", { id: "unread", component: UnreadDot });
```

### 岛上的浮层（`island.overlay/v1`）

画在岛窗口最上层的气泡或横幅（消息横幅就是它）。一个插件 1 个。

- **尺寸**：不占布局，组件自己用 `position: absolute` 定位。岛窗口只有岛那么大，超出窗口的部分看不到；需要大块界面用 `island.page/v1` 或独立窗口。
- **props**：`IslandOverlaySlotProps`，没有字段。
- **现状**：第三方插件的浮层一直渲染。没东西显示时组件返回 `null`，不要留下透明的大块挡住岛的点击。

```tsx
function DoneBubble() {
  const done = useDone();
  return done ? <div className="my-bubble" role="status">{done}</div> : null;
}

ctx.slots.add("island.overlay/v1", { id: "done-bubble", component: DoneBubble });
```

### 插槽主题变量（`SLOT_THEME`）

插件的窗口界面包裹在 `.plugin-slot` 主题容器中，使用下列 36 个设计令牌即可同时适配深色岛与浅色岛（真值表与 CSS 见仓内 `@fuyu/plugin-base/tokens` 和 `@fuyu/plugin-base/client/tokens.css`，令牌名单同时经 `fuyu-plugin/protocol` 的 `SLOT_THEME`、`PLUGIN_THEME_TOKENS`、`pluginTokensCss` 导出）：

- **文字**：`--fuyu-plugin-text`、`--fuyu-plugin-text-secondary`、`--fuyu-plugin-text-muted`
- **表面与边框**：`--fuyu-plugin-surface`、`--fuyu-plugin-surface-hover`、`--fuyu-plugin-border`
- **强调色**：`--fuyu-plugin-accent`、`--fuyu-plugin-on-accent`
- **状态色**（均按深浅底可读文字对比度调校，可直接作文字色或图标色）：
  - `--fuyu-plugin-success`（成功、正常、完成：深色岛为柔和亮绿，浅色岛为深绿）
  - `--fuyu-plugin-warning`（警告、临近阈值：深色岛为亮黄，浅色岛为深琥珀）
  - `--fuyu-plugin-danger`（错误、危险、超限：深色岛为浅红，浅色岛为深红）
  - `--fuyu-plugin-info`（信息、运行中提示：深色岛为亮蓝，浅色岛为深蓝）
- **字体与圆角**：`--fuyu-plugin-font`、`--fuyu-plugin-radius`
- 下面 22 个从 0.3.17-beta.6 起有，更老的浮屿上是空值，要兼容就写回退（`var(--fuyu-plugin-space-md, 8px)` 这类尺寸、时长的回退可以写，颜色的不行）：
  - **浅底色**：`--fuyu-plugin-accent-soft`、`--fuyu-plugin-success-soft`、`--fuyu-plugin-warning-soft`、`--fuyu-plugin-danger-soft`（选中、提示条、徽标的底色，深色岛 16%、浅色岛 12% 的状态色；强调色跟着用户在外观里选的强调色走）
  - **焦点环**：`--fuyu-plugin-focus-ring`（`:focus-visible` 的描边色）
  - **玻璃**：`--fuyu-plugin-glass`（半透明底色）、`--fuyu-plugin-glass-blur`（配 `backdrop-filter` 用）、`--fuyu-plugin-shadow`（浮起的卡片、弹层的阴影）
  - **圆角档**：`--fuyu-plugin-radius-sm`（6px）、`--fuyu-plugin-radius`（8px）、`--fuyu-plugin-radius-lg`（10px）、`--fuyu-plugin-radius-xl`（12px）、`--fuyu-plugin-radius-pill`（胶囊）
  - **间距档**：`--fuyu-plugin-space-xs`（4px）、`-sm`（6px）、`-md`（8px）、`-lg`（10px）、`-xl`（12px）
  - **动效**：`--fuyu-plugin-motion-fast`（120ms，悬停、按下）、`--fuyu-plugin-motion-base`（160ms）、`--fuyu-plugin-motion-medium`（240ms，面板出现）、`--fuyu-plugin-ease`（常驻元素的变化）、`--fuyu-plugin-ease-out`（从无到有的进场）。有文字的东西只做淡入淡出，新写的 `animation` 配一段 `@media (prefers-reduced-motion: reduce)` 停掉

主题容器 `.plugin-slot` 同时设置 `color-scheme`：深色岛为 `dark`，浅色岛（`.island-light` 或 `[data-theme="light"]`）为 `light`，插件内的元素会自动继承它（容器为 `display: contents`，不影响布局，继承照常）。因此：

- 需要令牌以外的语义色时，直接写 `light-dark(浅色岛的值, 深色岛的值)`，或配套提供 `.island-light` / `[data-theme="light"]` 覆盖；不要写裸色值（`#hex`、`rgb()`、`hsl()`、`white`、`black`），也不要写两端相同的 `light-dark(a, a)` 或给 `--fuyu-plugin-*` 写单色回退（如 `var(--fuyu-plugin-text, #fff)`）。
- 不要写 `@media (prefers-color-scheme: ...)` 或 `color-scheme: light dark`——它们会跟着操作系统主题走，而不是浮屿自己的深浅主题。
- 不要引用浮屿宿主内部未公开的 CSS 变量；样式表里只用 `--fuyu-plugin-*` 和插件自己声明的局部 `--*` 变量。
- 岛上、设置窗口、插件独立窗口，以及 `fuyu-plugin preview` / `shots` 的容器使用同一套令牌定义；仓内官方插件与脚手架模板由 `pnpm run check:plugins` 门禁强制校验（见[自动检查和代码规则](ci.md#官方插件与模板门禁checkplugins)）。

### 插件 CSS 的作用域

从 0.3.17-beta.6 起，插件 import 的 CSS 只作用于它自己：构建时 `fuyu-plugin build` 给每条选择器加上 `:where(.plugin-slot)[data-plugin="<包名>"]` 前缀，浮屿在这个插件的每个插槽项、`FuyuPortal` 弹层（`Popover`、`Menu`、`Dialog`、`Toast`）和设置布局的外层写上 `data-plugin`。所以插件的 `.title` 不会改到岛或别的插件，别的插件的样式也进不来。前缀只加一个属性选择器的优先级。

- **照常写**：类名选择器、`@media`、`@container`、`@supports`、`@layer` 里的规则都会加前缀；`@keyframes`、`@font-face` 不动，动画名仍是全局的，起名带插件前缀。
- **主题和岛的祖先**：以 `.island-*`（如 `.island-light`、`.island__notch-wing`）、`[data-theme]`、`.settings-stage*`、`.side-dock*` 开头的选择器，前缀插在这一段后面，`.island-light .my-card` 照样只在浅色岛生效。
- **`:root`、`html`、`body`** 改指插件自己的插槽，改不了整页的背景、字体；`fuyu-plugin build` 报告警 `css-global-selector`。在自己最外层的元素上起个类名写样式。
- 自己 `document.body.append` 出去的元素不在插槽里，前缀后的样式管不到它；要浮层用 `FuyuPortal` 或 `fuyu-plugin/ui` 的弹层组件。
- 老版本浮屿（插槽外层没有 `data-plugin`）照旧全局注入，同一份构建在新老浮屿上都能显示。

### 插槽内快捷键（`ctx.keys`）

窗口代码用 `ctx.keys.bind(combo, handler, options?)` 绑快捷键（0.3.17-beta.6 起，老版本先判断 `typeof ctx.keys?.bind === "function"`）。只有焦点在这个插件自己的插槽、弹层或独立窗口里（或者用户最后一次点在里面、焦点还在页面上）时才触发，焦点离开就不再响应，不会和岛的快捷键、别的插件打架。插件停下时自动解绑，返回的函数也可以提前解绑。

```tsx
export default function apply(ctx: Context) {
  ctx.keys.bind("Mod+K", () => openSearch());
  ctx.keys.bind("Shift+Enter", () => send(), { inInputs: true });
  ctx.slots.add("island.page/v1", { id: "notes", title: { "zh-CN": "便签", en: "Notes" }, component: Notes });
}
```

- `combo` 是用 `+` 连起来的键：修饰键 `Mod`（macOS 上是 ⌘，别处是 Ctrl）、`Ctrl`、`Alt`、`Shift`、`Meta`，再加一个键：字母、数字、标点，或 `Enter`、`Space`、`ArrowUp`、`F2` 这类名字。字母按键位认，和输入法、Alt 组合出的字符无关。
- 岛自己的键不能绑：`Escape`、`Tab`、`Shift+Tab`、`Mod+,`、`Ctrl+Tab`、`Ctrl+Shift+Tab`、`Alt+0` 到 `Alt+9`（也在 `ctx.keys.reserved` 里）。绑这些会抛出 `KeyBindingError`，`code` 是 `reserved`；写不出是哪个键时是 `bad-combo`。`fuyu-plugin check` 对源码里写死的组合键做同样的检查（`reserved-key`、`bad-key-combo`）。
- 默认在输入框、文本框、可编辑区域里打字时不触发；要触发（如 `Shift+Enter` 发送）传 `{ inInputs: true }`。输入法正在组词时一律不触发。
- 命中时浮屿替你 `preventDefault()` 并停止传播；`handler` 返回 `false` 表示这次不处理，按键照常往下走。

### 存密钥（`secrets/v1`）

访问令牌、API Key、对象存储的 Secret 这类东西不要写进 `config.json`（它是明文文件）：用 `secrets/v1` 存进系统凭据（Windows 凭据管理器、macOS 钥匙串），2026-11-20 起（E81）。

```js
// 宿主代码；package.json 的 fuyu.inject.required 里写 "secrets/v1"
import { secretsV1 } from "@fuyu/plugin-services";

export const inject = ["clients", "settings", "secrets/v1"];
export function apply(ctx) {
  const secrets = ctx.services.get(secretsV1);
  const report = async () => {
    const saved = (await secrets.list()).names.includes("api-key");
    ctx.settings.setup?.({ needed: !saved, hint: { "zh-CN": "填 API Key", en: "Enter the API key" } });
    return { saved };
  };
  ctx.clients.handle("hasKey", report);
  ctx.clients.handle("saveKey", async ({ value }) => {
    await secrets.set({ name: "api-key", value });
    return report();
  });
  async function request() {
    const { value } = await secrets.get({ name: "api-key" });
    if (!value) return null;
    // 拼请求头时用 value，用完就丢
  }
  void report();
}
```

- **只有宿主部分能调**。窗口里调 `secrets/v1` 一律回 `forbidden`：设置页让用户填密钥时，经自己宿主部分的 `ctx.clients.handle` 交过去存，界面上只显示「已保存」，不把值读回窗口。
- **只看得到自己的**。条目按插件 id 分开，宿主按调用方填插件 id，参数里写别的插件 id 也没用；另一个插件用同一个名字存，存的是它自己的那条。
- 名字 1–64 个字母、数字、`.`、`_`、`-`；值 1–8192 字；一个插件最多 32 条，超了回 `too-many`。`get` 没存过时回 `{ value: null }`；`remove` 删一条不存在的也算成功。
- 值别写进日志、别放进 `ctx.http` 的错误信息里、别交给窗口。浮屿自己不会把值记进日志。
- 用户在插件市场卸载插件并勾了「同时删除数据」时，它的密钥一起删；没勾时留着，重新装上还能用。卸载浮屿时全部删掉。
- 这是减损不是沙箱：宿主插件和浮屿同权，技术上能读到同一用户的凭据（见 [v3-secrets.md](../architecture/plugins/v3-secrets.md)「这条规则管什么、不管什么」）。它防的是密钥落在明文文件里、跟着同步和备份走。
- 完整的例子是官方插件「截图图床」（[`plugins/v3/official/image-host/`](../../plugins/v3/official/image-host/)）：设置分节里的两个密码框离开时经 `ctx.clients.handle` 交给宿主部分存，界面只显示「已保存」；上传时宿主部分 `get` 出来拼 S3 签名，用完就丢。

---

## 四、打开自己的设置（`ctx.settings.open()`）

插件在 `package.json` 里写了 `fuyu.config`，或在设置窗口注册了 `settings.section/v1`，它的设置就在插件详情弹窗的「设置」标签里（插件行上 ⚙ 打开的那一页）。`ctx.settings.open()` 打开设置窗口（已经开着就拉到前面），落到本插件详情弹窗的「设置」标签。适合空状态里的「去设置」按钮（天气没填城市、GitHub Issue 没填仓库），或点一条「缺少设置」的通知时调用。

```ts
// 窗口代码（岛上、设置窗口、插件独立窗口都能调）
<button type="button" onClick={() => void ctx.settings.open()}>去设置</button>

// 宿主代码：和 config、windows 一样，代码的 inject 和 package.json 的 fuyu.inject 里写 "settings"
export const inject = ["clients", "settings"];
export function apply(ctx) {
  ctx.commands.register("configure", () => ctx.settings.open());
}
```

- 不带参数，只能打开自己的设置：插件 id 由窗口的加载器（窗口代码）或宿主（宿主代码）按调用方填，传进去的参数一概忽略。
- 返回 `Promise<void>`。打开不了时失败，浮屿还在启动时错误码是 `not-ready`。0.3.18-beta.1 起宿主代码里调用不经岛窗口，用户关掉岛也能打开；更老的版本要岛开着，否则报 `not-ready`。
- 插件没有设置项、或还没在运行时，弹窗照常落到「设置」标签，显示对应的提示（「这个插件没有可以改的设置」或「插件运行时，这里才会显示它自己的设置」）。

### 设置表单（`fuyu.config`）能写什么

`fuyu.config` 指向的 JSON 文件是一份 `{ "type": "object", "properties": { … } }`，设置窗口按 `properties` 一项一行画出表单，`ctx.config` 按它校验。每个字段的 `title`、`description` 写成字符串或 `{ "zh-CN": "…", "en": "…" }`。

| 写法 | 画成 | 值 |
|---|---|---|
| `"type": "boolean"` | 开关 | `true` / `false` |
| `"type": "string"` / `"number"` / `"integer"`，可带 `minimum`、`maximum` | 输入框 | 字符串、数字 |
| 加 `"enum": [...]`，可带 `"enumTitles": { "<值>": "显示的名字" }` | 下拉框 | 列表里的一项 |
| `"type": "string", "format": "multiline"` | 多行文本框（`Ctrl/⌘+Enter` 或离开时保存） | 字符串 |
| `"type": "string", "format": "file"` / `"folder"` | 「选择文件…」「选择文件夹…」按钮，用系统对话框选 | 绝对路径，清除后是 `""` |
| `"type": "string", "format": "secret"` | 密码框，只显示「已保存 / 未设置」 | 不进 `config.json`，见下 |
| `"type": "array", "items": { "enum": [...] }` | 一组复选框（多选） | 选中的值，按 `enum` 的顺序 |
| `"type": "array", "items": { "type": "string" }`（或数字） | 可增删的列表，可带 `minItems`、`maxItems` | 数组 |
| `"type": "array", "items": { "type": "object", "properties": { … } }` | 可增删的卡片，每张卡片里是这些字段 | 对象数组 |
| `"type": "object", "properties": { … }` | 一组字段 | 对象 |

- 对象和数组里的字段只能是开关、输入框、下拉框（不能再套数组、对象、文件和密钥）。
- **条件显示**：顶层字段写 `"when": { "<别的字段>": <值> }`，只在那个字段等于这个值（写成数组就是其中之一）时显示，例如 `"when": { "provider": ["openai", "custom"] }`。隐藏的字段值照留。
- **密钥字段**：用户填的值存进系统凭据，名字是 `config.<字段名>`，字段名只能用字母、数字、`.`、`_`、`-`。宿主代码用 `secrets/v1` 读：`ctx.services.get(secretsV1).get({ name: "config.apiKey" })`；它不在 `ctx.config.get()` 的值里，存或清除时 `ctx.config.onChange` 照样触发，收到后重新读。「恢复默认设置」不清密钥。
- **只留在这台电脑的字段**：用户换电脑时，浮屿的配置包和设备同步会带上插件的 `config.json`。路径、命令、程序位置换了电脑就不对，浮屿按字段名（带 `path`、`folder`、`command`、`exe`、`args` 等词）和值（绝对路径）认出来不带走，`format` 是 `"file"` / `"folder"` 的也不带，导入时提醒用户重新填。名字看不出来的，在顶层字段上写 `"localOnly": true`（0.4.1-beta.1 起；更老的浮屿忽略它，照样能用），例如 `"vault": { "type": "string", "localOnly": true }`。没有表单的插件没法声明，给字段起个带 `path`、`command` 的名字就行。
- **服务器地址**：名字带 `url`、`host`、`server`、`endpoint` 等词或值是网址的字段会跟着走，导入时列给用户看；用户在这台电脑上已经给插件存过密钥时，地址要等他确认才换。密钥放 `"format": "secret"` 或 `secrets/v1`，不要写进 `config.json`。
- 0.3.17-beta.6 起才认识 `array`、`object`、`format`、`enumTitles` 和 `when`；用到时把 `engines.fuyu` 提到 `>=0.3.17-beta.6`，更老的浮屿会把这些字段当成不支持的类型。

### 还差一步设置（`ctx.settings.setup()`）

有的插件装完不设置就是空的：天气要选城市，GitHub Issue 要填仓库。插件告诉浮屿「我还差一步」，浮屿就在设置窗口的插件页给它那一行挂「待设置」标记和「去设置」按钮，装完的提示里也带「去设置」；设好后再说一声，标记自己消失。

```ts
// 宿主代码：代码的 inject 和 package.json 的 fuyu.inject 里写 "settings"
export const inject = ["clients", "settings"];
export function apply(ctx) {
  const report = () =>
    ctx.settings.setup?.({ needed: config.city === "", hint: { "zh-CN": "选一个城市", en: "Pick a city" } });
  report();                 // 启动时说一次
  onConfigSaved(report);    // 设置变了再说一次
}

// 窗口代码（岛上、设置窗口都能调），没有宿主部分的插件用它
void ctx.settings.setup?.({ needed: repos.length === 0, hint: "Add a repository" });
```

- `needed`：`true` 是还差一步，其余都当作设好了。只有插件自己知道设没设好：设置存在它自己手里（自己的文件、`fuyu.config` 的表单都一样），浮屿不替它判断，清单里也不用声明。
- `hint`：一句话说差什么，会接在「还差一步：」后面，所以写成「选一个城市」这样的短语。字符串，或按语言给的 `{ "zh-CN": "…", en: "…" }`（缺哪种用另一种）；超过 80 个字符的部分截掉，换行当空格。不写时显示通用的一句。
- 启动时和设置变化时各调一次：后一次覆盖前一次，宿主代码和各窗口的代码报的是同一个状态。插件停用、卸载或出错停下时状态清掉，下次启动再报。
- 标记只在插件运行时显示；关着的插件不显示。不调这个方法的插件和以前完全一样。
- 返回 `Promise<void>`，不用等它。窗口代码里宿主没连上时失败，错误码 `not-ready`。
- 老版本的浮屿没有 `setup`，所以写成 `ctx.settings.setup?.(…)`；宿主代码里 `settings` 写成必需的会让插件在更老的版本上停在「等待」，要兼容就写成可选的（写法同下面 `ctx.island` 的最后一条）。
- 「去设置」打开的是插件详情弹窗的「设置」标签，和 `ctx.settings.open()` 是同一个地方，所以插件要有设置（`fuyu.config` 或 `settings.section/v1`）。

## 五、打开自己的岛页面、收起岛（`ctx.island`）

插件用 `island.page/v1` 注册了岛页面后，可以自己把岛切到这一页，在用户用完时把岛收起来。例如应用启动台：点收起条上的按钮打开启动台页，启动一个应用后收起岛。

```ts
// 窗口代码（岛上、设置窗口、插件独立窗口都能调）
<button type="button" onClick={() => void ctx.island.open()}>打开启动台</button>
<button type="button" onClick={() => void ctx.island.open("launchpad-recent")}>最近用过</button>

async function launch(app) {
  await ctx.host.call("launch", app);
  await ctx.island.collapse();
}

// 宿主代码：代码的 inject 和 package.json 的 fuyu.inject 里写 "island"，只有 open
export const inject = ["commands", "island"];
export function apply(ctx) {
  ctx.commands.register("show", () => ctx.island.open());
}
```

- `open(page?)`：岛在托盘里或贴边藏着时先唤出，再展开、切到这一页、拿到焦点；已经展开在别的页上也直接切过去。用户把岛关掉时（要浮屿 0.3.18-beta.1）临时把岛建起来，打开这一页，收起后再关掉。插件刚被唤醒、页面还没注册完时，岛最多等 8 秒。`page` 是注册 `island.page/v1` 时写的 `id`，不写时打开本插件注册的第一个页面。返回 `Promise<void>`，打开不了时失败，错误码：
  - `not-owner`：`page` 是别的插件或浮屿自己的页面。插件 id 由窗口的加载器（窗口代码）或宿主（宿主代码）按调用方填，插件只能打开自己的页面。
  - `not-found`：本插件没有叫这个 `id` 的页面。
  - `no-page`：本插件现在没有岛页面（没注册，或岛上的那部分加载失败）。
  - `not-ready`：岛窗口还没连上宿主；`timeout`：页面没在 8 秒内加载完，或岛没回答（岛开着等 10 秒，要先建岛等 20 秒）；`bad-params`：`page` 不是非空字符串。
  - `rate-limited`：岛关着，而这个插件一分钟里已经让岛重新出来 3 次。
- `openBuiltin(target)`（`0.3.17-beta.1` 起）：受控跳岛白名单接口，允许桌面组件和第三方插件在用户点击操作时唤出主岛并切到对应内置页；`target` 仅限 `"todo"`、`"calendar"`、`"timer"`、`"agent"`、`"music"`、`"search"`（其他值返回 `bad-params`），同一插件每秒最多调用 1 次（超限返回 `rate-limited`）。
- `collapse()`：只给窗口代码。岛展开着、当前是本插件的页面时收起岛，返回 `true`；岛已经收起、或用户正在看别的页面时什么也不做，返回 `false`，不会关掉用户在看的东西。宿主代码里没有 `collapse`：宿主不知道用户此刻在不在看岛，收起应该跟着用户在插件界面上的操作走；确实需要时，宿主用 `ctx.clients.publish` 通知窗口部分，由窗口代码调。
- 老版本的浮屿没有 `ctx.island`：窗口代码用 `ctx.island?.open` 判断接口在不在；宿主代码把 `island` 写成可选的：代码里 `export const inject = { commands: null, island: { required: false } }`，`package.json` 写进 `fuyu.inject.optional`，没有时 `ctx.island` 是 `undefined`，插件照常启动（官方插件「应用启动台」就是这样写的）。写成必需的（数组里写 `"island"`）时，插件在老版本上会一直停在「等待」。

---

## 六、界面语言（`ctx.locale`）

插件在宿主和各窗口都能通过 `ctx.locale` 读取浮屿设置里选择的界面语言（`"zh-CN"` 或 `"en"`），不用再猜 `navigator.language` 或读 `localStorage["fuyu-locale"]`。用户在浮屿设置切换语言时，主岛、设置窗口和插件独立窗口会立即同步到 `ctx.locale`（内核经 `@fuyu/plugin-base/client` 的 `bindDocumentLocale()` 与 `createPluginLocaleClient()` 实时透传，即使宿主进程正在重连也不会丢失语言状态），宿主在窗口连上之前也能拿到一致的语言。

```tsx
// 窗口代码：推荐封装一个小的 React Hook 订阅 ctx.locale（脚手架模板 src/text.ts 自带）
import { useCallback, useSyncExternalStore } from "react";
import type { Context, LocaleId } from "fuyu-plugin";

export function usePluginLocale(ctx: Context): LocaleId {
  const subscribe = useCallback(
    (notify: () => void) => {
      const off = ctx.locale?.onChange(() => notify());
      return () => {
        if (typeof off === "function") void off();
      };
    },
    [ctx],
  );
  const read = useCallback((): LocaleId => (ctx.locale?.current === "en" ? "en" : "zh-CN"), [ctx]);
  return useSyncExternalStore(subscribe, read, read);
}

// 组件里按当前语言取文案（或直接 ctx.locale.pick(...)）
const locale = usePluginLocale(ctx);
const label = ctx.locale.pick({ "zh-CN": "开始倒计时", en: "Start countdown" });
```

```ts
// 宿主代码：inject 和 package.json 的 fuyu.inject 里写 "locale"（要兼容旧版本可写 optional）
export const inject = ["clients", "locale"];
export function apply(ctx) {
  const title = ctx.locale.pick({ "zh-CN": "定时提醒", en: "Timer Reminder" });
  ctx.locale.onChange((next) => {
    console.log("locale changed to", next);
  });
}
```

- `ctx.locale.current`：当前界面语言，固定为 `"zh-CN"` 或 `"en"`。
- `ctx.locale.onChange(fn)`：监听设置切换语言；返回取消订阅函数，插件停用时也会自动解除。
- `ctx.locale.pick(map)`：按当前语言从 `{ "zh-CN": "…", en: "…" }` 中选文案，缺哪种回退另一种，传入字符串时原样返回（去除首尾空白）。
- **在仓内内置插件或直接使用 `@fuyu/plugin-base` 的 React 宿主里**：可直接从 `@fuyu/plugin-base/client/react` 导入现成的 `usePluginLocale(ctx, fallback?)`（以及从 `@fuyu/plugin-base/client` 导入 `bindDocumentLocale()`、`createPluginLocaleClient()`）。通过 `fuyu-plugin build` 打包的外部插件窗口代码只共享 `react`、`react/jsx-runtime` 和 `fuyu-plugin/ui`，照上面的 10 行 Hook 包装 `ctx.locale` 即可。
- **避免反模式**：不要读取 `localStorage["fuyu-locale"]`，也不要在模块顶层按 `navigator.language` 计算静态 `export const text = ...`（否则用户切换浮屿语言后界面不会更新）；仓内门禁 `pnpm run check:plugins` 会拦截这两种写法。
- 该接口为正式接口（非实验接口）。要兼容旧版本浮屿时，窗口代码可写 `ctx.locale?.current`，宿主代码把 `"locale"` 放进 `fuyu.inject.optional` 并写 `locale: { required: false }`。

---

## 七、在岛上显示进行中的事（`ctx.activities`）

插件在做一件要等一会儿的事（同步、上传、盯着一次构建）时，可以把它当成一条实时活动放到岛上：收起条上一行标题和进度，鼠标移上去看详情，最多 3 个按钮。和本机接口的 `/v1/activities`、`fuyu activity` 命令是同一套活动（见 [本机接口](../features/local-api.md)「实时活动」），按插件分开：id 是插件自己的（别的插件、脚本用同一个 id 也碰不到你的），按钮也只有你自己听得到。2026-12-01 起（C190.2）。

```ts
// 宿主代码：inject 和 package.json 的 fuyu.inject 里写 "activities"
export const inject = ["activities"];
export function apply(ctx) {
  ctx.activities.onPress(({ id, button }) => {
    if (id === "sync" && button === "cancel") controller.abort();
  });

  async function sync(files) {
    await ctx.activities.start("sync", { title: "同步笔记", icon: "sync", progress: 0, buttons: [{ id: "cancel", label: "取消" }] });
    try {
      for (const [index, file] of files.entries()) {
        await upload(file);
        await ctx.activities.update("sync", { progress: (index + 1) / files.length, body: file.name });
      }
      await ctx.activities.end("sync", { title: "笔记已同步" });
    } catch (error) {
      await ctx.activities.end("sync", { state: "failed", title: "同步失败", body: String(error.message ?? error) });
    }
  }
}
```

- `start(id, fields)`：放上岛，要 `title`；这个 id 已经在岛上时就是更新它，返回 `{ activity, created }`。`name`（显示的来源名）不写时用插件的显示名。
- `update(id, fields)`：只改给了的字段。字段：`title`（1–120 字）、`body`（最多 500 字，`null` 或 `""` 清掉）、`name`（最多 40 字）、`progress`（0–1，不知道时 `null`）、`state`（`running`、`waiting`、`success`、`failed`；`waiting` 排在最前并弹提示）、`icon`（`download`、`upload`、`build`、`test`、`deploy`、`sync`、`terminal`、`bell`）、`buttons`（最多 3 个 `{ id, label }`，`id` 是 1–32 个小写字母、数字、`-`、`_`，`label` 1–24 字；`[]` 去掉）。写错的字段回 `bad-params`，错误信息里有字段名。
- `end(id, fields?)`：标成 `success`（默认，进度到 1）或 `failed`，去掉按钮，10 秒后离开岛。
- `remove(id)`：马上拿掉；不在岛上的 id 返回 `{ removed: false }`。一小时没更新的活动自己消失。
- `onPress(listener)`：用户点了本插件活动上的按钮时收到 `{ id, button }`，插件停用时自动解除。点按钮不会改活动本身，要显示「已取消」就自己 `update` 或 `end`。
- `list()`：本插件现在在岛上的活动。
- id 是 1–64 个字母、数字、`-`、`_`、`.`。每个插件同时最多 8 条（第 9 条 `start` 回 `limit`），每分钟最多 300 次更新（超了也回 `limit`），所以只在进度真的变了时更新。
- 浮屿设置里关了「消息」时调用回 `not-ready`。用户在插件通知开关里关了本插件的通知，它的活动也不显示（调用照常成功）。插件停用、浮屿重启插件宿主时，它的活动都从岛上拿掉。
- 只有宿主代码能用。窗口里的按钮要放活动时，经自己宿主部分的 `ctx.clients.handle` 转过去。老版本的浮屿没有 `ctx.activities`：把 `activities` 写进 `fuyu.inject.optional`，代码里写 `activities: { required: false }`，用前判断 `ctx.activities` 在不在。

## 八、给 AI 代理提供工具（`ctx.mcp`）

插件可以把自己的能力做成工具，交给 Claude Code、Codex、Cursor 这类 AI 代理调用：用户在设置 → 本机接口里把浮屿配给代理后，代理经 `fuyu mcp` 看到浮屿自己的工具，也看到各插件注册的工具（见 [本机接口](../features/local-api.md)「插件提供的工具」）。2026-12-01 起（C190.6）。

**从 0.4.2-beta.1 起才真的对装进来的插件生效**：更早的版本里，市场插件、开发插件和手动信任的插件登记了也不会出现在代理的工具列表里（C327）。同时起：第三方插件的工具默认关，用户在设置 → 本机接口里逐个打开；官方插件的默认开。开发中的插件也算第三方，自己测的时候先去打开。`fuyu.inject` 里写了 `mcp` 的插件，安装确认和插件详情会写明「给 AI 代理提供工具」。

```ts
// 宿主代码：inject 和 package.json 的 fuyu.inject 里写 "mcp"
export const inject = ["mcp"];
export function apply(ctx) {
  ctx.mcp.tool(
    "forecast",
    {
      title: { "zh-CN": "天气预报", en: "Forecast" },
      description: "Weather forecast for a city for the next 3 days. Use it when the user asks about the weather.",
      inputSchema: { type: "object", required: ["city"], properties: { city: { type: "string", description: "City name" } } },
      readOnly: true,
    },
    async ({ city }) => {
      if (typeof city !== "string" || city.trim() === "") throw new Error("city is required");
      const days = await fetchForecast(city);
      return days.map((day) => `${day.date}: ${day.summary}, ${day.low}-${day.high}°C`).join("\n");
    },
  );
}
```

- 代理看到的名字是 `<插件 id>-<12 位标记>__<工具名>`，插件 id 转成小写字母、数字和 `_`，标记由完整 id 算出来，同一个插件一直不变；官方插件没有标记，例如 `@fuyu/weather` 的 `forecast` 是 `fuyu_weather__forecast`。
- `name`：1–40 个小写字母、数字或 `_`，以字母开头，同一个插件里不重复；每个插件最多 16 个工具。
- `description`（必填，最多 1000 字）：写清做什么、什么时候该用，代理靠它挑工具，用英文写效果最好。代理读到的前面会加上 `[From the Fuyu plugin "<显示名>" (<插件 id>)]`；控制字符和看不见的字符会去掉，换行变成空格（参数说明里的也一样）。`title` 是设置里显示的名字，字符串或分语言。
- `inputSchema`：参数的 JSON Schema，`type` 必须是 `"object"`，转成 JSON 后最多 6000 字、32 层；不写就是没有参数。`title`、`description`、`$comment` 会清理并截到 500 字；其余文字和参数名原样交给代理，不能有控制字符和看不见的字符（换行、制表符、表情和连字里的连接符可以），每段最多 500 字、参数名最多 80 字。不合要求的工具不登记，日志里有一条 `ctx.mcp.tool(名字): inputSchema.… ` 开头的错误写明是哪一处，插件照常运行。代理什么都可能传，处理函数里自己检查。
- `readOnly: true` 表示只读不改。只有官方插件的会转告代理：有的代理看到只读就不问用户，第三方自称的不能作数。
- 处理函数收到参数对象，返回字符串就原样交给代理，返回别的值转成 JSON，什么都不返回是「Done.」，最多 10 万字。抛出错误时代理收到一次失败的调用和错误信息。一次调用最多 120 秒。第二个参数 `{ signal }`（0.4.2-beta.1 起，老版本没有，写成 `(args, call) => …` 再用 `call?.signal`）在代理取消、超时或插件停用时触发，拿它停掉手上的请求；代理那边不等处理函数，马上收到结果。
- `tool()` 返回撤销函数；插件停用时它注册的工具自动撤掉。代理一般只在启动时读一次工具列表，所以运行中新注册的工具要等代理重开才看得到。
- 用户能在设置 → 本机接口「插件提供的工具」里逐个开关；本机接口关着时所有插件工具都调不了。
- 只有宿主代码能用。老版本的浮屿没有 `ctx.mcp`：把 `mcp` 写进 `fuyu.inject.optional`，代码里写 `mcp: { required: false }`，用前判断 `ctx.mcp` 在不在。

## 九、界面组件（`fuyu-plugin/ui`）

浮屿把自己的控件分给插件的窗口代码用，和 React 一样只有一份，不打进插件包，所以样子和岛上一致，深浅色都对（2026-12-03 起，E88.3.8）。最早是下表前八个；弹层、菜单、对话框、提示、标签页、多行输入、滑块、复选框和 `FuyuPortal` 是 0.3.17 起加的（E119.9），用到它们要把 `engines.fuyu` 的下限写到 `>=0.3.17`：老版本的浮屿没有这些名字，窗口代码会加载失败。容器 `Surface` 是 0.4.1-beta.2 起加的（E139），下限写到 `>=0.4.1-beta.2`。

```tsx
import { Button, EmptyState, ListRow, SegmentedControl, Select, Spinner, Switch, TextInput } from "fuyu-plugin/ui";

function Settings({ city, setCity, rain, setRain }) {
  return (
    <>
      <TextInput label="城市" value={city} onChange={setCity} onSubmit={save} />
      <Switch label="下雨提醒" checked={rain} onChange={setRain} />
      <Button variant="primary" onClick={save}>保存</Button>
    </>
  );
}
```

| 组件 | 主要属性 | 说明 |
|---|---|---|
| `Button` | `variant`（`primary`、`secondary`、`ghost`、`danger`，默认 `secondary`）、`size`（`sm`、`md`）、`icon`、`disabled`、`type`、`title`、`ariaLabel`、`pressed`、`onClick` | 主操作用 `primary`，删除用 `danger`；只有图标的按钮给 `ariaLabel`；给了 `pressed` 就是开关式按钮，读屏读出按下没有 |
| `ListRow` | `title`、`subtitle`、`icon`、`trailing`（行尾的数字、开关或按钮）、`selected`、`disabled`、`onClick` | 有 `onClick` 时是按钮，Tab 能到、回车和空格能按 |
| `Switch` | `checked`、`onChange`、`label`、`disabled` | 读屏读作开关；窄页面里长标签会折行 |
| `TextInput` | `value`、`onChange`、`onSubmit`、`onCompositionStart`、`onCompositionEnd`、`label`、`ariaLabel`、`placeholder`、`type`、`disabled`、`autoFocus` | 标签和输入框关联好，没有可见标签时给 `ariaLabel`；输入法选字时按回车不会触发 `onSubmit`；`onChange` 的第二个参数 `{ composing }` 说还在不在选字，搜索可以等选完再查，`onCompositionEnd` 带选完的文字 |
| `Select` | `value`、`options`（`{ value, label?, disabled? }`，`label` 是纯文字，不写就显示 `value`）、`onChange(value)`、`label` 或 `ariaLabel`、`size`、`disabled` | 下拉框：系统自己的下拉列表，插槽再小也不会被截掉，跟着岛的深浅色，键盘和读屏照系统的来；有可见标题用 `label`，没有就给 `ariaLabel` |
| `SegmentedControl` | `value`、`options`（`{ value, label?, icon?, ariaLabel?, disabled? }`，只有图标的段给 `ariaLabel`）、`onChange(value)`、`ariaLabel`（整组的名字）、`size`、`disabled` | 分段选择，放两到五个短选项：方向键、Home、End 换选中的段，跳过停用的、首尾相接；只有选中的那段在 Tab 顺序里；长文字收成省略号 |
| `EmptyState` | `icon`、`title`、`description`、`action` | 列表为空时放的占位 |
| `Spinner` | `label`、`size` | 加载中，`label` 给读屏读；系统开了「减少动态效果」时不转 |
| `Popover` | `trigger`（打开它的按钮）、`children`、`open` 和 `onOpenChange`（自己管开关时给，不给就自己开关）、`defaultOpen`、`placement`（`bottom-start` 默认，另有 `bottom`、`bottom-end`、`top-start`、`top`、`top-end`，放不下自动翻到另一边）、`ariaLabel` | 贴着按钮弹出的面板，画在插槽外面，不被岛的圆角和滚动区截掉；打开后焦点进到里面，按 Esc、点外面或 Tab 出去就关，Esc 关后焦点回到按钮；按钮自动带上 `aria-haspopup`、`aria-expanded`、`aria-controls` |
| `Menu` | `trigger`、`items`、`onSelect(id, item)`、`placement`、`ariaLabel` | 菜单，画在插槽外面。`items` 每项 `{ id, label, icon?, hint?, disabled?, danger?, kind?, checked? }`，`kind` 写 `radio` 或 `checkbox` 就是单选或复选项，`checked` 时前面打勾；`{ type: "separator" }` 是分隔线，`{ type: "label", label }` 是小标题。点按钮或在按钮上按上下键打开；上下键、Home、End、首字在项之间走，跳过停用的；回车或空格选中，Esc 或 Tab 关上，焦点回到按钮 |
| `Dialog` | `open`、`onClose`、`title`、`description`、`children`、`actions`（底部的按钮）、`ariaLabel`（没有 `title` 时给）、`dismissible`（默认 `true`）、`size`（`sm`、`md`） | 盖住整个窗口的对话框。焦点先到带 `autoFocus` 的控件，没有就到第一个控件，开着时 Tab 出不去；Esc 和点遮罩调 `onClose`（`dismissible: false` 时不调）；关上后焦点回到打开前的地方 |
| `Toast` | `message`、`description`、`tone`（`info`、`success`、`warning`、`danger`）、`duration`（毫秒，默认 4000，`0` 不自动关）、`action`（`{ label, onClick }`）、`onClose`、`open` | 窗口底部的一条提示，几条叠成一列；鼠标停在上面或焦点在里面时不计时；`warning`、`danger` 立刻读出（`role="alert"`），别的读作 `status`；给了 `onClose` 才有关闭按钮。用 `useToast()` 最省事，见下面的例子 |
| `Tabs` | `value`、`tabs`（`{ value, label?, icon?, ariaLabel?, disabled?, panel? }`）、`onChange(value)`、`ariaLabel`、`size`、`panelClassName` | 标签页：方向键、Home、End 换标签，跳过停用的，只有选中的在 Tab 顺序里；给了 `panel` 就在下面的 `tabpanel` 里显示选中那项的内容，不给就只画标签、内容自己放；标签太多时横向滚动，不折行 |
| `Textarea` | `value`、`onChange(value, { composing })`、`onSubmit`、`label` 或 `ariaLabel`、`placeholder`、`rows`（默认 3）、`maxLength`、`disabled`、`autoFocus` | 多行输入：回车换行，Ctrl+Enter（Mac 上 Cmd+Enter）交出内容，输入法选字时不算；给了 `maxLength` 下面显示「已输入/上限」 |
| `Slider` | `value`、`onChange(value)`、`min`（默认 0）、`max`（默认 100）、`step`（默认 1）、`label` 或 `ariaLabel`、`valueText(value)`、`showValue`、`disabled` | 滑块，用的是系统的 range：方向键、Page Up、Page Down、Home、End 都能调；`valueText` 把数字说成话（如 `50%`），读屏和 `showValue` 显示的数都用它 |
| `Checkbox` | `checked`、`onChange(checked)`、`indeterminate`、`label`、`description`、`ariaLabel`、`disabled` | 复选框：整行都能点，空格勾选；`indeterminate` 显示一道横线，读屏读作部分选中；`description` 是标题下的小字，也做读屏描述 |
| `FuyuPortal` | `children`、`layer`（写 `toast` 就排进底部提示区） | 把内容画到插槽外面、整个窗口最上层：带着插槽的主题变量、深浅色和 React context，岛缩放时跟着缩放。上面的弹层、菜单、对话框和提示都走它；自己画浮层时用它包一层，再用 `position: fixed` 定位 |
| `Surface` | `variant`（`card`、`frosted`、`glass`、`outline`，默认 `card`）、`ariaLabel`、`id`、`ref`、`className`、`style`、`children`，以及 `data-*`、`aria-*` | 带现成外观的容器，深浅色跟着岛走，见下面「容器预设」；给了 `ariaLabel`、`aria-label` 或 `aria-labelledby` 读屏读作一组 |

弹层、菜单、对话框和提示的写法：

```tsx
import { Button, Checkbox, Dialog, Menu, Popover, useToast } from "fuyu-plugin/ui";

function CityBar({ city, onRemove }) {
  const [asking, setAsking] = useState(false);
  const toast = useToast();
  return (
    <>
      <Popover trigger={<Button size="sm">筛选</Button>} ariaLabel="筛选天气">
        <Checkbox label="只看下雨" checked={rainOnly} onChange={setRainOnly} />
      </Popover>
      <Menu
        trigger={<Button size="sm" icon={<MoreIcon />} ariaLabel="更多" />}
        ariaLabel="更多操作"
        items={[
          { id: "rename", label: "重命名" },
          { type: "separator" },
          { id: "remove", label: "移除城市", danger: true },
        ]}
        onSelect={(id) => (id === "remove" ? setAsking(true) : rename())}
      />
      <Dialog
        open={asking}
        onClose={() => setAsking(false)}
        title={`删除${city}？`}
        description="删掉以后岛上不再显示这座城市的天气。"
        actions={
          <>
            <Button onClick={() => setAsking(false)}>取消</Button>
            <Button variant="danger" onClick={() => (onRemove(), setAsking(false), toast.show("已删除", { tone: "success" }))}>删除</Button>
          </>
        }
      />
      {toast.toasts}
    </>
  );
}
```

- 窗口代码不能 `import "react-dom"`（`build` 会报错），所以插件自己用不了 `createPortal`；要把东西画出插槽就用 `FuyuPortal`，或者直接用上面这几个已经走它的组件。
- 弹层画在插槽外面，但出不了浮屿的窗口：岛收起时窗口只有岛那么大，弹层要放得下，就在展开页里用。
- 桌面组件（`desktop.widget/v1`）里的弹层画在整块桌面画布上，不受卡片大小和圆角裁剪（0.3.17-beta.6 起，#1950）。桌面画布平时只有卡片接鼠标、别处穿透到桌面，浮屿把弹层也算进能点的区域：`Popover`、`Menu`、`Dialog` 开着时整块画布先接住点击，点外面先关掉弹层；用 `FuyuPortal` 自己画的浮层只算它最外层的元素，桌面其余地方照常穿透。右键菜单这样做：卡片内容上接 `onContextMenu`，`event.preventDefault()` 后记下 `clientX` / `clientY`，用 `FuyuPortal` 包一个 `position: fixed` 的菜单画在那里，最外层元素写 `data-fuyu-hit-overlay="capture"`，开着时点画布任何地方都先到你这里（自己在 `document` 上听 `pointerdown` 关掉它）；只写 `data-fuyu-hit-overlay` 就只有它自己那块能点。卡片自己的裁剪不变：直接画在卡片里、不走 `FuyuPortal` 的东西超出卡片照样被裁。
- `useToast()` 返回 `{ show(message, options?), dismiss(id), toasts }`，把 `toasts` 放进组件里任何地方都行，提示自己出现在窗口底部。
- 提示的关闭按钮按页面语言读「关闭」或「Close」；别的文字都是你传进来的，自己做中英文。

- 每个组件都收 `className`，用来补自己的布局。组件的类名以 `fuyu-ui-` 开头，颜色只取[插槽主题变量](#插槽主题变量slot_theme)，自己写的样式也只用 `--fuyu-plugin-*`，别去改 `fuyu-ui-` 的规则。
- 若插件的展开岛页面需要就地切换布局、排序或展示方式，请遵循[岛内视图与风格切换控件规范](../design/view-controls.md)：顶栏右侧、动作按钮之前放至多 1 个常驻视图胶囊（`24px` 最小热区、`@container (max-width: 440px)` 折叠为 `图标 + ▾`、`role="menu"` + `menuitemradio`/`menuitemcheckbox` + `aria-checked`，禁止用 `disabled` 表示选中）。标准胶囊 CSS 模板可由 `fuyu-plugin/protocol`（仓内 `@fuyu/plugin-base/tokens`）的 `pluginViewPillCss(selector?)` 生成，官方示范见 `plugins/v3/official/stock`。
- 属性和说明以 `fuyu-plugin/ui` 的类型为准，编辑器里悬停能看到。
- 2026-12-04 起是正式接口：不用在 `fuyu.experimental` 里写 `"ui/v1"`，写了的 `fuyu-plugin check` 会提示删掉，市场照收。
- `fuyu-plugin preview`、`shots` 和市场的试用包会把组件和样式一起打进页面，不装浮屿也能看到。
- 宿主代码用不了，它只给窗口代码。

### 容器预设（`Surface`）

不想自己画卡片外壳时用 `Surface`（要浮屿 0.4.1-beta.2）：

```tsx
import { Surface } from "fuyu-plugin/ui";

<Surface variant="frosted">今天有雨</Surface>
<Surface variant="glass" className="my-weather-hero" style={{ "--fuyu-surface-radius": "20px" }}>18°</Surface>
```

| `variant` | 样子 | 什么时候用 |
|---|---|---|
| `card`（默认） | 不透明的卡片，细边框加一点阴影 | 大多数内容；放在哪里都看得清 |
| `frosted` | 磨砂玻璃：透一点，后面模糊得多 | 想透出后面的颜色，又有不少字 |
| `glass` | 液态玻璃：透得多，上沿有高光 | 字少、字大的展示块 |
| `outline` | 只有一圈边，不填底 | 在纯色底上分块；字直接落在后面，别放在图片或壁纸上 |

桌面组件外观里的 `card`、`glass` 和这里的同名预设是同一类外观（那边是浮屿给整张卡片画的，画法不完全一样），`frameless`（透明无框）相当于不用 `Surface`。

改外观写下面这些变量，写在容器上、自己的类名里、或包着它的元素上都行。它们会传给同一个插槽里的里层容器：里层要不一样就再写一遍，要恢复预设就写 `initial`。传不进别的插槽，你开放的插槽里别的插件放的 `Surface` 不受影响。

| 变量 | 改什么 | 可以写的值 |
|---|---|---|
| `--fuyu-surface-background` | 底色 | 任何 `background` 的值，含渐变和图片 |
| `--fuyu-surface-border` | 边框颜色 | 颜色；不要边框写 `transparent` |
| `--fuyu-surface-radius` | 圆角（默认 12px） | 带单位的长度，如 `"18px"`；写数字类型检查会报错 |
| `--fuyu-surface-shadow` | 阴影和液态玻璃的高光 | 任何 `box-shadow` 的值；不要阴影写 `none` |
| `--fuyu-surface-padding` | 内边距（默认 12px） | 带单位的长度，可以写几个值，如 `"0 8px"` |

- 颜色照旧用 `--fuyu-plugin-*` 令牌或 `light-dark(浅, 深)`，两套都要看得清。换了底色，上面这些「看得清」的保证就由你负责，降低透明度时浮屿也不会替你换掉。
- 系统开了「降低透明度」（Windows 的「透明效果」关掉）或「提高对比度」，两种玻璃自动换成不透明的底、不再模糊。Mac 的网页内核认不出「减弱透明度」，在 Mac 上只有「增强对比度」会触发。
- 模糊的是同一个页面里、容器后面的内容。透明无框的桌面组件后面是系统桌面，浮屿的页面看不到它，两种玻璃只剩半透明的底色；玻璃里再放玻璃，里层也换成几乎不透明的底。
- 模糊要占显卡，一屏放一两块就好；列表的每一行用 `ListRow` 或 `card`，别每行一块玻璃。预设没有动画，也别给玻璃容器加改变大小或位置的常驻动画。
- 两种玻璃的底色按最坏情况（后面纯黑或纯白、一点没模糊）定：直接写在玻璃上时，正文对比度不低于 4.5，次要、更淡的文字和状态色不低于 3。液态玻璃里再放自带浅底的控件（危险按钮、悬停的列表行、`-soft` 底色）时会略低一点，这类内容多就用 `card` 或 `frosted`。`outline` 没有底色，没有这个保证。
- `id`、`ref`、`data-*`、`aria-*` 会转到容器的元素上，别的属性和事件不转。要整块能点，在里面放 `Button` 或 `ListRow`。
- 透明无框的桌面组件会裁掉超出卡片的内容。容器铺满卡片时去掉阴影，不然四个角外会露出灰边；要能按住内容拖动，加上 `data-fuyu-drag-handle`：

  ```tsx
  <Surface data-fuyu-drag-handle style={{ height: "100%", "--fuyu-surface-shadow": "none" }}>18°</Surface>
  ```

- 收起条（`island.collapsed/v1`）最矮只有 30px，放不下默认内边距。那里一般不用容器；要用就写 `"--fuyu-surface-padding": "0 8px"`。
- 完全想自己画就别用 `Surface`，普通的 `div` 加自己的类名就行。

## 十、登录账号（`accounts/v1`）

插件要用到用户在某个网站上的账号（日历、GitHub、Notion……）时，用 `accounts/v1` 在系统浏览器里登录，不用自己做登录流程（2026-12-03 起，E88.3.7）。Google 日历、GitHub 两家的真实账号验证还在排期，碰到问题欢迎反馈。登录得到的凭据存在系统凭据里，插件拿不到；要调那个网站的接口就用 `request()`，浮屿带上授权替插件发出去，只把回应交回来。

```json
"fuyu": {
  "inject": { "optional": ["accounts/v1"] },
  "network": ["auth.example.com", "api.example.com"]
}
```

```ts
import { accountsV1 } from "fuyu-plugin/services";

const PROVIDER = {
  authorizeUrl: "https://auth.example.com/oauth/authorize",
  exchangeUrl: "https://auth.example.com/oauth/token",
  clientId: "your-client-id",
  scopes: ["read"],
};

export default function apply(ctx) {
  const accounts = ctx.services.get(accountsV1);
  async function profile() {
    const { signedIn } = await accounts.status();
    if (!signedIn) await accounts.signIn({ provider: PROVIDER });
    const res = await accounts.request({ url: "https://api.example.com/me" });
    return res.status === 200 ? JSON.parse(res.body) : null;
  }
}
```

| 方法 | 返回 | 说明 |
|---|---|---|
| `signIn({ provider, account? })` | `AccountStatus` | 用系统浏览器打开供应商的登录页（授权码流程，带 PKCE 和 `state`），在本机一个随机端口等回调，最多等 5 分钟 |
| `status({ account? })` | `AccountStatus` | 登没登录、什么时候要续期、拿到了哪些权限 |
| `request({ account?, url, method?, headers?, body? })` | `{ status, contentType, body }` | 以这个账号的身份发请求：只发 `https`，方法 `GET`、`POST`、`PUT`、`PATCH`、`DELETE`；插件自己给的 `Authorization` 头会被换掉；两分钟内要过期的先续期 |
| `signOut({ account? })` | `AccountStatus` | 删掉这个账号的凭据 |

- `provider`：`authorizeUrl`（登录页）、`exchangeUrl`（换凭据和续期的地址）、`clientId`，可选 `scopes`、`extraParams`（登录页额外的参数，如 `{ prompt: "consent" }`），两个地址都要 `https`。浮屿什么供应商都不内置。
- 在供应商那边注册应用时，回调地址是 `http://127.0.0.1:<随机端口>/callback`，要选允许本机回调的应用类型（桌面、原生应用一类）。浮屿不发 client secret，只支持用 PKCE 的公开客户端。
- **必须给 client secret 的供应商**（如 GitHub 的 OAuth App）：secret 不能写进插件，装到用户电脑上就等于公开了。作者自己架一个很小的中转，只做换凭据这一步：`exchangeUrl` 填中转的地址，中转收到浮屿发来的表单（`grant_type`、`code` 或 `refresh_token`、`code_verifier`、`redirect_uri`、`client_id`）后补上自己保管的 `client_secret`，原样转给供应商的换凭据地址，把供应商的 JSON 回应原样回给浮屿；`authorizeUrl` 照旧是供应商的登录页。中转只转发不存凭据，用 HTTPS，主机写进 `fuyu.network`。Google 的「桌面应用」类型带 PKCE 时不用中转。
- `AccountStatus` 是 `{ account, signedIn, expiresAt, scopes }`：`expiresAt` 是要续期的时刻（毫秒），不知道时是 `null`。一个插件可以登几个账号，用 `account` 区分，不写就是 `"default"`。
- 登录页、换凭据的地址和 `request` 的地址，它们的主机都要写进 `fuyu.network`（`*.example.com` 包括子域名），否则回 `forbidden`。`fuyu-plugin check` 在用了 `accounts/v1` 而 `fuyu.network` 是空的时候提醒 `accounts-network`；代码里写死的网址主机没列上的，照常提醒 `undeclared-domain`。
- 只有宿主代码能用，窗口代码调用回 `forbidden`，要登录就让窗口去问自己的宿主部分。
- 事件 `changed`（浮屿 0.3.17-beta.6 起）：`{ account, signedIn, reason }`，`reason` 是 `signed-in`（`signIn` 成功后）、`signed-out`（`signOut` 后）或 `expired`（`request` 续期失败，同一个账号只发一次，到再次登录或退出为止）。它只发给登录的那个插件的宿主代码，窗口和别的插件都收不到：别的插件不能知道谁登录了哪里。
- 不用写进 `fuyu.experimental`：2026-12-03 起它不再是实验接口，市场照常收用它的插件。之前写了的要删掉，市场不收 `fuyu.experimental` 不为空的版本；`fuyu-plugin check` 遇到这种已经不是实验接口的名字会提醒 `not-experimental`。

出错时的 `code`：

| `code` | 什么时候 | 怎么办 |
|---|---|---|
| `signed-out` | 这个账号没登录 | 先 `signIn` |
| `expired` | 续期失败 | 请用户重新登录 |
| `forbidden` | 窗口代码调用，或主机不在 `fuyu.network` 里 | 改由宿主代码调，把主机写进清单 |
| `busy` | 已经有一个登录在等浏览器 | 等那个结束 |
| `cancelled` | 5 分钟没登录完，或用户在供应商那边拒绝了 | 让用户再点一次登录 |
| `refused` | 供应商不肯用授权码换凭据 | 查 `clientId`、`exchangeUrl` 和回调地址的注册 |
| `bad-params` | 参数不对 | 照上表改 |

类型 `OAuthProvider`、`AccountStatus`、`AccountRequest`、`AccountResponse` 从 `fuyu-plugin/services` 导入。

---

## 十一、独立窗口（`ctx.windows`）

宿主代码用 `ctx.windows` 开岛外的独立窗口（0.3.16-beta.2 起转正，之前是实验接口 `windows/v1`）。窗口里显示什么由界面代码往 `plugin-window.view/v1` 插槽注册，`meta.windowId` 对上 `create` 时的 `id`。宿主代码的 `inject` 和 `package.json` 的 `fuyu.inject` 里写 `"windows"`；受限插件拿不到（见[清单和安装包](package.md)）。

| 方法 | 说明 |
|---|---|
| `create(spec)` | 开一个窗口，返回它的状态。`spec`：`id`（必填，插件内唯一）、`title`、`kind`（`overlay` 默认，带标题条、打开时拿焦点、进任务栏；`widget` 不拿焦点、不进任务栏）、`layer`（`"normal"` 默认，按 `Win+D` 会随系统行为被收起；`"desktop"` 附着在桌面壁纸之上、普通窗口之下，不抢焦点、与 `alwaysOnTop: true` 互斥，用于常驻桌面）、`width` / `height`（默认 360 × 280，48–4096）、`x` / `y`（不写由浮屿摆）、`alwaysOnTop`、`clickThrough`、`resizable`、`visible`（默认 `true`） |
| `update(id, patch)` | 改标题、层级（`layer`）、大小、位置、置顶、点击穿透、能否缩放、显隐 |
| `show(id)`、`hide(id)`、`focus(id)`、`close(id)` | 显示、隐藏、拿焦点、关掉；`close` 返回 `{ closed }` |
| `list()` | 本插件开着的窗口 |
| `onEvent(listener)` | 窗口事件 `{ windowId, type, … }`：`focused`、`moved`（带 `x`、`y`）、`resized`（带 `width`、`height`）、`closed`（用户关掉了）、`suppressed`（桌面层总开关切换，带 `suppressed: boolean`）、`restored`（插件重新启动后领回了上次开的窗口，这时它又出现在 `list()` 里，窗口当前的 `focused` 和 `pointer` 也会各补发一次，和 `restored` 不分先后；2026-12-22 起）、`pointer`（鼠标进出窗口，带 `inside: boolean`；只有 Mac 会发，2026-12-22 起，见下）；用户拖动、缩放后的位置大小会记下 |

- **没有焦点时的鼠标悬停（Mac）**：Mac 上窗口没有焦点时，页面收不到鼠标移动，`mouseenter` 和 `:hover` 都不生效。要在这时响应悬停，用 `pointer` 事件：停留约 50 毫秒后发一次 `inside: true`，离开时发 `inside: false`，在窗口里移动不发。窗口隐藏、鼠标穿透或被别的窗口盖住时不算进入，已经在里面的会收到离开。它说的是整个窗口，不带位置。Windows 的页面本来就收得到悬停，不发这个事件。
- 每个插件最多同时开 8 个，全部插件合计 24 个，超了报 `limit`。插件停用、卸载、收回信任、因出错被暂停或空闲卸载时，它开的窗口都会关掉。
- **宿主重启后的旧窗口**：浮屿重启插件宿主时，窗口留在原处，`apply` 再跑一次。同一个版本用同一个 `id` 再 `create`，接着用留下的那个窗口。没有再 `create` 的旧窗口这样处理：
  - 插件启动时自己开过窗的，以它开的为准，其余旧窗口关掉。
  - 启动时没开窗的，旧窗口全部还给插件，`list()` 里能看到。之后 20 秒内又用新 `id` 开窗，还没用 `update`、`show`、`hide`、`focus` 碰过的旧窗口关掉。
  - 这样关掉的窗口不发 `closed` 事件。想让窗口留住，请用固定的 `id`，不要每次启动随机生成。
  - 写了 `activation`、重启后还没启动的插件，和不再受信任的插件，旧窗口在新宿主就绪时就关掉。
  - 窗口页面不重新加载，界面代码的 `apply` 在同一个页面里再跑一次。`setInterval`、`addEventListener` 这类要用 `ctx.effect` 登记并返回清理函数，否则每重启一次就多一份。只放在组件里、没保存的界面状态会丢。
- **坐标空间与多屏混合缩放**：`x`、`y`、`width`、`height`（以及 `moved` / `resized` 事件）均使用浮屿的逻辑坐标空间：
  - **单屏、同缩放多屏与 macOS**：与以前完全一致——单屏与所有屏幕缩放相同的多屏下每块屏坐标严格等于 `物理像素 ÷ scaleFactor`，macOS 上沿用系统点坐标。
  - **Windows 混合缩放多屏**：以主显示器为根，沿物理邻接边把各屏逻辑矩形（`物理宽高 ÷ 该屏 scaleFactor`）拼接，保证任意两块屏的逻辑矩形互不相交、共享整条物理邻接边的屏幕之间跨屏拖动逻辑坐标连续不跳；边不齐形成的多屏逻辑外包框内空隙坐标会吸附到最近显示器的物理边界（不会落到屏外），外包框之外的屏外坐标保持线性外推。窗口物理尺寸始终以系统实际分配给该窗口的 DPI 为准，宿主记住插件设定的逻辑宽高，跨屏 DPI 变化引起的系统缩放不会改写这份逻辑宽高（仅在插件调 `update` 传入尺寸，或用户拖动 `resizable: true` 窗口边框时改变）。`resized` 事件方面：Windows 上若此次变化未改写宿主逻辑宽高（如 `resizable: false`、程序 `update` 或跨屏 DPI 切换，除 `0×0` 最小化外），仍照常发出事件并带宿主记住的逻辑宽高；用户拖边缩放 `resizable: true` 窗口时带按实际窗口 DPI 换算后的新逻辑宽高；macOS 上则沿用系统窗口尺寸除以窗口 `scaleFactor` 回写并发出。
  - **跨屏定位与旧位置兼容**：要把窗口放到指定副屏或光标附近，优先在 `create` / `update` 里传 `displayId` 或 `anchor`（如 `"cursor"`），不要自行把 `system-control/v1` 的 `displays()` 物理原点除以 `scaleFactor` 来拼跨屏坐标。单屏与同缩放多屏下旧版保存的 `x` / `y` 完全兼容；混合缩放多屏下，此前按旧公式保存的副屏坐标若落在新的逻辑空间之外，仍会按最近显示器线性换算，建议同时记录 `displayId` 并在收到 `moved` 事件后更新已存坐标。
- **层级与 Win+D / 总开关**：普通层级（`layer: "normal"`）窗口在 Windows 上按 `Win+D`、`Win+M` 会被系统收起，属于系统默认行为；要常驻桌面的窗口请设 `layer: "desktop"`。桌面层窗口会纳入浮屿的桌面层巡检与桌面宿主迁移重挂（在 `Win+D`、`Win+M`、壁纸或虚拟桌面切换后留在桌面）。从未用过「桌面组件」的用户，插件的 `layer: "desktop"` 窗口默认照常显示；只有用户主动关掉「设置 › 通用 › 桌面上显示什么 › 桌面组件」总开关（或在「设置 › 外观 › 桌面组件」关闭 / 停用内置「桌面组件」功能）时，插件桌面层窗口才会一并隐藏，重新打开后自动恢复（保留插件自身的逻辑显隐）。被总开关藏起来时，`ctx.windows.create()`、`update()`、`show()` 的返回值与 `ctx.windows.list()` 里该窗口带有只读的 `suppressed: true`（`visible` 仍表示插件自己的逻辑可见），总开关变化时还会收到 `{ windowId, type: "suppressed", suppressed: boolean }` 事件；插件可据此提示用户在「设置 › 通用 › 桌面上显示什么 › 桌面组件」（或「设置 › 外观 › 桌面组件」）里重新打开。
- 用户可以在插件的管理页给每个插件设护栏：禁止置顶、禁止点击穿透、隐藏全部窗口（服务 `plugin-windows/v1`）。护栏开着时对应的请求照收不报错，只是不生效，所以别靠置顶或穿透实现必需的功能。

## 十二、托盘卡片（`ctx.tray`，`tray-menu.card/v1`）

在托盘卡片（Mac 是菜单栏卡片）里放一张状态卡片：番茄钟还剩多久、下一个日程、下载进度。**浮屿把卡片存起来，托盘窗口只画，不执行任何插件代码**，所以用户点开托盘卡片时没有东西要加载。0.3.18-beta.1 起。

1. `package.json` 的 `fuyu.slots` 写 `"tray-menu.card/v1"`，`fuyu.inject` 写 `tray`（只在宿主代码里用）。
2. 宿主代码里 `ctx.tray.card.set(card)` 放上或换掉卡片，`ctx.tray.card.clear()` 撤下；插件停用时浮屿自己撤。

```js
export const inject = ["tray"];

export function apply(ctx) {
  ctx.tray.card.set({ kind: "status", title: "专注", value: "12:30", caption: "第 2 轮", tone: "accent" });
}
```

按钮写成 `{ kind: "controls", controls: [{ kind: "button", id: "start", label: "开始", command: "start" }] }`，`command` 是你在 `fuyu.commands` 里声明、用 `ctx.commands.register` 注册的命令。

| `kind` | 字段 | 画成 |
|---|---|---|
| `status` | `title?`、`value`（必填，40 字内）、`caption?`、`tone?`（`neutral`、`accent`、`success`、`warning`、`danger`） | 一行大字加一行小字 |
| `list` | `title?`、`items`（前 5 条）：`{ id, title, caption?, action?: { command, label } }` | 每条一行，带 `action` 的右边有个按钮 |
| `controls` | `title?`、`controls`（前 4 个）：`{ kind: "button", id, label, command }` | 一排按钮；别的控件种类（开关、滑杆）托盘上不画，直接丢掉 |

- 字段名和手机卡片（`fuyu.mobile/v1` 的 `status` / `list` / `controls`，类型 `SurfaceCard`）一致，只是动作写 `command`（你自己 `fuyu.commands` 里的命令 id）而不是 `method`，所以同一个卡片对象可以带着 `method` 和 `command` 两个字段同时给手机和托盘：托盘不画的字段（`icon`、`staleAfterMs`、开关、滑杆）和只有 `method` 没有 `command` 的动作都直接丢掉；点了按钮就像用户运行这条命令，不带参数。命令不在你的 `fuyu.commands` 里，`set` 报 `bad-params`。
- 一秒内的连续调用只发最新的一次（`set` 回 `{ sent: false, queued: true }`），和上一次发出的相同就不再发，所以可以在每次变化时都调用。字符串会被截短（标题 60 字、说明 100 字、按钮 24 字）。
- 全部插件合计最多 4 张卡片，再多一张报 `limit`；`fuyu.slots` 没写插槽报 `no-slot`；格式不对报 `bad-params`，消息里写着哪个字段。
- **默认不显示**：用户要在「设置 › 通用」里「托盘卡片样式」下面逐个打开你的卡片，所以别指望一定被看到；托盘图标隐藏时卡片也打不开。
- 卡片区高度有上限，超过时在卡片里滚动。

## 十三、受控岛体贡献（`island.surface/v1`）

宿主侧声明式服务（0.3.18-beta.1 起，E125.10 升级四车道与防霸屏护栏，E125.11 补齐行尾按钮、侧栏行、页角标与对比度染色）：纯 JSON 驱动灵动岛的收起条主行、行尾图标按钮、侧栏行、自有页角标、对比度受控单色染色、刘海边缘呼吸灯、进度环、悬浮预览卡、进行中防收起与受控贴边探出，兼容 Tauri 与未来原生壳层，由浮屿统一排版、车道仲裁与防霸屏治理。内部协调贡献（`busy`、`hint`、`page`）不对插件公开，由浮屿从公开贡献自动推导。

1. `package.json` 的 `fuyu.inject` 写入 `"island.surface/v1"`（兼容老版本时写进 `optional`）。若需使用高优先车道（`lane: "elevated"`、`drop`、`always`）、强制探出（`requestReveal({ force: true })`）、紧急弹起自有页（`requestPage({ urgent: true })`）或全岛状态灯（`setStatus`），须在 `fuyu.permissions` 显式声明对应的 `"island:surface-elevated"`、`"island:surface-force-reveal"`、`"island:surface-urgent-page"` 或 `"island:surface-status"`（市场审核均标黄，且默认关闭，需用户在插件详情页手动打开）。
2. **四车道仲裁**（同车道内新者优先）：
   - **隐私/系统**（L0 专用，呼吸灯 80–90）：仅主体可用，插件传入 `lane: "privacy"` 返回 `forbidden`。
   - **高优先权限档**（`elevated`，主行与呼吸灯 50–79）：需声明 `"island:surface-elevated"` 且用户开启「高优先显示」，未授权时自动降级到进行中档并剥离 `drop` / `always`。
   - **进行中**（`active`，主行 30–48，呼吸灯 35–42）：默认工作车道。
   - **背景**（`background`，主行 1–29，不亮呼吸灯）：对应 `level: "ambient"`，或连续 3 次被直接关闭后的自动降档落点。
3. **防霸屏三护栏**：
   - **除背景档外强制期限（TTL）**：非背景 `line`（默认 60s，高优先 30s）、`glow`（默认 15s）、`progress`（静态默认 120s）、`urgent` 悬浮卡（默认 30s、上限 5 分钟）、`hold`（单次默认 60s、累计保持时间最长 5 分钟，插件自己 `clear` 或重开不会清零；岛真正空闲贴边过一次，或两次 hold 的间隔达到空闲贴边时长（取设置值，默认 120 秒）才重新计时；段与段之间至少隔 30 秒）与 `reveal` 均强制带到期时间，插件停用/崩溃立即清空。注意兼容差异：未传 `ttlMs` 的 `active` 主行 60 秒后会自动到期；同车道内按「新者优先」仲裁，`level: "urgent"`（48）不再自动压过更新的 `level: "active"`（32）主行。
   - **注意力额度与自动降档**：横幅、双翼短提示、探出、紧急弹起页与新的 `hold` 阶段共享 10 分钟内最多 3 次注意力额度，额度、关闭计数与降档都按插件各自计算，一个插件用光额度不影响其他插件（`hold` 在单段 5 分钟内的续期不重复扣额度）；用户点击横幅按钮或探出（`reveal`）本身的动作按钮返还 1 次并清零连续关闭计数，点击常驻行尾按钮或侧栏行只记作常规交互，不退还额度也不清零关闭计数；仅当插件探出或紧急弹起页真正显示后被用户主动关闭/切走时计入关闭，同一次请求里关闭多次只记 1 次（紧急弹起页到期不会强行收起用户的岛），连续 3 次被关后自动降到背景档并在插件详情页展示原因，用户可手动恢复。
   - **统一遵守勿扰**：全屏游戏/演示勿扰与主体 `notice_pause`（暂停提醒）状态下，所有打断类入口与视觉染色均自动静默——`requestReveal`（含 `force: true`）、`setHold`、`setGlow`、`showBanner`、`flashWings`、`requestPage`、`setStatus`、`setTint` 返回 `{ accepted: false, reason: "dnd" }`；勿扰期间写入的高优先主行（`drop`/`always`）在宿主侧保留声明、勿扰期间由桥接降为背景档不生效，勿扰结束且仍在 TTL 内时自动恢复；悬浮卡勿扰期间不加急，插件染色回落主题默认且常驻项 `tone` 静默，插件无法绕过。
4. 宿主代码通过 `ctx.services.get(islandSurfaceV1)` 调用：

| 方法 | 说明 |
|---|---|
| `setLine({ text?, icon?, segments?, command?, level?, lane?, priority?, drop?, always?, ttlMs? })` | 收起条主行（纯文本限 64 字，支持最多 6 段纯 JSON `segments`：图标、文字、进度、倒计时）；`drop`/`always` 与 `elevated` 需权限加用户开关 |
| `setGlow({ tone, pulse?, lane?, priority?, ttlMs? })` | 刘海呼吸灯。仅接受预设语义色 `accent` / `success` / `warning` / `danger` / `info`，默认强制 15 秒 TTL；高优先档上限 79，永不侵入 L0 隐私灯（80–90），勿扰时返回 `{ accepted: false, reason: "dnd" }` |
| `setProgress({ value? \| startedAt + durationMs, label?, ttlMs? })` | 进度环：支持 `0..1` 固定进度或 `startedAt + durationMs` 实时进度，带强制到期时间 |
| `setHoverCard({ title, subtitle?, badge?, category?, cover?, chips?, urgent?, action?, secondaryAction?, ttlMs? })` | 悬浮预览卡，支持经授权的图片 `cover`（光栅 base64 `data:image/*`、本插件静态资源或 `fuyu.network` 内 `https://` 地址）；`category` 仅接受 `"plugin"` 或 `"plugin:<slug>"`（禁止冒用内置 `agent`/`music`/`unread` 等类别）；`urgent: true` 需 `island:surface-elevated` 权限加用户开关且带 30 秒默认 TTL，未声明权限时不报错，卡片照常显示但不加急（返回 `urgent: false`、`reason: "permission-undeclared"`），仅在插件卡间排序、绝不挤掉内置卡或改变展开默认页 |
| `setHold({ reason?, ttlMs? })` | 独立「进行中」防收起状态：仅在岛已可见时暂停空闲贴边、绝不把已贴边的岛拉出来；单次默认 60 秒、累计保持最长 5 分钟（`clear` / 重开不清零），岛空闲贴边一次或间隔达到空闲贴边时长才重新计时，段间至少隔 30 秒，新阶段扣注意力额度，受勿扰、自动降档与插件页「进行中保持不收起」开关控制 |
| `requestReveal({ reason?, holdMs?, force? })` | 受控贴边探出：30 秒冷静期（跨重启保留）、10 分钟 3 次注意力额度、`holdMs` 上限 10 秒，受用户开关与主体勿扰控制；`force: true` 须 `island:surface-force-reveal` 且用户打开「强制探出」（未开直接返回 `disabled` 不回退普通探出，打开后可绕过本插件普通探出开关与岛的 `revealOnMessage`，但仍受勿扰/冷却/额度约束） |
| `showBanner({ id?, title, body?, icon?, tone?, grow?, actions?, ttlMs? })` | 统一横幅（合并原内置 `notice`、`preview`、`summary`）：标题限 64 字、正文限 140 字、最多 2 个绑定 `fuyu.commands` 的按钮、`grow` 仅允许 `"compact"` / `"medium"` / `"large"` 三档枚举尺寸（禁止任意宽高）、默认 5 秒最长 15 秒 TTL；永远排在所有内置提醒之后，固定带插件来源标记，禁止传入内置类别或系统提示图标（如 `volume`、`lock`、`battery`、`bluetooth`、`bell`、`camera` 等，命中报 `forbidden`）；仅在岛可见时展示（不会主动拉出贴边岛），强制消耗注意力额度，同级先到先得，用户点击按钮返还 1 次额度并收起横幅，直接关闭计入连续关闭次数；受总开关、勿扰与降档门控 |
| `flashWings({ left?, right?, label?, ttlMs? })` | 刘海双翼短提示（对应原内置 `alert`）：左右翼各支持一个中性预设图标或短数值（限 16 字），固定带插件来源标记且禁止使用内置系统提示图标（命中报 `forbidden`），无刘海屏自动回落带插件名的胶囊单行提示；强制 TTL 上限 2 秒（默认 1.5 秒）并自动收回；每次消耗共享注意力额度且同一插件两次之间至少间隔 30 秒冷却（重启/清除不重置），同级先到先得；受总开关、勿扰与降档门控 |
| `requestPage({ page?, urgent?, reason?, ttlMs? })` | 请求关注插件自己拥有的 `island.page/v1` 页面（对应原内置 `popup`）：宿主与前端双重校验所有权，尝试打开内置页或其他插件页一律报 `forbidden`；插件刚启动尚未完成页面同步时先暂存（`pending: true`），同步后自动校验转正或撤销；非紧急档（`urgent: false`）不自动展开岛，仅在 TTL 内标记待看；`urgent: true` 须声明 `"island:surface-urgent-page"` 且用户在插件详情打开「紧急弹起页面」与岛面总开关，并消耗注意力额度，仅在页面落地显示后被用户主动收起/切走才记关闭（请求到期不强行收起岛） |
| `setStatus({ state, label, priority?, blink?, ttlMs? })` | 全岛单一状态灯仲裁（对应原内置 `status`）：支持 `"idle"` / `"running"` / `"waiting"` / `"attention"`，须声明 `"island:surface-status"` 且用户在插件详情打开「全岛状态灯」与岛面总开关（不设写死授予表）；按严重度 → 优先级（1–79）→ 先到先得单槽位仲裁，状态切换每插件至少间隔 10 秒（同状态改文案不限频）；`blink: true` 仅在同时声明 `"island:surface-elevated"` 且用户开启「高优先显示」时闪烁，否则常亮；固定展示插件专属形状与来源标签，不冒充内置 AI 会话灯，停用、清除或到期立即释放 |
| `setTrail({ icon, label, command, lane?, tone?, ttlMs? })` | 收起条行尾单个预设图标按钮（限 24 字无障碍标签），`command` 必须已在 `fuyu.commands` 声明；全岛只有一个插件行尾位置，按车道优先级 + 先到者占位仲裁（同优先级下不能靠刷新顶掉在期占位者，后来者排队并带 `queued: true`）；点击只记为常规交互、不退还探出额度；`tone` 变更共享 30 秒频控且勿扰/降档/关呼吸灯时静默 |
| `setSideRow({ icon, text, label?, command?, tone?, ttlMs? })` | 侧边竖向岛常驻行（图标 + 短文字限 12 字，固定高度 28px、宽 44px 内截断不溢出）；`command` 须已在 `fuyu.commands` 声明（省略时点击打开插件自己的岛页）；点击不退还探出额度；勿扰与降档下常驻行照常显示但 `tone` 静默 |
| `setBadge({ page, text?, label?, tone?, ttlMs? })` | 展开态页头标签角标（圆点或 ≤6 字短文本）；仅允许标记本插件自己在 `island.page/v1` 注册的页面，未声明 `island.page/v1`、标记内置页（如 `settings` / `todo`）或他人页面均返回 `forbidden`；插件刚启动或重启而岛窗口尚未同步其页面时会先暂存（`pending: true`），页面同步后再校验应用；勿扰与降档下基础角标保留、`tone` 静默 |
| `setTint({ color, strength?, lane?, ttlMs? })` | 单色岛体染色（仅接受严格 `#RGB` / `#RRGGBB` 色值与 `0..1` 强度，严禁传入 `className` / `vars` / `style` 等原始 CSS 字段，否则返回 `forbidden`）；同一插件每 30 秒最多变更一次颜色/强度（与常驻 `tone` 变更共享 30 秒频控，超频返回 `{ accepted: false, reason: "rate-limited", retryAfterMs }`）；受勿扰、自动降档、插件呼吸灯开关与岛动效/光效开关约束（关闭时回落主题默认）；全岛只有一个染色槽位，按车道优先级 + 先到者占位，且内置染色（如音乐封面取色）一律优先于插件染色；主体按明暗主题、液态玻璃与用户文字色自动校正并强制保证 WCAG 对比度 |
| `clear({ kinds? })` | 清除全部或指定种类的贡献（含 `hold`、`banner`、`wings`、`pageRequest`、`status`、`trail`、`sideRow`、`badge`、`tint`）；行尾按钮、侧栏行和角标（`trail`、`sideRow`、`badge`）的图标、文字、tone、出现与清除按槽位限频：同一槽位两次可见变化至少隔 5 秒，更快的调用返回 `accepted: true, deferred: true` 并只保留最后一次值、到点再应用，勿扰与自动降档期间冻结可见变化、结束后再应用；插件停用/卸载时自动清空（不重置冷却、注意力额度与降档状态） |
| `snapshot()` + 事件 `changed` | 插件调用 `snapshot()` 仅返回自身条目与降档状态，不暴露其他插件或全局勿扰态（浮屿窗口获取全量快照；宿主按插件 ≥250 ms 防抖合并推送） |

- 手动未信任的受限插件不可调用（返回 `forbidden` / `restricted`）；每插件 10 秒最多 30 次写入。
- 用户可在插件详情弹窗的「在岛上显示」里按插件开关「收起的岛和悬停预览」「刘海呼吸灯」「进行中保持不收起」「自己探出来」（以及声明对应权限时显示的「高优先显示」「强制探出」），查看自动降档原因并一键恢复。

## 十四、一等扩展点与声明式贡献（`ctx.extensions`、`fuyu.extensionPoints`、`fuyu.contributes`）

从 0.3.18-beta.1 起，内置功能与第三方插件平等使用同一套扩展点协议（宿主侧 API，在 `fuyu.inject` 中写入 `"extensions"`）：

1. **定义扩展点（`fuyu.extensionPoints` + `ctx.extensions.define`）**：
   - 第三方插件可在 `package.json` 的 `fuyu.extensionPoints` 声明最多 16 个扩展点，命名沿用作用域规则 `<scope>.<point>/v<N>`（例如 `@alice/notes` 定义 `alice.sinks/v1`），可选附带轻量 JSON Schema 子集校验贡献数据；内置插件可使用无作用域点名。
   - 宿主代码通过 `const handle = ctx.extensions.define("alice.sinks/v1", { schema, onChange, allowHandoff, service })` 接管消费权。`handle.list()` 返回所有合法的静态声明式（`kind: "declarative"`）与运行时（`kind: "runtime"`）贡献项；`handle.invoke(entryId, payload)` 执行贡献项绑定的运行时 `handler` 或 `command`（自动唤醒休眠贡献者并桥接受限宿主反向回调）。
2. **声明式贡献（`fuyu.contributes`）与运行时贡献（`ctx.extensions.contribute`）**：
   - 贡献插件可在 `package.json` 的 `fuyu.contributes["alice.sinks/v1"]` 写入 1–32 条纯 JSON 贡献项（如 `{ "id": "obsidian", "title": "Obsidian", "command": "save-note" }`），配合 `activation: ["command:save-note"]` 或 `activation: ["extends:alice.sinks/v1"]` 在未触发前保持 0 内存休眠，触发 `handle.invoke` 时由宿主按需唤醒。
   - 运行时可通过 `const dispose = ctx.extensions.contribute("alice.sinks/v1", { id, data, handler, command, order })` 注册（支持先贡献后定义，不满足 `schema` 时抛出 `bad-contribution`）；注册自动绑定 `caller.effect`，插件停用、卸载或崩溃时自动清理。受限宿主中的贡献者同样支持 `contribute` 与反向 RPC 回调，无需跨进程传递裸函数。
   - `ctx.extensions.list(pointName?)` 可查询已声明/已定义扩展点摘要或指定点的贡献列表。

## 十五、语义载荷总线与跨插件分发（`intents/v1`）

从 0.3.18-beta.1 起，插件可在 `fuyu.commands[]` 中声明 `accepts` 与 `produces`（支持 `text/plain`、`text/markdown`、`url`、`file`、`files`、`image`、`json` 及 `json/<schema>`，每项最多 8 个），通过 `intents/v1` 服务实现松耦合的跨插件数据流转，无需两两硬编码 `fuyu.requires`：

| 方法 | 说明 |
|---|---|
| `find({ accepts?, query?, excludePlugin? })` | 扫描所有已启用（含 `dormant` 休眠态）插件中声明了兼容 `accepts` 的命令（兼容 `text/markdown` / `url` 降级到 `text/plain`、`file` 提升到 `files`、`json/<schema>` 匹配 `json`） |
| `dispatch({ plugin, command, payload, confirm? })` | 校验目标命令兼容该载荷类型并对本地文件路径做安全检查（单次只读传递、拒绝系统敏感路径），通过 `commands/v1.run` 按需唤醒休眠插件执行；目标为 `mode: "view"` 命令时返回 `open: { plugin, command, args: { payload } }` 供壳层打开视图；手动安装、未信任的插件只能分发给自己的命令，别的回 `forbidden` |
| `types()` | 返回内核支持的语义载荷类型清单与内联体积/路径上限 |

- 命令视图（`command-view`）的 `CommandActionResult.push` 支持可选 `plugin` 跨插件打开其他已启用插件的 `mode: "view"` 命令，同时支持 `handoff: { payload, target? }` 发起语义分发。
- 在命令视图的 `Ctrl/⌘+K` 动作面板中，若当前条目带有可推断或显式 `payload`，浮屿自动展示基于 `intents/v1.find` 的「发送到…」二级动作区。

## 十六、外观状态、心情与统一音效总线（`appearance/v1`、`sound/v1`）

从 0.3.18-beta.1 起，`appearance/v1` 在保持向后兼容的前提下扩展了只读主题态、插件主题查询与多源吉祥物心情接缝，并新增统一音效总线服务 `sound/v1`（不可替换）：

- **`appearance/v1`**：
  - `get()` / `current()`：返回 `{ jellyfishStyle, themeMode, resolvedTheme, accentColor, appearanceMode, islandForm, at }`。
  - `themes()`：列出内置主题以及所有已启用插件通过 `fuyu.themes` 声明的主题摘要（`{ id, name, description?, plugin, builtin }`）。
  - `setMood({ mood, source?, priority?, expiresInMs? })` / `clearMood({ source? })` / `moods()`：向岛上吉祥物状态机提交受控心情信号（支持 `idle`/`running`/`waiting`/`failed`/`done`/`sleep`/`stale`/`compacting`/`playing`/`focus`，未知值安全回落到 `idle`；第三方优先级封顶且低于 Agent 与专注/计时，插件停用时自动回收）。
  - 事件：`changed`（外观态或插件主题列表变化）、`moodChanged`（活跃心情列表变化）。
- **`sound/v1`**（`soundV1`）：
  - `play({ event, pack?, volume? })`：按语义事件名（`start`/`complete`/`error`/`approval`/`question`/`ack`/`compact`/`idle`/`quotaLow`/`quotaReset`/`notify`/`warning`）请求播放提示音，受用户静音/免打扰设置与按插件节流（≥ 300 ms）控制，返回 `{ played, reason? }`。
  - `packs()`：列出内置音效包、`<fuyu_home>/sound-packs/` 本地音效包以及已启用插件通过 `fuyu.soundPacks` 声明的音效包。
  - `events()`：返回支持的全部语义事件名。
  - 事件：`changed`（可用音效包变更）。

## 十七、动态界面插槽（`fuyu.slotPoints`、`ctx.slots.define`）

从 0.3.19-beta.6 起，基座插件与第三方宿主插件可以自行开放界面插槽，接收并隔离渲染其他插件贡献的 React 组件或声明式视图，要求 `engines.fuyu` 下限不低于 `>=0.3.19-beta.6`：

1. **在 `package.json` 声明 `fuyu.slotPoints`**（每插件最多 16 个）：
   ```json
   "fuyu": {
     "client": { "plugin-window": "dist/window.js" },
     "slotPoints": {
       "alice.cards/v1": {
         "surface": "plugin-window",
         "kind": "list",
         "perPlugin": 4,
         "accepts": ["view", "react"],
         "props": ["cardId", "width", "height"],
         "permission": null
       }
     }
   }
   ```
   - **命名与保留作用域**：第三方插件只能声明自身包作用域下的 `<scope>.<slot>/v<N>`（按清单 `name` 推导并精确比较段名，`fuyu.replaces` 不豁免插槽归属）；宿主表面前缀（`settings`、`island`、`plugin-window`、`desktop`、`side-dock`、`clipboard`、`tray-menu`、`builtin`）为保留作用域，第三方包名不得使用这些 scope，也不能声明或覆盖任何内建插槽或无作用域老插槽名。
   - **字段说明**：必填 `surface`（`"island" | "desktop" | "settings" | "plugin-window" | "side-dock" | "clipboard"`）；可选 `kind`（`"list"` 默认或 `"single"`）、`perPlugin`（1–64，默认 4）、`max`、`groupBy`（仅 `list`）、`accepts`（`["view", "react"]` 非空子集）、`meta`（轻量 JSON Schema 子集，深度 ≤ 6、体积 ≤ 16 KB）、`props`（传给贡献方组件的属性名白名单，最多 32 个合法标识符，拒绝 `__proto__` / `constructor` / `prototype`）、`permission`（`null` 或已知浮屿权限名，贡献方须在 `fuyu.permissions` 声明）。
2. **窗口代码消费插槽（`ctx.slots.define`）**：
   - 宿主插件在对应窗口客户端调用 `const handle = ctx.slots.define("alice.cards/v1", spec?)`（运行时 `spec.props` 若提供，仅与清单 `props` 取交集，不可扩大白名单）。
   - `handle` 为冻结句柄：`list(group?)` 返回脱敏后的只读 JSON 元数据（剥离 `component`、函数、Symbol 及异常访问器）；`onChange(fn)` 监听条目变化（各监听器独立 `try/catch` 隔离）；`render({ group?, id?, props?, select?, fallback?, onError? })` 或 `<handle.Slot ... />` 返回逐项包裹独立错误边界的密封元素；`dispose()` 主动释放句柄。
   - **密封只防误用**：密封元素不直接暴露贡献方组件，按 `props` 白名单过滤属性，脱离渲染直接调用会抛错；但所有插件同在一个 JS 环境，有意拆解的宿主插件仍能在自己的渲染里拿到贡献方的渲染结果和组件，所以不要把它当成安全边界，敏感数据不要放进贡献方组件的闭包或属性里。
   - **挂载稳定**：同一个贡献方条目（按 `插件 + id`）在宿主重渲染时保持挂载、状态不丢，只有白名单里的属性值变了（按 `Object.is` 比较）才重渲染贡献方组件；贡献方换了 `component`（或 `view`）才重新挂载。函数组件和 `React.memo` 包的函数组件由密封层直接调用，`memo` 自己的比较函数不生效，由上面的白名单比较代替。
   - **浅拷贝与不可变传参**：为支持向贡献方传递回调函数，白名单 `props` 采用顶层浅拷贝并冻结外层属性对象；结构化对象或数组属性由各贡献方共享同一引用，宿主插件应传入 `Object.freeze` 处理过的不可变数据。
3. **贡献方登记、等待区与分桶隔离**：
   - 贡献方插件在 `fuyu.requires` 或 `fuyu.enhances` 中列出宿主插件、在 `fuyu.slots` 中声明目标插槽（以及要求的 `permission`），并在对应窗口（如跨插件窗口渲染时须提供 `fuyu.client["plugin-window"]`，浮屿不会把 `island` / `settings` 等其他窗口的客户端装进插件窗口）调用 `ctx.slots.add("alice.cards/v1", { id, component, ...meta })`。
   - **先贡献、后定义等待区**：格式合法但宿主尚未加载的插槽名调用 `add()` 时不再立即抛 `no-slot`，而是进入有界等待区。上限按贡献方插件分配：每插件单插槽 16 条、每插件总计 64 条、每插件最多等 16 个未定义插槽；全局总计 1024 条只作兜底，且一个插件最多占全局的 1/8，所以一个插件刷满自己的额度挡不住别的插件。超限抛 `SlotError("too-many")` 并记录告警；格式非法的名字仍立即抛 `bad-name`。宿主 `define()` 后按原始登记顺序自动校验补发，条目在 `add()` 时就拷成快照，之后不再读贡献方的原对象；补发时不合宿主规则的条目（如 `accepts`、权限、缺分组字段）单独剔除、记告警并写进该贡献方的开发日志，不影响宿主 `define()` 成功和其余条目上架，只因 `perPlugin` 超额的条目留在等待区，宿主放宽规则后再补；同一插件对同一插槽重复 `define()` 时，后定义的释放后恢复先定义的那条规则，不会把插槽整个删掉；宿主停用或卸载时收起界面、保留登记并在重开后自动恢复。
   - **按 `owner + id` 分桶**：动态插槽默认开启 `keyByOwner: true`，不同插件注册相同 `id` 的条目各自独立并存，不会互相顶掉。

---

## 各接口从哪版浮屿开始有

`engines.fuyu` 的下限要不低于插件用到的每个接口出现的那一版，否则装在老版本浮屿上的插件会一直「等待」或加载失败。`fuyu-plugin check` 按下面这张表核对：必需注入的服务和 `ctx` 成员、`fuyu.slots` 里的插槽、窗口代码导入的 `fuyu-plugin/ui`，有一项比下限新就报 `engines-too-low`，并写出该改成的范围；`fuyu.inject.optional` 里的不算（老版本上没有时插件照常运行）。服务的类型声明里也有同样的 `@since`，编辑器悬停就能看到。

表里没列的服务、插槽、`ctx` 成员和接缝，0.3.11 起就有（0.3.11 之前的浮屿装不了第 3 版插件，所以从这一版算起）。版本号是第一个带它的发布，含测试版；之前当实验接口发过的，算转正的那一版，也就是不用写进 `fuyu.experimental` 就能用的那一版。

| 浮屿版本 | 服务 | 插槽 | `ctx` 成员、接缝和模块 |
|---|---|---|---|
| 0.3.12-beta.2 | `screenshot.actions/v1`、`secrets/v1` | `island.widget/v1` | |
| 0.3.14-beta.3 | | | `locale` |
| 0.3.15-beta.2 | | `side-dock.action/v1` | |
| 0.3.15-beta.3 | `actions/v1`、`ai/v1`、`ask/v1`、`clipboard.actions/v1`、`search/v1`、`text-actions/v1` | | `activities`、`mcp`、`search.sources` |
| 0.3.16-beta.1 | `accounts/v1` | | |
| 0.3.16-beta.2 | `system-context/v1`（0.3.16-beta.1 起是实验接口） | `plugin-window.view/v1`（0.3.11 起是实验接口） | `windows`（同左）、`ui/v1`（`fuyu-plugin/ui`，0.3.16-beta.1 起是实验接口） |
| 0.3.17-beta.1 | `approvals/v1`、`fuyu.weather/v1`、`system-control/v1` | `desktop.widget/v1` | |
| 0.3.17-beta.2 | `agents.control/v1`、`agents.transcript/v1` | | `agents.controls` |
| 0.3.17-beta.3 | `fuyu.countdown/v1`、`fuyu.pomodoro/v1`、`fuyu.stock/v1`、`fuyu.world-clock/v1` | `settings.layout/v1`（实验接口） | |
| 0.3.17-beta.4 | `pointer-monitor/v1` | | |
| 0.3.17-beta.5 | `appearance/v1` | | |
| 0.3.17-beta.6 | `computer-control/v1`、`input/v1`、`fuyu.mobile/v1`、`mobile-grants/v1`、`plugin-storage/v1`、`notifications/v1`、`selection/v1`、`windows.manage/v1`（后三个是实验接口） | | `keys`、`process`、`storage`、`uri`（`process`、`uri` 是实验接口） |
| 0.3.18-beta.1 | `capture/v1`、`drag/v1`、`intents/v1`、`island.surface/v1`、`mcp.client/v1`、`ocr/v1`、`sound/v1` | `tray-menu.card/v1` | `extensions`、`tray`，以及不写进 `inject` 的 `ctx.lifecycle`；`fuyu.activation` 的 `extends:` 条件 |
| 0.3.18-beta.3 | `fuyu.desktop-widgets/v1`（实验接口） | | |
| 0.3.18-beta.4 | `biometrics/v1` | | |
| 0.3.19-beta.6 | `desktop.canvas/v1`、`macos-widgets/v1`、`settings.kv/v1` | | `fuyu.slotPoints`、`ctx.slots.define`、`fuyu.surfaces` |
| 0.4.1-beta.2 | | | 界面组件 `Surface` |

弃用的接口在类型声明里标 `@deprecated`，`check` 给告警 `deprecated` 并写着换成什么；当前过渡期弃用的内部插槽为 `island.alert/v1`、`island.notice/v1`、`island.line/v1`、`island.side/v1`（均导向 `island.surface/v1`）。表的出处是 `@fuyu/plugin-base/protocol` 的 `INTERFACES`（npm 包里是 `fuyu-plugin/protocol`），每项有 `kind`、`since`，实验接口有 `experimental`，弃用的有 `deprecated: { since, use }`。浮屿新加服务、插槽、`ctx` 成员或接缝时，在 `packages/plugin-base/src/app/interfaces.mjs` 登记，`since` 写下一个要发的版本，服务的 `.d.mts` 写同样的 `@since`，再改这张表；测试会核对三处一致。
