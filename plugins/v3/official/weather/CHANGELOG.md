# 更新记录 · Changelog

## 1.10.5

- 修复：搜索城市时有一家搜索服务连不上，另一家查到了结果也用不上，最后只说「天气插件没有回应」。现在一家查到就很快列出来，不再一直等另一家。
- 修复：定位时第一个服务连不上就一直等。现在很快换到备用服务，还是不行就写明是没连上、被拦下还是服务出错。
- 搜索和定位最多等 7 秒左右；有一家没连上、另一家没查到时，也会写明，不再只说没找到。
- 网络慢、刷新或换数据源超过 10 秒时，继续显示正在获取，不再说「天气插件没有回应」。

- Fixed: when one city search service couldn't be reached, the results from the other one were lost and settings only said the plugin didn't answer. Cities now show up soon after either service finds them.
- Fixed: Locate kept waiting when the first lookup service couldn't be reached. It now moves on to the backup quickly, and says whether the services couldn't be reached, were blocked or had a problem.
- Search and Locate wait about 7 seconds at most. If one search service can't be reached and the other finds nothing, the message says so instead of just "no matching cities".
- When a refresh or a source change takes longer than 10 seconds, the page keeps showing that it is loading instead of saying the plugin didn't answer.

## 1.10.4

- 修复：文件一时读不出或损坏时，你添加的城市会在下次保存时丢掉；现在读不出就不写，坏了会留底，有备份就从备份恢复。
- 「载入示例城市」不会再盖掉刚读回来的内容。
- 城市或设置没存上时，写明没有保存和原因，画面也回到原来的，不再说「天气插件没有回应」。

- Fixed: the cities you added could be lost on the next save when the file couldn't be read or was damaged. An unreadable file is now left alone, and a damaged one is kept aside and restored from the backup if there is one.
- “Load sample” no longer replaces what was just read back.
- When a city or setting can't be saved, the page says so and why, and shows what is really saved, instead of saying the plugin didn't answer.

## 1.10.3

- 取不到天气时分清原因：没连上网、连不上数据源、联网被浮屿拦下、数据源出错，各有一句短说明和下一步。天气页、天气卡片和设置里写的一样。
- 设置里搜索城市失败时，也写明同样的原因，不再显示英文报错。
- 自动换源全部失败时，鼠标停在提示上能看到每个数据源各自是怎么失败的。

- When the weather can't be fetched, the plugin now says why: no connection, the source can't be reached, the request was blocked by Fuyu, or the source had a problem. The Weather page, the card and settings use the same wording, with what to do next.
- City search in settings gives the same reasons instead of a raw error.
- When every source fails, hover over the message to see how each one failed.

## 1.10.2

- 桌面和面板上的天气卡片取不到数据时，写明「没能获取天气」并给「重试」，不再一直显示「正在获取天气…」；城市查不到时给「更换城市」。
- 取天气失败后，1、2、5 分钟后各自动再试一次，之后每 10 分钟一次，网络恢复后不用等下一次定时刷新。
- 正在刷新时再点刷新，不再重复发起请求。

- The weather card on the desktop and in panels now says when it couldn't get the weather and offers Retry, instead of showing "Fetching weather…" forever. If the city can't be found it offers Change city.
- After a failed update the plugin tries again by itself after 1, 2 and 5 minutes, then every 10 minutes, instead of waiting for the next scheduled refresh.
- Refreshing again while a refresh is running no longer sends the requests twice.

## 1.10.1

- 修复天气来自 wttr.in 时把世界协调时当成当地时间的问题：逐小时预报的起点、昼夜图标和下雨提醒都会差几个小时。
- 修复挪威气象局的数据在成都、西安、乌鲁木齐等偏西城市比北京时间早 1 到 3 小时的问题。
- 修复中央气象台来源下，下雨提醒按最多晚了一小时的发布时间算提前量，提醒来得太晚或不提醒的问题。
- 修复断网过夜后，把昨天的预报标成「今天」、逐小时还列着已经过去的钟点的问题；过期的日子和钟点不再显示。
- 修复下雨或恶劣天气提醒发不出去时，刚取到的天气被标成「没连上网」的问题。

