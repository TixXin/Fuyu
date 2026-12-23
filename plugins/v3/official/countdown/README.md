# 倒数日 · Day counter

`@fuyu/countdown` · 浮屿官方插件 · Windows / macOS

记下生日、节日、截止日和纪念日：还没到的显示「还有几天」，纪念日显示「第几天」，到日子在岛上提醒你。

## 装好后在哪里

- **岛的展开页**：多出「倒数日」一页，最上面一张大卡片是置顶（★）的那一天，下面最多 5 行别的日期。
- **收起条**：显示置顶那一项的天数，例如「12天」；点一下打开倒数日页。
- **设置 → 插件 → 倒数日**：添加、编辑、排序日期和全部设置。
- **开放只读数据服务（`fuyu.countdown/v1`）**：向其他插件、桌面组件和手机端提供 `list()`、`primary()` 与 `changed` 事件，直接复用已配置日期及公历/农历预计算天数。

## 怎么用

1. 打开设置里的倒数日，填名称、选公历或农历日期（农历支持选择年、月含闰月、日并预览公历），选类型（倒数 / 纪念日）和「重复」，点「添加」。
2. 点 ★ 把某一天放到大卡片和收起条上；没有置顶时显示最近要到的那一天。
3. 点铅笔编辑：改名称、日期、类型、重复，也可以给卡片选一张本机图片作背景（500 KB 以内）或去掉。
4. 点 ✕ 删除。排序选「手动」时，拖动左边的把手调整岛上的顺序。

- **倒数**：显示「还有 12 天」，当天显示「今天」，过了显示「已过 3 天」。选了重复的，过了就数到下一次。
- **纪念日**：从那天算起显示「第 1024 天」（当天是第 1 天）；选了重复的，每到那一天提醒一次，天数接着数。

**重复**有四种：

- **不重复**（默认）。
- **每年**：生日、节日。公历和农历都可以。
- **每月**：按所选日期的那一天，例如每月 5 日还款。选 29、30、31 日时，没有这一天的月份算在当月最后一天，例如每月 31 日在 2 月是 28 日（闰年 29 日），到 3 月又回到 31 日。只支持公历。
- **每周**：点选一天或几天，例如周一、周五，从所选日期开始算。只支持公历。

## 设置

**日期**

- 日期列表：添加、编辑、删除、拖动排序、★ 置顶、背景图。最多 200 个，满了会提示。

**显示**

- **排序**：按日期（默认，最近的在前）/ 手动。
- **岛上显示几行**：只有卡片 / 3 / 5（默认）/ 10。
- **已经过去的日期**：显示「已过 3 天」（默认）/ 隐藏 / 变灰。
- **在岛上显示日期**：默认关。

**提醒**

- **当天提醒**：默认开。
- **提前提醒**：默认关；**提前几天**：1 天（默认）/ 3 天 / 7 天。
- 提醒在 9 点以后弹在岛上，每项每天最多一次；每周选了几天、当天提醒和下一次的提前提醒碰在同一天时，只弹当天的。

**收起条**

- **在收起条显示**：默认开。
- **显示哪一项**：★ 置顶项（默认，没有置顶时是最近的一项）/ 最近的一项。
- **收起条样式**：「12天」（默认）/ 图标 + 12天 / 名称 + 12天。

## 开销和数据来源

- 不联网，不读你的其他数据；日期、背景图和设置只保存在本机的插件数据目录里。
- 后台每分钟看一次要不要提醒；背景图只在岛上显示卡片时读取。
- 退回 1.4.3 或更早的版本时，每月、每周重复的日期还在，但旧版当成不重复的日期；旧版保存过一次之后重复方式会丢，再升级上来要重新选。

---

## English

`@fuyu/countdown` · Official Fuyu plugin · Windows / macOS

Keep birthdays, holidays, deadlines and anniversaries in one place: upcoming dates show how many days are left, anniversaries show which day you are on, and the island reminds you when the day comes.

### Where it shows up

- **Island page**: a new "Day counter" page with a large card for your starred (★) date and up to 5 more dates below it.
- **Collapsed bar**: the day count for the starred date, such as "12d"; click it to open the Day counter page.
- **Settings → Plugins → Day counter**: add, edit and order dates, and every setting.

### How to use it

1. Open Day counter in the settings, enter a name, switch between Solar and Lunar dates (Lunar supports year, month including leap months, and day with live solar preview), pick a type (countdown or anniversary) and a repeat, and click "Add".
2. Click ★ to put a date on the large card and the collapsed bar; without a star the nearest upcoming date is shown.
3. Click the pencil to edit the name, date, type and repeat, or to pick a picture from your computer as the card background (up to 500 KB) or remove it.
4. Click ✕ to delete. With the order set to Manual, drag the handle on the left to reorder the island page.

- **Countdown**: shows "12 days left", "Today" on the day, and "3 days ago" afterwards. With a repeat it moves on to the next date instead.
- **Anniversary**: counts from that day, such as "Day 1024" (the day itself is Day 1). With a repeat it reminds you each time the day comes round and keeps counting.

**Repeat** has four choices:

- **Never** (default).
- **Yearly**: birthdays and holidays, solar or lunar.
- **Monthly**: on the day of the date you pick, such as a card payment on the 5th. For the 29th, 30th and 31st, months without that day use their last day: the 31st becomes February 28 (29 in leap years) and goes back to the 31st in March. Solar dates only.
- **Weekly**: on one or more days, such as Monday and Friday, counting from the date you pick. Solar dates only.

### Settings

**Dates**

- Date list: add, edit, delete, drag to reorder, ★ star, background picture. Up to 200; you are told when the list is full.

**Display**

- **Order**: by date (default, nearest first) or manual.
- **Rows on the island page**: card only, 3, 5 (default) or 10.
- **Dates that have passed**: show "3 days ago" (default), hide, or dim.
- **Show the date on the island page**: off by default.

**Reminders**

- **Remind me on the day**: on by default.
- **Remind me in advance**: off by default; **days in advance**: 1 (default), 3 or 7.
- Reminders pop up on the island after 9:00, at most once a day for each date. When a weekly date is due today and the advance reminder for its next day falls on today too, only today's is shown.

**Collapsed bar**

- **Show on the collapsed bar**: on by default.
- **Which date**: the ★ date (default; the nearest one when nothing is starred) or the nearest date.
- **Bar style**: "12d" (default), icon + 12d, or name + 12d.

### Cost and data

- No network access, and it doesn't read any of your other data; dates, pictures and settings are stored only in the plugin's data folder on your computer.
- In the background it checks once a minute whether a reminder is due; background pictures are read only when the island shows the card.
- If you go back to 1.4.3 or earlier, monthly and weekly dates are kept but treated as dates that don't repeat. After the older version saves anything, the repeat is lost and has to be picked again when you update.

---

## 给开发者 · For developers

- 插槽：`island.page/v1`、`island.collapsed/v1`、`settings.section/v1`；可选服务 `messages/v1`（提醒）
- 在本目录 `pnpm build` 构建、`pnpm dev` 调试；写插件看[插件文档](https://github.com/TixXin/fuyu/blob/main/docs/plugins/README.md)。
