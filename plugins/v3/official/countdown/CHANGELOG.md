# 更新记录 · Changelog

## 1.5.0

- 「重复」多了两种：**每月**（例如每月 5 日还款）和**每周**（可以选几天，例如每周一、周五）。原来的「每年重复」勾选框换成「不重复 / 每年 / 每月 / 每周」，已有的日期不用重新设置。
- 每月 29、30、31 日重复时，没有这一天的月份算在当月最后一天，下个月有这一天就回到原来的日子；设置里会写明。
- 每月和每周重复只支持公历，农历日期仍可以每年重复。
- 岛上页面、收起条和提醒都按下一次的日期算；`fuyu.countdown/v1` 的条目多了可选字段 `repeatRule`。
- 退回 1.4.3 或更早的版本时，每月、每周重复的日期还在，但旧版当成不重复的日期，过了会显示「已过 N 天」；旧版保存过一次（改日期、改设置或弹过提醒）之后，重复方式会丢，再升级上来要重新选。
- 修复：文件一时读不出或损坏时，你添加的日期会在下次保存时丢掉；现在读不出就不写，坏了会留底，有备份就从备份恢复。
- 日期没存上时，表单会留着你填的内容，不再直接关掉或清空。

- "Repeat" has two new choices: **monthly** (such as a card payment on the 5th) and **weekly** (on the days you pick, such as Monday and Friday). The "Repeat every year" checkbox is now Never / Yearly / Monthly / Weekly, and your existing dates need no changes.
- When a monthly date is on the 29th, 30th or 31st, months without that day use their last day, and the next month that has it goes back to the day you chose; the settings say so.
- Monthly and weekly repeats work with solar dates only. Lunar dates can still repeat every year.
- The island page, the collapsed bar and reminders all follow the next date; entries of `fuyu.countdown/v1` have a new optional field, `repeatRule`.
- If you go back to 1.4.3 or earlier, monthly and weekly dates are kept, but the older version treats them as dates that don't repeat and shows "N days ago" once they pass. After the older version saves anything (a date, a setting or a reminder it showed), the repeat is lost and has to be picked again when you update.
- Fixed: the dates you added could be lost on the next save when the file couldn't be read or was damaged. An unreadable file is now left alone, and a damaged one is kept aside and restored from the backup if there is one.
- When a date can't be saved, the form keeps what you entered instead of closing or clearing.

## 1.4.3

- 修复每年重复的日期提前提醒时，正文写的是最初那一年的日期。
- 修复把「已经过去的日期」设为隐藏、且日期都已过去时，页面误报「还没有日期」，点「载入示例」会覆盖自己添加的日期。

- Fixed the advance reminder for yearly dates showing the date from the original year.
- Fixed the page claiming there were no dates when every date had passed and was hidden, where "Load sample" would replace your own dates.

## 1.4.2

- 修复在较旧版本浮屿上因打包了新版宿主导出而无法启动的问题。

- Fixed startup failures on older Fuyu versions caused by statically importing newer host service exports.

## 1.4.1

- 保存倒数日与设置时改为经临时文件原子替换写入 `countdown.json`；写入失败时回滚内存变更并将错误返回给界面展示，不再静默吞掉错误。

- Write `countdown.json` atomically via a temporary file, rolling back in-memory mutations and surfacing errors to the UI instead of silently swallowing write failures.

## 1.4.0

- 对外开放只读倒数日数据服务 `fuyu.countdown/v1`（`list`、`primary` 与 `changed` 事件）：其他插件、桌面组件和手机端可通过 `inject.optional: ["fuyu.countdown/v1"]` 直接复用你配置好的纪念日、倒数日与公历/农历剩余天数，无需重复维护日期。

- Exposed read-only countdown data service `fuyu.countdown/v1` (`list`, `primary`, and `changed` event) so third-party plugins, desktop widgets, and mobile companions can reuse your configured dates and precomputed solar/lunar day deltas via `inject.optional: ["fuyu.countdown/v1"]`.

## 1.3.2

- 适配展开面板统一布局与无滚动条规范：页面撑满面板高度、固定顶栏并由主内容区自适应剩余空间，不再写死列表高度、不再出现双重滚动或原生滚动条。

- Adopted the unified island panel layout and no-scrollbar design spec: the page fills the panel height with a pinned header and a flexible scroll area, eliminating hardcoded list max-heights, double scrollbars, and visible native scrollbars.

## 1.3.1

- 界面语言改跟浮屿的 设置 → 通用 → 界面语言 走，不再跟系统语言；在设置里切换后，已打开的页面不用重启就跟着变。浮屿 0.3.14 以前的版本照旧按系统语言显示。

- The interface language now follows Fuyu's Settings → General → Interface language instead of the system language, and open pages switch as soon as you change it. Fuyu versions before 0.3.14 keep using the system language.

## 1.3.0

- 首次安装自带示例倒数日（元旦、农历春节与今年已过天数），装完即见完整效果；清空列表后支持一键载入示例。
- 升级岛页视觉设计：优化主卡片渐变质感与行内天数徽章，在主卡片右上角新增快捷设置入口，示例模式下顶部展示「去自定义」横条。

