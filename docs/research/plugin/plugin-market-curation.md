# 插件市场精选分层与版式统一调研

> 日期：2026-12-07。问题：针对群反馈 `FB-73`（#1685）指出的「插件数量多（5000+）但实用性低、UI 不统一、整洁专业程度不如 ZTools」，盘点浮屿当前插件目录来源、排序与质量信号，对比 ZTools 与 uTools 的精选、分类与版式规范，给出浮屿插件市场的落地方案。范围：核查浮屿仓内市场索引/列表源码（`packages/plugin-market/`、`src/desktop/ui/features/updater/host/`、`src/desktop/ui/windows/settings/`）、群反馈附图 3 张，以及联网检索 `ztools.cn`、`ZToolsTeam/ZTools-extensions`、`u.tools`、`u-tools.cn` 公开文档与介绍。相关任务：[E105](/docs/tasks/0-archive/E/E105.md)（#1685）。

## 结论

1. **群友说的「5000 多个插件」指 uTools，不是浮屿**；但这个反馈直接点出了插件市场扩张后的共性陷阱——数量堆砌、缺乏质量分层、卡片/详情视觉参差。
2. **浮屿已有强安全底座，但缺少「精选优先」的默认视图分层**：浮屿市场基于签名索引 `index.v3.json`（`TixXin/fuyu-plugins`），已经具备 `official`、`blocked`、`revoked`、`fresh`（3 天观察期）、`warned`、`unreviewed`、套装（`bundles`）、图标与截图等质量信号，但目前默认首页把「官方、成熟第三方、刚上架未过观察期、甚至当前系统/版本根本装不了的 blocked 插件」平铺混在一起。
3. **ZTools 显得更「整洁专业」的核心来自两点**：
   - **入口克制与准入清晰**：明确声明「每个插件都经过官方审核，源码公开，免费安装」，按明确的一级分类组织，控制每个板块首屏噪声；
   - **宿主统一视觉约束**：市场卡片统一圆角图标底框、固定行高标题、单/双行固定截断简介、右对齐动作区；插件内页采用声明式组件统一渲染。
4. **浮屿立即落地的方案（E105）**：
   - **默认「精选」视图 +「全部」二级切换**：默认只展示官方插件 + 具备明确质量信号且当前可运行的插件（不混入 `blocked`、`revoked`、`warned`、`unreviewed` 或未过观察期且未进精选套装的新上架条目）；已安装与可更新插件始终保留；用户可一键切到「全部」或直接搜索（搜索始终覆盖全目录）。
   - **统一市场列表卡片与详情页版式**：统一图标底框与尺寸（卡片 40×40、详情 52×52）、统一标题行与发布者/版本号副标题结构、固定双行简介高度、统一底部标签条（分类 + 联网/离线 + 状态标签），并在详情页顶部补齐统一的摘要与元信息标签栏（第三方插件独立窗口 UI 仍由插件自绘，但市场列表与详情页 100% 由宿主统一）。
   - **后续索引增强建议（不阻塞本次）**：待 `fuyu-plugins` 索引演进时，可在 `index.v3.json` 增补可选的 `curated` 标记、安装/点赞热度与更新活跃度信号，进一步细化精选排序。

## 浮屿现状盘点

### 1. 目录来源与准入

- **来源**：签名索引 `index.v3.json` + `.sig`（由 `src/desktop/ui/features/updater/host/marketIndex.mjs` 拉取，经 `packages/plugin-market/src/index.mjs` 验签并校验 `index-format.mjs`）。
- **准入要求**：所有上架版本均须有 `reviewedAt`、40 位 GitHub commit、有效 `engines.fuyu` 与 `platforms`、`icon` 资产、中英文 `displayName` / `description`；官方插件限定 `@fuyu/*` 且来自 `TixXin/fuyu`，第三方插件必须附作者公钥签名（`authorSignature`）。

### 2. 当前默认排序与已有质量信号

改动前（`src/desktop/ui/windows/settings/pluginMarketModel.ts`）：
- 默认排序 `recommended` 仅按 5 档粗排：`0` 可装官方 → `1` 可装第三方 → `2` 已装无更新 → `3` 无可装候选 → `4` `blocked` 或未装且 `revoked`。
- 首页 `fresh`（「还没装的」）把**全部未装插件平铺展示**，包含：
  - 当前系统不支持或浮屿版本不够的 `blocked` 插件；
  - 仍在 3 天观察期内（`fresh: true`）且未进精选套装的第三方插件；
  - `warned` / 缺少图标和截图的条目。

浮屿目录对象 `MarketCatalogPlugin` 与 `MarketPluginDetails` 现有可用信号汇总：

