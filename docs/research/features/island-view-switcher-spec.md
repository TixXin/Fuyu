# 岛内高频视图 / 风格切换控件规范调研与落地方案（#1803）

> 状态：已落地（任务 [D193](/docs/tasks/0-archive/D/D193.md)，issue #1803）。规范以 [design/view-controls.md](../../design/view-controls.md) 为准，下面是做之前的调研。

> 日期：2026-12-08。问题：评估并完善 issue #1803 提出的「岛内高频视图/风格下拉切换控件统一交互与视觉规范」，结合全网主流设计系统、标杆效率软件、无障碍标准与 #1801 已落地代码现状，整理可执行的规范方案与后续演进路线。范围：Apple HIG（macOS / Liquid Glass）、Microsoft Fluent 2 / WinUI 3、GitHub Primer、W3C WAI-ARIA APG 与 WCAG 2.2、Nielsen Norman Group（NN/g）、Linear、Todoist、Notion、Figma、VS Code、macOS 刘海/灵动岛类桌面工具（NotchNook / Alcove / BoringNotch / DynamicLake），以及本仓 #1801（`779e52ef1`）涉及的 5 个面板与剪贴板、音乐页现状。相关任务：[D193](../../tasks/0-archive/D/D193.md) / [#1803](https://github.com/TixXin/Fuyu/issues/1803)（后续增量接入：[D192](../../tasks/0-archive/D/D192.md) / [#1805](https://github.com/TixXin/Fuyu/issues/1805)，正式规范见 [view-controls.md](../../design/view-controls.md)，参考已合入样板 [#1801](https://github.com/TixXin/Fuyu/pull/1801)）。

---

## 结论与建议

### 1. 对 #1803 方向的总体判断

**#1803 的核心方向完全正确，且高度契合桌面端与现代效率软件的行业共识：**

1. **职责三分**（「看的方式」归视图胶囊、`⋯` 专注动作、低频/重量配置留设置页）与 Apple HIG（Pop-up vs Pull-down）、Fluent 2（DropDownButton vs CommandBar `⋯`）、Linear（Display Options）、Todoist（Display 菜单）及 Notion/Figma 的实践完全一致。
2. **显式胶囊（`图标 + 短名 + ▾`）替代无字图标与悬停才现（`opacity: 0`）**，直接解决了 NN/g 反复验证的「纯图标可发现性差」与「悬停显露交互成本高、键盘/触控失效」两大经典可用性问题。
3. **就近摆放 + 窄宽折叠为 `图标 + ▾` + Portal 钳位在岛边界内**，非常贴合浮屿 360–560px 窄悬浮岛与液态玻璃/深浅色双主题的约束。

### 2. 结合 #1801 现状审计发现的 7 个必须补齐的规范缺口

在直接把 #1803 写成 `docs/design/` 正式规范并推广到剪贴板、音乐页与第三方 v3 插件之前，必须先收口以下 7 处实测发现的问题：

