# 设置窗口响应式布局与窗口尺寸记忆：全面分析与改造方案

> 撰写日期：2026-12-09
> 涉及范围：设置窗口两套布局（`IslandFirstLayout`「以岛为中心」与 `LayoutEditor`「经典侧栏」）、各设置子页样式、Rust 端 `settings_window` 窗口生命周期与跨平台缩放逻辑。

---

## 一、现状问题全面诊断

结合你提供的两张宽屏截图（经典侧栏与以岛为中心下的「插件市场」）及全量前后端代码审查，当前问题拆解为 **响应式窗口尺寸** 与 **记住窗口尺寸** 两大块。

### 1.1 响应式窗口尺寸的五大根因

| 编号 | 问题现象 | 代码定位 | 根本原因 |
|---|---|---|---|
| **R1** | 宽屏下右侧出现 50%+ 大片空白，内容死贴左侧 | `src/desktop/ui/windows/settings/SettingsWindow.css:34-41` | `.settings-stage .editor-panel` 写死了 `grid-template-columns: minmax(0, 860px)` 且未居中（默认靠左），除「全部功能卡片」单独覆写外，所有设置页都被锁在左侧 860px 窄列里 |
| **R2** | 页头、标签栏与正文宽度完全割裂（两套布局表现不一） | `SettingsWindow.css:29-32`、`SettingsTabs.css:4`、`IslandFirstLayout.css:255-262` | ① 经典布局给页头和标签栏写死 `max-width: 908px` 且 `padding-right: 146px`，宽屏下操作按钮偏在中间左侧；② 以岛为中心布局 `.isf-detail__head` **无 `max-width`**，导致截图 2 里右上角「刷新 / 从文件安装」跑到屏幕最右端，而正文卡在左侧 860px，`.isf-tabs` 底线又在 908px 处突然截断 |
| **R3** | 网格/画廊类页面无法随窗口增宽扩列，或列数写死 | `PluginMarket.css:33`、`InstalledPlugins.css:95`、`FeatureCards.css:1-4` | ① 插件市场 `.market-grid` 写死 `repeat(2, minmax(0, 1fr))`，拉再宽也只有 2 列；② 已装插件推荐 `.plugin-suggest__grid` 写死 `repeat(4, minmax(0, 1fr))`，中屏极度拥挤、大屏留白；③ 概览、已装插件、动作、快捷键速查等原本写了 `auto-fill` 的页面全被外层 `860px` 锁死；④ 唯一放开宽度的 `.isf-cards` 又完全无上限，超宽屏会铺满成 8–10 列 |
| **R4** | 大量页面用窗口 `@media` 判断断点，而非内容区 `@container` | `SideDockSpatialBoard.css:171`、`SideDockSettings.css:330`、`PanelEditor.css:25`、`SettingsSliderRow.css:70`、`PageSwitchGroup.css:79` | 以岛为中心布局左侧 `IslandMap` 占 250–330px，经典侧栏占 212px。窗口宽 760–960px 时，内容区实际只剩 **450–620px**，但基于窗口的 `@media (max-width: 720px)` 根本不会触发，导致三栏空间看板、四列卡片、滑块行在中等窗口下直接被挤变形 |
| **R5** | 窄窗口（580–860px）顶栏折行、侧栏拥挤、浮层与 DevBar 冲突 | `IslandFirstLayout.css:27-37,182,424-439`、`LayoutSwitch.css:47`、`SettingsRow.css:50-56`、`DevBar.css:1-11,74-81` | ① `.isf-bar` 含 7 个 Tab + NEW + 搜索 + 布局切换且 `flex-wrap: wrap`，Windows 扣掉右侧 150px 窗口按钮或 macOS 扣掉左侧 102px 红绿灯后极易折成 2–3 行；② `< 760px` 时以岛为中心侧栏仍固定占 150–160px，580px 窗口下正文仅剩 ~368px，而 `.settings-row__main` 不换行，标题被压成竖排单字；③ `.isf-search__list`（340px）与 `.layout-switch__list`（290px）缺少视口防溢出；④ `DevBar` 在经典布局顶部正中/右上会直接贴脸甚至遮挡页头操作按钮 |

