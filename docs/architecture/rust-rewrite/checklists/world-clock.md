---
status: active
last_reviewed: 2026-12-23
---

# 行为清单：世界时钟和收起条时钟

- 范围：官方插件 `plugins/v3/official/world-clock/`（版本 1.3.4），和主程序自带的收起条时钟（新版把两者并到一起，见 [features/productivity.md](../features/productivity.md)「3.17 世界时钟」）。
- 依据是 `9593e4851` 的代码，只写现状。没跑过任何东西；「推出来的」是照代码读出的结果，「没核实」是代码和提交里看不出来的。
- 路径缩写：`W/` = `plugins/v3/official/world-clock/src/`；`B/` = `src/desktop/ui/features/system-widgets/`。
- 编号：G 是现状规则，M 是修过、必须保住的规则。
- [capture-ai-media.md](../capture-ai-media.md)「十一、系统状态」写过的不重复：时钟每个数字等宽（`75fcf7403`）。同一份里「日常」组件的 3 个城市是另一个功能，不在这里。

## 1. 设置

### 1.1 世界时钟插件

存在插件数据目录的 `world-clock.json` 里，不跨设备同步。

| 编号 | 项 | 默认 | 取值 | 代码 |
|---|---|---|---|---|
| G1 | 在岛上显示世界时钟页面 `showPage` | 开 | 开 / 关 | `W/model.ts:56-67` |
| G2 | 时间格式 `timeFormat` | 跟随系统 | `system`、`24`、`12` | `W/model.ts:13,75-80` |
| G3 | 显示秒 `showSeconds` | 关 | 开 / 关 | `W/model.ts:59` |
| G4 | 日期 `dateMode` | 只标明天 / 昨天 | `relative`、`always`、`none` | `W/model.ts:14,60` |
| G5 | 与本机的时差 `diffMode` | 快 3 小时 | `long`、`short`、`none` | `W/model.ts:15,61` |
| G6 | 昼夜图标 `showDayNight` | 开 | 开 / 关 | `W/model.ts:62` |
| G7 | 时区名和 UTC 偏移 `showTimeZone` | 关 | 开 / 关 | `W/model.ts:63` |
| G8 | 最上面显示本机时间 `showLocal` | 关 | 开 / 关 | `W/model.ts:64` |
| G9 | 收起条显示关注城市 `showInBar` | 开 | 开 / 关 | `W/model.ts:65` |
| G10 | 收起条样式 `barStyle` | 城市名 + 时间 | `name`、`code`、`time` | `W/model.ts:16,66` |

- G11 认不出的值沿用原值或默认值，不报错。`W/model.ts:108-119`
- G12 `showInBar` 关着时样式单选是灰的。`W/settings.tsx:102-105`
- G13 改设置立刻存、立刻推给所有开着的界面。`W/host.ts:57-68,112-114`

### 1.2 收起条时钟（主程序自带）

存在 `fuyu-clock-prefs`，跨设备同步，也进设置备份（`src/desktop/tauri/crates/fuyu-kernel/src/sync/settings_whitelist.json:448`、`src/desktop/ui/lib/settings-backup/backup.ts:41`）。

| 编号 | 项 | 默认 | 取值 | 代码 |
|---|---|---|---|---|
| G14 | 收起条上显示它 | **默认不显示** | 在收起条项目里开 | `src/desktop/ui/lib/settings/collapsedItems.ts:11,23` |
| G15 | `format` | `24h`（和插件的默认不同） | `system`、`24h`、`12h` | `B/clockPrefs.ts:22-28` |
| G16 | `showSeconds` | 关 | 开 / 关 | 同上 |
| G17 | `dateMode` | 不显示 | `none`、`short`（月/日两位数）、`weekday`、`dateWeekday` | `B/clockPrefs.ts:66-75` |
| G18 | `clickAction` | 打开日历页 | `calendar`、`none`（和点岛空白处一样） | `B/ClockChip.tsx:44-57` |
| G19 | `periodSize`（12 小时制里上午 / 下午多大） | 一样大 | `same`、`medium`、`small` | `B/clockPrefs.ts:11,30-42` |

- G20 语言跟浮屿（`zh` 开头用 `zh-CN`，其他 `en-US`），上午 / 下午放哪边按语言来。`B/clockPrefs.ts:53-65`
- G21 窗口看不见时停走；走秒对齐整秒，不走秒对齐整分，离边界不到 50 毫秒就跳到再下一个。`B/ClockChip.tsx:24-36`、`B/clockPrefs.ts:45-50`
- G22 项目固定宽 54。`B/ClockChip.tsx:8`

## 2. 城市