| 优先级 | 问题 | #1801 / 现状具体表现 | 规范与方案建议 |
|---|---|---|---|
| **P0** | **菜单把「当前已选」标成 `disabled`** | `TodoIslandHeader.tsx` 对当前排序/已完成方式设 `disabled: true`，导致选中项被 `RowMenu.css` 压成 `opacity: 0.45`（看起来像不可用），且被键盘方向键跳过 | **禁止用 `disabled` 表达已选中**；扩展 `RowMenu` 原生支持 `selection: "radio" \| "checkbox"`，渲染 `role="menuitemradio"` / `role="menuitemcheckbox"` 与 `aria-checked`，保持正常对比度 |
| **P0** | **两套弹层实现割裂、键盘焦点不一致** | `RowMenu`（消息/计时器/待办/额度）与 `AgentArrangeButton`（会话区）各写一套 Portal 定位与键盘逻辑；`AgentArrangeButton` 缺键盘打开自动聚焦、`radiogroup` 方向键导航，且 `:focus-visible` 写了 `outline: none` | 明确定义**两级标准弹层**（单维 `ViewMenu` + 多维 `DisplayPopover`），抽取共享 `<ViewPill>` 触发器与统一弹层基座，统一焦点环（`--color-focus-ring`）与键盘模型 |
| **P0** | **多维菜单缺分组与选择语义混乱** | `AgentUsageMenu` 把布局、形态、来源、字段、最紧迫、重置时间 6 类项平铺成一个 10+ 项无分组列表；消息/计时器用勾选替换原图标，额度栏用透明占位勾选，待办用箭头/勾选互换 | 制定统一菜单排版：**单选组（Radio）**与**开关组（Checkbox）**分区并带组标题和分割线；左侧预留固定勾选槽位（或右侧独立勾选），不靠禁用态或随机换图标表达状态 |
| **P1** | **`@container (max-width: 440px)` 锚点未在所有面板声明** | `ViewPill.css` 依赖 `@container`，但 Agent 和待办面板未设 `container-type: inline-size`，实际命中的是 `.stage`（整窗宽）而非面板宽 | 规范强制要求承载 `ViewPill` 的内容面板/顶栏声明命名容器（如 `container: island-panel / inline-size`），并配合左侧页签 `min-width: 0` 防止中英文混合挤压 |
| **P1** | **多维触发器文案拼接过长易截断** | `TodoIslandHeader` 拼出 `手动 · 折叠`（英文如 `Manual · Fold` 极易被 `max-width: 96px` 截断）；若再加筛选维将无法扩展 | 明确触发器文案策略：**单维/主维主导**显示当前值短名（如 `三栏`、`便当`）；**多维并列无单一主维**时显示固定类别短名（如 `显示` / `排序`）+ 非默认状态圆点提示，禁止拼接 `A · B` |
| **P1** | **点选后「立即关闭」vs「保持展开」无统一规则** | 额度栏所有项 `keepOpen: true`，待办选完排序即关闭导致改「排序 + 已完成」要点两次 | 明确**交互闭环规则**：单维互斥选择（消息布局、计时器布局）点选即关；多维面板/多选开关（Agent 会话、额度栏、待办显示）点选保持展开，点外部/`Esc`/收岛关闭 |
| **P2** | **未覆盖插件 v3 SDK 与特殊面板边界** | `packages/plugin-base` 尚未提供视图胶囊标准样式/组件约定；音乐页在 `docs/design/island.md` 有「极简无卡片、操作悬停出现」既有用户确认约定 | 规范同步给出剪贴板、音乐页的适配评估（音乐页保留克制方案待用户拍板），并为 v3 插件定义 CSS 类/Token 复用路径 |

### 3. 推荐落地路径（三步走）

1. **Step 1（定规范）**：在 `docs/design/` 新增独立文档 `docs/design/view-controls.md`（并在 `docs/design/README.md` 挂索引），沉淀下方第 4 节完整规范。
2. **Step 2（补齐共享组件并收口 #1801 遗留差异）**：抽取 `<ViewPill>`、`RowMenu` 增强（`menuitemradio`/`menuitemcheckbox` + 选中态样式）与 `<DisplayPopover>`，修复待办 `disabled` 选中态、额度栏分组、`AgentArrangeButton` 键盘可访问性与面板 `@container` 容器声明。
3. **Step 3（按需扩展新面板与插件）**：优先接入剪贴板（隐私遮罩 + 收藏置顶 + 独立窗布局切换）；音乐页按用户确认的克制方案收拢歌词展示选项；同步开放给官方与第三方 v3 插件。

---

## 全网调研详细整理

> 以下所有来源链接与内容核验日期均为 **2026-12-08**。

### 一、桌面操作系统设计规范（Apple HIG & Microsoft Fluent 2）

| 维度 | Apple HIG（macOS / Liquid Glass） | Microsoft Fluent 2 / WinUI 3 | 对浮屿的直接启示 |
|---|---|---|---|
| **控件语义区分** | 严格区分 **Pop-up button**（互斥状态选择：选中后更新按钮文字，如布局/对齐）与 **Pull-down button**（命令集合：按钮文案固定，点击执行动作） | 区分 **DropDownButton**（无默认动作，纯展开选项列表）、**SplitButton**（左默认动作 + 右展开变体）、**CommandBar**（主命令平铺 + 低频进 `⋯` 溢出菜单） | 浮屿的**视图胶囊 = Pop-up / DropDownButton**；**`⋯` = Pull-down / CommandBar 溢出菜单**，两者语义天然正交，不应混装 |
| **菜单项类型** | 菜单内明确区分普通命令、互斥单选（勾选）、独立开关（勾选）与分组分割线；破坏性动作标红并分组隔离 | `MenuFlyout` 原生提供 4 种语义项：`MenuFlyoutItem`（动作）、`RadioMenuFlyoutItem`（单选）、`ToggleMenuFlyoutItem`（开关）、`MenuFlyoutSeparator`（分组） | `RowMenu` 不应把所有项都当普通 `menuitem`，必须区分「动作 / 单选 / 开关」三种语义 |
| **视图切换形态** | 同内容少量视图（2–4 种）且空间充足时推荐 **Segmented Control**；空间紧凑或选项 ≥ 4 时回退 Pop-up 菜单；多维临时控制用 **Popover** | 紧凑工具栏用 `DropDownButton` + `MenuFlyout` 或自定义 `Flyout`；窗口变窄时通过动态溢出保留高优先级项 | 岛宽仅 360–560px，放不下 4–6 项分段控件，**胶囊触发器 + 分级弹层**是最优解；而高频率分类（如剪贴板全部/收藏/图片/文件）继续保留横向芯片 |
| **液态玻璃 / 材质** | Liquid Glass 仅用于浮在内容之上的导航与控件层，避免在控件背后再叠多层不透明厚重底框，菜单/弹层保持统一折射与轻盈轮廓 | 弹层使用 Acrylic/Mica 或明确浮层底色 + 细腻 1px 描边 + 轻投影，深浅主题对比度一致 | 视图胶囊用 `--overlay-rgb` 半透明中性底与细边框，弹层走 `--popover-fill` / `--island-background-color`，禁止写死深色透明度 |

