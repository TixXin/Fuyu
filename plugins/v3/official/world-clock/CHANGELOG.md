# 更新记录 · Changelog

## 1.3.4

- 修复：文件一时读不出或损坏时，你添加的城市会在下次保存时丢掉；现在读不出就不写，坏了会留底，有备份就从备份恢复。

- Fixed: the cities you added could be lost on the next save when the file couldn't be read or was damaged. An unreadable file is now left alone, and a damaged one is kept aside and restored from the backup if there is one.

## 1.3.3

- 修复在较旧版本浮屿上因打包了新版宿主导出而无法启动的问题。

- Fixed startup failures on older Fuyu versions caused by statically importing newer host service exports.

## 1.3.2

- 不在收起条显示时，世界时钟的收起条组件不再走秒计时。

- The collapsed bar chip no longer ticks while it is not shown in the bar.

## 1.3.1

- 保存城市列表与显示设置时改为经临时文件原子替换写入 `world-clock.json`；写入失败时不再静默吞掉错误或改动当前状态，并将原因返回给界面展示。

- Write `world-clock.json` atomically via a temporary file and surface write failures to the UI without mutating active state instead of silently swallowing errors.

## 1.3.0

- 新增桌面组件「世界时钟」（`desktop.widget/v1`）：在「设置 → 外观 → 桌面组件」里添加，桌面上列出你的城市时间，组件越高列的城市越多，桌面被挡住时停止走秒。

- Added a "World clock" desktop widget (`desktop.widget/v1`): add it in Settings → Appearance → Desktop widgets to list your cities' times on the desktop; a taller widget shows more cities, and it stops ticking while the desktop is covered.

## 1.2.1

- 开启「显示本机时间」且未添加其他城市时，收起条现在也能直接显示本机时间，不再因为城市列表为空而隐藏。

- When "Show local time" is enabled with no cities added, the collapsed bar now displays local time directly instead of hiding.

## 1.2.0

- 对外开放只读世界时钟数据服务 `fuyu.world-clock/v1`（`cities`、`focused` 与 `changed` 事件）：其他插件、桌面组件和手机端可通过 `inject.optional: ["fuyu.world-clock/v1"]` 直接复用你配置好的多城市时区、关注城市与时间格式设置。

- Exposed read-only world clock data service `fuyu.world-clock/v1` (`cities`, `focused`, and `changed` event) so third-party plugins, desktop widgets, and mobile companions can reuse your configured cities, focused city, and time format via `inject.optional: ["fuyu.world-clock/v1"]`.

## 1.1.3

- 适配展开面板统一布局与无滚动条规范：页面撑满面板高度、固定顶栏并由主内容区自适应剩余空间，不再写死列表高度、不再出现双重滚动或原生滚动条。

- Adopted the unified island panel layout and no-scrollbar design spec: the page fills the panel height with a pinned header and a flexible scroll area, eliminating hardcoded list max-heights, double scrollbars, and visible native scrollbars.

## 1.1.2

- 界面语言改跟浮屿的 设置 → 通用 → 界面语言 走，不再跟系统语言；在设置里切换后，已打开的页面不用重启就跟着变。浮屿 0.3.14 以前的版本照旧按系统语言显示。

- The interface language now follows Fuyu's Settings → General → Interface language instead of the system language, and open pages switch as soon as you change it. Fuyu versions before 0.3.14 keep using the system language.

## 1.1.1

收起条按内容定宽，市场页补截图。

- 收起条不再固定占 120 像素宽，按城市名和时间的长度自动算，只显示时间时更窄。
- 市场页补上收起条的截图，岛上页面的截图换成了新的，更清楚。
- 补了搜索关键词，在市场里搜「时区」「时差」也能找到。
- 图标换成和浮屿设置一致的风格：浅底色加同色线条。

The collapsed bar fits its content; new screenshots for the market.

- The collapsed bar no longer takes a fixed 120 pixels; its width follows the city name and time, so it is narrower when it shows only the time.
- The market page gets a screenshot of the collapsed bar, and a new, sharper one of the island page.
- Search keywords added, so "time zone" or "time difference" find it in the market.
- New icon in the same style as Fuyu's settings: a tinted tile with a line glyph in the same color.

## 1.1.0

设置补完整，岛上只看时间。

- 岛上的页面去掉原来的添加表单和「上岛」「移除」按钮，只显示城市名和时间；默认不显示时区名和 UTC 偏移。页面底部「添加城市」可以搜索添加，鼠标移到一行上点 ✕ 删除。
- 新设置「在岛上显示世界时钟页面」：关掉后岛上没有这一页，收起条照常显示。
- 页面自己走时：显示秒时每秒跳，否则准点跳分钟（原来最多晚 15 秒）。
- 设置里管理城市：搜索添加（内置约 100 个常用城市，中英文名、三字码都能搜，也能搜系统支持的全部时区）、删除、拖动排序、改显示名、★ 设关注城市；可以在最上面加一行本机时间。
- 新的显示设置：时间格式（跟随系统 / 24 小时 / 12 小时）、显示秒、日期（只标明天昨天 / 总是显示 / 不显示）、时差（快 3 小时 / +3 / 不显示）、昼夜图标、时区名和 UTC 偏移。
- 收起条样式三选一，默认「城市名 + 时间」，也可以选三字码 + 时间或只有时间；点收起条打开世界时钟页（需要浮屿支持）。
- 岛的页头按钮有了中英文标题。
- 原来的城市、关注城市和「在收起条显示」照旧保留，新设置取默认值。

Fuller settings; the island page just shows the time.

- The island page drops the old add form and the Pin and Remove buttons: it shows city names and times, without time zone names or UTC offsets by default. "Add city" at the bottom searches and adds a city; hover a row and click ✕ to remove it.
- New setting "Show the World clock page on the island": turn it off to hide the page while the collapsed bar keeps working.
- The page keeps time on its own: every second when seconds are shown, otherwise right on the minute (it used to lag up to 15 seconds).
- Manage cities in the settings: search to add (about 100 built-in cities by Chinese or English name or code, plus every time zone the system knows), remove, drag to reorder, rename, and ★ the city for the collapsed bar; optionally a local time row at the top.
- New display settings: time format (system, 24-hour, 12-hour), seconds, date (only Tomorrow / Yesterday, always, or hidden), offset from local (3h ahead, +3, or hidden), day / night icon, and time zone name with UTC offset.
- Three collapsed bar styles: city + time (default), code + time, or time only; clicking it opens the World clock page (when Fuyu supports it).
- The island header button has a title in Chinese and English.
- Your cities, the starred city and the collapsed bar switch carry over; the new settings start at their defaults.

## 1.0.0

首个版本。

First release.
