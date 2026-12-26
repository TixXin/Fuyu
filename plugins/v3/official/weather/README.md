# 天气 · Weather

`@fuyu/weather` · 浮屿官方插件 · Windows / macOS

在岛上看现在的天气和未来几天的预报，快下雨时提醒你带伞。

## 装好后在哪里

- **岛的展开页**：多出「天气」一页，显示现在的天气、今日最高/最低温、逐小时预报和带温度范围条（今日行带当前温度白点）的未来 7 天或 15 天预报，页头写着「更新于 14:30」；收藏多个城市时顶部可以一键切换。
- **自定义面板与桌面小组件**：支持小（1×1）、中（2×1）、大（2×2）、宽条（4×1）和收起条五种形态，展示主城市天气，也可直接放到桌面画布展示；在 macOS 上同时输出 `macos-widget` 原生小组件时间线快照（支持一键刷新）；点组件直接打开天气页，还没选城市时点一下直接去设置。
- **开放只读数据服务（`fuyu.weather/v1`）**：向其他插件和第三方桌面组件提供 `current()`、`forecast()`、`location()` 与 `changed` 事件，复用当前已配置的城市与实时天气。
- **收起条**：默认不显示；在设置里打开后显示主城市的天气图标和温度，点一下打开天气页。在 Mac 刘海两翼里，「天气 + 温度」会自动收敛为「图标 + 温度」以便放进两翼。
- **设置 → 插件 → 天气**：搜索添加城市和全部设置。

## 怎么用

1. 打开「设置 → 插件 → 天气」，可以点「定位」通过当前网络 IP 一键添加所在城市，也可以输入城市名（如「杭州」或 `Springfield, Illinois`）搜索后从候选列表里点选；不用怕同名城市选错。没选城市时，天气页上有「去设置」按钮直接跳过去。
2. 最多可以保存 8 个城市；点星标可以把某个城市设为主城市（用于收起条、面板组件和天气提醒）。
3. 展开岛切到「天气」页；保存了多个城市时在顶部标签栏一键切换，想马上更新点右上角的刷新按钮。
4. 联网失败时，页头写「显示的是上次的结果」，下面写原因，内容保留上一次查到的；离线时切换 °C / °F 也会就地换算保留已有预报。面板和桌面上的天气卡片还没取到过数据就失败时，写同样的短句并给「重试」。原因分四种：没连上网、连不上数据源（只用一个源、没开自动切换时）、联网被浮屿的联网检查拦下、数据源出错；鼠标停在上面能看到每个数据源各自的情况。失败后插件会自己再试：1、2、5 分钟后各一次，之后每 10 分钟一次，直到取到。

插件带一个命令「立即刷新天气」，可以在「设置 → 插件」的插件详情里给它设快捷键。

装了「手机远控」并配对手机后，在它的插件详情「哪些插件能上手机」里打开天气，手机的「电脑」页就有一张主城市的天气卡片。

## 设置

改了马上生效，不用保存。

**城市和单位**

- **添加城市**：没有城市时不联网；还没选时，浮屿「设置 → 插件」里这个插件会标出「待设置」（需要较新的浮屿）。支持点击「定位」通过 `ipwho.is`（备用 `get.geojs.io`）按当前网络 IP 一键识别城市，失败时柔和提示并保留手搜；手动搜索并行查询 OpenStreetMap Photon 与 Open-Meteo 地名库（覆盖中国县区与全球城市，一家先查到就列出来，不一直等另一家），从「城市 · 省/州 · 国家」候选里点选并记住精确坐标，已保存列表会显示核对位置。
- **天气数据源**：自动选择（默认，中国城市优先中央气象台实况并融合逐小时预报，海外优先 Open-Meteo）、中央气象台（中国官方实况）、Open-Meteo（全球）、Open-Meteo（中国气象局模式，只给头一两天，之后几天用 Open-Meteo 默认模式补齐）、MET Norway（挪威气象局）、wttr.in（全球备用）；天气页底部会显示当前实际生效的来源。
- **失败时自动切换备用源**：默认开；选定的源超时、出错或不支持该地区时，自动按序切换到其他可用免费源。
- **温度单位**：°C（默认）/ °F。
- **风速单位**：km/h（默认）/ m/s / mph / 级（蒲福风级）。
- **时间格式**：跟随系统（默认）/ 24 小时 / 12 小时；用在逐小时预报、日出日落、「更新于」和天气提醒里。
- **刷新间隔**：30 分钟（默认）/ 60 / 90 / 120 / 180 分钟。打开下雨或极端天气提醒时，主城市至少每 30 分钟刷新一次。

