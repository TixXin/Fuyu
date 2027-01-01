# 更新记录 · Changelog

## 1.4.0

- 新增「稿纸」分类：一行写一条算式（如 `10+12-2*3/1`），右边实时出结果，点结果就复制；`ans` 是上面一行的结果，行尾写不写 `=` 都行。写过的内容会留着，原来的「计算」页不变。

- Added a Paper category: write one sum per line (such as `10+12-2*3/1`) and the results appear next to them as you type; click a result to copy it. `ans` is the result above, and a trailing `=` is fine. What you wrote is kept, and the Calc page is unchanged.

## 1.3.8

- 修复：文件一时读不出或损坏时，你的计算记录会在下次保存时丢掉；现在读不出就不写，坏了会留底，有备份就从备份恢复。
- 修复：靠代理上网时取不到汇率；现在按浮屿里设置的代理联网，一个地址 10 秒没回应就换备用地址。
- 停手半秒后保存；一直输入时最多 2 秒也会存一次，不会误报没存上。

- Fixed: your calculation history could be lost on the next save when the file couldn't be read or was damaged. An unreadable file is now left alone, and a damaged one is kept aside and restored from the backup if there is one.
- Fixed: exchange rates could not be loaded when you need a proxy to get online. Requests now use the proxy set in Fuyu, and the backup source is tried when one does not answer within 10 seconds.
- Changes are saved half a second after you stop typing, and at least every 2 seconds while you keep typing, so no false error appears.

## 1.3.7

- 固定在统一搜索里的计算结果，重启后点击也能复制。

- A result pinned in search can be copied again after a restart.

## 1.3.6

- 设置了「打开时显示」某一类时，在页面上输入第一个字不再跳回上次的分类。
- 超过 10 位的整数不再被四舍五入；很小的结果保留完整精度；`ans` 用完整精度参与计算。
- 换算里的 `seconds`、`hours`、`ounces`、`metres`、`feet` 等英文单位按日常含义识别，不再认成「米 / 秒」之类的单位。
- 算式支持 `√9`、`1,234+1`、`(1+2)x3`；`1.2.3`、`1 000` 这类写错的数会提示错误，不再算出奇怪的结果；`sin(180)`、`0.1+0.2-0.3` 得 0。
- 人民币大写按分正确四舍五入，不再出现「负零元整」；点历史记录会还原完整的算式。

- With "Open on" set to a fixed category, typing no longer jumps back to the last category you used.
- Whole numbers over 10 digits are no longer rounded, small results keep their precision, and `ans` is used at full precision.
- Unit words such as `seconds`, `hours`, `ounces`, `metres` and `feet` now mean the everyday unit instead of, say, metres per second.
- Expressions accept `√9`, `1,234+1` and `(1+2)x3`; mistyped numbers such as `1.2.3` or `1 000` are reported instead of giving an odd result; `sin(180)` and `0.1+0.2-0.3` give 0.
- RMB in words rounds to the fen correctly and never says minus zero; picking a history entry restores the whole expression.

## 1.3.5

- 保存偏好与设置时改为经临时文件原子替换写入 `prefs.json`；写入失败时不再静默吞掉错误，会回滚界面改动并在设置页显示具体原因。

- Write `prefs.json` atomically via a temporary file and surface write failures in the settings UI with optimistic state rollback instead of silently swallowing errors.

## 1.3.4

- 岛上子组件改传 `ctx.host` 而非 Cordis `ctx` Proxy，避免 React 检查组件 props 时触发 `without inject` 报错。

- Pass `ctx.host` instead of the Cordis `ctx` proxy as a React prop to island subcomponents so React prop inspection never triggers a `without inject` error.

## 1.3.3

- 改为按需激活并在闲置 15 分钟后休眠（`activation: ["extends:search/v1", "command:open"]`、`idleUnload: "15m"`）：仅在统一搜索计算、命令触发或打开岛页时唤醒，闲置后释放宿主内存。
- 需要浮屿 0.3.18-beta.1 或更新的版本，更早的浮屿继续用上一版。

- Switched to on-demand activation with 15-minute idle unload (`activation: ["extends:search/v1", "command:open"]`, `idleUnload: "15m"`): wakes on unified search calculations, commands, or opening the island page, and frees host memory when idle.
- Needs Fuyu 0.3.18-beta.1 or later; older Fuyu stays on the previous version.

## 1.3.2

- 刚装好、还没存下汇率时，在统一搜索里输入 `100 usd to cny` 这类汇率换算会先等这次汇率取回来再给结果，不再第一次只显示兜底项；取不到时照旧不出结果。

- Currency conversions in unified search, such as `100 usd to cny`, now wait for the first exchange-rate download when none are saved yet, instead of showing only the fallback rows the first time; if the rates cannot be fetched there is still no answer.

## 1.3.1

- 适配展开面板统一布局与无滚动条规范：页面撑满面板高度、固定顶栏并由主内容区自适应剩余空间，不再写死列表高度、不再出现双重滚动或原生滚动条。

- Adopted the unified island panel layout and no-scrollbar design spec: the page fills the panel height with a pinned header and a flexible scroll area, eliminating hardcoded list max-heights, double scrollbars, and visible native scrollbars.