- Fixed weather from wttr.in using UTC as the local time, which shifted the hourly forecast, the day/night icon and rain alerts by several hours.
- Fixed MET Norway times running 1 to 3 hours behind Beijing time for western Chinese cities such as Chengdu, Xi'an and Urumqi.
- Fixed late or missing rain alerts with the China NMC source: the lead time was counted from the report time, which can be up to an hour old.
- Fixed yesterday's forecast being labelled "Today" and past hours still being listed after going offline overnight; days and hours that are over are no longer shown.
- Fixed fresh weather being marked as offline when a rain or severe-weather notice could not be shown.

## 1.10.0

- 支持 macOS 原生桌面小组件表面（`macos-widget`）：主城市实时温度、天气、逐小时时间线快照与「立即刷新」动作按钮同步至浮屿 WidgetKit 原生小组件。

- Added macOS native WidgetKit surface (`macos-widget`) support: syncs the primary city's current conditions, hourly timeline snapshots, and an interactive "Refresh" button to the Fuyu WidgetKit extension.

## 1.9.2

- 修复在较旧版本浮屿上因打包了新版宿主导出而无法启动的问题。

- Fixed startup failures on older Fuyu versions caused by statically importing newer host service exports.

## 1.9.1

- 修复并发刷新时降雨与极端天气提醒可能在静默窗口落盘前重复推送的问题。

- Fixed a race where concurrent weather refreshes could emit duplicate rain or severe-weather alerts before the cool-down timestamp was saved.

## 1.9.0

- 上手机：装了「手机远控」并配对手机后，手机的「电脑」页多一张天气卡片，显示首选城市的温度、天气和体感温度。默认关，要在电脑上「手机远控」插件详情的「哪些插件能上手机」里打开天气的只读档。

- On the phone: with Phone remote installed and a phone paired, the phone's Computer page shows a weather card with the main city's temperature, conditions and feels-like temperature. Off until you turn on the read level for Weather under **Plugins on the phone** in Phone remote's details on the computer.

## 1.8.1

- 适配展开面板统一布局与无滚动条规范：宽面板改用左右两栏一屏呈现当前天气、逐小时与未来预报，窄面板自动切单栏静默滚动，不再显示原生滚动条。

- Adopted the unified island panel layout and no-scrollbar design spec: wide panels display current conditions, hourly strip, and daily forecast side by side in a single viewport, while narrow panels stack cleanly with silent scrolling and no native scrollbars.

## 1.8.0

- 对外开放只读天气数据服务 `fuyu.weather/v1`（`current`、`forecast`、`location` 与 `changed` 事件）：其他插件和桌面小组件（例如自定义时钟天气组件）可通过 `inject.optional: ["fuyu.weather/v1"]` 直接复用你在岛上配置好的城市与实时天气数据，无需重复配置城市或重复请求天气接口。
- 清单声明 `kind: "hybrid"` 与 `desktopWidgets` 元数据，现同时出现在插件市场的「岛插件」与「桌面组件」分栏，安装后可一键添加到桌面。
- 需要浮屿 0.3.17 或更新（测试版从 0.3.17-beta.1 起）。

- Exposed read-only weather data service `fuyu.weather/v1` (`current`, `forecast`, `location`, and `changed` event) so third-party plugins and desktop widgets (such as custom clock+weather cards) can reuse your configured city and live weather data via `inject.optional: ["fuyu.weather/v1"]` without duplicating city setup or API requests.
- Declared `kind: "hybrid"` and `desktopWidgets` metadata so the plugin appears in both the Island Plugins and Desktop Widgets market views and can be pinned to the desktop right away.
- Needs Fuyu 0.3.17 or later (0.3.17-beta.1 or later for betas).

## 1.7.0

- 设置页新增「定位」按钮：点击后通过免费 HTTPS 接口 `ipwho.is`（失败自动回退 `get.geojs.io`）按当前网络 IP 一键定位并添加当前城市；不点不联网，失败时柔和提示且不影响手动搜索。
- 每日预报的温度范围条上，在「今天」一行加入当前实时温度白点（岛页与大尺寸面板组件同步显示），位置按整段预报温差刻度对齐。
- 岛上页面设置新增「预报天数」，支持在 7 天（默认）与 15 天之间切换；Open-Meteo 单次请求直接返回 15 天（自动模式下国内中央气象台也会复用同一次 Open-Meteo 补齐第 8–15 天），切回 7 天与离线切换 °C / °F 均直接复用本地缓存，不改变缓存过期策略。