| 编号 | 规则 | 代码 |
|---|---|---|
| G23 | 第一次装：东京（关注）、伦敦、纽约。删光了就是空的，不会自己补回来 | `W/model.ts:69-73,139-142` |
| G24 | 最多 24 个。满了页面上没有「添加城市」，搜索框灰掉并写「最多添加 24 个城市」 | `W/model.ts:39`、`W/island.tsx:103`、`W/citySearch.tsx:45,59` |
| G25 | 「时区 + 英文名」都一样才算重复，重复添加什么也不做、不报错；同一时区的不同城市可以各加一次 | `W/host.ts:84`、`W/citySearch.tsx:22-23` |
| G26 | 时区名超过 64 字或系统不认就拒绝（报错原文是英文） | `W/model.ts:84-92`、`W/host.ts:78-79` |
| G27 | 中英文名最多 24 字、缩写最多 4 字；缺的按内置表补，表里没有就用时区名最后一段，缩写取前三个字母，取不出用 `CLK` | `W/model.ts:94-100`、`W/host.ts:81-83` |
| G28 | 内置 98 个城市。搜索认中文、英文、三字码、时区名，不分大小写、忽略重音和空格 `_-/`；开头匹配排前，包含其次，最后是系统支持但不在内置表里的时区 | `W/cities.ts` 的 `searchCities` |
| G29 | 不输入字时列内置表前几个：岛上 8 个，设置里 30 个。回车加第一个，Esc 或失焦收起（失焦晚 150 毫秒，好让点得中） | `W/citySearch.tsx:20,47-57` |
| G30 | 改显示名最多 24 字，清空就还原成原名 | `W/model.ts:102-106,167-174` |
| G31 | 只能有一个关注城市。一个都没标时第一个当关注城市；列表空时加的第一个自动关注 | `W/model.ts:149-153,176-183`、`W/host.ts:90` |
| G32 | 设置里拖动排序，把手上按上下键也行；松手后先按新顺序显示，2 秒内等插件确认 | `W/useDragSort.ts:5-69` |
| G33 | 岛上页面鼠标移到一行点 ✕ 直接删，不确认、不能撤销 | `W/island.tsx:64-68,95` |

## 3. 时间怎么算、怎么显示

| 编号 | 规则 | 代码 |
|---|---|---|
| G34 | 全用系统自带的时区数据（`Intl`），不联网；夏令时由它处理，每次刷新现算 | `W/clock.ts:27-50` |
| G35 | 和本机的时差按两边墙上时间相减，取到 0.25 小时；UTC 偏移取到 15 分钟 | `W/clock.ts:64-73` |
| G36 | 明天 / 昨天按两地日期比，只有「早 / 晚 / 同一天」三种结果 | `W/clock.ts:70-72` |
| G37 | 6 点到 18 点前算白天 | `W/clock.ts:73` |
| G38 | 「跟随系统」按网页引擎默认语言的习惯判断，页面加载时算一次 | `W/clock.ts:76-87`、`W/island.tsx:24` |
| G39 | 24 小时制补两位（`09:05`）；12 小时制不补（`9:05`），中文「上午 9:05」、英文「9:05 AM」 | `W/clock.ts:89-102` |
| G40 | 时差：相同写「与本机相同」（短格式也写这句）；长格式「快 / 慢 N 小时」，短格式 `+3` / `-5.5`。本机那一行不写时差 | `W/clock.ts:133-138`、`W/island.tsx:44` |
| G41 | 「总是显示」日期：中文 `11月20日 周四`，英文 `Thu, Nov 20` | `W/clock.ts:114-121` |
| G42 | 走秒时每秒刷，否则整分刷（晚 5 毫秒） | `W/clock.ts:140-143`、`W/useWorldClock.ts:36-50` |

## 4. 出现在哪

| 编号 | 位置 | 规则 | 代码 |
|---|---|---|---|
| G43 | 岛页面 | 每行：昼夜图标、名字、下面一行小字（日期 · 时差 · 时区）、时间。启动时先注册页面，读到设置说关掉再撤 | `W/island.tsx:39-71,137-149` |
| G44 | 岛页面 | 改开关马上加上或撤掉这一页 | `W/island.tsx:147-148` |
| G45 | 收起条 | 显示关注城市；没有城市但开了本机时间就显示「本机」（缩写 `LOC`）；两样都没有就整项消失 | `W/island.tsx:115-134` |
| G46 | 收起条 | 只有时间和城市，不带日期和时差；鼠标停上显示「名字 时间」；点了打开世界时钟页；可在收起条项目里隐藏 | `W/island.tsx:129-133,150-155` |
| G47 | 刘海两翼 | 只显示时间，不显示名字和缩写（`a707bc48b`） | `W/styles.css:175` |
| G48 | 桌面组件 | 本机时间（开了的话）在最上面；行数 = 高度 ÷ 40，最少 1、最多 6；尺寸 `s`、`m`、`l`、`w`，默认 `m` | `W/widgetRows.ts:3-21`、`W/desktopWidget.tsx:65-75` |
| G49 | 桌面组件 | 有昼夜图标、时差、时间；**不看** `showDayNight`、`dateMode`、`showTimeZone`；被挡住时停走 | `W/desktopWidget.tsx:32-62` |
| G50 | 别的插件 | `fuyu.world-clock/v1`：`cities()`、`focused()`、`changed`，只读，带时间格式和是否走秒 | `W/worldClockService.ts:10-69` |

