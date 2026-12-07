# 健康提醒 · Health Reminders

`@fuyu/health-reminders` · 浮屿官方插件 · Windows / macOS

久坐起身、定时喝水和护眼休息三合一提醒，空闲自动重置，全屏或勿扰时自动暂停。

## 装好后在哪里

- **岛的展开页**：多出「健康提醒」一页，集中显示久坐计时、今日喝水进度与护眼倒计时，到点时在页面顶部展示不锁屏的提醒卡片。
- **收起条**：默认关闭保持克制；在设置里开启后显示最近一次提醒倒计时或今日喝水杯数，点一下打开健康提醒页。
- **设置 → 插件 → 健康提醒**：三项提醒的独立开关、间隔时长、空闲重置、每日目标、勿扰联动与收起条显示。

## 怎么用

1. **久坐提醒**：连续工作达到设定时长后，在岛上弹出提醒并带「已起身」「稍后推迟」按钮。超过设定分钟数无键鼠操作、锁屏或电脑休眠时，自动判定已离开并重置计时。
2. **喝水提醒**：定时提醒补充水分，在岛上页面或通知横条一键「+1 杯」记账；达到每日杯数目标后当日默认免打扰，次日零点自动归零。
3. **护眼提醒（不锁屏通知模式）**：到点不锁屏、不抢前台焦点，在岛上展开「休息时间到」提示，可点「开始休息」走温和远眺倒计时，或直接「休息完成 / 推迟」。
4. **全屏与勿扰联动**：进入全屏游戏或岛屿勿扰模式时自动暂停计时并延后通知，退出后恢复；也可点击页头按钮手动暂停 / 继续全部提醒。

插件带「记录喝水 +1 杯」「标记已起身」「护眼休息完成」「暂停 / 继续健康提醒」四个命令，可在 设置 → 插件 的详情中绑定全局快捷键。

## 设置

**久坐提醒**

- **开启**：默认开。
- **连续工作间隔**：45 分钟（可选 20 / 30 / 45 / 60 / 90 / 120 分钟）。
- **空闲自动重置**：5 分钟（可选 2 / 3 / 5 / 10 / 15 / 20 分钟）。
- **稍后推迟时长**：10 分钟（可选 5 / 10 / 15 / 20 / 30 分钟）。

**喝水提醒**

- **开启**：默认开。
- **喝水提醒间隔**：60 分钟（可选 30 / 45 / 60 / 90 / 120 分钟）。
- **每日饮水目标**：8 杯（可选 4 / 6 / 8 / 10 / 12 杯，默认按 250 ml/杯显示参考水量）。
- **稍后推迟时长**：10 分钟。
- **达标后当日免打扰**：默认开。

**护眼提醒（不锁屏通知模式）**

- **开启**：默认开。
- **护眼提醒间隔**：20 分钟（可选 15 / 20 / 30 / 45 / 60 分钟）。
- **单次远眺倒计时**：20 秒（可选 15 / 20 / 30 / 60 秒）。
- **稍后推迟时长**：5 分钟。

**勿扰与收起条**

- **全屏游戏 / 勿扰时自动暂停提醒**：默认开。
- **到点轻柔提示音**：默认关。
- **在收起条显示进度**：默认关。
- **收起条显示内容**：最近提醒 / 今日喝水 / 久坐倒计时（默认「最近提醒」）。

所有设置改完立即生效，无需保存或重启插件。

## 开销和数据来源

- 计时在插件宿主内存中按秒推进，只在有状态变化或每分钟写一次本机状态文件；配置存在 `config.json` 中随设置备份同步，当日记账存在 `state.json` 中。
- 订阅浮屿 `system-context/v1` 的空闲、锁屏与休眠事件以实现自动离开重置，不读取前台窗口标题或内容。
- 全屏游戏与勿扰状态直接复用浮屿岛屿自身的勿扰信号，不额外轮询系统窗口。
- 不联网。

---

## English

`@fuyu/health-reminders` · Official Fuyu plugin · Windows / macOS

Stand-up, hydration, and non-blocking eye-care reminders on the island, with idle reset and automatic quiet pause.

### Where it shows up

- **Island page**: adds a "Health Reminders" page showing your stand-up timer, daily water progress, eye-care timer, and non-blocking due banners.
- **Collapsed bar**: off by default to keep the bar clean; when enabled in Settings, shows the next reminder countdown or today's water count and opens the page on click.
- **Settings → Plugins → Health Reminders**: independent switches, intervals, idle reset, daily water goal, quiet-mode behavior, and collapsed bar display.

### How to use it

1. **Stand-Up Reminder**: notifies you on the island after working continuously for your chosen interval, with "Stood up" and "Snooze" actions. Automatically resets when idle past your threshold, locked, or woken from sleep.
2. **Hydration Reminder**: reminds you on a regular schedule and lets you log "+1 cup" from the island page or notification banner. Automatically mutes for the rest of the day once your goal is met and resets at midnight.
3. **Eye Care (Non-Blocking)**: shows "Time to rest your eyes" on the island without locking your screen or stealing focus. Start a gentle countdown, mark done, or delay anytime.
4. **Fullscreen & Quiet Pause**: pauses timers and defers reminders during fullscreen games or Fuyu quiet mode, and resumes once you exit. You can also pause or resume manually from the header button.

Commands included: "Log +1 cup of water", "Mark stood up", "Finish eye rest", and "Pause or resume health reminders".

### Settings

**Stand-Up Reminder**

- **Enabled**: on by default.
- **Work interval**: 45 min (20 / 30 / 45 / 60 / 90 / 120 min).
- **Auto-reset when idle**: 5 min (2 / 3 / 5 / 10 / 15 / 20 min).
- **Snooze duration**: 10 min (5 / 10 / 15 / 20 / 30 min).

**Hydration Reminder**

- **Enabled**: on by default.
- **Reminder interval**: 60 min (30 / 45 / 60 / 90 / 120 min).
- **Daily cup goal**: 8 cups (4 / 6 / 8 / 10 / 12 cups, 250 ml per cup reference).
- **Snooze duration**: 10 min.
- **Mute reminders once goal is met**: on by default.

**Eye Care (Non-Blocking)**

- **Enabled**: on by default.
- **Screen interval**: 20 min (15 / 20 / 30 / 45 / 60 min).
- **Rest duration**: 20 sec (15 / 20 / 30 / 60 sec).
- **Snooze duration**: 5 min.

**Quiet Mode & Collapsed Bar**

- **Auto-pause during fullscreen games or quiet mode**: on by default.
- **Gentle chime when due**: off by default.
- **Show progress in collapsed bar**: off by default.
- **Collapsed bar metric**: Next due / Water cups / Stand timer (default: Next due).

All settings take effect immediately with no save button or restart required.

### Cost and data

- Timers run in memory in the plugin host and persist `state.json` on state changes or once per minute; settings live in `config.json` for backup and sync.
- Subscribes only to Fuyu's `system-context/v1` idle, lock, and sleep signals to detect away time; never inspects window contents.
- Uses Fuyu's own quiet signal for fullscreen game / do-not-disturb pausing.
- No network access.
