---
status: proposed
last_reviewed: 2026-12-26
---

# 第三方插件能做到哪一步

> 这是 2026-12-26 的盘点，不再更新。之后 Node 插件、任务栏小条等陆续补上了，下面写着「缺」「约」的先对代码，或看 [v4-everything](v4-everything.md) 里现在的情况。

按独立克隆 `1b57b129e366` 逐项读源码。没有运行程序、测试或构建。这里的「通」只证明有代码路径，不保证真机效果、跨平台一致、服务已安装或旧 JSON 原样兼容。

**先把两种插件从创建到装上跑通。** Rust 作者已能做定时、联网、保存、页面和跨插件调用。Node 作者在包入口就会停下。旧插件还可能有 React 窗口，光起 Node 进程无法显示它。建议两边共用设置、命令、服务和界面协议，业务仍由插件提供。安装包不带官方插件，不加插件权限系统。系统自身的授权和用户确认照旧。

按 12 月 26 日的决定，清单和市场目录都用 `runtime = "rust" / "node"`，省略按 rust。界面标「Rust 插件」「Node 插件」。下面按首次装 Node 插件才下载并核验官方 Node、共用一份运行时、没有 Node 插件不启 Node 进程、与 Rust 隔离来估算。建议每个启用的 Node 插件一个子进程，进程数还要定。旧版只读。新版不能引用旧目录。移植到 MIT 开发包前逐包看许可，已知可复用范围是 plugin-services 和 plugin-view，其他部分按接口重新实现。

**先排哪几件事。** 25 个点子里，属于具体功能的前三项是自定义设置和动态选项（15 个）、插件之间投递内容（12 个）、普通窗口和窗口控制（10 个）。先定清单和包格式，同时开设置和窗口两条线。Node 侧先用一个无界面的命令和一张声明式卡片，分别验证双向调用和界面回传。不要拿 React 旧包做唯一的起步样例。

## 怎么查这份表

