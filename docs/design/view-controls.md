# 岛内视图与风格切换控件规范

全局方向见 [README.md](README.md)，动效档位见 [motion.md](motion.md)，悬停名称见 [island.md](island.md)「图标按钮的悬停名称」。调研依据见 [island-view-switcher-spec.md](../research/features/island-view-switcher-spec.md)。

本规范约束所有内置面板与第三方 v3 插件在展开岛（及关联独立窗）中提供「视图 / 布局 / 排序 / 分组 / 显示方式」就地切换入口时的视觉、交互与无障碍行为。

---

## 职责边界与决策

界面上的控件按语义严格三分，不互相混装：

```mermaid
flowchart TD
    Q1["改完后是否立刻改变当前面板的展示方式？"]
    Q1 -->|否：账号/凭据/路径/快捷键/阈值/钩子| S["设置窗口 (Settings)"]
    Q1 -->|是| Q2["执行动作，还是切换展示状态？"]
    Q2 -->|"执行动作（导出/清空/刷新/全部已读/删除）"| M["⋯ 动作菜单 (RowMenu)"]
    Q2 -->|"切换展示状态"| Q3["是否是面板的一级内容切片/主导航？"]
    Q3 -->|是：如今日/归档、全部/收藏/图片| C["保留左侧横向芯片 (.island-list-chips)"]
    Q3 -->|否：布局/形态/排序/分组/已完成显隐/轻筛选| Q4["该分区是否已有视图胶囊？"]
    Q4 -->|没有| V["在分区顶栏右侧放 1 个视图胶囊 (ViewPill)"]
    Q4 -->|已有| G["并入该胶囊的分组菜单或 L2 多维面板（禁止并排第二个）"]
```

- **视图胶囊（How it looks）**：随当前工作状态高频切换、点选后立刻见效的轻量展示选项——布局、展示形态（数字/进度条/圆环）、排序、分组、已完成/空组/字段显隐、隐私遮罩、卡片动效开关。
- **`⋯` 更多菜单（What to do）**：动作类命令——保存/导出、清空、全部已读、刷新、写邮件、打开原应用、跳转来源详情与设置。不再把排序、布局或视图偏好塞进 `⋯`。
- **横向芯片 / 页签（`.island-list-chips`）**：一级内容切片与高频分类筛选（待办的今天/笔记/归档、剪贴板的全部/收藏/图片/文件/#标签）保持平铺外露，不收进视图下拉。
- **设置窗口（Settings）**：低频配置、账号授权、目录与路径、快捷键、提醒策略与阈值、钩子与连接管理、主题外观。

### 数量与摆放硬约束

- **就近摆放**：放在所控制内容区顶部栏的最右侧（状态统计栏、筛选栏、子页头右侧），不占用展开岛最顶层的全局导航栏。
- **数量克制**：每个视觉独立分区最多 **1 个** 视图胶囊；整个展开岛同一视口内最多 **2 个**（例如 AI Agent 页的「额度栏」与「会话区」属于两个独立视觉分区）。
- **与 `⋯` 同行时的顺序**：左侧内容页签/状态 → 弹性留白 → 视图胶囊 →（`4–6px` 间距）→ `⋯` 动作按钮。视图靠内、动作贴最右边缘。

---

## 触发器（ViewPill）

统一复用 `src/desktop/ui/components/list/ViewPill.tsx` 与 `src/desktop/ui/components/list/ViewPill.css`（类名 `.island-view-pill`），不另造无字图标按钮或独立样式。

### 视觉与状态