- Added a "Locate" button in Settings: clicking it detects and adds your approximate city via free HTTPS IP geolocation (`ipwho.is`, falling back to `get.geojs.io`); it never calls out unless clicked, and fails gracefully without affecting manual search.
- Added a current-temperature white dot on the "Today" row's temperature range bar (in both the island page and tall panel widget), aligned to the full displayed forecast temperature range.
- Added a "Daily forecast" setting (7 days default / 15 days): Open-Meteo fetches 15 days in a single request (and Auto mode in China fills days 8–15 from the same Open-Meteo pass), while switching back to 7 days and offline °C / °F toggles reuse cached data without changing cache expiration.

## 1.6.0

- 设置里的勾选框换成开关，城市搜索框、搜索按钮、候选城市和已保存的城市换成浮屿统一的输入框、按钮和列表行，数据源、刷新间隔等下拉框和温度单位等分段选择也换成浮屿统一的样式，打拼音时照旧等选完字再搜，读屏能念出「设为主城市」「移除城市」这两个图标按钮；天气页的「还没有设置城市」和「正在获取」换成浮屿统一的空状态和加载圈。深色、浅色岛上都按主题配色，键盘能走到每个控件。设置项和行为都没变。
- 需要浮屿 0.3.16 或更新（测试版从 0.3.16-beta.2 起）。

- The settings' checkboxes are now switches, and the city search field, search button, city candidates and saved cities use Fuyu's shared field, buttons and list rows, and the drop-downs (data source, refresh interval...) and segmented choices (temperature unit...) use Fuyu's shared styles too; a search still waits until pinyin input is finished, and screen readers name the "Set as primary" and "Remove city" icon buttons; the Weather page's "No city yet" and "Fetching weather" use Fuyu's shared empty state and spinner. They follow the dark and light island themes and every control can be reached with the keyboard. The settings themselves and how they work are unchanged.
- Needs Fuyu 0.3.16 or later (0.3.16-beta.2 or later for betas).

## 1.5.2

- 修复「未来 7 天」第 2 天起显示「晴 0°/0°」：Open-Meteo 中国气象局模式现在只给头一两天的数据，缺的天改用 Open-Meteo 默认模式补上；补不上时只显示有数据的那几天，不再把空数据当成 0° 和晴。当前温度没有数据时换下一个数据源，收起条和刘海不会显示假的 0°。

- Fixed days 2–7 of the forecast showing "Clear 0°/0°": Open-Meteo's China Meteorological Administration model now only returns the first day or two, so the missing days are filled from Open-Meteo's default model; if that fails, only the days with data are shown instead of treating missing data as 0° and clear. When the current temperature is missing, the next data source is used, so the bar and notch no longer show a fake 0°.

## 1.5.1

- 界面语言改跟浮屿的 设置 → 通用 → 界面语言 走，不再跟系统语言；在设置里切换后，已打开的页面不用重启就跟着变。浮屿 0.3.14 以前的版本照旧按系统语言显示。

- The interface language now follows Fuyu's Settings → General → Interface language instead of the system language, and open pages switch as soon as you change it. Fuyu versions before 0.3.14 keep using the system language.

## 1.5.0

- 首次安装自带示例城市（中文为杭州，英文为旧金山），装完即看天气；在设置里添加第一个城市时自动替换示例城市，清空后支持一键恢复示例。
- 岛页顶部新增快捷设置入口，并在示例城市模式下显示「更换城市」快捷横条，一键直达设置管理城市。

- Fresh installs start with a sample city (Hangzhou in Chinese, San Francisco in English); adding your first city replaces the sample automatically, and the empty state can restore the sample in one click.
- Added a quick settings button in the island header and a "Change city" banner while viewing the sample city.

## 1.4.0

多免费数据源切换与自动故障切换，补齐中国县区地名搜索并修复设置页输入卡死。

