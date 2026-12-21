# 设置窗口信息架构重排：定稿方案与分步计划

> 历史文档：2026-12-06 第二轮设置窗口信息架构重排方案已于 2026-12-12 落地，现已被第三轮设置窗口重设计取代，现状见 [settings-window-redesign.md](../../research/features/settings-window-redesign.md) 与 [设计规范](../../design/settings.md)。

> 状态（2026-12-12）：六步都已落地，和下面的方案有几处不同。「AI 服务」保留成单独入口，所以是 16 个入口；同一个标签里的几页没有上下拼接，而是在标签下面加一排分段按钮切换，避免又拼出要滚好几屏的长页。首页之外的页面保留侧栏的小搜索框（方案写的是去掉），不然在别的页想搜还得先回首页；首页上它让位给大搜索框。「只看我改过的」的对照表检查放在单元测试里，没有进 `pnpm check` 的单独一步。现状以 [设计规范](../../design/settings.md) 的「现在的侧栏」为准。

2026-12-06。用户在微信里说：「现在的设置菜单选项太多，设置项也多，要改设置得到处找，还乱」，要求调研、出多套重设计方案让 Gemini 出预览页选。看过四套预览后用户说「按你推荐来」，即：**A 合并瘦身做骨架 + C 的首页搜索 + D 的「只看我改过的」+ B 的点岛定位**。

预览页：`settings-ia-redesign-preview.html`（已随方案落地及第三轮设置重设计删除，可在 git 历史查看）。四套候选（A 合并瘦身 / B 以岛为中心 / C 搜索优先 / D 常用与全部两层）的预览没有进仓库，只用来选方向。

**怎么看的**：读了 `src/desktop/ui/features/plugin-kernel/settingsCategories.ts`（`BUILTIN_CATEGORIES`）、`src/desktop/ui/i18n/sections/settings/categories.ts`、`src/desktop/ui/windows/settings/searchIndex.json`（每页有哪些行）和 `SettingsSidebar.tsx`、`categories.ts`，以及两轮改版文档 [settings-window-redesign.md](../../research/features/settings-window-redesign.md)、[settings-window-redesign-v2.md](../../architecture/history/settings-window-redesign-v2.md) 和 [settings-ux-audit.md](settings-ux-audit.md)。没有上真窗口；预览页里的说明文字和数值部分是 Gemini 编的，只看结构和交互（例如通知中心表里待办、日历的「声音」「手机」开关目前并没有这个能力，见第五节第 2 条）。预览页用 ego-browser 实测过：首页搜索 `tx` 出 32 条分组结果、「只看我改过的」列表与恢复默认、点岛「左侧边翼」跳到「岛 › 侧边翼」并高亮、通知中心表点行展开。

## 一、为什么乱

前两轮改版（11-06、11-17）和 11-22 的审计都在**页内**下功夫（分组、控件、tab、预览），侧栏的分法一直没动，而功能涨得很快：

| | 11-17 | 现在（`eb61bb6`） |
|---|---|---|
| 侧栏一级入口 | 23 | 27（概览 + 基础 6 + 功能 10 + AI Agent 4 + 扩展 5 + 关于） |
| 页面（含 tab） | 50 | 约 60 |
| 可搜设置行 | 260+ | 419 |

具体问题：

1. **同一类设置散在多处**
   - 「提醒」6 处：待办 › 提醒、日历 › 提醒、计时与提醒 › 计时与休息、计时与提醒 › 系统提示、消息 › 提醒方式、AI Agent › 提醒（事件总表 / 通知的样子 / 声音 / 推送与机器人）。
   - 岛本身 4 个入口：外观（主题与配色 / 材质与圆角 / 位置与尺寸）、岛屿布局（收起的岛 / 展开的面板 / 显示与刘海）、侧边翼、行为（展开与收起 / 贴边隐藏）。「位置与尺寸」在外观里，「显示与刘海」在布局里。
   - 插件 5 处：插件（含运行诊断）、插件设置、插件市场、动作、关于 › 插件系统；「本机接口」也挂在扩展组。
2. **重名**：基础 › 外观、AI Agent › 外观。
3. **轻重悬殊**：材质与圆角 30 行、行为 22 行、剪贴板记录与链接 22 行；侧边翼 2 行，语音输入、SSH 远程、展开的面板各 1 行，却各占一个侧栏入口或 tab。
4. **三层导航**（组 → 入口 → tab）加搜索，用户得猜东西在哪个 tab。