### 二、标杆效率软件与紧凑桌面 HUD 范式对比

| 产品 | 视图/显示入口 | 弹层结构与交互 | 与 `⋯` / 设置的边界 | 可借鉴的细节 |
|---|---|---|---|---|
| **Linear** | 内容区右上角独立 **Display** 按钮（带滑块/视图图标 + 文字），支持快捷键 `Shift + V` / `Cmd+B` | 非模态 Popover：顶部 Layout 分段切换（List/Board），中部 Grouping / Sub-grouping / Ordering 下拉，底部开关（Show empty groups、Display properties），**点选保持展开**，提供 **Reset to default** | 列表/视图操作留在页面；成员/工作流/集成等低频配置留 Settings；**明确区分 Filter（筛数据）与 Display（怎么展示）** | ① 清晰界定「显示属性」vs「筛选」；② 多维选项采用分段 + 开关紧凑面板，调完一次收手；③ 非默认状态支持一键恢复默认 |
| **Todoist** | 视图右上角独立 **Display（显示）** 入口 | 分区弹层：Layout（List/Board/Calendar/Table 图标+文字）、Sort、Group、Completed visibility；修改仅影响当前用户视图 | `⋯` 菜单专管对象动作（导出、复制、归档、删除、模板），与 Display 彻底分开 | 与浮屿待办页场景高度重合：**Display 管排布与已完成可见性，`⋯` 只管导出/清空等动作** |
| **Notion** | 数据库视图顶部内联工具栏（视图标签 + Filter / Sort / 视图设置），页面右上角 `⋯` | 高频切视图直接外露为标签；字段显示、分组、布局收在视图选项弹层 | 数据库「怎么看」在数据区顶栏，页面级动作（Duplicate / Export / Move / Delete）在右上 `⋯` | **高频内容切片（如待办今日/日程/归档、剪贴板全部/收藏/图片）保留平铺标签，不强塞进视图下拉** |
| **Figma / VS Code** | 核心模式切换置顶显式可见；视图辅助项靠近画布/编辑器顶栏右侧 | 避免多层嵌套子菜单；高频切换配套快捷键或命令面板 | 视图/布局靠内容区，全局偏好归左下齿轮 / 设置窗口 | 内容区就近控制原则（Proximity）：控件必须贴着它所影响的区域，不抢占全局顶栏 |
| **macOS 刘海/灵动岛类工具**（NotchNook / Alcove / BoringNotch / DynamicLake） | 展开岛面积高度受限（通常 400–620px 宽），普遍把页面切换放顶栏、把配置收进设置窗；多数竞品尚未建立统一的岛内视图切换体系 | 偏向极简图标或直接无视图切换（单一固定布局） | 轻量工具倾向把全部自定义塞进独立 Settings 窗口 | 浮屿因支持多布局（Agent 5 视图、消息 6 布局、计时器 4 布局），**统一克制的就地视图胶囊正是差异化体验优势**，前提是不让岛变「小型设置页」 |

### 三、可用性与无障碍权威标准（NN/g、W3C WAI-ARIA APG、WCAG 2.2、GitHub Primer）

1. **为什么必须废除「无字图标」和「`opacity: 0` 悬停才现」**（NN/g）：
   - NN/g 图标可用性研究指出，除搜索、关闭、播放等极少数通用符号外，绝大多数抽象图标（如 `↑↓`、网格、滑块）都存在多义性，无标签图标会显著增加认知负担和试错成本。
   - 依赖悬停显露（Hover-reveal）会拉高交互成本（用户必须四处「扫雷」才能发现入口），且在键盘导航与触控屏（Windows 触屏本 / 二合一设备）下完全失效。
   - **因此**：默认态必须常驻可见（静态可发现），常规宽度优先「图标 + 短名 + ▾」；仅在空间确实不足时优雅退化为「图标 + ▾」，且必须配齐悬停提示与无障碍名称。