| 属性 | 约定 |
|---|---|
| 高度与最小热区 | 固定 `height: 24px`，强制 `min-height: 24px; min-width: 24px`（守住 WCAG 2.2 SC 2.5.8 最小命中目标底线） |
| 形状与内边距 | `border-radius: var(--radius-pill)`；常规态 `padding: 0 8px; gap: 5px`；窄宽折叠态 `padding: 0 6px; gap: 3px` |
| 常驻可见 | **禁止默认 `opacity: 0` 悬停才现**；静置态必须在深色岛、浅色岛与液态玻璃下清晰可辨 |
| 默认色彩 | 字色 `var(--text-2)`，底色 `rgba(var(--overlay-rgb, 255, 255, 255), 0.06)`，边框 `1px solid rgba(var(--overlay-rgb, 255, 255, 255), 0.09)` |
| 悬停与展开态 | `:hover`、`.island-view-pill--open`、`[aria-expanded="true"]`：字色 `var(--text-1)`，底色 `0.12`，边框 `0.16` |
| 键盘焦点 | `:focus-visible` 显示 `outline: 2px solid var(--color-focus-ring-soft); outline-offset: -1px` |
| 窗口拖拽隔离 | 触发器带 `data-window-drag="false"`，防止点按误触岛拖拽 |

### 内容与文案规则

触发器结构固定为 **`图标 (12px)` + `短名 (11.5px / 500)` + `[可选非默认圆点]` + `ChevronDown (12px)`**：

- **图标**：单维布局菜单随当前布局切换对应语义图标（消息、计时器）；多维显示面板固定用类别图标（布局主导 `LayoutGrid`、综合显示 `SlidersHorizontal`、排序主导 `ArrowUpDown`）。
- **短名**（`max-width: 96px`，单行省略，建议 ≤ 4 个汉字 / 10 个英文字符）：
  - **单维选择**或**有单一主维度的多维面板**：显示当前主维度值（如 `三栏`、`双列卡片`、`一行胶囊`）。
  - **多维并列且无单一主维度**（如待办的排序 + 已完成显示）：显示主维短名或固定类别短名（如 `手动` / `显示`），**禁止把两个维度拼成 `A · B`**（中英文易截断且无法扩展到第三维）。
- **非默认状态圆点（`activeDot`）**：当隐藏了某类条目或存在偏离默认的次级显示选项时，在触发器内呈现 `5px` 强调色圆点（`var(--color-accent)`），提供无需展开即可感知的视觉线索。

### 窄宽自适应与容器查询

- 承载 `<ViewPill>` 的面板或顶栏容器**必须显式声明** `container-type: inline-size`（或简写 `container: <name> / inline-size`），不能依赖外层 `.stage` 或视口宽度 `@media`。
- 容器宽 `≤ 440px` 时自动隐藏 `.island-view-pill__label`，收缩为 `图标 + ▾`（约 `39 × 24px`），不换行不压扁。
- 同行左侧的页签栏或筛选芯片必须设 `min-width: 0`，允许横向滚动或收缩；胶囊自身 `flex: none`。

### 悬停提示与无障碍名称

- 必须同时提供完整的 `aria-label` 与 `data-tooltip`，格式为 `<控制域> · <当前状态摘要>`（例如 `消息布局 · 三栏`、`排序与显示方式 · 手动 · 折叠`）。
- 宽岛文字被截断或窄岛折叠成 `图标 + ▾` 时，悬停 400ms 或键盘聚焦后由 `IconButtonTooltip` 统一展示岛风格提示卡片，不使用原生 `title`。

---

## 分级弹层与交互

全岛只允许使用以下**两级标准弹层**，严禁各面板另写第三套弹层逻辑，也禁止在弹层内嵌套二级飞出子菜单：