**岛上页面**

- **显示项**：体感温度（开）、降水概率（开）、湿度（关）、风速（关）、日出日落与紫外线（关）、空气质量 AQI（关）。降水概率打开时，逐小时和 7 天里概率到 30% 的也标出来；空气质量使用美标 US AQI，关闭时不请求空气质量接口。
- **逐小时显示**：6 小时（默认）/ 12 / 24 小时；多于 6 小时时左右滑动。
- **预报天数**：7 天（默认）/ 15 天；Open-Meteo 单次请求拉取 15 天（多于 7 天时列表支持纵向滚动并标明月/日），切回 7 天复用本地缓存。

**收起条**

- **在收起条显示天气**：新装默认关。
- **样式**：图标 + 温度（默认）/ 天气 + 温度 / 只显示温度。

**天气提醒**

- **快下雨时在岛上提醒**：新装默认关。
- **下雨提前多久**：30 分钟内 / 1 小时内（默认）/ 2 小时内。提醒过一次后 3 小时内不再提醒；正在下雨时不提醒。
- **极端天气时在岛上提醒**：新装默认关。覆盖当前及未来 6 小时内的雷暴/冰雹、冻雨、暴雪、强降雨和 8 级以上大风，同类型 6 小时内不重复提醒。
- **静默时段不提醒**：默认关；打开任一提醒后可见，默认 22:00 到 07:00 不提醒，时间可以改。

从旧版本升级的：已有城市会自动迁入城市列表并保留原设置；新增的日出日落/紫外线、空气质量和极端天气提醒默认关。从 1.0.0 升级且填过城市的，原来收起条和下雨提醒是开是关都照旧；没填过城市的按新装处理（两项都关）。

## 开销和数据来源

- **联网**：全部使用免费免 API Key 的 HTTPS 公开源：地名搜索访问 `photon.komoot.io` 与 `geocoding-api.open-meteo.com`；IP 定位仅在用户点击「定位」时访问 `ipwho.is`（备用 `get.geojs.io`）；天气预报按所选数据源与自动切换顺序访问 `www.nmc.cn`（中央气象台）、`api.open-meteo.com`（Open-Meteo / 中国气象局模式）、`api.met.no`（MET Norway）或 `wttr.in`；空气质量仅在用户显式打开「空气质量（AQI）」时访问 `air-quality-api.open-meteo.com`。发出去的只有城市搜索词和经纬度（定位时仅由服务端按请求 IP 推断城市）。没有城市且不点定位时不发任何请求。
- 按刷新间隔只定时刷新主城市；其他收藏城市在切换查看或点刷新时按需更新。
- 设置和最近一次的天气只保存在本机的插件数据目录里。
- 下雨与极端天气提醒在岛上弹出，并记入提醒列表。

