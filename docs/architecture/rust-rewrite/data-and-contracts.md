---
status: active
last_reviewed: 2026-12-23
---

# 落盘数据和对外契约：重写时必须一样的行为

给「整个浮屿改写成 Rust」对着验收用。写的是现在的代码（`8350aaa57`，0.4.2-beta 期间）怎么表现，不写怎么重写。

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
| 1 | 环境变量 `FUYU_HOME` | 去空白后是绝对路径；相对路径忽略 |
| 2 | 便携：exe 旁有 `fuyu-portable.txt` → 旁边的 `data\` | 只在 Windows 非商店版；先试写 `.fuyu-write-test`，写不进就退回下一条并提示 |
| 3 | 指针文件：应用数据目录的 `home.json` | `{ "home": "D:\\FuyuData" }`；允许 BOM；坏的或相对路径忽略 |
| 4 | `%USERPROFILE%\.fuyu` / `~/.fuyu` | 默认 |
| 5 | 应用数据目录 | 连用户目录都取不到时 |

- 开发版（lane）不走上面的顺序，直接用自己的应用数据目录 `com.tixxin.fuyu.lane-<编号>`。
- 来源是 `FUYU_HOME` 时，不自动改写用户机器上各家 Agent 的钩子（`760ba52d2`）。
- 旧数据搬不动时，这一次留在应用数据目录跑，下次再搬。
- 锁：家目录的 `fuyu.lock` `{ "computer": "PC-A", "pid": 1234, "at": 1766400000000 }`，每 60 秒刷新，3 分钟没刷新算失效。**另一台电脑**持有新鲜的锁时弹提示并退出；同一台电脑不拦。退出时只删自己的锁。
- 写文件的统一做法：先写 `<文件>.tmp` 再改名；目标被别的程序占着时等 50/100/150 毫秒重试；Mac / Linux 上权限 0600，不跟着软链走。用户没法重做的数据改名前先落盘（`811d51f59`）。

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
| 谁写 | 只有内核写。页面交 `{ key, before, after }`，内核三方合并：对象按字段，带 `id` 的数组按 `id`，其他整个换成 `after` |
| 谁读 | 内核（30 个键，见下节「核」列）、各窗口、同步、更新备份、`fuyu profile` |
| 哪些键进得去 | 第 3 节表里的 43 个备份键，加 `fuyu-update-channel`（只在本机，不同步、不导出） |
| 格式要求 | 带换行的缩进 JSON，≤4 MiB；每个键以 `fuyu-` 开头、值是**字符串**，有一个不合格整份算坏 |
| 不认识的键和顶层字段 | 原样留在文件里，不给页面 |
| 文件没了 | 只接受页面交来的整份设置，据此重建 |
| 文件坏了 | 先复制成 `settings.json.damaged`，再接受整份 |
| 文件读不出（被占用、没权限） | 报错，不当成没有，不写 |
| 第一次由内核写之前 | 把原样的 `settings.json` 和 localStorage 存进 `settings-before-kernel/`（≤32 MiB），只留第一份 |
| `newerValues`、`newerTuckChoices` | 旧版本会丢掉的新选项的副本。启动时发现顶层 `exportedAt` 比副本里的新，说明旧版本写过，就把丢掉的补回来（`a18d2ec03`、`0f99438bd`、`e840c3607`）。文件太大时先丢这两份 |
| 改动时间 | 旁边的 `settings-sync-meta.json` `{ version: 1, keys, fields, records }`，给同步用；坏了当没有 |
| 通知 | 事件 `settings-sync-applied`；内核内部 `settings.changed` |
| 能不能删 | 能，窗口里还有镜像时会重建；镜像也没了就回到默认 |

`fuyu-settings` 里约 330 个字段，每个字段的默认值和范围归各功能的清单；同步方式以 `src/desktop/tauri/crates/fuyu-kernel/src/sync/settings_whitelist.json` 为准：269 个同步、46 个只在本机、12 个只在第一次合并时取对方的、1 个按 `id` 合并（`todoProjects`）。只在本机的主要是：位置和尺寸（`marginY`、`panelWidth`、`pageSizes`、`islandMonitor`、`islandForm` 等）、快捷键、贴边和游戏避让、装在本机的字体、钩子自动安装、省电模式。

## 3 localStorage

一句话：界面侧的存储，键都以 `fuyu-` 开头。WebView 数据目录里，删掉等于清空界面状态。逐键的完整格式见 [storage-keys.md](../contracts/storage-keys.md)。

读到坏 JSON、值不认识、被系统禁用时：一律用默认值，不报错，岛照常能用（`eeb40abf8`）。

### 3.1 会进设置文件、备份和导出的 43 个键

「同步」：同＝整键同步；本＝只在本机；选＝用户勾了那一组才同步；按 id＝逐条合并；字段＝逐字段定。「核」＝内核也读，岛关着时照样生效。

| 键 | 内容 | 同步 | 核 |
|---|---|---|---|
| `fuyu-settings` | 主设置对象 | 字段 | 核 |
| `fuyu-setting-presets` | 外观预设，数组，带 `id` | 按 id | |
| `fuyu-locale` | `"zh-CN"` / `"en"`，纯字符串 | 同 | 核 |
| `fuyu-translation-settings` | 翻译和 AI 服务选择、快捷键；不含密钥 | 字段 | 核 |
| `fuyu-music-sources` | `[{ id, label, lastSeen }]` | 本 | |
| `fuyu-qq-notifications-enabled`、`fuyu-wechat-reminders-enabled` | `"true"` / `"false"`，是内置插件 `messages` 开关的镜像 | 本 | |
| `fuyu-wechat-expose-ui`、`fuyu-wechat-hide-taskbar-button`、`fuyu-wechat-watch-allow-mentions` | 布尔字符串；最后一个缺省为开 | 本 | 核 |
| `fuyu-wechat-watch-contacts` | 字符串数组，空＝全部提醒 | 本 | 核 |
| `fuyu-qq-mail-settings` | `{ accounts: [{ email, host, enabled }] }`，也读旧的 `{ email, enabled }` | 选 | 核 |
| `fuyu-qq-mail-remote-images` | 是否加载远程图片 | 同 | |
| `fuyu-collapsed-items` | `{ version: 1, items: [{ id, zone, hidden?, shelf? }] }` | 选 | |
| `fuyu-island-pages` | `{ version: 1, order, hidden, icons?, names?, placement? }` | 选 | |
| `fuyu-side-docks` | `{ version: 1, left, right, … }` | 选 | 核 |
| `fuyu-page-icons` | `{ version: 1, images: [{ id, data, mono }] }` | 选 | |
| `fuyu-custom-panels` | `{ version: 1, panels }` | 选 | |
| `fuyu-collapsed-text` | `{ version: 1, notch: {…}, order? }` | 选 | |
| `fuyu-desktop-widgets` | `{ enabled, monitorKey, locked, opacity, widgets }`，正本在 settings.json，按版本号比较后写 | 本 | 核 |
| `fuyu-screenshot-annotation` | 标注样式 | 同 | |
| `fuyu-screenshot-settings` | 快捷键、延时、保存格式、文件夹 | 字段 | 核 |
| `fuyu-save-directory` | 待办导出文件夹，纯字符串 | 本 | 核 |
| `fuyu-update-preferences` | 自动检查、跳过的版本、间隔（1/6/12/24，默认 6 小时）等 | 本 | 核 |
| `fuyu-agent-sounds` | 音效开关、音量、各事件音效 | 字段 | 核 |
| `fuyu-agent-session-filters` | `[{ kind, value }]`，≤50 | 同 | 核 |
| `fuyu-plugin-notice-mutes` | 被静音的插件 id 数组 | 同 | 核 |
| `fuyu-agent-approval` | `{ onIsland, whenInFront }`，都默认关 | 同 | 核 |
| `fuyu-agent-push` | 推到手机，默认关；服务器地址只在本机 | 字段 | 核 |
| `fuyu-official-reset-feed` | 官网重置额度消息的订阅 | 同 | 核 |
| `fuyu-lyrics-offsets` / `fuyu-lyrics-source-offsets` | 歌词偏移毫秒：按歌（≤500）/ 按播放器（≤64） | 同 / 本 | |
| `fuyu-tray-menu-layout` | `"entry"` / `"status"` / `"compact"`，纯字符串 | 同 | |
| `fuyu-voice-input` | `{ enabled: false, shortcut: "Ctrl+Shift+Space" }`；空串＝不注册 | 字段 | 核 |
| `fuyu-todo-prefs` / `fuyu-calendar-prefs` | 待办、日历的扩展设置 | 同 | 核 |
| `fuyu-battery-prefs` / `fuyu-clock-prefs` | 收起条上电池、时钟怎么显示 | 同 | |
| `fuyu-break-reminders` | `{ enabled: false, items }` | 本 | 核 |
| `fuyu-shell-integration` | `{ enabled: false }`，系统右键和打开方式的总开关 | 本 | 核 |
| `fuyu-market-plugins` | 已装市场插件名单 `[{ id, source, enabled, config?, configOmitted?, configLocal? }]` | 按 id | 核 |
| `fuyu-actions` | 动作文件的镜像 `[{ id, doc }]` | 按 id | 核 |
| `fuyu-plugin-storage` | 各插件存储的镜像 `[{ id, values }]` | 按 id | 核 |

### 3.2 只在本机、不备份的键

| 类 | 键 |
|---|---|
| 设置文件那边的记号 | `fuyu-update-channel`（`"stable"` / `"beta"`；也写进 settings.json 给内核读，没有时 beta 版本按 beta）、`fuyu-settings-file-synced`、`fuyu-settings-file-synced-keys`、`fuyu-settings-original-kept`、`fuyu-rollback-started`（有它时所有窗口都不许存设置） |
| 一次性迁移记号，值 `"1"` 或 `{ at }` | `fuyu-collapsed-text-default-v1`、`fuyu-collapsed-text-flash-v1`、`fuyu-glass-backdrop-default-v1`、`fuyu-agent-light-jellyfish-v1`、`fuyu-panel-fade-floor-default-v1`、`fuyu-todos-migrated-v1`、`fuyu-timers-migrated-v1`、`fuyu-legacy-switches`、`fuyu-notes-seeded-v1` |
| 待办旧数据（只在没有 `todos.json` 时读，给旧版本留着，不删） | `fuyu-todos`、`fuyu-active-todo`、`fuyu-current-date`、`fuyu-archives`、`fuyu-scheduled-todos`、`fuyu-daily-note`、`fuyu-notes`、`fuyu-last-saved-signature` |
| 只有这里有、删了就丢的用户内容 | `fuyu-daily-widgets`（喝水、习惯、打卡、便签、倒数日）、`fuyu-quick-launch`、`fuyu-search-pins`、`fuyu-search-fallbacks`、`fuyu-actions-island`、`fuyu-collapsed-gestures`（`{ doubleClick, middleClick, wheelUp, wheelDown }`，默认都是 `"none"`）、`fuyu-tray-plugin-cards`、`fuyu-cc-connect-remote-paths`、`fuyu-position`（`{ x, y, edge?, along? }`）、`fuyu-timer-recents` |
| 授权和隐私记录 | `fuyu-agent-ask-callers`、`fuyu-screenshot-ask-consent`、`fuyu-plugin-surface-prefs`、`fuyu-qq-notification-access-requested`、`fuyu-permission-recheck`（Mac） |
| 防重复提醒 | `fuyu-todo-reminder-seen`、`fuyu-calendar-eve-reminded`、`fuyu-integration-health-dismissed`（后两个内核也读）、`fuyu-message-handled`（≤500）、`fuyu-agent-seen-turns`（≤300）、`fuyu-reset-credit-reminders`（≤200）、`fuyu-quota-reset-subs`、`fuyu-crash-notice-ack-at` |
| 对账用的指纹 | `fuyu-market-plugins-local`、`fuyu-actions-local`、`fuyu-plugin-storage-local` |
| 界面记忆 | `fuyu-last-page`、`fuyu-music-last-played`、`fuyu-about-tab`、`fuyu-about-contributors-view`、`fuyu-settings-whats-new`、`fuyu-settings-recent`、`fuyu-settings-layout`、`fuyu-notice-source-memory`、`fuyu-plugin-notice-senders`、`fuyu-screenshot-last-region`、`fuyu-screenshot-beautify`、`fuyu-page-icon-recent`、`fuyu-file-shelf-layout`、`fuyu-first-hints`、`fuyu-unread-item-tip`、`fuyu-onboarding-guide-version`、`fuyu-agent-hidden-sessions`、`fuyu-agent-editor-extension-dismissed`、`fuyu-search-usage`（≤300）、`fuyu-notice-pause` |
| 缓存 | `fuyu-builtin-switches-cache`、`fuyu-battery-history`、`fuyu-collapsed-overflow`、`fuyu-community-copy`、`fuyu-agent-tide`、`fuyu-timers` |
| 窗口之间递话，读一次就删或几秒后作废 | `fuyu-settings-focus`（10 秒）、`fuyu-position-reset`、`fuyu-panel-preview`（2 秒）、`fuyu-caps-lock-demo`（5 秒）、`fuyu-todo-project-edit`、`fuyu-calendar-refresh-at`、`fuyu-translation-handoff`、`fuyu-onboarding-welcome`、`fuyu-onboarding-demo`、`fuyu-onboarding-director`、`fuyu-onboarding-mode`（15 秒）、`fuyu-onboarding-bundle` |
| 看着像键其实不是 | `fuyu-*-changed`、`fuyu-settings-updated`、`fuyu-hide-tooltip`、`fuyu-dismiss-island-overlays`、`fuyu-page-arrow-pulse`、`fuyu-desktop-widgets-storage-error` 是同窗口事件名 |
| 早删了，用户机器上可能还有 | `fuyu-plugin-pages`、`fuyu-plugin-market-favorites`；`fuyu-qq-auto-clear`、`fuyu-wechat-auto-clear` 只读不写 |

改名兼容：`focusd-island-*` 在前端最早一步复制成 `fuyu-*`，新键已有就不盖，旧键不删。删除时间见 [renames.md](../contracts/renames.md)。

## 4 家目录里的文件

写的都是「先写临时文件再改名」。「落」＝改名前先落盘。

### 4.1 用户的内容

| 文件 | 结构（真实字段，值是编的） | 谁写 / 什么时候 | 坏了 | 能不能删 |
|---|---|---|---|---|
| `todos.json` | `{ "version": 2, "revision": 41, "date": "2026-12-22", "todos": [{ "id": "a1", "title": "示例" }], "scheduled": [], "archives": [], "dailyNote": "", "activeTodoId": null, "notes": [], "tombstones": [] }`；不认识的字段保留 | 内核；每次改动。版本号对不上时把当前列表回给窗口合并 | 备份恢复：`.bak` 每次都写，坏的改名 `todos.json.bad-<毫秒>`；没有备份才用 localStorage 旧数据 | 丢数据 |
| `todos-migration-backup*.json`、`todos.before-reimport-<毫秒>.json` | 同上 | 迁移、重新导入前；后者留 3 份 | — | 能 |
| `todo-reminder-seen.json` | `{ version, days: { "2026-12-22": ["…"] } }` 每天 ≤200 | 内核；提醒过之后 | 当空 | 能，可能重复提醒一次 |
| `file-shelf.json` | `{ items: [{ id, path, name, … }] }`，上限默认 100（20–200） | 内核；落 | 备份恢复；暂时读不出就不改名不写，每分钟再读；坏条目逐个丢 | 丢数据（只丢列表，文件不动） |
| `clipboard-history.db`（SQLite，带 `-wal`、`-shm`） | 剪贴板条目、置顶、代码片段 | 内核；每次复制 | 改名 `.broken-<毫秒>`，另起新库 | 丢数据 |
| `clipboard-history.json` | 版本 3；不用数据库时的正本，也是旧数据来源 | 同上；落 | **当空**，下次保存盖掉 | 丢数据 |
| `clipboard-images/<哈希>.png`、`<哈希>-thumb.png`、`clipboard-text/<id>.txt` | 图片、缩略图、长文本正文 | 同上；启动时清掉没人引用的旧图 | 那一条显示不出图 | 丢数据 |
| `clipboard-links.json` | `{ version: 2, settings: { notice, matching, blockedSites, onlySites }, links: [{ id, url, title, addedAt, sortKey }], tombstones }` ≤1000 | 内核；落 | **当空**，读不出（被占用）也当空，下次改动盖掉，没有备份 | 丢数据 |
| `screenshots/`、`screenshots/kept/` | 截图历史，`kept` 里是钉住和待办用着的 | 内核；按天数清理，`kept` 不清 | 少一张 | 丢数据 |
| `screenshot-pins/pins.json` | `{ version: 1, pins: [{ file, x, y, width, height, margin, density, opacity }] }` | 主程序；贴图变化时 | 当空 | 能，贴着的图没了 |
| `timer-standby.json` | `[{ id, durationMs, dueAt, outcome }]`；插件宿主不在时由内核响铃 | 内核；空了就删 | 当空 | 能 |
| `pomodoro.json` | `{ run: { endsAt, minutes } \| null, finished: [] }` | 内核；页面打开时把完成的记进当天后删 | 当空 | 丢没记进去的几轮 |
| `fonts/<id>.<ext>`＋`<id>.json`、`sound-packs/<id>/pack.json`、`pets/` | 导入的字体（≤32 MB）、音效包、宠物 | 用户导入时 | 那一个不可用 | 丢数据 |
| `desktop-widget-media.json`、`.key`、`-cache/` | `{ grants: { "<id>": { id, mode, rootPath, label, ownerPlugin? } } }`：组件能读哪些图片或文件夹 | 用户选文件时 | 当空 | 能，要重新选 |

### 4.2 用户配的连接和选择

| 文件 | 结构 | 坏了 | 能不能删 |
|---|---|---|---|
| `calendar-sources.json` | `[{ "id": "c1", "kind": "ics", "name": "示例", "url": "https://example.com/a.ics", "host": "example.com", "username": "" }]`；`kind` 还有 `caldav`、`microsoftGraph`；≤8；落 | 报错不覆盖（`calendar.sourcesUnreadable`） | 丢订阅 |
| `agent-remote-hosts.json` | `{ hosts: ["dev1"], custom?: [{ name, user?, host, port? }] }` ≤8 / ≤16；落 | 报错不覆盖（`4f4ad4c51`）；空文件＝空列表；允许 BOM | 丢列表 |
| `ssh-tunnels.json`、`ssh/<主机>.conf` | `{ hosts: [{ host, enabled, remotePort }] }` ≤32；落 | 同上 | 丢列表 |
| `mcp-servers.json` | `{ version: 1, servers: [{ id, name, enabled, transport: "stdio", command, args, env: [{ name, value?, secret }] }], grants: { "<插件>": ["<服务器>"] } }` ≤64；密钥不在文件里；落 | **当空**，版本号不是 1 也当空 | 丢列表 |
| `network-proxy.json` | `{ mode: "system", scheme: "http", host: "", port: 0, username: "", bypass: "" }`；`mode` 还有 `manual`、`direct` | 用默认（跟系统） | 能 |
| `github-mirrors.json` | `{ enabled: true, mode: "auto", fixedId: null, probed: [] }` | 用默认 | 能 |
| `agent-config-dirs.json` | `{ version: 1, overrides: { "codex": "D:\\cfg\\codex" } }` ≤256 KiB | 当空，用各家默认目录 | 能 |
| `agent-providers.json`、`agent-third-party/`、`cc-connect/` | 自定义 Agent、第三方中转、cc-connect 的程序和配置 | 没核实 | 丢配置 |
| `media-custom-players.json` | `[{ id, label }]` | 当空 | 能 |
| `quick-launch-network.json` | `{ version: 1, paths: ["\\\\nas\\a.exe"] }`：同意过打开的网络位置 | 当空，再问一次 | 能 |
| `ui-language.json`、`tray-icon.json`、`desktop-forms.json`、`settings-window.json` | `{ version: 1, locale }`、`{ visible }`、`{ island }`、设置窗口位置：给窗口还没起来时用 | 用默认 | 能 |
| `notice-pause.json` | `{ choice: "hour", until: 1766400000000 }`；`choice` 还有 `morning`、`always`；不暂停时没有这个文件 | 当没暂停，并删掉坏文件 | 能 |
| `webview-gpu.json` | `{ mode: "auto", autoEnabled, autoReason, clearCacheOnce }`；环境变量 `FUYU_GPU_MODE` 能盖过它 | 用默认 | 能 |

### 4.3 Agent、额度、审批

| 文件 | 结构 | 坏了 / 能不能删 |
|---|---|---|
| `agent-approval.json`（开发版 `agent-approval.lane-<编号>.json`） | `{ port: 47830, token }`；端口被占时换一个并写回 | 重建；删了钩子要等下次启动才对得上 |
| `local-api.json` | `{ enabled, allowWrite, allowNotify, allowActivities, port, token }`；家目录不在默认位置时，应用数据目录另有一份给命令行找 | 当空：开关都回到关，换新令牌 / 删了外部工具要重配 |
| `uninstalled-hooks.json` | `{ hooks, replyMarker }`：用户自己移除过的，启动时不许再装回去 | 当空 / 别删 |
| `agent-*`、`fuyu-agent-*`、`claude-statusline*`、`antigravity-statusline*`、`dsh-plugin/`、`editor-bridges/`、`remote-sessions/` | 钩子脚本、各家会话状态、用户原来的状态栏命令 | 脚本会重建；**状态栏原命令的记录别删**，删了移除时还不回去 |
| `agent-attention.json` | `{ seen: [[会话, 轮次]], hidden: {} }` 300 / 200 | 当空 / 能 |
| `agent-quota-state.json`、`quota-reset-subs.json`、`reset-feed-state.json` | 已提醒的额度、订阅的重置、官网消息 `{ initialized, seenIds, firedReminders, snapshot }` | 当空 / 能，可能重复提醒 |
| `agent-tide.json`、`agent-token-history.json`、`agent-prices.json` | 当天活动 96 格；用量历史 400 天；价格表每 24 小时刷新 | 重建；用量历史丢掉源文件已删的部分 |

### 4.4 插件的授权

都在家目录根上，都是版本 1。**坏了、版本不对一律当空，也就是撤回授权，再问用户**。

| 文件 | 内容 |
|---|---|
| `selection-plugin-grants.json` | `{ version: 1, grants: { "@a/b": 1766400000000 } }` 读选中文字 |
| `pointer-plugin-grants.json` | 看鼠标：`region` / `global` |
| `system-control-plugin-grants.json` | `audio`、`display`、`power`、`apps`、`computer`、`windows-read`、`windows-write`、`radio`、`input`、`capture-screen`、`drag-files`、`biometrics`、`agents-transcript`、`clipboard-read` |
| `approval-plugin-grants.json` | 代答审批：`deny-only` / `allow-and-deny` / `allow-session-and-deny` |
| `mobile-surface-grants.json` | 手机上的 `read` / `write` / `control`，带 `defaultsEpoch` |
| `mobile-new-session-grants.json`、`mobile-new-sessions.json` | 手机新建会话的授权和记录（记录版本 2，也读版本 1） |
| `desktop-widgets-plugin-grants.json` | `{ grants, denied?, ownedWidgets? }`；拒绝后 5 分钟内不再问 |
| `notification-plugin-mutes.json`、`plugin-link-approvals.json` | `{ version: 1, plugins: { "<id>": 毫秒 } }` |
| `plugin-secrets.json` | `{ "<插件 id>": ["<密钥名>"] }`，只有名字，值在系统凭据里；**别删**，卸载靠它清凭据 |

### 4.5 插件平台 `plugins-v3/`

| 文件 | 结构 | 坏了 |
|---|---|---|
| `plugins.yml` | 数组，每项 `id`、`name`、`source`（`market` / `manual` / `dev`）、`disabled`、`config`、`trusted`、`verified`、`official`、`disabledServices` 等；内置插件只写 `id`、`disabled`、`config`、`disabledServices`；也认 JSON 写法 | 能读的条目照用，认不出的跳过；内置开关按「文件里还读得到的 → 上次记住的 → 默认」定；留一份 `plugins.yml.broken-<时间>`；坏着时不往里写，设置页提示 |
| `builtin-switches.json` | `{ version: 1, plugins: { "clipboard": { "enabled": true, "config": {} } } }`：上次的开关 | 当没有 |
| `safe-mode.json` | `{ failures, updatedAt }`：连着起不来 2 次停第三方、3 次再收紧、4 次最小；稳 60 秒清零 | 当 0 |
| `keybindings.json`、`window-rules.json`、`access.json`、`plugin-versions.json`、`bisect.json` | 用户改的插件快捷键、窗口规则、访问设置、版本记录、二分排查进度 | 前三个当空（`window-rules.json` 不是先写临时文件，直接写）；后两个没核实 |
| `builtin-migration.json`、`v2-migrated.json`、`v2-plugins-migration.json` | 迁移做到哪；删了会重跑迁移 | 没核实 |
| `packages/<作用域>/<名字>/` | 装好的插件 | 从市场重装 |
| `data/<插件 id>/` | `config.json`、`storage.json` 和插件自己的文件；卸载插件默认留着 | 归各插件 |
| `data/updater/` | 市场索引和签名的缓存、`market-state.json`（撤销名单、序号）、`market-sources.json`（用户加的市场） | 缓存重下；**`market-state.json` 别删**，会忘掉撤销和锁定的作者 |
| `data/actions/actions/*.fuyu-action.json`、`state.json`、`schedules.json` | 动作、确认和停用状态、定时 | `state.json`、`schedules.json` 备份恢复；读不出时一个动作都不加载（`2e7c9b9a7`） |
| `data/timer/timers.json` | `{ version: 1, timers: [] }` 计时器，≤12 | 备份恢复；读不出时不写，之后再合并 |
| `data/@fuyu/mobile-bridge/devices.json` | 配对的手机 | 删了要重新配对 |

旧第 2 版的 `plugins/`、`plugins.json`、`plugins-data/`、`dev-plugins.json` 只读，用来迁移，不改也不删。

### 4.6 台账、日志和缓存

| 文件 | 说明 | 能不能删 |
|---|---|---|
| `shell-integration.json` | `{ version, trees, values: [{ key, name }], extensions }`：往注册表写过什么，关掉功能和卸载照它清；空了就删 | **别删** |
| `native-osd-state.json` | `{ active, records }`：系统音量浮层被藏时的恢复记录 | **别删** |
| `home-migration.json`、`rename-migration.json`、`dev-copy.json` | 搬家、改名、开发版复制做到哪 | 别删 |
| `crash.log`、`frontend-errors.log`、`island-frames.log`、`webview-crashes.log`、`plugin-host-errors.log`、`island-zorder.log`、`island-visibility.log`、`window-open-trace.log`、`clipboard-open-trace.log`、`agent-focus.log` | 有上限的日志，超了删旧的一半；用户名和路径脱敏 | 能 |
| `lyrics-cache/`（≤2000）、`theme-market-copy.json`、`tray-mark.bin`、`models/`、`runtime/`、`updates/staged/`（单个 ≤300 MB）、`wechat-gate/` | 缓存、下载的模型和 Node、待装的更新包 | 能，会重下 |
| `startup-trace.json`、`startup-trace.enabled`、`island-lab.json`、`dev-priority.json` | 开发和排查用 | 能 |

## 5 应用数据目录和别处

| 位置 | 内容 | 坏了 |
|---|---|---|
| 应用数据目录 `home.json` | 家目录指针 | 忽略，用默认位置 |
| `sync-device.json` | `{ "deviceId": "0a1b2c3d4e5f6071", "createdAt": … }` | 改名 `sync-device.damaged-<毫秒>.json`，换新设备 id |
| `sync-config.json` | `{ version: 1, backend: "folder", folder, webdav?: { url, username }, categories, optionalGroups }` | 用默认：同步关 |
| `sync-state/`、`sync-encrypted.json`、`sync-lan-peers.json`、`sync-lan/`、`sync-lan-cache/` | 上次合并的底稿、哪些位置加密过、配对的电脑 | 底稿没了按第一次合并；`sync-encrypted.json` **别删**，它防止往加密过的位置传明文 |
| WebView 数据：Windows `%LOCALAPPDATA%\com.tixxin.fuyu\EBWebView`，Mac `~/Library/WebKit/com.tixxin.fuyu` | localStorage、缓存 | 回默认；设置从 settings.json 拿回来 |
| 临时目录 | 早期崩溃日志、录屏临时文件 | 能删 |
| Mac 小组件共享目录 | 卡片、图片、请求和一把签名用的密钥 | 重建 |

换家目录不搬应用数据目录：同步身份和配置跟着电脑走，不跟着文件夹走。

## 6 备份和回退

一句话：每次更新前自动存一份，能在设置里的「升级前的备份」恢复，或在版本记录里退回旧版本。在家目录 `backups/pre-update-<旧版本>-<时间>/`。

```json
{ "version": 1, "fromVersion": "0.4.1", "toVersion": "0.4.2", "createdAt": "2026-12-22T08:00:00Z",
  "localStorage": { "path": "local-storage.json", "size": 1200, "sha256": "…" },
  "files": [{ "path": "files/todos.json", "size": 300, "sha256": "…" }], "skipped": [] }
```

- 留 3 份。单文件 ≤32 MB，总 ≤256 MB，localStorage 快照 ≤64 MB。超的、坏的记进 `skipped`，不让整份失败。
- 目录类带上 `plugins-data`、`plugins`、`sound-packs`、`pets`、`fonts`。`toVersion` 是 `"sync"` 的是第一次同步合并前存的。
- 恢复分两步：现在把文件备齐到 `backups/.tmp-restore/ready` 并落盘，**下次启动**才换上去。空间不够当场说要多少，不动现有数据。
- 恢复中断电：下次启动接着做，最多试 3 次。
- 退回旧版本：旧版本真的启动了才换数据；安装没成就把设置和数据放回来。最低能退到 0.3.11。
- 进度和结果靠同目录的记号文件：`restore-pending.json`、`restore-progress.json`、`restored.json`、`rollback-*.json`。**旧版本只读其中的 `id`**，这个字段不能改名。
- 只含设置的备份恢复时只换设置键，别的键不动；不含任何设置的备份不清掉现有设置。

## 7 同步

一句话：几台电脑之间合并待办、片段、书签、设置、预设，走网盘文件夹、WebDAV 或局域网，默认关。入口：设置里的同步。

| 文件（远端 `fuyu-sync/` 下） | 结构 |
|---|---|
| `meta.json` | `{ schemaVersion: 1, app: "fuyu", createdAt, encryption? }`，不认识的字段保留 |
| `devices/<设备>/device.json` | `{ deviceId, name, platform, appVersion, lastSyncAt, olderUntil? }` |
| `devices/<设备>/<类别>.json` | `{ schemaVersion, category, deviceId, writtenAt, entries: { "<键>": { value, updatedAt } }, tombstones: { "<键>": "<时间戳>" } }` |

- 每台电脑只写自己的目录，读别人的。类别：`todos`、`snippets`、`links`、`settings`、`presets`、`clipFavorites`、`pluginSecrets`（这是配置里的写法；文件名用短横线，例如 `plugin-secrets.json`）。
- `updatedAt` 是混合时钟：15 位毫秒＋6 位计数＋设备 id，直接按字符串比大小。删除记号留 90 天。别人的时间最多把本机时钟往前带 24 小时。
- **删除必须有删除记号**：本机少了一条、又没有记号，不算删除，会从别的电脑补回来。
- 断网、文件夹没挂载：这一轮失败并在设置页显示，本机照常用，下一轮再来。
- 可以加密（整体一把数据密钥，存系统凭据；恢复密钥能导出成 `.txt`）。插件密钥只在加密时同步。
- 局域网：发现名 `_fuyu._tcp`，TLS 名 `fuyu.local`，按证书指纹认配对的电脑。

## 8 更新

| 项 | 现在的规则 |
|---|---|
| 地址（正式版） | `https://fuyu.tix.xin/api/update/stable/latest.json`；GitHub `TixXin/fuyu` 的 `releases/latest/download/latest.json` 和它的镜像 |
| 地址（测试版） | `/api/update/beta/latest.json`、`releases/download/beta-channel/latest.json`，后面再跟正式版地址兜底 |
| 指定版本 | `releases/download/v<版本>/latest.json` |
| 怎么选 | 官网和 GitHub 同时查，取新的；只有官网给出更新的版本才提前结束（多等 GitHub 3 秒）；说「已是最新」必须等两边都答完或到 20 秒 |
| 验签 | minisign，公钥编在程序里；升级时签名的可信注释必须带 `version:<版本>` 且和清单一致，下载前就查；只接受比现在新的版本，退旧版只走「回退」 |
| Windows 安装 | 静默带进度（passive），保住开机自启 |

清单（`scripts/release/make-latest-json.mjs` 生成）：

```json
{ "version": "0.4.2", "notes": "…", "pub_date": "2026-12-22T08:00:00Z",
  "platforms": {
    "windows-x86_64": { "signature": "…", "url": "https://github.com/TixXin/fuyu/releases/download/v0.4.2/…_x64-setup.exe" },
    "windows-x86_64-nsis": {}, "windows-x86_64-msi": {}, "darwin-aarch64": {}, "darwin-aarch64-app": {} } }
```

已经发出去的版本都在读它：平台名、字段名、地址、安装包文件名结尾 `_<版本>_x64-setup.exe` 和 `_aarch64.app.tar.gz` 不能变。

## 9 注册表、开机自启、文件关联

| 位置（都在 HKCU，除非安装时选了所有用户） | 内容 | 谁写 |
|---|---|---|
| `…\CurrentVersion\Run` 的 `Fuyu` | `"<exe>" --autostart`，≤260 字符，超了报 `startup.pathTooLong` 不写 | 应用；安装器在升级和重装时保住 |
| `…\Explorer\StartupApproved\Run` | 只读；首字节是奇数＝用户在任务管理器里关了，开关旁写明原因 | 系统 |
| `Software\Classes\fuyu` | `fuyu://` 协议 | 安装器；应用启动时补 |
| `.fuyu`、`.fuyuaction`、`.json` 的打开方式（`Fuyu.ActionFile`） | 双击装插件、导入动作；`.json` 只加进「打开方式」，不抢默认 | 安装器 |
| `Software\Classes\Fuyu.File.Open`、`*\shell\Fuyu`、`.<扩展名>\OpenWithProgids` | 系统右键「浮屿」和打开方式，`fuyu-shell-integration` 开了才写；命令 `"<exe>" --shell-open "%1"`，右键的多带 `--context-menu`；扩展名 ≤128 个，可执行类扩展名不许 | 应用；台账 `shell-integration.json` |

- 旧值 `FocuSD Island` 换成新的后删掉。
- exe 搬了地方：启动后在后台把 Run 值改对；自启拉起的、商店版、开发版不改。
- 商店版走系统的启动任务，不写 Run。Mac 用登录项，需要用户批准时打开系统设置。开发版不许开自启。

## 10 凭据

服务名都以 `com.tixxin.fuyu.` 开头；开发版是 `com.tixxin.fuyu.lane-<编号>.`，互不相见。Windows 凭据管理器里的目标名是 `<用户名>.<服务名>`。

| 服务 | 用户名 | 是什么 |
|---|---|---|
| `translation` | 服务 id（`openai`、`deepseek` 等）、`custom`、`custom-address`、`custom-key-origins` | AI / 翻译密钥；最后一个是密钥允许发往的地址 |
| `plugin.<插件 id>` | 密钥名 | 插件密钥，每个插件 ≤32 条，每条 ≤8192 字 |
| `mcp` | `<服务器>/env/<名>`、`<服务器>/header/<名>` | MCP 服务器的密钥 |
| `sync` | `webdav-password`、`encryption-data-key`、`lan-identity` | 同步 |
| `calendar` / `qq-mail` | 来源 id / 邮箱地址 | 日历、邮箱密码 |
| `network-proxy` / `bark` / `apple-music` | `proxy` / `device-key` / `media-user-token` | 代理、推送、Apple Music |
| `plan-usage` / `relay-balance` | `glm`、`kimi` / 按中转商的 id，太长时另有 `<id>:chunk-<序号>` | 额度、中转余额查询 |

- 密钥不写进任何文件、日志、备份、导出、配置包；界面只显示有没有，不回显。
- 凭据读不出和没有是两回事：读不出要报错，不能当成没设。

## 11 启动、单实例、深链、命令行

启动顺序不能换：崩溃日志 → OCR 子进程 → 卸载清理 → 改名迁移 → 家目录和锁 → 配置包命令（做完即退）→ 单实例 → 恢复备份 → 补回旧版本丢的设置 → 内核。**恢复备份必须在任何人读数据之前。**

第二次启动：把参数交给已开着的那个，自己退出。依次认：系统右键的文件、配置包、`.fuyu`、动作链接或文件、装插件链接、插件链接；都不是就把托盘里藏着的岛叫出来。开发版和正式版各认各的。

| 深链 | 规则 |
|---|---|
| `fuyu://market/install/@作用域/名字` | 打开设置里那个插件的安装确认；`@` 可省；≤512 字 |
| `fuyu://action/install/作用域/名字` | 装市场里的动作 |
| `fuyu://action/import?d=<base64url(gzip(JSON))>` | 导入动作；链接 ≤8 KB，解开 ≤64 KB，`d` 只能有一个 |
| `fuyu://widget/action?card=…&action=…&req=…&token=…&toggle=…` | 只在 Mac：桌面小组件上的按钮；`token` 是共享目录里那把 32 位十六进制密钥，不对就不理；`toggle` 可省 |
| `fuyu://plugin/作用域/名字/路径?查询` | 交给插件；第一次先问用户，同意后记住；≤2048 字 |

带空白或控制字符的一律拒绝。**装插件、导入动作、第一次叫插件的链接，都要用户点确认，不直接执行。** 旧的 `focusd://` 不认。

| 命令行 | 说明 |
|---|---|
| `fuyu.exe --autostart` | 开机拉起，首次检查更新推后 |
| `--shell-open [--context-menu] <文件…>` | 一次 ≤200 个；资源管理器一个文件起一个进程，要并成一批 |
| `--uninstall-cleanup [--delete-data]` | 卸载器用 |
| `--software-rendering`、`--disable-gpu` | 这次用软件渲染 |
| `fuyu profile export <文件> [--force]`、`fuyu profile apply <文件或 https 地址>`、`fuyu plugins install <@作用域/名字>` | 退出码 0–4 |
| `bin\fuyu mcp`、`health`、`activity start/update/end/wait/list`、`--version` | 单独的小程序，给 AI 工具和脚本用 |

`bin\fuyu` 找 `local-api.json`：`--config` → `FUYU_HOME` → 自己目录或上一级的便携 `data\` → 应用数据目录 → `~/.fuyu`，取第一个存在的。它**不读指针文件**，所以家目录搬走后靠应用数据目录里那一份。

窗口名和 `?window=` 的值见 [app-system.md](../contracts/app-system.md)，事件名见 [events.md](../contracts/events.md)。页面全换掉后，仍被外面依赖的只有插件窗口那一套。

## 12 本地接口、审批、MCP、钩子

**本地接口**（设置里的「本机接口」，默认关）：只听 `127.0.0.1`，请求体 ≤64 KB，路径前缀 `/v1`。

| 方法 | 路径 |
|---|---|
| GET | `health`、`todos`（`date`、`source`、`externalId`）、`todos/days`、`todos/{id}`、`note`、`clipboard`（`limit`）、`activities`、`activities/{id}/wait`、`mcp/tools` |
| POST | `todos`、`notify`、`ask`、`clipboard/{id}`、`mcp/tools/call`、`mcp/tools/cancel` |
| PUT | `note`、`agent-status/{来源}`、`activities/{id}` |
| PATCH / DELETE | `todos/{id}`；DELETE 还有 `agent-status/{来源}`、`activities/{id}` |

- 带 `Origin` 的（浏览器网页发来的）回 403；`Host` 不是本机回 403；令牌不对回 401，比较用时固定。
- 写待办和笔记要 `allowWrite`，发通知要 `allowNotify`，发活动要 `allowActivities`，都默认关，关着回 403。读剪贴板另要在剪贴板设置里打开「允许本地接口读取历史」，也默认关。
- 路径对、方法错回 405；路径不认识回 404。

**审批端点**：默认 `127.0.0.1:47830`，令牌在 `agent-approval.json`。各家 Agent 的钩子往这里发请求，路径写在用户机器的配置里，**改了就全断**：`/claude/permission-request`、`/claude/ask-user-question`、`/claude/activity`、`/codex/permission-request`、`/dsh/permission`、`/dsh/pre-tool-use`、`/opencode/permission`、`/opencode/question`、`/mimo/permission`、`/mimo/question`、`/pi/permission`、`/cursor/permission`、`/antigravity/submitted`、`/trae/pre-tool-use`、`/traeCn/pre-tool-use`、`/droid/pre-tool-use`、`/workbuddy|qoder|zcode|codebuddy|qwen|copilot` 的 `/permission-request` 等。岛没开、没人答、超时：回「不管」，让 Agent 自己问，**不许替用户放行**。

**MCP**（`bin\fuyu mcp`，标准输入输出）：服务名 `fuyu`，协议 2025-06-18。工具名：`notify`、`list_todos`、`add_todo`、`update_todo`、`delete_todo`、`append_note`、`read_clipboard`、`change_clipboard`、`ask_user`、`activity`，加上插件提供的。

**写进别的程序配置里的东西**：各家 Agent 的配置（`~/.claude/settings.json`、`~/.codex/config.toml`、`~/.cursor/hooks.json` 等）里的钩子、状态栏、回复标记。每一段都带 Fuyu 自己的记号，移除时只删自己的。清单和格式见 [agent.md](../contracts/agent.md)，逐家行为归 Agent 那份清单。

**自定义协议**（给界面和插件取资源）：`fuyu-plugin://localhost/…` 只给登记过的插件代码，不给数据和配置；`fuyu-clip://localhost/<id>/thumb` 剪贴板图片。

## 13 插件包和市场

**安装包** `.fuyu`：zip，≤20 MB，解开 ≤100 MB，≤5000 个文件。

- 顶层必须有 `package.json`，`fuyu` 键里是清单；名字 `@作用域/名字`，第三方的作用域是 GitHub 账号，`@fuyu/*` 只给官方。
- 拒收：绝对路径、`..`、反斜杠、软链、`node_modules`、`.node`、可执行文件（看后缀也看文件头）、大小写折叠后重名的文件。
- 摘要：对每个文件的 `<sha256> <路径>\n` 按路径排序拼起来，前面加 `fuyu-package-digest/1\n`，再 sha256。签名文件自己不算。
- 签名文件 `fuyu-signature.json`：`{ format: 1, name, version, digest, signatures: [{ role: "author", keyId, signature }] }`，Ed25519，签的文本是 `fuyu-package-signature/1\n<角色>\n<名字>\n<版本>\n<摘要>`。`keyId` 是公钥 sha256 的前 16 位。

**市场清单**（仓库 `TixXin/fuyu-plugins` 根目录，`main` 分支）：

| 文件 | 结构 | 有效期 |
|---|---|---|
| `index.v3.json`＋`.sig` | `{ format: 3, serial, generatedAt, expires, revokedSerial?, plugins: [{ name, publisher, curation?, authorKeys, versions: [{ version, repository, commit, engines, platforms, url, sha256, size, publishedAt, reviewedAt, authorSignature, manifest, icon }] }], bundles?, actions? }` | 7 天 |
| `revoked.v3.json`＋`.sig` | `{ format: 3, serial, generatedAt, expires, entries: [{ id, name, version, level, reason }], actions?, withdrawn }`；`level` 是 `warn` / `disable`，`version` 可以是 `"*"` | 90 天 |

- 两份用不同的密钥签，两组公钥不能有相同的，编在程序里。`.sig` 是 `{ keyId, signature }` 或它的数组。
- 签名不对、格式不对、序号比见过的小：拒收，用本机上次那份。
- 索引缓存过了 7 天就不再用，市场列表是空的，等联网。撤销名单缓存过期后仍照它停用插件，但离线装官方插件会被拒。
- 撤销名单**只加不减**；撤下一条要写进 `withdrawn`。命中 `disable` 的写 `disabled: true`，不删插件和它的数据。
- 手动装的插件默认不运行，标「未经审核」，用户放行才跑。
- 市场不装比现有旧的版本。作者换了签名密钥：停自动更新，问用户。
- 旧第 2 版市场（仓库里的 `plugins/index.json` 等）冻结，只给旧岛读，内容不再改。

## 14 导入导出格式

| 文件 | 格式 | 规则 |
|---|---|---|
| `fuyu-settings-<时间>.json` | 同 settings.json 的 `{ app, version, exportedAt, keys }` | 存到「下载」，重名加 ` (2)`；导入 ≤2 MiB；也认 `fly-island-settings-*` 和 `"app": "fly-island"`；提示分：不是 JSON、不是备份、来自更新的版本、是空的 |
| `fuyu-theme-<时间>.json` | `{ app, kind: "theme", version: 1, name, exportedAt, appearance }` | 同上 |
| `*.fuyu-profile` | `{ format: "fuyu-profile", version: 1, exportedAt, from: { app, platform }, plugins, builtins, settings, shortcuts?, machineSpecific }`，键排好序 | ≤1 MiB，每类 ≤500 项；密钥、路径、命令不带出去，名字列在 `machineSpecific`；导入前先给用户看清单 |
| `*.fuyu-action.json` / `.fuyuaction` | 一份动作 | ≤64 KB |
| 剪贴板导出 | `{ app: "fuyu-clipboard", version: 1, exportedAt, items, snippets }`，图片内嵌 | ≤512 MB；也认 `fly-island-clipboard` |
| 书签 | `{ app: "fuyu-links", version: 1, exportedAt, links }` | 导入也认纯网址 |
| 待办 | `<日期>.md`，Markdown | 只导出；用户在文件里写的别的内容怎么处理没核实 |
| 音效包 | 文件夹或 zip，清单 `fuyu-sound-pack.json`，也认 `focusd-sound-pack.json` | |

## 15 卸载

- 默认只清：开机自启、注册表、各家 Agent 里自己的钩子（还原用户原来的状态栏）。勾了「删除数据」才删家目录、应用数据、WebView 数据和凭据。
- 家目录是默认的 `~/.fuyu` 且不是软链：整个删。是用户自己选的文件夹：只删认识的文件名，空了才删文件夹。
- 凭据只删正式版的，不碰开发版的。

## 16 Windows 和 Mac 不一样处

| 项 | Windows | Mac |
|---|---|---|
| 便携版 | 有 | 没有 |
| 文件权限 | 靠用户目录的系统权限 | 文件 0600、目录 0700，启动时补一遍；用户自选的文件夹不收紧，只收紧里面自己的文件 |
| 落盘 | 普通刷盘 | 整盘刷；不支持时退回普通刷盘 |
| 开机自启 | Run 值；商店版启动任务 | 登录项 |
| 系统右键、打开方式 | 有 | 没有右键；文件关联写在应用包里 |
| 凭据清理 | 列出全部、按前缀删 | 钥匙串没法列，按写死的名单加文件里的名字删 |
| 更新包 | nsis / msi | `.app.tar.gz`，只有 Apple 芯片 |
| 正被占用的文件 | 改名会失败，要等一等重试 | 没有这个问题 |
| 桌面小组件共享数据 | 没有 | 有，签名深链防别的程序冒充 |

## 17 必须保住的规则

每条都是修过的 bug。括号里是提交号。

**读不出不等于没有**

1. 文件读不出（占用、没权限、云盘没下完）时报错或等一等，绝不当成空的再写回去（`4f4ad4c51`、`afa455d55`、`c077faa7e`、`f7e919b01`）。
2. 坏文件先改名留下，再用备份；不许悄悄换成更旧的数据（`42ca2a38b`、`2e7c9b9a7`）。
3. 待办第一次加载失败，那段时间写进 localStorage 的旧内容，下次启动不许盖掉 `todos.json`（`0905a3c26`）。
4. 正式版和开发版轮流开，不许各拿各的旧待办反复导入（`e52809ba4`）。
5. 磁盘拔掉时，中转页里它的文件是「够不着」，不是「被删了」，条目留着（`bb6d9dee8`）。
6. `plugins.yml` 坏了，用户关掉的内置功能必须还是关的（`44d7638a2`）。
7. 用户没法重做的数据，改名替换前先落到盘上，断电不能剩半个文件（`811d51f59`）。

**几个窗口、几个来源同时改**

8. 岛和桌面卡片同时改待办：后存的发现自己旧了要先合并，不能整份盖过去（`5d24d5c51`、`3892d12ee`）。
9. 跨天或存今天时，不许用内存里的旧归档盖掉同步来的（`a7f568a06`）。
10. 少了一个项目不等于用户删了它；删除必须是明确的请求（`98847fc6e`）。
11. 待办改了要告诉插件宿主和所有在听的（`7da825307`、`057b6a3fb`）。

**备份、恢复、回退**

12. 恢复前先把所有文件备齐再动手，空间不够就整个不做（`89d3cf557`）。
13. 恢复中断电，下次接着做完；磁盘满了也不许把备好的删掉（`7262e8b7a`、`b62db7fe0`）。
14. 换上去的文件必须和备份的校验值一致（`b56c7280e`）。
15. 不含设置的备份不能把现有设置清空（`1f21e9e8d`）；只含设置的备份不能删掉别的键（`a43c3548e`）。
16. 旧版本真的启动了，才换成旧数据（`2b95f35f3`）；没装成，设置和数据都要放回来（`a11aafe8f`、`cf3a51d19`、`73fd969af`）。
17. 回退进行中，任何窗口都不许存设置（`644794804`、`aea414561`）。
18. 退到旧版本再升上来，新版本才有的选项要还在（`a18d2ec03`、`0f99438bd`、`e840c3607`）。
19. 用户选中要恢复的那份备份，不能因为只留 3 份被清掉（`63df2c803`）。
20. 恢复备份后，别的电脑上更新的改动不能被旧数据盖掉（`4453d228f`、`650ba15e1`）。

**同步**

21. 别的电脑时钟快了几天，本机后来的改动也要赢（`fb82f8ea8`、`c146ff84d`）；同一条的两个版本不许有相同的时间（`b0e7dfc62`）。
22. 恢复默认也是一次改动，要传到别的电脑（`d2ab8f3bc`、`808c66be0`），升级后不许被撤销（`ebd6a7895`）。
23. 旧版本不懂的新值，经它转一手不许丢（`612ba4243`、`e3d28d85c`）。
24. 加密过的位置，不问用户就不许传明文；换路径写法、升级、断开重连都一样（`3c8dfafc1`、`04994a571`、`9a27bf0d8`、`82531f101`、`69a44d5ba`）。一件事只问一次（`7ee72d8d2`）。

**密钥和隐私**

25. 自定义服务的密钥只发给保存时的那个地址，换地址要重新填（`2945ae40f`）。
26. 配置包和名单同步不带密钥、路径、命令；服务器地址变了而本机存着密钥，先问（`82f642e66`、`6b11204e4`、`dfbf8d90c`）。
27. Mac 上每次写文件都是只有本人可读，包括临时文件（`20af86e13`、`406e586cb`）。
28. 复制验证码、密钥时打上「别记录」的标记，不进系统和自己的剪贴板历史（`5b39979db`）。
29. 日志里的用户名、网络路径、`file://` 地址都要脱敏（`2636f117e`）。
30. 打开网络共享上的程序先问一次（`4703834c2`、`fca03c494`）。

**别人的配置**

31. 别家的配置读不出就不写，绝不整份覆盖（`3a07fb56f`）；只删自己的钩子，用户的和别的程序的原样留（`a72440589`）。
32. 几家的钩子一家一家改，不并发写（`8ffedc87e`）；检查和修复不许弄丢 Codex 的信任记录（`91ea7c24f`）。
33. 钩子在**调用时**读端口和令牌，不写死在别人的配置里（`27285434a`）；写成一整条命令（`65a98b59b`）。
34. 用 `FUYU_HOME` 开另一份时，不改全局钩子（`760ba52d2`）；家目录换了地方，钩子要跟着重装（`cd89b76ab`）。

**开机自启和安装**

35. 升级、先卸后装、静默重装，自启开着的还得开着（`f7a64c8e1`）；安装取消或失败要还原（`57b584761`、`398da62df`）。
36. 用户在任务管理器里关掉的，不许偷偷改回来，要说清楚（`e8ea7a78f`）；路径太长系统会忽略，要报错而不是显示「已开」（`467af1cdd`）。
37. AI 工具正开着 `bin\fuyu.exe` 时，更新照样能装（`daca50f4f`、`058cd062e`）。
38. 右键选多个文件，要并成一批交给插件（`0eeab6672`）。

**更新和市场**

39. 官网没跟上不许挡住 GitHub 上的新版（`2cb666e2f`）；说「已是最新」前要等 GitHub 答完，已下好的包不许丢（`134bb34bb`）。
40. 一个来源给了坏内容就换下一个，GitHub 本身不能被镜像挤掉（`dd75a9e60`、`a9ed3693a`）；失效的镜像域名不许再用（`7bcfec302`）。
41. 只接受更新的、签名绑着版本号的包（`7a50817da`）。
42. 后台检查跟着用户选的通道走（`248f05709`），回退没成要把通道还回去（`489eab711`、`36bd353c6`）；测试版清单拿不到时用正式版的（`6889a238c`）。
43. 旧的撤销名单不能让撤销过的插件复活；不许装更旧的版本（`c65a4f8a2`）。
44. 第一次出现签名的插件不自动更新过去（`8a1e67f95`）。

**插件宿主不在时**

45. 计时到点必须响，插件宿主没起来由内核顶上（`e0decd7de`）。
46. 插件自己存设置也要先写临时文件再改名，存不进要让用户知道（`b1d0c30bd`）。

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
| 哪份文档都没有 | `native-osd-state.json`、`plugin-versions.json`、`window-rules.json`、`console.json`、`editor-bridges/`、`wechat-gate/` |
| data-storage.md 写 `pomodoro.json` 在应用数据目录 | 在家目录。同一份文档里别处的「应用数据目录」也可能是搬家前的老说法 |
| data-storage.md 的更新前备份没写字体 | `fonts` 也进备份 |
| data-storage.md 没写 `newerTuckChoices` | settings.json 里有，只写在 `contracts/data-sync.md`、`contracts/island.md` |
| storage-keys.md 没写 | `fuyu-notes`、`fuyu-notes-seeded-v1`、`fuyu-collapsed-gestures`、`fuyu-crash-notice-ack-at` |
| storage-keys.md 写 settings.json 现在在 `%APPDATA%\com.tixxin.fuyu` | 在家目录，默认 `~/.fuyu` |
| `fuyu-collapsed-gestures` 是用户设置 | 不在备份键里，换电脑、导出设置都不带；其他同类设置都带 |
| 设置文件「43 个键」 | 实际多一个只在本机的 `fuyu-update-channel` |

代码里几处和同类做法不一致，重写时要先定要不要照搬：

- **书签 `clipboard-links.json` 坏了、或启动那一刻正被别的程序占着，就当成空的，下一次加书签把原来的全盖掉，没有备份。** 待办、文件中转、SSH 列表都已经改成备份恢复或报错不覆盖，它没有。开着同步时能从别的电脑补回来，没开就没了。
- `mcp-servers.json` 同样当空、同样会盖掉；同类的 SSH、日历列表是报错不覆盖。
- 用户改的插件快捷键 `keybindings.json` 也是读不出就当空。
- 家目录是用户自选的文件夹时，卸载只删认识的名字，认识的名单里缺：`mcp-servers.json`、`github-mirrors.json`、`theme-market-copy.json`、`quick-launch-network.json`、`pomodoro.json`、`dev-priority.json`、`messages-background.json`、`todo-reminder-seen.json`、`quota-reset-subs.json`、`reset-feed-state.json`、`native-osd-state.json`、`startup-trace.*`、`screenshot-pins/`、`updates/`、`desktop-widget-media*`、`mobile-*.json`，以及不以 `agent-` 开头的授权文件。
- Mac 卸载删凭据的名单缺：`network-proxy`、`relay-balance`、`sync` 的 `encryption-data-key` 和 `lan-identity`。
- 命令行找接口文件和主程序找家目录的顺序不同（命令行先应用数据目录，不读指针）。

## 没核实的

- 表里写着「没核实」的格子：`agent-providers.json` 等 Agent 配置、`plugins-v3/` 里几个迁移和版本记录坏了时的表现。
- `agent-*` 状态类小文件的坏文件处理是按读法推的，没逐个试。
- 商店版（MSIX）里注册表和应用数据的重定向会不会改变上面的路径。
- 所有「断电」「磁盘满」「云盘占位文件」的表现只看了代码和提交说明，没有在真机上试。
- 第 17 节的提交多数核了标题和说明，没有逐个对过当时的改动内容。