---

### 1.2 记住窗口尺寸功能的七个实测缺陷

当前 `docs/architecture/data-storage.md` 声称 `settings-window.json` 会保存“设置窗口上次关闭时的大小、位置与所用布局”，但实际代码链路存在多处断裂，导致**记住窗口尺寸功能实际上处于完全失效状态**：

```mermaid
flowchart TD
    A["用户拖大设置窗口并关闭"] --> B["bounds::save() 写入 settings-window.json<br/>(x, y, width, height, layout)"]
    B --> C{"关闭时是否最大化?"}
    C -- "是" --> D["直接 return 跳过保存!<br/>连 layout 和最大化状态全丢"]
    C -- "否" --> E["下次 open() 读取 settings-window.json"]
    E --> F["❌ mod.rs:67 彻底无视 saved.width / saved.height<br/>强行使用 wanted_for(layout) = 1255×1193 / 1080×860"]
    F --> G["窗口创建完成后挂载 SettingsWindow.tsx"]
    G --> H["❌ SettingsWindow.tsx:106 再次调用 setSettingsWindowLayout(layout, false)<br/>后端再次强行 resize_to_logical(wanted_for(layout))"]
    H --> I["用户拖好的尺寸被彻底覆盖"]
```

具体 7 项缺陷清单：

1. **只存不读（`src/desktop/tauri/src/settings_window/mod.rs:60-76`）**：`bounds::save` 把 `width` 和 `height` 写进了 `settings-window.json`，但 `open()` 里直接写 `let wanted = sizing::wanted_for(layout);`，**从未读取 `saved.width` 与 `saved.height`**。
2. **前端挂载二次强行覆盖（`SettingsWindow.tsx:105-115` + `mod.rs:197-229`）**：窗口加载后前端 `useEffect` 立即调用 `setSettingsWindowLayout(initialLayoutRef.current, false)`，后端 `set_settings_window_layout` 再次用固定默认尺寸调用 `resize_to_logical`，把任何已恢复的尺寸覆盖掉。
3. **默认尺寸 `1255 × 1193` 脱离主流屏幕比例（`sizing.rs:19-22`、`tauri.conf.json:85-86`）**：`1193px` 逻辑高度在 1080p@100%（工作区高 ~1040）、1080p@125%（~824）、MacBook 14"（~900–982）上全部超高，每次打开都被 `fit()` 顶满整个屏幕高度；而在 4K 100% 屏上又变成近似正方形的巨窗。
4. **不记忆最大化状态，且最大化关闭时跳过所有保存（`bounds.rs:35`）**：`if window.is_minimized() || window.is_maximized() { return; }` 导致最大化关闭后下次不恢复最大化，且顺带丢弃新切换的 `layout`。
5. **仅在关闭/退出时保存，缺少事件追踪与防抖落盘**：窗口在 `Resized` / `Moved` 时不记录“最近一次普通态矩形”，导致「调好尺寸 → 点最大化 → 关闭」或异常退出/开发重启时尺寸丢失。
6. **恢复时缺少位置与尺寸的联合安全钳制 + 贴边窗口被误缩**：
   - `title_bar_on_screen` 只检验左上角 `(x, y)` 加上 `120×24` 是否在屏内，外接屏分辨率降低或换屏后，右侧/底部可能伸出屏幕外；
   - `sizing::fit` 固定扣除 `SCREEN_MARGIN * 2 = 96px`，如果用户主动拖了一个全高半屏窗口，按 `fit()` 恢复会被强行往内缩掉 96px；
   - 跨 DPI 多屏（如 Windows 150% + 100%）先用 `from_config` 在主屏建窗再 `set_position` 移到副屏，可能触发 `WM_DPICHANGED` 造成尺寸漂移。
7. **布局切换与自定义尺寸冲突**：每次切换「以岛为中心 ↔ 经典侧栏」都会无条件覆盖回硬编码默认尺寸，完全不尊重用户手动调整过的大小。

---