- **通**表示主程序有处理。**通·需装**表示主程序负责路由，有插件实现了业务，须另外安装并启用。**约**表示有声明，没查到消费、回传或提供者。**缺**表示没查到对应公开能力。分号前后分别判定。旧接口没列出的剩余行为均不推定可用。
- 代码路径以 `src/fuyu/` 为根。S = `sdk/`，A = `app/`，K = `app/kernel/src/`，F = `app/fuyu/src/`，P = `app/fuyu/src/plugins/`，R = `app/render/src/`，U = `app/shell/ui/src/`，T = `app/shell/settings/src/`，Y = `app/system/all/src/`。例如 P/pages.rs:166 指 `src/fuyu/app/fuyu/src/plugins/pages.rs` 第 166 行。旧 B = 仓库根 `packages/plugin-base/src/`。表里省掉服务名末尾的 `/v1`，其他版本单列。拟新增的文件用 + 标记。
- 先看 [25 个点子](#25-个点子) 和 [按影响排工](#按影响排工)。要查兼容性，看 [旧服务](#旧版的-56-个服务与-69-个事件)、[提供者](#提供者索引)、[接入点](#20-个旧插槽和-13-个新接入点)、[组件](#41-个组件)、[开发包](#旧开发包函数怎么迁)。下文旧服务的对应项可在「提供者索引」按服务名查到两端行号。编号只在本报告内使用。

## 从插件到主程序

| 作者动作 | 代码路径和边界 |
|---|---|
| 创建、调试、出包 | 通。S/cli/src/plugin.rs:6–9,40–66 只有 new、build、dev 三个插件子命令。S/cli/src/package.rs:90 起构建目录包。S/cli/src/dev.rs:30–85 → F/start.rs:103–108 → F/engine.rs:423–447 → P/pages.rs:80–82,204–215。调试版且非安全模式才接开发包，构建错误也能交回。缺同一命令下的分发包、试装预览、签发和提交市场。 |
| 声明和启动 | S/api/src/manifest.rs:22–65,91–148 → K/package.rs:13,25–54,91–152 → K/unit/phase.rs:101–166 → K/runner.rs:6–13,37–60 → A/sandbox/src/sandbox.rs:273–304。通的是可选的 plugin.wasm 路径。没有代码文件不一定读包失败。清单 extra 能留陌生键，没查到按 runtime 选 Node 的分支。 |
| 服务和事件 | 通。S/plugin/src/cx.rs:86–169 的 service、run、send、watch、watch_some、unwatch、provide、publish → K/unit/heard.rs:48–94 → K/shared.rs:239–304,326 → K/unit/pump.rs:110,133,294,361 → S/plugin/src/runtime.rs:73–85,183–197。系统和插件分支不同。K/hub.rs:90–98,194–211,268–359,379–410 做订阅、状态、事件和换人。K/limits.rs:36–53 默认调用 30 秒，事件最多留 600 秒、1000 条、8 MiB，先碰哪条先裁。不能当永久队列。 |
| 用户动作和保存 | 通。S/plugin/src/lib.rs:45–94 的 view、act、rows、visible、command、settings_changed、banner_closed、start、stop、in_memory、bring_back、state_saved。P/pages.rs:150–166,217–239 交互和可见性，K/unit/phase.rs:53–99,166–221,525–545 恢复和停机。S/api/src/lib.rs:25 单消息 4 MiB。大文件应传路径、编号或分块。 |
| 设置和市场 | 通。T/store.rs:34–56、T/spec.rs:51–158 读写声明字段。A/market/src/market/index.rs:33–75,140–172 是目录和发行条目，A/market/src/market/putting.rs:69–110,119–156 下载并装包，T/shop.rs:70–80 是主程序内部操作。缺两种插件标识和给插件调用的旧市场服务。 |

**指南要纠正。** S/GUIDE.md:1626–1640 中热更新、命令开页和列表、运行程序、插件互调用已落后于上表及下文的 commands、process、契约索引。选文件在表单里可用。通知须分清接收其他应用通知、岛内横幅、主动发系统通知。活数据只接到一半。开发包发布状态未联网核实。

## 旧版的 56 个服务与 69 个事件

对照 B/app/interfaces.mjs:5–61 与 `packages/plugin-services/src/index.mjs:281–335`，含 4 个实验服务。旧名下的定位符为 `packages/plugin-services/src/services/<文件>.mjs:行`，单独的 B:行 表示 B/services.mjs。下面按声明列出 278 个方法和 69 个事件名，同名跨服务分别算。事件列是旧名。没有相同事件时标出可订阅的替代信号。所有「通」均指改用新版接口，旧 Node 包原样加载目前全缺。

| 旧服务及出处 | 方法 | 事件 | 新版去向与缺口 |
|---|---|---|---|
| `accounts` B:73 | signIn status request signOut | changed | 缺。没有账号登录、代发请求和变更通知。net 的请求头不能替代账号生命周期。 |
| `actions` actions:3 | list get save remove setEnabled setRevoked run cancel secrets setSecret removeSecret listSchedules saveSchedule removeSchedule runSchedule | changed run | 缺。commands 只能运行已有命令，未查到动作文档管理、调度和 run 事件契约。 |
| `agents` agents:3 | sessions usage focus remoteHosts | changed activity nextWaiting | 通·需装。sessions、open 和 agent-usage.usage，订阅 sessions 状态。缺远端主机清单、activity、nextWaiting，open 不保证原 focus 语义。 |
| `agents.control` agentsControl:3 | capabilities sendPrompt interrupt slashCommands listAdapters newSessionOptions startSession forgetDevice newSessionLog | changed | 通·需装。can、send、interrupt。缺其余适配器、启动会话、设备接口和 changed。 |
| `agents.transcript` agentsTranscript:3 | tail subscribe unsubscribe toolOutput | appended stream | 通·需装。page 分页。缺旧实时订阅、两种事件和单独取工具输出。 |
| `ai` ai:3 | ask status | — | 通·需装。ask 分段、status，新增 changed。 |
| `appearance` appearance:21 | get current themes report setMood clearMood moods | changed moodChanged | 缺。S/api/src/surface.rs:58–61 只给尺寸和暗色线索，查不到主题、心情控制或两种通知。 |
| `approvals` approvals:3 | list decide permission attend submit | arrived closed | 通·需装。agents.approvals 的 list、decide、grant、arrived、closed。另有 agents.harness 的 put、decide。缺原 permission、attend、submit 整体协议。 |
| `ask` ask:3 | open | open | 通·需装。open 可调，缺同名事件。 |
| `biometrics` B:80 | permissions available authenticate | — | 缺。没查到生物识别服务。 |
| `calendar` calendar:3 | events sources | changed | 通·需装。events、sources、changed。外加 calendar.source。 |
| `capture` capture:8 | permissions displays targets capture | — | 通。screen 的 displays、targets、capture，系统授权另走 os-permission，缺旧 permissions 聚合。 |
| `clipboard` clipboard:3 | history image copyText pasteText copyImage setFavorite remove | captured changed | 通·需装。clipboard-history 的 list、get、copy、set_favorite、remove、recorded、changed。系统 clipboard.read/write 和 paste.paste 通，旧 captured 不等同底层 watch。 |
| `clipboard.actions` clipboardActions:3 | actions run | changed | 缺。没有统一动作清单、执行和变化广播。 |
| `commands` B:51 | list run setKeybinding view action closeView | changed viewUpdated | 通。list、run、changed，新增 plugins。改键只查到 K/kernel.rs:590–620 主程序入口。缺旧四类命令视图会话、action、closeView 和 viewUpdated。 |
| `computer-control` computerControl:7 | permissions listWindows snapshot act captureWindow stop | — | 通一部分。windows.list、screen.capture。缺统一快照、操作、停止和旧授权查询。 |
| `desktop.canvas` desktopCanvas:5 | displays state syncOwnedWidgets grantStatus ensureAddGrant pickMedia listMedia removeMedia | grantDecision | 通一部分。screen.displays 和用户在桌面放卡片（P/desktop.rs:50–91）。缺插件读写画布、媒体库、授权和 grantDecision。 |
| `drag` drag:5 | permissions start | — | 通一部分。R/kept/list.rs:40–46,238–240 的行拖出见组件 17。缺主动 start 和 permissions。 |
| `file-shelf` fileShelf:3 | list add drag | — | 通·需装。list、add。drag 改由行拖出，缺服务方法。 |
| `fuyu.countdown` fuyuCountdown:3 | list primary | changed | 缺原服务和 changed。timer 只能管自己的定时。 |
| `fuyu.desktop-widgets` desktopWidgets:9 | status list add update remove | instanceAdded instanceRemoved instanceChanged | 缺编程增删、状态和三种实例事件。通的是 widget 声明，见接入点 8。 |
| `fuyu.mobile` fuyuMobile:5 | register unregister respond publish | call | 缺四个面板操作和 call。relay、links 只覆盖部分通信。 |
| `fuyu.pomodoro` fuyuPomodoro:3 | status today | changed | 缺统计和 changed。用 timer 自己计时。 |
| `fuyu.stock` fuyuStock:3 | watchlist quotes | changed | 缺共享自选、报价和 changed。可用 net 自取。 |
| `fuyu.weather` fuyuWeather:3 | current forecast location | changed | 缺地点、天气查询和 changed。可用 net 自取。 |
| `fuyu.world-clock` fuyuWorldClock:3 | cities focused | changed | 缺城市清单、聚焦和 changed。time-text 可画时区钟。 |
| `input` input:26 | permissions typeText keyTap | — | 通一部分。paste、terminals.type_words（需装，面向终端）。缺任意窗口的 typeText、keyTap 和原权限查询。 |
| `intents` intents:16 | find dispatch types | changed | 缺。命令没有旧载荷协商、查找、分派和变更广播。 |
| `island.surface` islandSurface:65 | setLine setGlow setProgress setHoverCard setHold requestReveal setTrail setSideRow setBadge setTint clear snapshot setPolicy reportFeedback restorePlugin showBanner flashWings requestPage setStatus | changed | 通一部分。line、hover、trail（含进度和左右）、banner 及对应撤回见接入点 3、5–7。island.open、hold 可申请开页和保留。缺独立发光、闪翼、角标、染色、状态、全局快照/策略、反馈恢复和 changed。requestReveal 不保证执行。 |
| `lyrics` lyrics:3 | lookup sources | changed | 通·需装。lookup、sources，changed 改看 now 状态。 |
| `macos-widgets` macosWidgets:5 | setView removeView clear | — | 缺。桌面卡不等于系统 WidgetKit。 |
| `market` market:3 | catalog refresh details media inspectPackage inspectPackages installMarket installBundle installFile installFiles setManualAllowed setEnabled uninstall dismissAutoUpdated setBeta errorReports setErrorReports exportErrorReports clearErrorReports actionDetails installAction uninstallAction tryPackage inspectSource addSource removeSource refreshSource | changed installProgress | 缺插件可调的管理面和两类事件。安装和更新由主程序掌握，见上表，不建议把整张表放给插件。 |
| `mcp.client` mcpClient:5 | servers call | changed | 缺。S/cli/src/mcp/mod.rs:91,161 是另一方向，不能从插件列出服务器、调用工具、订阅变化。 |
| `media` media:3 | nowPlaying sessions playPause next previous seek | changed | 通·需装。now、players、play_pause、next、previous、seek，changed 改看 now。直接调系统播放会话可用 media-session。 |
| `messages` messages:3 | sources notify clear | changed arrived action | 通·需装。sources、post、clear、changed、arrived。opened 是打开消息，缺任意 action 回传。 |
| `mobile-grants` mobileGrants:7 | surfaces grants audit authorize record revoke | changed | 缺手机端授权和审计协议。与不设插件权限是两件事。 |
| `notifications` notifications:5 | permissions show close | action | 缺通用 show、close 和 action。notify 读取他人通知。timer.acted 只认自己的定时提醒。 |
| `ocr` ocr:5 | recognize readQr | — | 通。recognize、read_qr，数据结构需转换。 |
| `plugin-config` B:56 | list get set reset setSecret readRaw | changed | 通一部分。S/plugin/src/env.rs:37 读本插件，settings_changed 收更新。缺旧列表、原始读取、写入、重设和设置窗改密。见设置行。 |
| `plugin-storage` B:61 | list get replace | changed | 通一部分。自动状态、fs、db 可存数据，缺跨插件键值表、整份替换和等价 changed。 |
| `plugin-windows` B:84 | getRules setRules list | changed | 缺规则管理、枚举和 changed。island 只管开关自己的窗口。 |
| `pointer-monitor` pointerMonitor:5 | permissions setRegions subscribe unsubscribe | regionEnter regionLeave move paused | 缺。没有区域登记和四种指针信号。 |
| `reminders` reminders:3 | push | — | 通一部分。timer 提醒或 banner。缺 push 的即时 shown 回执，P/placed.rs:84–88 只记日志。 |
| `screenshot.actions` screenshotActions:3 | list run | changed | 通·需装。改为 set、ran 和 run、wanted 事件。旧 list/run RPC、changed 不能直接调。 |
| `search` search:3 | open sources catalog query run | changed results open | 通·需装。open、sources、query、run、changed。缺 catalog 及 results、open 事件，query 直接回结果。 |
| `secrets` B:66 | list get set remove | — | 通。list、get、set、remove 的注册与实现位置见索引。未读取任何实际存储内容。 |
| `selection` selection:6 | permissions get | — | 通。get。缺旧权限查询，操作系统授权另见 os-permission。 |
| `settings.kv` settingsKv:5 | keys get cas | changed | 缺。没查到跨设置键清单和比较后写入、changed。 |
| `sound` sound:20 | play packs events setPolicy reportPacks | changed playRequested | 通一部分。audio.play、stop。缺音效包、事件目录、策略和两种事件。 |
| `system-context` systemContext:6 | snapshot | app idle lock sleep power network displays | 通一部分。app → apps.front，lock、sleep、power → power 的锁定、睡眠、电源信号，displays → screen.displays。缺聚合快照、idle、network。 |
| `system-control` systemControl:19 | permissions snapshot levels audioOutputs stats topMemoryApps keepAwakeStatus setVolume setMuted setAudioOutput setBrightness setKeepAwake launchApp trimMemoryApps displays radios power setRadio | changed | 通一部分。audio 管音量静音，screen 管亮度和显示器，power.awake 防睡眠，apps.launch 启动，sysinfo 查资源和排行。分开订阅。缺合并快照与 changed、输出设备切换、清内存、无线开关、电源动作和原权限接口。 |
| `text-actions` textActions:3 | open actions run | open | 缺。没有统一的打开、列举、执行和 open 事件。 |
| `timers` timers:3 | list start pause resume extend remove dismissRinging adopt | changed due | 通一部分。timer.at/after/every/cancel/ensure、due。缺共享倒计时表、暂停/延长/接管/停响和 changed。 |
| `todos` todos:3 | list days add update remove note setNote | changed | 通·需装。list、days、add、update、remove、changed。note、setNote 分到 notes.get/set，笔记变化另订阅。 |
| `translator` translator:3 | translate rewrite engines | changed | 通·需装。translate、rewrite、engines、changed。扩展见 translator.engines。 |
| `windows.manage` windowsManage:18 | permissions list focus move resize minimize snap | — | 通一部分。windows.list/focus/place，移动、缩放可合成 place。缺最小化、系统贴靠和原权限查询。 |

另有三项内部例外。[旧服务表](v3-services.md) 第 227、237–238 行的 `cc-connect.targets/send`、`kernel.notices.notice`、`kernel.countdowns.standby` 都没查到第三方同名入口。后两者分别可按业务订 changed、用 timer.ensure/due。旧 B/services.mjs:51–86 才是 7 个宿主服务的完整表。旧 `packages/plugin-services/src/generated/rust.mjs:1–181` 是底层方法名，按 [旧服务说明](v3-services.md) 第 145–181 行，`ctx.rust.call` 并非第三方入口，不能拿这张表当授权给作者的 API。

## 提供者索引

左边是开发包真实方法和信号名，最后一列给注册点。箭头后无前缀的路径相对 `src/fuyu/app/system/`，指实现。主程序装配位置为 F/engine.rs:245–318，部分服务需先成功初始化依赖或只在特定平台生效。以 `plugins/` 开头的是「通·需装」，按 `src/fuyu/plugins/` 查，主程序的实际分派证据统一是 K/install.rs:161–174、K/shared.rs:239–304 和 K/unit/pump.rs:294,361。表里不对业务质量下结论。信号列含状态和事件，要按对应契约的 state/event 区分。

| 新服务 | 公开契约 | 调用 | 信号 | 提供者 |
|---|---|---|---|---|
| agents | S/contracts/agents/src/agents.rs:26 | sessions open | sessions | plugins/agents/src/lib.rs:212 |
| agents.approvals | S/contracts/agents/src/approvals.rs:189 | list grant decide | arrived closed | plugins/agents/src/lib.rs:215 |
| agents.control | S/contracts/agents/src/control.rs:107 | can send interrupt archive pin seen | — | plugins/agents/src/lib.rs:213 |
| agents.harness | S/contracts/agents/src/harness.rs:30 | put seen approvals answered | decide wanted | plugins/agents/src/lib.rs:211 |
| terminals | S/contracts/agents/src/jump.rs:176 | jump in_front line type_words escape | — | plugins/terminals/src/lib.rs:56 |
| keep-awake | S/contracts/agents/src/keep_awake.rs:47 | phone status | status | plugins/keep-awake/src/lib.rs:356 |
| agents.transcript | S/contracts/agents/src/transcript.rs:87 | page | — | plugins/agents/src/lib.rs:214 |
| ai | S/contracts/ai/src/ai.rs:150 | ask status | changed | plugins/ai-services/src/lib.rs:143 |
| ask | S/contracts/ai/src/ask.rs:23 | open | — | plugins/ask/src/lib.rs:427 |
| translator.engines | S/contracts/ai/src/engines.rs:118 | put remove take answer | wanted dropped | plugins/ai-services/src/lib.rs:145 |
| translation | S/contracts/ai/src/translation.rs:26 | show | — | plugins/translation/src/lib.rs:300 |
| translator | S/contracts/ai/src/translator.rs:115 | translate rewrite engines chosen | changed | plugins/ai-services/src/lib.rs:144 |
| agent-usage | S/contracts/ai/src/usage.rs:166 | usage | report | plugins/agent-usage/src/lib.rs:576 |
| screenshot.actions | S/contracts/capture/src/actions.rs:217 | set ran | run wanted | plugins/screenshot/src/actions.rs:269 |
| pins | S/contracts/capture/src/pins.rs:33 | pin | — | plugins/pins/src/lib.rs:134 |
| screenshots | S/contracts/capture/src/screenshots.rs:48 | take | — | plugins/screenshot/src/give.rs:112 |
| clipboard-history | S/contracts/clipboard/src/lib.rs:253 | list get copy set_favorite remove restore set_note edit clear pause resume status | recorded changed | plugins/clipboard-history/src/lib.rs:604 |
| file-shelf | S/contracts/clipboard/src/shelf.rs:67 | list add | changed | plugins/file-shelf/src/lib.rs:187 |
| snippets | S/contracts/clipboard/src/snippets.rs:112 | phrases fill save bookmark bookmarked | changed | plugins/snippets/src/lib.rs:150 |
| island | S/contracts/island/src/lib.rs:105 | open close settings open_window close_window hold stay | — | Y/plugins.rs:171 → Y/plugins.rs:97 |
| lyrics | S/contracts/media/src/lyrics.rs:75 | lookup sources | now | plugins/lyrics/src/lib.rs:374 |
| lyrics.source | S/contracts/media/src/lyrics_source.rs:90 | put remove answer | asked | plugins/lyrics/src/lib.rs:373 |
| media | S/contracts/media/src/media.rs:148 | now players play_pause next previous seek align cover | now | plugins/music/src/lib.rs:163 |
| messages | S/contracts/messages/src/lib.rs:92 | sources recent seen clear post | arrived changed opened | plugins/messages/src/lib.rs:298 |
| calendar | S/contracts/planner/src/calendar.rs:110 | events sources | changed | plugins/calendar/src/lib.rs:235 |
| calendar.source | S/contracts/planner/src/calendar_source.rs:51 | window put remove | wanted | plugins/calendar/src/lib.rs:236 |
| holidays | S/contracts/planner/src/holidays.rs:54 | days | changed | plugins/calendar/src/lib.rs:237 |
| notes | S/contracts/planner/src/notes.rs:97 | get set attach days | changed | plugins/notes/src/lib.rs:582 |
| todos | S/contracts/planner/src/todos.rs:177 | list get days add update remove | changed | plugins/todos/src/lib.rs:599 |
| backup | S/contracts/plugins/src/backup.rs:54 | list make restore | changed | F/backup/desk.rs:132 → F/backup/desk.rs:103 |
| commands | S/contracts/plugins/src/commands.rs:59 | list plugins run | changed | Y/plugins.rs:172 → Y/plugins.rs:55 |
| search | S/contracts/search/src/search.rs:101 | open sources query run | changed | plugins/search/src/lib.rs:487 |
| search.source | S/contracts/search/src/source.rs:432 | register put change remove answer ran | asked run wanted | plugins/search/src/lib.rs:486 |
| sync.data | S/contracts/sync/src/data.rs:99 | offer changed give wrote | asked wanted switched | plugins/sync/src/lib.rs:577 |
| blob | S/system/base/src/blob.rs:107 | read size save release lend | — | Y/blob.rs:20 → base/src/blob/service.rs:17 |
| timer | S/system/base/src/timer.rs:163 | at after ensure every cancel wait now | due acted clock | Y/timer.rs:35 → base/src/timer/service.rs:45 |
| screen-pick | S/system/capture/src/pick.rs:312 | open long redact patch finish | picked | Y/screen_pick.rs:46 → capture/src/pick/service.rs:13 |
| pin-window | S/system/capture/src/pin_window.rs:217 | show update close say hide annotate list | events | F/pins/mod.rs:285 → F/pins/mod.rs:154 |
| screen | S/system/capture/src/screen.rs:172 | displays brightness set_brightness capture pixel targets | displays brightness | Y/screen.rs:36 → capture/src/screen/service.rs:14 |
| archive | S/system/data/src/archive.rs:52 | create | — | Y/archive.rs:16 → data/src/archive/mod.rs:96 |
| db | S/system/data/src/db.rs:231 | open execute transaction close query | changed | Y/data.rs:19 → data/src/db/service.rs:23 |
| fs | S/system/data/src/fs.rs:252 | read write edit undo append list stat create_dir rename remove trash known_dirs | changed | Y/fs.rs:59 → data/src/fs/service.rs:37 |
| scan | S/system/data/src/scan.rs:196 | tree lines | tail | Y/scan.rs:22 → data/src/scan/service.rs:23 |
| text | S/system/data/src/text.rs:46 | pinyin simplify toml | — | Y/text.rs:12 → data/src/text/service.rs:10 |
| accessibility | S/system/desktop/src/accessibility.rs:40 | focused | focused | Y/desktop.rs:70 → desktop/src/accessibility/service.rs:11 |
| apps | S/system/desktop/src/apps.rs:97 | front installed launch | front changed | Y/desktop.rs:54 → desktop/src/apps/service.rs:19 |
| os-permission | S/system/desktop/src/permission.rs:98 | state open_settings | changed | Y/permission.rs:32 → desktop/src/permission/service.rs:17 |
| windows | S/system/desktop/src/windows.rs:69 | list front focus place covered | front covered flashed | Y/desktop.rs:33 → desktop/src/windows/service.rs:18 |
| image | S/system/image/src/image.rs:339 | info run thumbnail icon_of | — | Y/image.rs:22 → image/src/pictures/service.rs:30 |
| ocr | S/system/image/src/ocr.rs:96 | recognize read_qr | — | Y/image.rs:23 → image/src/ocr/service.rs:18 |
| clipboard | S/system/input/src/clipboard.rs:249 | read write formats owner borrow give_back | watch | Y/clipboard.rs:25 → input/src/clipboard/service.rs:15 |
| hotkey | S/system/input/src/hotkey.rs:104 | register unregister conflicts record stop_recording grab | pressed released recorded | Y/input.rs:86 → input/src/hotkey/service.rs:13 |
| paste | S/system/input/src/paste.rs:44 | paste target | — | Y/paste.rs:19 → input/src/paste/service.rs:18 |
| selection | S/system/input/src/selection.rs:62 | get | — | Y/input.rs:77 → input/src/selection/service.rs:14 |
| notify | S/system/integration/src/notify.rs:151 | access ask senders | others badges | Y/notify.rs:17 → integration/src/notify/service.rs:14 |
| shell-integration | S/system/integration/src/shell.rs:37 | open reveal hide_system_osd | — | Y/integration.rs:20 → integration/src/service.rs:9 |
| legacy | S/system/legacy/src/lib.rs:71 | home settings adopt_secrets adopt_settings | — | app/migrate/src/legacy.rs:131 → app/migrate/src/legacy.rs:182 |
| crypto | S/system/machine/src/crypto/mod.rs:239 | load make keep erase agree seal open sign hold forget derive_passphrase make_secret xchacha20_seal xchacha20_open stage fetch wrap_secret unwrap_secret load_secret export_recovery import_recovery check_value | — | Y/crypto.rs:35 → machine/src/crypto/service.rs:41 |
| device | S/system/machine/src/device.rs:53 | in_use caps_lock num_lock set_caps_lock | in_use caps_lock num_lock | Y/machine.rs:95 → machine/src/device/service.rs:11 |
| power | S/system/machine/src/power.rs:59 | is_locked source | awake source sleep wake lock unlock | Y/machine.rs:125 → machine/src/power/service.rs:11 |
| process | S/system/machine/src/process.rs:288 | run which login_env list info info_env keep kept let_go lines | said exit | Y/machine.rs:76 → machine/src/process/service.rs:17 |
| secrets | S/system/machine/src/secrets.rs:119 | get set remove list | — | Y/secrets.rs:17 → machine/src/secrets/service.rs:22 |
| sysinfo | S/system/machine/src/sysinfo.rs:219 | base gpu top_programs disk battery | displays_awake | Y/machine.rs:61 → machine/src/sysinfo/service.rs:20 |
| volumes | S/system/machine/src/volumes.rs:35 | external | changed | Y/machine.rs:46 → machine/src/volumes/service.rs:15 |
| charset | S/system/net/src/charset.rs:26 | decode | — | Y/net.rs:41 → net/src/charset.rs:28 |
| http-server | S/system/net/src/http_server.rs:177 | listen mount unmount close respond pending | request gone | Y/http_server.rs:21 → net/src/http_server/service.rs:43 |
| lan | S/system/net/src/lan/mod.rs:63 | announce quiet | here | Y/links.rs:24 → net/src/lan/service.rs:23 |
| links | S/system/net/src/links/mod.rs:169 | listen unlisten dial hang_up send hold close list | happened | Y/links.rs:20 → net/src/links/service.rs:34 |
| net | S/system/net/src/net.rs:206 | request proxy_for | — | Y/net.rs:39 → net/src/service.rs:9 |
| sockets | S/system/net/src/sockets.rs:22 | listeners | — | Y/net.rs:42 → net/src/sockets.rs:6 |
| tls | S/system/net/src/tls.rs:177 | connect read write keep close | — | Y/net.rs:40 → net/src/tls/service.rs:16 |
| relay | S/system/relay/src/lib.rs:245 | listen pending respond hook_line program vouch holds phones number is_phone by_phone | asked told gone holders | Y/relay.rs:108 → relay/src/service.rs:47 |
| audio | S/system/sound/src/audio.rs:139 | play stop volume set_volume mute | volume | Y/sound.rs:18 → sound/src/audio/service.rs:11 |
| media-session | S/system/sound/src/media_session.rs:213 | sessions sounding artwork play_pause next previous seek shuffle repeat press | sessions | Y/media.rs:26 → sound/src/media/service.rs:35 |


另有容易误认的反例。提供者在某插件里定义自己的服务，不等于另一位作者能从开发包直接引用。比如 `system-monitor/v1` 的 snapshot、history 和 snapshot 状态在 plugins/system-monitor/src/monitor.rs:21–26，注册在 plugins/system-monitor/src/lib.rs:302。没查到 S/contracts 公开这一份定义。通用的资源查询可直接用 sysinfo。

## 20 个旧插槽和 13 个新接入点

对照 B/protocol.mjs:45–112、[第四节](../rust-rewrite/shell-framework.md#四接入点插件的界面能放到哪) 和 [新版方案](v4-rust-plugins.md#接入点)。新名字都在 S/api/src/surface.rs:23–36。每插件上限按 K/board.rs:36–78 和 K/package.rs:101–127 分开看。K/unit/heard.rs:98–111 对动态超额只记日志，没给作者可处理的失败回执。动态内容按插件和 Surface 覆盖，静态清单同类同 id 会报错。下表数字是每插件项数，不承诺所有项目同时露出。

| # | 旧名 → 新名 | 进度与实装边界 |
|---|---|---|
| 1 | island.page → island.page/v2 | 通 2。P/pages.rs:241–264 读标题、图标、高度、接文件、加载状态，P/wings.rs:187–204,247–258 可把页放侧翼。 |
| 2 | island.header → island.header/v2 | 通 1。P/headers.rs:25–62 读 pages、画树、报可见。按插件短名取该插件的全部页，没查到精确到某一个 page id 的过滤。 |
| 3 | island.collapsed、island.side → island.collapsed/v2 | 通 2。S/plugin/src/cx.rs:184–190 → P/placed.rs:123–135、P/convert.rs:181–208。侧、时钟、进度和点击有路径。缺旧的独立 side 插槽。 |
| 4 | island.collapsed-center → island.center/v2 | 约 1。只查到 Point 和限额，P/placed.rs:47–54 无 Center 分支。S/view/src/slot.rs:67 的 trail.center 不能交任意中心树。 |
| 5 | island.line → island.line/v2 | 通 2。P/placed.rs:137–161、P/bridge.rs:320–348 收浮条、可见和点击。 |
| 6 | 旧 island.surface.setHoverCard → island.hover/v2 | 通 1。P/hovers.rs:14–59、P/convert.rs:251–275 读卡面、加急和按钮。A/shell/core/src/arbiter/limits.rs:8 限 2 个按钮。轮换时间未实测。 |
| 7 | island.alert、island.notice、island.overlay → island.banner/v2 | 通。P/placed.rs:65–87 接树、更新和撤回，P/bridge.rs:366–378 回点击、关闭。约的是显示结果，notify_user 的回值只进日志。设计同时 1 张，存放上限 8，清单免此限。A/shell/core/src/arbiter/banner.rs:165–199 区分当前项和堆叠列表。不能由存放数推出同时显示数。缺任意覆盖层。 |
| 8 | island.widget、desktop.widget → widget/v2 | 通 8。P/home.rs:154–181、P/desktop.rs:27–55、P/faces.rs:48–52,73–107。首页和桌面按摆放分别渲染，插件只收到同一 Surface 和宽高暗色。缺实例 id、位置、独立配置、更新尺寸回调。只验 s/m/l/w。 |
| 9 | side-dock.action → side-dock.action/v2 | 通 4。P/wings.rs:32–33,228–245 取 command 造按钮，先截每家 4 个，再截全局 6 个。未确认用户挑选顺序。 |
| 10 | tray-menu.card → tray.card/v2 | 通 1。P/tray_cards.rs:40–68,95–151，A/shell/core/src/tray/cards.rs:1–37 依用户打开顺序，合计 4。 |
| 11 | plugin-window.view → plugin-window/v1 | 通 8 项中的 popup、small。Y/plugins.rs:125–141 → K/opening.rs:171–213 → P/pages.rs:141–142 → P/popups.rs:46–71,137–176。普通窗口、任务栏条作为插件窗口未接。U/taskbar/mod.rs:26–28,59–95 有条的宿主接口，不能据此算通。总计 24、任务栏单例没查到完整执行。 |
| 12 | settings.category、settings.section → settings.page/v2 | 声明字段通。Y/plugins.rs:115–123 → F/engine.rs:209–211 → F/app.rs:441，T/spec.rs:17–37,51–158。约 4 页，缺自画树、跨页分节、每页 4 节的落地。Password 转 Status。 |
| 13 | 无 → onboarding.step/v1 | 约 2。S/api/src/surface.rs:36、K/board.rs:39 有名和上限。没查到按选装套装收步骤、跳过、演示和完成回调。 |
| 退役 | island.runner、settings.runner、island.dev、settings.layout | 缺原插槽，属设计删除。后台用 start/watch，日志用 K/kernel.rs:393–429 的主程序诊断，设置布局归外壳。见外壳第四节第 224–232 行。 |

其他接入点也要算：

- **命令和快捷键通。** S/api/src/manifest.rs:38–65、K/opening.rs:156–169,215–233、K/keys.rs:158–201、F/engine.rs:195–206。托盘取 in_tray（P/tray_cards.rs:84–94），A/shell/core/src/tray/commands.rs:1–19 限 8。没查到 fallback 两条、accepts 语义载荷的完整消费。文件和链接通，F/handed.rs:161–176,296–335,370–395、K/opening.rs:235–263 按第一个匹配返回，缺同后缀时让用户在六家中挑选。K/package.rs:130–148 检查格式，没查到八条限制。
- **可见性部分通。** P/pages.rs:217–239、P/headers.rs:53–63、P/faces.rs:73–107、P/tray_cards.rs:113–124 有回传。没查到每个贴边、遮挡、隐藏场景都能回到插件的证据。横幅排队结果另见第 7 行。
- **替换部分通。** K/install.rs:161–174 把 provides 和 replaces 放进名单，K/names.rs:36–45、K/roster.rs:143–217、K/kernel.rs:486–496 以服务家族记选择和回退。P/pages.rs:241–264、P/home.rs:154–181 仍逐项收集。没查到通用的选择提供者界面、跨页入口跟随、下一层调用、停掉被替换项独占任务、按契约全量导入导出和失败只读恢复。T/store.rs:20–30 的代理和挂钩选择范围较窄。
- **同步和备份分开。** sync.data 的 offer、give、wrote、switched 走插件，backup 的 list、make、restore 走主程序，位置见索引。全机备份不等于换服务时迁移一类记录。没查到换人后公共的合并选择、删除记号校验和只读快照流程。

### 旧九个接缝和新来源

旧名见 B/app/interfaces.mjs:97–111。下列「需装」均按提供者索引定位。注册成功只说明接收者在运行时能受理，停用后应能重登记。

| 接缝 | 对应接口和边界 |
|---|---|
| translator.engines | 通·需装。put/remove、take/answer、wanted/dropped。不能直接传 JS 回调。 |
| lyrics.sources | 通·需装。lyrics.source 的 put/remove、asked/answer。 |
| calendar.sources | 通·需装。calendar.source 的 window/put/remove、wanted。 |
| agents.sources | 通·需装。agents.harness.put/seen 交会话，approvals/answered/decide 交审批。 |
| agents.controls | 通·需装的是 agents.control 操作已有会话。缺同等的第三方多适配器登记、撤销和能力变化。 |
| clipboard.actions | 缺。外壳设计要与划词共用 text.action，没查到公开定义和接收端。 |
| screenshot.actions | 通·需装。set 交动作，run 收点击，ran 回结果，wanted 重登记。设计每家 2 个、工具条 6 个，不据此承诺收齐。 |
| messages.sources | 通·需装的是 messages.post、sources 和 opened，缺独立来源登记和任意动作回调。 |
| search.sources | 通·需装。search.source.register、put/change/remove、asked/answer、run/ran、wanted。 |
| 新增 | 额度 agent-usage、审批 agents.approvals、同步 sync.data 通·需装。缺通用推送通道 push.channel、文字动作 text.action、AI 工具登记及每家 16 项限制。 |
| 第三方自己开接入点 | 自建服务通，见 K/shared.rs:239–304。自定义可枚举接缝、声明贡献、跨插件挂树缺。Point 是封闭枚举，服务只能自定消息。 |

## 41 个组件

逐行对照 [组件表](../rust-rewrite/view-components.md#4-组件清单)。S/view/src/lib.rs:65–99 有 33 种 Node。R/draw/mod.rs:25–58 是分派表。下列行号相对 R，其他前缀照前。通指常用输入能落到绘制或交互分支。键盘、动效、读屏和极端尺寸没有做真机验收。

| # | 设计名 | 进度和证据 |
|---|---|---|
| 1 | stack | 通。draw/stack.rs:8–48 横竖、卡片、窄屏换排、折叠和整块点击。缺提词器匀速滚动、阅读线和进度回报。 |
| 2 | text | 通。draw/show.rs:12–27 多段、选中、链接。 |
| 3 | time-text | 通。draw/show.rs:29–38、S/view/src/text.rs:113–127 倒计时、正计时、过去、时区和暂停值。 |
| 4 | icon | 通。draw/show.rs:40–49、S/view/src/look.rs:9–24 内置、表情、资源、文件类型、色块、转圈和角标。 |
| 5 | image | 通。draw/show.rs:51–68、P/assets.rs:34–43 接包内、data、blob。缺直接网址、文字转二维码。 |
| 6 | badge | 通。draw/show.rs:76–79，S/view/src/look.rs:78–93。 |
| 7 | empty | 通。draw/show.rs:80–94 说明和操作。 |
| 8 | button | 通。draw/control.rs:12–38 忙、禁用、等待、确认、快捷键和点击。行内不走此处快捷键。 |
| 9 | toggle | 通。draw/control.rs:40–48。 |
| 10 | choice | 通。draw/control.rs:53–63。表单版本 cards 固定 false，kept/form.rs:98。 |
| 11 | select | 通。draw/control.rs:64–75。表单搜索固定 false，kept/form.rs:100。 |
| 12 | slider | 普通值通，draw/control.rs:76–105。bind 约，见下文。 |
| 13 | input | 通。kept/input.rs:98–181。缺独立日期、通用错误标红，见 S/view/src/input.rs:8–66。 |
| 14 | textarea | 通。kept/area.rs:24–102 多行和收图编号。 |
| 15 | form | 通。kept/form.rs:90–114,158–214,241 起，含单选、多选、开关、数字、滑条、下拉、文字、多行、密码、颜色、路径、快捷键、时间、星期、日期、列表、状态和按钮。选文件或目录一次一个。列表是字符串项，缺复合字段行。设置窗另看 T/spec.rs:87–158。 |
| 16 | context-menu | 通。draw/menu.rs:13–45、kept/list.rs:29–38,234–240 支持按钮和行菜单。缺任意块右键入口。 |
| 17 | list | 通。kept/list.rs:40–46,125–184,247–310 和 P/pages.rs:155–165。范围取行、排序、多选、改名、接文件和拖出。嵌套在行内时画空，draw/mod.rs:41–42。 |
| 18 | grid | 通。kept/list.rs:52–80,300–315 用 List 加 Cells 建 Grid，按格回事件。 |
| 19 | table | 通。kept/table.rs:62–85,115–164 列、排序和回报。未查到与 List 相同的多选协议。 |
| 20 | tabs | 通。draw/control.rs:108 起转换标签。 |
| 21 | timeline | 通。kept/timeline.rs:18–89 生成条目、持有状态和回调。 |
| 22 | popover | 通。draw/popover.rs:10 起，S/view/src/popover.rs:9–34 点、悬停、按住、居中。缺由插件任意开关。 |
| 23 | toast | 通。kept/toast.rs:23–51 单独收集，P/popups.rs:81–94 叠加显示。draw/mod.rs:46 画空是占位。缺跨页全局队列入口。 |
| 24 | metric | 数字、时间通，draw/show.rs:95–114。Live 约。 |
| 25 | progress | 静态值和时间通，draw/show.rs:115 起。Live 约。 |
| 26 | chart | 通。draw/data.rs:55–108，S/view/src/chart.rs:8–19 线、面、柱、迷你线、热力、占比。 |
| 27 | calendar-month | 通。draw/data.rs:17–54 对应 Calendar。 |
| 28 | markdown | 通。draw/words.rs:32 起，链接见 P/pages.rs:167–168。没查到内嵌图片通路。 |
| 29 | code | 通。draw/words.rs:9–12。 |
| 30 | diff | 通。draw/words.rs:13–31。 |
| 31 | chat | 缺专用节点、增量追加、跟底和工具分组。列表加 Markdown 可显示已有记录。 |
| 32 | rich-html | 缺安全正文节点、远程图片策略。Markdown 不能保证还原 HTML。 |
| 33 | image-viewer | 通。kept/viewer.rs:22–70 显示、盖字、旋转回调。 |
| 34 | screen-pick | 通，走服务。Y/screen_pick.rs:46 → F/pick.rs:44–95,167–200 → U/covers/mod.rs:53–106。 |
| 35 | image-annotate | 通一部分。S/system/capture/src/pick.rs:39–65 有 12 工具，F/pick.rs:218 起转换，U/covers/mod.rs:151 起加标注，F/pins/mod.rs:154–255 可处理贴图。缺任意页内嵌编辑器。 |
| 36 | canvas | 缺绘图指令节点和主程序插值。 |
| 37 | sprite | 缺精灵帧、动作、可见性和减少动画联动。 |
| 38 | timed-text | 通。draw/data.rs:134–202 支持固定点、按时走和行事件。Live 约。 |
| 39 | waveform | 通。draw/data.rs:109–133 支持样本。Live 约。 |
| 40 | video | 缺抽帧带、剪头尾把手及范围事件。设计不要求播放器。 |
| 41 | preview | 通。draw/data.rs:204–212 缩小所给内容。缺按接入点名加假数据自动生成树的接口。 |

**树和消息有两套上限。** S/view/src/check.rs:5–17,108–116 列出 500 个节点、256 KiB、深度 12、列表十万行、表格一千行、每次取六十行、菜单一百项。P/placed.rs:102–106 在绘制前查树。不能用 4 MiB 消息上限反推能交同样大的树。

**别被 Live 类型误导。** R/walk.rs:24–27,41–73 能找出通道，R/kept/mod.rs:121 建默认实体，R/page.rs:114 有 set_live。P/pages.rs:166 收到 Drive 只记日志，没查到 F 调 Page::set_live 把源持续喂给页面。作者目前要自行订阅、改状态、重画。

## 旧开发包函数怎么迁

按作者直接能用的导出分组，同格列出的函数共用右侧结论。范围是 `packages/` 下插件上下文、界面、脚手架、清单、测试、审核与分发工具。手机端应用库、编辑器插件、图案资源包和宿主私有实现不当作插件 API。行号来自 B/index.d.mts:28–44,151–168,244–318,329–529、B/app/context.d.mts:202–419、B/services.d.mts:55–91 和 B/client/window-services.d.mts:14–29。

| 旧作者调用 | 新版去向 |
|---|---|
| Context、Service、apply、plugin、inject、provide/get、effect、on、emit、dispose | 通的是 S/plugin/src/lib.rs:45–117 的 Plugin、export!、start/stop 和 Cx。K/unit/phase.rs:445–545、K/system.rs:98–143 清理。缺 Cordis 进程内对象、依赖消失时自动撤销子上下文的完整语义。 |
| defineService、isServiceDefinition、services.provide/get、client 方法/on、provider.emit | 通。S/api/src/macros.rs:25–85 编出 service!、代理和信号，S/plugin/src/cx.rs:86–169 的 service/provide/publish/watch/unwatch。分段走 Out，取消见 S/plugin/src/link.rs:138–156、K/unit/pump.rs:110。缺 JS 定义对象检查、定向 emit、onInterest 和单项 dispose。 |
| services.list/has/watch、createWindowServices、attach、setDisabledOwners、setDisabledServices、owned、listeners | 缺公开服务发现、监听兴趣和窗口本地表。commands.plugins 只列插件，K/kernel.rs:498–524 为主程序用。 |
| setTimeout、setInterval、sleep、取消函数 | 通。timer.after/every/wait/cancel，观察 due。需持久的提醒用 at/ensure。 |
| lifecycle.onSuspend/onResume、onUpgrade | 部分通。S/plugin/src/lib.rs:78–94 的 in_memory、bring_back、state_saved、stop，K/unit/heard.rs:140–184。缺带旧版号、失败回滚的作者迁移回调。 |
| clients.add/handle/publish、host.call/on、connectHost、ready、call、close、createLoader、createBridge、HostBridge、createServiceProxy、installShared、HostCallError | 缺 JS 窗口和共享模块加载器。改用服务、信号、Failure、view 和 act，见第一张表。旧 service.call/on/off 不可直接送给新版。 |
| commands.register/view/onAction/update、keys.bind、isReservedCombo、parseKeyCombo | 通的是声明 commands、Plugin::command 和 hotkey.register/unregister/record。K/keys.rs:52–111 做标准化，缺动态命令视图栈、旧局部按键拦截及同形 JS 帮助函数。 |
| config.get/set/reset/readRaw/clearKeys/onChange、settings.open/setup | 读、变化和打开通，S/plugin/src/env.rs:37、S/plugin/src/runtime.rs:121、F/app.rs:441。缺插件写设置、原始值、清除和 setup 提示。 |
| storage.get/keys/all/set/delete/clear/getSchemaVersion/setSchemaVersion/onChange | 通的是状态、fs、db。缺旧 KV 订阅和版本管理。旧 own-data-file 的 refusalText、refusedWrite、storedObject、replaceFile、readOwnFile、writeOwnFile、openOwnFile、load/waiting/save/saveLight/editing/saveSoon/flush 未查到同形封装。K/store.rs:76–108 是内部存储。 |
| locale.current/pick/onChange、normalizeLocale、pickLocale、bindDocumentLocale、createLocaleStore、createPluginLocaleClient、PluginLocale、usePluginLocale | 通。S/plugin/src/env.rs:23–37 用 locale、t、tf，K/opening.rs:63–78、K/unit/phase.rs:570 起刷新。缺 DOM 绑定和独立 JS 回调。 |
| http.fetch、response.text/json/arrayBuffer | 通。net.request 交 Head、Text/Lines/Base64、End，S/system/net/src/net.rs:144–208。JSON 由作者解。缺同形 Response。 |
| process.run/status、uri.onOpen | 通。process.run/which/keep/kept/let_go/lines 和 said/exit。URI 用 opens_links 和 command。缺按清单名下载配套程序、旧状态和任意 URI 回调。 |
| island.open/collapse、tray.card.set/clear、windows.create/update/show/hide/focus/close/list/onEvent | 通的是 island.open/close、托盘树、open_window/close_window。窗口声明后开，缺通用位置更新、穿透、枚举、焦点与窗口事件，见接入点 10–11。 |
| activities.start/update/end/remove/list/onPress、mcp.tool | 缺活动登记中心、按钮事件和动态工具登记。横幅和命令只能模拟一部分。 |
| extensions.define/consume/contribute/list、handle.list/invoke/onChange/dispose、entry.invoke、ready、searchSources.register/changed、items/search/run | 搜索通·需装，见九接缝。缺通用扩展点目录、声明与运行期贡献、移交、就绪和反向调用。 |
| slots.add/define、createSlots、undefine、items、names、rule、subscribe、setDisabledOwners、disabledOwners、slotWindow、sanitizeSlotProps、Slots、useSlotItems、SlotItems | 固定入口通的范围见 13 行。缺自定义窗口插槽注册表、属性转发和 React 子树。旧 B/client/slots.d.mts:50–58。 |
| Button、ListRow、Switch、TextInput、Select、SegmentedControl、EmptyState、Spinner、Popover、Menu、Dialog、Toast、Tabs、Textarea、Slider、Checkbox、Surface | 按上表依次用 8、17、9、13、11、10、7、4 的 spin、22、16、居中 22、23、20、14、12、9 或 10、1。缺原 React ABI、FuyuPortal/installPortal/useToast、pluginTokensCss/pluginViewPillCss、CSS 和 DOM。B/app/interfaces.mjs:142–179。 |
| plugin-view 的 createViewDocument、metricBlock/listBlock/gridBlock/detailBlock/formBlock/controlsBlock/stackBlock、viewAction | 通的是 Node、metric、list、Cells、stack 组合、form、button 和 Action，见 S/view/src/lib.rs:33–99 及组件表。缺旧文档直接解析。 |
| validateViewBlock/validateViewDocument、isPlainObject、normalizeTone/normalizeViewIcon、resolveViewText、isSafeViewUrl、actionSafetyLevel | 通的是 S/view/src/check.rs:108–116 → P/placed.rs:102–106、P/pages.rs:42–45,167–168。缺旧校验函数和安全等级转换。 |
| getSurfaceCapabilities、resolveMacosWidgetListLimit、adaptViewForSurface、fromCommandView/toCommandView、fromMobileCard/toMobileCard、fromTrayCard/toTrayCard | 缺自动裁剪和双向适配。S/plugin/src/env.rs:72–76 给出 frame、is_visible。 |
| createTestHost、provide、call、command、config/setConfig、readData/readJson/writeData、secrets、windows/windowEvent、setLocale、disable/enable/restart/stop、status/idle、expectStatus/expectCalled/expectPublished | 通的是 S/plugin/src/fake.rs:121–239,377–427,649–742 的 Fake、serve、command_with、setting、change_settings、emit、calls、stop。缺完整的进程、窗口替身和同名断言。 |
| FakeClock.now/advance/runDue/next/runAll/timers/pending/setTimeout/clearTimeout/setInterval/clearInterval、FakeFetch.route/fallback/reset/calls、json、matches | 用 Fake.at/pass/now 和 S/system/net/src/net.rs:227–240 的 answer/asked。缺 JS 时钟队列和 fetch 路由匹配。 |
| renderSlot、html/text/find/findAll/getByText、idle/click/input/press/emit/serviceEvent/setLocale/rerender/unmount、before/after/beforeEach/afterEach/describe/it/test/assert | 通的是 Fake.render/texts/click/type_into/submit/emit/show/hide、Fake 拖行等，S/plugin/src/fake.rs:322–345,399–427,521–649、fake/data.rs:36–93。缺 DOM 快照和 JS 运行器。 |

### 对宿主开放的辅助函数

旧 B/host/index.mjs:1–35、B/host/index.d.mts:166–203,290–387,445–477、B/app/host.mjs:1–40、B/client/index.mjs:1–11 还导出下列函数。它们可供开发工具和自建宿主使用，不应算成第三方在运行中有权控制主程序。新版均未查到同形 JS 导出。

| 旧接口 | 主程序对应实现或去向 |
|---|---|
| startHost、status/pluginStatus、watchStatus、isPluginUnloading、info、sampleMemory、fault、diagnose、classifyFailure、reloadDev、bisect、settle、stop | F/engine.rs:220–318,423–447、K/kernel.rs:342–373、K/diagnostics.rs:130、K/hunt.rs:184–218。只覆盖启动、状态、诊断、开发更新和排查。 |
| kindOf/layerOf/workerDomainOf、isFoundationPackageId/isMainHostOfficialAllowed/isVerifiedOfficialOption、access/saveAccess、restrictedIds/isolatedIds | F/engine.rs:119–125 的安全启动选全部、官方或全停，A/sandbox/src/sandbox.rs:72–85 分进程。旧权限分层不照搬。 |
| clients/watchClients、dormantSlots/slotPoints/wakeClient、timers/rustListeners、services/watchServices、connected/publish、attachWindows/windowCall/dropSubscriber | 缺原监视与唤醒 API。K/hub.rs:194–237 和 K/kernel.rs:518 起是内部消息订阅，缺作者可查目录。 |
| openWindowSocket、peerConnected/issueWindowToken/refreshShells/publish/windows/subscribers/close、shareModules、loader.sync/status/stop、bridge.call/subscribe/deliver | 缺旧窗口通道和 JS 模块生命周期。P/pages.rs:47–143 收取原生页面事件。 |
| RustBridge.install/attach/counts、call/on/handle、isRustCallerAllowed、serviceError/rustError、HostLocale.install/current/set/watch、store.set、locale.bind | 缺旧私有调用，改用 S/api/src/contract.rs:30–52 的 Failure 以及 K/opening.rs:63–78 的语言处理。 |
| readBuiltins/builtins、normalizeMigrationSpecs、prepareBuiltinMigration、readMigrationState/writeMigrationState、runStage1Validation、dataDirOf、readManifest | K/package.rs:25–45、S/plugin/src/env.rs:56、app/migrate/src/legacy.rs:131,182。内置清单加载和阶段迁移不再是作者扩展点。 |
| connectRemoteForwards/installRemoteExtensions/invokeRemoteCallback/installRemoteSeams、PluginExtensions、PluginIntents、checkSafePayloadFile/intentsDef/resolveCommandViewHandoff/sanitizeTypedPayload | 缺通用反向桥和载荷转换，见 G05、G12。 |
| PluginMacosWidgets/macosWidgetsDef、IslandSurface、PluginSound、setupHint、parsePluginUri | 岛面、放音、链接部分通，见同名服务表和 K/opening.rs:235–263。缺旧系统卡和设置提示。 |

### 清单、打包、工具与发布

旧来源为 [清单格式](v3-package.md) 第 15–51、55–86、87–142 行和 [作者清单](../../plugins/package.md) 第 52–96 行。工具表的旧文件均从仓库根 `packages/` 算。以作者可运行的命令为准，内部有校验或验签不代表作者能出包。

| 环节与旧导出 | 对照结果 |
|---|---|
| create-plugin 的 main、nameProblem、ownerProblem、normalizeOptions、fillTemplate、projectFiles、scaffold、isCheckout、findCheckout、devDependencies | 通的是 S/cli/src/plugin.rs:40–61、S/cli/src/new.rs:25–46 建 Rust 模板。缺 Node 模板、旧 checkout 和依赖推断。 |
| plugin-manifest 的 validateManifest、manifestSchema、isSafeRelativePath、parsePluginName、checkPluginName、parseRepository、serviceScope、ownsService、isReservedHostScope、slotScopeOf、canDeclareSlotPoint | S/cli/src/manifest.rs:9–66,107–130、K/names.rs:4–45、K/package.rs:91–152 有部分校验。name → id，displayName/description → title/summary，platforms → systems，保留 version/license/repository/icon/categories/keywords。缺旧 npm schema、模块类型、独立 slotPoints。 |
| parseVersion、isValidVersion、compareVersions、parseRange、isValidRange、satisfies、minVersion、isPrerelease | 新目录可选版本，A/market/src/market/index.rs:43–75、choose.rs:39 起。engines.fuyu 范围不能直接当 min_fuyu。缺作者 CLI 等价范围工具。 |
| parseCron/cronMatches/parseActivation/activationOf、parseIdleUnload/idleUnloadOf、isDangerousExtension/checkFileHandlers/fileHandlersOf | K/needed.rs:14–26,66–108 支持 start_if，K/package.rs:52–73 有 listens、cache，K/limits.rs:39 默认空闲 600 秒。fileHandlers → commands.opens_files。缺旧逐包 cron、可配闲置和文件选择冲突。 |
| checkExtensionSchema/validateExtensionSchema/validateExtensionValue/checkExtensionPoints/checkContributes/extensionPointsOf/contributesOf、isJsonValue、isAllowedSlotPropName/checkSlotPoints/slotPointsOf、isSemanticPayloadType/payloadBaseType/semanticPayloadMatches/semanticPayloadCompatible | 缺通用 extensionPoints、contributes、slotPoints、surfaces、extends 和意图载荷校验。provides/uses、points.replaces 见 K/install.rs:161–174。没查到自动扫描 uses、按 requires/enhances 版本联装和 inject 子上下文。 |
| checkThemes/checkMascots/checkSoundPacks、themesOf/mascotsOf/soundPacksOf、hasDeclarativeAssets/isAssetOnlyManifest、archiveKind/binaryTarget/binaryUrl/parseBinarySource/requirementsProblems | K/package.rs:37–44、K/unit/phase.rs:101–107 允许无代码且不启动。缺 themes/fonts/sounds/mascots 消费目录、套装和 binaries/runtimes 配套下载。旧 mobile、preview、experimental、nodeApis、builtWith 未查到一一对应项。network/permissions 不恢复为准入门槛。 |
| resolvePackageOptions、checkPackagePath、normalizeText、sha256Hex、packageDigest、collectFiles、packFiles、packDirectory、readPackage、packageFileName、createZip/readZip/zipEntryNames、executableKind | 通的是 A/market/src/package/mod.rs:19–22,60–166 的读包、路径、数量、大小及安装，signed.rs:33–44 计算摘要。缺同套作者写包命令。 |
| keyIdOf/publicKeyOf/generateSigningKey/signatureText/signDigest/verifyDigestSignature/signatureFileFor/signPackage/verifyPackage | A/market/src/package/signed.rs:5,33–55 有市场签名读取，不能推出旧双签包无转换可装。缺作者签发流程。 |
| plugin-cli/src/index.mjs:1–53 的 run、build、resolveBuildOptions/readManifest/builtManifest、builtinName、planEntries/sourceFor/selectFiles、sharedPath、check/compareDeclarations、pack | 通的是 S/cli/src/plugin.rs:11–66、manifest.rs:9–66、package.rs:90 起。host/client/isolation、JS 共享模块、源码与产物对比和独立 check/pack 缺。 |
| dev、defaultDataDir、registerDevEntry/unregisterDevEntry、devLogFile/hostInfoFile/readDevLog/followDevLog/formatRecord、readDiagnosis/diagnosisFile/diagnosisNote/explainProblem/fillDiagnosis、openInspector、inspectPluginData/pluginDataFolder/secretsIndexFile/resetPluginData | dev 通见首表。K/diagnostics.rs:107–130、K/kernel.rs:393–429 有内部诊断。没查到同名作者日志、检查器、读写开发登记和重置工具。 |
| callDevTool/devMcpServer/hostAlive/reloadPlugin/reloadReport/runDevMcp、defaultLocalApiConfigPath/handleMcpMessage/localApiClient/runMcp | S/cli/src/mcp/mod.rs:91,161 提供本机工具服务。缺旧开发宿主工具和确认重载结果的协议。 |
| inspectPackage/stagePackage/commitStaged/discardStaged/installPackage/uninstallPackage/writeInstalledToYml/removeInstalledFromYml/applyRevocationsToDir | K/install.rs:140–193 有暂存，K/roster.rs:74–114 持久化，F/market.rs:157 应用撤销。缺旧作者接口，不能直接换写 plugins.yml。 |
| checkCompat/engineFloor/interfaceUses/neededVersion/stableNames、upgrade/uncommitted、explainIssue/issueDocsUrl、agentDocsPath/agentRules/syncAgentRules、lintListing、reviewSources | 缺旧升级、兼容性扫描、规则生成与上架检查。S/GUIDE.md:7–31 是手工指引。 |
| icon/renderIcon/findGlyph/glyphFromSvg/searchGlyphs/assessTone/normalizeColor/toneDistance、preview/servePreview、tryPackage/tryPackageFiles、planShots/shots/findBrowser/bundleShots/findSample/planMatrix/shotsMatrix | 缺作者截图、图标、试用和多尺寸矩阵。组件 41 是插件页内预览。 |
| defaultKeyFile/loadSigningKey/generateSigningKey、commitFields/githubUrl/signCommitAt/signPackageFile、createGitHub/mergeSubmission/publish/submissionPath/submissionText | 缺面向作者的签发和上架命令。此处只读导出名，未访问个人资料。 |
| plugin-review 的 review/compareVersions/renderMarkdown/scanVersion/scanCode/diffLockfiles/parsePackageLock/parsePnpmLock/run/executableKind、dryRun/toolsRoot、sensitiveModule | 缺新版作者审核、依赖差异和隔离试跑工具。见旧 plugin-review/src/index.mjs:1–7、dry-run/run.mjs:11–33。 |
| plugin-market 的 parseName/validateIndex/validateRevoked/emptyRevocations/mergeRevoked/activeRevocations/revocationOf/actionRevocationOf/isExpired/openIndex/openRevoked/revocationsBehind/trustOverlaps/cooledDown/selectVersions/selectActionVersions | A/market/src/market/index.rs:140–241、revoked.rs:112–132、seal.rs:47、choose.rs:39 起有目录读取、撤销、时效和选版。缺对应作者库和旧动作选择工具。 |
| signedBytes/isPublicKeyEntry/isSignatureFile/signText/verifyText/commitText/signCommit/verifyCommit/endorsementText/endorseKey/verifyEndorsement/verifyVersionSignature/checkAuthor | A/market/src/market/sign.rs:11–52、author.rs:67 起有主程序信任与作者核对。缺对应公开签发库。 |
| actionKind/surfacesOf/parseTemplate/renderTemplate/renderValue/templateRefs/urlTarget/commandLine/summarizeAction/actionIdOfPath/actionPathOf/canonicalActionText/reviewActionText/checkAction/checkActionText | 缺开发包中的旧动作工具。旧 plugin-market/src/actions/index.mjs:6–30。建议留给动作契约和工具包，主程序不解释业务步骤。 |

另查到工具子模块的 keepAgentRules、namedHostImports、usedFeatures、scopeHashOf、scopeSelectorOf、splitTopLevel、scopeCss 和 ESLint 的 rules/configs（plugin-cli/src/agent-rules.d.mts:19、compat.d.mts:43–51、scopeCss.d.mts:3–6、eslint/index.mjs）。没查到新版同形导出。CSS 隔离只在选择兼容旧 React 时才需要。旧 SlotError、KeyBindingError、PackageError、BuildError、FuyuNotRunning、PublishError、UpgradeRefused 都是各自工具的错误类型，不能直接当新版协议码。

旧错误也要转。B/services.d.mts:70–80 的 bad-params、not-ready、no-method、peer-gone、timeout、bad-result 在 S/api/src/contract.rs:30–52 有对应码。新版 Failure 传 code 和 message，没看到旧 data 字段。no-event、failed、experimental-required 不应假定为稳定的一对一转换。K/shared.rs:192–221 区分未就绪和所选提供者不支持该版本，调用者要分别提示。

### 旧保证如何处理

按 [旧保证表](v3-guarantees.md) 原编号核对。两个 39 分列。以下是对应机制，没跑测试，不能据此认定次数、时限、内存和异常路径均达标。

| 编号 | 新版边界 |
|---|---|
| 1–5、64、6–7 | K/needed.rs:66–108、K/roster.rs:143–217、K/shared.rs:239–304 按条件启动和名单路由。缺旧必需依赖级联等待、反向停止、可选注入和单一 Cordis 实例保证。第二家可进名单，不能套用旧冲突失败断言。 |
| 8–14、17–18 | K/unit/phase.rs:242–305,363–420,445–545 和 K/system.rs:98–143 有失败、停机和释放路径。缺 Node apply/effect 处理。恰好一次、顺序、千轮无泄漏未证实。 |
| 15–16 | T/store.rs:54–56 → K/kernel.rs:724–738 → S/plugin/src/runtime.rs:121 通知设置变化。旧 YML 监听和只重启一家的行为不沿用。 |
| 19–22、46–49 | K/diagnostics.rs:107–130、K/unit/phase.rs:385–420、K/limits.rs:44–45 有日志和故障停用。默认 600 秒 3 次。缺 Node 未处理异步异常归属、定时器异常、同样的使用量和阈值。 |
| 50–53、61 | F/engine.rs:119–126,423–447、K/hunt.rs:184–218 有安全启动、开发更新和二分。没查到旧分层参数逐个兼容。 |
| 23–32、63、33–39（监督） | A/sandbox/src/lane.rs:86–199,214–262 有握手、消息、停止和断开，K/shared.rs:270–304 有 peer-gone 和超时。Node 管道、宿主离开、心跳替换、退避、退出时限需独立验收。 |
| 39–45（窗口）、54–56 | P/pages.rs:47–143、P/placed.rs:102–112 走树与消息。缺旧 WebSocket 快照、重连补齐、动态 import 和 React 插槽的同名覆盖顺序。 |
| 57–60、62、65–69 | S/api/src/macros.rs:25–85、K/source.rs:20–66、A/sandbox/src/sandbox.rs:72–120 有契约、来源和进程分组。旧私有 Rust 入口、内置清单、独立示例壳、Node worker/进程及接缝桥不能直接沿用。不恢复旧插件权限白名单。网络域名声明可保留作说明，不据此引入插件权限。 |

## 25 个点子

按上面的服务、接缝和组件走一次数据流。每个点子先看能否用 Rust 开发包做指定版本。允许自行写业务算法和调用户已装的程序，不预设用户另装一套桥接服务。「部分」指能做精简版，最后一列列明完整版所缺。联网和系统功能都按源码能力评估。跨项目的交付步骤 G01–G03 单列，不在每行重复。

| # | 想做什么 | 会调用什么 | 现在能做到哪 | 对应缺口 |
|---|---|---|---|---|
| 1 | 天气桌面卡 | net 请求预报 → timer 定时刷新 → widget、chart | 部分。单城市可显示。两张卡各记城市、设置里按搜索选站点还不行。 | G04、G08 |
| 2 | 待办看板 | todos + list 拖行 + sync.data | 部分。可做自己的看板。还缺工作区设置和独立卡片、提供者就绪提示、接管待办并搬数据、声明导入目标。 | G13、G04、G08、G07、G05 |
| 3 | 番茄钟 | timer.ensure/due/acted + time-text + banner | 可做核心闭环。用定时提醒按钮，不要求任意系统通知。 | — |
| 4 | 实时自选股 | net 拉快照 + chart + widget | 部分。轮询可用。指定行情源要求二进制 WebSocket 帧。还缺动态选源、各卡独立组合和免重画的实时价格。 | G11、G08、G09、G04 |
| 5 | 断点下载器 | net 请求 Range + fs.append/rename + progress | 部分。可自行记偏移。缺多文件投递目标、下载完成后带按钮的系统通知、普通队列窗和进度绑定。 | G05、G10、G06、G09 |
| 6 | RSS 阅读器 | timer + net + db + list | 部分。纯文字通。缺完整 HTML 正文、订阅分组设置树和后台新文的系统按钮。 | G14、G04、G10 |
| 7 | 智能家居面板 | net 调设备 + toggle + widget | 部分。HTTP 开关可做。所选网关要求本地明文 MQTT 长连，多房间实例、动态设备设置与仪表绑定不全。 | G11、G04、G08、G09 |
| 8 | 数据库客户端 | db 只读开 SQLite + table + code | 部分。本地库可做。远程明文 TCP 数据库协议、普通多窗口、连接档案编辑和接收数据库文件动作缺。 | G11、G06、G04、G05 |
| 9 | 录音转写 | 麦克风采集 → 音频分片 → net → timed-text | 阻塞。audio 只有播放和控制，无麦克风流。还需电平绑定、设备选择和发给笔记的动作。 | G18、G09、G04、G05 |
| 10 | 无边框游戏覆盖 | apps.front + windows.covered + 浮层计数 | 阻塞。缺透明穿透、跟随目标、实时数值绑定和自绘曲线。只评桌面叠层，不承诺独占全屏。 | G06、G09、G15 |
| 11 | 浏览器书签搜索 | fs 读导出文件 → search.source → shell-integration.open | 部分。已有搜索提供者时能做。缺提供者就绪提示、按配置选多个资料目录、接多文件导入。 | G07、G04、G05 |
| 12 | 第三方翻译引擎 | translator.engines.put/take/answer + net | 部分。登记和应答通。缺显示谁接收、动态模型配置、加入选词动作和直接接收选文的通用协议。 | G07、G04、G12、G05 |
| 13 | AI 工具箱 | ai.ask + 自定义工具 + 流式对话 | 部分。问答可做。缺工具发现登记、模型配置、工具分组、从其他插件接收内容。 | G07、G12、G04、G16、G05 |
| 14 | 无代码主题包 | 资源清单 → 外观预览 → 应用 | 阻塞。可无代码，但查不到主题目录消费者和切换回调。 | G17 |
| 15 | 动图贴纸 | image + small + 多张桌面贴纸 | 部分。静图可做。精灵动作、分别记位置和样式、点击穿透及免代码资源目录缺。 | G15、G08、G06、G17 |
| 16 | 日志监视器 | scan.tail + list 分页 + 文本筛选 | 部分。可持续读取新增行。多文件投递、普通独立窗、命中后系统按钮和更新速率绑定缺。 | G05、G06、G10、G09 |
| 17 | 串口调试器 | 端口枚举 → 字节收发 → code | 阻塞。缺串口服务和设备热插拔。还需串口配置和独立终端窗。 | G19、G06、G04 |
| 18 | Git 面板 | process.which/run 调已装 Git → diff | 部分。本地查看可做。缺仓库目录投递、按项目配动作、长任务通知和持久窗口。 | G05、G04、G10、G06 |
| 19 | 批量改名 | list 接文件 → table 确认 → fs.rename | 可做核心闭环。重名和撤回由插件记录。若从别的插件批量送入，缺标准分派。 | G05 |
| 20 | 日历订阅源 | net 拉日程 → calendar.source.put → calendar-month | 部分。可交日程。缺接收者选择、多个订阅源配置和每张卡只看一个日历。 | G07、G04、G08 |
| 21 | 邮件收件箱 | tls + db + 列表 + 正文 | 部分。可实现协议和纯文本。缺 HTML、账号设置树、独立撰写窗、后台回复按钮。 | G14、G04、G06、G10 |
| 22 | 截图翻译动作 | screenshot.actions + ocr + translator + viewer | 部分。装齐提供者可跑。缺多服务就绪提示、通用图片意图和选择目标引擎的动态设置。 | G07、G05、G04 |
| 23 | 播客桌面控制器 | media-session + audio + widget + waveform | 部分。可控制已有播放器。多实例电台、活进度和后台控制按钮缺。 | G08、G09、G10 |
| 24 | 局域网消息台 | 长连收信 → messages.post → 对话和回复 | 部分。可提交消息。指定服务只收二进制 WebSocket 帧。缺来源登记、对话跟底、就绪状态、独立窗和通知回复。 | G11、G12、G16、G07、G06、G10 |
| 25 | 划词摘录助手 | selection.get → notes.set → 可选接管笔记 | 部分。快捷键摘录可做。缺动作菜单、目标发现、分派、接管迁移和独立编辑窗。 | G12、G05、G07、G13、G06 |

几处会改变选型的细节：

- S/system/net/src/links/mod.rs:78–105,169–191 支持 ws/wss 文本和重连。第 4、24 项若能改用文本就不受二进制帧限制。S/system/net/src/tls.rs:57–81 是直接 TLS 或邮件升级，sockets.rs:22–28 只查监听者。第 7、8 项特指已有的明文局域网设备协议。
- S/system/data/src/db.rs:113–122 可以只读打开别的 SQLite 文件。S/system/data/src/scan.rs:49–56,196–203 有尾部事件。S/system/machine/src/process.rs:32–66,289–325 可跑外部程序和读输出。不需要为日志或 Git 再造专用系统服务。
- S/system/sound/src/audio.rs:139–154 是放音和调音，device.in_use 也不会交出麦克风字节。S/system/integration/src/notify.rs:152–166 读取其他程序通知，F/toasts.rs:43–63,248–269 的系统弹出实现尚非任意插件可直接调用的服务。

## 按影响排工

分母固定 25。每项列出受影响的点子编号，一项内去重，行之间可重叠。前两条按「作者能从工具交付，用户能辨认类型」计，第三条按选择 Node 写同一功能时计，跳过纯资源主题。它们不代表 25 个 Rust 原型都跑不了。其余按上表明确要求的功能计，没把「可能会用」算进去。同数按依赖与复用度排。人日为一个熟悉代码的开发者做到可联调的粗估，含定向用例，不含上架审批、真机排队和迁移全部旧插件。以下签名和字段都是提议。

| 顺位 | 缺口和建议入口 | 影响数和点子 | 改动落点 | 人日与并行条件 |
|---|---|---|---|---|
| G01 | 双运行时元数据与标识，`runtime: Runtime` | 25，1–25 | S/api/src/manifest.rs、A/market/src/market/index.rs、F/market.rs、T/window/shop.rs | 3–5，先定字段，可与 G02 设计并行 |
| G02 | 开发到发布，`plugin check/pack/inspect/publish` | 25，1–25 | S/cli/src/plugin.rs、package.rs、A/market/src/package/mod.rs | 8–14，和 G03 共用包样例 |
| G03 | Node 下载、进程、旧 ctx 和界面适配，`Runner::launch` | 24，除 14 | K/runner.rs、K/unit/phase.rs、F/engine.rs、+A/node/src/lib.rs、+S/node/index.mjs | 20–35，依赖 G01，进程和适配器可分开 |
| G04 | 插件设置树与动态选项，`options(key)` | 15，1、2、4、6、7、8、9、11、12、13、17、18、20、21、22 | T/spec.rs、T/window/plugins.rs、P/pages.rs | 7–11，可和 G05 并行 |
| G05 | 跨插件投递，`intents.find/dispatch` | 12，2、5、8、9、11、12、13、16、18、19、22、25 | S/api/src/manifest.rs、K/opening.rs、F/handed.rs | 6–10，先协调 G01 清单 |
| G06 | 普通窗口、定位和穿透，`window.update` | 10，5、8、10、15、16、17、18、21、24、25 | P/popups.rs、U/popup/mod.rs、A/shell/native/src/panel.rs | 9–15，可独立做窗口层 |
| G07 | 服务发现，`services.resolve/changed` | 8，2、11、12、13、20、22、24、25 | K/kernel.rs、K/shared.rs、Y/plugins.rs | 4–6，和 G04 并行 |
| G08 | 组件实例上下文，`Frame.widget` | 7，1、2、4、7、15、20、23 | S/api/src/surface.rs、P/faces.rs、P/desktop.rs | 5–8，和 G09 协调消息字段 |
| G09 | 实时绑定，`live.put/drive` | 7，4、5、7、9、10、16、23 | R/page.rs、P/pages.rs、Y/sound.rs | 6–10，源和控件分开 |
| G10 | 后台通知和横幅回执，`delivery/acted` | 7，5、6、16、18、21、23、24 | P/placed.rs、F/toasts.rs、S/api/src/message.rs | 5–9，和 G08 共用协议评审 |
| G11 | 二进制和直连，`links.send_bytes`、`tcp.open/read/write/close` | 4，4、7、8、24 | S/system/net/src/links/mod.rs、+S/system/net/src/tcp.rs、Y/net.rs、Y/links.rs | 8–13，两条传输分开 |
| G12 | 通用贡献，`points.define/list/invoke/changed` | 4，12、13、24、25 | +S/contracts/plugins/src/extensions.rs、Y/plugins.rs、K/roster.rs | 7–12，接 G07 后并行做文字、工具和来源 |
| G13 | 完整替换，`choose/next/export/import` | 2，2、25 | K/roster.rs、K/shared.rs、T/store.rs、+S/contracts/plugins/src/transfer.rs | 12–20，依赖 G07，数据迁移单拆 |
| G14 | 安全正文，`RichHtml { blob, remote_images }` | 2，6、21 | S/view/src/lib.rs、+R/draw/html.rs、P/assets.rs | 7–12，独立，默认不载外图 |
| G15 | 画布与精灵，`Canvas { ops }`、`Sprite { atlas, frames, action }` | 2，10、15 | S/view/src/lib.rs、+R/draw/sprite.rs、+R/draw/canvas.rs | 9–15，共用可见性，能拆两人 |
| G16 | 增量对话，`chat.append(id, turn, seq, block)` | 2，13、24 | S/view/src/lib.rs、S/api/src/message.rs、+R/kept/chat.rs | 8–12，和 G14 并行，复用列表和 Markdown |
| G17 | 无代码资源，`themes/fonts/sounds/mascots[]` | 2，14、15 | S/api/src/manifest.rs、K/package.rs、F/dress.rs、T/look.rs | 8–14，G01 定类型后独立 |
| G18 | 音频采集，`record.start/stop`、`chunk(id, blob)` | 1，9 | +S/system/sound/src/record.rs、Y/sound.rs、+A/system/sound/src/record.rs | 8–14，系统部分独立，电平交 G09 |
| G19 | 串口，`serial.list/open/read/write/close`、`changed` | 1，17 | +S/system/machine/src/serial.rs、Y/machine.rs、+A/system/machine/src/serial.rs | 6–10，独立，先约定热拔出错误 |

## 前十项怎么落地

以下为接口草案。涉及消息变更都要同步 S/api/src/message.rs 和手写解码 S/api/src/inbound.rs:31–72，S/plugin/src/runtime.rs、fake.rs 也要走同一路径。新增字段给旧包默认值。新增消息先协商支持版本，不能把旧包不认识的事件当成功。新工作区成员同步对应的 Cargo.toml。下列验收是待做的用例。

### G01　清单、目录、设置说同一种话

1. 在 S/api/src/manifest.rs 加 `Runtime { Rust, Node }`，小写序列化，缺省 Rust，未知值报错。S/api/src/lib.rs 导出。建议另加 `entry: Option<String>`。Rust 沿用 plugin.wasm，Node 要求包内相对 JS 入口。无代码资源没有入口，不随默认值启动进程。
2. A/market/src/market/index.rs:33–39,98–111,172 起给 RawListing、Listing 和转换过程加 runtime，同 id 的发行版先保持一致。K/package.rs:25–44 在解析后选入口。A/market/src/market/putting.rs:134–156 在现有 id、version 比较旁核对 runtime。目录和包不一致拒装并保留原版。手动包从自身清单读。
3. A/market/src/market/shelf.rs 的 Item → F/market.rs:75–100 的 good → T/shop.rs:40–56 的 Good → T/window/shop.rs:179。已装列表从 T/desk.rs:184–198 的 card 取 Manifest，把类型放进 T/source.rs:46 的 Card，在 T/window/plugins.rs:81 的 plugin 里画。两处共用 T/words.rs 的「Rust 插件」「Node 插件」和 “Rust plugin”“Node plugin”。保留原来安装状态和来源，窄窗不把类型挤掉。
4. 验收缺字段旧包、两类显式包、非法值、目录冲突、离线已装项、无代码主题。若允许同 id 换类型，先把类型下移到 Release，升级时并列显示新旧类型。

### G02　让作者能交出别人装得上的包

1. S/cli/src/plugin.rs 加 `new <dir> --runtime rust|node`、`check <dir> --json`、`pack <dir> --out <file>`、`inspect <file>` 和 `publish <file> --dry-run`。保持现有 build 产目录、dev 交热更新。Node 源可读 package.json 的 fuyu 段，构建后规范化为 plugin.toml，旧包导入必须显式选 Node。未知旧能力按字段报错，不能把旧 client 静默丢掉。
2. S/cli/src/manifest.rs 共用字段检查，返回 `Issue { path, code, message, severity }`。S/cli/src/package.rs:94–115 在读 Cargo 元数据前按项目类型分流。新增 +S/cli/src/pack.rs，固定文件排序、时间戳和输出排除规则。以 A/market/src/package/mod.rs:19–22,69–159、signed.rs:33–55 的读端为验收依据。SDK 不引用 app，双方用同一批公开样例核对摘要和包内容。
3. inspect 列明类型、入口、最低版本、服务、未支持插槽和签发状态。publish 先产出待审核清单和包摘要，签发服务独立处理，显式请求才提交。缺市场提交端协议时只出本地材料，不能显示已上架。
4. 验收两次打包字节一致，Rust、Node、纯资源各能被真实读端解析。缺入口、声明与构建物不符、超限、旧 React 专用包都给出可定位报错。

### G03　Node 生命周期和旧开发包桥

1. K/runner.rs:6–13 的 Launch 带 runtime 和已解析入口，K/unit/phase.rs:101–154 传递。F/engine.rs 装配按类型分派的 Runner。Rust 继续交现有 Sandbox。+A/node/src/lib.rs 实现 Runner/Running，K 不反向引用 Node 包。安装前在市场安装与手动安装汇合处调用 `ensure_node(platform, arch, version) -> Result<PathBuf, InstallError>`。开发包也走同一检查。
2. 运行时表锁定官方版本、平台、架构和预期哈希。同版本下载合并，临时文件验证后替换。网络中断允许重试，未完成不启用，旧版本照用。空安装、纯 Rust、纯资源不下载、不启动。最后一个 Node 插件停用后关闭对应子进程，运行时文件可留缓存。
3. +S/node/index.mjs 适配旧 apply(ctx)、services、commands、locale、config、storage、http、定时器和清理句柄。先收 Start，完成后回 Done(Ready.serves)。用 S/api/src/message.rs:71–101,116–146 的批消息映射 Call/Part/Done/Failed/Cancel、Watch/Signal/Unwatch、Publish、Render/Rows、用户动作和 Stop。异步操作不能阻塞读下一批。按调用 id 拆分，进程退出立刻结束未完成调用，沿用 peer-gone，不自动重放。
4. 旧服务名相同也按方法和事件表转换，例如 clipboard.history 走 clipboard-history.list。旧 plugin-view 文档先转 Node 树再由 R 分派。React、CSS、DOM 不能用此法等价呈现。开发工具逐个列出需重写的 client 和 slot，完整旧 React 兼容方案另定。
5. 验收两个 Node 插件同时首装只下载一次。Rust 调 Node、Node 调 Rust，至少覆盖分段、取消、订阅、停用重启、热换和异常退出。一个 Node 子进程退出后其他插件仍响应。首期估时不含整套 React 窗口兼容。

### G04　设置页允许插件补一块界面

1. S/api/src/manifest.rs 复用 Point::Settings，约定 `points = [{ kind = "settings.page/v2", id = "accounts", target = "self", section = "sources", order = 10, title = { zh = "来源", en = "Sources" } }]`。设置字段用 page、section 绑定。target 可指定已存在的页。K/package.rs 判重，每插件四页、每页四节，目标不存在先留在自己的页并显示原因。
2. T/desk.rs:184–198 的设置入口还要接受只有 Settings 接入点的插件。T/window/plugins.rs 和 T/spec.rs 先画静态项，再按本页、外来插件名、order、id 排附加树。外来分节标作者。用 F 的桥异步请求现有 kernel.render，传真实 Frame。切页发 visible(false)，丢弃旧请求。加载失败只在这一节显示重试。
3. 在 +S/contracts/plugins/src/settings.rs 定义 `settings.patch({ values, clear, expected_revision }) -> { revision }`，只改调用者自己已声明的设置。动态选项用 `settings.options({ key, items })` 推送，未就绪保留原值。Y/plugins.rs 调 K/kernel.rs:724–738，批量校验后一次提交，冲突回 conflict，变更合并成一次 settings_changed。敏感行复用系统存储，状态只显示是否设置。
4. 验收选项迟到不擅改选择、停用撤树、跨页撞名、两次并发保存、设置搜索、恢复默认、中英窄窗。无需自画的老插件继续用现有表单。

### G05　一次投递只落到一个目标

1. 给 S/api/src/manifest.rs 的 Command 加 `accepts: Vec<String>` 和 `fallback: bool`。定义 `Payload = Text(String) | Files(Vec<PathBuf>) | Image(BlobId) | Url(String)`。+S/contracts/plugins/src/intents.rs 定义 `find({ kind, count }) -> Vec<Target>`、`dispatch({ target, payload }) -> Receipt`。Target 用插件 id 和命令 id，Receipt 只确认已交到，不能宣称业务执行完。
2. K/opening.rs:235–263 把首个命中改成收集候选。文件声明按设计限八项，搜索兜底两项。F/handed.rs 继续处理文件和深链，多个文件处理者时列至多六个让用户选，取消零调用。外部文件打开和插件之间传路径保留各自的载荷格式。
3. Y/plugins.rs 复用命令分派，核对目标仍启用、类型和数量匹配。大图用 blob.lend，在对方完成或取消后释放借用。旧命令仍收到原值。验收无候选、选到半途卸载、重复点击、多文件顺序、取消和超限。peer-gone 后不改投第二家。

### G06　把插件窗口做成可管理的实例

1. 在 S/contracts/island/src/lib.rs 扩展 `open_window({ window, instance?, at? })`，补 `update_window({ id, bounds?, topmost?, click_through?, visible? })`、`windows(())` 和 `window_changed { id, kind, bounds }`。种类保持 popup、small，新增 normal、taskbar。旧参数默认单实例。
2. 在 K/opening.rs 按调用者和本地 id 查声明，维护每家 8、全局 24、每家一个任务栏候选。P/popups.rs:46–53,127–153 现在只识别两类。普通窗口新建 +U/plugin_window.rs，参考 U/popup/window.rs，任务栏接 U/taskbar/mod.rs 的 StripHost。由用户选择唯一任务栏占用者，另一家拿 busy。穿透必须同时有可恢复操作，例如托盘命令。
3. A/shell/native/src/panel.rs 处理平台差异。不支持就回 unsupported。关闭、更新、崩溃、显示器拔出都要回收、校正位置并发可见性。验收折叠、展开、贴边、托盘隐藏、窗口超额、跨屏和停用后无残留。

### G07　先知道谁能接，再决定是否显示按钮

1. +S/contracts/plugins/src/services.rs 提供 `resolve(names: Vec<String>) -> Vec<ServiceStatus>`、`changed -> { revision, names }`。每条含 name、provider、phase（missing/off/starting/ready/failed）、revision。首期只报告已知字段，拿不到方法清单就标 unknown。别把 uses 当成实际提供。
2. 在 Y/plugins.rs 用 K/kernel.rs:342–373,478–496 的插件状态和持有者，加 K/shared.rs:184–229 的系统分支。按精确版本判断能否调，家族只决定人选。安装、替换、启动结束、停用都递增版本号，订阅后先取快照，发现跳号全量重取。
3. T/window/plugins.rs 显示缺哪项、谁提供、如何启用。让搜索、日历、翻译类作者可区分「没装」和「正在启动」。验收缺服务仍能开主页面，换人不重启调用者，旧客户端得到 not-ready 而非无限等待。发现结果不替代调用时检查。

### G08　同一组件摆两份时能分清点击

1. S/api/src/surface.rs 的 Frame 增 `widget: Option<WidgetContext>`，含稳定 instance、place（home/desktop）、size、config、revision。S/api/src/inbound.rs:54–58 同步手写解码。Frame 目前是 Copy（S/api/src/surface.rs:57），若加入字符串和配置就去掉 Copy，改 S/plugin/src/env.rs:72 和所有取值处用借用或 clone。按插件、组件 id、摆放实例存，不能靠当前序号或宽高作身份。
2. P/faces.rs:48–52,93–107 用 Piece 的稳定标识填帧。P/home.rs 和 P/desktop.rs 沿用已有摆放持久化。UserAct、Rows 请求、可见性需要同一实例上下文，S/plugin/src/cx.rs 暴露 `widget_instance() -> Option<&str>`。定义 `widget.update({ instance, expected_revision, patch })`，只更新这一份。
3. 配置入口与 G04 共用控件，默认空配置。验收两个同尺寸城市卡分别操作、排序、重启、隐藏其中一个、删除再添加，旧回包不能写到新实例。旧包只读 Frame 原字段。

### G09　让实时控件读得到，也写得回去

1. 沿用 R/walk.rs 扫出的 channel 和 R/page.rs:114 的 set_live。定义 `live.put({ name, seq, value })`，value 为数值、带基准时间的进度或有限样本。默认以插件 id 隔离。内置源先接 audio.volume 和 screen.brightness，走既有系统订阅。
2. P/pages.rs:166 把 Drive 路由到注册的可写源。R/draw/control.rs:76–105 在拖动时发 Drive，松手把最终值交给动作。写入合并，结束时一定提交最后值，忽略旧 seq。只读源拒写并恢复上一个值，断源显示未知。自定义源用 `drive { name, value, final_value }` 通知所有者。
3. 每页只订阅正在显示的通道，最后一个使用者消失释放订阅。验收两个同名通道不串值、拖动不整树刷新、隐藏后停更、再显示先给当前值、表单滑条和普通滑条一致。区分现有插件自行发动作的 live 标志与 bind。

### G10　告诉插件这条提醒去了哪里

1. 保留 cx.banner/hide_banner 唯一岛内入口。P/placed.rs:84–88 将通知结果按原插件、横幅 id、revision 送回。S/api/src/message.rs 加 `Delivery { surface, revision, state }`，取 shown、queued、unavailable，S/plugin/src/lib.rs 加默认空的 `banner_delivery(id, state, cx)`。关闭仍走 Closed，包括 HandedBack（S/api/src/message.rs:55–66）。
2. +S/contracts/plugins/src/notifications.rs 定义 `show({ id, title, body, actions, replace }) -> Delivery`、`close(id)`、`acted { id, action, seq }`。F/toasts.rs 复用现有系统出口和回调，入口通过 F 装配，不能让 Y 依赖 F。系统不可用回 unavailable。需要二选一时由同一 id 的投递策略决定，禁止岛和系统同时响应一次动作。
3. 验收勿扰、锁屏、排队后撤回、同 id 更新、旧按钮晚到、停用、重启补送。每次操作最多一次，没能显示就把决定权及时交还调用者。普通定时仍用 timer.due/acted。

### 开工顺序和同文件冲突

先单独确定 G01 的字段和 G02 的三个包样例。G03 先用假的安装源，G04 先用已有 Settings，G06 先接普通窗，互不等待。S/api/src/manifest.rs 由一人合并 G01、G04、G05 的字段。G08–G10 的入站消息和手写解析一起定。P/pages.rs 只保留分派，把设置、实时源、回执拆到各自模块。Y/plugins.rs 接入的新服务也各自新建文件，避免几路同时改注册逻辑。

## 样本没覆盖的工作

以下均为 0/25，不能因为这批点子没选就当成完成。按前文证据排在样本需求之后。旧版刻意退役的 runner、布局替换、私有 Rust 调用、插件权限门禁不列开发项。

| 仍缺什么 | 建议接口 | 改动位置 | 人日与并行 |
|---|---|---|---|
| 中心图案、引导 | `points[].kind` 复用 Center/Onboarding，`skip`、`demo`、`complete(step)` | P/placed.rs、+P/center.rs、+T/window/onboarding.rs | 5–9，可拆两人 |
| 旧配置和生命周期 | `migrate(from, to, snapshot)`、`storage.watch(key)` | S/plugin/src/lib.rs、K/unit/phase.rs、K/store.rs | 6–10，与 G03 协调 |
| 服务兴趣、定向发布 | `interest(signal)`、`publish_to(owner, value)`、`withdraw(service)` | S/plugin/src/cx.rs、K/hub.rs、K/unit/heard.rs | 4–7，接 G07 |
| 活动、命令视图和局部按键 | `activity.put/remove/pressed`、`commands.view(id, filter)`、`keys[]` | S/contracts/plugins/src/commands.rs、Y/plugins.rs、P/pages.rs | 8–14，与 G05 共用命令身份 |
| 账号、设备认证 | `accounts.status/sign_in/request/sign_out`、`biometrics.available/authenticate` | +S/system/integration/src/accounts.rs、Y/integration.rs | 10–18，可按平台拆 |
| 输入、指针、系统状态 | `pointer.regions/changed`、`input.key_tap`、`context.snapshot`、`audio.outputs` | Y/input.rs、Y/machine.rs、Y/sound.rs、Y/desktop.rs | 12–20，各能力独立 |
| 手机面板和系统小组件 | `surfaces[]`、`publish(view)`、`on_action` | S/api/src/manifest.rs、Y/phones.rs、+A/shell/native/src/mac/widgets.rs | 12–20，等 G08 |
| 资源加载与控件细节 | `ImageSource::Url/Qr`、`Stack.scroll`、`Input.error`、`Popover.open`、`Video.range` | S/view/src/lib.rs、R/draw/stack.rs、R/kept/input.rs、R/draw/popover.rs、+R/draw/video.rs | 15–25，可按控件拆 |
| 作者预览、审核和诊断 | `plugin preview --matrix`、`plugin doctor`、`plugin diff` | S/cli/src/plugin.rs、S/plugin/src/fake.rs、K/diagnostics.rs | 8–14，复用 G02 的 Issue |
| 旧业务服务的兼容层 | 按旧表逐方法列 `from/to/unsupported`，优先解决同名异义，缺提供者时回 not-ready | +S/node/services.mjs、S/contracts/ 各业务契约 | 先用 4–7 人日做映射框架，各业务另估。等 G03，主程序不补业务 |

## 需要拍板

1. Node 的兼容目标是否包括不改源码的 React 客户端。建议先让旧 host 和声明式视图跑通。若要原样运行任意 React 窗口，需要单独的 Web 渲染方案和工期。
2. 「独立进程」按每插件一个还是所有 Node 插件一个。建议共用已下载的运行时文件，每个启用的插件单独运行，代价是多占内存。
3. 同一插件是否可以在升级时换 runtime。建议首版固定同 id 的运行方式。无代码资源仍按缺省值解析，但界面优先显示资源种类，避免误报正在运行代码。

