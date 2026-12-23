# 更新记录 · Changelog

## 0.2.3

- 修复：文件一时读不出或损坏时，你填的上下班时间、发薪日和月薪会在下次保存时丢掉；现在读不出就不写，坏了会留底，有备份就从备份恢复。
- 停手半秒后保存；一直改时最多 2 秒也会存一次，不会误报没存上。

- Fixed: your working hours, payday and salary could be lost on the next save when the file couldn't be read or was damaged. An unreadable file is now left alone, and a damaged one is kept aside and restored from the backup if there is one.
- Changes are saved half a second after you stop, and at least every 2 seconds while you keep changing them, so no false error appears.

## 0.2.2

- 修复节假日数据只在启动时获取的问题：启动时没网、浮屿一直开着跨到 11 月或新的一年、来年放假安排公布得晚，都会把节假日当成工作日；现在每 6 小时检查一次，来年还没公布时每天再看一次。
- 修复上班时间改到午休之后（如 13:00–22:00）时，午休的开始和结束哪个都改不动的问题；午休没落在上班时间里时先按没有午休计算。
- 修复设置里时间、日期、发薪日和月薪输入到一半就被改回原值的问题：现在输入的内容会留在框里，离开输入框后显示实际生效的值。
- 停用或重载插件时，正在进行的节假日下载会一起取消，不再在日志里留下报错。

- Fixed holiday data being fetched only at startup, so holidays counted as workdays after starting offline, after running into November or a new year, or when next year was announced late; it is now checked every 6 hours, and a year that is not announced yet is asked for again daily.
- Fixed neither lunch field accepting a change once the shift started after the saved lunch (such as 13:00–22:00); while lunch does not fit inside the shift, the day is counted without a lunch break.
- Fixed time, date, payday and salary fields in settings snapping back while you were still typing: what you type now stays, and leaving the field shows the value in use.
- Turning the plugin off or reloading it now cancels a holiday download in progress instead of leaving an error in the log.

## 0.2.1

- 优化倒计时刷新：收起条与下班气泡关闭时不再启动后台定时器，窗口隐藏时自动暂停按秒刷新。
- 保存设置时改为经临时文件原子替换写入 `config.json`；写入失败时不再静默吞掉错误或改动当前设置，并将原因返回给设置页展示。

- Stopped starting timers for disabled collapsed bar or clock-out bubble slots, and paused per-second countdown updates while the window is hidden.
- Write `config.json` atomically via a temporary file and surface write failures to the settings UI without mutating active settings instead of silently swallowing errors.

## 0.2.0

- 新增「到点在岛上冒个下班气泡」（默认关）：工作日到下班时间，岛上冒出「下班啦」气泡，3 分钟后自己收起，点 × 当天不再出现。

- Added a clock-out bubble (off by default): on workdays at clock-out a "Time to clock out" bubble pops up on the island, hides itself after 3 minutes, and × dismisses it for the day.

## 0.1.1

- 适配展开面板统一布局与无滚动条规范：页面撑满面板高度、固定顶栏并由主内容区自适应剩余空间，不再写死列表高度、不再出现双重滚动或原生滚动条。

- Adopted the unified island panel layout and no-scrollbar design spec: the page fills the panel height with a pinned header and a flexible scroll area, eliminating hardcoded list max-heights, double scrollbars, and visible native scrollbars.

## 0.1.0

- 首发官方 v3 插件「下班倒计时」：支持上下班时间、午休倒计时开关与四态实时文案（距午休 / 距下班 / 下班后距下次上班 / 周末与节假日剩余）。
- 支持双休 / 单休 / 大小周（含大周锚点）、多镜像缓存的法定节假日与调休补班、发薪日遇休息日调整（提前 / 延后 / 不调整），以及可选的「今日已赚」本机估算。
- 收起条开关仅控制折叠态读数，展开页始终展示完整倒计时信息。

- Initial release of the official v3 plugin Off-Work Countdown with work hours, lunch break toggle, and four-state live copy (until lunch, until off work, until next shift, weekend/holiday left).
- Supports Sat & Sun off, Sun off, and alternate-Saturday schedules with anchor date, cached multi-mirror statutory holidays and makeup workdays, payday rest-day adjustments (previous workday / next workday / keep date), and optional local daily earnings.
- The collapsed bar toggle only controls the collapsed chip while the expanded island page remains always available.