天气与地名数据来自 [中央气象台](https://www.nmc.cn/)、[Open-Meteo](https://open-meteo.com/)、[MET Norway](https://api.met.no/)、[wttr.in](https://wttr.in/) 与 [Photon (OpenStreetMap)](https://photon.komoot.io/)。

---

## English

`@fuyu/weather` · Official Fuyu plugin · Windows / macOS

Current weather and the next few days' forecast on the island, with a heads-up before it rains.

### Where it shows up

- **Island page**: a "Weather" page with current conditions, today's high/low, an hourly forecast and a 7-day or 15-day forecast with temperature range bars (with a current-temperature white dot on today's row); the header says "Updated 14:30". With multiple saved cities, a compact bar at the top lets you switch between them.
- **Custom panel widget**: supports small (1×1), medium (2×1), large (2×2), wide (4×1) and collapsed-bar sizes for your primary city, and publishes `macos-widget` native WidgetKit timeline snapshots with interactive refresh on macOS. Clicking it opens the Weather page (or opens Settings when no city is set yet).
- **Collapsed bar**: off by default; turn it on in settings to show your primary city's weather icon and temperature. Clicking it opens the Weather page. Inside a Mac notch wing, "Conditions + temperature" automatically compacts to icon + temperature so it fits cleanly.
- **Settings → Plugins → Weather**: city search, saved cities and every setting.

### How to use it

1. Open Settings → Plugins → Weather, click "Locate" to detect your current city via IP, or search for a city (for example `London` or `Springfield, Illinois`) and pick the exact match from the candidate list so same-name cities aren't mixed up. Without a city, the Weather page has an "Open settings" button that takes you there.
2. You can save up to 8 cities; click the star on any city to make it the primary city (used for the collapsed bar, panel widget and weather alerts).
3. Expand the island and open the "Weather" page; switch cities at the top or click the refresh button in the top right to update right away.
4. When the network fails, the header says "Showing the last result" with the reason below, and the last forecast stays on the page. Switching between °C and °F converts cached temperatures locally even offline. If the weather card in a panel or on the desktop fails before it has ever loaded, it shows the same short message and offers Retry. There are four reasons: no connection, the source can't be reached (when only one source is used), the request was blocked by Fuyu's network check, or the source had a problem; hover over the message to see how each source failed. After a failure the plugin tries again by itself after 1, 2, 5 and then every 10 minutes.

The plugin has a "Refresh weather now" command; give it a shortcut in the plugin's details under Settings → Plugins.

With Phone remote installed and a phone paired, turn Weather on under **Plugins on the phone** in Phone remote's details, and the phone's Computer page shows a card with the main city's weather.

### Settings

Changes apply right away; there is no Save button.

**Cities and units**