2. **渐进式披露的两层铁律**（NN/g Progressive Disclosure）：
   - 岛内视图控件面向**任务执行中的即时微调**（80% 高频场景），应做到「1 次点击展开、所见即所得、即时生效无确认按钮」。
   - 避免两层以上嵌套菜单（例如在岛内下拉菜单里再弹二级子菜单）：在 260–420px 高的展开岛里，二级飞出菜单极易撞边裁切或鼠标滑出误关。
3. **WAI-ARIA 交互模型二选一，不可混用**（W3C APG & GitHub Primer）：
   - **纯菜单列表（`role="menu"`）**：只包含 `menuitem`（动作）、`menuitemradio`（单选，`aria-checked`）、`menuitemcheckbox`（多选，`aria-checked`）；方向键 `↑/↓` 切换、`Home/End` 跳首尾、`Tab` 直接关闭并移出、`Escape` 关闭并把焦点还给触发按钮。**绝对不要用 `disabled` 表示「当前已选中」**——`disabled` 会告诉读屏器「此项不可用」并破坏焦点遍历。
   - **富结构面板（`role="dialog"` 非模态 Popover）**：当弹层内包含多行分段控件（`role="radiogroup"` + `role="radio"`）与开关（`role="switch"`）时，必须使用 `aria-haspopup="dialog"` + `role="dialog"`；打开后用 `Tab` 在各维度行间移动、用 `←/→` 在同一 `radiogroup` 内切换选项、`Escape` 关闭并还原焦点到触发按钮。
4. **最小触控/点击热区**（WCAG 2.2 SC 2.5.8 Target Size Minimum, Level AA）：
   - 所有可点击控件的命中盒至少 **24 × 24 CSS px**（或周围留足 24px 直径不重叠间距）。
   - 浮屿胶囊高度 **24px** 恰好踩在 AA 底线上：因此 CSS 必须写死 `min-height: 24px; min-width: 24px`，窄宽折叠后（`12px` 图标 + `3px` 间距 + `12px` 箭头 + `12px` 左右 padding = `39 × 24px`）合规，且与相邻 `⋯` 按钮之间必须保留 `≥ 4px` 间距；菜单项保持 `min-height: 28px`。
5. **响应退化用容器查询而非视口查询**（MDN Container Queries / Priority+）：
   - 岛屿主窗口是透明全屏/宽窗口，内部展开面板宽度随页面动态变化（例如系统监控 800px、日历 680px、普通面板 560px、窄屏/侧边翼 ≤ 420px），所以必须绑定**面板或顶栏自身**的 `container-type: inline-size`，而不能依赖 `@media (max-width: ...)` 或外层 `.stage`。

---

## 现状审计：#1801 已落地的 5 处实现逐项对比

对合入 `main` 的 `779e52ef1` 逐文件代码审查，现状如下：

| 面板 / 组件 | 触发器结构 | 弹层引擎与角色 | 选中态表达 | 点选后关闭 | 容器查询现状 | 发现的问题 |
|---|---|---|---|---|---|---|
| **Agent 会话区** (`AgentArrangeButton.tsx`) | `LayoutGrid` + 布局短名 + `▾` | 自建 Portal `role="dialog"`，分段行 `radiogroup` + 底部 `switch` | `.agent-arrange__option--on` 底色高亮 | 保持展开 | 面板未设 `container-type`，落到 `.stage` | ① 键盘打开不自动聚焦首个控件；② `radiogroup` 无 `←/→` 键盘切换；③ `:focus-visible` 写了 `outline: none`；④ 定位边界用 `.island__expanded` 与 `RowMenu` 的 `.island__surface` 不一致 |
| **Agent 额度栏** (`AgentUsageMenu.tsx`) | `SlidersHorizontal` + 布局短名 + `▾` | `RowMenu`（`items` 平铺） | `<Check>` 透明/不透明切换 | `keepOpen: true` | 面板未设 `container-type`，落到 `.stage` | ① 布局、形态、来源、字段、最紧迫、重置时间全部平铺无分组、无标题、无分割线；② 全部是 `role="menuitem"`，缺 `menuitemradio`/`menuitemcheckbox` 与 `aria-checked` |
| **待办页** (`TodoIslandHeader.tsx`) | `ArrowUpDown` + `排序短名 · 已完成短名` + `▾` | `RowMenu`（`groups` 2 组） | 换 `<Check>` + **`disabled: true`** | 立即关闭 | 面板未设 `container-type`，落到 `.stage` | ① **严重**：当前选中项设了 `disabled: true` 导致灰显（opacity 0.45）且键盘跳过；② 双维拼接文案在中英文下易被 `96px` 截断；③ 改完排序立刻关闭，再改已完成显示需二次打开 |
| **消息页** (`FeedMenus.tsx`) | 动态布局图标 + 布局短名 + `▾` | `RowMenu`（`items` 单维 6 项） | 选中项把原布局图标换成 `<Check>` | 立即关闭 | `MessageFeed.css` 已设 `container-type: inline-size` | ① 选中项替换了布局图标，扫视时丢失当前布局的图形对照；② 缺 `menuitemradio` 与 `aria-checked` |
| **计时器页** (`TimerChrome.tsx`) | 动态布局图标 + 布局短名 + `▾` | `RowMenu`（`items` 单维 4 项） | 选中项把原布局图标换成 `<Check>` | 立即关闭 | `TimerPanel.css` 已设 `container-type: inline-size` | 同消息页（图标被勾选替换、缺 `menuitemradio`/`aria-checked`） |

