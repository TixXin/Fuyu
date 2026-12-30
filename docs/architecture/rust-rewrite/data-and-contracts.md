---
status: active
last_reviewed: 2026-12-23
---

# 落盘数据和对外契约：重写时必须一样的行为

给「整个浮屿改写成 Rust」对着验收用。写的是现在的代码怎么表现，不写怎么重写。底稿按 `b49c50feb` 写，之后到 `b2ed0c930` 的修复逐笔补过。

- 以代码为准。和现有文档对不上的在「[和文档对不上的](#和文档对不上的)」，没核实的在「[没核实的](#没核实的)」。
- 例子里的值都是编的。
- 「家目录」指 `~/.fuyu` 或它的替代位置；「应用数据目录」指 Windows `%APPDATA%\com.tixxin.fuyu`、Mac `~/Library/Application Support/com.tixxin.fuyu`。
- 坏了怎么办，用四个词：**备份恢复**（坏的改名留下，用 `.bak`）、**报错不覆盖**（读不出就不许写）、**当空**（当没有，下次保存盖掉）、**重建**（缓存类，删了会再生成）。
- 「能不能删」指用户在浮屿退出后手动删：**能**＝只丢缓存或界面状态；**丢数据**＝用户的内容没了；**别删**＝会留下清不掉的东西或丢安全记录。

目录：[1 家目录在哪](#1-家目录在哪) · [2 settings.json](#2-settingsjson) · [3 localStorage](#3-localstorage) · [4 家目录里的文件](#4-家目录里的文件) · [5 应用数据目录和别处](#5-应用数据目录和别处) · [6 备份和回退](#6-备份和回退) · [7 同步](#7-同步) · [8 更新](#8-更新) · [9 注册表和开机自启](#9-注册表开机自启文件关联) · [10 凭据](#10-凭据) · [11 启动单实例深链命令行](#11-启动单实例深链命令行) · [12 本地接口、审批、MCP、钩子](#12-本地接口审批mcp钩子) · [13 插件包和市场](#13-插件包和市场) · [14 导入导出](#14-导入导出格式) · [15 卸载](#15-卸载) · [16 Windows 和 Mac 不一样处](#16-windows-和-mac-不一样处) · [17 必须保住的规则](#17-必须保住的规则) · [18 可以搬的测试](#18-可以直接搬去验收的测试)

## 1 家目录在哪

一句话：用户的数据都在一个文件夹里，位置能换，也能带在 U 盘上。入口：设置里的「数据文件夹」（换位置，重启生效，旧文件夹不删）、环境变量、便携标记文件。

按这个顺序取第一个能用的：

| 顺序 | 来源 | 条件 |
|---|---|---|
| 1 | 环境变量 `FUYU_HOME` | 去空白后是绝对路径；相对路径忽略，接着看下一条 |
| 2 | 便携：exe 旁有 `fuyu-portable.txt` → 旁边的 `data\` | 只在 Windows 非商店版；先试写 `.fuyu-write-test`，写不进就退回下一条并提示 |
| 3 | 指针文件：应用数据目录的 `home.json` | `{ "home": "D:\\FuyuData" }`；允许 BOM；坏的或相对路径忽略 |
| 4 | `%USERPROFILE%\.fuyu` / `~/.fuyu` | 默认 |
| 5 | 应用数据目录 | 连用户目录都取不到时 |

- 开发版（lane）不走上面的顺序，直接用自己的应用数据目录 `com.tixxin.fuyu.lane-<编号>`。
- 来源是 `FUYU_HOME` 时，不自动改写用户机器上各家 Agent 的钩子（`760ba52d2`）。
- 旧数据搬不动时，这一次留在应用数据目录跑，下次再搬。
- 换位置：新文件夹里没有浮屿的数据，就把当前家目录整个复制过去（`fuyu.lock`、`home.json` 不复制）；已经有就直接用它的。复制期间新文件夹里有空文件 `home-copying`，做完才删；它还在就是上次没复制完，再换一次会重新复制，不会当成已有数据直接切过去（`c2d87f155`）。
- 新文件夹和当前家目录是同一个，或一个在另一个里面，就在动手之前拒绝，报 `home.overlaps`；比较前先解开软链和 `..`，Windows 和 Mac 不分大小写（`376ad3f9a`）。
- 锁：家目录的 `fuyu.lock` `{ "computer": "PC-A", "pid": 1234, "at": 1766400000000 }`，每 60 秒刷新，3 分钟没刷新算失效。`at` 在未来（那台电脑的时钟超前）时不比时间，看 3 分钟：内容或修改时间变了就当还在用，没变就当没人用，读不出按还在用算。**另一台电脑**持有新鲜的锁时退出：Windows 弹提示，Mac 只往标准错误写一行，没有弹窗；同一台电脑不拦（电脑名取 `COMPUTERNAME`，Mac 取 `scutil --get ComputerName`，不分大小写）。落到第 5 条（应用数据目录）时不查也不写锁。退出时只删自己的锁。
- 写文件的统一做法：先写 `<文件>.tmp` 再改名；没权限或被别的程序占着时等 50/100/150 毫秒重试，写临时文件那一步也一样；Mac / Linux 上这样写的自己的文件权限 0600，不跟着软链走（`todos.json`、剪贴板图片、插件宿主写的文件不走这套，没设权限）；改别的程序的文件时保留它原来的权限。用户没法重做的数据改名前先落盘（`811d51f59`）。

## 2 settings.json

一句话：用户设置的正本，在家目录。各窗口的 localStorage 是它的镜像。

```json
{
  "app": "fuyu",
  "version": 1,
  "exportedAt": "2026-12-22T08:00:00.000Z",
  "keys": { "fuyu-locale": "zh-CN", "fuyu-settings": "{\"appearanceMode\":\"dark\"}" },
  "newerValues": { "exportedAt": "2026-12-22T08:00:00.000Z", "noScreenshotHistory": true },
  "newerTuckChoices": { "exportedAt": "2026-12-22T08:00:00.000Z", "onlyWhenFilled": ["chrome"] }
}
```

| 项 | 现在的规则 |
|---|---|
| 谁写 | 只有内核写。页面交 `{ key, before, after, tidied? }`，内核三方合并：`before` 和 `after` 一样的不动；对象只比第一层字段，嵌套的对象整个换；数组每一项都有不重复的 `id`（或 `process`）时逐条合并，否则整个换成 `after`。`tidied` 是页面只是补了默认值、用户没动过的第一层字段，文件里现在的值和 `before` 不同就不碰（`3e644e758`） |
| 谁读 | 内核（下节「核」列的 27 个键和 `fuyu-update-channel`；名单里还有 `fuyu-calendar-eve-reminded`、`fuyu-integration-health-dismissed`，但这两个键进不了文件，内核读到的总是没有）、各窗口、同步、更新备份、`fuyu profile` |
| 哪些键进得去 | 第 3 节表里的 43 个备份键，加 `fuyu-update-channel`（只在本机，不同步、不导出） |
| 格式要求 | 带换行的缩进 JSON，≤4 MiB；每个键以 `fuyu-` 开头、值是**字符串**，有一个不合格整份算坏；`app` 必须是 `fuyu`、`version` 必须是 1；允许 BOM；不是 UTF-8 也算坏 |
| 不认识的键和顶层字段 | 原样留在文件里，不给页面 |
| 文件没了 | 只接受页面交来的整份设置，据此重建；在那之前内核自己改单个键会失败 |
| 文件坏了 | 先复制成 `settings.json.damaged`（只有一份，下次再坏会盖掉），再接受整份 |
| 文件读不出（被占用、没权限） | 报错，不当成没有，不写 |
| 第一次由内核写之前 | 把原样的 `settings.json` 和 localStorage 存进 `settings-before-kernel/` 的 `settings.json` 和 `local-storage.json`（后者 ≤32 MiB），只留第一份 |
| `newerValues`、`newerTuckChoices` | 旧版本会丢掉的新选项的副本。启动时发现顶层 `exportedAt` 比副本里的新，说明旧版本写过，就把丢掉的补回来（`a18d2ec03`、`0f99438bd`、`e840c3607`）。补回来的记在副本的 `putBack` 里；要等某个窗口真的读到补回后的设置并确认，才更新副本、才提示用户，没确认的下次启动再补（`3e644e758`）。文件太大时先丢这两份 |
| 改动时间 | 旁边的 `settings-sync-meta.json` `{ version: 1, keys, fields, records: { "<名单>": { items, order?, tombstones: [{ id, deletedAt, deviceId }], putBack? } } }`，给同步用。读不出：这次存设置失败，页面留着改动再试，设置这一类这一轮不同步；坏了、或版本比认识的新：改名 `.bad-<毫秒>` 留底，重新记（`4fb1e70e6`） |
| 通知 | 事件 `settings-sync-applied`；内核内部 `settings.changed` |
| 能不能删 | 能，窗口里还有镜像时会重建；镜像也没了就回到默认 |

两份副本的全部字段（都可省，没有要记的就不写）：

- `newerValues`：`exportedAt`、`noScreenshotHistory`、`titleOnly`、`titleOnlySince`（同步时间戳）、`presetOrder: [id]`、`presets`（第 6 个起的预设，旧版本只留 6 个）、`presetTimes: { "<id>": 时间戳 }`、`widgetPresets: { "<id>": { preset, material?, opacity?, blur? } }`、`notFullscreenApps: [{ process, name }]`、`pluginEngines: { provider?, models?, disabled? }`、`putBack`。
- `newerTuckChoices`：`exportedAt`、`onlyWhenFilled: ["<进程>"]`、`appsOff`、`scenesKept`、`putBack`（`"appsOff"`、`"scenesKept"` 或进程名的数组）。

`fuyu-settings` 里 329 个字段，每个字段的默认值和范围归各功能的清单；同步方式以 `src/desktop/tauri/crates/fuyu-kernel/src/sync/settings_whitelist.json` 为准：270 个同步、46 个只在本机、12 个只在第一次合并时取对方的、1 个按 `id` 合并（`todoProjects`）。名单里没有的字段和键一律当只在本机。

- 只在本机的 46 个：`topEdgeLayoutVersion`、`customFontId`、`installedFontName`、`collapsedScale`、`expandedScale`、`marginY`、`islandMonitor`、`menuBarPlacement`、`islandForm`、`maxPanelHeight`、`panelWidth`、`sharePageSize`、`pageSizes`、`notchWingMax`、`collapsedWidthExtra`、`collapsedFixedWidth`、`collapsedStripPercent`、`agentKeepAwake`、`agentKeepAwakeScope`、`agentKeepAwakeOnBattery`、`agentKeepAwakeDisplay`、`agentHooksAutoInstall`、`agentHooksAutoUpdate`、`windowsDark`、`pageDigitModifiers`、`pageNextShortcut`、`pagePreviousShortcut`、`islandLayerShortcut`、`islandLayerShortcutChosen`、`islandExpandShortcut`、`sideHeight`、`lyricsFolder`、`lyricsTaskbar`、`notchRingPanelStyle`、`notchRingSpaceSwitch`、`notchRingSpaceNumber`、`gameDoNotDisturb`、`gameAutoTuck`、`maximizedAutoTuck`、`browserAutoTuck`、`appAutoTuck`、`tuckScenesKept`、`gameModeApps`、`notFullscreenApps`、`powerMode`、`hoverTakesKeyboard`。
- 只在第一次合并时取对方的 12 个，之后各管各的：`todoEnabled`、`musicEnabled`、`agentStatusEnabled`、`agentTitleEnabled`、`shelfEnabled`、`translationEnabled`、`screenshotEnabled`、`deviceUseIndicator`、`levelPopup`、`deviceAlerts`、`calendarEnabled`、`mailEnabled`。
- 用户勾了才同步的 6 组：`translationProvider`（翻译设置里的服务、模型、自定义服务）、`screenshotCapture`（`printScreen`、`record`）、`agentSoundOutput`（`volume`、`pack`）、`agentPushDelivery`（`enabled`、`channel`）、`qqMail`、`collapsedItems`（`fuyu-collapsed-items`、`fuyu-island-pages`、`fuyu-side-docks`、`fuyu-page-icons`、`fuyu-custom-panels`、`fuyu-collapsed-text`）。

## 3 localStorage

一句话：界面侧的存储，键都以 `fuyu-` 开头。WebView 数据目录里，删掉等于清空界面状态。逐键的完整格式见 [storage-keys.md](../contracts/storage-keys.md)。

读到坏 JSON、值不认识、被系统禁用时：一律用默认值，不报错，岛照常能用（`eeb40abf8`）。

**新版从旧版搬时（[第 9 样小样](../../investigations/rust-rewrite/m0-09.md)定的）：**

- LevelDB（`EBWebView\Default\Local Storage\leveldb`）和 SQLite（`EBWebView\Default\LocalStorage`）两种都要会读。现在的 WebView2 用 LevelDB，Chromium 正在换成 SQLite。两种同时在时按哪个定还没核实，核清之前不猜：用 `local-storage.json`，没有就请用户处理。
- **先关旧版再读**，开着读只当退路：LevelDB 新写的内容过十几秒都可能还没落盘，读到旧内容也不报错；SQLite 开着时根本读不了。
- **先拷到自己的临时目录再打开**，主库、`-wal`（Mac 还有 `-shm`）一起看：原地打开会改旧版的文件，只拷主库读到的是旧值。临时拷贝里是用户数据，读到一半被杀会留下来，下次启动要清掉。
- 旧版写完留约 1 秒再退（Mac 的 WebKit 写完马上退会整批丢掉）。
- 数据坏了、缺文件要报错。「一条都没读到」分开看：存储完好而且从没给任何网址存过，是空配置，照常升级；别的网址有东西、旧版的网址没有，是读错了地方，报错。空配置但 `settings.json` 里有同步过去的设置时也当读错。
- 旧版点「安装」时存一份完整的 `local-storage.json`，这一步保留：有这份文件时，存储换什么格式都读得到；和直接读出来的对不上时以它为准（日志被截短那类坏法，只看存储看不出读到的是旧的）。
- 待办、笔记、每日便签在 `todos.json`，**不从网页存储读**（那里的 `fuyu-notes`、`fuyu-daily-note` 是搬家前的旧份）。
- 改当天的每日便签要两处一起写：笔记里带当天日期的那一条（旧版界面读它）和顶层的 `dailyNote`。

### 3.1 会进设置文件、备份和导出的 43 个键

「同步」：同＝整键同步；本＝只在本机；选＝用户勾了那一组才同步；按 id＝逐条合并；字段＝逐字段定。「核」＝内核也读，岛关着时照样生效。

| 键 | 内容 | 同步 | 核 |
|---|---|---|---|
| `fuyu-settings` | 主设置对象 | 字段 | 核 |
| `fuyu-setting-presets` | 外观预设，数组，带 `id`，不限个数（0.4.1-beta.1 之前的版本只留 6 个，`0b86b16b2`） | 按 id | |
| `fuyu-locale` | `"zh-CN"` / `"en"`，纯字符串；`en` 开头的都算英文，别的都算中文 | 同 | 核 |
| `fuyu-translation-settings` | 翻译和 AI 服务选择、快捷键；不含密钥。`shortcut`（默认 Ctrl+Shift+F）、`selectionShortcut`（默认 Ctrl+Alt+T）只在本机 | 字段 | 核 |
| `fuyu-music-sources` | `[{ id, label, lastSeen }]` | 本 | |
| `fuyu-qq-notifications-enabled`、`fuyu-wechat-reminders-enabled` | `"true"` / `"false"`，缺省为开，是内置插件 `messages` 开关的镜像 | 本 | |
| `fuyu-wechat-expose-ui`、`fuyu-wechat-hide-taskbar-button`、`fuyu-wechat-watch-allow-mentions` | 布尔字符串；第一个缺省为关，后两个缺省为开 | 本 | 核 |
| `fuyu-wechat-watch-contacts` | 字符串数组，空＝全部提醒 | 本 | 核 |
| `fuyu-qq-mail-settings` | `{ accounts: [{ email, host, enabled }] }`，也读旧的 `{ email, enabled }`；一个账号都没有时删掉这个键 | 选 | 核 |
| `fuyu-qq-mail-remote-images` | 是否加载远程图片 | 同 | |
| `fuyu-collapsed-items` | `{ version: 1, items: [{ id, zone, hidden?, shelf? }] }` | 选 | |
| `fuyu-island-pages` | `{ version: 1, order, hidden, icons?, names?, placement? }` | 选 | |
| `fuyu-side-docks` | `{ version: 1, left, right, … }` | 选 | 核 |
| `fuyu-page-icons` | `{ version: 1, images: [{ id, data, mono }] }`，≤24 张，每张 `data` ≤60000 字 | 选 | |
| `fuyu-custom-panels` | `{ version: 1, panels }` | 选 | |
| `fuyu-collapsed-text` | `{ version: 1, notch: {…}, order? }` | 选 | |
| `fuyu-desktop-widgets` | `{ enabled, monitorKey, locked, opacity, widgets }`，默认 `enabled` 关、`opacity` 84；正本在 settings.json，按版本号比较后写 | 本 | 核 |
| `fuyu-screenshot-annotation` | `{ color: "#FF3B30", level: 1, fill: "none", box: false, recent: [] }`；`fill` 还有 `soft`、`solid`；`recent` ≤5 个颜色 | 同 | |
| `fuyu-screenshot-settings` | 快捷键、延时（默认 3 秒）、保存格式（默认 png）、历史天数（7）、卡片停留（3 秒）、恢复贴图（开）等，`version: 2`；`shortcuts`、`saveFolder`、`version` 只在本机，`printScreen`（默认关）、`record` 归可选组 | 字段 | 核 |
| `fuyu-save-directory` | 待办导出文件夹，纯字符串 | 本 | 核 |
| `fuyu-update-preferences` | `{ autoCheck: true, checkIntervalHours: 1, reminderMode: "badge", autoUpdate: "download", notificationUnavailable: false, lastNotifiedKey: null, skippedVersion: null, lastCheckedAt: null }`；间隔可选 1/6/12/24，默认和不认识的值都是 **1 小时**；`reminderMode` 还有 `notification`，`autoUpdate` 还有 `off`、`install` | 本 | 核 |
| `fuyu-agent-sounds` | 音效开关（默认开）、`volume`（70）、`pack`（`builtin`）、各事件、`quietWhenInFront`、`quietHours`（关，22:00–08:00）。新装时事件全开、`quietWhenInFront` 关；老用户从没存过这个键时，`start`、`ack`、`idle` 关，`quietWhenInFront` 开。`enabled` 只在第一次合并时取对方的，`volume`、`pack` 归可选组 | 字段 | 核 |
| `fuyu-agent-session-filters` | `[{ kind, value }]`，≤50 | 同 | 核 |
| `fuyu-plugin-notice-mutes` | 被静音的插件 id 数组 | 同 | 核 |
| `fuyu-agent-approval` | `{ onIsland, whenInFront }`。**新装两个都开**；以前用过浮屿（有 `fuyu-settings`）但没存过这个键：都关；存过但缺某个字段：那个算关。内核读不到键时 `onIsland` 当关 | 同 | 核 |
| `fuyu-agent-push` | 推到手机。默认 `enabled` 关、`channel` `bark`（还有 `ccConnect`）、`awayMinutes` 5（0/2/5/10）、`titleOnly` 关；事件里 `waiting`、`completed`、`failed`、`quotaReset`、`officialReset` 开，`quotaLow` 关。`server`、`mutedHosts`、`ccConnect` 只在本机，`enabled`、`channel` 归可选组 | 字段 | 核 |
| `fuyu-official-reset-feed` | 官网重置额度消息的订阅，默认关；间隔 15 分钟（5/15/30/60）；`codex`、`antigravity`、`claude` 三家默认勾上 | 同 | 核 |
| `fuyu-lyrics-offsets` / `fuyu-lyrics-source-offsets` | 歌词偏移毫秒：按歌（≤500）/ 按播放器（≤64）；±10000，100 一档，0 不存 | 同 / 本 | |
| `fuyu-tray-menu-layout` | `"entry"` / `"status"` / `"compact"`，纯字符串 | 同 | |
| `fuyu-voice-input` | `{ enabled: false, shortcut: "Ctrl+Shift+Space" }`；空串＝不注册；≤64 字。`enabled` 只在第一次合并时取对方的，`shortcut` 只在本机 | 字段 | 核 |
| `fuyu-todo-prefs` / `fuyu-calendar-prefs` | 待办、日历的扩展设置，默认值和范围见表下 | 同 | 核 |
| `fuyu-battery-prefs` / `fuyu-clock-prefs` | `{ showCurve: true, collapsedMode: "percent" }`（还有 `time`）/ `{ format: "24h", showSeconds: false, dateMode: "none", clickAction: "calendar", periodSize: "same" }`（`format` 还有 `system`、`12h`；`dateMode` 还有 `short`、`weekday`、`dateWeekday`；`clickAction` 还有 `none`；`periodSize` 还有 `medium`、`small`） | 同 | |
| `fuyu-break-reminders` | `{ enabled: false, items }`，≤8 条，间隔 ≤480 分钟 | 本 | 核 |
| `fuyu-shell-integration` | `{ enabled: false }`，系统右键和打开方式的总开关 | 本 | 核 |
| `fuyu-market-plugins` | 已装市场插件名单 `[{ id, source, enabled, config?, configOmitted?, configLocal? }]`，每个 `config` ≤16 KiB。由内置的 `updater` 在插件宿主里维护，本机的对账记录在 `data/updater/roster-local.json`，规则见第 23 条后面的「插件名单」 | 按 id | 核 |
| `fuyu-actions` | 动作文件的镜像 `[{ id, doc }]` | 按 id | 核 |
| `fuyu-plugin-storage` | 各插件存储的镜像 `[{ id, values }]`，每个插件 ≤32 KiB | 按 id | 核 |

`fuyu-todo-prefs`，不认识的值一律回默认（写成「默认（可选）」）：

- 默认开：`showElapsed`、`inlineSyntax`、`completionSound`、`markdownPriority`、`markdownProject`、`markdownSubtasks`、`markdownNote`、`timedReminderEnabled`、`recurrenceHolidayAware`、`showWeekSummary`、`showCarriedDays`、`deadlineReminderEnabled`。
- 默认关：`markdownElapsed`、`autoCompleteFromSubtasks`、`expandSubtasksByDefault`、`focusTimerEnabled`、`wrapUpReminderEnabled`。
- `sortBy` `manual`（`priority`、`createdDesc`）；`insertPosition` `bottom`（`top`）；`dayStartHour` 0（2–6）；`doneDisplay` `fold`（`inline`、`hide`）；`archiveRetentionDays` 0（90、180、365）；`focusTimerMinutes` 25（5–120）；`timedReminderLeadMinutes` 0（5、10、15、30）；`timedApproachingMinutes`、`timedOverdueMinutes` 15（5、10、30、60）；`dueReminderScope` `high`（`off`、`highMedium`、`all`）；`wrapUpReminderTime` `18:00`；`defaultProject` 空（≤80 字）；`defaultPriority` `none`（`low`、`medium`、`high`）；`noteTemplate` 空（≤2000 字）；`deadlineReminder` `dayBefore`（`off`、`sameDay`）；`deadlineApproachingDays`、`deadlineOverdueDays` 1（2、3、7）；`approachingAlertLevel`、`overdueAlertLevel` `weak`，`dueAlertLevel` `strong`（`off`、`weak`、`strong`）。
- 旧版本存的没有 `deadlineReminderEnabled`、`timedApproachingMinutes`、`approachingAlertLevel`、`dueAlertLevel` 时，照旧的 `deadlineReminder`、`timedReminderLeadMinutes` 等推出来，不是直接用默认。

`fuyu-calendar-prefs`：

- 默认开：`bannerEnabled`、`holidayEveReminder`、`pauseMediaOnJoin`、`hideDeclined`、`ignoreFreeInCountdown`、`mergeDuplicateEvents`、`showInternationalFestivals`、`includeTimedTodos`。默认关：`foldAllDay`、`showWeekNumbers`。
- `countdownScope` `all`（`meetingsOnly`）；`countdownFormat` `titleMinutes`（`timeTitle`、`compact`）；`holdMinutes` 5（0、15、-1）；`bannerMinutes` 1（0、3、5）；`agendaRange` `twoDays`（`sevenDays`、`week`）；`weekStartsOn` `auto`（`monday`、`sunday`）；`customMeetingDomain` 空（≤200 字）；`hiddenCalendars`、`noCountdownCalendars` 空数组；`calendarColors` 空对象，值是 `#rrggbb`。

### 3.2 只在本机、不备份的键

| 类 | 键 |
|---|---|
| 设置文件那边的记号 | `fuyu-update-channel`（`"stable"` / `"beta"`；也写进 settings.json 给内核读，没有时 beta 版本按 beta）、`fuyu-settings-file-synced`、`fuyu-settings-file-synced-keys`、`fuyu-settings-original-kept`、`fuyu-rollback-started`（有它时所有窗口都不许存设置） |
| 一次性迁移记号，值 `"1"` 或 `{ at }` | `fuyu-collapsed-text-default-v1`、`fuyu-collapsed-text-flash-v1`、`fuyu-glass-backdrop-default-v1`、`fuyu-agent-light-jellyfish-v1`、`fuyu-panel-fade-floor-default-v1`、`fuyu-todos-migrated-v1`、`fuyu-timers-migrated-v1`、`fuyu-legacy-switches`、`fuyu-notes-seeded-v1` |
| 待办旧数据（只在没有 `todos.json` 时读，给旧版本留着，不删） | `fuyu-todos`、`fuyu-active-todo`、`fuyu-current-date`、`fuyu-archives`、`fuyu-scheduled-todos`、`fuyu-daily-note`、`fuyu-notes`、`fuyu-last-saved-signature` |
| 只有这里有、删了就丢的用户内容 | `fuyu-daily-widgets`（喝水、习惯、打卡、便签、倒数日；按天的记录留 70 天）、`fuyu-quick-launch`、`fuyu-search-pins`、`fuyu-search-fallbacks`、`fuyu-actions-island`、`fuyu-collapsed-gestures`（`{ doubleClick, middleClick, wheelUp, wheelDown }`，默认都是 `"none"`）、`fuyu-tray-plugin-cards`、`fuyu-cc-connect-remote-paths`、`fuyu-position`（`{ x, y, edge?, along? }`）、`fuyu-timer-recents` |
| 授权和隐私记录 | `fuyu-agent-ask-callers`、`fuyu-screenshot-ask-consent`、`fuyu-plugin-surface-prefs`、`fuyu-qq-notification-access-requested`、`fuyu-permission-recheck`（Mac） |
| 防重复提醒 | `fuyu-todo-reminder-seen`、`fuyu-calendar-eve-reminded`、`fuyu-integration-health-dismissed`（后两个在内核的读取名单里，但从不写进 settings.json，内核实际读不到）、`fuyu-message-handled`（≤500）、`fuyu-agent-seen-turns`（≤300）、`fuyu-reset-credit-reminders`（≤200）、`fuyu-quota-reset-subs`、`fuyu-crash-notice-ack-at` |
| 对账用的指纹 | `fuyu-market-plugins-local`、`fuyu-actions-local`、`fuyu-plugin-storage-local` |
| 界面记忆 | `fuyu-last-page`、`fuyu-music-last-played`、`fuyu-about-tab`、`fuyu-about-contributors-view`、`fuyu-settings-whats-new`、`fuyu-settings-recent`、`fuyu-settings-layout`、`fuyu-notice-source-memory`、`fuyu-plugin-notice-senders`、`fuyu-screenshot-last-region`、`fuyu-screenshot-beautify`、`fuyu-page-icon-recent`、`fuyu-file-shelf-layout`、`fuyu-first-hints`、`fuyu-unread-item-tip`、`fuyu-onboarding-guide-version`、`fuyu-agent-hidden-sessions`、`fuyu-agent-editor-extension-dismissed`、`fuyu-search-usage`（≤300）、`fuyu-notice-pause` |
| 缓存 | `fuyu-builtin-switches-cache`、`fuyu-battery-history`、`fuyu-collapsed-overflow`、`fuyu-community-copy`、`fuyu-agent-tide`、`fuyu-timers` |
| 窗口之间递话，读一次就删或过一会儿作废 | `fuyu-settings-focus`（10 秒）、`fuyu-position-reset`（5 秒）、`fuyu-panel-preview`（2 秒）、`fuyu-caps-lock-demo`（5 秒）、`fuyu-todo-project-edit`（5 秒）、`fuyu-calendar-refresh-at`、`fuyu-translation-handoff`（60 秒）、`fuyu-onboarding-welcome`（5 秒）、`fuyu-onboarding-demo`、`fuyu-onboarding-director`（5 秒）、`fuyu-onboarding-mode`（15 秒）、`fuyu-onboarding-bundle`、`fuyu-onboarding-original`（不过期，主窗口下次启动时用） |
| 看着像键其实不是 | `fuyu-*-changed`、`fuyu-settings-updated`、`fuyu-hide-tooltip`、`fuyu-dismiss-island-overlays`、`fuyu-page-arrow-pulse`、`fuyu-desktop-widgets-storage-error` 是同窗口事件名 |
| 早删了，用户机器上可能还有 | `fuyu-plugin-pages`、`fuyu-plugin-market-favorites`；`fuyu-qq-auto-clear`、`fuyu-wechat-auto-clear` 只读不写 |

改名兼容：`focusd-island-*` 在前端最早一步复制成 `fuyu-*`，新键已有就不盖，旧键不删。删除时间见 [renames.md](../contracts/renames.md)。

## 4 家目录里的文件

除了写明「直接写」的，都是先写临时文件再改名。「落」＝改名前先落盘。

### 4.1 用户的内容

| 文件 | 结构（真实字段，值是编的） | 谁写 / 什么时候 | 坏了 | 能不能删 |
|---|---|---|---|---|
| `todos.json` | 见表下的例子；顶层、待办、归档、笔记里不认识的字段保留（子任务里的不保留） | 内核；每次改动；落，写完读回来比对。版本号对不上时把当前列表回给窗口合并 | 备份恢复：`.bak` 每次都写，坏的改名 `todos.json.bad-<毫秒>`；主文件没了但 `.bak` 在，也用 `.bak`；都没有才用 localStorage 旧数据。**读不出、或 `version` 大于 2：报错不覆盖** | 丢数据 |
| `todos-migration-backup*.json` | `{ at, fromAppVersion, sourceHash, keys: { "<旧键>": "<原样字符串>" } }`，不是待办文件的格式 | 从 localStorage 迁移时 | — | 别删：`sourceHash` 记着这份旧数据导过了，删了可能再导一次 |
| `todos.before-reimport-<毫秒>.json` | 同 `todos.json` | 重新导入前；留 3 份 | — | 能 |
| `todo/<日期>.md` | 每天的待办 Markdown，没设别的导出文件夹时放这里 | 导出时直接写，整份覆盖 | — | 丢数据 |
| `todo-reminder-seen.json` | `{ version: 1, days: { "2026-12-22": ["…"] } }` 每天 ≤200 | 内核；提醒过之后 | 当空，版本不是 1 也当空 | 能，可能重复提醒一次 |
| `file-shelf.json` | `{ items: [{ id, path, name, isDir, size, addedAt, pinned }] }`，上限默认 100（20–200），钉住的不算 | 内核；落 | 备份恢复（主文件没了也用 `.bak`）；暂时读不出就不改名不写，每分钟再读；坏条目逐个丢 | 丢数据（只丢列表，文件不动） |
| `clipboard-history.db`（SQLite，WAL，带 `-wal`、`-shm`） | 表 `meta(key, value)`（`schema` 是 `"1"`，还有设置、代码片段、删除记号、顺序）和 `items(id, hash, copied_at, body)`，`body` 是一条的 JSON，字段见表下 | 内核；每次复制 | **真的坏了**（完整性不对、版本不对、有一条读不懂）：三个文件一起改名 `.broken-<毫秒>`，另起新库并提示；`clipboard-history.json` 还在就从它补。**暂时用不了**（磁盘满、只读、没权限、被占用、读写出错）：库留在原处不动，这一次用 JSON 跑，也不清没人引用的图片；下次打得开时把 JSON 并进库，见第 17 节第 61 条（`c7c2a4ebf`） | 丢数据 |
| `clipboard-history.json` | `{ version: 3, settings, items, snippets, snippetTombstones, favoriteTombstones }`；默认用数据库，它是迁移前的正本，迁完至少留 7 天、开过 3 次才删，期间旧版本改过它就合并进来，用户删掉的条目也从它里面删 | 同上；落 | **当空**。用数据库时坏文件不动；只有不用数据库时，下次保存才盖掉 | 丢数据（迁完的能删） |
| `clipboard-images/<哈希>.png`、`<哈希>-thumb.png` | 图片、缩略图 | 同上；没有条目、也没有还能撤销的删除在用时才清（`11322708b`） | 那一条显示不出图 | 丢数据 |
| `clipboard-text/<名字>.txt` | 「当文本文件复制」时临时写的文件，正文本身在条目的 `text` 里 | 复制时直接生成；下次再写时清掉超过 1 小时的 | — | 能 |
| `clipboard-links.json` | `{ version: 2, settings: { notice, matching, blockedSites, onlySites }, links: [{ id, url, title, addedAt, sortKey, updatedAt?, deviceId? }], tombstones }` ≤1000；`matching` 是 `any` / `web`；两份网站名单各 ≤100 | 内核；落 | 读不出：书签的命令和书签的同步都报错、不写，下次用到再读；坏了：改名 `.bad-<毫秒>` 留底，从空的开始，没有 `.bak` 可用（`01bc6f2d4`） | 丢数据 |
| `screenshots/`、`screenshots/kept/` | 截图历史和缩略图，`kept` 里是钉住和待办用着的 | 内核；按天数清理；`kept` 不按天清，只在 `todos.json` 里的待办、笔记、归档都不再用它时才清（`cf9947ec8`、`467b72539`） | 少一张 | 丢数据 |
| `screenshot-pins/pins.json` | `{ version: 1, pins: [{ file, x, y, width, height, margin, density, opacity }] }`，`file` 是同一文件夹里的 `.png` | 主程序；贴图变化时；上次的贴图没全恢复完之前不写（`f173631d1`）；关掉「恢复贴图」就删整个文件夹 | 读不出、坏了、版本不是 1：清单和图片原样留着，这期间新贴的图不记；改截图设置、重开截图功能或重启时再读。文件不存在才算空（`93cccc475`） | 能，贴着的图没了 |
| `timer-standby.json` | `[{ id, durationMs, dueAt, outcome }]`，`outcome` 是 `rung` / `snoozed` / `removed`；插件宿主不在时由内核响铃 | 内核；空了就删 | 当空 | 能 |
| `pomodoro.json` | `{ run: { endsAt, minutes } \| null, finished: [] }`，`finished` ≤100 | 内核；页面打开时把完成的记进当天后删 | 当空 | 丢没记进去的几轮 |
| `fonts/<id>.<ext>`＋`<id>.json`、`sound-packs/<id>/pack.json`、`pets/` | 导入的字体（ttf、otf、woff、woff2，≤32 MB）、音效包（每个声音 ≤4 MB，wav、mp3、ogg、m4a、flac）、宠物 | 用户导入时 | 那一个不可用 | 丢数据 |
| `desktop-widget-media.json`、`.key`、`-cache/` | `{ grants: { "<id>": { id, mode, rootPath, label, ownerPlugin? } } }`：组件能读哪些图片或文件夹 | 用户选文件时 | 当空 | 能，要重新选 |

`todos.json`（版本 2）：

```json
{
  "version": 2, "revision": 41, "date": "2026-12-22", "activeTodoId": null, "dailyNote": "",
  "todos": [{ "id": "a1", "title": "示例", "completed": false, "createdAt": 1766400000000 }],
  "scheduled": [{ "id": "b1", "title": "示例", "date": "2026-12-25", "createdAt": 1766400000000 }],
  "archives": [{ "date": "2026-12-21", "todos": [], "dailyNote": "", "savedAt": 1766330000000, "savedToDisk": false }],
  "notes": [{ "id": "c1", "content": "示例", "createdAt": 1766400000000, "modifiedAt": 1766400000000 }]
}
```

- 例子里的字段除 `notes`、`activeTodoId` 外都必须有，少一个或标题为空、日期不对，**整份算坏**。
- 顶层可省：`notes`、`dailyNoteUpdatedAt`、`tombstones`（空了不写）、`migration: { version, fromAppVersion, at, sourceHash }`。
- 待办可省：`project`、`startedAt`、`priority`、`color`、`recurrence: { kind, interval, remaining, weekdays, month, monthDay }`、`deadline`、`carriedFrom`、`subtasks`（≤50）、`note`（≤1000 字）、`focusMinutes`、`focusedAt`、`entityId`、`seriesId`、`timeOfDay`（`"HH:MM"`）、`source`（≤32）、`externalId`（≤128）、`updatedAt`（同步时间戳）、`deviceId`。子任务是 `{ id, title, completed }`。归档可省 `filePath`、`updatedAt`；笔记可省 `title`、`pinned`、`dailyDate`。

剪贴板的一条：`id`、`kind`（`text` / `image` / `files`）、`hash`、`createdAt`、`copiedAt`、`favorite`、`note`、`preview`、`text`、`image: { width, height, byteSize, originalPath, thumbnailPath, thumbnailDataUrl }`、`html?`、`files?`、`fileImage?`、`source?`、`tags`、`ocrText?`、`masked`、`pinKey?`、`pinOrder?`、`truncated`、`editedAt?`、`private`、`fromSync`、`updatedAt?`、`deviceId?`。条数默认 30（5–500），代码片段 ≤100，默认快捷键 Windows Ctrl+Shift+W、Mac Shift+Win+V。

### 4.2 用户配的连接和选择

| 文件 | 结构 | 坏了 | 能不能删 |
|---|---|---|---|
| `calendar-sources.json` | `[{ "id": "c1", "kind": "ics", "name": "示例", "url": "https://example.com/a.ics", "host": "example.com", "username": "" }]`；`kind` 还有 `caldav`、`microsoftGraph`；可省 `calendars: [{ name, color? }]`；≤8；落 | 报错不覆盖（`calendar.sourcesUnreadable`）；空文件＝空列表；允许 BOM | 丢订阅 |
| `agent-remote-hosts.json` | `{ hosts: ["dev1"], custom?: [{ name, user?, host, port? }] }` ≤8 / ≤16；落 | 报错不覆盖（`4f4ad4c51`）；空文件＝空列表；允许 BOM | 丢列表 |
| `ssh-tunnels.json`、`ssh/<主机>.conf` | `{ hosts: [{ host, enabled, remotePort }] }` ≤32，端口 ≥1024，不合格的条目丢掉；落 | 同上 | 丢列表 |
| `mcp-servers.json` | `{ version: 1, servers: [{ id, name, enabled, transport: "stdio", command, args, cwd?, url?, env: [{ name, value?, secret }], headers: [同 env], source? }], grants: { "<插件>": ["<服务器>"] } }` ≤64；`transport` 还有 `http`；每个 ≤64 个参数、≤32 个变量或请求头；密钥不在文件里；落 | 读不出：这时列表是空的，保存报 `file.read`，下次用到再读；坏了、版本号不是 1：改名 `.bad-<毫秒>` 留底，从空的开始（`11f76ebef`） | 丢列表 |
| `network-proxy.json` | `{ mode: "system", scheme: "http", host: "", port: null, username: "", bypass: "" }`；`mode` 还有 `manual`、`direct`；`scheme` 还有 `socks5` | 读不出：先跟系统，读设置和保存都报 `file.read`，下次用到再读；坏了：改名 `.bad-<毫秒>` 留底，用默认（`d20ef7f1c`） | 能 |
| `github-mirrors.json` | `{ enabled: true, mode: "auto", fixedId: null, probed: [{ id, ok, latencyMs, status, error, checkedAt }] }`；`mode` 还有 `fixed` | 用默认 | 能 |
| `agent-config-dirs.json` | `{ version: 1, overrides: { "codex": "D:\\cfg\\codex" } }` ≤256 KiB | 当空，用各家默认目录 | 能 |
| `agent-providers.json` | 用户手写，浮屿只读：`[{ id 或 provider, sessionsDir 或 transcriptDir }]`、`{ providers: [同上] }` 或 `{ "<id>": "<目录>" }`；≤64 | 忽略 | 丢配置 |
| `agent-third-party/<id>/*.json`、`agent-third-party/config.json` | 别的 Agent 放进来的会话状态；`config.json` 格式同上一行 | 跳过那一个 | 丢配置 |
| `cc-connect/` | 下载的程序 `<版本>/`、`cc-connect.log`、默认工作目录 `work/` | 程序重下 | 程序能；**`work/` 里可能有用户的产出** |
| 用户目录 `~/.cc-connect/config.toml` | 别的程序的配置，里面有机器人令牌。浮屿只往里加项目，先备份成 `config.toml.bak-fuyu-<时间>`（留 2 份）；卸载不碰 | 报错不覆盖 | 别删 |
| `media-custom-players.json` | `[{ id, label }]` | 当空 | 能 |
| `quick-launch-network.json` | `{ version: 1, paths: ["\\\\nas\\a.exe"] }`：同意过打开的网络位置，存成小写 | 当空，再问一次 | 能 |
| `ui-language.json`、`tray-icon.json`、`desktop-forms.json`、`settings-window.json` | `{ version: 1, locale }`、`{ visible }`、`{ island }`、设置窗口位置：给窗口还没起来时用 | 用默认 | 能 |
| `notice-pause.json` | `{ choice: "hour", until: 1766400000000 }`；`choice` 还有 `morning`、`always`（`until` 是 `null`）；不暂停时没有这个文件 | 当没暂停；坏文件留着，下次改暂停时盖掉或删掉 | 能 |
| `version-start.json` | `{ version, firstStartAtMs }`；启动时版本变了才重写；「有新的崩溃日志」只认当前版本写的、不早于这个时间的记录，没有版本或时间的行按文件修改时间比 | 当没有：有版本的行只比版本，没版本的行不提示 | 能 |
| `webview-gpu.json` | `{ mode: "auto", autoEnabled, autoReason, clearCacheOnce }`；`mode` 还有 `warp`；先看命令行（`--gpu-mode=`、`--software-rendering`、`--disable-gpu`），再看环境变量 `FUYU_GPU_MODE`，最后才是它 | 用默认 | 能 |

### 4.3 Agent、额度、审批

| 文件 | 结构 | 坏了 / 能不能删 |
|---|---|---|
| `agent-approval.json`（开发版 `agent-approval.lane-<编号>.json`） | `{ port: 47830, token }`；**令牌每次启动换新**（写不进去才沿用旧的），端口沿用，被占时换一个并写回；允许 BOM | 重建；删了钩子要等下次启动才对得上 |
| `relay.json`、`relay-pending.json`、`relay-inbox/`（新版） | `{ program }`，Mac 上多 `pid`、`started`：主程序启动时写下自己的程序路径，`fuyu relay` 只认它；Mac 上再写自己的进程号和起始时间（微秒），程序开着时被挪了位置，两样都对得上也认；还在等答复的请求的编号、内容摘要和到达时间；浮屿没开时收到的消息，最多 200 条、正文合计 8 MB，下次启动补送 | 重建 / 能；删了 `relay.json`，审批一律交回终端，直到主程序再启动 |
| `local-api.json` | `{ enabled, allowWrite, allowNotify, allowActivities, port: 39271, token }`；只要家目录不是应用数据目录（默认的 `~/.fuyu` 也算），应用数据目录里就另有一模一样的一份给命令行找，每次启动重写 | 当空，读不出、带 BOM 也当空：开关都回到关，换新令牌 / 删了外部工具要重配 |
| `uninstalled-hooks.json` | `{ hooks, replyMarker }`：卸载浮屿、选了留数据时写，记当时装着钩子、回复标记没有；重装后第一次启动照它**装回去**，再删掉。用户在应用里移除全部钩子时也删掉它 | 坏了删掉，不装回去 / 能，重装后要自己再装一次钩子 |
| `agent-*`、`fuyu-agent-*`、`claude-statusline*`、`antigravity-statusline*`、`dsh-plugin/`、`remote-sessions/` | 钩子脚本、各家会话状态、用户原来的状态栏命令 | 脚本会重建；**状态栏原命令的记录别删**，删了移除时还不回去 |
| `agent-attention.json` | `{ seen: [[会话, 轮次]], hidden: {} }` 300 / 200 | 当空 / 能 |
| `agent-quota-state.json`、`quota-reset-subs.json`、`reset-feed-state.json` | 已提醒的额度、订阅的重置、官网消息 `{ initialized, seenIds, firedReminders, snapshot }` | 当空 / 能，可能重复提醒 |
| `agent-tide.json`、`agent-token-history.json`、`agent-prices.json` | 当天活动 96 格；用量历史 400 天；价格表每 24 小时刷新 | 重建；用量历史丢掉源文件已删的部分 |

### 4.4 插件的授权

都在家目录根上，除 `plugin-secrets.json`（没有版本号）和 `mobile-new-sessions.json`（版本 2）外都是版本 1。**坏了、版本不对当空，授权类就是撤回授权，再问用户**；例外写在表里。文件里只要有一个不认识的权限名，整份都算坏。

| 文件 | 内容 |
|---|---|
| `selection-plugin-grants.json` | `{ version: 1, grants: { "@a/b": 1766400000000 } }` 读选中文字 |
| `pointer-plugin-grants.json` | 看鼠标：`{ version: 1, grants: { "<id>": { scopes: { "region": 毫秒 } } } }`，还有 `global` |
| `system-control-plugin-grants.json` | 结构同上一行；`audio`、`display`、`power`、`apps`、`computer`、`windows-read`、`windows-write`、`radio`、`input`、`capture-screen`、`drag-files`、`biometrics`、`agents-transcript`、`clipboard-read` |
| `approval-plugin-grants.json` | 代答审批：`{ version: 1, grants: { "<id>": { level, grantedAt } } }`，`level` 是 `deny-only` / `allow-and-deny` / `allow-session-and-deny` |
| `mobile-surface-grants.json` | `{ version: 1, defaultsEpoch?, grants: { "<id>": { levels: { "read": { granted, at } } } } }`，还有 `write`、`control`。**没有文件时，一批内置功能默认开着；坏了、读不出时只留早期那批默认开的，用户明确关掉过的会忘掉** |
| `mobile-new-session-grants.json`、`mobile-new-sessions.json` | 手机新建会话的授权 `{ version: 1, enabled, allowedDevices, deviceBindings, dirs, agents, maxPermissionMode, updatedAt }`（设备 ≤32，文件夹 ≤20）和记录 `{ version: 2, acceptedEntries, rejectedEntries, rateLimits, idempotency, phoneSessions? }`（也读版本 1 的 `entries`） |
| `desktop-widgets-plugin-grants.json` | `{ grants, denied?, ownedWidgets? }`；拒绝后 5 分钟内不再问 |
| `notification-plugin-mutes.json`、`plugin-link-approvals.json` | `{ version: 1, plugins: { "<id>": 毫秒 } }`；前一个坏了等于**解除静音** |
| `plugin-secrets.json` | `{ "<插件 id>": ["<密钥名>"] }`，只有名字，值在系统凭据里；坏了当空，下次存密钥会盖掉，别的插件的名字就没了；同步不会把少掉的名字当成删除，见第 17 节第 62 条；**别删**，卸载靠它清凭据 |

### 4.5 插件平台 `plugins-v3/`

| 文件 | 结构 | 坏了 |
|---|---|---|
| `plugins.yml` | 数组，每项 `id`、`name`、`source`（`market` / `manual` / `dev`）、`disabled`、`config`、`trusted`、`verified`、`official`、`disabledServices` 等；内置插件只写 `id`、`disabled`、`config`、`disabledServices`；也认 JSON 写法 | 能读的条目照用，认不出的跳过；内置开关按「文件里还读得到的 → 上次记住的 → 默认」定；整份解析不了时留一份 `plugins.yml.broken-<时间>`，只跳过个别条目时不留；两种情况都不往里写，设置页提示 |
| `builtin-switches.json` | `{ version: 1, plugins: { "clipboard": { "enabled": true, "config": {} } } }`：上次的开关；`config` 只存布尔和数字，文字类设置不在里面 | 当没有 |
| `safe-mode.json` | `{ failures, updatedAt }`：连着起不来 2 次停第三方、3 次再收紧、4 次最小；稳 60 秒清零 | 当 0 |
| `keybindings.json`、`window-rules.json` | 用户改的插件快捷键 `{ "<插件>": { "<命令>": "Ctrl+Alt+W" } }`（空串＝关掉）；窗口规则 `{ "<插件>": { disallowAlwaysOnTop, disallowClickThrough, hideAll } }` | 当空，读不出也当空，下次改动盖掉；两个都是直接写，不先写临时文件 |
| `access.json` | 插件访问过什么的记录 `{ format: 1, plugins: { "<id>": [{ version, since, entries, dropped }] } }`，每个插件留 2 个版本，每类 200 条 | 当空；能删 |
| `plugin-versions.json` | `{ version: 1, plugins: { "<id>": { lastRunVersion, updatedAt? } } }` | 当第一次运行，插件的升级步骤被跳过；别删 |
| `bisect.json` | 二分排查进度 `{ version: 1, updatedAt, suspects, off, step, startedAt }` | 当没在排查，被停的插件恢复；能删 |
| `v2-migrated.json` | `{ format: 1, migrated: ["focusd.timer"] }`：哪些内置功能的第 2 版设置已经搬过 | 当没搬过：第 2 版的旧设置再导一遍，**盖掉后来改的**；别删 |
| `v2-plugins-migration.json` | `{ format: 1, configChecked, configWritten, ymlGuided, islandDismissed, settingsDismissed }` | 重跑，不盖已有的 `config.json`；关掉的提示会再出现；别删 |
| `builtin-migration.json` | `{ version: 1, entries: { "<旧 id>": { target, stage, phase, activeOwner } } }`，还有别的字段 | 这次启动仍用内置的，由插件宿主重写；能删 |
| `packages/<作用域>/<名字>/` | 装好的插件 | 从市场重装 |
| `data/<插件 id>/` | `config.json`（设置）、`storage.json`（`{ version: 1, schemaVersion?, values }`，≤32 KiB）由宿主读写，都先写临时文件再改名，别的文件归插件自己；卸载插件默认留着 | 这两份读不出就拒绝写；坏了从备份恢复，没有备份就不动它并报错（没有设置表单的插件，`config.json` 没有备份）（`06b17e1bd`）；别的归各插件，官方插件见第 46 条 |
| `data/updater/` | `roster-local.json`：`{ version: 2, seen: { "<插件>": "<指纹>" }, dismissed: ["<插件>"] }`，插件名单的对账记录，0.4.2-beta.2 起带 `version`；市场索引和签名的缓存；`market-state.json`（没有版本号，撤销名单、见过的最大序号、信任的作者、是否许可手动装等）；`market-sources.json`（用户加的市场，≤8）；`sources/<市场>/state.json`（那个市场的序号和撤销名单，直接写）；`error-reports.json`、`error-reports.jsonl`（≤256 KiB） | 缓存重下；`roster-local.json` 坏了或没有 `version: 2` 时不信 `seen`，按第一次对账处理；`market-state.json` 备份恢复，**别删**，会忘掉撤销和锁定的作者；`sources/…/state.json` 当空，会忘掉那个市场的撤销名单 |
| `data/actions/actions/*.fuyu-action.json`、`state.json`、`schedules.json` | 动作（文件名是 id 里的 `/` 换成 `~`，对不上的算坏，只列出不删）；`{ version: 1, confirmed, params, disabled, imported, revoked, pluginSaved, owners }`；`{ version: 1, lastTickAt, schedules: [{ id, enabled, offBy?, createdAt, updatedAt, lastRun }] }` | `state.json`、`schedules.json` 备份恢复；读不出时一个动作都不加载，也不写（`2e7c9b9a7`） |
| `data/timer/timers.json` | `{ version: 1, timers: [] }` 计时器，≤12 | 备份恢复；读不出时不写，之后再合并 |
| `data/@fuyu/mobile-bridge/devices.json` | `{ desktopId, room, devices: [{ id, name, publicKey, pairedAt, lastSeenAt, pairedName?, previousName?, renamedAt?, push? }] }`，≤16 台 | 只有文件不存在才算第一次用。读不出：2.5 秒内重试 3 次，还不行就不写，每 15 秒再读，读到了自己启动；坏了：改名 `devices.json.damaged-<毫秒>`，这次运行不再写，重启浮屿后才能重新配对（`37340b982`）；别删 |
| `data/@fuyu/countdown/countdown.json` | 官方倒数日插件的设置和 `items: [{ id, title, date, calendar?, lunar?, pinned, kind, repeat, repeatRule?, bgRev, backgroundDataUrl }]`，≤200 个。`repeat` 只表示每年重复；`repeatRule`（1.5.0 起）是 `{ every: "month" }` 或 `{ every: "week", weekdays }`（0 是周日，至少一天），有它时 `repeat` 是 `false`。每月按 `date` 的日子算，没有这天的月份落在当月最后一天，下个月回到原来的日子；每周从 `date` 起算；都只支持公历。1.4.3 及更早不认 `repeatRule`，当成不重复，保存一次后就丢 | 备份恢复；读不出时不写，之后再读（1.5.0 起，规则见第 46 条；更早的版本当空，下次写就盖掉） |
| `data/` 下内置插件的 `focus-sessions.json`、`appearance.json` | 待办专注计时 `{ "<计时器>": { todoId, minutes } }`；主题市场的外观 `{ jellyfishStyle, themeMode, resolvedTheme, accentColor, appearanceMode, islandForm, at }` | 前一个备份恢复；后一个用默认 |

JS 这边的「备份恢复」：备份是 `<文件>.bak`，坏文件改名 `<文件>.bad-<毫秒>`；读不出、或文件被别的程序改过，就拒绝写。

旧第 2 版的 `plugins/`、`plugins.json`、`plugins-data/`、`dev-plugins.json` 只读，用来迁移，不改也不删。

### 4.6 台账、日志和缓存

| 文件 | 说明 | 能不能删 |
|---|---|---|
| `shell-integration.json` | `{ version, trees, values: [{ key, name }], extensions }`：往注册表写过什么，关掉功能和卸载照它清；空了就删 | **别删** |
| `native-osd-state.json` | `{ active, records }`：系统音量浮层被藏时的恢复记录 | **别删** |
| `home-migration.json`（直接写）、`rename-migration.json`、`dev-copy.json` | 搬家、改名、开发版复制做到哪。搬家时旧目录里有 `todos.json`、`settings.json`、`plugins`、`clipboard-history.json` 之一就算有数据，要复制（最后一个从 0.4.2-beta.2 起算，0.2.x 只写它）。改名复制时旧文件还被占着，每 250 毫秒重来一次，最多等 10 秒；还不行就弹窗写明旧文件夹在哪，让用户选：「重试」现在再复制；「继续」用空的开始，以后不再复制，旧文件夹不删；「取消」退出，什么都不建，下次启动接着复制。旧文件夹在时，启动先占命名互斥量 `com.tixxin.fuyu.rename-copy` 到进程结束；没占到的那个等前一个进到单实例检查（`com.tixxin.fuyu-sim` 出现）或退出，最多 15 秒，前一个还没忙完就自己退出，不会两个一起复制（0.4.2-beta.2 起） | 别删 |
| `calendar-background.json`、`messages-background.json` | `{ eveReminded, healthDismissed }`、`{ healthDismissed }`：节假日前一天提醒过哪天、关掉过哪些连接提示；坏了当空 | 能，可能重复提醒一次 |
| `workbuddy-credits.json` | `{ remaining, total, used, unlimited, readAt }`：上次读到的 WorkBuddy 可用积分，重启后先显示；超过 24 小时、没登录或关掉开关就删 | 能 |
| `macos-widgets-bindings.json`（只有 Mac） | Mac 小组件的绑定 | 没核实 |
| 用户目录的 `.fuyu/editor-bridges/`（家目录换了也在这里） | 编辑器扩展写的 `{ pid, port, bearer }`，浮屿只读，单个 ≤16 KiB，最多看 32 个 | 能，扩展重写 |
| `crash.log`、`frontend-errors.log`、`island-frames.log`、`webview-crashes.log`、`plugin-host-errors.log`、`island-zorder.log`、`island-visibility.log`、`workbuddy-credits.log`、`window-open-trace.log`、`clipboard-open-trace.log`、`agent-focus.log` | 有上限的日志，超了删旧的一半；写进去前去掉密钥、令牌、邮箱，**用户名和路径还在原文里**，只在生成给用户复制的诊断信息时才去掉；`window-open-trace.log`、`clipboard-open-trace.log` 只在设了环境变量 `FUYU_WINDOW_TRACE=1`、`FUYU_CLIPBOARD_TRACE=1` 时才写 | 能 |
| `lyrics-cache/`（≤2000）、`theme-market-copy.json`、`tray-mark.bin`、`models/`、`runtime/`、`updates/staged/`（单个 ≤300 MB） | 缓存、下载的模型和 Node、待装的更新包 | 能，会重下 |
| `wechat-gate/` | `gate-cache.json` 是缓存；`gate-on.json` 记着异常退出后怎么把微信里改过的开关还原 | `gate-cache.json` 能；`gate-on.json` 别删 |
| `startup-trace.json`、`startup-trace.enabled`、`island-lab.json`、`dev-priority.json` | 开发和排查用 | 能 |

## 5 应用数据目录和别处

| 位置 | 内容 | 坏了 |
|---|---|---|
| 应用数据目录 `home.json` | 家目录指针 | 忽略，用默认位置 |
| `sync-device.json` | `{ "deviceId": "0a1b2c3d4e5f6071", "createdAt": … }` | 坏了改名 `sync-device.damaged-<毫秒>.json`，换新设备 id；**读不出是报错，不换 id** |
| `sync-config.json` | `{ version: 1, backend: "folder", folder, webdav?: { url, username }, categories, optionalGroups, pluginSecrets? }`；`backend` 还有 `off`、`webdav`、`lan`，没写但有 `folder` 时算 `folder`；`categories` 默认 `todos`、`snippets`、`links`、`settings`、`presets`；插件密钥是单独的 `pluginSecrets: true`，写在 `categories` 里的旧写法也认 | 读不出：这一轮不同步，报 `sync.configUnreadable`，约 5 分钟后再试，期间不许改同步设置；坏了：同步停下，报 `sync.configDamaged`，用户重新设置同步时才把原文件改名 `.bad-<毫秒>`（新版本写的、旧版本不认识的后端也会算坏，所以不提前改名）；有一个不认识的类别名整份就算坏（`aac6eb753`） |
| `sync-state/` | `state.json` 和每类一份 `<类别>.json`：上次合并的底稿 | 底稿没了按第一次合并；底稿读不出：这一类这一轮报错，不合并也不推；底稿坏了：改名 `.bad-<毫秒>`，按恢复备份后的规则合并，留本机的值（`9e90359c8`）；`state.json` 读不出时，记住或忘掉加密密钥都不拿默认值重写它；`state.json` **坏了**按「加密过、密钥未知」处理，要问用户 |
| `sync-encrypted.json` | `{ "<位置>": "<密钥编号>" }`：哪些位置加密过 | 先另存 `sync-encrypted.damaged-<毫秒>.json`，读得懂的行留着，问用户一次（`1dfebc175`）；读不出报错；**别删**，它防止往加密过的位置传明文 |
| `sync-lan-peers.json`、`sync-lan/`、`sync-lan-cache/` | `{ version: 1, peers: [{ fingerprint, deviceId, name, address?, pairedAt }], clipPush }`：配对的电脑；局域网同步的本机文件和缓存 | 配对名单读不出：什么都不存，每次用到再读，这一轮停下，报 `sync.lanPeersUnreadable`；坏了：停下，报 `sync.lanPeersDamaged`，存第一台新配对的电脑之前才改名 `.bad-<毫秒>`（`0905aae6a`） |
| `plugin-secrets-stamps.json` | `{ salt, entries: { "<插件>#<名字>": { digest, updatedAt } }, tombstones }`：插件密钥的改动时间，给同步用 | 没核实 |
| `local-api.json` | 家目录里那份的副本，给命令行找 | 每次启动重写 |
| WebView 数据：Windows `%LOCALAPPDATA%\com.tixxin.fuyu\EBWebView`，Mac `~/Library/WebKit/com.tixxin.fuyu` | localStorage、缓存 | 回默认；设置从 settings.json 拿回来 |
| 临时目录 | 早期崩溃日志、录屏临时文件 | 能删 |
| Mac 小组件共享目录：依次是环境变量 `FUYU_WIDGET_SHARED_DIR`、App Group 容器下的 `fuyu-widgets`、`~/Library/Application Support/com.tixxin.fuyu.widgets-dev`、家目录的 `widgets-shared` | 卡片、图片、请求和一把共享密钥 | 重建；密钥坏了怎样没核实 |

换家目录不搬应用数据目录：同步身份和配置跟着电脑走，不跟着文件夹走。

## 6 备份和回退

一句话：每次更新前自动存一份，能在设置里的「升级前的备份」恢复，或在版本记录里退回旧版本。在家目录 `backups/pre-update-<旧版本>-<时间>/`。

```json
{ "version": 1, "fromVersion": "0.4.1", "toVersion": "0.4.2", "createdAt": 1766390400000,
  "localStorage": { "path": "local-storage.json", "size": 1200, "sha256": "…" },
  "files": [{ "path": "todos.json", "size": 300, "sha256": "…" }], "skipped": [] }
```

- 上面这份是 `manifest.json`；文件本身放在备份的 `files/` 下，但 `path` 不带 `files/`，写错一个，整份作废；`createdAt` 是**毫秒整数**；`version` 不是 1 的备份不认。可省的还有 `settingsTimes`（`{ path, size, sha256 }`，对应 `settings-sync-meta.json`）和 `keeps`（用户选来恢复的那份的 id，防止被清掉）。
- 留最新 3 份；正等着恢复的、和这 3 份里 `keeps` 指着的也留。
- 单文件 ≤32 MB，总 ≤256 MB：超的、读不出的记进 `skipped`，别的照存（所以超过 32 MB 的 `clipboard-history.db` 不在备份里）。localStorage 快照 ≤64 MB，超了或内容不合法**整份备份失败**。
- 备份的文件：`settings.json`、`todos.json`、`plugins.json`、`dev-plugins.json`、`file-shelf.json`、`clipboard-history.json`、`clipboard-history.db`、`clipboard-links.json`、`settings-window.json`、`tray-icon.json`、`desktop-forms.json`、`ssh-tunnels.json`、`agent-remote-hosts.json`、`plugins-v3/plugins.yml`。
- **不在备份里**：`plugins-v3/data/`（插件的设置和数据、动作、计时器）、剪贴板图片、截图、日历订阅、MCP 列表、授权文件、`keybindings.json`、`todo/`。
- localStorage 收所有 `fuyu-*` 键，减去 13 个一次性的：`fuyu-settings-focus`、`fuyu-translation-handoff`、`fuyu-position-reset`、`fuyu-panel-preview`、`fuyu-onboarding-demo`、`fuyu-onboarding-director`、`fuyu-onboarding-mode`、`fuyu-onboarding-welcome`、`fuyu-caps-lock-demo`、`fuyu-todo-project-edit`、`fuyu-calendar-refresh-at`、`fuyu-rollback-started`、`fuyu-community-copy`。
- 目录类带上 `plugins-data`、`plugins`、`sound-packs`、`pets`、`fonts`，跳过 `node_modules`。`toVersion` 是 `"sync"` 的是第一次同步合并前存的。
- 恢复分两步：现在把文件备齐到 `backups/.tmp-restore/ready` 并落盘，**下次启动**才换上去。空间不够当场说要多少，不动现有数据。
- 恢复中断电：下次启动接着做，最多试 3 次。
- 退回旧版本：旧版本真的启动了才换数据；安装没成就把设置和数据放回来。最低能退到 0.3.11。
- 进度和结果靠同目录的记号文件：`restore-pending.json`、`restore-progress.json`、`restored.json`、`rollback-*.json`。**旧版本只读其中的 `id`**，这个字段不能改名。`restore-pending.json`、`rollback-unfinished.json`、`rollback-outdated.json` 是 `{ id, preparedAt?, fromVersion?, toVersion? }`，有 `toVersion` 的是退版本；`restore-progress.json` 是 `{ marker, attempts, settled }`；`rollback-local-storage.json`、`rollback-put-in-place.json` 是键到字符串；`rollback-switched.json`、`rollback-switch-failed.json` 是 `{ fromVersion, skippedVersion, channel, background, toStable, checkedAt }`。
- 没做完的退版本记录，过了 24 小时或中间开过别的版本，就转成 `rollback-outdated.json`，不再照它做（`8d9952814`）。
- 恢复只含 `clipboard-history.json` 的旧备份时，现有数据库改名 `clipboard-history.db.before-restore-<毫秒>`，不删。
- 只含设置的备份恢复时只换设置键，别的键不动；不含任何设置的备份不清掉现有设置。

## 7 同步

一句话：几台电脑之间合并待办、片段、书签、设置、预设，走网盘文件夹、WebDAV 或局域网，默认关。入口：设置里的同步。

| 文件（远端 `fuyu-sync/` 下） | 结构 |
|---|---|
| `meta.json` | `{ schemaVersion: 1, app: "fuyu", createdAt, encryption? }`，不认识的字段保留；`schemaVersion` 比 1 大就停下，提示对方版本更新 |
| `devices/<设备>/device.json` | `{ deviceId, name, platform, appVersion, lastSyncAt, olderUntil? }` |
| `devices/<设备>/<类别>.json` | `{ schemaVersion, category, deviceId, writtenAt, entries: { "<键>": { value, updatedAt } }, tombstones: { "<键>": "<时间戳>" }, notes?: { "<日期>": { text, updatedAt } } }`；加密时整个文件是 `{ fuyuEncrypted: 1, schemaVersion, nonce, ciphertext }` |

- 每台电脑只写自己的目录，读别人的。类别：`todos`、`snippets`、`links`、`settings`、`presets`、`clipFavorites`、`pluginSecrets`（这是配置里的写法；文件名用短横线，例如 `plugin-secrets.json`）。
- `updatedAt` 是混合时钟：15 位毫秒＋6 位计数＋设备 id，中间用 `-` 连，直接按字符串比大小，例如 `001766400000000-000001-0a1b2c3d4e5f6071`；时间一样时留字段多的那份。删除记号留 90 天。比本机快 24 小时以上的时间不用来拨本机的时钟。
- 条目的键：待办是 `<id>`（值 `{ place: "today" | "scheduled" | "note" | { archive: 日期 }, item }`）和 `archive:<日期>`（`{ date, savedAt }`）；设置是 `key:<键>`、`field:<键>/<字段>`、`item:<名单>:<id>`、`order:<名单>`；插件密钥是 `<插件>#<名字>`。
- 两边都改了同一天的笔记：两段都留，中间隔一行 `——— <设备> ———`。一次合并要删掉 5 条以上、又超过本机一半的，先停下不删。
- **删除必须有删除记号**：本机少了一条、又没有记号，不算删除，会从别的电脑补回来。
- 断网、文件夹没挂载：这一轮失败并在设置页显示，本机照常用，下一轮再来。
- 可以加密（整体一把数据密钥，存系统凭据；恢复密钥能导出成 `.txt`）。插件密钥只在加密时同步。
- 加密的写法，改了就解不开旧数据：算法 XChaCha20-Poly1305；`meta.json` 的 `encryption` 是 `{ version: 1, kdf: { algorithm: "argon2id", memoryKib: 65536, iterations: 3, parallelism: 1, salt }, wrappedKey: { nonce, ciphertext }, keyCheck }`；`salt` 是 16 字节、`nonce` 24 字节，都写成 base64；包密钥时的附加数据是 `fuyu-sync/meta.json:wrap:v1`；口令 ≥10 字；密钥编号是 `keyCheck` 的前 12 位。恢复密钥是 `FUYU-` 加每 7 个一组的字母数字（字母表 `ABCDEFGHJKLMNPQRSTUVWXYZ23456789`，内容是 32 字节密钥加 3 字节校验）。
- 局域网：发现名 `_fuyu._tcp`，TLS 名 `fuyu.local`，默认端口 47321，按证书指纹认配对的电脑；配对码 6 位数字，120 秒内有效，最多试 5 次。

## 8 更新

| 项 | 现在的规则 |
|---|---|
| 地址（正式版） | `https://fuyu.tix.xin/api/update/stable/latest.json`；GitHub `TixXin/fuyu` 的 `releases/latest/download/latest.json`。检查更新只问这两处；GitHub 的镜像只用来下安装包和取回退用的清单。不收预发布版本 |
| 地址（测试版） | `https://fuyu.tix.xin/api/update/beta/latest.json`、GitHub 的 `releases/download/beta-channel/latest.json`；哪一家的测试版地址取不到，再试同一家的正式版地址 |
| 指定版本 | GitHub 和镜像的 `releases/download/v<版本>/latest.json`，只有回退用，最低 0.3.11 |
| 怎么选 | 官网和 GitHub 同时查，取新的；只有官网给出更新的版本才提前结束（多等 GitHub 3 秒）；说「已是最新」必须等两边都答完或到 20 秒 |
| 验签 | minisign，公钥编在程序里；升级时签名的可信注释必须带 `version:<版本>` 且和清单一致，下载前就查；只接受比现在新的版本，退旧版只走「回退」；退到的旧版签名里可以没有 `version:`，有就必须一致 |
| 下载 | 安装包 ≤300 MB，每个来源限时 600 秒；来源选定后 15 秒平均低于 100 KB/秒，又还有没试过的来源就换一个接着下，试过一圈后用最快的下完，不再换；接上的内容验签不过就从头重下；最近 5 秒一点数据都没来的算断网、不算慢，等到 30 秒读超时（C344） |
| Windows 安装 | 静默带进度（passive），保住开机自启；便携版不自己装更新，商店版和开发版没有更新 |

清单（`scripts/release/make-latest-json.mjs` 生成）：

```json
{ "version": "0.4.2", "notes": "…", "pub_date": "2026-12-22T08:00:00Z",
  "platforms": {
    "windows-x86_64": { "signature": "…", "url": "https://github.com/TixXin/fuyu/releases/download/v0.4.2/…_x64-setup.exe" },
    "windows-x86_64-nsis": {}, "windows-x86_64-msi": {}, "darwin-aarch64": {}, "darwin-aarch64-app": {} } }
```

已经发出去的版本都在读它：平台名、字段名、地址、安装包文件名结尾 `_<版本>_x64-setup.exe` 和 `_aarch64.app.tar.gz` 不能变。

## 9 注册表、开机自启、文件关联

| 位置（都在 HKCU；nsis 安装包只装给当前用户，msi 没核实） | 内容 | 谁写 |
|---|---|---|
| `…\CurrentVersion\Run` 的 `Fuyu` | `"<exe>" --autostart`，≤260 字符，超了报 `startup.pathTooLong` 不写 | 应用；安装器在升级和重装时保住 |
| `…\Explorer\StartupApproved\Run` | 只读；首字节是奇数＝用户在任务管理器里关了，开关旁写明原因 | 系统；真卸载时卸载器删掉里面的 `Fuyu`，升级和重装不删 |
| `Software\Classes\fuyu` | `fuyu://` 协议，命令 `"<exe>" "%1"` | 应用每次启动时，开发版不写；安装器不写，所以装完没开过时链接打不开 |
| `.fuyu`（`Fuyu Plugin Package`）、`.fuyuaction`（`Fuyu Action`） | 双击装插件、导入动作 | 安装器 |
| `.json` 的打开方式（`Fuyu.ActionFile`） | 只清不写（D299）：唯一的候选会被 Windows 当成默认程序。旧版连 `Fuyu.ActionFile` 键一起删，用户把 `.json` 默认选成浮屿的留到卸载；新版留着这个键，插件登记文件类型要用，但不许登记 `.json`；别的后缀和旧版的 `Fuyu.File.Open` 守同一条规则，每次启动按还原单复查，不该留的撤掉（D301） | 应用每次启动时，开发版不动 |
| `Software\Classes\Fuyu.File.Open`、`*\shell\Fuyu`、`.<扩展名>\OpenWithProgids` | 系统右键「浮屿」和打开方式，`fuyu-shell-integration` 开了才写；命令 `"<exe>" --shell-open "%1"`，右键的多带 `--context-menu`；扩展名 ≤128 个，可执行类扩展名不许；`OpenWithProgids` 只写用户选过默认程序、或已有至少两个别的程序的扩展名（D300），别的写了会改掉默认程序 | 应用；台账 `shell-integration.json` |

- 旧值 `FocuSD Island` 换成新的后删掉。
- Run 里记的 exe 已经不在了，或就是当前 exe 但没带 `--autostart`：启动后在后台改对；旧 exe 还在就不动；自启拉起的、商店版、开发版不改。
- 商店版走系统的启动任务，不写 Run。Mac 用登录项，需要用户批准时打开系统设置。开发版不许开自启。

## 10 凭据

服务名都以 `com.tixxin.fuyu.` 开头；开发版是 `com.tixxin.fuyu.lane-<编号>.`，互不相见。Windows 凭据管理器里的目标名是 `<用户名>.<服务名>`。

| 服务 | 用户名 | 是什么 |
|---|---|---|
| `translation` | 服务 id（`openai`、`deepseek` 等）、`custom`、`custom-address`、`custom-key-origins` | AI / 翻译密钥；最后一个是密钥允许发往的地址 |
| `plugin.<插件 id>` | 密钥名 | 插件密钥，每个插件 ≤32 条，名字 ≤64 字节，每条 ≤8192 字节；Windows 凭据库一条最多 2560 字节（按 UTF-16，约 1280 个字符），再长会存失败 |
| `mcp` | `<服务器>/env/<名>`、`<服务器>/header/<名>` | MCP 服务器的密钥 |
| `sync` | `webdav-password`、`encryption-data-key`、`lan-identity` | 同步 |
| `calendar` / `qq-mail` | 来源 id / 邮箱地址 | 日历、邮箱密码 |
| `network-proxy` / `bark` / `apple-music` | `proxy` / `device-key` / `media-user-token` | 代理、推送、Apple Music |
| `plan-usage` / `relay-balance` | `glm`、`kimi` / `openrouter`、`newapi`、`sub2api`，太长时另有 `<id>:chunk-<序号>` | 额度、中转余额查询。中转的值是 JSON（`key`、`url`、`refresh_token`）；分段时 `<id>` 里存的是 `{ "__fuyu_chunked__": 1, "chunks": 3 }`，每段 ≤2048 字节（UTF-16），≤32 段 |

- 密钥不写进任何文件、日志、备份、导出、配置包；界面只显示有没有，不回显。
- 还会只读别家的两条：`Claude Code-credentials`、`Cursor Safe Storage`。
- 凭据读不出和没有是两回事：读不出要报错，不能当成没设。

## 11 启动、单实例、深链、命令行

启动顺序不能换：崩溃日志 → OCR 子进程 → 卸载清理 → 看有没有以管理员身份运行的浮屿 → 改名迁移 → 家目录和锁 → 配置包命令（做完即退）→ 单实例 → 恢复备份 → 补回旧版本丢的设置 → 内核。**恢复备份必须在任何人读数据之前。**

以管理员身份运行着的浮屿，普通身份打不开它的单实例互斥量（要全部权限时报「拒绝访问」，只要同步权限却能打开），单实例插件会当成没有。所以 Windows 上碰数据之前先试一次：被拒就等 2 秒（它可能正在退出），还被拒就弹提示并退出。`fuyu profile export` 和用法说明不拦。反过来，先普通、后管理员，单实例照常生效。

第二次启动：把参数交给已开着的那个，自己退出。依次认：系统右键的文件、配置包、`.fuyu`、动作链接或文件、装插件链接、插件链接；都不是：岛开着就显示岛；岛关着、或托盘图标藏起来了，就打开设置的「常规」页。Mac 由系统把文件和链接交过来，依次认：`.fuyu`、动作、桌面小组件、插件链接、打开方式的文件、装插件链接。开发版和正式版各认各的。

| 深链 | 规则 |
|---|---|
| `fuyu://market/install/@作用域/名字` | 打开设置里那个插件的安装确认；`@` 可省；≤512 字节 |
| `fuyu://action/install/作用域/名字` | 装市场里的动作；≤512 字节 |
| `fuyu://action/import?d=<base64url(gzip(JSON))>` | 导入动作；链接 ≤8 KB，解开 ≤64 KB，`d` 只能有一个 |
| `fuyu://widget/action?card=…&action=…&req=…&token=…&toggle=…` | 只在 Mac：桌面小组件上的按钮；`token` 是共享目录里那把密钥（32 字节，写成 64 位十六进制），共享目录里还要有这次点击的请求文件，5 分钟内有效、只用一次；不对就不理；`toggle` 可省 |
| `fuyu://plugin/作用域/名字/路径?查询` | 交给插件；作用域**不带** `@`；第一次先问用户，同意后记住；≤2048 字节 |

带空白或控制字符的一律拒绝。**装插件、导入动作、第一次叫插件的链接，都要用户点确认，不直接执行。** 旧的 `focusd://` 不认。

| 命令行 | 说明 |
|---|---|
| `fuyu.exe --autostart` | 开机拉起，首次检查更新推后 |
| `--shell-open [--context-menu] <文件…>` | 一次 ≤200 个；资源管理器一个文件起一个进程，要并成一批 |
| `--uninstall-cleanup [--delete-data]` | 卸载器用 |
| `--software-rendering`、`--disable-gpu`、`--gpu-mode=<值>` | 这次用软件渲染，或指定渲染方式 |
| `fuyu profile export <文件> [--force]`、`fuyu profile apply <文件或 https 地址>`、`fuyu plugins install <@作用域/名字>` | 退出码：0 成功、1 失败、2 用法错、3 输入不对、4 写不了 |
| `bin\fuyu mcp`、`health`、`activity start/update/end/wait/list`、`--version` | 单独的小程序，给 AI 工具和脚本用。退出码 0、1、2 同上；等按钮时（`activity wait`、`--wait-button`）0 按了、3 活动已结束、4 超时 |

`bin\fuyu` 找 `local-api.json`：给了 `--config` 就用它，`FUYU_HOME` 是绝对路径就用它（这两样不看文件在不在）；否则在自己目录或上一级的便携 `data\`、应用数据目录、`~/.fuyu` 里取第一个存在的。它**不读指针文件**，所以家目录搬走后靠应用数据目录里那一份。

窗口名和 `?window=` 的值见 [app-system.md](../contracts/app-system.md)，事件名见 [events.md](../contracts/events.md)。页面全换掉后，仍被外面依赖的只有插件窗口那一套。

## 12 本地接口、审批、MCP、钩子

**本地接口**（设置里的「本机接口」，默认关）：只听 `127.0.0.1`，默认端口 39271，被占就换一个并写回文件；请求体 ≤64 KB，路径前缀 `/v1`；令牌走 `Authorization: Bearer <令牌>`；回 `{ ok: true, data }` 或 `{ ok: false, error }`。

| 方法 | 路径 |
|---|---|
| GET | `health`、`todos`（`date`、`source`、`externalId`）、`todos/days`（`from`、`to`）、`todos/{id}`、`note`（`date`）、`clipboard`（`limit`）、`activities`、`activities/{id}/wait`（`timeout`，默认 60 秒，最多 300 秒）、`mcp/tools` |
| POST | `todos`、`notify`、`ask`、`clipboard/{id}`、`mcp/tools/call`、`mcp/tools/cancel` |
| PUT | `note`、`agent-status/{来源}`、`activities/{id}` |
| PATCH / DELETE | `todos/{id}`；DELETE 还有 `agent-status/{来源}`、`activities/{id}` |

- 带 `Origin` 的（浏览器网页发来的）回 403；`Host` 不是本机回 403；令牌不对回 401，比较用时固定。
- 写待办、笔记和 `agent-status` 要 `allowWrite`，发通知要 `allowNotify`，发活动要 `allowActivities`，都默认关，关着回 403。读剪贴板另要在剪贴板设置里打开「允许本地接口读取历史」，也默认关。改剪贴板（`POST clipboard/{id}`）不看 `allowWrite`，每次都在岛上问用户。
- 路径对、方法错回 405；路径不认识回 404；还会回 400、413（太大）、429（太频繁）、503（功能没开）。

**审批端点**：默认 `127.0.0.1:47830`，令牌在 `agent-approval.json`。各家 Agent 的钩子往这里发请求，路径写在用户机器的配置里，**改了就全断**：`/claude/permission-request`、`/claude/ask-user-question`、`/claude/activity`、`/codex/permission-request`、`/workbuddy/permission-request`、`/dsh/permission`、`/dsh/pre-tool-use`、`/opencode/permission`、`/opencode/question`、`/mimo/permission`、`/mimo/question`、`/pi/permission`、`/cursor/permission`、`/qoder/permission-request`、`/codebuddy/permission-request`、`/qwen/permission-request`、`/zcode/permission-request`、`/zcode/ask-user-question`、`/copilot/permission-request`、`/droid/pre-tool-use`、`/trae/pre-tool-use`、`/traeCn/pre-tool-use`。就这 22 个，只收 POST；`/antigravity/submitted` 只在程序内部用，从外面请求回 404。

- 请求体 ≤4 MB，最多等 120 秒。岛没开、没人答、超时：回「不管」，让 Agent 自己问，**不许替用户放行**。「不管」的写法各家不同：多数回 `{}`，Trae、TraeCn、Droid 回 `permissionDecision: "ask"`，Cursor 回 `{ "permission": "ask" }`。
- 装在远程机器上的钩子靠这些，改了远程审批就断：请求头 `x-fuyu-remote`（旧名 `x-focusd-remote` 也认）；远程令牌是 `focusd-remote:<主机>:<令牌>` 的 sha256；签名头 `x-fuyu-nonce`、`x-fuyu-time`、`x-fuyu-signature`（HMAC-SHA256，签 `fuyu-approval-request\n<nonce>\n<time>\n<路径>\n<请求体 sha256>`，时差容许 300 秒）；回包头 `X-Fuyu-Signature`。

**MCP**（`bin\fuyu mcp`，标准输入输出）：服务名 `fuyu`，协议版本照客户端报的回，没报按 2025-06-18。工具名：`notify`、`list_todos`、`add_todo`、`update_todo`、`delete_todo`、`append_note`、`read_clipboard`、`change_clipboard`、`ask_user`、`activity`，加上插件提供的。

**写进别的程序配置里的东西**：各家 Agent 的配置（`~/.claude/settings.json`、`~/.codex/config.toml`、`~/.cursor/hooks.json` 等）里的钩子、状态栏、回复标记。每一段都带 Fuyu 自己的记号，移除时只删自己的。清单和格式见 [agent.md](../contracts/agent.md)，逐家行为归 Agent 那份清单。

**自定义协议**（给界面和插件取资源）：`fuyu-plugin://localhost/…` 只给登记过的插件代码，不给数据和配置；`fuyu-clip://localhost/<id>/thumb` 剪贴板缩略图，不带 `/thumb` 是原图。Windows 上实际地址是 `http://fuyu-plugin.localhost/…` 和 `http://fuyu-clip.localhost/…`。

## 13 插件包和市场

**安装包** `.fuyu`：zip，≤20 MB，解开 ≤100 MB，≤5000 个文件。

- 顶层必须有 `package.json`，`fuyu` 键里是清单；名字 `@作用域/名字`，第三方的作用域是 GitHub 账号，`@fuyu/*` 只给官方。
- 拒收：绝对路径、`..`、反斜杠、软链、`node_modules`、`.node`、可执行文件（看后缀也看文件头）、大小写折叠后重名的文件。
- 还拒收：zip64、分卷、加密的条目、0 和 8 以外的压缩方式、名字里有控制字符。一次打开 ≤32 个包，合计 ≤100 MB。
- 从文件夹安装按同样的规矩检查：解开后的大小、文件数、名字、可执行文件，里面有链接也拒收；选中的那个文件夹自己可以是链接。
- 打包时文本文件的 CRLF 先转成 LF 再算摘要。
- 摘要：对每个文件的 `<sha256> <路径>\n` 按路径排序拼起来，前面加 `fuyu-package-digest/1\n`，再 sha256。签名文件自己不算。
- 签名文件 `fuyu-signature.json`：`{ format: 1, name, version, digest, signatures: [{ role: "author", keyId, signature }] }`，Ed25519，签的文本是 `fuyu-package-signature/1\n<角色>\n<名字>\n<版本>\n<摘要>`。`role` 还可以是 `market`。`keyId` 是公钥 sha256 的前 16 位。

**市场清单**（仓库 `TixXin/fuyu-plugins` 根目录，`main` 分支）：

| 文件 | 结构 | 有效期 |
|---|---|---|
| `index.v3.json`＋`.sig` | `{ format: 3, serial, generatedAt, expires, revokedSerial?, plugins: [{ name, publisher, curation?, authorKeys, versions: [{ version, repository, commit, engines, platforms, url, sha256, size, publishedAt, reviewedAt, authorSignature, manifest, icon, urgent?, screenshots?, docs?, try? }], stats? }], bundles?, actions? }`；官方插件没有 `authorSignature` | `expires` 和生成后 7 天，先到的算 |
| `revoked.v3.json`＋`.sig` | `{ format: 3, serial, generatedAt, expires, entries: [{ id, name, version, level, reason }], actions?, withdrawn }`；`level` 是 `warn` / `disable`，`version` 可以是 `"*"`；`withdrawn` 是 `[{ id, reason }]` | `expires` 和生成后 90 天，先到的算 |

- 两份用不同的密钥签，两组公钥不能有相同的，编在程序里。`.sig` 是 `{ keyId, signature }` 或它的数组。
- 签名不对、格式不对、序号比见过的小：拒收，用本机上次那份。
- 索引缓存过了 7 天就不再用，市场列表是空的，等联网。撤销名单缓存过期后仍照它停用插件，但自动更新停下，包里没有市场签名的官方插件不能离线装（`cf4babae6`）。
- 撤销名单**只加不减**；撤下一条要写进 `withdrawn`。命中 `disable` 的写 `disabled: true`，不删插件和它的数据。
- 从文件装插件要先在设置里打开开关。手动装的标「未经审核」：后台部分在单独的受限进程里跑，很多服务用不了，界面不加载；用户放行（`trusted: true`）后才按普通插件跑。带市场签名的不受限。
- 受限进程只能读宿主自己的 `plugins-v3/host` 目录（不放行上一级：数据文件夹选成安装文件夹时，那里有别的插件的数据）、`plugins.yml`、各级上层的 `package.json`、这个插件的包和数据目录，只能写它的数据目录。进程里的读取守卫也要放行宿主目录：Node 26（实测 26.0.0 到 26.13.1）加载模块时会经过守卫，漏掉它受限进程一启动就退出；22.15 和 24.11 不经过。
- 自动更新只装更新的版本，并且要发布满 3 天（标了 `urgent` 的不等）。换仓库、换签名密钥、多要能力时停自动更新，等用户确认。
- 用户能加 ≤8 个自己的市场，公钥不能和官方的或别的市场的重复。
- 旧第 2 版市场（仓库里的 `plugins/index.json` 等）冻结，只给旧岛读，内容不再改。

## 14 导入导出格式

| 文件 | 格式 | 规则 |
|---|---|---|
| `fuyu-settings-<时间>.json` | 同 settings.json 的 `{ app, version, exportedAt, keys }` | 存到「下载」，重名加 ` (2)`；保存 ≤2 MiB，导入不查大小；也认 `fly-island-settings-*` 和 `"app": "fly-island"`；提示分：不是 JSON、不是备份、来自更新的版本、是空的 |
| `fuyu-theme-<时间>.json` | `{ app, kind: "theme", version: 1, name, exportedAt, appearance }`，名字截到 60 字 | 提示分：不是 JSON、不是主题、来自更新的版本 |
| `*.fuyu-profile` | `{ format: "fuyu-profile", version: 1, exportedAt, from: { app, platform }, plugins, builtins, settings, shortcuts?, machineSpecific }`，键排好序 | ≤1 MiB；导入时 `plugins`、`machineSpecific` 各最多取 500 项；密钥、路径、命令不带出去，名字列在 `machineSpecific`；导入前先给用户看清单 |
| `*.fuyuaction` | 一份动作 | ≤64 KB；旧名 `*.fuyu-action.json` 只认导入，导出不用 |
| `fuyu-clipboard-<时间>.json` | `{ app: "fuyu-clipboard", version: 1, exportedAt, items, snippets }`，图片内嵌 | 导入 ≤512 MB；导入的条目 id 已被占用时换新 id（`1a0dcd94b`）；也认 `fly-island-clipboard` |
| 书签 | `{ app: "fuyu-links", version: 1, exportedAt, links }` | 导入不查 `app` 和 `version`，也认纯网址、网址数组 |
| 待办 | `<日期>.md`，Markdown | 只导出，每次整份覆盖，用户自己写进文件的内容会丢 |
| 音效包 | 文件夹，清单 `fuyu-sound-pack.json`，也认 `focusd-sound-pack.json` | 没有清单就按文件名猜；每个声音 ≤4 MB；装好后存成 `pack.json` |

## 15 卸载

- **Windows**：真卸载时先运行 `fuyu.exe --uninstall-cleanup`；升级、覆盖安装不跑。
- 默认只清：开机自启、注册表（右键菜单等照 `shell-integration.json`）、各家 Agent 里自己的钩子（还原用户原来的状态栏）、回复标记、写进各家的 MCP 配置。然后写 `uninstalled-hooks.json`，重装后照它把钩子装回去。
- 勾了「删除数据」（默认不勾，静默卸载等于不勾）才删凭据、家目录、浮屿的编辑器扩展、`%APPDATA%\com.tixxin.fuyu` 和 `%LOCALAPPDATA%\com.tixxin.fuyu`（含 WebView 数据；这两个由卸载器删）。
- **Mac** 没有卸载程序：删掉应用什么都不清，数据、钩子、钥匙串都留着。清理命令在代码里，但没有地方调用它。
- 家目录是默认的 `~/.fuyu` 且不是软链：整个删。是用户自己选的文件夹：只删认识的文件名，空了才删文件夹。
- 凭据只删正式版的，不碰开发版的。

## 16 Windows 和 Mac 不一样处

| 项 | Windows | Mac |
|---|---|---|
| 便携版 | 有 | 没有 |
| 文件权限 | 靠用户目录的系统权限 | 文件 0600、目录 0700，启动时补一遍；用户自选的文件夹不收紧，只收紧里面自己的文件（`models`、`fonts`、`runtime`、`pets`、`plugins`、`sound-packs` 除外） |
| 落盘（只有写明「落」的文件） | 普通刷盘 | 整盘刷；不支持时退回普通刷盘 |
| 开机自启 | Run 值；商店版启动任务 | 登录项 |
| 系统右键、打开方式 | 有，要用户打开开关 | 没有右键；「打开方式」对所有文件都有浮屿，写在应用包里 |
| 凭据清理 | 列出全部、按前缀删 | 钥匙串没法列，代码里有写死的名单加文件里的名字，但现在没有地方会触发 |
| 家目录被另一台电脑占着 | 弹提示后退出 | 直接退出，只写标准错误 |
| 更新包 | nsis / msi | `.app.tar.gz`，只有 Apple 芯片 |
| 正被占用的文件 | 改名会失败，要等一等重试 | 没有这个问题 |
| 桌面小组件共享数据 | 没有 | 有，深链带共享密钥和一次性请求，防别的程序冒充 |

## 17 必须保住的规则

每条都是修过的 bug。括号里是提交号。「现在」后面写的是代码今天做到了哪一步，和规则有出入的都写明了。

**读不出不等于没有**

1. 文件读不出（占用、没权限、云盘没下完）时报错或等一等，绝不当成空的再写回去（`4f4ad4c51`、`afa455d55`、`c077faa7e`、`f7e919b01`）。现在做到的：设置、待办、文件中转、日历、远程主机、SSH 列表、计时、动作、剪贴板数据库、书签、MCP 列表、代理、贴图清单、同步的设置 / 底稿 / 改动时间 / 配对名单、插件的 `config.json` 和 `storage.json`、手机配对名单、官方插件自己的文件。**现在还当空并会盖掉的**：`keybindings.json`、`window-rules.json`、不用数据库时的 `clipboard-history.json`（拿不准：后面这三个是看代码得出的，没实跑）。
2. 坏文件先改名留下，再用备份；不许悄悄换成更旧的数据（`42ca2a38b`、`2e7c9b9a7`）。现在待办、文件中转、计时、动作是这样，其中文件中转用了备份不提示；书签、MCP 列表、代理、同步那几份只改名留底，没有备份可用；`settings.json` 是复制成 `settings.json.damaged`，再用页面里的那份重建。
3. 待办第一次加载失败，那段时间写进 localStorage 的旧内容，下次启动不许盖掉 `todos.json`（`0905a3c26`）。
4. 正式版和开发版轮流开，不许各拿各的旧待办反复导入（`e52809ba4`）。
5. 磁盘拔掉时，中转页里它的文件是「够不着」，不是「被删了」，条目留着（`bb6d9dee8`）。
6. `plugins.yml` 坏了，用户关掉的内置功能必须还是关的（`44d7638a2`）：先看文件里还读得出的条目，再看 `builtin-switches.json` 里上次的开关；两处都没有时，默认关的和受保护的关着，其余打开；`builtins.json` 的 `offWhenUnread` 列的那几个键（现在只有 WorkBuddy 可用积分），配置读不出、或文件里没有而上次记的是关时，按关算。
7. 用户没法重做的数据，改名替换前先落到盘上，断电不能剩半个文件（`811d51f59`）。现在内核写的、官方插件用 `packages/own-data-file` 存的、手机配对名单做到了（闹钟每分钟记一次的「上次还开着的时间」故意不落盘，`3d68f27bd`）；插件宿主写的（计时、动作、`plugins.yml`、插件的设置和存储、`market-state.json`）、字体、剪贴板图片都不先落盘。

**几个窗口、几个来源同时改**

8. 岛和桌面卡片同时改待办：后存的发现自己旧了要先合并，不能整份盖过去（`5d24d5c51`、`3892d12ee`）；同一瞬间移动同一条也不许丢（`8b8017156`）。两个窗口之间现在只比待办和计划，今日笔记、笔记本是后存的赢；同步、插件、手机改的，所有字段都合并。关掉标题或备注的编辑框时，别处改过的要留着，没改过的字不写回（`d82960abf`）。
9. 跨天或存今天时，不许用内存里的旧归档盖掉同步来的（`a7f568a06`）。
10. 少了一个项目不等于用户删了它；删除必须是明确的请求（`98847fc6e`）。
11. 待办改了要告诉插件宿主和其他在听的窗口（`7da825307`、`057b6a3fb`）。只改今日笔记时停下打字再发，带 `noteOnly: true`；只改笔记本不通知插件宿主。

**备份、恢复、回退**

12. 恢复前先把所有文件备齐再动手，空间不够就整个不做（`89d3cf557`）。动手后个别文件正被占用，就跳过它、换完其余的，并告诉用户是哪几个。
13. 已经开始换文件后断电，下次接着做完，最多 3 次；这时磁盘满了也不许把备好的删掉（`7262e8b7a`、`b62db7fe0`）。还没开始换就满了：放弃恢复，数据不动，删掉备好的那份并告诉用户。
14. 换上去的文件必须和备份的校验值一致（`b56c7280e`）。
15. 不含设置的备份不能把现有设置清空（`1f21e9e8d`）；只含设置的备份不能删掉别的键（`a43c3548e`），只有 5 个和设置对账用的键要一起清掉，不然较新的动作、插件会被当成已删：`fuyu-settings-file-synced`、`fuyu-settings-file-synced-keys`、`fuyu-actions-local`、`fuyu-plugin-storage-local`、`fuyu-market-plugins-local`。
16. 旧版本真的启动了，才换成旧数据（`2b95f35f3`）；没装成，设置和数据都要放回来（`a11aafe8f`、`cf3a51d19`、`73fd969af`）。
17. 回退或恢复备份进行中，到重启为止，任何窗口都不许存设置（`644794804`、`aea414561`）。现在拦的是页面，靠 `fuyu-rollback-started`；内核自己写设置时不看这个标记。
18. 退到旧版本再升上来，新版本才有的选项要还在（`a18d2ec03`、`0f99438bd`、`e840c3607`、`c3be39675`）；补回来的不许再被页面填的默认值清掉（`3e644e758`）；用户在旧版本里自己改过的不动。现在只管第 2 节那两份副本里列出的选项，名单外的照样丢。
19. 用户选中要恢复的那份备份，不能因为只留 3 份被清掉（`63df2c803`）。
20. 恢复备份后，别的电脑上更新的改动不能被旧数据盖掉（`4453d228f`、`650ba15e1`）。

**同步**

21. 别的电脑时钟快了几天，本机后来的改动也要赢（`fb82f8ea8`、`c146ff84d`）；同一条的两个版本不许有相同的时间（`b0e7dfc62`）。
22. 恢复默认也是一次改动，要传到别的电脑（`d2ab8f3bc`、`808c66be0`），升级后不许被撤销（`ebd6a7895`）。
23. 旧版本不懂的新值，经它转一手不许丢（`612ba4243`、`e3d28d85c`）。现在只处理 0.4.1-beta.1 之前的版本写的两样：截图历史「不留」被改成 7 天、第 6 个以后的外观预设；别的照旧版本写的合并。
    插件名单（`fuyu-market-plugins`）：0.3.18 到 0.4.2-beta.1 装了市场插件的电脑写不出名单（镜像读插件设置被自家的权限拒了），0.4.2-beta.2 起恢复。只有内置的 `updater`（按「随程序带的、必需的」认，不只看名字）能读别的插件的设置，只读不写。恢复后的第一次对账，哪边都不删、不盖：

    | 名单里 | 本机 | 第一次对账 | 以后 |
    |---|---|---|---|
    | 没有 | 装着 | 补上本机这条 | 本机改了就更新 |
    | 有，设置一样 | 装着 | 不动 | 同上 |
    | 有，设置不同 | 装着 | 名单和本机都不动，插件页横幅让用户选 | 选了，或本机再改，才更新 |
    | 有 | 没装 | 留着，插件页提示可以装 | 不删 |
    | 有 | 没装，旧记录说装过 | 旧记录作废，留着 | 不删 |
    | 有，设置不同 | 装着，旧记录和本机不同 | 旧记录作废，名单不动 | 同第三行 |
    | 随便 | 有插件的设置读不出 | 那一条不动，别的照常 | 读得出再对 |

    之后在本机卸载才从名单删掉那一条；别的电脑还装着的会再补回来，不会跟着卸载。一台新一台旧时，旧的那台只收不写，升级后按上表走。
24. 加密过的位置，不问用户就不许传明文；换路径写法、升级、断开重连都一样（`3c8dfafc1`、`04994a571`、`9a27bf0d8`、`82531f101`、`69a44d5ba`）；记录文件读不出也一样（`1dfebc175`）。一件事只问一次（`7ee72d8d2`），那里又出现新的加密文件才再问。选「不加密继续」时，别的加密位置的密钥要留着（`d7e98bafb`）。局域网直连本身走加密连接，不问。

**密钥和隐私**

25. 自定义服务的密钥只发给保存时的那个协议、主机和端口，换了要重新填（`2945ae40f`），只改路径不用。本机地址不限；以前没记地址的，绑第一次用的那个。
26. 配置包和名单同步不带密钥、路径、命令；服务器地址变了而本机存着密钥，先问（`82f642e66`、`6b11204e4`、`dfbf8d90c`）；合并名单时每个密钥跟着自己那一项和它的地址（`6ff54d0f1`）。日历订阅链接、代理地址也算密钥，不进报错和页面（`8373c3fe7`、`986117bdf`）。
27. Mac 上内核写自己的文件只有本人可读，包括临时文件（`20af86e13`、`406e586cb`）。例外：改别的程序的配置时保留原来的权限，钩子脚本要能执行；`todos.json`、剪贴板图片、截图、插件宿主写的文件，写的时候没设权限，启动时才把家目录里认识的文件和文件夹收紧一遍（文件夹里面的不逐个改，靠文件夹 0700 挡着）；用户自选的家目录本身不收紧。
28. 复制验证码，或从历史里再复制遮住的、私密的条目时，打上「别记录」的标记，不进系统和自己的剪贴板历史（`5b39979db`）。别的复制密钥的地方打不打标记没核实。
29. 给用户复制的诊断信息里，用户名、网络路径、`file://` 地址都要脱敏（`2636f117e`）。磁盘上的日志原文只去掉密钥、令牌、邮箱。
30. 用户从快捷启动打开网络共享上的程序，先问一次，按路径记住（`4703834c2`、`fca03c494`）；插件要开的、cc-connect 装在网络上的，直接拒绝。

**别人的配置**

31. 别家的配置读不出就不写，绝不整份覆盖（`3a07fb56f`）；只删自己的钩子，用户的和别的程序的原样留（`a72440589`）。
32. 几家的钩子一家一家改，不并发写（`8ffedc87e`）；检查和修复不许弄丢 Codex 的信任记录（`91ea7c24f`）。
33. 钩子在**调用时**读端口和令牌，不写死在别人的配置里（`27285434a`）；Claude Code 的写成一整条命令（`65a98b59b`）。
34. 用 `FUYU_HOME` 开另一份时，不自动改全局钩子（`760ba52d2`），用户在设置里手动点的照做；家目录换了地方，钩子要跟着重装（`cd89b76ab`）。

**开机自启和安装**

35. Windows：升级、先卸后装、静默重装，自启开着的还得开着（`f7a64c8e1`）；安装取消或失败要还原（`57b584761`、`398da62df`）。原值只记在安装器内存里，安装器中途被强行结束时还原不了。
36. Windows：用户在任务管理器里关掉的，不许偷偷改回来，要说清楚（`e8ea7a78f`）；路径太长系统会忽略，要报错而不是显示「已开」（`467af1cdd`）。
37. AI 工具正开着 `bin\fuyu.exe` 时，更新照样能装（`daca50f4f`、`058cd062e`）；静默或带进度安装时实在挪不开就先留旧的，下次更新再换。
38. 右键选多个文件，要并成一批交给插件（`0eeab6672`）。

**更新和市场**

39. 官网没跟上不许挡住 GitHub 上的新版（`2cb666e2f`）；说「已是最新」前要等 GitHub 答完或超时；有来源没答上来时，已下好的包不许丢，除非查到更新的版本（`134bb34bb`）。
40. 一个来源给了坏内容就换下一个，GitHub 本身不能被镜像挤掉（`dd75a9e60`、`a9ed3693a`）；开头快、后来限速的镜像要让给没试过的来源，但每个来源都慢时最多换一圈，已下好的不能丢（C344）；失效的镜像域名不许再用（`7bcfec302`）。平时检查更新不走镜像。
41. 升级只接受更新的、签名绑着版本号的包（`7a50817da`）；回退只接受用户选的那个版本，签名里有版本号就必须对上，老包没有也放行。
42. 后台检查跟着用户选的通道走（`248f05709`），回退没成要把通道还回去（`489eab711`、`36bd353c6`）；测试版清单拿不到时用正式版的（`6889a238c`）。
43. 旧的撤销名单不能让撤销过的插件复活（`58bcd1b87`、`845a4a876`；最早在 `c65a4f8a2`，那是已删掉的第 2 版），缓存的市场清单也不许退回更旧的（`cf4babae6`）。自动更新只装更新的版本；从文件装、或安装请求里写明版本时，**现在不拦更旧的版本**。
44. 第三方插件第一次出现签名、换了签名密钥，不自动更新过去，等用户确认（`0be7c4011`；最早在 `8a1e67f95`，那是已删掉的第 2 版）；换了仓库的，官方插件也一样停。

**插件宿主不在时**

45. 浮屿开着时，倒计时到点必须响，插件宿主没起来由内核顶上（`e0decd7de`）：断开 20 秒、或宿主起来 3 秒后计时插件还没好就接手。响过或等着的那些，用户晚点才处理也照样能再响（`3d3670a04`）。
    Windows 关机或注销前会先问每个程序，浮屿一被问就停插件宿主，倒计时同时交给内核；用户又取消时要把宿主重新拉起来，不能一直停到重启浮屿。停和起排队做，同时只起一个；这期间又被问一次、真的关机、用户退出浮屿，都以后来的为准；安全模式和失败次数不清零（`8234ecddd`）。
46. 插件自己存设置也要先写临时文件再改名，存不进要让用户知道（`b1d0c30bd`）。现在还直接写的：官方插件系统监控（`config.json`、`thermal-zone.json`）和天气的 `cache.json`；平台存的插件 `config.json`、`storage.json` 已经先写临时文件再改名，读不出就拒绝写（`06b17e1bd`）。官方插件里用户自己写的内容（日期、闹钟、城市、自选股、仓库、讲稿、应用名单、布局预设、存储地址等）按「备份恢复」处理：一时读不出就不写，每 15 秒再读一次，读到就换回原来的内容；期间来了改动就当场再读，读到了接着改，读不到才报错（改动是整张名单，或者是「载入示例」这种不带参数的整份替换时，刚读回来的那次也报错，免得用旧画面的名单或示例盖掉真的；名单不空又不是示例时，「载入示例」什么都不做）；文件不在、备份又读不开，也按一时读不出处理。内容坏了改名成 `<文件>.bad-<毫秒>`，有 `<文件>.bak` 用备份并马上写回原文件，没有才从空开始，不放示例；没有文件、没有备份、也没有 `.bad-*` 才当新装。Antigravity 审批读不出或坏了又没有备份时按最严的一档（只读命令仍不打扰），并让用户看到要重新选，不许退回「不拦命令」。会话历史（0.4.1 起）读不出或坏了又没有备份时，先暂停记录、一条历史也不清理，并让用户重新选保留多久，不许当成默认的 7 天去清；某一天的 `history/<日>.jsonl` 一时读不出时不写这个文件，新记录先留在内存里，读得出了再合并写回。番茄钟（1.6.3 起，`pomodoro.json`：设置、当天轮数、正在走的一轮）一时读不出时照常能用，也不清掉正在走的计时；读得出了把这期间完成的轮数加上去，设置用文件里的。没存上时，倒数日、闹钟、提词器和图床的表单要留着用户填的内容，写明是没存上，不能说成插件没回应或网络问题。停手半秒才存的（全能计算器、下班倒计时）一直改也最多 2 秒存一次；退出浮屿时要先让插件收尾、把没存的写掉，最多等 1 秒。手机远控的 `config.json` 不走这套，坏了仍当全关。

**别的数据规则**

47. 日历、远程主机、SSH 列表两次保存撞在一起，两边的改动都要在（`2167e4dae`）。
48. `todos.json` 里不认识的字段要留着；待办图片先对过 `todos.json` 里的待办、笔记、归档再删（`467b72539`、`cf9947ec8`）。
49. 不自动结转时，没勾掉的重复待办，换天后下一次照样要排上（`ba5bdec4d`）。
50. 恢复默认设置时留着用户的待办项目（`3c97f11ac`）。
51. 剪贴板图片只在没有条目、也没有能撤销的删除在用时才删（`11322708b`）；导入的条目 id 已被占用时换新 id，不盖掉原来那条（`1a0dcd94b`）。
52. 上次的贴图没全恢复出来之前，不许存贴图清单（`f173631d1`）；正在录屏时退出或更新，先把录像收尾，最多等 10 秒（`4e0e63041`）。
53. 没做完的回退记录，开过别的版本或过了 24 小时就作废（`8d9952814`）；旧版本没起来时，磁盘满了也要能记下「回退没做完」，好把页面数据放回去（`b46080e08`）；退回去后，用户跳过的版本号还在（`3cebf7f57`）。
54. 用户原来的状态栏命令按配置目录各记一份，移除时还回去（`222b228c0`、`e5efe91d1`）。
55. 改 Codex、DSH 的配置时，用户自己的表、注释、换行方式原样留（`740527a47`、`684f4f27e`、`ae4d2f93b`、`6da27e544`）；Cursor 的 `hooks.json` 里没有浮屿的钩子就不动它（`df7d12320`）。
56. 几个钩子同时写 Agent 状态，留最新的那个（`740d41635`）。
57. 计时、动作的文件：坏的留一份再用备份，读不出就不写、之后再合并，存失败一分钟内重试，删掉的不许回来（`c91b9783d`、`d1b3a7569`、`7e06f8122`）；一段专注最多记一次，正在记一段时插件停了，别的几段不许丢（`450e0c685`）。
58. 日历这次没读到，留着上次读到的日程（`25167efd2`）。
59. 卸载插件先核对 id，市场的写操作只收设置窗口发来的（`8693850e5`）。
60. Mac 聊天提醒：第一次读到的未读数只当起点，不提醒（`35c858175`）。
61. 剪贴板的 JSON 并回数据库时（旧版本写过，或上次数据库暂时用不了），不能丢收藏和旧条目：上次记录里没有的条目，两边都有时只取较晚的复制时间，收藏、备注、标签留数据库的；上次记录里的，才跟着 JSON 改和删。JSON 里一条上次记录过的都没有，就不当成「全删了」；代码片段单独判断。代价：在旧版本里把历史全部清空，这个操作带不过来（`3c9bdd52e`）。
62. 插件密钥的名字从 `plugin-secrets.json` 里少了（文件坏了、读不出、换了家目录），只要系统凭据里还有，同步就当它还在，不许在别的电脑上删掉；真的删除是先删凭据，所以照样同步（`221c7149f`）。
63. 每次启动会按旧名的卸载项（`fly-island`）静默卸掉旧版。那一项指向的就是现在这份浮屿所在的文件夹时什么都不做，不然卸掉的是自己；旧的卸载项和旧程序文件留着（`62bde475c`）。
64. 插件包还在、`plugins.yml` 里没有它或没写来源时，来源看 `market-state.json` 的安装记录：有市场安装的记录、之后又没从文件装过，才算市场的；团队市场来的标「未经审核」；没有记录就算从文件装的，按受限跑，从市场重装后恢复（`6cf61df4b`）。
65. 设置页还没拿到存着的代理设置时，用户点「跟随系统」或「直连」，要先读出来、只改模式，不能把空表单存进去；读取要等系统代理脚本，可能要几秒（`d20ef7f1c`）。
66. 官方插件联网要走浮屿里设的代理：GitHub 问题（`2ba840e80`）和计算器的汇率（`efab9c54e`）以前直接连，只能靠代理上网的人一直加载不出来。每个请求自己计时，前者 15 秒；汇率每个来源 10 秒，超时换备用来源。
67. 天气取到了预报、但城市的坐标或站点存不进去时，预报照样显示，不能说成网络问题（`05e513c5f`）。

## 18 可以直接搬去验收的测试

都是「给输入、看输出」，不开窗口。

| 管什么 | 文件 |
|---|---|
| 共享样例，Rust 和 JS 两边都读 | `packages/plugin-base/test/fixtures/switch-recovery.json`、`packages/plugin-base/test/fixtures/proxy-bypass.json` |
| settings.json 合并、坏文件、旧版本补回 | `src/desktop/tauri/crates/fuyu-kernel/src/settings_file/tests.rs`、`src/desktop/tauri/crates/fuyu-kernel/src/settings_file/newer_values_tests.rs`、`src/desktop/tauri/crates/fuyu-kernel/src/settings_tests.rs` |
| 家目录顺序、搬家 | `src/desktop/tauri/crates/fuyu-kernel/src/home_dir/data_home_tests.rs`、`src/desktop/tauri/crates/fuyu-kernel/src/home_dir/migration_tests.rs`、`src/desktop/tauri/crates/fuyu-kernel/src/rename_migration/tests.rs` |
| 备份、恢复、回退 | `src/desktop/tauri/crates/fuyu-kernel/src/system/update_backup/tests.rs`、`src/desktop/tauri/crates/fuyu-kernel/src/system/update_backup/restore_tests.rs`、`src/desktop/tauri/crates/fuyu-kernel/src/system/update_backup/rollback_tests.rs` |
| 更新通道、间隔、多来源 | `src/desktop/tauri/crates/fuyu-kernel/src/system/update/policy_tests.rs`、`src/desktop/tauri/crates/fuyu-kernel/src/system/update/channel_answer_tests.rs`、`src/desktop/tauri/crates/fuyu-kernel/src/system/update/staged_tests.rs` |
| 同步合并、旧版本混用、加密位置 | `src/desktop/tauri/crates/fuyu-kernel/src/sync/tests.rs`、`src/desktop/tauri/crates/fuyu-kernel/src/sync/older_versions_tests.rs`、`src/desktop/tauri/crates/fuyu-kernel/src/sync/settings_meta_tests.rs`、`src/desktop/tauri/crates/fuyu-kernel/src/sync/crypto/location_tests.rs` |
| 文件中转、剪贴板库 | `src/desktop/tauri/crates/fuyu-kernel/src/file_shelf/list_file_tests.rs`、`src/desktop/tauri/crates/fuyu-kernel/src/clipboard_history/store/sqlite_tests.rs`、`src/desktop/tauri/crates/fuyu-kernel/src/clipboard_history/links_tests.rs` |
| 本地接口、命令行 | `src/desktop/tauri/crates/fuyu-kernel/src/local_api/tests.rs`、`src/desktop/tauri/crates/fuyu-kernel/tests/headless_local_api.rs`、`src/desktop/tauri/crates/fuyu-kernel/tests/local_api_token_copy.rs`、`src/desktop/tauri/crates/fuyu-cli/src/tools_tests.rs`、`src/desktop/tauri/crates/fuyu-cli/src/activity_tests.rs` |
| 深链、右键、配置包、授权 | `src/desktop/tauri/crates/fuyu-kernel/src/plugin_kernel/action_link_tests.rs`、`src/desktop/tauri/crates/fuyu-kernel/src/plugin_kernel/plugin_link_tests.rs`、`src/desktop/tauri/crates/fuyu-kernel/src/shell_integration/tests.rs`、`src/desktop/tauri/crates/fuyu-kernel/src/profile/tests.rs`、`src/desktop/tauri/crates/fuyu-kernel/src/plugin_kernel/desktop_widgets_grants_tests.rs` |
| 不开窗口的整条路 | `src/desktop/tauri/crates/fuyu-kernel/tests/headless_todos.rs`、`src/desktop/tauri/crates/fuyu-kernel/tests/headless_sync.rs`、`src/desktop/tauri/crates/fuyu-kernel/tests/headless_clipboard.rs`、`src/desktop/tauri/crates/fuyu-kernel/tests/broken_plugins_file.rs`、`src/desktop/tauri/crates/fuyu-kernel/tests/approval_token_renewal.rs` |
| 备份文件、白名单、改名键 | `tests/unit/settings/settings-backup.test.mjs`、`tests/unit/settings/settings-file.test.mjs`、`tests/unit/settings/sync-settings-whitelist.test.mjs`、`tests/unit/settings/renamed-keys.test.mjs`、`tests/unit/settings/unfinished-rollback.test.mjs`、`tests/unit/system/update-backup-snapshot.test.mjs` |
| 待办迁移、冲突合并 | `tests/unit/todo/todo-migration.test.mjs`、`tests/unit/todo/todo-edit-merge.test.mjs`、`tests/unit/todo/todo-save-conflict.test.mjs`、`tests/unit/todo/todo-archive-sync.test.mjs` |
| 动作的状态和定时文件 | `tests/unit/actions/actions-state-file.test.mjs`、`tests/unit/actions/actions-schedule-file.test.mjs` |
| 插件包、签名、市场清单 | `packages/plugin-manifest/test/package.test.mjs`、`packages/plugin-manifest/test/signature.test.mjs`、`packages/plugin-manifest/test/manifest.test.mjs`、`packages/plugin-market/test/index-format.test.mjs`、`packages/plugin-market/test/revoked.test.mjs`、`packages/plugin-market/test/documents.test.mjs`、`packages/plugin-market/test/semver-parity.test.mjs` |
| 坏的 plugins.yml | `packages/plugin-base/test/switch-recovery.test.mjs`、`packages/plugin-base/test/plugins-file-broken.test.mjs` |
| 安装器保自启、发布清单 | `tests/scripts/build/nsis-autostart.test.mjs`、`tests/scripts/release/release-manifest.test.mjs`、`tests/scripts/release/release-signed-version.test.mjs` |

## 和文档对不上的

| 文档 | 代码 |
|---|---|
| [data-storage.md](../data-storage.md) 像是全部文件的清单 | 少了这些（有的只写在 `contracts/` 里）：`mcp-servers.json`、`agent-config-dirs.json`、`shell-integration.json`、`reset-feed-state.json`、七份 `*-grants` / `*-mutes` / `*-approvals`（selection、pointer、system-control、approval、mobile-surface、notification、link）、`keybindings.json`、`access.json`、`macos-widgets-bindings.json`、`dev-copy.json` |
| 除了归档的任务，哪份文档都没有 | `plugin-versions.json`、`window-rules.json`、`editor-bridges/` |
| 只写在功能或平台文档里，不在 data-storage.md | `native-osd-state.json`、`console.json`、`wechat-gate/` |
| data-storage.md 写 `pomodoro.json` 在应用数据目录 | 在家目录。同一份文档里别处的「应用数据目录」也可能是搬家前的老说法 |
| data-storage.md 的更新前备份没写字体 | `fonts` 也进备份 |
| data-storage.md 没写 `newerTuckChoices` | settings.json 里有，只写在 `contracts/data-sync.md`、`contracts/island.md` |
| storage-keys.md 没写 | `fuyu-notes`、`fuyu-notes-seeded-v1`、`fuyu-collapsed-gestures`、`fuyu-crash-notice-ack-at` |
| storage-keys.md 写 settings.json 现在在 `%APPDATA%\com.tixxin.fuyu` | 在家目录，默认 `~/.fuyu` |
| `fuyu-collapsed-gestures` 是用户设置 | 不在备份键里，换电脑、导出设置都不带；其他同类设置都带 |
| 设置文件「43 个键」 | 实际多一个只在本机的 `fuyu-update-channel` |

代码里几处和同类做法不一致，重写时要先定要不要照搬：

- 用户改的插件快捷键 `keybindings.json`、`window-rules.json` 也是读不出就当空，而且直接写，不先写临时文件。
- **各插件存储的镜像 `fuyu-plugin-storage` 从 0.3.18 起一直不更新，也不把别的电脑来的写回**：内置的 `updater` 调 `plugin-storage/v1` 的 `list`、`replace` 都被拒。没修：放开以后，两台电脑各有各的存储时，后对账的会整份盖掉先对账的，要先定怎么合。
- 内核的读取名单里有 `fuyu-calendar-eve-reminded`、`fuyu-integration-health-dismissed`，但没有谁把它们写进 settings.json。
- 家目录是用户自选的文件夹时，卸载只删认识的名字，认识的名单里缺：`mcp-servers.json`、`github-mirrors.json`、`theme-market-copy.json`、`quick-launch-network.json`、`pomodoro.json`、`dev-priority.json`、`messages-background.json`、`todo-reminder-seen.json`、`quota-reset-subs.json`、`reset-feed-state.json`、`native-osd-state.json`、`startup-trace.*`、`screenshot-pins/`、`updates/`、`desktop-widget-media*`、`mobile-*.json`，`todo/`、`dev-copy.json`、`macos-widgets-bindings.json`，以及不以 `agent-` 开头的授权文件。
- Mac 卸载删凭据的名单缺：`network-proxy`、`relay-balance`、`sync` 的 `encryption-data-key` 和 `lan-identity`；而且现在没有地方会运行这份名单。
- 命令行找接口文件和主程序找家目录的顺序不同（命令行先应用数据目录，不读指针）。

## 没核实的

- 表里写着「没核实」的格子。
- 用户在应用里移除钩子后，靠什么记住不再自动装；- 检查更新的「20 秒」是每个地址各算，还是合起来算。
- msi 安装包和商店版的安装范围、卸载行为；卸载后 `Software\Classes\fuyu` 会不会留下。
- `fuyu-settings` 每个字段的默认值和取值范围不在这份里，这次只核了它们的同步方式。
- `agent-*` 状态类小文件坏了当空，是看读文件的代码得出的，没逐个试。
- 商店版（MSIX）里注册表和应用数据的重定向会不会改变上面的路径。
- 所有「断电」「磁盘满」「云盘占位文件」的表现只看了代码和提交说明，没有在真机上试。
- 第 17 节的规则都对过现在的代码；第 26、31 条只看了一部分代码，其余靠提交说明。
- Mac 上遮住的剪贴板条目走别的粘贴路径时，打不打「别记录」的标记。