## 二、方案 A：设置窗口响应式布局体系

### 2.1 核心原则：两档宽度模型 + 居中对称 + 三线对齐

设置页天然分为两类信息形态，不能一刀切：

- **表单配置型（`standard`，默认）**：行结构是「左标题说明 + 右开关/下拉/滑块」。如果在大屏上拉到 1800px，左右眼动距离过长，极难操作。应限制在舒适阅读宽度 **`880px`**，但在宽屏下**水平居中**（两侧对称留白，消除单侧黑洞）。
- **画廊/网格/双栏/看板型（`wide`）**：包含多列卡片、主从双栏、空间看板或宽表格。宽屏下应舒展开来，上限设为 **`1440px`** 并居中，避免在 4K/带鱼屏下失控拉成 10 列。

各页面宽度档位归类如下：

| 档位 | 最大内容宽度 | 包含页面 |
|---|---|---|
| **`wide`（宽画布）** | **`1440px`** | `pluginMarket`（插件市场）、`pluginsV3`（已装插件）、`pluginSettings`（插件设置中心主从双栏）、`overview`（概览卡片墙）、`isf-cards`（全部功能卡片墙）、`shortcutsReference`（快捷键速查表）、`actions`（动作管理）、`sideDocks`（侧边翼空间看板）、`pluginDiagnostics`（运行诊断表格）、`islandLayout` / `islandPanel`（岛屿布局预览与编辑器）、`agents`（Agent 钩子与状态卡片网格） |
| **`standard`（舒适表单）** | **`880px`** | 其余全部表单/开关配置页（通用、外观与主题、行为、待办、日历、音乐、翻译、剪贴板、文件中转、截图、语音、计时与提醒、消息、AI 服务、Agent 其余标签、本机接口、关于等） |

> **关键设计**：在两套布局（`LayoutEditor` 与 `IslandFirstLayout`）的详情根容器上打上统一属性 `data-page-width="standard" | "wide"`，让页面自己声明宽度档位（在 `categories` 或统一映射表里维护，单一真相来源）。

---

### 2.2 关键 CSS 实现技巧：零 DOM 侵入的对称居中与三线对齐

为了同时满足 **「宽屏居中」「滚动条贴在窗口最右侧」「页头 / 标签栏 / 正文左右边缘 100% 对齐」「不破坏现有换页动效选择器」** 四个目标，用纯 CSS 变量计算对称内边距，而不用 `max-width` 截断外层容器：

```css
.settings-content,
.isf-detail {
  --settings-content-max: 880px;
  --settings-pad-inline: 28px;
  --settings-gutter: max(
    var(--settings-pad-inline),
    calc((100% - var(--settings-content-max)) / 2)
  );
}

[data-page-width="wide"] {
  --settings-content-max: 1440px;
}

.settings-stage .editor-panel {
  grid-template-columns: minmax(0, 1fr);
  padding: 6px var(--settings-gutter) 28px;
  container: settings-panel / inline-size;
}

.settings-stage .settings-page__header,
.isf-detail__head {
  max-width: none;
  padding-inline: var(--settings-gutter);
}

.settings-stage .settings-tabs,
.isf-detail__note {
  max-width: none;
  padding-inline: var(--settings-gutter);
  margin-inline: 0;
}
```

**为什么这套方案特别干净**：
1. **页头、标签栏、提示条、正文四者天然共享同一条左右基准线**：不会再出现图 2 中右上角按钮漂到天边、正文缩在左边、标签底线在 908px 截断的割裂感。
2. **滚动条始终贴紧窗口最右边缘**：`.editor-panel` 占满 100% 宽度，只是内部通过 `padding-inline` 居中内容，鼠标贴窗口右边滚轮/拖滚动条完全符合桌面软件直觉。
3. **Windows 右上角窗口按钮智能避让**：在经典侧栏（Windows 无标题栏）下，`.settings-page__header` 的 `padding-right` 写为 `max(146px, var(--settings-gutter))`——宽屏居中时右侧留白本身就大于 146px，完全对称不偏移；中/窄屏时自动保护右上角最小化/最大化/关闭按钮不被操作区压住。
4. **macOS 与浅色模式零冲突**：`SettingsMac.css` 只需设置 `--settings-pad-inline: 28px`，无需覆盖任何固定像素宽度。