---

## 完整规范方案（建议作为 `docs/design/view-controls.md` 草案）

### 一、决策树：配置项应该放哪里？

```mermaid
flowchart TD
    Q1["用户修改该选项后，是否立即改变当前面板的展示方式？"]
    Q1 -->|否：账号/凭据/路径/快捷键/阈值/钩子| S["留设置窗口 (Settings)"]
    Q1 -->|是| Q2["这是执行动作还是改变展示状态？"]
    Q2 -->|"执行动作（导出/清空/刷新/全部已读/删除）"| M["放 ⋯ 动作菜单 (RowMenu)"]
    Q2 -->|"改变展示状态"| Q3["是否是面板的一级内容切片/主导航？（如今日/归档、全部/收藏/图片）"]
    Q3 -->|是| C["保留左侧横向芯片/页签 (.island-list-chips)"]
    Q3 -->|否：布局/形态/排序/分组/已完成可见性/轻筛选| Q4["该分区已有视图胶囊吗？"]
    Q4 -->|没有| V["放入分区顶栏右侧 1 个视图胶囊 (ViewPill)"]
    Q4 -->|已有| G["并入该分区现有视图胶囊的分组/多维弹层（禁止并排第二个）"]
```

#### 分层准入与禁止清单

- **允许进视图胶囊（How it looks）**：布局切换（单维 3–6 种）、指标形态（数字/进度条/圆环）、排序、分组、已完成/空组/次要字段显隐、隐私遮罩、轻量卡片动效开关。
- **留在 `⋯` 更多菜单（What to do）**：保存/导出、清空、全部已读、刷新、新建/写邮件、打开原应用、跳转来源详情与设置。
- **留在设置窗口（System & infrequent）**：账号与授权、数据源启停、路径与同步目录、快捷键、提醒策略与阈值、钩子安装与连接排障、外观主题与窗口行为。
- **数量硬约束**：
  - 每个视觉独立分区 **最多 1 个** 视图胶囊（如 Agent 页的「额度条」和「会话区」属于两个独立视觉区，各至多 1 个）；
  - 整个展开岛同一视口内 **最多 2 个** 视图胶囊；
  - 若同一行同时存在视图胶囊与 `⋯` 动作菜单，顺序固定为：**左侧内容页签/状态 → 弹性留白 → 视图胶囊 →（`4–6px` 间距）→ `⋯` 动作按钮**（视图在前、动作贴最右边缘，与 Linear / Todoist / Notion 视觉习惯一致）。

### 二、触发器规范（`<ViewPill>`）

1. **视觉规格（基于 tokens，适配深色 / 浅色 / 液态玻璃）**：
   - 高度固定 `24px`（`min-height: 24px; min-width: 24px`，守住 WCAG 2.2 AA 24×24 底线），圆角 `var(--radius-pill)`；
   - 默认态常驻可见（**严禁 `opacity: 0` 悬停才现**）：
     - 字色 `var(--text-2)`，底色 `rgba(var(--overlay-rgb, 255, 255, 255), 0.06)`，边框 `1px solid rgba(var(--overlay-rgb, 255, 255, 255), 0.09)`；
     - 悬停 / 展开态（`:hover`、`[aria-expanded="true"]`）：字色 `var(--text-1)`，底色 `0.12`，边框 `0.16`；展开时 `▾` 箭头可配合 `--motion-fast` 旋转 `180deg`（减少动画时直接切换，无旋转动画，符合 `docs/design/motion.md`）；
     - 键盘焦点（`:focus-visible`）：`outline: 2px solid var(--color-focus-ring-soft); outline-offset: -1px`；
     - 触发器容器必带 `data-window-drag="false"`，避免误触发窗口拖拽。
