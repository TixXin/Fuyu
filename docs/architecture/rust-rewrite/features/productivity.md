---
status: accepted
last_reviewed: 2026-12-23
---

# 效率类功能怎么拆

> 状态：2026-12-23 已点头。是 [PRD](../prd.md) 的细节。只读代码得出，没跑构建、测试和真机；写「折算」「估」的没有实测。
>
> 这份管计时、待办、日历、剪贴板、搜索、动作、同步这一类功能。每条要做到什么样，看行为清单 [productivity.md](../productivity.md)；全部插件的总表看 [features.md](../features.md)。
>
> 出处里的缩写：**内核** = `src/desktop/tauri/crates/fuyu-kernel/src/`，**外壳** = `src/desktop/tauri/src/`，**平台** = `src/desktop/tauri/crates/fuyu-platform/src/`，**界面** = `src/desktop/ui/features/`，**官方** = `plugins/v3/official/`。行数以 `main` 的 `1493e86c2` 为准，行号对着 `6247406dc` 核过，都是 2026-12-23；`main` 还在改，对不上就按名字搜。

## 1. 一页结论

1. 这一类现有约 12.8 万行（不算测试），拆成 19 个插件。规则和界面进插件；监听、钩子、弹窗的窗口、找文件、加密、打包留在主程序。
2. 计时一族原来 6 个，合成 4 个：计时（含闹钟、番茄钟）、健康和休息、倒数日、下班倒计时。
3. 主程序最该先做三样：**到点单**（4.1）、**一直在听的剪贴板**（4.2）、**贴回刚才那个窗口**（4.3）。7 个插件要用第一样：计时、健康、倒数日、下班、待办、日历、动作。后两样决定剪贴板历史能不能做成。
4. 待办、日历、计时、动作的规则，现在 Rust 和网页各写了一遍，或者为了「插件宿主可能不在」多写了一套。新版只写一遍，约 6400 行不用再写（2.3）。
5. 待办和剪贴板现在都是整份读、整份写、整份发给界面。原样搬进沙箱会越用越慢，要改成按条存进 `db`，只传变化。
6. 第 1 批做两个：计时（只做倒计时和秒表）和剪贴板历史（不含导入导出、粘贴队列、图片编辑、AI 改写）。设置窗口 M3 才有，在那之前，外壳在岛上画一页「插件设置」，它们各占一节，用的是同一份声明。

## 2. 怎么拆

### 2.1 19 个插件

文件夹名就是插件 id，放在 `src/fuyu/plugins/` 下，见[目录结构](../layout.md)。行数是「Rust / 宿主 JS / 界面」。

| 插件 | 从哪来 | 现有行数 | 大小 | 批 |
|---|---|---:|---|---|
| `timer` 计时 | 内置 timer，官方 alarm、pomodoro，待办的专注计时，日常组件的番茄钟和专注统计 | 1401 / 3368 / 6617 | L | 1，闹钟和番茄钟 3 |
| `clipboard` 剪贴板历史 | 内置 clipboard | 10275 / 886 / 11380 | XL | 1，导入导出 2，队列、改图、AI 改写 3 |
| `todos` 待办 | 内置 todos，官方 todo-ring、todo-digest | 6731 / 1299 / 15567 | L | 2 |
| `notes` 每日笔记 | 待办里拆出来 | 62 / 0 / 1998 | M | 2 |
| `calendar` 日历 | 内置 calendar | 4573 / 323 / 6221 | L | 2 |
| `search` 搜索 | 内置 search | 0 / 891 / 4646 | M | 2 |
| `file-shelf` 文件中转 | 内置 file-shelf | 1877 / 63 / 2297 | M | 2 |
| `snippets` 常用短语和网址收藏 | 剪贴板里拆出来 | 699 / 0 / 670 | M | 3 |
| `actions` 动作 | 内置 actions | 73 / 3860 / 6921 | L | 3 |
| `launcher` 应用启动台 | 官方 launcher，桌面组件的快捷启动 | 717 / 1019 / 1384 | M | 3 |
| `file-search` 文件搜索 | 官方 | 0 / 1514 / 1505 | M | 3 |
| `sync` 跨设备同步 | 内置 sync | 10015 / 3 / 3227 | L | 3 |
| `backup` 备份和配置包 | 设置备份、配置包的界面 | 算在[平台](platform.md)里 | M | 3 |
| `health-reminders` 健康和休息 | 官方，加计时里的休息提醒 | 190 / 1450 / 1671 | M | 4 |
| `countdown` 倒数日 | 官方，加日常组件的倒数日 | 0 / 1553 / 1588 | M | 4 |
| `off-work-countdown` 下班倒计时 | 官方 | 0 / 1224 / 932 | M | 4 |
| `bookmarks` 浏览器书签 | 官方 | 0 / 350 / 0 | S | 4 |
| `calculator` 计算器 | 官方 | 0 / 2736 / 1884 | L | 4 |
| `world-clock` 世界时钟 | 官方，加收起条时钟和日常组件的世界时钟 | 0 / 1005 / 1442 | M | 4 |

合计 Rust 36,613、宿主 JS 21,544、界面 69,950，共 128,107 行。

它们提供 16 个契约：`timers/v1`、`breaks/v1`、`countdown/v1`、`todos/v1`、`notes/v1`、`calendar/v1`、`calendar.source/v1`、`holidays/v1`、`clipboard-history/v1`、`snippets/v1`、`search/v1`、`search.source/v1`、`actions/v1`、`file-shelf/v1`、`world-clock/v1`、`sync.data/v1`。都放 `sdk/contracts/<领域>/`，插件和主程序引用同一份。