## 二、定稿结构：15 个入口、3 个组

| 组 | 入口 | tab（括号里是现在的页 id） |
|---|---|---|
| — | **首页**（原概览） | 无 tab：大搜索框、最近改过、常用、快捷入口、功能开关（原概览的舞台） |
| 基础 | **通用** | 启动与托盘（`general`）· 数据与备份（`generalData`）· 跨设备同步（`generalSync`）· 本机接口（`generalApi`，从扩展组移来） |
| 基础 | **岛** | 样子（`theme` + `themeStyle`）· 布局（`islandLayout` + `islandPanel`）· 位置与尺寸（`appearance` + `islandDisplay`）· 展开收起与贴边（`behavior` + `behaviorTuck`）· 侧边翼（`sideDocks`） |
| 基础 | **通知中心** | 总览（新：来源 × 方式表）· 通知的样子（`agentNoticeLook`）· 声音（`sounds`）· 手机推送（`agentPush`）；表里每个来源点开是原来的页：待办提醒（`todosReminders`）、日历提醒（`calendarAlerts`）、计时与休息（`timerAlerts`）、系统提示（`behaviorAlerts`）、消息（`messages` + `messagesIm`）、Agent 事件总表（`agentAlerts`） |
| 基础 | **快捷键** | 全局（`shortcuts`）· 岛上（`shortcutsIsland`）· 速查表（`shortcutsReference`） |
| 功能 | **待办** | 任务（`todos`）· 归档与保存（`todosArchive`） |
| 功能 | **日历** | 无 tab（`calendar`） |
| 功能 | **音乐** | 岛上显示 · 歌词来源 · 歌词样式（不变） |
| 功能 | **剪贴板** | 打开与粘贴 · 记录与链接 · 常用语与提示词（不变） |
| 功能 | **截图** | 截图 · 录屏（不变） |
| 功能 | **翻译与语音** | 翻译（`translation`）· 语音输入（`voiceInput`） |
| 功能 | **文件中转** | 无 tab（`shelf`） |
| 智能与扩展 | **AI Agent** | 连接与审批（`agents` + `agentConnect` + `agentApprovals`）· 岛上显示（`agentAppearance` + `agentSessions` + `agentRings`）· SSH 远程（`agentRemote`） |
| 智能与扩展 | **插件** | 已安装（`pluginsV3`，运行诊断仍是它的子页）· 插件设置（`pluginSettings`）· 市场（`pluginMarket`）· 动作（`actions`） |
| 智能与扩展 | **关于** | 概览 · 更新日志 · 插件系统 · 帮助和交流群（不变） |

规则：tab 最多一层；每个入口 ≤ 5 个 tab；每个设置从首页出发 ≤ 2 次点击或 1 次搜索可达。

### 首页（来自方案 C）

- 顶部一个大搜索框，⌘K / Ctrl+K 聚焦；侧栏顶部的小搜索框去掉。复用现有 `settingsSearch.ts` + `searchIndex.json`，另加两样：拼音首字母（`tx` → 提醒 / 透明，`kjj` → 快捷键）和同义词表（「声音 / 音效 / 提示音」「透明 / 不透明度」）。
- 结果按「入口 › tab」分组；开关类结果行内直接切换；「定位 ›」跳到页并高亮那一行（复用 `useFoundRow`）。
- 「最近改过」5 条、「常用」8 条（初版用固定清单，以后可按使用频率）。
- 原概览的功能开关舞台（`OverviewStage`）保留在首页下方。

### 只看我改过的（来自方案 D）

- 顶栏右侧按钮「只看我改过的 N」，点开后右侧换成与默认值不同的设置，按入口分组，每行写「默认：…」和「恢复默认」；顶部「全部恢复默认」用行内二次确认（`SettingsInlineConfirm`），不用 `window.confirm`。
- 改过的设置在自己的页里，标题旁有小蓝点。
- 限制：对比基准用 `src/desktop/ui/lib/settings/settingsDefaults.ts` 的 `DEFAULT_SETTINGS`，只覆盖 `IslandSettings` 里的字段；Agent、日历、剪贴板等存在独立 `localStorage` key 里的设置第一期不进这份列表。字段 → 搜索索引行（页 + 行标题）需要一张新的映射表。

### 点岛定位（来自方案 B）