- **双源地名搜索**：新增 OpenStreetMap Photon（`photon.komoot.io`）与 Open-Meteo Geocoding 并行合并去重，解决「镇远」等中国县区在单源里搜不到或错匹配到同名小地名的问题。
- **5 个免费免 Key 天气源，支持手动切换与自动切换**：接入中央气象台（中国官方地面实况）、Open-Meteo（全球）、Open-Meteo（中国气象局模式）、MET Norway（挪威气象局）和 wttr.in；默认「自动选择」（国内优先中央气象台实况并融合逐小时预报，海外优先 Open-Meteo），开启「失败时自动切换备用源」（默认开）后单源异常自动降级，并在天气页底部标注实际生效的数据源。
- **修复设置页输入卡死**：不再把 Cordis `ctx` 作为 React prop 传递，窗口侧防抖与重试改用受控清理的浏览器定时器并支持中文输入法组合态。

Multiple free no-key weather sources with manual and automatic failover, dual geocoding for Chinese counties, and a settings input freeze fix.

- **Dual geocoding**: queries OpenStreetMap Photon (`photon.komoot.io`) and Open-Meteo together, fixing missing Chinese counties and same-name mismatches.
- **5 free no-key weather sources**: adds NMC China (official ground stations), Open-Meteo (global), Open-Meteo (CMA model), MET Norway, and wttr.in, with Auto mode (NMC in China with merged hourly data, Open-Meteo globally), automatic fallback on failure (on by default), and active-source display in the page footer.
- **Fix settings freeze**: stop passing Cordis `ctx` as a React prop, replace host-only `ctx.setTimeout` in window hooks, and guard IME composition during city search.

## 1.3.0

补齐城市搜索候选、多城市切换、极端天气提醒、可选空气质量与日出日落/紫外线，并打磨页面、面板组件和刘海表现。

- **城市候选选择与核对**：设置里搜索城市后列出「城市 · 省/州 · 国家」候选列表，点选即记住精确坐标，避免同名城市选错；已保存城市显示位置核对行。
- **多城市收藏与切换**：最多保存 8 个城市，可在设置里用星标指定主城市（用于收起条、面板组件和提醒），在岛上天气页顶部一键切换查看。
- **极端天气提醒**：新增极端天气开关（默认关），覆盖当前及未来 6 小时内的雷暴/冰雹、冻雨、暴雪、强降雨和 8 级以上大风，共用静默时段且同类型 6 小时内不重复提醒。
- **可选日出日落 / 紫外线与空气质量（AQI）**：岛页设置新增「日出日落与紫外线」和「空气质量（AQI）」（均默认关，关闭空气质量时不请求空气质量接口）。
- **页面、小组件与刘海打磨**：主卡片补充今日最高/最低温，未来 7 天加入温度区间条，天气图标增加适配深浅主题的语义点缀色；面板小组件新增 4×1 宽条布局、支持点击打开天气页或去设置、宽/大尺寸展示更完整；刘海两翼里「天气 + 温度」自动收敛为「图标 + 温度」。
- **底层与文档**：改走受控 `ctx.http.fetch` 并加入 12 秒请求超时；离线切换 °C / °F 就地换算不丢缓存；补齐 README 的面板小组件与新设置说明。老版本配置无损迁移。

City search candidates, multi-city switching, severe weather alerts, optional AQI and sunrise/sunset/UV, plus page, widget and notch polish.

- **City candidate search and verification**: search results list "City · Region · Country" candidates and save exact coordinates so same-name cities aren't mixed up; saved cities show a verification line.
- **Multi-city list and switching**: save up to 8 cities, star a primary city for the collapsed bar, panel widget and alerts, and switch cities from the top of the Weather page.
- **Severe weather alerts**: new opt-in alert (off by default) for thunderstorms/hail, freezing rain, heavy snow, heavy rain and Force 8+ winds now or in the next 6 hours, sharing quiet hours with a 6-hour per-hazard cool-down.
- **Optional sunrise/sunset, UV and AQI**: new toggles (off by default) for sunrise, sunset & UV index and US AQI; the air-quality endpoint is not called while AQI is off.
- **Page, widget and notch polish**: today's high/low in the hero, 7-day temperature range bars, theme-aware weather icon tints; panel widget adds 4×1 wide strip layout, click-to-open page or settings, and richer medium/large layouts; notch wings compact "Conditions + temperature" to icon + temperature.
- **Reliability and docs**: uses controlled `ctx.http.fetch` with a 12-second timeout; switching °C / °F converts cached temperatures locally even offline; README updated with panel widget and new settings. Existing configs migrate cleanly.