鼠标停在收起条上，先长出的那一小块叫悬停卡，是单独一个接入点，见[接入点表](../shell-framework.md#四接入点插件的界面能放到哪)。这一类里由待办、日历、计时、世界时钟各交一张（旧版也有这四个来源，时钟默认不显示，见 `src/desktop/ui/lib/settings/hoverPreviewSettings.ts:1-20`）。

划词动作条和官方 selection-ask 合成 `text-actions`，写在[截图和 AI](capture-ai.md)。日常组件剩下的 7 张卡（今天、喝水、习惯、连续打卡、便签、日出日落、今年过了多少）仍是一个插件，写在[媒体和消息](media-messages.md)。

### 2.2 为什么这样合、这样分

计时一族按「靠什么触发」分：

| 新插件 | 触发 | 收进来的 |
|---|---|---|
| 计时 | 到某个时刻响一声 | 倒计时、秒表、闹钟、番茄钟、待办的专注计时。番茄钟和专注计时底下本来就用 `timers/v1` |
| 健康和休息 | 用电脑用了多久 | 官方的久坐、喝水、护眼，计时里的休息提醒。两边的久坐和护眼重复 |
| 倒数日 | 到某一天 | 官方 countdown |
| 下班倒计时 | 班次和发薪日 | 规则全是班次、发薪、工资，和响铃无关，所以不并进计时 |

别的几处：

- **todo-ring、todo-digest 并进待办**：都只读 `todos/v1`，一个画环，一个到点发摘要。
- **每日笔记从待办拆出来**：数据、同步规则、界面都和待办不同。待办归档里照样看得到当天的笔记。
- **短语和网址从剪贴板拆出来**：它们是人自己写的，要同步，永远留；历史正好相反。最大的插件也能小一点。
- **快捷启动并进启动台**：现在是两份名单，数据不通。
- **并掉的旧 id 都留作别名**：`alarm`、`pomodoro`、`todo-ring`、`todo-digest`。

### 2.3 行数怎么数的

- 数物理行。去掉测试文件（`tests.rs`、`*_tests.rs`、`test_devices.rs`、`two_devices*.rs`）和文件里的 `#[cfg(test)]` 块。不算 `.d.ts`、`.d.mts`、多语言文案、`settings_whitelist.json`。
- 待办的 Rust 里含截图模块替待办和笔记存图的 253 行（外壳 `screenshot/kept.rs`）。
- Rust = 内核 + 外壳。宿主 JS = 各功能的 `host/` 目录，官方插件是全部 `.ts`。界面 = `.tsx`、`.css` 和内置功能其余的 `.ts`。
- 动作的宿主 JS 含 `packages/plugin-market/src/actions`（1046 行）。剪贴板的界面含弹窗 `src/desktop/ui/windows/clipboard`（1731 行）。世界时钟的界面含收起条时钟（265 行）。
- 没算进来的：共用的平台代码（键盘钩子、代收点击、模拟按键、读选中文字）；日常组件整个 2524 行（界面 2521、宿主 3），算在[媒体和消息](media-messages.md)，番茄钟那几张卡也在里面；备份的全部行数。

不用再写的约 6400 行（按整个文件算，里面有少量只和界面有关的）：

| 什么 | 行 |
|---|---:|
| 搜索自己的画法 `search/command-view/` | 2255 |
| 待办在网页里的规则，11 个文件（见 3.5） | 1736 |
| 日历在网页里的规则：`upcoming.ts`、`dedup.ts`、`holidayBreaks.ts`、`calendarPrefs.ts` | 685 |
| 三份几乎一样的热键线程：待办、日历、计时各一份 `hotkey.rs` 和 `hotkey_macos.rs` | 567 |
| 打开网络程序前的询问 | 409 |
| 动作的 `fuyu-actions` 镜像：`mirror.ts`、`storage.ts`、`host/mirror.mjs` | 364 |
| 计时的兜底：内核 `timer/standby.rs`、`timer/host/standby.mjs` | 362 |

## 3. 每个功能的依据和难点

### 3.1 计时（第 1 批）

- 倒计时最多 12 个（内核 `timer/standby.rs:13`）。插件宿主可能不在，内核又写了一套兜底：等 20 秒没人管就自己响（同文件 `:10`）。
- 闹钟每 3.2 秒响一次；每 60 秒写一次盘，记「最后还在跑的时间」，好判断有没有错过（官方 `alarm/src/host.ts:29-30`）。铃声靠岛的网页现合成（官方 `alarm/src/chime.ts:3-11`）。
- 番茄钟跑着时每秒醒一次，主要是刷新岛上的数字（官方 `pomodoro/src/host.ts:77-89`）。
- **难点**：到点必须响。做法见 4.1。岛上的数字用 `time-text`，主程序自己走，插件不用每秒醒。
- 第 1 批只做倒计时和秒表，闹钟、番茄钟第 3 批补进同一个插件，试点才够小。
- 计时页现有 4 种排法，先做「左右双栏」（默认）和「双模式大表盘」。

### 3.2 健康和休息（第 4 批）

- 现在两套。计时里的每 15 秒走一格，离开 5 分钟就停（内核 `timer/service.rs:25`、`timer/breaks.rs:17`）。官方的最长 60 秒醒一次，每分钟写一次状态（官方 `health-reminders/src/host.ts:28-29`）。
- **难点**：数的是「在用电脑的时间」。主程序的 `power` 主动报「离开了」「回来了」，插件只在回来时重新登记下一次，中间不醒。
- 两套对「离开」的算法不同：计时那套停住不清零；官方的离开够久，久坐和护眼就清零，喝水不清（官方 `health-reminders/src/model.ts:199-204`）。合并时留成一个选项，默认清零。

### 3.3 倒数日（第 4 批）

- 最多 200 项（官方 `countdown/src/model.ts:72`），每 60 秒查一次到没到日子（官方 `countdown/src/host.ts:250`）。背景图转成文字塞进同一个 JSON，一张最多 70 万字（`model.ts:74`）。
- 没有难点。图片存进图片库，数据里只留编号；到日子的提醒登记到点单，不用每分钟查。
- 除了每年重复，还能每月重复、每周挑几天重复，都只限公历；农历只有每年（1.5.0，提交 `1493e86c2`）。数据里多一个可省的字段 `repeatRule`，写着每月，或每周的哪几天；没有它就照旧看 `repeat`。每月 31 日遇到短月算最后一天，下个月再回到 31 日。搬数据要认这个字段，不然用户设的重复会丢。
- 退回旧版时带不回去，停在升级那天，原因见 3.19。
- 农历表有一模一样的三份：`src/desktop/ui/utils/lunar.ts:4`、内核 `todos/recurrence.rs:19`、官方 `countdown/src/lunar.ts:1`。新版做成 `sdk/libs` 里的一个库，待办、日历、倒数日都用它。

### 3.4 下班倒计时（第 4 批）

- 节假日自己从三个镜像取，每 6 小时看一次（官方 `off-work-countdown/src/holidays.ts:6`、`:17-19`）。日历另从订阅的标题里认「（休）（班）」（内核 `calendar/alerts.rs:319`），待办再从日历搬一份（界面 `todos/host/holidaySync.mjs`）。
- 新版只留一份 `holidays/v1`，由日历插件给，不要求用户订阅节假日日历。没装日历就按周一到周五算。

### 3.5 待办（第 2 批）

- 每改一次：写临时文件、改名、整份读回来比对、再写一份 `.bak`（内核 `todos/store.rs:44-61`），然后把整份数据发给所有窗口（内核 `todos/loaded.rs:58-63`、`todos/service.rs:676`）。归档默认永久留着，所以越用越大。
- **难点**：整份读写进了沙箱会更慢。[内核小样](../../../investigations/plugins/rust-plugin-kernel-spike.md)里，解析再写出 2000 个数要 0.89 毫秒，折算下来插件解析 JSON 每秒 10–20 MB（没直接量过，[M0 第 7 样](../../history/rust-rewrite-m0-spikes.md#快慢和内存)要量）。2 MB 的 `todos.json` 光读一遍就要 0.1–0.2 秒，写回去还没算。改成按条存、按天查，每次只动几条，就没这个问题。
- 重复、分阶段提醒、跨天、归档、导出这些规则，网页里还有一份，11 个文件 1736 行：界面 `todos/` 下的 `recurrence.ts`、`stagedReminders.ts`、`reminderScheduler.ts`、`dueReminders.ts`、`todoAlertState.ts`、`reminderSeenStore.ts`、`schedule.ts`、`deadline.ts`、`archiveSnapshot.ts`、`normalize.ts`、`markdown.ts`。新版只有插件里一份。
- 后台线程最长 60 秒醒一次（内核 `todos/worker.rs:12`），每日摘要每 30 秒看一次钟（官方 `todo-digest/src/host.ts:26`）。都改用到点单。
- 截图上的「建成待办」「放进今日笔记」由它往 `screenshot.actions/v1` 登记，和现在一样（界面 `todos/host/screenshotActions.mjs`）。待办和笔记里的图现在由截图模块代存（外壳 `screenshot/kept.rs`，253 行），这段改归待办，用 `image` 做。截图也在第 2 批，这两个按钮一起接。

### 3.6 每日笔记（第 2 批）

- 数据在 `todos.json` 的 `notes[]`，当天那篇又另存一份 `dailyNote`，两边互相抄（内核 `todos/calls.rs:460-521`）。同步时走单独的规则：两边都改了就两份都留（内核 `sync/merge.rs:95`）。
- 拆出来以后，待办的归档页和导出的 Markdown 要带当天笔记，就向 `notes/v1` 要；没装就不带。
- **难点**：边打字边存。正在编辑的内容归主程序的 `textarea`，插件停手后收一次。现在也是停约 1.5 秒才通知别处（界面 `todos/host/changes.mjs:2`）。
- 旧笔记里图片写成 `![截图](<路径>)`，搬数据时换成图片编号。

### 3.7 日历（第 2 批）

- 15 分钟读一次（内核 `calendar/snapshot.rs:13`），最多 8 个来源同时读（内核 `calendar/sources.rs:12`、`calendar/sync.rs:223`）。每次整份重下，不会问「变了没有」（内核 `calendar/fetch.rs:34`）。一份最大 16 MB（同文件 `:13`），整份拆成行再解析（内核 `calendar/ics.rs:40`）。
- **难点一，大文件。** 按 3.5 的速度，16 MB 要 0.8–1.6 秒（折算）。沙箱一条消息最多执行约 10 亿条指令，约 0.7 秒，不够。ICS 是一行一行的，所以主程序一次给 64 KB，插件边收边拆，只留要显示那几个月的日程。每块是一条单独的消息，不会撞上限，内存也小。
- **难点二，微软登录。** 要在本机开一个端口，等浏览器回来，最长 300 秒（内核 `calendar/graph_auth.rs:29`、`:311`）。改用 `http-server` 的「等一次网页登录回调」，邮箱登录也能用。
- 现在有个洞：插件加进来的日历只在 Node 里合并（界面 `calendar/host/index.mjs:113`），后台提醒在 Rust 里算，看不到它们（外壳 `calendar/background.rs:105`）。新版只有一处合并，这个洞就没了。
- 后台提醒现在直接读待办的内部数据（外壳 `calendar/background.rs:108`），改走 `todos/v1`。

### 3.8 剪贴板历史（第 1 批）

- 监听和弹窗见 4.2、4.3。外壳这部分 5359 行 Rust，约 3300 行是弹窗、监听、热键、读写和粘贴；加上键盘钩子 360 行，共约 3700 行进主程序。代收点击的鼠标钩子 1437 行先不搬，见 4.3。
- 现在整份历史放内存，存盘、发给界面时各整份复制一遍（内核 `clipboard_history/history/mod.rs:142`、`:186`），SQLite 只当落盘用。新版历史只在 `db` 里，插件要多少查多少，一次几十条；图片只拿编号。搜索支持拼音，入库时多存一列。
- 界面现在调 57 个私有命令，公开的只有 7 个方法（见[插件方案「契约」](../../plugins/v4-rust-plugins.md#契约一份代码两边用)；数 `#[tauri::command]` 也是 57）。新版界面也只走契约，换一家实现才换得动。
- 契约分两份：读写系统剪贴板是系统能力 `clipboard`；历史、收藏、搜索是插件的 `clipboard-history/v1`。
- **难点**：监听要常驻、图片原始像素最大 128 MB（外壳 `clipboard_history/bitmap.rs:6`）、弹窗按下就要出来，三样都不能放进沙箱。
- 默认给每张图识字（内核 `clipboard_history/settings.rs:193`），图里的密钥靠它打码，所以 `ocr.recognize` 第 1 批就要有。
- 第 1 批：历史、弹窗、贴回、收藏、识字和打码、岛上页。第 2 批：导入导出。第 3 批：粘贴队列、图片编辑（等 `image-annotate` 的裁剪和旋转）、AI 改写。

### 3.9 常用短语和网址收藏（第 3 批）

- 短语存在剪贴板的库里，网址单独一个 `clipboard-links.json`。在同步里本来就是两类数据（内核 `sync/categories/snippets.rs`、`links.rs`）。
- 没有难点。弹窗里的「短语」照旧在：剪贴板插件向 `snippets/v1` 要数据来画，没装就不出现这一页。
- 复制到网址时问要不要收藏，直接听系统能力 `clipboard` 的变化，不经过历史。

### 3.10 搜索（第 2 批）

- 怎么汇总见 4.5。输入停 80 毫秒就查（界面 `search/useSearchResults.ts:7`），只显示 8 条（界面 `search/match.ts:31`）。
- **难点**：边打边搜。几千条逐条比拼音，解释执行又慢 3–8 倍。入库时就算好拼音，来了新字马上取消上一次。
- 输入框平时停手 300 毫秒才把字送给插件，对搜索太慢，所以搜索框标「每个字都送」：每次改动都送，上一次没答完就取消。输入法组字时不送。

### 3.11 动作（第 3 批）

- 一个动作最多 60 秒、100 步（界面 `actions/host/runner.mjs:6-7`）。`http` 默认 10 秒、回答最多 1 MB、只许同站跳转（界面 `actions/host/http.mjs:3-4`、`:50`）。`run` 默认 15 秒、输出最多 1 MB，去掉名字带 TOKEN、KEY、SECRET、PASSWORD 的环境变量（界面 `actions/host/program.mjs:7-9`）。这些上限照搬。
- **难点一，用户写的正则。** 现在关在 `node:vm` 里，判断用的限时 50 毫秒起、最多 1 秒，文本变换用的 1 秒（界面 `actions/host/match.mjs:3-5`、`:18-21`）。Rust 常用的正则库不会卡死，但不认「向前看」「反向引用」；认 JS 写法的那种（如 `regress`）会卡死。所以放进临时实例：超了就整份扔掉，插件不受影响。
- **难点二，问人。** 缺参数、要确认时，只有岛窗口会问；岛关着时不跑，也不提示。新版走横幅，岛关着就发系统通知。
- 导入来的动作第一次运行前，要用户点一下。这不是给插件设权限，是让人看一眼别人写的步骤。
- 市场里也有动作。索引、下载、更新、撤销归主程序的 `market`，现在在界面 `updater/host/marketActions.mjs`；这个插件只管装进来和展示。

### 3.12 应用启动台（第 3 批）

- 扫开始菜单或 `.app`，最多 500 个（官方 `launcher/src/scanner.ts:8`），默认 5 分钟重扫一次（官方 `launcher/src/settingsModel.ts:28`）。没有图标，也扫不到商店应用。面板上的快捷启动有图标，最多 16 个（界面 `system-widgets/launcherItems.ts:2`）。
- **难点**：列已装应用现在 Rust 里一行都没有，要新写成 `apps`。剪贴板显示「从哪个应用复制的」也用它。图标由 `image` 给编号。插件只管名单、排除规则和排序。

### 3.13 文件搜索（第 3 批）

- 每查一次起一个 `es.exe` 或 `mdfind`（官方 `file-search/src/runLines.ts:39`），最多等 4 秒（官方 `file-search/src/host.ts:37`）。最近文件要扫桌面、下载、文档，每个最多 5000 个（官方 `file-search/src/recent.ts:9`）。
- **难点**：查找要能中途取消，边找边给。用 `fs` 的「按名字找文件」；最近文件由 `scan` 列，插件只拿前几十条。
- Windows 上没装 Everything 时用什么，还没定。

### 3.14 文件中转（第 2 批）

- 查文件还在不在，每个盘另开线程、最多等 300 毫秒，没回应的 30 秒内不再查（内核 `file_shelf/availability.rs:9-11`、`:149`）。转图最大 50 MB，打包最大 512 MB（内核 `file_shelf/convert.rs:18-20`）。这些全留主程序，插件只收结果。
- **难点**：断线的网络盘一查就卡；拖进拖出必须归窗口框架。Windows 走系统的 OLE 拖放（平台 `win32/ole.rs:95`），岛窗口要自己登记能不能接（外壳 `island/mod.rs:676`）。把文件拖出窗口，GPUI 0.3.0 在 Mac 上有，Windows 上没有，用现有的系统代码补。
- 界面树里只写「这一行能拖，带这几个路径」，是 `list`、`grid` 的属性。拖完告诉插件拖走了哪些。做成框架以后，桌面组件也能接收拖入，现在只有岛能。
- 截图卡片上的「放进文件中转」由它往 `screenshot.actions/v1` 登记，现在写死在截图里（界面 `screenshot/useScreenshotNotice.ts:107`）。

### 3.15 浏览器书签（第 4 批）

- 读 Chrome、Edge、Brave 的书签文件，按修改时间缓存，一次最多给 300 行、800 KB（官方 `bookmarks/src/host.ts:27`、`:56`，`bookmarks/src/model.ts:19-25`）。没有自己的岛上页。
- 没有难点，350 行，适合拿来检验开发包好不好用。

### 3.16 计算器（第 4 批）

- 除了汇率（两个网址，默认 6 小时取一次，官方 `calculator/src/currency.ts:7-8`、`calculator/src/model.ts:57`），全是纯计算，最适合沙箱。
- 行数多是因为面板多：单位、进制、日期、房贷、个税、称呼、大写金额。可以先做算式、单位、汇率三样，搜索框就够用了。

### 3.17 世界时钟（第 4 批）

- 时差靠浏览器自带的 `Intl`（官方 `world-clock/src/clock.ts:28`）。Rust 标准库里没有时区表，日历也要用，所以由主程序的 `timer` 按时区换算，免得每个插件各带一份。
- 最多 24 个城市（官方 `world-clock/src/model.ts:39`）。城市名单和经纬度留在插件里。
- 收起条上的本地时间也归它：12 或 24 小时、显不显示秒和日期、点了去哪。

### 3.18 跨设备同步（第 3 批）

- 怎么分见 4.4。Rust 10,015 行里，只数内核：局域网 1550、WebDAV 1128、加密 855、各类数据 1324。
- **难点**：口令变钥匙一次要 64 MiB 内存，正好顶到沙箱默认上限；一帧最大 16 MB，大内容不能从插件里过。
- 新版和旧版能同步到同一个位置：待办（含每日笔记）、短语、网址收藏按旧格式互通。动作、剪贴板收藏、设置、外观预设先不通，怎么分开见 4.4。

### 3.19 备份和配置包（第 3 批）

- 现在三样。设置备份写死 43 个键（`src/desktop/ui/lib/settings-backup/backup.ts:3`）。升级前的备份写死 14 个文件、5 个目录（内核 `system/update_backup/store.rs:41-58`），漏了插件数据和剪贴板图片。配置包最大 1 MB。
- 新版每个插件的数据都在自己目录里，主程序整个目录打包，不用清单，也就不会漏。整份快照和恢复归 `market` 块，因为插件全坏了也要能用，见[平台](platform.md)。
- 插件只管手动导出导入、配置包的预览、按时备份。旧格式的备份文件由 `migrate` 认。
- **什么时候有**：第 1 批，更新一个插件前先拷一份它的数据文件夹。第 2 批（M3），整份快照、恢复、退回旧版。第 4 批，配置包的读写，归主程序；所以这个插件第 3 批先做手动导出导入和按时备份，配置包的预览到时再补。
- **退回旧版带得回去的**：待办、每日笔记、短语、剪贴板收藏的文字、网址收藏。由 `migrate` 写成一份旧版认得的升级前备份，每天一次、每次退出一次，用户自己装回旧版也能恢复，最多差一天。旧版认不认还没试过，[M0 第 11 样](../../history/rust-rewrite-m0-spikes.md#升级)要试。
  - 旧版只认上面那 14 个文件和 5 个目录，多塞一个别的路径，整份作废（内核 `system/update_backup/store.rs:203-208`、`:323`）。其余的都停在升级那天，倒数日和收藏里的图片也是。
  - 14 个文件里有 `settings.json`，一起带上，写明「跳过刚退掉的版本」「关掉自动更新」，不然旧版一打开又自己升上来。
  - 短语和收藏在剪贴板的数据库里：拷一份升级前的数据库，只改这两样。旧版会跳过超过 32 MB 的文件（同文件 `:37`、`:280`），那就改成导出文件，请用户在旧版里手动导入。
  - 旧文件一个字不改。退回后改过东西、再升上来怎么办，见 [PRD「数据」](../prd.md#数据)。

## 4. 主程序要新做的能力

各能力的完整方法见[系统能力](../system-capabilities.md)，组件见[界面组件](../view-components.md)，窗口见[外壳](../shell-framework.md)。这里只写这一类功能提的要求。

### 4.1 到点单（`timer.at`）

插件登记「什么时候、横幅写什么、有哪些按钮、响什么、能不能稍后、晚多久就不算了」。到点由主程序弹和响，插件没在也一样。插件起来后补一条带序号的事件，只补一次。睡眠和改系统时间也由主程序算对。

- 现在 8 处各自定时醒来看表：待办、日历、动作、倒数日、闹钟、健康最长都是 60 秒，每日摘要 30 秒，休息提醒 15 秒（日历见外壳 `calendar/background.rs:42`，动作见界面 `actions/host/scheduler.mjs:9`，其余见第 3 节）。都改成到点单，平时就不醒。
- 同时到点怎么合并、全屏先留着、岛关了改系统通知、一次最多 3 条（内核 `reminders.rs:14`），归 `shell` 的横幅，不归任何插件。到点算不算打断，见[外壳「谁能占岛」](../shell-framework.md#三谁能占岛一套仲裁)。现在这部分是内核的 `reminders.rs`、`outlet.rs`、`notice_pause.rs`，去掉测试 710 行。
- 关掉一个插件，它登记的到点单一起撤。和现在一样：关掉计时，倒计时就不响。

### 4.2 一直在听的剪贴板（`clipboard`）

现在有两处会漏（出处没写目录的，都在外壳 `clipboard_history/` 下）：

- 收到变化后，读、去重、压 PNG、写盘都在同一条线程（`service.rs:116-176`，内核 `clipboard_history/history/capture.rs:70`、`:134`），通知只排得下 1 个（`workers.rs:50`、`:87`）。压一张大图时连着复制两次，前一次就没了。
- 浮屿自己写剪贴板时，靠「停记 800 毫秒」避开（`mod.rs:82`，`popup.rs:299`、`:324`）。这段时间用户真复制的也不记。

新做法：

1. 主程序一条线程只干一件事：收到变化马上读，编号，放进缓冲。压图、缩略图换别的线程。
2. 谁要听，写在插件清单里。主程序一启动就按清单听，不等插件起来；没有插件要听就不听。
3. 缓冲留最近 10 分钟，条数和大小有上限（初定 64 条、64 MB）。也存一份在本机，主程序崩了重开也接得上。插件起来时报「上次收到第几号」，从那里补。
4. 密码管理器标了「别记」的，当场带标记发，不进缓冲、不落盘、不补发。
5. 主程序替谁写的，事件里写明是谁。要不要记由历史插件定，不再停 800 毫秒。
6. 划词、恢复密钥这类「借用一下」，用「这次别记」：主程序先存下原内容，用完放回，期间的变化不发给任何人。

Mac 没有变化通知，只能每 400 毫秒看一次计数（`listener_macos.rs:9`）。400 毫秒内连着复制两次，前一次一定漏，写进已知限制。

### 4.3 剪贴板弹窗和「贴回刚才那个窗口」

出处没写目录的，都在外壳 `clipboard_history/` 下。

| 要做的事 | 归谁 | 现在在哪 |
|---|---|---|
| 接管 Win+V | `hotkey`「强制接管」。底下是低级键盘钩子：吞掉 V，补发一个空键，开始菜单就不弹。PrintScreen、录快捷键、数 Ctrl+V 共用这一条线程 | 外壳 `win32/win_key_hook.rs:30`、`:235-262`、`:316` |
| 贴回刚才的窗口 | `input.paste` 一步做完：藏弹窗、切回去、等一下（Windows 70、Mac 120、远程桌面 350 毫秒）、发粘贴键；也能逐字打（最多 2000 字）。插件交四样：内容、目标是终端时换用的内容、弹窗要不要留着、要不要回车 | `popup.rs:17`、`:332`，`popup_macos.rs:15`，`popup_place.rs:66-67` |
| 没贴成要说原因 | `input.paste` 的结果，有哪几种以[系统能力](../system-capabilities.md)为准；「没开自动贴」插件自己知道，不用问 | `popup_place.rs:119` |
| 放在鼠标旁、居中、固定；失焦就藏；置顶；防截屏 | `shell` 的弹窗底座 | `popup_place.rs`、`privacy.rs:70` |
| 开始菜单开着、正在改名时不抢焦点 | `shell`：认出这两种情况，每 120 毫秒看一眼前台。代收点击的低级鼠标钩子先不搬，试过 GPUI 的弹窗自己收不到点击再说 | `popup_passive.rs:18-21`、`:108`，平台 `win32/passive_click/mod.rs:376` |
| 旁边的预览窗 | `shell`：「跟着某个窗口走的第二个窗口」 | `preview_window.rs` |
| 列表、标签、固定键、空格预览、数字直接贴 | 插件交界面树和一张按键表，主程序照着执行，不等插件 | 界面 `clipboard/ClipboardPopup.tsx:202-255` |

- 弹窗和「刚才的窗口」归外壳，`input` 不碰外壳。外壳启动时递给它一个入口，它要藏弹窗、要切回去就叫这个入口。
- 终端和远程桌面的程序名单（`popup_place.rs:17`、`:40`）跟着 `input` 走，插件不用知道。「图片贴进终端时改贴路径」（默认开）就靠上面第二样。
- 没有一处带「剪贴板历史」字样，翻译、短语、动作都能用同一套。

### 4.4 同步：加密和合并放哪

| 部分 | 归谁 | 理由 |
|---|---|---|
| 口令变钥匙（Argon2id，64 MiB，3 次）、大块加解密 | `crypto`，钥匙只给编号 | 光这一步就要 64 MiB（内核 `sync/crypto/mod.rs:20-21`），正好顶到沙箱默认上限；就算调大，wasm 占了的内存也不还 |
| 钥匙放系统钥匙串 | `secrets` | 系统接口 |
| 监听、双向 TLS、局域网发现 | `net` | 端口 47321，最多 8 个连接，一帧 16 MB（内核 `sync/lan/server.rs:21-23`、`sync/lan/wire.rs:5`） |
| 时钟、逐条合并、删除记录 90 天、删太多就停 | 同步插件 | 纯计算（内核 `sync/clock.rs`、`sync/record.rs:5`、`sync/merge.rs:10`、`:144`） |
| 目录布局、WebDAV 限流、什么时候推和拉 | 同步插件 | 规则，不是系统接口 |
| 每类数据怎么变成条目、怎么写回 | 各数据插件，接 `sync.data/v1` | 现在同步直接拿各功能的内部对象（外壳 `sync/engine.rs:72`，7 类） |

- 交数据的插件有六个：`todos`、`notes`、`snippets`、`clipboard`、`actions`、`countdown`。交什么照旧版的类别来：待办和每日笔记、短语、网址收藏、剪贴板收藏（默认关）、动作（内核 `sync/settings_whitelist.json:451`）。旧版不同步倒数日，所以 `countdown` 只接上契约，默认不同步。
- 主程序自己也交四样：已装插件名单、插件的设置和小存储、插件密钥、外观预设。
- **和旧版共用的位置只写三类**：`todos`（待办和每日笔记合在里面）、`snippets`、`links`，格式照旧版。别的都写进新版自己的文件，名字前面加 `v4-`，旧版不认识就不会读。不分开的话，两版的官方插件 id 一样，旧电脑会拿新版写的内容盖掉自己的。
- 数据插件只回答两件事：「第几号以后变了哪些」「把这些写进去」。每条带改动时间和删除记号。谁当家就同步谁的数据。
- 文件按编号传：`net` 收成文件，`crypto` 解开成另一个文件，插件再分块读。大内容不进消息。
- 几台机器的文件合起来可能有几十 MB，合并放临时实例里跑，跑完内存就还。
- 局域网剪贴板互传由同步插件直接听 `clipboard`，和历史插件无关。现在是历史记下来以后顺手发的（外壳 `clipboard_history/service.rs:171`）。

### 4.5 搜索：怎么汇总各家的来源

- 现在 8 家：命令、市场（界面 `search/host/commandSource.mjs`、`marketSource.mjs`），待办、剪贴板、动作（界面 `todos/host/index.mjs:34`、`clipboard/host/index.mjs:210`、`actions/host/index.mjs:223`），启动台、文件搜索、计算器。
- **清单型**（命令、设置项、市场、应用、动作）：交一次，以后只交增减。搜索插件收下时就用 `text` 算好拼音和首字母，存进自己的 `db`。查的时候不用问别人，也不用叫醒他们。命令、设置项、市场的清单主程序本来就有，直接给。
- **现查型**（文件、剪贴板、待办、计算器）：每来一个字先取消上一次，再问一遍。没起来的插件由主程序叫醒。先到先画，晚到的插进来不挪动选中的那条。每家默认等 0.8 秒、最多 3 秒（界面 `search/host/spec.mjs:32-33`），照搬。
- 每家上限照搬：清单 2000 条、一次查询 20 条（同文件 `:22-23`）。
- 排序和固定放在搜索插件里，现在在网页里算（界面 `search/match.ts`）。

### 4.6 放进沙箱会出问题的地方

| 哪里 | 为什么不行 | 用什么能力 |
|---|---|---|
| 剪贴板监听、低级键盘钩子 | 要常驻、要马上回话；插件会被停、会更新 | `clipboard` 缓冲、`hotkey` 强制接管 |
| 图片，原始像素最大 128 MB | 超过 64 MB 上限 | `image` 按编号压缩、缩略图；`ocr` 识字、认二维码 |
| 贴回窗口、抓选中的文字 | 几十到几百毫秒内好几步，中间换人就贴错 | `input`、`selection` 各一步做完 |
| 到点响铃、弹提醒 | 插件可能不在 | `timer` 到点单 |
| ICS 16 MB、剪贴板导入最大 512 MB（内核 `clipboard_history/transfer.rs:10`） | 撞指令和内存上限 | `net`、`fs` 分块给；剪贴板导入放临时实例 |
| 用户写的正则 | 一条就能算到停不下来 | 临时实例，超了就扔 |
| 口令变钥匙 | 一次 64 MiB | `crypto` |
| 待办、剪贴板整份读写 | 数据越多越慢，解释执行再慢 3–8 倍 | `db` 在主程序里查，只传要的几条 |
| 每敲一个字查一遍 | 几千条逐条比拼音 | 入库时用 `text` 先算好；请求能取消 |
| 起 `es.exe`、`mdfind`，扫三个目录 | 每次起进程，量大 | `fs` 按名字找文件，`scan` 列目录，都能取消 |
| 断线的网络盘 | 一查可能卡很久 | `fs` 限时批量看在不在，分「在、没了、连不上」 |
| 打包 512 MB、转图 50 MB | 读写量大 | `archive` 打包、`image` 转格式 |
| 局域网收发 | 要一直监听，有大文件 | `net` 监听和发现，文件按编号 |

**临时实例**：同一个插件临时再开一份，只跑一件事，跑完就扔。好处有三：wasm 的内存只涨不还，扔掉才还；卡住了能单独掐；能和插件本身同时跑。剪贴板导入、同步、动作都要用，所以 `sandbox` 要做。

### 4.7 先做哪些

只列这一类功能要的，方法名以[系统能力](../system-capabilities.md)和[界面组件](../view-components.md)为准。

| 什么时候 | 哪个功能先要 | 主程序要有 |
|---|---|---|
| 第 1 批，M1 | 计时 | `timer` 的到点单、`audio` 放声音、`power` 的锁屏和睡醒、`hotkey`、`db`；岛上能打字；更新一个插件前先拷一份它的数据文件夹 |
| 第 1 批，M2 | 剪贴板历史 | `clipboard`、`input.paste`、`image`、`blob`、`apps`（前台程序、图标）、`text` 拼音、`ocr` 识字和认二维码、`crypto.hash` 去重、`fs`；弹窗底座；`list` 按范围要行、带按键表；`image-viewer` |
| 第 2 批 | 待办、笔记、日历、搜索、文件中转，剪贴板的导入导出 | `http-server` 等登录回调、`timer` 按时区换算、`dialog`、`archive` 打包、拖进拖出、临时实例；`grid`、`calendar-month`、`timeline`；`input` 组件的「每个字都送」；`sdk/libs` 里的农历；整份快照、恢复、退回旧版 |
| 第 3 批 | 动作、启动台、文件搜索、同步，剪贴板改图 | `crypto` 口令换钥匙和大块加解密、`net` 监听和发现、`apps` 的已装列表、`fs` 按名字找文件、`power` 的「离开了、回来了」（推送先用，健康和休息第 4 批用）；`image-annotate` 的裁剪和旋转 |
| 第 4 批 | 配置包 | 配置包的读写 |

## 5. 不带过去的旧行为

### 5.1 删掉的做法

| 功能 | 不带过去 | 为什么 |
|---|---|---|
| 计时 | 内核兜底那一套、闹钟每分钟写盘 | 有了到点单就没用 |
| 计时 | 「速启卡片网格」「时间中枢」两种排法 | 每套都要重写，先做另外两种，以后能加 |
| 计时 | 三个番茄钟（官方、日常组件、待办专注）只留一个 | 重复 |
| 健康和休息 | 两套各自的久坐、护眼只留一套 | 重复 |
| 待办 | `localStorage` 搬家和重新导入的留底；自己写的 `.bak` 和坏文件处理 | 前者归 `migrate`，后者归 `db` 和整份快照 |
| 待办 | 导出 Markdown 里写死的中文「[!高]」「截止」（内核 `todos/markdown.rs:45`、`:94`） | 英文界面也会写出中文，改成跟着界面语言 |
| 每日笔记 | `dailyNote` 那份影子 | 和 `notes[]` 是同一份内容 |
| 日历 | 网页里重复的 685 行 | 规则只写一遍 |
| 剪贴板 | JSON 存储选项（内核 `clipboard_history/settings.rs:100`） | 默认早已是 SQLite |
| 剪贴板 | 「先预热、3 分钟不用就销毁窗口」（外壳 `clipboard_history/background.rs:22-25`） | 那是为网页窗口占内存写的，GPUI 一个窗口平均约 4 MB（[GPUI 实测](../../../investigations/performance/gpui-spike.md)）。要不要预热，量过打开时间再定 |
| 搜索 | 自己那套画法 `command-view/` | 每个插件的页都是界面树，搜索里直接画别人的页 |
| 动作 | 只为同步写的 `fuyu-actions` 镜像 | 改走 `sync.data/v1` |
| 动作 | 防「插件借别人的手跑动作」的来路检查（界面 `actions/host/` 的 `gate.mjs`、`ownership.mjs`、`callers.mjs`，258 行） | 不设权限，没有要防的对象。导入来的动作第一次运行仍要点一下 |
| 启动台 | 插件不能打开网络共享上的程序（内核 `system_widgets/` 的 `network_apps.rs`、`network_place.rs`、`shortcut_file.rs`） | 不做，插件不设权限。用户自己第一次打开先问一次，仍留着 |
| 文件搜索 | 替用户一键装 Everything（官方 `file-search/src/winget.ts`） | 为一个工具写一套安装流程不值，建议改成说明加链接，见 [PRD「你定的」](../prd.md#你定的) |
| 文件中转 | 设置存在网页、再用命令告诉后端（外壳 `file_shelf/mod.rs:116`） | 新版设置只有一处 |
| 同步 | 给 0.4.1 以前的版本让路的内核 `sync/older_versions.rs` | 它只管设置和外观预设，这两样不和旧版互通 |
| 同步 | 455 行的设置名单 `settings_whitelist.json` | 每个设置在自己插件的清单里写「同步、只留本机、问用户」 |
| 备份 | `settings.json` 和 `localStorage` 互相抄的那套（内核 `settings_file/`，1353 行） | 新版没有 `localStorage` |

### 5.2 行为清单里要划掉或改写的

[行为清单](../productivity.md)的「必须保住的规则」里，这些和「不设权限」或新拆法冲突，验收时照这里办：

| 原来的规则 | 提交 | 怎么办 |
|---|---|---|
| 插件不能替用户确认动作 | fd1f35927、00f78891c | 划掉。「确认的就是实际要跑的步骤」留下，用在导入来的动作上 |
| 插件的动作要往窗口里打字，先问 | 00f78891c | 划掉 |
| 插件只能改、删自己的动作 | 08b462e81 | 划掉 |
| 借搜索、剪贴板、划词条跑动作，也算插件发起 | 8f3b755d9 | 划掉 |
| 网络共享上的程序第一次要问，插件不能打开 | 4703834c2 | 后半句不做，插件不设权限；用户第一次打开先问一次，留着 |
| 插件搜剪贴板要守用户给的授权 | fea50a068 | 划掉。标了私密的内容仍不自动读 |
| 接管搜索来源的插件，只知道自己有没有权限 | 0a0d1b0b7 | 划掉 |
| 关掉计时插件，正在走的番茄钟照样结束 | 4c89872c9 | 改写。那时番茄钟属于另一个插件；合并后关掉计时，番茄钟一起停 |

脚本从本机接口改剪贴板仍要在岛上问，没地方问就马上回错（f6ad56965），这条照留：它防的是外面的程序，不是插件。

## 6. 没核实的

- 行为清单说搜索能搜「设置」，代码里没找到这个来源。新版由主程序的设置清单补上。
- 解析每秒 10–20 MB，和按它算的 0.1–0.2 秒、0.8–1.6 秒，都是小样折算的，没有实测。M0 第 7 样量出真实速度以后，照它重算；日历开工前，再拿一份大 ICS 测一次。
- 弹窗在 GPUI 里多久能打开、开始菜单开着时代收点击还灵不灵，都没试过。
- 剪贴板缓冲的上限（10 分钟、64 条、64 MB）是初定的，没量过。
- 健康和休息两套规则的差别只比了「离开」和档位，没有逐条对。
- Windows 上没装 Everything 时，按名字找文件用什么。
- 时区表和农历表占多少，没有量。
- 退回旧版时写的那份备份，旧版会不会照着恢复，没试，M0 第 11 样要试。
- 没有行为清单、开工前先补的：闹钟和番茄钟、文件搜索、倒数日、下班倒计时、浏览器书签、计算器、世界时钟。
- 日常组件里倒数日、番茄钟的数据能不能从旧版搬过来：它们只在网页存储里，要等 [M0 第 9 样](../../history/rust-rewrite-m0-spikes.md#旧数据和旧环境)试完。

## 附：每个功能的接口表

写契约和建插件文件夹时照这张表开头，之后以代码为准。

| 名字 | 批 | 验收对着 | 系统能力 | 提供 | 用到 | 放在哪 | 界面组件 |
|---|---|---|---|---|---|---|---|
| 计时<br>`timer` | 1 | productivity.md「4. 计时」；闹钟和番茄钟没有行为清单，开工前先补 | `timer`、`audio`、`power`、`hotkey`、`db` | `timers/v1` | `todos/v1` | `island.page`、`trail`、`widget`、`settings`、`command`、`banner`、`dock`、`island.hover` | `stack`、`text`、`time-text`、`icon`、`list`、`button`、`input`、`form`、`progress`、`tabs`、`metric` |
| 健康和休息提醒<br>`health-reminders` | 4 | agents-and-messages.md「提醒（公共队列、休息提醒、健康提醒）」里休息提醒和健康提醒；productivity.md「0. 几项共用的规则」的提醒出口、「4. 计时」里休息提醒那几条 | `timer`、`power`、`audio`、`db` | `breaks/v1` | — | `island.page`、`trail`、`widget`、`settings`、`command`、`banner` | `progress`、`button`、`toggle`、`form`、`list`、`metric`、`time-text` |
| 倒数日和纪念日<br>`countdown` | 4 | 没有行为清单，开工前先补 | `timer`、`db`、`image` | `countdown/v1` | `sync.data/v1` | `island.page`、`trail`、`widget`、`settings`、`banner` | `list`、`form`、`calendar-month`、`image`、`metric` |
| 下班倒计时<br>`off-work-countdown` | 4 | 没有行为清单，开工前先补 | `timer`、`db` | — | `holidays/v1` | `island.page`、`trail`、`settings`、`banner` | `time-text`、`metric`、`progress`、`form` |
| 待办<br>`todos` | 2 | productivity.md「1. 待办」 | `db`、`fs`、`timer`、`hotkey`、`image` | `todos/v1` | `holidays/v1`、`timers/v1`、`notes/v1`、`search.source/v1`、`sync.data/v1`、`screenshot.actions/v1` | `island.page`、`trail`、`widget`、`settings`、`command`、`banner`、`island.hover`、`island.line` | `list`、`input`、`form`、`calendar-month`、`context-menu`、`popover`、`progress`、`time-text`、`toast` |
| 每日笔记<br>`notes` | 2 | productivity.md「2. 每日笔记」 | `db`、`image`、`blob`、`timer` | `notes/v1` | `search.source/v1`、`sync.data/v1` | `island.page`、`widget`、`settings`、`command` | `textarea`、`list`、`form`、`image`、`image-viewer` |
| 日历<br>`calendar` | 2 | productivity.md「3. 日历」 | `net`、`http-server`、`secrets`、`db`、`timer`、`hotkey`、`media-session`、`power`、`shell-integration` | `calendar/v1`、`calendar.source/v1`、`holidays/v1` | `todos/v1` | `island.page`、`trail`、`widget`、`settings`、`command`、`banner`、`tray`、`island.hover`、`island.line` | `calendar-month`、`timeline`、`list`、`form`、`button`、`popover`、`time-text` |
| 剪贴板历史<br>`clipboard` | 1 | productivity.md「5. 剪贴板」 | `clipboard`、`input`、`hotkey`、`apps`、`db`、`image`、`blob`、`ocr`、`text`、`fs`、`dialog`、`net`、`crypto` | `clipboard-history/v1` | `snippets/v1`、`text.action/v1`、`ai/v1`、`search.source/v1`、`sync.data/v1` | `island.page`、`trail`、`widget`、`settings`、`command`、`banner`、`window` | `list`、`input`、`tabs`、`image`、`image-viewer`、`image-annotate`、`context-menu`、`popover`、`textarea`、`form`、`toast` |
| 常用短语和网址收藏<br>`snippets` | 3 | productivity.md「5. 剪贴板」里短语和链接书签那几条 | `db`、`clipboard`、`input`、`net`、`fs`、`dialog`、`shell-integration` | `snippets/v1` | `search.source/v1`、`sync.data/v1` | `island.page`、`settings`、`command`、`banner` | `list`、`form`、`input`、`textarea`、`toast` |
| 搜索<br>`search` | 2 | productivity.md「7. 搜索」 | `db`、`hotkey`、`text` | `search/v1`、`search.source/v1` | — | `island.page`、`command` | `input`、`list`、`grid`、`context-menu`、`icon`、`popover` |
| 动作<br>`actions` | 3 | productivity.md「6. 动作」 | `process`、`net`、`clipboard`、`input`、`secrets`、`timer`、`hotkey`、`fs`、`dialog`、`db`、`text`、`shell-integration` | `actions/v1` | `todos/v1`、`notes/v1`、`ai/v1`、`search.source/v1`、`sync.data/v1`、`market/v1` | `island.page`、`widget`、`settings`、`command`、`banner`、`dock` | `form`、`list`、`select`、`toggle`、`code`、`context-menu`、`toast` |
| 应用启动台<br>`launcher` | 3 | productivity.md「8. 快捷启动」 | `apps`、`image`、`text`、`fs`、`db`、`hotkey` | — | `search.source/v1` | `island.page`、`widget`、`settings`、`command` | `grid`、`list`、`input`、`image`、`context-menu`、`form` |
| 文件搜索<br>`file-search` | 3 | 没有行为清单，开工前先补 | `fs`、`scan`、`shell-integration`、`db` | — | `search.source/v1` | `island.page`、`settings`、`command` | `input`、`list`、`context-menu`、`form`、`toast` |
| 文件中转<br>`file-shelf` | 2 | productivity.md「9. 文件中转」 | `fs`、`archive`、`image`、`clipboard`、`shell-integration`、`db` | `file-shelf/v1` | `screenshot.actions/v1` | `island.page`、`trail`、`widget`、`settings`、`command` | `list`、`grid`、`form`、`image`、`context-menu`、`toast` |
| 浏览器书签<br>`bookmarks` | 4 | 没有行为清单，开工前先补 | `fs`、`shell-integration` | — | `search.source/v1` | `command` | `input`、`list`、`icon` |
| 计算器<br>`calculator` | 4 | 没有行为清单，开工前先补 | `net`、`db` | — | `search.source/v1` | `island.page`、`settings`、`command` | `input`、`button`、`grid`、`tabs`、`form`、`select`、`list`、`metric` |
| 世界时钟<br>`world-clock` | 4 | capture-ai-media.md「十一、系统状态」里收起条时钟那几条；世界时钟没有行为清单，开工前先补 | `timer`、`db` | `world-clock/v1` | — | `island.page`、`trail`、`widget`、`settings`、`island.hover` | `time-text`、`list`、`input`、`form` |
| 跨设备同步<br>`sync` | 3 | productivity.md「10. 跨设备同步」；data-and-contracts.md「7 同步」和「17 必须保住的规则」第 21–24 条 | `crypto`、`net`、`fs`、`dialog`、`secrets`、`timer`、`clipboard`、`db` | `sync.data/v1` | — | `settings`、`banner` | `form`、`list`、`toggle`、`input`、`button`、`progress`、`toast` |
| 备份和配置包<br>`backup` | 3 | productivity.md「11. 备份恢复」 | `fs`、`dialog`、`timer`、`db` | — | — | `settings`、`banner` | `form`、`list`、`progress`、`button`、`toast` |
