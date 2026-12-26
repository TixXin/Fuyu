# 更新记录 · Changelog

## 1.6.3

- 番茄钟的文件读不出或坏了时，不再当成全新的盖掉：有备份就从备份恢复，坏文件会留底；一时读不出就先不写，读得出后把这期间的几轮并回去，正在走的一轮也不会中断。

- When the pomodoro file can't be read or is damaged, it is no longer treated as new and overwritten: it comes back from the backup and the damaged file is kept aside. If it can't be read for a moment, nothing is written until it can, the rounds finished meanwhile are added, and a running round goes on.

## 1.6.2

- 修复在较旧版本浮屿上因打包了新版宿主导出而无法启动的问题。

- Fixed startup failures on older Fuyu versions caused by statically importing newer host service exports.

## 1.6.1

- 优化倒计时与跨日对表开销：计时运行中宿主不再每秒向窗口广播快照，跨日检查改为每分钟分段对表，界面读秒仅在收起条开启或展开页可见时运行。
- 保存番茄钟设置时改为经临时文件原子替换写入 `pomodoro.json`；写入失败时不再静默吞掉错误或改动当前设置，并将原因返回给设置页展示。

- Stopped redundant per-second host snapshot broadcasts while ticking, segmented midnight rollover checks to 1-minute intervals, and paused UI per-second ticks when the window is hidden or the collapsed bar item is disabled.
- Write `pomodoro.json` atomically via a temporary file and surface settings write failures to the UI without mutating active settings instead of silently swallowing errors.

## 1.6.0

- 接入受控岛面服务 `island.surface/v1`（可选注入，兼容旧版浮屿）：专注或休息倒计时运行中自动向灵动岛推送收起条状态行、进度环与带暂停/停止按钮的悬浮预览卡，一轮结束时点亮短暂的刘海完成呼吸灯；可在「设置 → 插件 → 番茄钟」的岛面显示权限中按需关闭。

- Integrated the controlled `island.surface/v1` service (optional inject for backwards compatibility): pushes a collapsed-bar status line, progress ring, and hover preview card with pause/stop actions while a round is active, and triggers a brief completion glow when a round ends.

## 1.5.0

- 侧边翼快捷条多一个番茄钟按钮（插槽 `side-dock.action/v1`）：没在专注时点一下开始专注，专注中点一下暂停，再点继续。

- Added a Pomodoro button to the side dock (slot `side-dock.action/v1`): click it to start focusing, click again to pause, and once more to go on.

## 1.4.0

- 对外开放只读番茄钟数据服务 `fuyu.pomodoro/v1`（`status`、`today` 与 `changed` 事件）：其他插件、桌面组件和手机端可通过 `inject.optional: ["fuyu.pomodoro/v1"]` 直接复用当前专注/休息阶段、运行态、剩余时间基准与今日完成轮数，无需重复计时。

- Exposed read-only pomodoro data service `fuyu.pomodoro/v1` (`status`, `today`, and `changed` event) so third-party plugins, desktop widgets, and mobile companions can reuse your current focus/break phase, timer state, and today's completed rounds via `inject.optional: ["fuyu.pomodoro/v1"]`.

## 1.3.1

- 适配展开面板统一布局与无滚动条规范：页面撑满面板高度、固定顶栏并由主内容区自适应剩余空间，不再写死列表高度、不再出现双重滚动或原生滚动条。

- Adopted the unified island panel layout and no-scrollbar design spec: the page fills the panel height with a pinned header and a flexible scroll area, eliminating hardcoded list max-heights, double scrollbars, and visible native scrollbars.

## 1.3.0

锁屏或睡眠时暂停专注。

- 设置「计时」里新增「锁屏或睡眠时暂停专注」，默认开：专注中锁屏、电脑睡眠时这一轮停在暂停，睡着的时间不算，在睡眠里本该到点的一轮也不会算完成。回来时岛上提示，点「继续专注」接着走；页面上写明是锁屏还是睡眠时暂停的。休息照常计时。
- 只在专注的那一轮里订阅锁屏和睡眠事件。需要浮屿 0.3.16 或更新；更早的浮屿上这一项灰掉并说明，番茄钟其余功能照旧。

Pause focus while the screen is locked or the computer sleeps.

- New in the Timer settings, on by default: if you lock the screen or the computer sleeps during a focus round, the round pauses and the time away does not count, and a round that would have run out while asleep is not counted as finished. When you come back the island offers "Resume", and the page says whether it paused for the lock screen or for sleep. Breaks keep counting.
- It listens for lock and sleep only during a focus round. Needs Fuyu 0.3.16 or later; on earlier versions the setting is greyed out with a note and everything else works as before.

## 1.2.1

- 界面语言改跟浮屿的 设置 → 通用 → 界面语言 走，不再跟系统语言；在设置里切换后，已打开的页面不用重启就跟着变。浮屿 0.3.14 以前的版本照旧按系统语言显示。

- The interface language now follows Fuyu's Settings → General → Interface language instead of the system language, and open pages switch as soon as you change it. Fuyu versions before 0.3.14 keep using the system language.

## 1.2.0

专注的时间记到待办上。

- 选了待办的一轮专注到点后，这一轮的分钟数会加到那条待办的专注时长里，浮屿归档页的「本周小结」和导出的 Markdown 都能看到。中途停止的一轮不记；没选待办的一轮只算轮数。
- 同时开着浮屿的「开始任务时启动专注倒计时」也不会重复记：一条待办记下的专注时长不会超过实际经过的时间。
- 需要浮屿 0.3.11 或更新；较早的浮屿上和以前一样，只计轮数。

