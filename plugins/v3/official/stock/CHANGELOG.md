# 更新记录 · Changelog

## 1.7.0

- 「左图右表」的分时图下面新增成交量柱状图：每根柱是 5 分钟，颜色跟随你选的涨跌配色，持平是灰色；底部一行多了当天总成交量。
- 分时图的横轴固定为交易时段：A 股 09:30–15:00、港股 09:30–16:00、美股 09:30–16:00（当地时间），午休并在一起。盘中走势只画到当前时间，不再拉满整张图。
- 鼠标停在分时图上时，同时显示时间和那 5 分钟的成交量。

- Added volume bars under the intraday chart in the Split chart layout: each bar covers 5 minutes and follows your up and down colors, with grey for no change. The bottom row now shows the day's total volume.
- The intraday chart now has a fixed time axis for the trading day: 09:30–15:00 for A-shares, 09:30–16:00 for Hong Kong and 09:30–16:00 for the US (local time), with the lunch break folded. During the day the line stops at the current time instead of stretching across the chart.
- Hovering the intraday chart also shows the time and the volume of that 5-minute bar.

## 1.6.5

- 修复：文件一时读不出或损坏时，你的自选股会在下次保存时丢掉；现在读不出就不写，坏了会留底，有备份就从备份恢复。
- 「载入示例」不会再盖掉刚读回来的内容。

- Fixed: your watchlist could be lost on the next save when the file couldn't be read or was damaged. An unreadable file is now left alone, and a damaged one is kept aside and restored from the backup if there is one.
- “Load sample” no longer replaces what was just read back.

## 1.6.4

- 修复断网、停牌或刚开盘拿不到走势图时，岛上页面和小组件不停重复请求行情接口的问题；现在每次行情更新后只再试一次。
- 修复行情正在刷新时添加的股票一直显示「--」、收盘后要等到下次开盘才有价格的问题。
- 修复收盘后那次刷新失败（或开机时没网）时，旧价格要停留最多 6 小时的问题：失败后按 1 到 10 分钟的间隔重试。

- Fixed the island page and widget requesting the intraday chart over and over when it was unavailable (offline, suspended stock or right after the open); it is now tried once per quote update.
- Fixed a stock added while quotes were refreshing showing "--" until the next refresh, which after the close meant the next open.
- Fixed old prices staying for up to 6 hours when the refresh after the close failed or Fuyu started offline: a failed refresh is now retried every 1 to 10 minutes.

## 1.6.3

- 修复在较旧版本浮屿上因打包了新版宿主导出而无法启动的问题。

- Fixed startup failures on older Fuyu versions caused by statically importing newer host service exports.

## 1.6.2

- 不在收起条显示时，行情收起条组件不再轮换计时。

- The collapsed bar chip no longer runs its rotation timer while it is not shown in the bar.

## 1.6.1

- 保存自选股与显示设置时改为经临时文件原子替换写入 `config.json`；写入失败时不再静默吞掉错误或改动当前设置，并将原因返回给界面展示。

- Write `config.json` atomically via a temporary file and surface watchlist/settings write failures to the UI without mutating active settings instead of silently swallowing errors.

## 1.6.0

- 对外开放只读自选股数据服务 `fuyu.stock/v1`（`watchlist`、`quotes` 与 `changed` 事件）：其他插件、桌面组件和手机端可通过 `inject.optional: ["fuyu.stock/v1"]` 直接复用你在岛上配置好的自选列表、涨跌配色与最新行情，避免重复配置和重复请求行情接口。

- Exposed read-only stock watchlist data service `fuyu.stock/v1` (`watchlist`, `quotes`, and `changed` event) so third-party plugins, desktop widgets, and mobile companions can reuse your configured watchlist, color scheme, and latest quotes via `inject.optional: ["fuyu.stock/v1"]` without duplicating setup or API requests.

## 1.5.1

- 适配展开面板统一布局与无滚动条规范：页面撑满面板高度、固定顶栏并由主内容区自适应剩余空间，不再写死列表高度、不再出现双重滚动或原生滚动条。

- Adopted the unified island panel layout and no-scrollbar design spec: the page fills the panel height with a pinned header and a flexible scroll area, eliminating hardcoded list max-heights, double scrollbars, and visible native scrollbars.

## 1.5.0

- 岛上「自选股」页顶栏新增常驻视图胶囊，可直接就地切换 5 套页面布局（左图右表 / 瓷砖网格 / 顶栏双列 / 终端表格 / 极简竖卡）与涨跌颜色（红涨绿跌 / 绿涨红跌），无需进设置窗口；支持非默认状态提示点、窄岛自动收起为图标 + 箭头、深浅色主题与完整键盘操作。

- Added a persistent view pill in the Stocks island page header to switch all 5 layouts (Split chart, Tile grid, Strip & 2-col, Data table, Minimal cards) and up/down color schemes (Red up / Green up) right in place without opening Settings, with an active non-default dot, narrow-width icon collapse, dark/light theme tokens, and full keyboard navigation.

## 1.4.0

- 支持添加到首页组件（`island.widget/v1`）：可在岛上自定义面板（「Fuyu」页面）与「设置 → 岛屿布局 → 展开的面板」中添加自选股小组件，支持 1×1（首只现价与涨跌幅）、2×1（首只行情 + 侧栏速览或分时曲线）、4×1（首只分时 + 多只行情卡）和 2×2（自选列表与涨跌统计）及自由缩放排版，遵循红涨绿跌 / 绿涨红跌与中英文切换，点击可打开自选股页。

- Added home panel widget support (`island.widget/v1`): Stocks can now be added to the island's custom panel ("Fuyu" page) and Settings → Island layout → Expanded panel in 1×1, 2×1, 4×1 and 2×2 sizes with adaptive free-resize layouts, intraday sparklines, color-scheme and bilingual support, and click-to-open navigation.

