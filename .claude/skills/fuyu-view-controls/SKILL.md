---
name: fuyu-view-controls
description: >
  ALWAYS invoke BEFORE adding, changing, or reviewing an in-island view, layout, sort, group, or
  display-options switcher in Fuyu (including a small tweak to ViewPill, DisplayPopover, RowMenu
  selection items, or moving an option between settings, the view pill, and the more menu). Do NOT
  create a new dropdown pill, display popover, or view-option entry in a panel without loading this
  skill first. Do NOT invoke for pure action menus (export/clear/delete), top-level island nav tabs,
  or settings window pages. 触发：加个视图切换、加个布局切换、加个排序开关、岛内快捷切换、
  视图胶囊、显示选项弹层、把这个设置放到岛上、把排序从更多菜单拆出来、ViewPill、DisplayPopover。
---

# 给岛内面板加或改视图 / 风格切换控件

规矩本体在 `docs/design/view-controls.md`，视觉参数、键盘表和面板清单去那里查，不在这里抄。

做完的标准：视图偏好和动作分离（`ViewPill` 管「怎么看」，`⋯` 管「做什么」）；复用 `ViewPill` + `RowMenu`（L1）或 `DisplayPopover`（L2）；选中项用 `selected` / `aria-checked` 而非 `disabled`；承载胶囊的面板设了 `container-type: inline-size`；弹层钳位在 `.island__surface` 且接入 `useIslandOverlayDismiss`。最常漏的是把选中项写成 `disabled`、漏写面板 `container-type` 和漏接 `useIslandOverlayDismiss`。

## 顺序

1. **先按边界分流**，查 `docs/design/view-controls.md`「职责边界与决策」：
   - 低频/账号/路径/快捷键/阈值留在设置窗口；执行命令留 `⋯`；一级内容切片（如今日/归档、全部/收藏）留左侧 `.island-list-chips`；高频展示选项才进视图胶囊。
   - 每个独立分区最多 1 个胶囊，整岛同一视口最多 2 个；与 `⋯` 同行时胶囊在 `⋯` 左侧。
2. **复用触发器 `src/desktop/ui/components/list/ViewPill.tsx`**，规则见 `docs/design/view-controls.md`「触发器（ViewPill）」：
   - 不另写手拼 `<span>` + `<ChevronDown>`，也不用无字图标或默认 `opacity: 0` 悬停才现。
   - 多维无单一主维时显示固定短名或主维短名 + `activeDot`（偏离默认时点亮），不拼接 `A · B`。
   - 完整状态摘要写进 `ariaLabel` / `tooltip`（走 `data-tooltip`，不依赖原生 `title`），保证窄宽折叠成 `图标 + ▾` 后悬停仍可读。
   - 确认所在面板或顶栏 CSS 声明了 `container-type: inline-size`（或 `container: <name> / inline-size`），且左侧页签/筛选栏带 `min-width: 0`。
3. **二选一挑标准弹层**，规则见 `docs/design/view-controls.md`「分级弹层与交互」：
   - **L1（单维 3–6 项，或 2–4 组纵向轻选项）**：用 `src/desktop/ui/components/list/RowMenu.tsx`。给 `RowMenuGroup` 传 `selection: "radio" | "checkbox"`、给项传 `selected`；超过 1 个维度必须分组并写组标题。单维互斥点选即关；多组或含开关设 `keepOpen: true`。
   - **L2（3+ 维度并列、横向分段更紧凑）**：用 `src/desktop/ui/components/list/DisplayPopover.tsx`。互斥行用 `rows`（`radiogroup`），独立开关用 `toggles`（`switch`），点选保持展开。
4. **过一遍动效、主题与无障碍**：
   - 改动效前先加载 `fuyu-motion`；弹层只做透明淡入，不给带文字层加位移或缩放。
   - 颜色只用 `src/desktop/ui/styles/tokens.css` 变量（`--overlay-rgb`、`--text-*`、`--popover-fill`、`--color-accent`），不写死深浅色。
   - 所有可聚焦控件保留 `:focus-visible` 轮廓，不用 `outline: none`。
5. **验证**：更新测试或快照前先加载 `fuyu-testing`；提交前跑 `pnpm test:changed`，确保深浅色对比度与收岛清理回归检查通过。

## 坑

- **用 `disabled` 标当前已选**：`RowMenu.css` 会把禁用项压暗成半透明且方向键会跳过它，视觉和键盘体验都错；必须用 `selected` + `selection: "radio" | "checkbox"`。
- **把多维项平铺塞进无分组 `RowMenu`**：超过 1 个维度平铺时用户分不清哪几项互斥、哪几项可多选；必须按维度拆 `RowMenuGroup`。
- **漏写面板 `container-type: inline-size`**：`@container (max-width: 440px)` 会退回匹配 `.stage`（整张透明窗口宽），窄面板里胶囊文字收不起来。
- **弹层没钳位到 `.island__surface` 或没接 `useIslandOverlayDismiss`**：窄岛右侧弹层会被圆角裁掉，收起岛保活期再展开还会残留旧弹层；直接用 `RowMenu` / `DisplayPopover` 避免重造轮子。
- **忘了 `data-window-drag="false"`**：点按顶栏上的胶囊可能误触发岛屿拖拽；`ViewPill` 已内置，不要绕开它手写 `<button>`。
- **选中项用勾选替换掉布局图标**：用户在列表里扫视各布局图形时当前项会少一个图标对照；`RowMenu` 会保留固定左侧勾选槽并同时显示项图标。