---

### 2.3 宽屏多列网格自适应改造

放开宽画布后，同步升级内部卡片网格，使其从窄屏到 1440px 自然流式增减列数：

| 模块 | 现状（问题） | 改造后 |
|---|---|---|
| **插件市场卡片**（`.market-grid`） | 写死 `repeat(2, minmax(0, 1fr))` | `grid-template-columns: repeat(auto-fill, minmax(min(100%, 300px), 1fr))`（~320px 1列、~620px 2列、~940px 3列、~1260px 4列） |
| **插件市场套餐区**（`.market-bundle`） | 复用 `.market-grid` 仅 2 列 | 复用新流式网格，或独立 `minmax(min(100%, 320px), 1fr)`，宽屏并排多套不留空 |
| **插件市场筛选工具栏**（`.market-toolbar`） | 工具栏与搜索栏强行垂直堆叠 | 宽容器（`@container settings-panel (min-width: 960px)`）下搜索框限制最大宽度或与切换胶囊更协调排布，避免搜索框拉成 1300px 细长条 |
| **已装插件推荐区**（`.plugin-suggest__grid`） | 写死 `repeat(4, minmax(0, 1fr))` | 改为 `repeat(auto-fill, minmax(min(100%, 200px), 1fr))`，中屏平滑变 2–3 列、宽屏 4–5 列 |
| **插件设置中心**（`.plugin-hub__grid`） | 左栏上限 `212px` | 宽容器（`>= 960px`）下左栏放宽为 `minmax(220px, 260px)`，右栏内容区保持清晰留白 |
| **全部功能卡片**（`.isf-cards__grid`） | 无最大宽度限制，超宽屏铺成 8+ 列 | 纳入 `wide` 档（上限 `1440px` 居中），`minmax(min(100%, 270px), 1fr)` 稳定在 1–4/5 列 |
| **岛屿布局 / 概览 / 动作 / 快捷键** | 已有 `auto-fill` 但被 `860px` 锁死 | 自动受益于 `1440px` 宽画布，核对每项 `minmax()` 下限防止卡片过窄或过宽 |

---

### 2.4 用 `@container` 彻底替代误用的 `@media`，修好中/窄屏

给 `.editor-panel` 加上 `container: settings-panel / inline-size;`（CSS 规范中 `inline-size` containment 不破坏内部 `position: sticky` 吸顶预览），将所有依赖“内容区可用宽度”的断点迁移到 `@container settings-panel`：

1. **统一内容区容器断点阶梯**：
   - **宽容器（`>= 960px`）**：3–4 列网格、插件设置中心加宽左栏、市场工具栏舒展排布。
   - **标准容器（`620px – 959px`）**：2 列网格、双栏布局、水平控件行。
   - **紧凑容器（`< 620px`）**：
     - `SideDockSpatialBoard` 三栏看板 → 单列堆叠；
     - `SideDockSettings` 3/4 列模式卡、2 列精细网格 → 2 列 / 1 列；
     - `PanelEditor` 双栏 → 单列；
     - `MailSettings` 双栏表单 → 单列；
     - `SettingsSliderRow` 滑块行 → 标题与滑块上下分行；
     - `PageSwitchGroup` / `PluginPage` 对应降级。
   - **极窄容器（`< 480px`）**：
     - `.settings-row__main` 允许 `flex-wrap: wrap`，且 `.settings-row__control` 在折行后右对齐或铺满，彻底解决文字被压成竖排单字的问题；
     - `.market-grid`、`.plugin-hub__grid` 降为单列；
     - `RingSettingsGroup` / `SettingsChoiceCards` 按最小卡片宽自动换行（兼顾 `docs/design/settings.md` 里主题选择卡的显式要求，主题页单独豁免）。

---

### 2.5 壳层（顶栏 / 侧栏 / 浮层 / DevBar）响应式修复