- 「岛 › 样子」顶部的预览做成可点的示意图：收起的岛（中心图案、左右信息、状态灯）、展开的面板、左右侧边翼、刘海区域，悬停高亮并显示名称，点哪块就跳到「岛」里负责它的 tab 和分组并高亮。只在设置窗口里演，不动真岛。

## 三、守的约束

- **只换界面，不动存储**：不改任何 `fuyu-*` localStorage key、字段名、取值和默认值，不改 Tauri 命令（见 `docs/architecture/contracts.md`）。新增的「最近改过」记录要用新 key，登记进 `contracts.md`。
- **旧页 id 照旧能打开**：现在的每个页 id（含 `aliases`，如 `sync`、`agentTunnel`、`behaviorQuiet`、`themeMarket`）仍可被 `onOpenPage` / 插件 / 托盘菜单 / 岛上「去设置」打开，落在新结构里对应的 tab 并高亮原来那块。被并掉的入口 id（`appearance`、`islandLayout`、`behavior`、`behaviorAlerts`、`messages`、`agentAppearance`、`agentAlerts`）要加进新入口的 `aliases`。
- **插件挂的设置页**（`categorySlot` / `addSettingsCategory`）不受影响：没写 `group` 的照旧落在「智能与扩展」组末尾。
- **功能开关**：某功能关掉时，它的入口和通知中心里的对应来源行一起隐藏（`pagesOfFeaturesOff`）。
- **窄窗口**（580 宽，760 以下侧栏收起）：5 个 tab 放不下时横向滚动，不换行。
- 中英文文案都写；行名改短时，旧名写进 `keywords`，搜索还能搜到。
- 改了设置行就重跑 `pnpm settings:index`；改到哪页就更新哪页的回归快照。

## 四、分步计划

每一步单独成提交、单独可用，前一步合入后再开下一步。

| 步 | 做什么 | 主要改哪里 | 风险 |
|---|---|---|---|
| 1 侧栏重组 | 只改 `BUILTIN_CATEGORIES` 的 `group` / `tabs` / `aliases` 和 i18n 的入口、tab、组名，把 27 个入口收成 15 个；页面内容不动，所以「岛」「通知中心」「AI Agent」第一步会有 6～9 个 tab | `settingsCategories.ts`、`i18n/sections/settings/categories.ts`、`searchIndex.json`、侧栏回归页 | tab 多时窄窗口要能横向滚动 |
| 2 页面合并 | 把「岛」「AI Agent」「通知中心」的 tab 合到上表的数目（两页内容上下拼成一个 tab，各自保留组标题）；材质与圆角 30 行里的玻璃参数收进「高级」折叠 | 各功能 `plugin/settings.tsx` 注册处、新的组合页组件 | 被合并的页 id 要落到组合页里对的位置 |
| 3 通知中心总览 | 新页「总览」：行是来源，列是岛上 / 声音 / 手机 / 停留，格子里直接是现有开关；该来源没有这个能力的格子显示「—」；点行展开原来那页 | 新组件 + 复用各来源现有设置 | 只做汇总，不新增提醒能力 |
| 4 首页 | 大搜索框（拼音首字母、同义词）、最近改过、常用、快捷入口；原概览舞台下移 | `OverviewSettingsPage.tsx`、`settingsSearch.ts`、新的同义词表 | 拼音要一张常用字表，注意体积 |
| 5 只看我改过的 | 顶栏按钮 + 列表 + 小蓝点 + 恢复默认 | 新组件、字段 → 行映射表 | 映射表要随设置行一起维护，`pnpm check` 里加一致性检查 |
| 6 点岛定位 | 「岛 › 样子」顶部示意图热区 → 跳转高亮 | 新组件 | 与现有 `IslandPreview` 的关系要先看清 |

## 五、要用户定的

1. **提醒类设置是「搬进」通知中心，还是功能页和通知中心都能改？** 推荐搬进去，功能页（待办、日历）只留一行「提醒在通知中心 ›」，避免两处入口。
2. **通知中心表里待办 / 日历的「声音」「手机推送」列现在没有这个能力**（声音和推送目前只服务 Agent）。推荐第一期只做汇总，没有的格子显示「—」；要补能力另开任务。
3. **原概览的功能开关舞台**：推荐留在首页下方；也可以挪进「通用」。
4. **「本机接口」进通用、「动作」进插件**：推荐如此。