Focus time goes onto the todo.

- When a focus round with a todo picked runs to the end, its minutes are added to that todo's focus time, which Fuyu shows in the archive's weekly summary and in the exported Markdown. A round you stop early adds nothing; a round without a todo only counts as a round.
- Running Fuyu's own "start a focus countdown when a task starts" at the same time does not count twice: a todo never gains more focus time than has actually passed.
- Needs Fuyu 0.3.11 or later; on older versions it counts rounds as before.

## 1.1.1

收起条上只剩一个倒计时。

- 番茄钟的计时不再进浮屿内置的计时器：内置计时器的页面和收起条都不列它，到点也不由内置计时器响铃，提醒由番茄钟自己出，「到点播放提示音」打开时响番茄钟自己的提示音。
- 插件自己的收起项因此默认打开，收起条上只有一个倒计时；在设置里关过的保持关。较早的浮屿不支持这样计时，那时照旧由内置计时器显示，番茄钟自己的收起项默认关。
- 到点、停止、切到休息或下一轮时都会清掉旧的计时；启动时发现番茄钟以前留下、已经不用的计时也会清掉。
- 图标换成和浮屿设置一致的风格：浅底色加同色线条。
- 市场页的截图换成了新的：岛上页面和收起条。
- 补了搜索关键词，在市场里搜「专注」「番茄工作法」也能找到。

Only one countdown on the collapsed bar.

- The pomodoro's timer no longer goes into Fuyu's built-in timer: the built-in timer page and collapsed bar leave it out and do not ring for it. The pomodoro shows its own reminder, and plays its own sound when "Play a sound when time is up" is on.
- So the plugin's own collapsed bar item is now on by default and the bar shows a single countdown; if you turned it off, it stays off. Older Fuyu versions cannot keep a timer out of the built-in timer; there the built-in timer still shows it and the plugin's own item stays off by default.
- Old timers are removed when a round ends, when you stop, and when switching to a break or the next round; leftover pomodoro timers from earlier runs are cleared on start.
- New icon in the same style as Fuyu's settings: a tinted tile with a line glyph in the same color.
- New screenshots on the market page: the island page and the collapsed bar.
- Search keywords added, so "focus" or "timer" find it in the market.

## 1.1.0

能调时长、有休息和暂停，岛上更清爽。

- 新的设置分节：专注时长（25 分钟）、短休息（5）、长休息（15）、几轮后长休息（4）、专注结束后自动开始休息和休息结束后自动开始下一轮（都关）、到点提示音（关，可以试听）、每日目标轮数（0 = 不设）、待办列表默认展开（关）、收起条显示（关）。改了马上生效。
- 专注结束后有短休息和长休息；可以暂停、继续。
- 到点的提醒带按钮：专注结束是「休息一下」「再来一轮」，休息结束是「再来一轮」（接着做刚才那条待办）。
- 岛上的页面：待办列表折成一行「选一条待办 ›」，点开才出；按钮只留开始、暂停 / 继续、停止；设了每日目标时显示「今日 3/8」。
- 收起条：番茄钟的倒计时由浮屿内置计时器的收起项显示；插件自己的收起项默认关，免得同一个倒计时出现两遍，打开后休息时前面写「休息」、暂停时变灰、点一下打开番茄钟页（需要浮屿支持），读秒和内置计时器一致。
- 命令「开始番茄钟」「停止番茄钟」真正接上了，新增「暂停 / 继续番茄钟」；暂停时按 Ctrl+Alt+P 是继续。岛的页头按钮有了中英文标题。
- 过了零点，待办列表和今天的轮数自动换到新的一天。
- 描述不再写死「25 分钟」。
- 从 1.0.0 升级：今天的轮数和正在走的那一轮照旧，新设置取默认值。

Adjustable lengths, breaks and pause, and a quieter island page.

- New settings section: focus length (25 min), short break (5), long break (15), long break after (4 rounds), start the break and the next round automatically (both off), a sound when time is up (off, with a test button), daily goal (0 = none), todo list expanded (off), and its own collapsed bar item (off). Changes apply right away.
- Short and long breaks after focus rounds; pause and resume.
- Notifications have buttons: "Take a break" and "One more round" after focus, "One more round" after a break (it picks up the same todo).
- Island page: the todo list folds into one "Pick a todo ›" line until you click it; the buttons are just Start, Pause / Resume and Stop; with a daily goal it shows "Today 3/8".
- Collapsed bar: Fuyu's built-in timer item shows the pomodoro countdown; the plugin's own item is off by default so the same countdown does not appear twice. Turned on, it shows "Break" during a break, greys out while paused, opens the Pomodoro page when clicked (when Fuyu supports it), and ticks in step with the built-in timer.
- The "Start pomodoro" and "Stop pomodoro" commands now actually work, plus a new "Pause or resume pomodoro"; Ctrl+Alt+P resumes a paused round. The island header button has a title in Chinese and English.
- After midnight the todo list and today's rounds move to the new day.
- The description no longer hard-codes 25 minutes.
- Coming from 1.0.0: today's rounds and a running round carry over; the new settings start at their defaults.

## 1.0.0

首个版本。

First release.