针对不同窗口宽度，建立清晰的**窗口级壳层断点**（这里才应该用 `@media`）：

| 窗口宽度区间 | 经典侧栏（`LayoutEditor`） | 以岛为中心（`IslandFirstLayout`） | 公共浮层与工具 |
|---|---|---|---|
| **`>= 1100px`（宽屏）** | 侧栏 `220px`，内容区居中（880 / 1440） | 顶栏单行完整展示；`IslandMap` `300px` / `SideNav` `212px`，内容区居中 | 搜索框 `220px`，布局按钮带文字 |
| **`860px – 1099px`（常规）** | 侧栏 `212px`，内容区平滑铺满或居中 | 顶栏保持单行；`IslandMap` `260px` / `SideNav` `188px`；搜索框弹性收缩 `140–200px` | 顶栏绝不折行 |
| **`680px – 859px`（中窄）** | `< 760px` 侧栏收成 `52px` 图标列（修复悬停展开时隐藏已展开父文件夹的 bug，增加点击展开/固定触发，改善键盘可达性） | 顶栏**不折行**：Tab 栏横向滚动+渐隐、搜索框收成图标按钮（点击原地展开弹层）、布局切换按钮收成紧凑图标+tooltip；`IslandMap` 隐藏顶部示意图、列表缩至 `176px`；`SideNav` 缩至 `164px` | 浮层增加 `max-width: calc(100vw - 24px)` |
| **`< 680px`（极窄）** | 同 52px 图标列 | 方案选项见第五节（推荐把 `SideNav` / `IslandMap` 转为页头下方横向胶囊切换或折叠抽屉，或将窗口 `minWidth` 提升至 `680px`） | `DevBar` 统一放左下角或低干扰区，彻底不再与页头操作按钮重叠 |

> **修复截图 1 中的 `DevBar` 碰撞**：在经典布局中，将 `.dev-bar` 从顶部正中（会撞到页头右侧按钮）改到侧栏底脚或统一与以岛为中心一致的左下角安全区，仅开发版可见，永不遮挡按钮。

---

## 三、方案 B：设置窗口尺寸、位置与最大化状态记忆

### 3.1 `settings-window.json` 数据模型升级（完全向后兼容）

继续沿用应用数据目录（`home_dir::fuyu_home()`）下的 `settings-window.json`，不新增文件，不污染 `BACKUP_KEYS` 和跨设备同步（窗口几何纯属本机显示器相关状态）。

```json
{
  "version": 2,
  "x": 180,
  "y": 96,
  "width": 1120,
  "height": 760,
  "maximized": false,
  "layout": "island",
  "sizes": {
    "island": { "width": 1120, "height": 760 },
    "classic": { "width": 980, "height": 720 }
  }
}
```

**兼容性规则**：
- 旧版文件（无 `version`、`maximized`、`sizes` 字段）：`#[serde(default)]` 无缝反序列化；若旧文件记录的 `width/height` 合法，直接作为对应 `layout`（或全局）的恢复尺寸；
- 校验：`width`/`height` 必须 `is_finite() && > 0.0`，非法值回退默认值。

### 3.2 更合理的首次默认尺寸

将不切实际的 `1255 × 1193` 调整为贴合主流桌面/笔记本比例的默认值（同时更新 `sizing.rs` 与 `tauri.conf.json`）：

| 布局 | 当前默认（问题） | 建议新默认 | 理由 |
|---|---|---|---|
| **`island`（以岛为中心）** | `1255 × 1193`（99% 笔记本高度直接爆屏） | **`1120 × 760`** | 在 1440×900 / 1536×824 / 1920×1040 上均有舒适留白；右侧正文约 `820–900px`，完整展示收起条三栏与两列插件市场卡片 |
| **`classic`（经典侧栏）** | `1080 × 860`（125% 缩放屏高度超标） | **`980 × 720`** | 右侧正文约 `768px`，小屏笔记本不顶天立地，观感轻盈 |