## 1.3.0

- 汇率请求新增开源 CDN 备用源（jsDelivr 托管的 `@fawazahmed0/currency-api`，覆盖全部内置 30 种常用货币）：主源 `open.er-api.com` 连不上或返回异常时自动切换获取，不再在首次使用时无结果。

- Added an open-source CDN fallback for exchange rates (`@fawazahmed0/currency-api` on jsDelivr, covering all 30 built-in currencies): when `open.er-api.com` is unreachable or returns an error, rates automatically fall back to the CDN mirror.

## 1.2.1

- 界面语言改跟浮屿的 设置 → 通用 → 界面语言 走，不再跟系统语言；在设置里切换后，已打开的页面不用重启就跟着变。浮屿 0.3.14 以前的版本照旧按系统语言显示。

- The interface language now follows Fuyu's Settings → General → Interface language instead of the system language, and open pages switch as soon as you change it. Fuyu versions before 0.3.14 keep using the system language.

## 1.2.0

计算进了浮屿的统一搜索。

- 在统一搜索（默认 Ctrl+Alt+Space，Mac 上是 ⌃⌥⌘Space）里直接输入算式或换算，如 `(3+4)*2`、`5 英尺换成米`、`100 usd to cny`，结果排在最前，回车复制数字。
- 汇率用的还是计算器存下的那份，过期了会在后台更新；只写一个数字或不含运算的文字时不出结果。
- 需要带统一搜索的浮屿，旧版本里照常只有计算器页面。

Calculations are now in Fuyu's unified search.

- Type a sum or a conversion in the unified search (Ctrl+Alt+Space by default, ⌃⌥⌘Space on the Mac), such as `(3+4)*2`, `5 ft to m` or `100 usd to cny`; the answer comes first and Enter copies the number.
- Exchange rates come from the calculator's saved copy and refresh in the background when old; a plain number or words without a sum give no answer.
- Needs a Fuyu with unified search; older versions keep just the calculator page.

## 1.1.0

- 计算页加了小键盘，光标在哪就插到哪；回车后结果留在输入框里接着算，`ans` 是上一个结果，↑ ↓ 翻历史，Esc 清空。设置里可以关掉小键盘。
- 计算页能直接换算：「5 km to mi」「100 美元换成人民币」「3 斤是多少公斤」「37℃ to ℉」。
- 百分号按计算器的习惯算：`100+10%` 是 110，`100-10%` 是 90。
- 各分类的输入框都能填算式，旁边显示算出的值；填错了框会变红。
- 换算结果旁边多了一个按钮，点它把这一行设为起点接着换算。
- 新增角度、压强、能量、功率四类单位。
- 日期页新增「年龄」：周岁、虚岁、农历生日、生肖、星座、已出生天数和离下次生日还有几天；日期框旁边加了「今天」。
- 左边的分类排成两列，一屏放下不用滚动；选中的分类改成浅底加强调色文字；滚动条改细，只在鼠标移上去时出现。
- 分类之间可以用方向键切换，切换后光标直接落在第一个输入框。

- The calc page has a keypad that types at the caret. Enter keeps the result in the box to go on with, `ans` is the last result, ↑ ↓ go through the history and Esc clears. The keypad can be turned off in settings.
- The calc page converts directly: "5 km to mi", "100 usd to cny", "3 jin in kg", "37℃ to ℉".
- Percent works like a desk calculator: `100+10%` is 110 and `100-10%` is 90.
- Every number field takes an expression and shows what it works out to; a field that can't be worked out turns red.
- Each conversion row has a button that makes that row the new starting value.
- New angle, pressure, energy and power categories.
- The date page has an Age mode: full years, East Asian age, lunar birthday, zodiac animal, star sign, days lived and days to the next birthday. Date fields have a Today button.
- The categories sit in two columns that fit without scrolling; the selected one has a light background and accent text; scrollbars are thin and only show on hover.
- Arrow keys move between categories, and the first field gets the focus after a switch.

## 1.0.0

第一版。

- 岛上新增「全能计算器」页面，左边选分类、右边算：算式、汇率、长度、面积、体积、重量、温度、速度、时间、数据大小、日期、进制、大写数字、个税、房贷、亲戚称呼、BMI。
- 汇率来自 open.er-api.com，默认每 6 小时最多取一次，离线时用上次取到的。
- 上次打开的分类、选的单位和填过的数都会记住。
- 设置里可以选显示哪些分类、打开时显示哪一类、有效数字、汇率更新间隔和五险一金估算比例。

First release.

- A new Calculator page on the island: pick a category on the left and work it out on the right — expressions, exchange rates, length, area, volume, weight, temperature, speed, time, data size, dates, number bases, Chinese numerals, income tax, mortgages, kinship terms and BMI.
- Exchange rates come from open.er-api.com, fetched at most every 6 hours by default; offline, the last rates are used.
- The last category, the units you picked and the numbers you typed are remembered.
- Settings choose which categories show, which one opens first, significant digits, how often rates update and the insurance estimate rate.