## 1.3.1

- 界面语言改跟浮屿的 设置 → 通用 → 界面语言 走，不再跟系统语言；在设置里切换后，已打开的页面不用重启就跟着变。浮屿 0.3.14 以前的版本照旧按系统语言显示。

- The interface language now follows Fuyu's Settings → General → Interface language instead of the system language, and open pages switch as soon as you change it. Fuyu versions before 0.3.14 keep using the system language.

## 1.3.0

- 新增 5 套可切换的岛页布局（默认「左图右表」，可在设置 → 插件 → 自选股 → 外观与布局里自由切换）：左图右表（分时看板）、瓷砖网格（3×2）、顶栏双列（置顶条 + 双栏列表 + 底部开高低收）、终端表格（含市场筛选与日内振幅滑轨）、极简竖卡（4 联大数字曲线卡）。
- 「左图右表」分时图支持鼠标悬停十字线查看任意节点价格与涨跌幅；首次安装示例自选股扩至 6 只（补入宁德时代），各布局比例更均衡。

- Added 5 switchable island layouts in Settings → Plugins → Stocks → Appearance (defaulting to Split chart): Split chart (Master-Detail), Tile grid (3×2), Strip & 2-col (top highlight strip + 2-column list + OHLC footer), Data table (with market filters and intraday range track), and Minimal cards (4-up area-chart cards with pager).
- Added hover crosshair & price readout on the Split chart intraday curve, and expanded the default sample watchlist to 6 items for balanced grids.

## 1.2.0

- 重做宽岛布局为「左图右表」分时看板（对标 Apple Stocks 与桌面迷你看盘，适配窄屏自动堆叠）：左侧展示选中股票的大号现价、实时分时折线渐变面积图、昨收虚线基准线与今开/最高/最低/昨收指标，右侧展示高密度自选列表与行内微型走势线，点击任意一只实时切换左侧分时。
- 示例模式提示收进右侧紧凑顶栏小胶囊，不再占用整行高度，一屏可直接看全 5 只以上自选股。
- 分时数据双源接入腾讯（`web.ifzq.gtimg.cn`）与东方财富（`push2.eastmoney.com`），覆盖 A 股、港股、美股与指数。

- Redesigned the wide island layout into a Master-Detail intraday dashboard (with automatic narrow-width stacking): a focused left card with hero price, real intraday area sparkline, dashed previous-close baseline, and Open/High/Low/Prev metrics, paired with a dense right watchlist featuring inline mini sparklines; click any stock to inspect its intraday curve.
- Compacted the sample watchlist hint into an inline header pill so 5+ stocks fit cleanly in one viewport.
- Added dual-source intraday trends from Tencent (`web.ifzq.gtimg.cn`) and Eastmoney (`push2.eastmoney.com`) across A-share, HK, US stocks, and indexes.

## 1.1.0

- 首次安装自带一组示例自选股（上证指数、贵州茅台、腾讯控股、苹果、英伟达），装完即可看行情；列表为空时也支持一键载入示例。
- 岛页顶部增加快捷设置入口，示例模式下顶部展示「去自定义」横条，一键直达设置修改自选股。
- 重新设计岛页 UI：增加涨跌计数摘要、市场标签（SH / SZ / HK / US）、左侧涨跌指示条与更清晰的涨跌幅徽章，超长列表支持滚动。

- Fresh installs start with a sample watchlist (SSE Composite, Moutai, Tencent, Apple, NVIDIA); empty state also offers one-click sample restore.
- Added a quick settings button in the island header plus a "Customize" sample bar that jumps straight to settings.
- Redesigned the island UI with an up/down tally, market tags (SH / SZ / HK / US), left trend accent bars, sharper percentage pills, and scrollable overflow.

## 1.0.0

第一版。

- 设置里按代码、名称或拼音首字母搜索添加自选股，支持 A 股、港股、美股、指数和 ETF，最多 20 只；可以调整顺序、删除。
- 岛上「自选股」页列出每只的现价、涨跌额和涨跌幅，标出交易中 / 已休市和更新时间；悬停看行情时间。
- 收起条显示自选股（默认开，有自选股才出现）：轮流显示（每只停留 3 / 5 / 8 / 10 秒）或只显示第一只，可以同时显示现价；点一下打开自选股页。
- 涨跌颜色可选红涨绿跌（默认）或绿涨红跌。
- 只在自选股所在市场的交易时段刷新（默认 30 秒一次，可选 15 秒到 5 分钟），全部休市时不联网，到下一个开盘时间再醒；节假日按行情时间判断休市后改成 30 分钟查一次；断网时按 1、2、5、10 分钟退避，并保留上次的行情。
- 行情来自东方财富，取不到时改用腾讯。

---

## 1.0.0 (English)

First release.

- Search by code, name or pinyin initials in the settings to add stocks: A-shares, Hong Kong and US stocks, indexes and ETFs, up to 20. Reorder or remove them.
- The Stocks page on the island lists each one's price, change and percentage change, with whether the market is trading or closed and when it was last updated; hover for the quote time.
- The collapsed bar shows the watchlist (on by default, only once something is added): one after another (3 / 5 / 8 / 10 seconds each) or just the first, optionally with the price. Click it to open the Stocks page.
- Up and down colors: red up, green down (default) or green up, red down.
- Quotes refresh only while a market on the watchlist is trading (every 30 seconds by default, 15 seconds to 5 minutes). With every market closed nothing is fetched until the next open; on what looks like a holiday it checks every 30 minutes; offline it backs off to 1, 2, 5 and 10 minutes and keeps the last quotes.
- Quotes come from Eastmoney, with Tencent as the fallback.