> 注意区分 **`fit_default`（首次默认尺寸适配）** 与 **`clamp_saved`（恢复用户已保存尺寸）**：
> - 首次默认尺寸：`min(wanted, work_area - SCREEN_MARGIN * 2).max(min_size)`，留出 48px 呼吸边距；
> - 恢复用户已保存尺寸：`min(saved, work_area).max(min_size)`，**不扣 96px 边距**！这样用户手动拖出来的贴边、半屏、全高窗口下次打开能 100% 原样还原。

---

### 3.3 完整生命周期闭环设计

```mermaid
sequenceDiagram
    participant U as 用户 / 操作系统
    participant R as Rust settings_window
    participant F as 前端 SettingsWindow.tsx
    participant D as settings-window.json

    Note over R,D: 1. 打开设置窗口 open()
    R->>D: 读取 SavedBounds (x, y, maximized, layout, sizes)
    R->>R: 匹配目标显示器 (原显示器 -> 回退岛所在屏)
    R->>R: 确定目标尺寸: saved.sizes[layout] -> saved.size -> fit_default(layout)
    R->>R: clamp_bounds_to_work_area(rect, work_area, min_size)
    R->>R: 创建隐藏窗口 + 设置位置与尺寸 (跨 DPI 屏安全处理)
    F->>R: 挂载完成 -> sync_settings_window_layout(layout) (仅同步不覆盖用户尺寸)
    F->>R: show_settings_window()
    R->>R: 若 saved.maximized == true，先 show 再 maximize()

    Note over U,D: 2. 运行期间拖动 / 缩放 / 最大化
    U->>R: WindowEvent::Moved / Resized
    R->>R: 若正在播放布局切换动画 -> 忽略中间帧
    R->>R: 若非最小化且非最大化/全屏 -> 更新内存 normal_rect & sizes[active_layout]
    R->>R: 记录当前 maximized 状态，触发 400ms 防抖落盘
    R->>D: 防抖到期写入 settings-window.json

    Note over U,D: 3. 关闭窗口 / 退出应用
    U->>R: CloseRequested / quit_island / 托盘退出
    R->>D: 立即 flush 内存最新状态 (含 normal_rect + maximized + layout)
```

关键工程细节：

1. **彻底消除「前端挂载覆盖尺寸」**：
   - 把当前 `set_settings_window_layout(layout, animate)` 拆成明确的两个语义：
     - **初始化同步**（窗口首次挂载时）：前端传本地 `fuyu-settings-layout` 给后端；如果和 `open()` 读到的 `layout` 一致，**什么也不做**（不改窗口大小）；只有当首次升级或异常不一致时才同步状态。
     - **用户主动切换布局**：`switch_settings_window_layout(layout, animate)` —— 如果当前窗口处于最大化/全屏态，仅更新 `ACTIVE_LAYOUT` 并落盘，**不动窗口尺寸**；普通态下按选定策略（见第五节决策 2）决定是否平滑动画缩放。
2. **动画期间防污染（Guard Flag）**：
   - `window_frame::resize_to_logical`（macOS / Windows）在开始布局切换动画时递增/置位一个 `PROGRAMMATIC_RESIZE_UNTIL` 或原子计数，动画结束（或最后帧落定后 100ms）再恢复监听，避免动画中间帧通过 `WindowEvent::Resized` 被误保存为用户尺寸。
3. **最大化状态的正确保存与还原**：
   - 内存中常驻 `SettingsWindowTracker`（记录最新一次普通态的 `normal_rect: { x, y, width, height }`、`maximized: bool`、`sizes`、`layout`）；
   - 当用户最大化后直接关闭窗口时，落盘的是 **`{ ...normal_rect, maximized: true, layout }`** —— 下次打开窗口先按 `normal_rect` 初始化，再调用 `window.maximize()`；用户之后点击「还原窗口」按钮时，系统能准确还原到原来的普通窗口大小与位置！
   - macOS 注意事项：macOS 点击绿灯默认可能进入原生 FullScreen 或 Zoom（`isZoomed`），只持久化 `is_maximized`（非原生全屏空间），避免下次打开莫名切入黑屏全屏桌面。