2. **内容结构（图标 + 短名 + ▾）**：
   - 左侧图标 `12px`（`strokeWidth={1.9–2}`）：单维布局菜单随当前布局切换对应语义图标（消息、计时器）；多维显示面板固定用类别图标（布局主导用 `LayoutGrid`，综合显示用 `SlidersHorizontal`，排序主导用 `ArrowUpDown`）；
   - 中间短名 `11.5px / 500`，单行省略 `max-width: 96px`：
     - **单维选择**或**有明确主维度（如布局）的多维面板**：显示当前主维度短名（如 `三栏`、`便当`、`气泡条`），不超过 4 个汉字 / 10 个英文字符；
     - **多维并列且无单一主维度（如待办的排序 + 已完成显示）**：显示固定短名（如 `显示` / `View` 或仅主维度 `手动`），当存在非默认筛选/隐藏项时在图标角或文字旁显示一个 `5px` 强调色小圆点（`var(--color-accent)`），**不再拼接 `A · B`**；
   - 右侧统一 `ChevronDown` `12px`（`opacity: 0.72`），提供明确下拉语义。
3. **窄宽自适应与容器查询要求**：
   - 任何放置 `<ViewPill>` 的面板容器（或顶栏容器）**必须显式声明** `container-type: inline-size`（推荐统一在 `.island__expanded` 内容区或各面板根节点设置）；
   - 当所在容器宽度 `≤ 440px` 时，`.island-view-pill__label` 隐藏，胶囊收缩为 `图标 + ▾`（`padding: 0 6px; gap: 3px`，整体约 `39 × 24px`）；
   - 同行左侧的页签栏/筛选芯片必须设 `min-width: 0`，允许横向滚动或压缩，视图胶囊自身 `flex: none` 不被压扁也不换行。
4. **悬停提示与无障碍名称（对齐 `IconButtonTooltip`）**：
   - 所有 `<ViewPill>` 必须设置完整 `aria-label` 与 `data-tooltip`，格式为 `<控制域> · <当前状态摘要>`（例如 `消息布局 · 三栏`、`排序与显示 · 手动 / 折叠已完成`）；
   - 宽岛下若短名被截断或窄岛收起文字时，悬停 400ms / 键盘聚焦后自动由 `IconButtonTooltip` 展示完整状态，不再使用原生 `title` 气泡。

### 三、分级弹层与交互一致性规范

按选项复杂度分为**两级标准弹层**，严禁面板各自手写第三套弹层：

| 级别 | 适用场景 | 组件与 ARIA 角色 | 视觉排版 | 点选后行为 |
|---|---|---|---|---|
| **L1：列表菜单（`ViewMenu` / 增强版 `RowMenu`）** | ① 单维互斥（3–6 项，如消息布局、计时器布局）；② 2–3 组纵向轻选项（如待办排序 + 已完成、Agent 额度栏） | `aria-haspopup="menu"` + `role="menu"`；组内互斥项用 `role="menuitemradio"`，独立开关用 `role="menuitemcheckbox"`，均带 `aria-checked` | 宽 `200–220px`，组间 `1px` 分割线 + `11px` 组标题；**左侧固定 14px 勾选槽位**（未选留空占位，不替换选项本身图标，或无选项图标时直接放勾选），选中项字色提亮为 `var(--text-1)` + `font-weight: 600`，**禁止设为 `disabled`** | **单维互斥：点选即关**（并视键盘触发还原焦点）；**多组或含 checkbox：默认 `keepOpen: true`**（点一次打开可连调多项） |
| **L2：紧凑多维面板（`DisplayPopover`）** | 3 个及以上维度并列、需要极紧凑横向排布避免过长滚动（如 Agent 会话区：布局 + 排序 + 分组 + 动效 + 隐藏已完成） | `aria-haspopup="dialog"` + `role="dialog"`；每行互斥维度为 `role="radiogroup"` + `role="radio"`（`aria-checked`），底部独立开关为 `role="switch"`（`aria-checked`） | 宽随内容自适应、钳位在面板宽内；每行「左固定宽标签（`--text-3`）+ 右紧凑分段按钮」，选中项高亮底色；底部与开关区用 `1px` 分割线隔开；维度 ≥ 3 且偏离默认时可在底栏右侧放轻按钮「恢复默认」 | **点选保持展开**；点击外部、按 `Escape`、窗口失焦或岛收起时关闭 |

