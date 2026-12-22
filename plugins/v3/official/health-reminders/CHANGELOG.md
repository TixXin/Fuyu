# 更新记录 · Changelog

## 1.0.4

- 修复通知上的「稍后」「推迟」按钮点了没反应的问题；喝水提醒的这个按钮改叫「N 分钟后再喝」。
- 电脑关机或浮屿没开的时间不再算进连续久坐和用眼：停了超过「空闲自动重置」的时长后再打开，这两项重新计时，今日杯数和次数照常保留。

- Fixed the snooze button on reminder notices doing nothing; on the water reminder it now reads "Drink in Nm".
- Time with the PC off or Fuyu closed no longer counts as sitting or screen time: after a gap longer than "Auto-reset when idle", both timers start over while today's counts are kept.

## 1.0.3

- 修复在较旧版本浮屿上因打包了新版宿主导出而无法启动的问题。

- Fixed startup failures on older Fuyu versions caused by statically importing newer host service exports.

## 1.0.2

- 优化后台常驻调度与倒计时刷新：宿主改为按最近一次提醒、贪睡、护眼休息结束或空闲重置时刻分段定时（平时最长每分钟对表一次），不再每秒轮询与推送快照；界面倒计时仅在有可见窗口展示时按秒更新。
- 保存提醒设置时改为经临时文件原子替换写入 `config.json`；写入失败时不再静默吞掉错误或改动当前设置，并将原因返回给设置页展示。

- Replaced 1-second background host polling and snapshot broadcasts with segmented deadline scheduling (waking at most once per minute), and switched live countdown updates to run per-second only while a visible window is showing them.
- Write `config.json` atomically via a temporary file and surface write failures to the settings UI without mutating active settings instead of silently swallowing errors.

## 1.0.1

- 适配展开面板统一布局与无滚动条规范：页面撑满面板高度、固定顶栏并由主内容区自适应剩余空间，不再写死列表高度、不再出现双重滚动或原生滚动条。

- Adopted the unified island panel layout and no-scrollbar design spec: the page fills the panel height with a pinned header and a flexible scroll area, eliminating hardcoded list max-heights, double scrollbars, and visible native scrollbars.

## 1.0.0

首个版本：久坐、喝水与护眼不锁屏三合一健康提醒。

- **久坐提醒**：连续工作达到间隔后在岛上弹出提醒，支持「已起身」与稍后推迟；结合系统无键鼠空闲、锁屏与休眠信号自动判定已离开并重置计时。
- **喝水提醒**：定间隔提醒与每日杯数目标，岛上与通知条支持一键 `+1 杯` 记账与进度显示，达标后默认当日免打扰，次日自动清零。
- **护眼通知模式**：到点不锁屏、不抢前台焦点，在岛上展示「休息时间到」与温和远眺倒计时，支持推迟与休息完成。
- **全屏与勿扰联动**：全屏游戏或勿扰模式下自动暂停计时与通知，支持在设置中独立开关三项提醒与收起条显示。

First release: three-in-one stand-up, hydration, and non-blocking eye-care reminders.

- **Stand-Up Reminder**: notifies on the island after continuous work with "Stood up" and snooze actions; auto-resets after idle, lock, or sleep.
- **Hydration Reminder**: scheduled water reminders with daily cup goal, one-click "+1 cup" logging, automatic quiet after goal, and midnight reset.
- **Eye Care (Non-Blocking)**: shows "Time to rest your eyes" on the island without locking the screen or stealing focus, with optional rest countdown, done, and delay actions.
- **Quiet Pause**: automatically pauses during fullscreen games or Fuyu quiet mode, with independent toggles and optional collapsed bar display.
