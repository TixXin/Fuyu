# 更新记录 · Changelog

## 1.2.6

- 修复：文件一时读不出或损坏时，你的闹钟会在下次保存时丢掉；现在读不出就不写，坏了会留底，有备份就从备份恢复。
- 「载入示例」不会再盖掉刚读回来的内容。
- 闹钟没存上时，编辑框会留着你填的内容，不再直接关掉。

- Fixed: your alarms could be lost on the next save when the file couldn't be read or was damaged. An unreadable file is now left alone, and a damaged one is kept aside and restored from the backup if there is one.
- “Load sample” no longer replaces what was just read back.
- When an alarm can't be saved, the editor keeps what you entered instead of closing.

## 1.2.5

- 闹钟弹窗上的按钮现在有用了：可以直接「贪睡」或「关闭响铃」。以前只有一个写着英文 snooze 的按钮，点了没有反应，闹钟继续响。
- 几个闹钟互不影响：关掉或贪睡一个闹钟，不再取消另一个闹钟的贪睡。
- 关掉闹钟的开关时，正在响的铃声和它的贪睡一起停；只响一次的闹钟响过后在同一分钟里重新打开，不会马上又响一遍。
- 电脑只睡了一分多钟、正好盖过闹钟那一分钟时，也会提示错过的闹钟。

- The buttons on an alarm's notice now work: snooze it or dismiss it right there. It used to show a single "snooze" button that did nothing while the alarm kept ringing.
- Alarms no longer affect each other: dismissing or snoozing one keeps another one's snooze.
- Switching an alarm off also stops its ringing and its snooze, and a one-time alarm switched back on within the minute it rang no longer rings again at once.
- A sleep of just over a minute that covers the alarm's minute is now reported as a missed alarm.

## 1.2.4

- 修复在较旧版本浮屿上因打包了新版宿主导出而无法启动的问题，并按实际用到的接口与权限修正最低版本要求（>=0.3.11）。

- Fixed startup failures on older Fuyu versions caused by statically importing newer host service exports, and aligned engines.fuyu (>=0.3.11) with the interfaces and permissions actually required.

## 1.2.3

- 优化后台常驻调度：改为按最近一次响铃、贪睡或响铃结束时刻分段定时（无启用闹钟时零唤醒，平时最长每分钟对表一次），显著降低插件宿主闲置 CPU 占用，同时完整兼容修改系统时间、睡眠唤醒补响与夏令时切换。
- 保存闹钟与设置时改为先创建数据目录并经临时文件原子替换；写入失败时回滚内存变更并把错误返回给界面展示，不再静默吞掉错误。

- Replaced 1-second background polling with segmented deadline scheduling (zero wakeups when all alarms are off, waking at most once per minute to re-sync), cutting idle plugin-host CPU usage while preserving system clock jump, sleep/wake missed-alarm catch-up, and DST transition handling.
- Write `alarms.json` atomically via a temporary file after ensuring `ctx.dataDir` exists, and roll back in-memory mutations while surfacing errors to the UI instead of silently swallowing write failures.

## 1.2.2

- 适配展开面板统一布局与无滚动条规范：页面撑满面板高度、固定顶栏并由主内容区自适应剩余空间，不再写死列表高度、不再出现双重滚动或原生滚动条。

- Adopted the unified island panel layout and no-scrollbar design spec: the page fills the panel height with a pinned header and a flexible scroll area, eliminating hardcoded list max-heights, double scrollbars, and visible native scrollbars.

## 1.2.1

- 界面语言改跟浮屿的 设置 → 通用 → 界面语言 走，不再跟系统语言；在设置里切换后，已打开的页面不用重启就跟着变。浮屿 0.3.14 以前的版本照旧按系统语言显示。

- The interface language now follows Fuyu's Settings → General → Interface language instead of the system language, and open pages switch as soon as you change it. Fuyu versions before 0.3.14 keep using the system language.

## 1.2.0

- 首次安装预置 2 个默认关闭的示例闹钟（不会误响），装完即看完整列表效果；清空后支持一键载入示例。
- 重新设计岛页 UI：顶栏显示下一次响铃时间、折叠式「新建」按钮与快捷设置图标按钮；每行换用拨动开关并优化时间字号与卡片层次。

- Fresh installs include 2 sample alarms switched off by default (never ring unexpectedly); empty state offers one-click sample restore.
- Redesigned the island UI with a next-alarm header, collapsible "New" composer, quick Settings button, pill toggle switches, and crisper alarm cards.

## 1.1.1

- 图标换成和浮屿设置一致的风格：浅底色加同色线条。
- 市场页的截图换成了新的：岛上页面和收起条。
- 补了搜索关键词，在市场里搜「起床」「贪睡」也能找到。

- New icon in the same style as Fuyu's settings: a tinted tile with a line glyph in the same color.
- New screenshots on the market page: the island page and the collapsed bar.
- Search keywords added, so "wake up" or "snooze" find it in the market.

## 1.1.0

设置补完整，岛上默认只在响铃时出现。

- 已有闹钟可以编辑了：点岛上的闹钟或设置里的「编辑」，改时间、备注、重复和铃声，也能删除。
- 岛上的添加表单只留时间、备注和「添加」；重复和铃声折成一行，点开再改。试听挪进设置。
- 新的响铃设置：音量（70%）、渐强（关）、贪睡时长（5 分钟）、响铃多久自动停（30 秒）、单次闹钟响过后保留并关掉或自动删除。
- 错过的闹钟（关机、睡眠）回来后弹一条提醒，可以在设置里关掉。
- 新的显示设置：时间格式（跟随系统 / 24 小时 / 12 小时）、一周从哪天开始。
- 收起条新装默认只在响铃时显示，可以改成常驻显示下一次闹钟；点收起条打开闹钟页（需要浮屿支持）。
- 贪睡中的闹钟浮屿重启后不再丢失。
- 命令「停止闹钟响铃」接上了，新增命令「闹钟贪睡」，都能在插件详情里设快捷键。
- 岛的页头按钮有了中英文标题。
- 原来的闹钟和默认铃声照旧保留；原来开着「在收起条显示下一次闹钟」的，收起条保持常驻；新设置取默认值。

Fuller settings; by default the alarm shows on the island only while it rings.

- Existing alarms can be edited: click one on the island, or "Edit" in the settings, to change its time, label, days and sound, or delete it.
- The island's add form keeps just the time, the label and "Add"; days and sound fold into one line you click to change. "Test sound" moved to the settings.
- New ringing settings: volume (70%), start quiet and get louder (off), snooze length (5 minutes), stop ringing after (30 seconds), and keep or delete one-time alarms after they ring.
- Alarms missed while the computer was off or asleep show up as a notification when it is back; you can turn this off.
- New display settings: time format (system, 24-hour, 12-hour) and first day of the week.
- On new installs the collapsed bar shows only while an alarm rings; you can make it always show the next alarm. Clicking it opens the Alarm page (when Fuyu supports it).
- A snoozed alarm is no longer lost when Fuyu restarts.
- The "Dismiss ringing alarm" command now works, and there is a new "Snooze ringing alarm" command; both can get shortcuts in the plugin's details.
- The island header button has a title in Chinese and English.
- Your alarms and default sound carry over; if "Show next alarm on collapsed bar" was on, the bar keeps showing it; new settings start at their defaults.

## 1.0.0

首个版本。

First release.