4. **位置与尺寸联合钳制（防外接屏拔除 / 缩放变更越界）**：
   - 恢复 `(x, y, width, height)` 时，先找包含窗口中心或顶栏的显示器；找到后：
     - `w = saved.width.clamp(min.width, work.width)`
     - `h = saved.height.clamp(min.height, work.height)`
     - `x = saved.x.clamp(work.left, work.right - w_phys)`
     - `y = saved.y.clamp(work.top, work.bottom - h_phys)`
   - 若没有任何显示器命中（例如外接副屏已断开），则切到岛所在显示器并按 `centered(screen, size)` 居中打开。
5. **跨 DPI 多屏初始尺寸防漂移（Windows）**：
   - 在 Windows 上，如果目标屏幕与主屏 `scale_factor` 不同，创建隐藏窗口后使用目标屏幕的 `scale_factor` 计算物理 `(x, y, w, h)` 并调用 `SetWindowPos` 一次性落位，避免 `from_config` 按主屏 DPI 创建后再 `set_position` 触发二次缩放偏移。

---

## 四、实施拆分与验证计划

如果方案确认，建议按 3 个清晰可验证的阶段提交落地：

1. **阶段 1（后端窗口尺寸与状态持久化）**：
   - 升级 `src/desktop/tauri/src/settings_window/{bounds.rs, sizing.rs, mod.rs}` 与 `platform/window_frame.rs`（macOS + Windows）；
   - 同步更新 `tauri.conf.json` 默认尺寸与 `docs/architecture/data-storage.md`；
   - 补齐 `settings_window` 单元测试（旧格式迁移、各布局尺寸记忆、最大化保留普通态、多屏越界钳制、贴边全高窗口不被误缩）。
2. **阶段 2（前端宽屏居中 + 双档宽度 + 多列流式网格）**：
   - 建立 `--settings-content-max` / `--settings-gutter` 体系，对齐两套布局的页头、标签栏、提示条、正文与 Windows 窗口按钮避让；
   - 升级插件市场、已装插件推荐、插件设置中心、全部功能卡片等宽屏流式网格；
   - 修复经典布局 `DevBar` 位置冲突。
3. **阶段 3（中/窄屏容器查询与壳层收口 + 回归验证）**：
   - 迁移误用 `@media` 的页面到 `@container settings-panel`；
   - 修复 `.settings-row__main` 极窄换行、`.isf-bar` 窄屏防折行与浮层防溢出、经典窄侧栏交互细节；
   - 补充多视口宽度（`580/680px`、`960px`、`1280px`、`1800px`）回归测试与快照校验，并在 Windows / macOS 真机核对。

---

## 五、需要你拍板的 3 个关键决策

在动工前，请确认以下 3 处交互取舍（可在各章节旁点「批注」后右上角「复制反馈」发回）：

| 决策项 | 推荐方案 | 备选方案 |
|---|---|---|
| **1. 宽屏内容区策略** | **两档宽度 + 居中对称**：表单页上限 `880px` 居中，网格/画廊/看板/双栏页上限 `1440px` 居中；页头与标签栏严格跟随同一轴线 | 全部页面统一放宽至 `1200–1440px` 铺满（风险：表单页开关离文字过远） |
| **2. 切换布局时的尺寸行为** | **选项 A（按布局分别记忆）**：两种布局各自记住最后一次手动尺寸；切布局时，目标布局调过就平滑到记忆尺寸，没调过才用默认尺寸；最大化时切布局保持最大化 | **选项 B（全局统一尺寸）**：一旦用户手动调过窗口尺寸，之后切换布局不再改变窗口大小，只做内部界面切换 |
| **3. 极窄窗口下的最小宽度与侧栏** | **适度提高 `minWidth` 到 `680px`**（原 `580px`），同时优化 680–860px 下顶栏单行不折行与紧凑侧栏，保证任何设置页都不挤爆 | **保持 `minWidth: 580px`**，在 `< 720px` 时将「以岛为中心」的二级侧栏折叠为顶部下拉/抽屉切换（改动略多，但支持极小半屏窗口） |