#### 通用弹层铁律（L1 & L2 共同遵守）

1. **渲染与钳位**：统一 `createPortal` 渲染，定位边界统一钳位在 `.island__surface`（或独立弹窗根容器）内留 `8px` 边距；下方空间不足时自动向上翻转；仍超出时设 `maxHeight` 并允许内部垂直滚动（`overscroll-behavior: contain`）。
2. **收岛联动**：必须接入 `useIslandOverlayDismiss(open, close)`，收起岛、切页或切换悬浮层时立刻关闭，杜绝残留浮层。
3. **键盘无障碍**：
   - `Enter` / `Space` / `↓` 打开弹层并自动聚焦首个可用项（L1 聚焦当前选中项或首项；L2 聚焦首行选中项）；
   - L1 用 `↑` / `↓` / `Home` / `End` 导航，`Tab` 关闭并移出；
   - L2 用 `Tab` / `Shift+Tab` 在各维度行与开关间移动，在 `radiogroup` 内用 `←` / `→` 切换选项；
   - 按 `Escape` 阻止事件冒泡（防止直接把整个岛收起），关闭弹层并将焦点归还到触发按钮；
   - 所有可聚焦元素必须有清晰 `:focus-visible` 焦点环（`var(--color-focus-ring)`），禁止 `outline: none` 裸奔。
4. **动效与主题**：弹层入场遵守 `docs/design/motion.md`（仅透明度或微位移，`var(--motion-fast)` `var(--motion-ease)`，`prefers-reduced-motion` 时禁用）；背景和边框全部走 CSS 变量，确保深色岛、浅色岛、液态玻璃（Windows/macOS 透窗与壁纸回退）下均有足够对比度。

---

## 现有与后续面板落地评估

| 面板 | 当前状态 | 建议接入方式 | 关键取舍与注意点 |
|---|---|---|---|
| **AI Agent 会话区** | 已接入（#1801） | 升级为标准 `<ViewPill>` + `<DisplayPopover>`（L2） | 补齐面板 `container-type`、键盘自动聚焦、`radiogroup` 左右键、`:focus-visible` 焦点环，统一钳位到 `.island__surface`；可评估底部补一个「恢复默认」 |
| **AI Agent 额度栏** | 已接入（#1801） | 升级为标准 `<ViewPill>` + 分组 `ViewMenu`（L1） | **重点整改**：将目前平铺的 10+ 项拆成 4 个带标题分组（布局 / 展示形态 / 数据来源 / 显示项），使用 `menuitemradio` + `menuitemcheckbox`，保持 `keepOpen: true` |
| **待办页** | 已接入（#1801） | 升级为标准 `<ViewPill>` + 分组 `ViewMenu`（L1） | **重点修复**：移除选中项的 `disabled: true`；触发器文案改为固定 `显示`（或仅显示主排序名 + 非默认点），避免 `手动 · 折叠` 截断；多组菜单改为 `keepOpen: true` |
| **消息页 / 计时器页** | 已接入（#1801） | 升级为标准 `<ViewPill>` + 单维 `ViewMenu`（L1） | 补齐 `menuitemradio` + `aria-checked`；选项保留自身布局图标、勾选放固定槽位（左或右），方便视觉对照；保持点选即关 |
| **剪贴板（岛内 + 独立窗）** | 待评估 | **岛内**：保留左侧 `全部/收藏/图片/文件/#标签` 芯片，右侧在 `⋯` 前加 1 个 L1 `<ViewPill>`；**独立窗**：顶栏/底栏放 1 个 `<ViewPill>` 切标准/宽屏布局 | 岛内胶囊收纳：敏感信息遮罩模式（自动/全部/关闭）、置顶收藏优先；`⋯` 仍只保留清空历史等动作。**不要把分类芯片收进下拉** |
| **音乐 / 歌词页** | 待评估（**需用户确认**） | 收拢桌面歌词/任务栏歌词/歌词样式到一个克制的 `<ViewPill>`（或微透明胶囊） | 注意 `docs/design/island.md` 第 138 行有用户历史确认「音乐页极简无卡片，歌词偏移和音乐设置悬停才出现」。建议**保留极简感**，但把「歌词显示与样式」从 `opacity: 0` 改为柔和常驻态（如 `opacity: 0.65` → 悬停 `1`），或确认用户是否愿意在音乐页引入显式胶囊 |
| **v3 官方与第三方插件** | 待开放 | 在 `packages/plugin-base` 补充视图胶囊的样式约定与 `--fuyu-plugin-*` token 映射，并在插件开发文档写明规范 | 第三方插件页若提供多视图/排序/筛选，按同一规范摆在内容区顶栏右侧，避免每个插件各造一套按钮风格 |