没有通知、提醒和声音。

## 5. 数据和出错

- G51 `world-clock.json`：上面十个设置项加 `cities: [{id, timeZone, labelZh, labelEn, shortCode, pinned, name?}]`。`W/model.ts:3-11,37`
- G52 读写走公共的「自己的数据文件」：临时文件替换、留 `.bak`、读不出不写并每 15 秒重读、坏了改名留底并用备份。`W/host.ts:34-42`
- G53 读进来时：时区系统不认的城市丢掉、编号重复的丢掉、超过 24 个的丢掉；下一次保存就真的没了。`W/model.ts:121-155`
- G54 保存失败时当前状态不变，界面在页面或设置底部显示原因原文（`W/host.ts:57-61`、`W/useWorldClock.ts:22-31`）。数据文件读不出时是公共的中英文提示，其他多是英文系统错误。
- G55 界面只接受比手上更新的数据（按系统时间戳比）。`W/useWorldClock.ts:14,27`
- G56 睡眠醒来后到下一次定时器触发前时间可能是旧的：**没核实**（代码没有单独处理唤醒）。
- G57 Windows 和 Mac 是同一份代码，清单上两个系统都支持；差别只有刘海两翼（G47）。

## 6. 中英文

- 语言跟浮屿 设置 → 通用（`0e82db6b2`），切换后开着的界面跟着变；`zh` 开头算中文（`W/locale.ts:10-33`、`W/text.ts:107-118`）。
- 两套文案一一对应（`W/text.ts:3-105`）。不一样的意思：收起条开关中文「在收起条显示关注城市」、英文带 ★。
- 页面标题注册时给中英两份（`W/text.ts:120`）；内置城市每个都有中英名，系统时区两边都用英文。

## 7. 修过、必须保住的规则

| 编号 | 规则 | 提交 |
|---|---|---|
| M1 | 数据文件读不出或损坏时，不能在下次保存时把用户添加的城市弄丢 | `064caf606` |
| M2 | 写设置要原子替换；失败不能假装成功、不能改动当前状态，要把原因告诉界面 | `b1d0c30bd` |
| M3 | 没在收起条显示时不走秒；桌面组件被挡住、岛收起时不空转 | `da5ed897b` |
| M4 | 开了本机时间但没有别的城市时，收起条仍显示本机时间 | `ab737489e` |
| M5 | 刘海两翼只显示时间，否则放不下会被挤进「+N」 | `a707bc48b` |
| M6 | 界面语言跟浮屿走，不跟系统语言 | `0e82db6b2` |
| M7 | 12 小时制的上午 / 下午能单独调小，位置按语言来 | `32f00ddce` |

## 8. 能直接搬的现有测试

看过测试名，没逐条读，也没跑。

| 文件 | 测什么 |
|---|---|
| `tests/unit/plugin/e37-clock-plugins.test.mjs` | 时钟三类的数据模型、1.0.0 旧数据能读、排序改名关注、12/24 小时和日期时差、内置城市有效可搜、桌面组件行数 |
| `tests/unit/system/clock-prefs.test.mjs` | 收起条时钟偏好回退、对齐刷新、格式化、上午下午拆分 |
| `tests/unit/plugin/official-plugins-datadir.test.mjs` | 数据目录还不存在时能保存 |

## 9. 看着像旧版的 bug

读代码推出来的，没跑过复现；没改代码。

| 现象 | 依据 |
|---|---|
| 两地差超过 24 小时（如本机 UTC-11、城市 UTC+14）且日期差两天时，仍写「明天」 | `W/clock.ts:72` |
| 系统时间往回拨后，开着的页面、收起条和组件不再接受新数据（改了城市也不变），要重开 | `W/useWorldClock.ts:14,27` |
| 桌面组件不看昼夜图标开关；也从不显示日期，隔天的城市只看得到钟点 | `W/desktopWidget.tsx:44-57` |
| 从别的电脑带来的数据里有本机不认的时区时，城市悄悄消失且下次保存后找不回（`.bak` 只留最新一份） | `W/model.ts:124`、`packages/own-data-file/src/index.mjs:91-98` |
| `docs/architecture/contracts/storage-keys.md` 里 `fuyu-clock-prefs` 的格式没写 `periodSize`（文档漏，不是代码问题） | `docs/architecture/contracts/storage-keys.md:129` |

## 10. 没核实

- Windows 上「跟随系统」读不读用户在系统里自定义的时间格式（代码只看网页引擎的语言习惯）。
- 睡眠唤醒、手动改时区后界面多久跟上（下一次定时器会重算，间隔最长一分钟，没实测）。
- 页面关掉（`showPage` 关）时点收起条会怎样。
- 哪些地方在用 `fuyu.world-clock/v1`。
- 插件数据进不进旧版的设置备份。