| 信号维度 | 目录列表（`MarketCatalogPlugin`） | 详情（`MarketPluginDetails`） | 可否用于默认精选过滤 |
|---|---|---|---|
| 官方身份 | `official`、`publisher.official` | `official` | 可 |
| 当前可运行性 | `blocked`、`revoked`、`install/manual/autoUpdate` | `platforms`、`enginesFuyu` | 可 |
| 审核与冷却状态 | `candidate.fresh`、`cooled`、`warned`、`confirmation.unreviewed` | `versions[].reviewed` | 可 |
| 维护时间 | `firstPublishedAt`、`candidate.publishedAt` | `versions[].publishedAt` | 可（辅助排序） |
| 展示完整度 | `icon`、`screenshots`、`description` | `readme`、`screenshots`、`try` | 可 |
| 编辑精选归属 | 索引 `bundles` 成员集合 | — | 可 |
| 下载量 / 评分 | 暂无（仅详情有 `likes`） | `likes` | 后续索引补齐 |

### 3. 列表与详情版式不统一之处

- **图标底框不一**：`.plugin-icon--img` 去掉了背景与边框，导致有透明边距或异形轮廓的第三方图标与首字母图标视觉体量不一致。
- **卡片高度与信息结构漂移**：无简介时不渲染 `.market-card__desc`，1 行与 2 行简介混排导致相邻卡片内容区基线不齐；官方卡片副标题漏掉发布者（`资讯 · v1.5.0`），第三方卡片却带发布者（`ryo · 效率 · v1.1.0`），分类混在副标题中而非固定标签位。
- **详情页首屏信息分散**：顶部只展示标题和 `·` 拼接副标题，核心简介藏在 README 回退路径里，缺少统一的摘要行与结构化标签栏。

## 竞品对比：ZTools vs uTools

| 维度 | uTools（2026-12 查询） | ZTools（2026-12 查询，含群反馈截图） | 对浮屿的启发 |
|---|---|---|---|
| 市场规模与定位 | 5,618+ 插件应用（含大量社区与 AI 生成工具） | 克制精选，按分类展示几十个高频工具（如办公效率 26、系统工具 29） | 数量不是卖点，首屏信噪比决定专业感 |
| 准入与信任传达 | 开发者工具打包提交审核，开放自由 HTML/CSS/JS | 双仓开源（宿主 GPL-3.0 + 插件 MIT），CI AST 静态扫描 + 人工复核；市场顶栏明示「每个插件都经过官方审核，源码公开，免费安装」 | 浮屿已有签名+审核底座，需在默认视图与卡片上把「官方 / 精选 / 可用性」清晰呈现 |
| 分类与发现 | 分类 + 排行榜（下载量/评分/更新）+ 专题精选，但全量混合易显杂乱 | 左侧明确分类 + 首页按类展示精选卡片并配「全部 >」二级入口 | 默认「精选」过滤掉不可用与未过观察期条目，把「全部」放到显式二级视图 |
| UI 一致性 | 第三方插件自由绘制页面与图标，风格割裂（「各玩各的」） | 插件市场卡片高度统一（固定底框图标、标题+平台标记、单行截断简介、右对齐按钮）；插件内页强制声明式 UI 组件 | 浮屿第三方独立窗口暂不强制声明式，但市场卡片与详情页必须做到 100% 版式统一 |

## 浮屿精选分级规则（E105 落地）

定义 `isCuratedPlugin(plugin, bundledNames)`：
1. **硬前提（当前可运行且无风险警告）**：
   - 非 `blocked`、非 `revoked`；
   - 有可安装/更新候选或已安装（`Boolean(plugin.installedVersion || marketActionCandidate(plugin))`）；
   - 候选版本非 `warned` 且非 `confirmation.unreviewed`。
2. **质量门槛**：
   - 官方插件（`plugin.official === true`）默认进入精选；
   - 第三方插件须有非空简介，且满足：**已过 3 天观察期（`!candidate.fresh`）** 或 **已被收录进官方精选套装（`bundledNames.has(plugin.name)`）**。
3. **视图交互**：
   - 工具栏提供「**精选**（默认）」与「**全部**」二级切换，显示各自数量；
   - 默认「精选」下：可更新与已安装插件照常保留；未装网格仅展示精选插件，若存在未入选或不可用插件，在底部给出「查看全部」快捷切换；
   - 搜索框输入关键词时始终搜索全部插件，确保用户显式查找任何插件都不会漏掉。

## 来源

- ZTools 官网与插件生态介绍（2026-12-07 查询）：https://www.ztools.cn/ 、https://github.com/ZToolsTeam/ZTools-extensions
- uTools 插件应用市场与开发者规范（2026-12-07 查询）：https://u.tools/ 、https://www.u-tools.cn/docs/developer/information/overview.html
- 浮屿仓内市场实现：`packages/plugin-market/src/index-format.mjs`、`src/desktop/ui/features/updater/host/marketIndex.mjs`、`src/desktop/ui/windows/settings/pluginMarketModel.ts`、`src/desktop/ui/windows/settings/PluginMarketCard.tsx`、`src/desktop/ui/windows/settings/PluginMarketDetailModal.tsx`
- 群反馈原记录：`FB-73`（2026-12-06，附图保存在本机临时目录 `/tmp/fuxi-fb/FB-73/`，不进仓库）
