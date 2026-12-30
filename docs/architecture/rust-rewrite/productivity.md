---
status: active
last_reviewed: 2026-12-23
---

# 重写验收清单：效率类功能

范围：待办、每日笔记、日历、计时、剪贴板、动作、搜索、快捷启动、文件中转、跨设备同步、备份恢复。

- 依据是 `8350aaa57` 的代码和修复提交。只写现在是什么样，不写怎么重写。
- 2026-12-23 按 `b49c50feb` 的代码核对过：设置、限额、数据和接口对了代码；「必须保住的规则」的提交号都在主线上、标题对得上，正文和现在的代码只抽查了一部分。
- 之后到 `b2ed0c930` 的修复逐笔补过。
- 「没核实」表示没在代码里找到确证。没有真机跑过，也没有跑测试。
- 「同步」指跨设备同步，「备份」指设置备份。「仅首次」指第一次并入时才带过来，之后各管各的（`firstMergeOnly`）。
- 路径缩写：`ui/` = `src/desktop/ui/`，`kernel/` = `src/desktop/tauri/crates/fuyu-kernel/src/`，`shell/` = `src/desktop/tauri/src/`，`unit/` = `tests/unit/`。

目录：[通用](#0-几项共用的规则) · [待办](#1-待办) · [每日笔记](#2-每日笔记) · [日历](#3-日历) · [计时](#4-计时) · [剪贴板](#5-剪贴板) · [动作](#6-动作) · [搜索](#7-搜索) · [快捷启动](#8-快捷启动) · [文件中转](#9-文件中转) · [跨设备同步](#10-跨设备同步) · [备份恢复](#11-备份恢复) · [和文档对不上](#12-和文档对不上的) · [没核实](#13-没核实的)

## 0. 几项共用的规则

**数据文件**

- 先写临时文件再改名换上，丢了找不回来的数据先落盘（811d51f59）。
- 每次保存另写一份 `.bak`；内容坏了改名 `.bad-<毫秒>` 留底，用备份接着走（42ca2a38b）。
- 暂时读不了（没权限、被占用）时不改名、不写回，每分钟再读一次（f7e919b01、43c1348b5）。
- 两处保存重叠时不能丢一条（2167e4dae）。

**提醒出口**（`kernel/outlet.rs`）

| 情况 | 表现 |
|---|---|
| 岛开着 | 交给岛显示卡片 |
| 岛关掉 | 发系统通知，「跳过」总有，「完成」「5 分钟后再提醒」只在这条提醒允许时才有；会议的主按钮是「立即加入」，日历出问题的是「前往设置」 |
| 全屏或暂停提醒 | 岛开着：全屏盖住或暂停时先留着（`held`）；岛关着：游戏中或暂停时不发系统通知，结束后再发 |
| 一次补发超过 3 条 | 最新两条单独发，更早的合成一条（`reminders:more`） |
| 系统不许发通知 | 岛关着就收不到，设置里出现「去允许」 |

- 同一条没处理的提醒只发一次系统通知，反复开关岛不重发（53af01b1f）。
- 内核管的提醒在岛上也要有动作按钮，定时和截止的待办提醒要有「完成」（300fd1743、ebc467ebe）。
- 岛上按钮的文字和系统通知一致（d6485060e）。
- 命令 `get_island_reminders`、`push_island_reminder`、`act_on_island_reminder`、`set_notice_pause`；事件 `island-reminders-changed`、`island-reminder-action`；文件 `notice-pause.json`。

**岛的状态**：岛关掉是窗口真正退出，后台照常跑。贴边收起的提示点画法归 `shell.md`。

## 1. 待办

**做什么**：记今天和以后的待办，带重复、截止、提醒、子任务、专注和归档。
**入口**：岛上「待办」页、全局快速添加快捷键、桌面组件（m / l）、侧边翼、日历页、搜索、动作的 `todo` 步骤、本机接口、插件。

**设置**：`fuyu-todo-prefs`（整键同步，进备份）

| 键 | 默认 | 取值 |
|---|---|---|
| showElapsed、inlineSyntax、completionSound | true | 开关 |
| sortBy | manual | manual、priority、createdDesc |
| insertPosition | bottom | top、bottom |
| dayStartHour | 0 | 0、2、3、4、5、6 |
| doneDisplay | fold | fold、inline、hide |
| markdownPriority / Project / Subtasks / Note | true | 开关 |
| markdownElapsed | false | 开关 |
| archiveRetentionDays | 0（永久） | 0、90、180、365 |
| autoCompleteFromSubtasks、expandSubtasksByDefault | false | 开关 |
| focusTimerEnabled / focusTimerMinutes | false / 25 | 5–120 |
| timedReminderEnabled | true | 开关 |
| timedApproachingMinutes、timedOverdueMinutes | 15 | 5、10、15、30、60 |
| deadlineReminderEnabled | true | 开关 |
| deadlineApproachingDays、deadlineOverdueDays | 1 | 1、2、3、7 |
| approachingAlertLevel / dueAlertLevel / overdueAlertLevel | weak / strong / weak | off、weak、strong |
| dueReminderScope | high | off、high、highMedium、all |
| wrapUpReminderEnabled / wrapUpReminderTime | false / 18:00 | 时刻 |
| defaultProject / defaultPriority | 空 / none | ≤80 字 / none、low、medium、high |
| recurrenceHolidayAware、showWeekSummary、showCarriedDays | true | 开关 |
| noteTemplate | 空 | ≤2000 字 |
| timedReminderLeadMinutes、deadlineReminder（旧） | 0、dayBefore | 只为旧数据迁移保留 |

| 别处的键 | 默认 | 取值 | 存哪、同步 |
|---|---|---|---|
| todoEnabled | true | 开关 | `fuyu-settings`，仅首次；只是镜像，真正的开关见表下 |
| carryOverIncompleteTodos | 新装 false；旧设置缺这项按 true | 开关 | `fuyu-settings`，同步 |
| enableTodoReorder | true | 开关 | 同上 |
| rotateTodos | false | 开关 | 同上 |
| todoRotationSeconds | 5 | 1–3600 | 同上 |
| showIdleTodoCount | true | 开关 | 同上 |
| todoProjects | [] | ≤50 个，名字 ≤20 字 | `fuyu-settings`，按条目同步 |
| quickAddShortcut | 空（建议 `Alt+Shift+T`） | 快捷键 | 插件设置 `plugins-v3/plugins.yml`，不同步，不进设置备份 |
| fuyu-save-directory | 家目录的 `todo` | 路径；空 = 不存 | 本机，进备份 |

`todoEnabled`、`calendarEnabled`、`shelfEnabled` 是内置功能开关的镜像。真正的开关在 `plugins-v3/plugins.yml`，`builtin-switches.json` 是恢复用的副本；同步和备份时由 `kernel/settings_file/switches.rs`、`ui/lib/settings-backup/backup.ts` 两边对上。

**看得到的行为**

| 情况 | 表现 |
|---|---|
| 收起的岛 | 有进行中的显示标题和已用时长；开了轮换就轮流显示没完成的；没有标题可显示时才显示未完成数 |
| 贴边 | 有进行中的待办时默认不自动贴边（`autoTuckHoldTodo`） |
| 空 | 「今天还很轻」；归档日没记录写「这一天没有记录」 |
| 出错 | 迁移失败、从备份恢复、坏了又没备份，各有一条说明 |
| 断网 | 不受影响 |
| 岛关掉 | 照样跨天、照样提醒（改系统通知） |
| 插件关掉 | 页、收起条、快捷键一起撤 |

- 轻语法：多于一个词才解析。认 `#项目`、`!1`–`!3`、`p1`–`p3`、`@今天 / 明天 / 后天 / 下周X / MM-DD / YYYY-MM-DD`、`@每天 / 工作日 / 每周 / 每月 / 每年 / 农历每年` 和英文写法。全剥完没正文就保留原文。`#项目` 只在开头、或后面只剩标记时才认；纯数字（`#123`）不算项目。`!` 和 `@` 也认全角。「后天」「下周X」没有英文写法。`MM-DD` 已经过了就算明年。
- 标题开头的 `HH:mm` 是提醒时刻，可带结束时间和全角冒号；待办自己有 `timeOfDay` 时以它为准。
- 跨天：到新的逻辑日把昨天归档；开了顺延就把没完成的带到今天并保留原 id；到期的以后待办并进今天；每日笔记换成模板。
- 重复：每天、工作日（看调休）、每周（可选几天）、每月（夹到月底）、每年、农历每年；间隔 1–365，剩余次数 1–999。
- 提醒：到点窗口 5 分钟，启动宽限 2 分钟，收尾提醒窗口 30 分钟。只有 strong 弹出，weak 只在岛里变色。定时和截止的提醒能点「完成」；`todo-due:`、`todo-wrap-up:` 的只能稍后或跳过。

**Windows / Mac**：数据和规则同一份。快捷键注册不同（`shell/todos/hotkey.rs`、`hotkey_macos.rs`）。

**必须保住的规则**

- 两个窗口同时移动或修改同一条，不能丢（8b8017156、3892d12ee、5d24d5c51）。
- 满了、没了、别处改了时，留住正在打的字并说明（9094a602a）。
- 编辑器没改就不写；别处改过的按字段合并（d82960abf）。
- 任何窗口保存后，其他窗口和插件宿主都要收到（ea0a1a452、7da825307）。
- 从任何入口勾完（岛、接口、待办环）都排下一次重复（ffe662e00、d1092d859）。
- 重复待办当天没勾完，重复不能断（ba5bdec4d）。
- 取消完成要收回刚排的下一次；做完或删掉要收回提醒，过期的、被替换的、晚间的也算（26b4ba261、80a346646）。
- 改重复日时，待办挪到最近的匹配日；没点「设定」的选择也算数（4d1c1ed41）。
- 专注时长只计一次，番茄钟的也算；记一次时不能丢别的（0e6b20b4c、450e0c685）。
- 凌晨的时刻、收尾提醒按「一天从几点开始」算（715d54a59、73589606c）。
- 分阶段提醒跟着看得见的设置走，游戏里不打扰（877d22c20）。
- 跨天或保存时不覆盖同步来的归档（a7f568a06）；不进 Markdown 的字段变了也更新归档（e380867ec）。
- 启动失败后，不拿旧 `localStorage` 盖掉新数据；重新导入的留底只留 3 份（0905a3c26、e52809ba4、39899816f）。
- 项目增删是明确的请求，不从两份表的差别里猜（98847fc6e）。
- 「重置所有设置」要留住用户建的项目（`todoProjects`）（3c97f11ac）。
- `localStorage` 被禁时岛仍能用（eeb40abf8）；截图关掉时 `todos/v1` 照常提供（532cfb609）。
- 行高按标题折行算；结束按钮悬停不变尺寸（a1a60e710、c3bf01f58）。
- 项目能置顶、拖动，也能在面板内直接行内改名（分组标题双击/编辑按钮、项目芯片双击，Enter 确认、Esc 取消，兼容输入法）；待办默认可拖（抓手常驻低透明，空白处与标题超过 6px 也能拖，轻点标题照常编辑），可跨项目拖（85456962d、D305.5）。
- 待办二级导航（今天/笔记/已安排/归档）与顶栏主导航用底部分隔线和下划线指示条区分，窄宽/英文下支持横向滚动并收拢进度条（D305.5）。
- 每日摘要读不到待办时重试；正在打的时间不被改掉（dac88e292、b84a48093）。
- 待办环：晚一天完成的不算逾期（16d79edd7）。

**数据和接口**

- `todos.json`（`version` 2，不认识的字段原样保留，更新版本写的拒绝打开）、`.bak`、`.bad-<毫秒>`、`todos-migration-backup*.json`、`todos.before-reimport-<毫秒>.json`；`todo-reminder-seen.json` 记当天哪些提醒已经弹过（≤200 条）。
- `<保存目录>/<日期>.md`：内容没变不重写；清理归档不删 `.md`。
- 限额：标题 500 字、备注 1000 字、子任务 50、一次专注 ≤600 分钟、`externalId` ≤128 字。
- 命令 `migrate_todos`、`get_todos_state`、`apply_todos_change`（带 `baseRevision`）、`rollover_todos_day`、`set_todo_holiday_marks`、`get_todo_shortcut_problem`、`save_todo_markdown`、`get_default_todo_save_directory`、`get_legacy_todo_save_directory`。
- 事件 `todos-changed`、`todo-quick-add-shortcut`、`todo-shortcut-status`；宿主事件 `todos.changed`、`note.changed`、`todos.focus`。
- 别的程序：`GET / POST /v1/todos`、`GET /v1/todos/days`、`GET / PATCH / DELETE /v1/todos/{id}`、`GET / PUT /v1/note`、`fuyu mcp`；写入要先开本机接口的 `allowWrite`，待办关着时回 503。插件 `todos/v1`：方法 `list`、`days`、`add`、`update`、`remove`、`note`、`setNote`，事件 `changed`。`source` + `externalId` 成对给，重复添加变成更新。归档日只读，已完成的不能移到以后。
- 提醒键 `todos:`、`todo-deadline:`、`todo-due:`、`todo-wrap-up:` 开头。

**能搬的测试**：`shell/todos/tests.rs`（74 条）、`shell/todos/worker_tests.rs`、`kernel/todos/worker_tests.rs`；`unit/todo/` 的 `todo-recurrence-rollover`、`todo-recurrence-time`、`todo-recurrence-anchor-move`、`todo-yearly-recurrence`、`todo-deadline`、`todo-staged-reminders`、`todo-reminders`、`todo-two-windows`、`todo-save-conflict`、`todo-edit-merge`、`todo-focus-credit`、`todo-lifecycle-phase3`、`todo-lifecycle-phase4`、`todo-migration`、`todo-projects`、`todo-tags`、`todo-week-summary`、`todo-subtasks-and-focus`、`todo-defaults-and-export`、`todo-date-picker`、`todo-active`（都是 `.test.mjs`）。

## 2. 每日笔记

**做什么**：每天一篇笔记，也能另建多篇、置顶、贴图。**入口**：待办页的笔记区、归档、动作的 `note` 步骤、插件、本机接口（能读能写）、`fuyu mcp` 和命令行（追加）。

**设置**：只有待办里的 `noteTemplate`（新一天的模板）。

**看得到的行为**

- 停止输入约 1.5 秒后才通知别处。
- 跨天时当天的笔记冻结进归档，今天换成模板。没有待办、笔记又空着或等于模板时不归档。
- 归档能看旧笔记和图片，只读。
- 图片支持 png、jpeg、webp、gif、bmp，单张 ≤25 MB。笔记标题 ≤120 字。
- 断网、岛关掉都不影响数据。

**Windows / Mac**：没有发现差别。

**必须保住的规则**

- 打字停下才发通知；输入法的 Enter、Esc 不结束编辑（057b6a3fb）。
- 关编辑器时保住别处改的内容（d82960abf）。
- 删图前先查 `todos.json`；已导出归档用到的图不删（cf9947ec8）。
- 添加失败时留住草稿里的图；以后待办的备注同步后不丢（467b72539）。
- 归档里能看到旧笔记和附图（95760fea3），列表不能压住笔记（9b302c9e1）。
- 两台电脑同时改同一天的笔记，两份都留，中间加一行 `——— <设备名> ———`；一份是空的、或一份已经包含另一份时不重复留（`kernel/sync/merge.rs`）。

**数据和接口**

- 存在 `todos.json` 的 `notes[]`；`dailyNote` 是当天那篇的投影，两边要一致。
- 图片写成 `![截图](<路径>)`，文件在 `screenshots/kept/`。
- 本机接口：`GET /v1/note` 读（可带 `date`）；`PUT /v1/note` 只写当天的，`note` 整篇替换、`append` 加一行，二选一，要先开 `allowWrite`。插件宿主 `note.get`、`note.set`；`note.set` 里 `note` 和 `append` 二选一。
- 桌面组件「便签」是另一份数据：`fuyu-daily-widgets` 的 `note`，≤2000 字。

**能搬的测试**：`unit/todo/todo-notes`、`todo-archive-note`、`todo-images-ocr`（`.test.mjs`）。

## 3. 日历

**做什么**：读订阅的日历，显示日程和带农历、节假日的月历，会前倒计时和提醒。
**入口**：岛上「日历」页、收起条倒计时、托盘卡片、桌面组件（下一场会议、月历）、入会快捷键。

**设置**：`fuyu-calendar-prefs`（整键同步，进备份）

| 键 | 默认 | 取值 |
|---|---|---|
| countdownScope | all | all、meetingsOnly |
| countdownFormat | titleMinutes | titleMinutes、timeTitle、compact |
| holdMinutes | 5 | 0、5、15、-1（到结束） |
| bannerEnabled / bannerMinutes | true / 1 | 0、1、3、5 |
| holidayEveReminder、pauseMediaOnJoin | true | 开关 |
| agendaRange | twoDays | twoDays、sevenDays、week |
| hideDeclined、ignoreFreeInCountdown、mergeDuplicateEvents | true | 开关 |
| foldAllDay、showWeekNumbers | false | 开关 |
| showInternationalFestivals、includeTimedTodos | true | 开关 |
| weekStartsOn | auto | auto、monday、sunday |
| customMeetingDomain | 空 | ≤200 字 |
| hiddenCalendars、noCountdownCalendars | [] | ≤100 项，每项 ≤120 字 |
| calendarColors | {} | 每个日历一个颜色，≤100 项 |

`fuyu-settings`：`calendarEnabled`（true，仅首次）、`calendarRemindMinutes`（10；0、5、10、15、30、60，同步；0 时没有倒计时，入会快捷键也找不到会议）、`calendarShowTitle`（true，同步）。插件设置 `joinShortcut` 默认空，建议 `Alt+Shift+J`，存在 `plugins-v3/plugins.yml`，不同步，不进设置备份。`calendarEnabled` 是镜像，见待办一节。

**看得到的行为**

| 情况 | 表现 |
|---|---|
| 收起的岛 | 会前 N 分钟起显示倒计时，有链接带「加入」；开始后按 `holdMinutes` 保留 |
| 展开 | 议程加月历；进行中的高亮，结束的变淡 |
| 会前横幅 | 从会前 `bannerMinutes` 分钟到开始后 5 分钟（会先结束的到结束）之间弹；每场在浮屿一次运行里只弹一次，重启后不记得；关了「显示会议标题」只写「会议」 |
| 前一晚 | 20 点后，明天是调休上班或假期第一天时提醒一次 |
| 没加日历 | 「还没有日历」，不联网；仍能看月历和带时刻的待办 |
| 断网或读不到 | 继续用上次读到的日程和提醒，同时写原因；整次失败写「这次没读到日历」 |
| 第一轮没读完 | 「正在同步…」 |
| 岛关掉 | 会前和前一晚提醒改系统通知 |

- 每 15 分钟读一次，点刷新时马上读；打开日历页用现有的结果，不强制重读。读上个月 1 日到下下个月 1 日；`calendars.icloud.com` 的节假日订阅读今年和明年两整年。
- 一个日历连着失败 3 次、又过了 30 分钟，才提醒日历出问题。

**Windows / Mac**：凭据存凭据管理器 / 钥匙串，条目名相同（`com.tixxin.fuyu.calendar`）。入会快捷键的注册方式不同。Mac 读钥匙串会弹授权。

**必须保住的规则**

- 读失败保留上次的会议；睡醒按系统时间马上重读（25167efd2）。
- 认全部 Windows 时区名；一条坏事件不影响别的（22abd40f4）。
- 重复的截止时间落在夏令时空洞也能结束；全天日程只比日期；缺结尾的最后一条要留（9de5d99a3）。
- 微软令牌按系统时间续；遇到 401 重试一次（09ebaad6c）。
- 同步失败要说原因，不能显示成「没有日历」；慢的 CalDAV 不能拖到超时（957a43576）。
- 每个日历的密钥每次启动只读一次，Mac 不反复弹窗（599e17a8c）。
- 出错详情里不带订阅链接（8373c3fe7）。
- 服务器拒绝按时间查时，改为先列条目再分批读（36e6fc06c）；钉钉从 `/.well-known/caldav` 找（ee1cb47c2）。

**数据和接口**

- `calendar-sources.json`（≤8 个，不存密钥；读不出时不覆盖原文件）、`calendar-background.json`（`eveReminded`：上次前一晚提醒的日期；`healthDismissed`：已经提醒过的日历故障）。日程和「哪些会议提醒过」只在内存里，后者满 256 条就清空。
- 来源种类 `ics`、`caldav`、`microsoftGraph`。
- 限额：ICS 16 MB、重复展开 500 次、CalDAV 每账号 20 个日历、1000 条、每批 100 条、一次回答 ≤8 MB；微软日历 20 个、1000 条、10 页；调用最多等 40 秒，卡 10 分钟作废重来。
- 命令 `get_calendar_events`、`list_calendar_sources`、`add_calendar_source`、`remove_calendar_source`、`get_calendar_shortcut_problem`、`graph_calendar_configured`、`start_graph_calendar_auth`、`cancel_graph_calendar_auth`；事件 `calendar-events-updated`、`calendar-shortcut-status`；插件 `calendar/v1`。
- 提醒键前缀 `calendar-meeting:`、`calendar.health.`。

**能搬的测试**：`kernel/calendar/` 的 `ics/tests.rs`、`caldav_tests.rs`、`graph_tests.rs`、`alerts_tests.rs`、`evaluate_tests.rs`、`tests.rs`；`unit/calendar/` 除 `calendar-host` 外全部；`unit/timer/meeting-beats`、`meeting-line`。

## 4. 计时

**做什么**：倒计时、秒表、番茄钟、休息提醒。
**入口**：岛上「计时器」页、快捷键、收起条小块、桌面组件（计时器、秒表、番茄钟）、侧边翼、插件。

**设置**

| 键 | 默认 | 取值 | 存哪、同步 |
|---|---|---|---|
| sound | true | 开关 | 计时插件设置，在 `plugins-v3/plugins.yml`；不同步，不进设置备份，进配置包和升级前的备份 |
| shortcut | `Ctrl+Alt+K` | 快捷键，可关 | 同上 |
| layout | split | split、dial、grid、hub | 同上 |
| `fuyu-timer-recents` | [] | ≤4 项，每项 1–1440 分钟 | 本机，不备份 |
| `fuyu-break-reminders` 的 enabled | false | 开关 | 本机，进备份 |
| 同上 items | 久坐 60 分、护眼 20 分 | ≤8 项；名字 ≤40 字；1–480 分钟 | 同上 |
| 番茄时长 | 25 | 25、45、15、60 分钟 | `fuyu-daily-widgets`，番茄钟进度不同步（同一键里的其他数据备份并同步） |

**看得到的行为**

| 情况 | 表现 |
|---|---|
| 收起的岛 | 显示最近到点的倒计时；没有就显示在走的秒表；点它打开计时器页 |
| 到点 | 岛上提示并响一声，有「再加 5 分钟」「知道了」 |
| 空 | 「输入时长开始倒计时，或开一个秒表」 |
| 宿主没连上 | 「插件还没准备好，稍后再试」；已有的倒计时由内核兜底响 |
| 断网 | 不受影响 |
| 岛关掉 | 到点改系统通知；计时继续 |
| 插件关掉 | 页、小块、休息提醒、快捷键都撤；倒计时不响 |

- 时长写法：`10`（分钟）、`2.5`、`10m`、`1h30m`、`90s`、`1:30`、`1:00:00`、`10 分钟`、`1小时30分`。最短 1 秒，最长 24 小时，最多 12 个。
- 锁屏或离开 5 分钟以上时，休息提醒停止计时，已经数到的留着，回来接着数；不会清零。电脑睡眠或一次隔了很久，最多算 1 分钟。
- 全屏时等退出再提醒。「5 分钟后再提醒」过 5 分钟再来；跳过就重新数；没处理的一直算到点。
- 番茄钟结束超过 10 分钟才发现的，不提醒也不响。

**Windows / Mac**：快捷键注册不同；空闲和锁屏读法不同。

**必须保住的规则**

- 插件宿主不在时，倒计时也要响（e0decd7de）。
- 宿主晚回答不丢闹钟，只响一次，出不出声由内核定（3d3670a04）。
- 改系统时间后照样准点；睡眠时间算进去；坏文件留底（c91b9783d、c269f631e）。
- 删掉的计时不能回来；保存失败要重试（7e06f8122）。
- 岛、桌面卡片、侧边翼看到同一批计时（bf79ae22b）。
- 关掉休息提醒时清掉进度（2574b1d03）。
- 关掉计时插件，正在走的番茄钟照样结束（4c89872c9）。
- Windows 关机或注销被用户取消后，插件宿主要重新起来；停着的那段时间倒计时由内核响（8234ecddd）。

**数据和接口**

- `plugins-v3/data/timer/timers.json`；数据目录根下的 `timer-standby.json`（兜底的结果，插件取走存好才删）、`pomodoro.json`。旧键 `fuyu-timers` 只搬一次，搬过记在 `fuyu-timers-migrated-v1`。
- 命令 `get_break_progress`、`reset_break_progress`、`report_pomodoro`、`get_finished_pomodoros`、`forget_finished_pomodoros`、`get_timer_shortcut_problem`。
- 事件 `pomodoro-finished`、`timer-shortcut`、`timer-shortcut-status`；宿主 `timers.ringing`、`timers.standby`、`timers.acted`；插件 `timers/v1`、`reminders/v1`。
- 兜底先等 20 秒；宿主已起来而计时插件没报到时等 3 秒。

**能搬的测试**：`kernel/timer/` 的 `standby_tests.rs`、`breaks_tests.rs`、`service_tests.rs`；`kernel/reminders_tests.rs`、`outlet_tests.rs`；`unit/timer/` 的 `timer`、`break-reminders`、`daily-countdown`、`daily-countdown-lunar`、`daily-widgets-format`（`.test.mjs`）。

## 5. 剪贴板

**做什么**：记下复制过的文字、图片、文件，再贴回去；带常用短语和链接书签。
**入口**：快捷键打开独立窗口、岛上「剪贴板」页、桌面组件、托盘卡片、搜索、本机接口、插件。

**设置**：存在 `clipboard-history.db`（或 json）里，不进设置备份，不同步

| 键 | 默认 | 取值 |
|---|---|---|
| enabled、captureImages、captureFiles、captureHtml、ocr | true | 开关 |
| maxItems | 30 | 5–500 |
| shortcut / shortcutEnabled | Win `Ctrl+Shift+W`，Mac `⌘⇧V` / true | 快捷键 |
| openIn / popupPosition / popupLayout | window / cursor / standard | window、island / cursor、center / standard、wide |
| autoPaste、terminalImagePath、skipSensitive、recordRemote | true | 开关 |
| retentionDays | 0（不限） | 0–365；界面给 0、1、7、30、90 |
| secrets | mask | mask、skip、keep |
| secretExpiryMinutes | 0 | 0、10、60、1440、10080 |
| maxTextKb | 1024 | 256、1024、4096、0（不限） |
| excludedApps / aiPrompts | [] | 应用列表 ≤50 个 / ≤20 条，标题 24 字、内容 2000 字 |
| winV、hideFromCapture、linkPreview、flattenTerminalCommands、localApiRead | false | 开关；winV 在 Mac 无效 |
| popupPinned、popupPinX / Y | false、无 | Win 存物理像素，Mac 存点 |
| copyCardSeconds | 3 | 0、3、5、8、15、30 |
| pinFavorites、forgetCleared | true | 开关 |
| previewSize | standard | standard、medium、full、custom（配 `previewWidth`、`previewHeight`，最小 320×240，最大 16384） |
| prewarmWindow | Windows 开，Mac 关 | 开关 |
| storage | sqlite | sqlite、json |

**看得到的行为**

| 情况 | 表现 |
|---|---|
| 收起的岛 | 复制后闪一张小卡，`copyCardSeconds` 为 0 不显示 |
| 空 / 搜不到 / 没收藏 | 「还没有剪贴记录」「没有匹配的剪贴记录」「还没有收藏剪贴记录」 |
| 源文件没了 | 标「源文件已不在」；原样粘贴报错，按路径复制照常 |
| 粘不进去 | 只复制，并说明原因和要按的键 |
| 密钥类内容 | 打码，只留前 4 个字；从图片认出的也打码，但不提前过期 |
| 断网 | 只影响链接预览和 AI 改写 |
| 岛关掉 | 照常记录，独立窗口照常用；岛上页没有 |
| 功能关掉 | 岛上不留小卡、页面和快捷键 |

- 收藏不会被挤掉，也不按 `retentionDays`、`secretExpiryMinutes` 过期。
- `forgetCleared`：别的程序（如密码管理器）清空系统剪贴板时，2 分钟内刚记下的最后一条自动从历史里删掉；收藏的不删；清空要持续 0.5 秒才算。
- 固定键不能用 E、I、N、U。

**Windows / Mac**

| | Windows | Mac |
|---|---|---|
| 接管 Win+V | 有 | 没有 |
| 粘贴 | 模拟 Ctrl+V；目标是管理员窗口时只复制 | 要「辅助功能」授权，没有就只复制 |
| 改名中、开始菜单开着 | 弹窗不抢焦点 | 弹窗本来就不激活应用 |
| 读剪贴板 | 系统通知变化 | 每 400 毫秒看一次计数；15.4 起可能要授权 |
| 顺序粘贴 | 数 Ctrl+V | 按 V 的物理键位数，换过键盘布局时不前进 |

**必须保住的规则**

- 历史数据库暂时打不开（磁盘满、只读、被占用）不算坏：库留在原处，这一次用 JSON 跑，下次并回去；真坏了才改名重建（c7c2a4ebf）。并回时不能丢收藏、备注、标签和旧条目（3c9bdd52e）。
- 书签读不出时，加、删、同步都报错不写，不能存成空的；坏了先改名留底（01bc6f2d4）。
- Mac 上剪贴板窗口还没建好时按快捷键，要到后台线程去建，不能在主线程等另一个正在建它的线程（a01a97186）。
- 收藏不算进条数上限（fa8937b26）；插件和手机不能删收藏（0edca8b61）。
- 队列里复制不了的跳过，接着贴下一条（d3491ab38）。
- 导入时 id 撞了就给新 id（1a0dcd94b）。
- 图片文件缺了，再复制时重写（8957a7e04）；刚删又复制，文件不能丢（11322708b）。
- 启动只清启动前留下的无主图片（c1b0a133d）。
- 删除马上存盘，能撤销；链接预览不访问内网（ddc336a8a），代理给假地址时仍能用（2890488ee）。
- 复制图片文件，里面有密钥也打码（406fe4d0e）。
- 复制验证码不进系统历史，也不进自己的历史（5b39979db）。
- 插件搜剪贴板要守用户给的授权（fea50a068）。
- 本机接口改剪贴板时，没有地方可问（AI Agent 功能关着）就马上回 503，不干等 2 分钟（f6ad56965）。
- 开了 `hideFromCapture`，共享屏幕时桌面组件只显示种类和时间，不显示内容（9e16b1188）。
- Windows 上打开窗口不能打断文件改名和开始菜单，点完要正确恢复（9f31b526a、ba4c413a9、4a0be29d1、b42d36612、1e3d38aba、ca3ae3516、7da151bd3、ca0c7f039、aa48846eb）。
- 第一次打开就按目标屏幕的缩放算大小（bfceec4e6）。
- 空格预览不抢焦点，编辑时不消失（171b5c6a7、8a0abf8b4）；复制的图片文件显示图而不是路径（3decffa37、6cef4399f）。
- Mac 同一时间只有一个线程碰剪贴板（68bb4e1fb）。
- Mac 要贴回原来的应用；没贴成说明缺哪个授权（9db4c2ad9、53a9af3da、200410cd6、b02022c98、50ce572ad）。
- 没授权时顺序粘贴停在第一条；固定的窗口记住位置（f6da516a5）。
- Mac 窗口第一次点击就生效，截图时不关（991dcc615）。
- 焦点不在列表里键盘也能用（64eceef5a）；整九行，悬停不滚动（bb2e31225）；能录 Ctrl+Space（17f82f113）。
- 行菜单不出面板（ed050fd3e）；确认删除不被按下鼠标清掉（053073c6a）。
- 预览、图标、草稿的缓存有上限（c9c9f370a）；给插件解码图片最多同时 2 张（aa9113625）。
- 关掉后岛上不留东西（120bddf95）；旧名字的导出文件还能导入（39c69f290）。

**数据和接口**

- `clipboard-history.db`、`clipboard-history.json`（迁库后的备份，7 天且启动 3 次后删）、`clipboard-images/`、`clipboard-text/`、`clipboard-links.json`（version 2）；真坏了的库改名 `.db.broken-<毫秒>`，坏书签改名 `.json.bad-<毫秒>`。
- 短语 ≤100 条、标题 40 字、内容 20000 字；备注 80 字；图片 PNG ≤10 MB。
- 导出 `fuyu-clipboard-<日期>.json`，`app` 为 `fuyu-clipboard`，也认 `fly-island-clipboard`；导入 ≤512 MB。
- 命令、事件的完整清单在 [clipboard-media.md](../contracts/clipboard-media.md)。窗口 `clipboard`、`clipboard-preview`；`fuyu-clip://` 只认 id。
- `GET /v1/clipboard` 要先开 `localApiRead`，否则 403；`POST /v1/clipboard/{id}`（copy、pin、unpin、delete）每次在岛上问，最多等 120 秒。
- 插件 `clipboard/v1`、`clipboard.actions/v1`：一次最多 50 条，每条文字 4000 字。

**能搬的测试**：`kernel/clipboard_history/` 的 `history/core_tests.rs`、`privacy_tests.rs`、`links_tests.rs`、`store/sqlite_tests.rs`、`persist_reopen_tests.rs`、`edit_image_tests.rs`，以及 `secrets.rs`、`transfer.rs`、`settings.rs`、`pins.rs`、`links_order.rs` 的内联测试；`unit/clipboard/` 里 `clipboard-*` 除 `clipboard-host`、`clipboard-write` 外全部。

## 6. 动作

**做什么**：把几步固定类型的操作串成一个动作，点一下、按快捷键或定时运行。
**入口**：设置「动作」页、岛上动作页、侧边翼按钮、面板组件、划词条、剪贴板动作面板、搜索、`fuyu://action/import` 链接、`.fuyuaction` 文件、市场。

**设置和限额**

| 项 | 值 | 存哪、同步 |
|---|---|---|
| 动作本身 | 每个 ≤64 KB、≤20 步、≤4 个参数 | 动作文件；镜像 `fuyu-actions` 按条目同步，进备份 |
| 镜像记录 `fuyu-actions-local` | — | 本机 |
| 放在岛上的（`fuyu-actions-island`） | 侧边翼 ≤4，组件 ≤12 | 不在同步名单和备份里 |
| 定时 | ≤100 个；一次、间隔 1–10080 分钟、每天、cron | `schedules.json`，本机 |
| 定时的 enabled / catchUpMissed / notifyOnFailure | 默认 true / false / true | 同上 |
| 确认、参数、开关 | — | `state.json`，本机 |
| 密钥 | 每个动作单独给 | 系统凭据，不同步 |

**步骤和风险**

| 风险 | 步骤 |
|---|---|
| 无 | transform、show、copy、branch（≤3 层） |
| 低 | paste、openUrl、todo、note |
| 中 | http、ai、command、service、intent |
| 高 | run；以及 service 用到密钥、账号、输入、电脑控制、系统控制、审批、截屏、拖放、MCP 时 |

- 中、高风险第一次要确认；用到的域名、插件、服务或内容变了再问；高风险没选「总是允许」每次都问；插件发起的高风险动作，选了「总是允许」也每次都问。
- 整个动作限 60 秒、最多执行 100 步。`http` 默认 10 秒、最长 30 秒、返回 ≤1 MB；`run` 默认 15 秒、最长 60 秒、输出 ≤1 MB。
- `run` 的工作目录不存在、是个文件，或者打不开（没权限、连不上的共享盘）时，说「工作目录不存在，或者打不开」并写出是哪个，不说成程序没找到（`no-folder`，C350）。
- 传给程序的环境变量去掉名字含 TOKEN、KEY、SECRET、PASSWORD 的。

**看得到的行为**

- 缺参数、缺密钥、要确认时，岛展开到动作页问，问完接着运行。结果和出错显示成卡片。
- 输入是文件、图片或 JSON 时，确认框写出路径、网址或内容；问完岛上带不了原来的输入，不重跑，说明要回到原来的地方重新运行（C350）。
- 断网时 `http`、`ai` 步骤失败，卡片写原因。
- 试运行按动作自己的第几步标进度；分支里的步骤都算在那个分支上，其中一步失败，分支就标失败（C350）。
- 动作正在跑时被删掉、关掉或被市场撤回：正在执行的那一步做完，后面的不再跑，卡片写「已停用，后面的步骤没有运行」；从剪贴板窗口或选中文字启动的也在岛上出这张卡，动作已经删了就用原来的名字，不显示编号；停在最后一步时算跑完（C350）。
- 只有岛窗口会显示确认和结果。岛关掉时要确认的动作不运行，也没有任何提示；定时的记成 `blocked`，写在上次运行里。
- 岛开着时，定时动作缺确认、参数或密钥，显示一张失败卡（`notifyOnFailure` 关了就不显示）。
- 定时到点晚 60 秒以内仍算准时。单次定时运行后自己关掉（`offBy: "run"`）。
- 单次定时错过了又不补跑的，也自己关掉（`offBy: "missed"`），列表写「已错过，没有运行」；因为电脑时钟超前而错过的，时钟改回来以后自动重新打开；用户打开一个时间已经过了的单次定时，直接打开编辑窗口让他改时间（C350）。

**Windows / Mac**：打开网址用的系统程序不同；`run` 的输出在 Windows 先认 UTF-8，不是再按系统代码页读；动作可用 `platforms` 限定系统。

**必须保住的规则**

- 确认绑定实际要跑的步骤；插件不能替用户确认（fd1f35927、00f78891c）。
- 插件的动作要往窗口里打字，先问（00f78891c）。
- 插件只能改、删自己的动作（08b462e81）。
- 插件借搜索、剪贴板动作、划词条运行动作，也按插件发起算，不能当成用户点的（8f3b755d9）。
- 状态文件坏了留底并恢复；读不了时不运行（2e7c9b9a7）。
- 开关、撤回和保存、删除、同步排同一条队，同时发生时不能换回旧内容（C350）。
- 文件被删、被改后仍能继续存（d1b3a7569）；坏的动作文件按真名处理，不分大小写（600bb67dc、3f7124ca7）。
- 保存期间接着打的字不丢（b6873278e）；提示词框不消失，试运行能打数字（5ef48bc94）。
- 用户关掉的定时就一直关着，记住是谁关的（0180949f8、e7d71a390）。
- 动作关着期间错过的不补，电脑关机或睡着时错过的按「补跑」设置来；单次定时改了时间要重新打开（277cf98d4）；定时存失败要恢复原样（7d3483946）。
- cron 遇到夏令时不卡住、不漏（268d1470c）。
- 没写时区的日期按本地时间（ed56ee431）。
- 程序输出不是 UTF-8 才按系统代码页；尾巴断字、夹一个坏字节仍算 UTF-8（69c480135、014f850bf、cb630fa13）。
- 电脑忙时，不能把匹配得上的动作当成不匹配（0abb720aa、a9423d02e）。
- 删掉的动作不占侧边翼的位置（bf8b9c8c9）。
- 结果卡的「复制」真的写进剪贴板（03d825e7b）。
- 划词条的数字键按住只执行一次（6fac592b3）。

**数据和接口**

- 动作插件的数据目录：`actions/*.fuyu-action.json`、`state.json`、`schedules.json`（后两个带 `.bak`、`.bad-`）。
- 命令 `take_pending_action_import`、`save_action_file`；事件 `action-import-requested`；分享链接 ≤8 KB，放不下就只能导出文件。
- 插件 `actions/v1`；格式版本 1 和 2。

**能搬的测试**：`unit/actions/` 的 `actions-v2`、`actions-steps`、`actions-confirm`、`actions-cron-dst`、`actions-schedule`、`actions-schedule-resume`、`actions-share`、`actions-official-samples`、`actions-mirror`、`actions-origin`、`actions-editor`、`actions-island`、`action-market-model`（`.test.mjs`；其中 `confirm`、`schedule`、`steps` 会建临时目录或起宿主）。

## 7. 搜索

**做什么**：一个框里搜应用、文件、待办、剪贴板、命令、动作、设置和市场。
**入口**：快捷键（Windows `Ctrl+Alt+Space`，Mac `⌃⌥⌘Space`），再按一次收起；岛上「搜索」页。

**设置**：都只在本机，不同步、不备份

| 键 | 默认 | 上限 |
|---|---|---|
| `fuyu-search-usage` | 空 | 300 项 |
| `fuyu-search-pins` | 空 | 9 项；`Alt+1–9` / `⌘1–9` 打开 |
| `fuyu-search-fallbacks` | 网页搜索、问 AI、市场 | 20 项 |
| 快捷键 | 见上 | 插件快捷键表 `keybindings.json` |

**看得到的行为**

| 情况 | 表现 |
|---|---|
| 还没回答 | 「正在搜索」，不能先说没找到 |
| 没结果 | 「没有找到「…」」，下面是兜底项 |
| 执行失败 | 「没能执行：原因」 |
| 宿主没连上 | 「插件宿主还没连上，暂时搜不了」 |
| 断网 | 本机结果照常；市场和网页受影响 |
| 岛关掉 | 第一次按快捷键就临时叫出岛并打开搜索 |

- 用过的排前面；支持拼音。
- 每个来源默认等 0.8 秒，最多 3 秒；目录等 1.5 秒，晚到的再补上。运行限 10 秒。
- 每个来源 ≤2000 个固定条目，一次查询 ≤20 条，输入 ≤500 字。

**Windows / Mac**：快捷键不同，其余同一份代码。

**必须保住的规则**

- 重启后固定的文件仍能打开；按 id 找，内置来源和第三方来源都收得到这个 id（C350），不被晚到的旧回答盖掉（11e4d4664、01597c0f7）。
- 加载途中变了的来源要重读，晚到的结果通知一次（3e5c87297）。
- 上面插进新结果时，选中的那条不能跳走（82e9e6723）。
- 没回答前显示「正在搜索」（f3d6aa10f）。
- 岛关着时第一次按就直接打开搜索（ab091d6ae）。
- 接管搜索来源的插件，只能知道自己有没有权限（0a0d1b0b7）。

**数据和接口**：`search/v1`（方法 `open`、`sources`、`catalog`、`query`、`run`；事件 `open`、`changed`、`results`）、`search.sources/v1`。来源来自内置功能和官方插件（计算器、文件搜索、启动台）。

**能搬的测试**：`unit/tools/` 的 `search-match`、`search-selection`、`search-command-view`、`search-fallbacks`、`search-host-reload`、`search-caller-gate`（`.test.mjs`）。

## 8. 快捷启动

**做什么**：点图标或打几个字打开应用。有两处，数据不通：

| | 面板组件「快捷启动」（内置） | 应用启动台（官方插件 `@fuyu/launcher`） |
|---|---|---|
| 内容 | 终端、文件、计算器、系统设置，加自己挑的 | 扫描到的全部应用 |
| 上限 | 16 个 | 500 个 |
| 存哪 | `fuyu-quick-launch` | 插件数据目录 `launcher.json` |
| 同步、备份 | 都没有 | 都没有 |

**启动台设置**

| 键 | 默认 | 取值 |
|---|---|---|
| emptyView / recentShown | recent / 8 | recent、all / 4、8、12、16 |
| autoCollapse、recordRecent | true | 开关 |
| showFolder、showCount | false | 开关 |
| rescanMinutes | 5 | 5、30、120、0（不自动） |
| historyLimit | 200 | 20、50、100、200 |
| excluded / extraDirs | [] | ≤200 / ≤20 |

**看得到的行为**

- 组件清空后显示「加」；右键进编辑，可拖动排序、删除、加回内置四项；图标多了自动变小。
- 打开失败在组件里写原因。断网只影响网络共享上的程序。
- 岛关掉时，桌面组件里的快捷启动照常能用。

**Windows / Mac**：Windows 扫开始菜单的 `.lnk`、`.url`，额外文件夹再认 `.exe`；Mac 只认 `.app`。最多往下找 3 层。打开应用在 Windows 用 `explorer.exe`，Mac 用 `open -a`。终端在 Windows 先试 `wt`，没有用 `cmd`；Mac 用 Terminal。

**必须保住的规则**

- 网络共享上的程序，用户第一次打开先问一次，按路径记住（4703834c2）。原来还有一条「插件不能打开网络共享上的程序」：不做，插件不设权限。
- 输入法确认用的 Enter 不启动应用（10e04988b）。
- 额外文件夹东西太多时，开始菜单的应用不能被挤掉（6fc22041b）；超过 500 个先丢额外文件夹里的。
- 文件夹路径带引号、用正斜杠都认（0dc9fa66d）。
- 不同文件夹里的同名应用都列出来（1a2c4f504）。
- 名字中间带 uninstall、help 等词的不隐藏，如 Geek Uninstaller、HelpNDoc、网站助手（d4ae5d8ba）。仍然隐藏的是卸载程序和说明文件：以 uninstall、卸载开头或结尾，以 help、帮助、website、网站、license 结尾，以「帮助」、license 或 help and / for / file 开头，或带 readme 一词（`NOISE_NAME`）。
- 岛服务不在时，「打开」命令照样注册（bc89cc3f5）；搜索框保持一行（4ffa9c0ad）。

**数据和接口**：`quick-launch-network.json`（用户同意过的网络程序）；插件命令 `open`、`rescan`；接入 `search.sources`。

**能搬的测试**：`unit/settings/quick-launch-items.test.mjs`；`kernel/system_widgets/` 的 `launch.rs`、`network_apps.rs`、`network_place.rs`、`shortcut_file.rs` 内联测试。

## 9. 文件中转

**做什么**：把文件拖到岛上暂存，换个窗口再拖出去。只记路径，不动原文件。
**入口**：往岛上拖、岛上「中转」页、收起条数量、桌面组件、插件。

**设置**：`fuyu-settings`，除注明外都同步

| 键 | 默认 | 取值 |
|---|---|---|
| shelfEnabled | true | 开关；仅首次；镜像，见待办一节 |
| shelfExpandOnDrop | true | 开关 |
| shelfAutoCleanupDays | 0（从不） | 0、1、7、30 |
| shelfRemoveMissing、shelfRemoveAfterDragOut、shelfShowCount | 新装 true；旧设置缺这几项按 false | 开关 |
| shelfMaxItems | 100 | 20–200 |
| shelfDoubleClick | open | open、reveal |
| `fuyu-file-shelf-layout`（单独的键） | list | list、grid；本机，不备份 |

**看得到的行为**

| 情况 | 表现 |
|---|---|
| 收起的岛 | 有文件时显示数量，点开中转页 |
| 贴边 | 拖到露出的那条边也能放 |
| 拖进来 | 展开当投放区；没放下就回到原来的样子 |
| 空 / 搜不到 | 「把文件拖到岛上暂存」/「没有匹配的文件」 |
| 原文件没了 | 「已失效」，不能拖出和复制 |
| U 盘、共享连不上 | 「无法访问」，条目留着，不自动清掉 |
| 列表文件读不了 | 页面说明原因，每分钟再读 |
| 功能关掉 | 入口没了，列表留着 |
| 岛关掉 | 没有投放区；桌面组件不接收拖入（只有岛窗口登记了拖放） |

- 置顶的不清理，也不算进上限。插件的 `add`、`drag` 一次最多 20 个路径；用户往岛上拖没有这个限制，只受上限约束。
- 拖出默认是复制；Windows 上按住 Shift 是移动。

**Windows / Mac**：快速查看（空格）只有 Mac 有；系统分享两边都有；拖出的实现不同，Windows 允许复制、移动、链接，Mac 用 `drag` 库的默认选项（能不能移动没核实）。Windows 打包时链接不进压缩包，会点名。

**必须保住的规则**

- 拔盘不删条目；多选拖出只移除真的拖走的；设置没到之前按上限 200 读，不能先裁掉；照片按 EXIF 转正（bb6d9dee8）。
- 列表文件坏了或读不了，不能当成空列表盖掉（afa455d55）。
- 解码前先看图片尺寸，不为超大图申请内存（c73eecd4f）。
- Mac 打包保留文件权限（aaa3041c7）。
- 打包漏掉的要点名：最多三个名字加总数；一个读不了不拖垮整包（fcfb21d69）。
- 选中的是链接就打包它指向的内容；指到文件夹外面的链接不打包并点名；读到一半断掉的文件整个去掉（285356d56）。

**数据和接口**

- `file-shelf.json`（带 `.bak`、`.bad-`）。清理设置不写进文件，由界面用 `set_file_shelf_options` 告诉后端。
- 命令：`get_file_shelf`、`add_file_shelf_paths`、`remove_file_shelf_items`、`toggle_file_shelf_pin`、`convert_file_shelf_image`（png / jpg / webp，≤50 MB）、`pack_file_shelf_zip`（≤2000 个、512 MB、32 层）、`start_file_shelf_drag`、`quick_look_file_shelf_item`、`share_file_shelf_items`、`clear_file_shelf`、`copy_file_shelf_items`、`open_file_shelf_item`、`reveal_file_shelf_item`、`get_file_shelf_thumbnail`、`start_file_shelf_paths_drag`、`set_island_file_drop_accepted`，见 `ui/features/file-shelf/api.ts`。
- 事件 `file-shelf-changed`；插件 `file-shelf/v1`（list、add、drag）。
- 每个盘最多等 300 毫秒，没响应的 30 秒内不再查。

**能搬的测试**：`kernel/file_shelf/tests.rs`（31 条）、`list_file_tests.rs`；`unit/clipboard/file-shelf.test.mjs`、`file-shelf-convert.test.mjs`。

## 10. 跨设备同步

**做什么**：在几台电脑间同步待办、短语、书签、设置和预设，不要账号。
**入口**：设置 → 通用 → 跨设备同步。

**设置**：`sync-config.json`，本机，自己不同步

| 项 | 默认 | 取值 |
|---|---|---|
| backend | off | off、folder、webdav、lan |
| 类别：todos、snippets、links、settings、presets | 开 | 开关 |
| 类别：clipFavorites、pluginSecrets | 关 | 开关；插件密钥必须先开加密 |
| 可选组 | 都关 | translationProvider、screenshotCapture、agentSoundOutput、agentPushDelivery、qqMail、collapsedItems |
| 局域网剪贴板互传 | 关 | 两台都要开 |

哪个键怎么同步，以 `kernel/sync/settings_whitelist.json` 为准（sync、local、firstMergeOnly、byId、optional）。

**看得到的行为**

| 情况 | 表现 |
|---|---|
| 平时 | 启动后先等 2 秒；改动后 5 秒推，每 5 分钟拉一次 |
| 断网、对方不在 | 本机照常用；局域网用上次取到的那份 |
| 同步文件夹没了 | 按界面语言说明 |
| 远端要删很多 | 一类里要删至少 5 条、又超过一半时停下，要用户确认 |
| 远端加密头没了 | 停下问，确认前不读不写 |
| 同步设置、配对名单读不出 | 这一轮停下并说明，约 5 分钟后再试；不改同步设置，也不存配对 |
| 同步设置、配对名单坏了 | 停下，请用户重新设置同步或重新配对；这时才把坏文件改名留底 |
| 某一类的底稿读不出 | 只有这一类这一轮不同步，别的照常 |
| 岛关掉 | 照常同步 |

- 加密口令至少 10 字；恢复密钥 `FUYU-` 开头，复制 60 秒后从剪贴板清掉。
- 局域网配对码 6 位，2 分钟有效，错 5 次作废。
- 冲突按条目比时间，后改的赢；时间相同时留字段多的那份；删除记录留 90 天。

**Windows / Mac**：Windows 第一次监听会弹防火墙提示；Mac 要「本地网络」权限，只有签名的正式包才弹。凭据放各自的系统凭据库。

**必须保住的规则**

- 恢复成默认值也要同步过去（d2ab8f3bc），升级后不能把它又改回来（ebd6a7895）。
- 上次同步之后的本机改动一定生效，不管时钟快慢（fb82f8ea8、c146ff84d）。
- 同一条的两个版本不能有同一个时间（b0e7dfc62）。
- 恢复备份后，别的电脑上更新的改动仍然赢；本机的功能开关保持本机的（4453d228f、650ba15e1）。
- 旧版本不能把「不留截图历史」改成 7 天，也不能删掉第 7 个以后的预设（612ba4243、e3d28d85c）。
- 外观预设没有个数上限，读、存、导入、同步都不能裁成 6 个（0b86b16b2）。
- 别处恢复成默认时这台没开窗口，下次开窗口不能把旧值写回去；还没存进文件的新改动要留（808c66be0）。
- `settings.json` 缺了、坏了或读不了时要报错，不能当成「这个键没有」而去删动作等数据（c077faa7e）。
- 曾经加密的位置变成明文，先问再写；升级、换写法、读失败都不能绕过（3c8dfafc1、9a27bf0d8、82531f101、1dfebc175、04994a571）。
- `meta.json` 没了只问一次（7ee72d8d2）；要说清为什么怀疑没加密（324005696）。
- 明文位置里出现加密文件，写之前就停（69a44d5ba、5de781995）。
- 继续明文同步时，留住另一个加密位置的密钥（d7e98bafb）。
- 找不到文件夹的错误用界面语言写（4b514f50c）。
- 同步停着时，也要正确显示有没有存凭据（5d9053fb6）。
- 已删除的第 2 版插件键不再同步（764fdf2b0）。
- 同步设置读不出不能当成「没开同步」：后台要接着试，用户改设置时不能拿空的文件夹、WebDAV 地址和类别盖掉原来的（aac6eb753）。
- 配对名单读不出不能当成「没配过」，不然下一次配对就把别的电脑都冲掉（0905aae6a）。
- 设置的改动时间（`settings-sync-meta.json`）读不出时，这次存设置失败、页面留着改动再试；当成空的，删掉的预设和项目会从别的电脑回来，旧值会赢过新值（4fb1e70e6）。
- 上次合并的底稿读不出不能当成第一次同步：这一类这一轮不合也不推；坏了改名留底，按恢复备份后的规则合，留本机的值（9e90359c8）。
- 插件密钥的名单坏了、或换了数据文件夹，不能让别的电脑把密钥删掉；系统凭据里还有就算还在（221c7149f）。

**数据和接口**

- 本机：`sync-config.json`、`sync-device.json`、`sync-state/`、`sync-encrypted.json`、`settings-sync-meta.json`、`sync-lan-peers.json`、`sync-lan/`、`sync-lan-cache/`。凭据 `com.tixxin.fuyu.sync`。
- 远端：`fuyu-sync/meta.json`、`fuyu-sync/devices/<设备 id>/*.json`，`schemaVersion` 1。每台只写自己的目录。
- 加密：Argon2id（64 MiB、3 次）加 XChaCha20-Poly1305。局域网：端口 47321、mDNS `_fuyu._tcp`、双向 TLS 1.3。
- 21 个命令列在 `kernel/sync/commands.rs` 的 `COMMAND_NAMES`；事件 `sync-status-changed`、`settings-sync-applied`（带 `removed`）。

**能搬的测试**：`kernel/sync/` 的 `tests.rs`、`two_devices.rs`（32 条）、`two_devices_favorites.rs`、`older_versions_tests.rs`、`older_versions_put_back_tests.rs`、`settings_meta_tests.rs`、`crypto/tests.rs`、`crypto/location_tests.rs`、`webdav/tests.rs`、`lan/tests.rs`、`categories/plugin_secrets_tests.rs`；`unit/settings/sync-settings-whitelist.test.mjs`、`sync-webdav.test.mjs`；共用用例 `tests/fixtures/plugin-config-keys.json`。

## 11. 备份恢复

三样东西，用途不同：

| | 设置备份 | 升级前的备份 | 配置包 |
|---|---|---|---|
| 入口 | 设置 → 通用，手动导出、导入 | 装更新前、第一次同步前、回退版本前自动做；设置 → 通用里恢复 | 设置、首次引导、双击文件、命令行 |
| 内容 | `BACKUP_KEYS` 的 43 个键，加内置功能开关 | 设置加数据文件，清单见表下 | 设置、插件名单、快捷键；不带本机相关的 |
| 格式 | `fuyu-settings-<日期>-<时分>.json`，version 1 | `backups/pre-update-<版本>-<时间>/`，每个文件核对 sha256 | `.fuyu-profile`，version 1，≤1 MB |
| 数量 | 用户自己管 | 留 3 份；等着恢复的和回退选中的不删 | 用户自己管 |

没有单独的设置项。

升级前的备份带这些（`kernel/system/update_backup/store.rs` 的 `FILES`、`DIRS`）：

- 页面的 `localStorage`（后台安装前和第一次同步前做的只有 `settings.json` 里的设置）、`settings-sync-meta.json`。
- 文件：`settings.json`、`todos.json`、`plugins.json`、`dev-plugins.json`、`file-shelf.json`、`clipboard-history.json`、`clipboard-history.db`、`clipboard-links.json`、`settings-window.json`、`tray-icon.json`、`desktop-forms.json`、`ssh-tunnels.json`、`agent-remote-hosts.json`、`plugins-v3/plugins.yml`。
- 目录：`plugins-data`、`plugins`、`sound-packs`、`pets`、`fonts`。
- 不带：剪贴板的图片和长文本文件、`calendar-sources.json`、`plugins-v3/data/`（倒计时、动作文件、启动台等插件数据）。

**看得到的行为**

- 导入设置备份：不是 JSON、不是浮屿的备份、版本太新、是空的，各有一句说明。
- 升级前备份失败就不装更新，另给「不备份，仍然安装」。
- 恢复要重启。磁盘不够时先说要多少空间，什么都不改。
- 恢复到一半断电，下次启动接着换；某个文件被占用就跳过，最后点名没换成的；连着 3 次没放完就放弃。
- 配置包先预览再应用；跨系统时跳过快捷键；从文件装的插件只提示自己装。
- 都不需要联网，但配置包装市场插件要联网。岛关掉时，恢复没完成的提示走系统通知。

**Windows / Mac**：备份代码同一份。命令行的位置和终端输出不同。装更新后的失败路径不同（Windows 上安装程序一起来，浮屿就退出）。

**必须保住的规则**

- 插件的路径和命令留在本机（82f642e66）；内置功能的启动路径、代理、本机授权不进配置包（6b11204e4）。
- 名字像密钥的字段一律不带，嵌套的、列表里的也算（ad2e738dd、d3615f94b）。
- 密钥只属于原来那一项和那个地址；地址变了先问（6ff54d0f1、b7e3e69bf、dfbf8d90c）。
- 别处关掉了加密或证书校验，旁边又有密钥时先问（2cb45f2e9、71d260be0）；只认真正和加密有关的词（92f8598b7）。
- 插件设置一次写完（7c735e27a）；整份被拒而里面有地址时，一个都不写（80cf62f80）。
- 写不进去的要点名（dfbf8d90c）；`%` 后面是两位十六进制才当编码（e9a359c9a）。
- 恢复升级前的备份后，同步不能拿旧内容盖掉别处的新改动（4453d228f）。
- 恢复前先把要换的文件全部备好，放不下就一个都不换（89d3cf557）；换上前再和备份比一次，对不上的不换（b56c7280e）。
- 恢复到一半断电，重启时磁盘又满，也要把已经备好的换完；文件被占用时不逐个久等（7262e8b7a）。
- 恢复或回退没成，页面的设置、更新通道、跳过的版本都要放回原样（a11aafe8f、73fd969af、489eab711）。
- 回退时，只有旧版本真的启动了才换回旧备份；当前版本又启动，就取消并告诉用户（2b95f35f3）。
- 从点了恢复到重启之间，各窗口不存设置，旧设置不能当成新改动同步出去（aea414561、644794804）。
- `settings.json` 坏了或没有设置时，备份里不放它并列为跳过；恢复没有设置的备份不清空现在的设置（1f21e9e8d）。
- 只有设置的备份只换属于设置的键，每日小组件、快捷启动等别的键不动（a43c3548e）。
- 回退时选中的备份，不能被回退前新做的那份挤掉（63df2c803）。
- 退回旧版本再升级，旧版本丢掉的设置要补回，不能又被页面的默认值清掉（a18d2ec03、3e644e758）。
- 旧应用名 `fly-island` 和旧键名的备份仍能导入（`ui/lib/settings-backup/backup.ts`）。

**数据和接口**

- `settings.json` 和 `localStorage` 互相镜像，用指纹判断哪边新：`fuyu-settings-file-synced`、`fuyu-settings-file-synced-keys`。旧版本会丢的值另存在 `settings.json` 顶层的 `newerValues`。
- `backups/` 里的 `restore-pending.json`、`restore-progress.json`、`restored.json`、`rollback-*.json`。单文件 ≤32 MB、总共 ≤256 MB。
- 命令 `update_backup_create`（可带 `keepId`）、`update_backup_list`、`update_backup_restore`、`update_backup_cancel_restore`、`update_backup_rollback_state`、`update_backup_page_not_put_back`、`update_backup_confirm_put_back`、`export_profile`、`parse_profile`、`open_profile_file`、`take_pending_profile`；事件 `profile-open-requested`。
- 命令行 `fuyu profile export`、`fuyu profile apply`，退出码 0–4。

**能搬的测试**：`kernel/system/update_backup/` 的 `tests.rs`、`restore_tests.rs`（27 条）、`rollback_tests.rs`、`put_back_reminder_tests.rs`；`kernel/profile/tests.rs`；`unit/settings/` 的 `settings-backup`、`settings-backup-home-path`、`fuyu-profile-plan`、`renamed-keys`（`.test.mjs`）。

## 12. 和文档对不上的

| 文档 | 文档写的 | 代码 |
|---|---|---|
| `contracts/data-sync.md` 第一条 | `todos.json` 是 `version: 1` | 写出的是 2（同一份文档后面的条目写了 2） |
| `contracts/data-sync.md`「待办的项目」 | `todos.add` 不接受 `project` | 接受 `project`、`note`、`deadline` 等 |
| `platforms.md` 待办一行 | macOS「未开始」 | 通用代码，另有 Mac 的快捷键实现 |
| `features/clipboard.md` | 默认居中弹出 | 默认跟着鼠标（`popupPosition: cursor`） |
| `features/clipboard.md`、`features/file-shelf.md` 的实现位置 | 规则在外壳的 `clipboard_history/`、`file_shelf/` | 规则大多已在内核，外壳剩命令和系统接口 |
| `features/sync.md` 的可选类别 | 只写剪贴板收藏 | 还有插件密钥（要先开加密） |
| `plugins/actions.md` | 不做分支 | 格式 2 有 `branch`，最多 3 层 |

## 13. 没核实的

- 设置备份、升级前的备份和配置包只读过代码，没有实际导出、恢复过。
- 桌面组件里喝水、习惯、连续打卡等小卡的规则没有逐个列。
- 「能搬的测试」按文件有没有读写磁盘、起宿主来挑，没有逐条看过断言；也没有运行过。
- Windows 和 Mac 的差别来自代码和 `platforms.md`，没有真机对照。