## 1.2.0

- 天气能放进岛上的自定义面板了：小、中、大三种尺寸，大尺寸带未来几天；也会出现在「娱乐」面板模板里。需要支持面板组件的浮屿，旧版本照常只有页面和收起条。

## 1.1.0

设置补完整，岛上默认更克制。

- 新装默认不在收起条显示天气、不发下雨提醒，都能在设置里打开。从 1.0.0 升级、填过城市的，这两项照原来的；没填过城市的按新装处理。
- 收起条打开后默认「图标 + 温度」，也可以选「天气 + 温度」或只显示温度；点收起条打开天气页（需要浮屿支持）。
- 设置改了马上生效，去掉了「保存设置」按钮；按「城市和单位 / 岛上页面 / 收起条 / 下雨提醒」分组。
- 新设置：风速单位（km/h、m/s、mph、级）、时间格式（跟随系统 / 24 小时 / 12 小时）、岛页显示项（体感、降水概率默认开，湿度、风速默认关）、逐小时显示 6 / 12 / 24 小时、刷新间隔改成下拉选择。
- 下雨提醒可以选提前多久（30 分钟、1 小时、2 小时），可以设静默时段。
- 天气页：页头写「更新于 14:30」，联网失败时写「显示的是上次的结果」；刷新改成页头的小按钮；逐小时和 7 天带天气图标，7 天写周几；降水概率高的标出来。
- 没填城市时，天气页上有「去设置」按钮（需要浮屿支持）。
- 命令「立即刷新天气」接上了，可以在插件详情里设快捷键。
- 中文城市名改用中文查，英文城市名用英文查，不再因为界面语言找不到城市；错误提示跟着界面语言。
- 岛的页头有了中英文标题；说明和截图更新。
- 图标换成和浮屿设置一致的风格：浅底色加同色线条。
- 还没选城市时，浮屿的插件页会标出「待设置」，并带一个去设置的按钮（需要较新的浮屿）。
- 市场页的截图换成了新的，多了一张收起条的。
- 补了搜索关键词，在市场里搜「气温」「下雨」也能找到。

Fuller settings; quieter on the island by default.

- New installs no longer show the weather on the collapsed bar or send rain alerts; both can be turned on in the settings. Upgrading from 1.0.0 with a city set keeps both as they were; without a city it is treated like a new install.
- When the collapsed bar is on it shows an icon and the temperature by default; you can choose conditions + temperature or the temperature only. Clicking it opens the Weather page (when Fuyu supports it).
- Settings apply right away; the Save button is gone. They are grouped into City and units, Island page, Collapsed bar and Rain alerts.
- New settings: wind speed unit (km/h, m/s, mph, Beaufort), time format (system, 24-hour, 12-hour), what the page shows (feels like and chance of rain on, humidity and wind off), 6, 12 or 24 hours in the hourly forecast, and the refresh interval is now a dropdown.
- Rain alerts can come 30 minutes, 1 hour or 2 hours ahead, and can be silenced during quiet hours.
- Weather page: the header says "Updated 14:30", or "Showing the last result" when the network fails; refresh is now a small button in the header; hours and days have weather icons, days show the weekday, and a high chance of rain is marked.
- Without a city, the Weather page has an "Open settings" button (when Fuyu supports it).
- The "Refresh weather now" command now works and can get a shortcut in the plugin's details.
- City names in Chinese are looked up in Chinese and others in English, so a city is no longer missed because of the interface language; error messages follow the interface language.
- The island header has a title in Chinese and English; the description and screenshots are updated.
- New icon in the same style as Fuyu's settings: a tinted tile with a line glyph in the same color.
- Until you pick a city, Fuyu's plugin page marks the plugin as "Needs setup" with a button that opens its settings (needs a newer Fuyu).
- New screenshots on the market page, with one more for the collapsed bar.
- Search keywords added, so "temperature" or "rain" find it in the market.

## 1.0.0

首个版本。

First release.
