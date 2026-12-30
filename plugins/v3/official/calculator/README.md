# 全能计算器 · Calculator

[中文](#中文) · [English](#english)

## 中文

### 怎么用

展开岛屿，点页头的计算器按钮。左边选分类、右边算；结果点一下就复制。上次的分类、选的单位和填过的数都会记住。

| 分类 | 能算什么 |
|---|---|
| 计算 | 四则、括号、乘方 `^`、百分号（`100+10%` 是 110）、阶乘 `!`，`sqrt`、`sin`（角度）、`ln`、`log` 等函数；回车记进历史，结果留在框里接着算，`ans` 是上一个结果，↑ ↓ 翻历史；右边有小键盘。也能直接写「5 km to mi」「100 美元换成人民币」「3 斤是多少公斤」 |
| 稿纸 | 一行一条算式，边写边在右边出结果，点结果就复制；`ans` 是上面一行的结果，写过的内容会留着 |
| 汇率 | 30 种常用货币互换 |
| 长度、面积、体积、重量、温度、速度、时间、数据、角度、压强、能量、功率 | 公制、市制（里、亩、斤、两）、英美制，一次列出全部单位；点某一行旁边的按钮，把它设为起点接着换算 |
| 日期 | 两个日期相隔几天、几周、几个月，工作日数；某天加减若干天、工作日或月；按生日算周岁、虚岁、农历生日、生肖、星座和离下次生日几天 |
| 进制 | 2–36 进制互转，大数不丢精度 |
| 大写数字 | 人民币大写金额、中文大写 / 小写数字 |
| 个税 | 中国大陆累计预扣法：逐月个税、全年合计、年终奖单独计税和并入综合所得取低 |
| 房贷 | 商贷、公积金、组合贷，等额本息和等额本金对照 |
| 称呼 | 点「爸爸、妈妈、哥哥……」拼出关系，算出怎么称呼，也算出对方怎么叫你 |
| BMI | 中国标准或 WHO 标准，给出分档和健康体重范围 |

各分类的数字框都能填算式（如 `12*3`），旁边显示算出的值。分类之间可以用方向键切换。

命令「打开计算器」可以在浮屿的快捷键设置里绑一个键。

装了带统一搜索的浮屿时，在统一搜索（默认 Ctrl+Alt+Space，Mac 上是 ⌃⌥⌘Space）里直接写算式或换算（如 `(3+4)*2`、`5 英尺换成米`、`100 usd to cny`），结果排在最前，回车复制数字。还没存下汇率时，第一次汇率换算会等汇率取回来再出结果。

### 设置

在浮屿设置的插件页，点「全能计算器」的齿轮。

| 设置 | 默认 |
|---|---|
| 显示哪些分类 | 全部 |
| 打开页面时显示 | 上次用的分类 |
| 有效数字 | 10 位 |
| 计算页显示小键盘 | 开 |
| 汇率最多每隔多久更新 | 6 小时 |
| 五险一金估算比例（个税页留空时用） | 22.5% |

### 开销和数据来源

- 只有用到汇率时（打开汇率分类，或在计算页换算货币）才联网，优先从 [open.er-api.com](https://open.er-api.com) 取一次以美元为基准的汇率，连不上或返回异常时自动回退到 jsDelivr CDN 上的开源汇率数据（`@fawazahmed0/currency-api`），按设置的间隔缓存在插件数据目录；都取不到时用上次的，页面上写明更新时间。汇率仅供参考。
- 其他计算都在本机完成。个税按 2019 年起的综合所得税率表和每月 5000 元减除费用，房贷利率的默认值可以改，结果仅供参考。

## English

### How to use

Expand the island and click the calculator button in the header. Pick a category on the left and work it out on the right; click a result to copy it. The last category, the units you picked and the numbers you typed are remembered.

Expressions (with `^`, `%` where `100+10%` is 110, `!`, `sqrt`, `sin` in degrees, `ln`, `log` and more; Enter keeps the result to go on with, `ans` is the last result, ↑ ↓ go through the history, and there is a keypad), scratch paper (one sum per line with the results next to them as you type; click a result to copy it, `ans` is the result above, and what you wrote is kept), direct conversions typed as "5 km to mi" or "100 usd to cny", exchange rates for 30 currencies, length, area, volume, weight, temperature, speed, time, data size, angle, pressure, energy and power (metric, Chinese and imperial units; a button on each row makes it the new starting value), days between dates, date arithmetic and age (full years, East Asian age, lunar birthday, zodiac and star sign), number bases 2–36, Chinese numerals and RMB amounts in words, mainland China income tax (cumulative withholding, with the cheaper way to tax an annual bonus), mortgages (equal payments vs equal principal, commercial, housing fund or both), Chinese kinship terms both ways, and BMI by the Chinese or WHO bands.

Every number field takes an expression such as `12*3` and shows what it works out to. Arrow keys move between categories.

The "Open Calculator" command can be bound to a key in Fuyu's shortcut settings.

With a Fuyu that has unified search, type a sum or a conversion there (Ctrl+Alt+Space by default, ⌃⌥⌘Space on the Mac), such as `(3+4)*2`, `5 ft to m` or `100 usd to cny`; the answer comes first and Enter copies the number. When no rates are saved yet, the first currency conversion waits for them to download.

### Settings

On the plugin page in Fuyu's settings, click the gear next to Calculator.

| Setting | Default |
|---|---|
| Categories shown | All |
| Show when the page opens | The category used last |
| Significant digits | 10 |
| Show the keypad on the calc page | On |
| Update rates at most every | 6 hours |
| Insurance & housing fund estimate (when left blank on the tax page) | 22.5% |

### Cost and data sources

- It only goes online when rates are needed (the Currency category, or a currency conversion on the calc page): it fetches US-dollar based rates from [open.er-api.com](https://open.er-api.com), automatically falling back to the open-source `@fawazahmed0/currency-api` mirror on `cdn.jsdelivr.net` if the primary source fails, and keeps them in the plugin's data folder for the interval you set. When neither can be reached, it uses the last saved rates and shows when they are from. Rates are for reference only.
- Everything else is worked out on your computer. Income tax uses the 2019 comprehensive income brackets and the ¥5,000 monthly deduction; mortgage rates have editable defaults. Results are for reference only.