- **Add city**: stays offline until you pick a city. Until then, Fuyu marks the plugin as "Needs setup" under Settings → Plugins (needs a newer Fuyu). Clicking "Locate" detects your approximate city via `ipwho.is` (with `get.geojs.io` fallback) and fails gracefully while keeping manual search available. Manual search queries OpenStreetMap Photon and Open-Meteo together (covering Chinese counties as well as global cities) and lists what one finds without waiting long for the other; picking a candidate saves its exact coordinates and shows a verification line.
- **Weather source**: Auto (default — NMC China stations in China with merged hourly data, Open-Meteo globally), NMC China, Open-Meteo (global), Open-Meteo (CMA model, which only covers the first day or two; later days are filled from Open-Meteo's default model), MET Norway, or wttr.in. The Weather page footer shows the active source.
- **Auto-switch on failure**: on by default; falls back to the next working free source if the chosen source fails or does not cover that region.
- **Temperature**: °C (default) / °F.
- **Wind speed**: km/h (default) / m/s / mph / Beaufort.
- **Time format**: System (default) / 24-hour / 12-hour; used for the hourly forecast, sunrise/sunset, "Updated" and weather alerts.
- **Refresh every**: 30 min (default) / 60 / 90 / 120 / 180 min. With rain or severe weather alerts on, the primary city refreshes at least every 30 minutes.

**Island page**

- **What to show**: feels like (on), chance of rain (on), humidity (off), wind speed (off), sunrise/sunset and UV (off), air quality / US AQI (off). With chance of rain on, hours and days at 30% or more are marked too. Air quality is fetched only when turned on.
- **Hourly forecast**: 6 hours (default) / 12 / 24 hours; more than 6 scrolls sideways.
- **Daily forecast**: 7 days (default) / 15 days; Open-Meteo returns 15 days in a single request (days 8–15 show month/day and scroll smoothly), and switching back to 7 days reuses the local cache.

**Collapsed bar**

- **Show the weather on the collapsed bar**: off on new installs.
- **Style**: icon + temperature (default) / conditions + temperature / temperature only.

**Weather alerts**

- **Alert on the island before it rains**: off on new installs.
- **Rain alert lead time**: within 30 min / within 1 h (default) / within 2 h. After an alert it stays quiet for 3 hours, and it doesn't alert while it is already raining.
- **Alert on the island for severe weather**: off on new installs. Covers thunderstorms/hail, freezing rain, heavy snow, heavy rain and Force 8+ winds now or in the next 6 hours, with a 6-hour cool-down per hazard.
- **No alerts during quiet hours**: off by default; available when any alert is on, defaults to 22:00–07:00 and can be customized.

Upgrading from older versions: your saved city is migrated into the city list with existing settings kept; new options (sunrise/sunset & UV, AQI, severe weather alerts) start off. Upgrading from 1.0.0 with a city set keeps the collapsed bar and rain alerts as they were; without a city it is treated like a new install (both off).

### Cost and data source

- **Network**: all free, no-API-key HTTPS endpoints — `photon.komoot.io` and `geocoding-api.open-meteo.com` for city search; `ipwho.is` (fallback `get.geojs.io`) only when you click "Locate"; `www.nmc.cn` (NMC China), `api.open-meteo.com` (Open-Meteo / CMA model), `api.met.no` (MET Norway) or `wttr.in` per your source choice and fallback order; and `air-quality-api.open-meteo.com` only when "Air quality (AQI)" is turned on. Only city queries and coordinates are sent (or your network IP when clicking Locate). Nothing is requested when no city is saved.
- Scheduled refreshes run only for the primary city; other saved cities update on demand when viewed or refreshed.
- Settings and cached weather are stored only in the plugin's data folder on your computer.
- Rain and severe weather alerts show on the island and go into the notification list.

Weather and geocoding data by [NMC China](https://www.nmc.cn/), [Open-Meteo](https://open-meteo.com/), [MET Norway](https://api.met.no/), [wttr.in](https://wttr.in/) and [Photon (OpenStreetMap)](https://photon.komoot.io/).

---

## 给开发者 · For developers

- 服务：`commands`、`messages/v1`（必需），`http`、`settings`、`fuyu.mobile/v1`、`macos-widgets/v1`（可选）
- 外部表面：`fuyu.surfaces: ["macos-widget"]`（输出主城市实时天气、按当地时区换算的逐小时 `timeline` 与 `refresh` 动作，`commands` 中为 `refresh` 声明 `surfaces: ["macos-widget"]`）
- 上手机：清单 `fuyu.mobile` 声明只读面板 `now`（方法 `current`），用 `status` 卡片显示首选城市的天气 · Phone: a read surface `now` (method `current`) shown as a `status` card
- 插槽：`island.page/v1`、`island.collapsed/v1`、`island.widget/v1`、`settings.section/v1`
- 命令：`refresh`
- 界面组件：设置和空状态用 `fuyu-plugin/ui`（`ui/v1`），需要浮屿 0.3.16-beta.2 或更新
- 联网清单：`api.open-meteo.com`、`geocoding-api.open-meteo.com`、`air-quality-api.open-meteo.com`、`photon.komoot.io`、`www.nmc.cn`、`api.met.no`、`wttr.in`、`ipwho.is`、`get.geojs.io`
- 在本目录 `pnpm build` 构建、`pnpm dev` 调试；写插件看[插件文档](https://github.com/TixXin/fuyu/blob/main/docs/plugins/README.md)。