- Fresh installs start with sample dates (New Year's Day, Lunar New Year / Mid-Year, and days this year); empty state also offers one-click sample restore.
- Refined the island UI with a sharper hero card, pill day badges, a quick settings button on the hero card, and a "Customize" banner for sample dates.

## 1.2.0

- 选择日期支持公历 / 农历切换：可按农历年、月（含闰月）、日选择倒数日与纪念日，并实时显示对应公历日期。
- 农历日期支持「每年重复」，按农历跨年推算下一次目标日和周年数（非闰年自动回退至平月、小月 29 天自动对齐）。
- 设置列表与岛上日期展示同步标注农历和对应公历日期；旧版公历数据无损兼容。

- Added Solar / Lunar calendar toggle when picking dates: choose lunar year, month (including leap months), and day with live solar date preview.
- Yearly repeat now rolls lunar dates by the lunar calendar (handling leap-month and 29-day month fallbacks) and computes lunar anniversaries accurately.
- Settings list and island date display now show lunar dates alongside solar dates; existing solar items carry over unchanged.

## 1.1.1

- 图标换成和浮屿设置一致的风格：浅底色加同色线条。
- 还没有日期时，设置窗口的插件页会给倒数日标上「待设置」，带「去设置」按钮；添加第一个日期后标记消失（需要浮屿支持）。
- 市场页的截图换成了新的：岛上页面和收起条。
- 补了搜索关键词，在市场里搜「纪念日」「生日」「截止日」也能找到。

- New icon in the same style as Fuyu's settings: a tinted tile with a line glyph in the same color.
- While there are no dates yet, the plugin page in Fuyu's settings marks Day counter as "Needs setup", with a button that opens its settings; the mark goes away once you add a date (when Fuyu supports it).
- New screenshots on the market page: the island page and the collapsed bar.
- Search keywords added, so "anniversary", "birthday" or "deadline" find it in the market.

## 1.1.0

英文名改为 Day counter；日期管理搬进设置，岛上只看天数。

- 岛上的页面去掉添加表单、每行的置顶 / 背景图 / 删除按钮和卡片上的日期：只有置顶项的大卡片和最多 5 行（行数可设）。
- 设置里管理日期：添加、编辑（名称、日期、类型、每年重复、背景图）、删除、拖动排序、★ 置顶。
- 新类型「纪念日」：从那天算起显示「第 N 天」；新选项「每年重复」，生日、纪念日过了就数到明年。
- 提醒：当天提醒（默认开）、提前 1 / 3 / 7 天提醒（默认关），9 点以后弹在岛上。
- 新的显示设置：排序（按日期 / 手动）、岛上显示几行、已经过去的日期（已过 N 天 / 隐藏 / 变灰）、在岛上显示日期。
- 收起条：默认只显示「12天」，不带图标；可选「图标 + 12天」「名称 + 12天」，可选显示置顶项或最近的一项，可以关掉；点收起条打开倒数日页（需要浮屿支持）。
- 背景图不再随每分钟的更新广播，岛上显示卡片时才读取。
- 最多 200 个日期，满了会提示；原来重启后超过 50 个的日期会被悄悄丢掉。
- 岛上还没有日期时，「去设置里添加」直接打开倒数日的设置；有日期时页面底部的「管理」也一样（需要浮屿支持，老版本显示文字提示）。
- 岛的页头按钮有了中英文标题。
- 原来的日期、置顶、背景图和「在收起条显示」照旧保留，新设置取默认值。

Renamed to Day counter in English; dates are managed in the settings and the island just shows the counts.

- The island page drops the add form, the Pin / Background / Delete buttons on every row and the date on the card: it shows the starred date on a large card and up to 5 more rows (adjustable).
- Manage dates in the settings: add, edit (name, date, type, yearly repeat, background picture), delete, drag to reorder, ★ star.
- New type "Anniversary" counts from that day ("Day N"); new option "Repeat every year" moves birthdays and anniversaries on to next year once they pass.
- Reminders: on the day (on by default) and 1, 3 or 7 days ahead (off by default), popping up on the island after 9:00.
- New display settings: order (by date or manual), rows on the island page, dates that have passed (N days ago, hide or dim), and showing the date on the island.
- Collapsed bar: just "12d" by default with no icon; optional "icon + 12d" or "name + 12d", the starred or the nearest date, and a switch to turn it off. Clicking it opens the Day counter page (when Fuyu supports it).
- Background pictures are no longer broadcast with every minute's update; they are read only when the island shows the card.
- Up to 200 dates, with a notice when the list is full; before, dates past the 50th were silently dropped after a restart.
- With no dates yet, "Add in settings" on the island opens Day counter's settings, as does "Manage" at the bottom of the page once there are dates (when Fuyu supports it; older versions show a hint instead).
- The island header button has a title in Chinese and English.
- Your dates, star, backgrounds and collapsed bar switch carry over; the new settings start at their defaults.

## 1.0.0

首个版本。

First release.