| 级别 | 适用场景 | 共享组件 | ARIA 角色 | 点选后关闭规则 |
|---|---|---|---|---|
| **L1 列表菜单** | 单维互斥（3–6 项）或 2–4 组纵向轻选项（如消息布局、计时器布局、待办、Agent 额度栏） | `RowMenu`（`src/desktop/ui/components/list/RowMenu.tsx`） | `aria-haspopup="menu"` + `role="menu"`；互斥组内 `role="menuitemradio"`，独立开关 `role="menuitemcheckbox"`，均带 `aria-checked` | **单维互斥：点选即关**；**多组或含开关：保持展开（`keepOpen: true`）**，支持一次连调多项 |
| **L2 紧凑多维面板** | 3 个及以上维度并列、横向分段排布比纵向列表更紧凑清晰（如 Agent 会话区：布局 + 排序 + 分组 + 动效 + 隐藏已完成） | `DisplayPopover`（`src/desktop/ui/components/list/DisplayPopover.tsx`） | `aria-haspopup="dialog"` + `role="dialog"`；每行 `role="radiogroup"` + `role="radio"`，底部开关 `role="switch"`，均带 `aria-checked` | **点选保持展开**；点外部、按 `Escape`、窗口失焦或收起岛时关闭 |

### 菜单选中态规则（禁止 `disabled`）

- **严禁用 `disabled: true` 表示「当前已选中」**：`disabled` 会降低对比度（看起来像不可用）且导致键盘方向键跳过当前项。
- **L1 选中态表达**：
  - 使用 `RowMenu` 原生 `selection: "radio" | "checkbox"` 与 `selected: boolean`；
  - 选项左侧预留固定勾选槽位（`14px`），选中显示 `<Check>`，未选留空对齐；选项自带图标（如布局图标）保留在勾选与文字之间，不再被勾选替换；
  - 选中行文字保持高对比度（`var(--text-1)`、`font-weight: 600`），可配轻底色强调。
- **L1 分组**：多维选项必须拆成带标题的 `RowMenuGroup`（组间 `1px` 分割线 + `11px` 组标题），禁止把超过 1 个维度的项平铺混在一起。
- **L2 恢复默认**：维度 ≥ 3 且偏离默认配置时，可在底部工具行右侧提供轻按钮「恢复默认」。

### Portal 钳位与收岛联动

- L1 与 L2 均通过 `createPortal` 渲染，定位边界统一钳位在 `.island__surface`（独立窗内回退到视口容器）并保留 `8px` 边距，避免被面板圆角或 `overflow: hidden` 裁切。
- 触发器下方空间不足时自动向上翻转；高度仍不足时限制 `maxHeight` 并在弹层内纵向滚动（`overscroll-behavior: contain`）。
- 必须调用 `useIslandOverlayDismiss(open, close)`：收起岛、切页或切换其他浮层时立刻关闭，保活期再展开不残留。

---

## 无障碍、动效与主题

### 键盘导航

| 按键 | L1 列表菜单（`RowMenu`） | L2 多维面板（`DisplayPopover`） |
|---|---|---|
| `Enter` / `Space` / `↓`（在触发器上） | 打开菜单并聚焦首个可用项（或当前选中项） | 打开面板并聚焦首个可用控件（或首行选中项） |
| `↑` / `↓` | 在菜单项间循环移动焦点 | —（由 `Tab` 换行） |
| `←` / `→` | — | 在当前 `radiogroup` 行内循环切换焦点与选项 |
| `Home` / `End` | 跳到首项 / 末项 | 在当前 `radiogroup` 行内跳到首项 / 末项 |
| `Tab` / `Shift+Tab` | 关闭菜单并将焦点还给触发器 | 在各维度行、开关与按钮间按序移动（跳出面板时关闭） |
| `Escape` | 阻止冒泡，关闭菜单并还原焦点到触发器 | 阻止冒泡，关闭面板并还原焦点到触发器 |

- 所有可聚焦元素必须保留清晰 `:focus-visible` 轮廓（`outline: 2px solid var(--color-focus-ring)`），禁止写 `outline: none` 裸奔。

### 动效与主题

- 动效严格遵守 [motion.md](motion.md)：
  - 触发器底色/边框/字色过渡用 `var(--motion-fast) var(--motion-ease)`；
  - 展开态下拉箭头 `ChevronDown` 仅旋转无文字的 SVG 图标（`var(--motion-fast) var(--motion-ease)`），减少动画由 `base.css` 统一收敛；
  - 弹层入场仅淡入（`opacity`），不对带文字的弹层做位移或缩放动画，`animation-fill-mode: backwards`，同文件写 `@media (prefers-reduced-motion: reduce)` 禁用入场动画。