---

## 工程实施拆解建议（供审批后建任务）

1. **文档规范落地**：新增 `docs/design/view-controls.md`，并在 `docs/design/README.md` 增加索引条目；在 `docs/design/island.md` / `agent.md` / `todos.md` 做交叉引用。
2. **共享组件与 #1801 收口重构**：
   - 新增 `src/desktop/ui/components/list/ViewPill.tsx`（封装图标、短名、箭头、非默认圆点、`data-tooltip`、`data-window-drag="false"`）；
   - 增强 `src/desktop/ui/components/list/RowMenu.tsx` & `RowMenu.css`（支持 `role="menuitemradio"` / `role="menuitemcheckbox"`、`selected` 态、固定勾选槽、选中高亮样式）；
   - 抽取 `src/desktop/ui/components/list/DisplayPopover.tsx`（通用化 `AgentArrangeButton` 的多维分段弹层，补全键盘焦点与 `:focus-visible`）；
   - 为 Agent、待办面板补齐 `container-type: inline-size`；修复待办 `disabled` 选中态、重构额度栏分组菜单；更新对应单测与回归测试快照。
3. **后续面板增量接入**：
   - 剪贴板面板 + 独立窗视图胶囊；
   - 音乐/歌词页视图选项（待用户确认是否调整原悬停显露规则）；
   - `packages/plugin-base` 暴露插件侧视图胶囊规范/样式帮助器。

---

## 来源

以下来源均于 **2026-12-08** 核验可访问（HTTP 200）：

- Apple Human Interface Guidelines — Pop-up buttons: https://developer.apple.com/design/human-interface-guidelines/pop-up-buttons
- Apple Human Interface Guidelines — Pull-down buttons: https://developer.apple.com/design/human-interface-guidelines/pull-down-buttons
- Apple Human Interface Guidelines — Toolbars: https://developer.apple.com/design/human-interface-guidelines/toolbars
- Apple Human Interface Guidelines — Menus: https://developer.apple.com/design/human-interface-guidelines/menus
- Apple Human Interface Guidelines — Popovers: https://developer.apple.com/design/human-interface-guidelines/popovers
- Apple Human Interface Guidelines — Segmented controls: https://developer.apple.com/design/human-interface-guidelines/segmented-controls
- Microsoft Learn (WinUI 3 / Fluent 2) — Buttons (DropDownButton / SplitButton): https://learn.microsoft.com/en-us/windows/apps/design/controls/buttons
- Microsoft Learn (WinUI 3 / Fluent 2) — Menus and context menus (MenuFlyout): https://learn.microsoft.com/en-us/windows/apps/design/controls/menus
- Microsoft Learn (WinUI 3 / Fluent 2) — Command bar: https://learn.microsoft.com/en-us/windows/apps/design/controls/command-bar
- Linear Docs — Display options: https://linear.app/docs/display-options
- Todoist Help — Customize your view in Todoist: https://www.todoist.com/help/articles/customize-your-view-in-todoist-J07vV8
- GitHub Primer — ActionMenu guidelines: https://primer.style/product/components/action-menu/guidelines/
- GitHub Primer — ActionList guidelines: https://primer.style/product/components/action-list/guidelines/
- W3C WAI-ARIA APG — Menu Button Pattern: https://www.w3.org/WAI/ARIA/apg/patterns/menu-button/
- W3C WAI-ARIA APG — Dialog Pattern: https://www.w3.org/WAI/ARIA/apg/patterns/dialog-modal/
- W3C WAI-ARIA APG — Disclosure Pattern: https://www.w3.org/WAI/ARIA/apg/patterns/disclosure/
- W3C WCAG 2.2 — Understanding SC 2.5.8 Target Size (Minimum): https://www.w3.org/WAI/WCAG22/Understanding/target-size-minimum.html
- Nielsen Norman Group — Progressive Disclosure: https://www.nngroup.com/articles/progressive-disclosure/
- Nielsen Norman Group — Icon Usability: https://www.nngroup.com/articles/icon-usability/
- MDN Web Docs — CSS Container Queries: https://developer.mozilla.org/en-US/docs/Web/CSS/CSS_containment/Container_queries
