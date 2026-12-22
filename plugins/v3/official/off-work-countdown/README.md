# 下班倒计时 · Off-Work Countdown

`@fuyu/off-work-countdown` · 浮屿官方插件 · Windows / macOS

实时倒数午休、下班、周末节假日与发薪日，支持双休 / 单休 / 大小周、法定节假日与调休补班，以及可选的「今日已赚」估算。

## 装好后在哪里

- **岛的展开页**：多出「下班倒计时」一页，展示当前阶段倒计时（距午休 / 距下班 / 下班后距下次上班 / 周末或节假日剩余）、今日工时进度条、发薪日倒计时与可选的今日已赚。
- **收起条**：展示简短剩余时间（例如 `02:35` 或 `下班 02:35`）；点一下打开下班倒计时页。在刘海两翼会自动隐藏前缀文字只留时间，避免挤占空间。
- **设置 → 插件 → 下班倒计时**：调整上下班时间、午休、休息制、法定节假日、发薪日、今日已赚与收起条样式，修改立即生效。

## 怎么用

1. 默认按 09:00–18:00、午休 12:00–13:30、双休、每月 15 日发薪计算，装完即可使用。
2. 如需单休或大小周，在设置里切换排班方式；选择「大小周」时任选一个大周（周六休息）里的日期作为锚点，插件会自动按双周推算。
3. 开启「结合法定节假日与调休补班」后，插件会自动拉取并缓存当年（年末同时缓存次年）法定节假日与调休安排。
4. 「在收起条显示」仅控制折叠态读数，关闭后展开页依然完整可用。

## 设置

**上下班与午休**

- **上班时间 / 下班时间**：默认 `09:00` / `18:00`。
- **启用午休时段**：默认开，时段默认 `12:00`–`13:30`（工时进度与今日已赚自动扣除午休）。
- **上午优先倒数至午休**：默认开，上午工作时段主读数倒数至午休，并在副标题同时展示距下班剩余时间。

**休息制与法定节假日**

- **排班方式**：双休（默认）/ 单休（周日休）/ 大小周（附大周锚点日期，默认 `2026-01-05`）。
- **结合法定节假日与调休补班**：默认开，支持手动点击「刷新节假日」。

**发薪日与今日已赚**

- **显示发薪日倒计时**：默认开，每月发薪日默认 `15` 日，遇休息日默认「提前至工作日」（可选提前 / 延后 / 不调整）。
- **展开页显示「今日已赚」**：默认关；开启后按本机填写的月薪（默认 `10000`，支持 `¥` / `$` / `€` / `£`）与当月实际工作日数折算日薪实时推进。

**收起条与显示**

- **在收起条显示**：默认开（仅控制收起条，不影响展开页）。
- **收起条样式**：仅时间（默认）/ 图标 + 时间 / 状态 + 时间。
- **显示秒数**：默认关。
- **到点在岛上冒个下班气泡**：默认关；开启后工作日到下班时间，岛上冒出一个「下班啦」气泡，3 分钟后自己收起，点 × 当天不再出现。

## 开销和数据来源

- 开启法定节假日时通过托管 HTTP 请求按年拉取公开的 `holiday-cn` 节假日 JSON（依次尝试 `cdn.jsdelivr.net`、`fastly.jsdelivr.net`、`raw.githubusercontent.com`），结果缓存在插件数据目录 30 天，来年的放假安排还没公布时只缓存 1 天；开着时每 6 小时检查一次要不要更新，失败后有限次退避重试并保留已有缓存。关闭节假日开关后不联网。
- 月薪等个人设置只保存在本机插件数据目录，不上传、不外发。

---

## English

`@fuyu/off-work-countdown` · Official Fuyu plugin · Windows / macOS

Counts down to lunch, clock-out, weekends, public holidays and payday, with 2-day/1-day/alternate-Saturday schedules, statutory holiday adjustments and optional local daily earnings.

## Where to find it

- **Expanded island page**: adds an **Off-Work Countdown** page showing the live four-state countdown (until lunch, until off work, until next shift, or weekend/holiday left), shift progress bar, payday card and optional daily earnings.
- **Collapsed bar**: shows a compact countdown (such as `02:35` or `Off 02:35`) and opens the page when clicked. In notch wings the prefix label hides automatically to fit.
- **Settings → Plugins → Off-Work Countdown**: configure work hours, lunch break, weekend pattern, public holidays, payday, daily earnings and bar style with instant apply.

## Settings

- **Work hours & lunch**: start/end times (`09:00`–`18:00` by default), lunch break toggle (`12:00`–`13:30`, on by default), and morning lunch countdown (on by default).
- **Weekend pattern & public holidays**: Sat & Sun off (default), Sun off, or alternate Saturdays with a 2-day weekend anchor date; statutory holidays & makeup workdays toggle (on by default) with manual refresh.
- **Payday & daily earnings**: payday countdown (on by default, day `15`, adjusted to previous workday by default); estimated daily earnings (off by default, local monthly salary and currency symbol).
- **Collapsed bar & display**: collapsed bar toggle (on by default; only affects the collapsed chip, never hides the expanded page), bar style (`Time only` / `Icon + time` / `Label + time`), and show seconds (off by default).
- **Clock-out bubble**: off by default; when on, a "Time to clock out" bubble pops up on the island at clock-out on workdays, hides itself after 3 minutes, and × dismisses it for the day.

## Overhead and data sources

- When statutory holidays are enabled, yearly `holiday-cn` JSON is fetched via managed HTTP across `cdn.jsdelivr.net`, `fastly.jsdelivr.net`, and `raw.githubusercontent.com`, cached locally for 30 days (1 day while next year is not announced yet), checked every 6 hours, with bounded retry backoff on failure. Turning holidays off makes no network requests.
- All configuration including salary stays strictly in the local plugin data directory.