- 颜色全部走 `src/desktop/ui/styles/tokens.css` 变量（`--overlay-rgb`、`--text-*`、`--popover-fill`、`--island-background-color`、`--color-accent`、`--color-focus-ring*`），确保深色岛、浅色岛（`.island-light`）与液态玻璃下对比度达标。

---

## 面板落地与插件约定

### 已落地内置面板

| 面板 | 级别 | 触发器图标与文案 | 承载维度 |
|---|---|---|---|
| **AI Agent 会话区** | L2 (`DisplayPopover`) | `LayoutGrid` + 当前布局短名 + 非默认点 | 布局、排序、分组、动效、隐藏已完成 + 底部「恢复默认」 |
| **AI Agent 额度栏** | L1 分组 `RowMenu` | `SlidersHorizontal` + 当前布局短名 | 分组：布局 / 展示形态 / 数据来源 / 显示项（含最紧迫、重置时间） |
| **AI Agent 防休眠** | L2 (`DisplayPopover`) | 咖啡图标按钮 | 实时状态摘要 + 防休眠开关 + 仅在运行中/连接电源开关 + 锁屏方式单选 |
| **待办页** | L1 分组 `RowMenu` | `ArrowUpDown` + 当前排序短名 + 非默认点 | 分组：排序方式 / 已完成显示；`⋯` 仅留保存与清除；行内 `TodoTagMenu` 全部用 `selection: "radio"` 替代 `disabled` |
| **消息页** | L1 单维 `RowMenu` | 当前布局图标 + 布局短名 | 6 种消息布局；`⋯` 仅留已读/刷新/写邮件/来源详情/清空 |
| **计时器页** | L1 单维 `RowMenu` | 当前布局图标 + 布局短名 | 4 种计时器布局 |
| **剪贴板岛内页** | L1 分组 `RowMenu` | `SlidersHorizontal` + `显示` + 非默认点 | 左侧保留分类与 `#标签` 芯片；`⋯` 前放 1 个胶囊承载敏感信息遮罩（单选）与置顶收藏（开关） |
| **文件中转页** | L1 单维 `RowMenu` | `List` / `LayoutGrid` + `列表` / `网格` | 列表与网格两种显示方式，点选即关；左侧保留「全部 / 已钉住」芯片，`⋯` 仅留清空 |
| **剪贴板独立窗** | L1 单维 `RowMenu` | `Columns2` / `PanelLeft` + `标准` / `宽屏` | 顶栏就地切换标准/宽屏布局，点选即关 |
| **音乐 / 歌词页** | L1 分组 `RowMenu` | `SlidersHorizontal` + `歌词` + 非默认点 | 柔和常驻态（静置 `opacity: 0.72`，消除 `opacity: 0` 隐藏），收拢收起岛/任务栏歌词、逐字高亮、随封面配色与前奏显示 |

### 官方与第三方 v3 插件约定

- 插件页若提供视图/布局/排序/筛选，按同一规范在内容区顶栏右侧、动作按钮之前放至多 1 个常驻视图胶囊，容器显式声明 `container-type: inline-size`，颜色严格映射 `--fuyu-plugin-*` 令牌，不自造无字悬浮按钮或把视图选项塞进 `⋯`。
- `@fuyu/plugin-base/tokens`（对外经 `fuyu-plugin/protocol` 导出）提供 `pluginViewPillCss(selector?)` 生成符合 24px 热区、`:focus-visible`、`@container (max-width: 440px)` 折叠与 `prefers-reduced-motion` 的标准胶囊样式模板。
- **官方示范插件**：`@fuyu/stock`（`plugins/v3/official/stock` 1.5.0 起）已在岛页顶栏落地 L1 分组视图胶囊，就地切换 5 套行情布局与红涨/绿涨配色。
