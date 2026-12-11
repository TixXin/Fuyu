# 展开面板页面布局与无滚动条规范

全局方向见 [README.md](README.md)，视图切换控件见 [view-controls.md](view-controls.md)，动效档位见 [motion.md](motion.md)，岛屿外壳见 [island.md](island.md)。

本规范适用于**展开岛内的所有页面（`island.page/v1`）及其共享弹层**，涵盖内置页面、官方 v3 插件与第三方插件，并同时适用于承载同一套页面的侧边抽屉（Side Dock）。

---

## 核心原则

1. **面板内一律不显示原生滚动条**：悬浮岛是紧凑的无边框浮层，原生滚动条（尤其是 Windows WebView2 默认滚动条与 macOS「始终显示滚动条」模式下的灰色轨道）会破坏圆角边界、挤压内容并制造「网页嵌在盒子里的」割裂感。
2. **用合理布局消除硬滚与双重滚动**：隐藏滚动条不是把超长页面硬塞进外层滚桶里了事；必须先通过紧凑排版、多栏自适应或固定顶栏 + 单一内滚区把页面装进 `height: 100%` 的面板里，绝不允许外层容器与内部列表同时滚动。

---

## 视觉约束：零原生滚动条

### 宿主层强兜底

- 岛屿内容区 `.island__content` 及其全部后代（含 `.plugin-slot[data-slot="island.page/v1"]`）与侧边抽屉 `.side-dock-drawer__body` 及其后代，由宿主样式统一隐藏原生滚动条：
  - `scrollbar-width: none`
  - `::-webkit-scrollbar { display: none; width: 0; height: 0; }`
- 岛内经 Portal 挂出的浮层与菜单（`RowMenu`、`DisplayPopover`、`SelectControl`、`NotchHeaderMore`、音频输出列表、截图延时菜单、音源列表等）同样隐藏原生滚动条。
- 宿主在 `.island__content > .plugin-slot[data-slot="island.page/v1"]` 上仍保留 `height: 100%; overflow-x: hidden; overflow-y: auto; overscroll-behavior: contain;` 作为旧第三方插件的静默防截断兜底（高度超出时不裁掉底部内容），但**不渲染任何可见滚动条**。

### 页面与插件 CSS 约束

- 岛内页面与插件自己的样式表（不含设置页 `settings*.css`）**禁止**声明以下可见滚动条样式：
  - `scrollbar-width: thin` 或 `scrollbar-width: auto`
  - `scrollbar-color: ...`
  - 画出可见宽度/背景的 `::-webkit-scrollbar` / `::-webkit-scrollbar-thumb` / `::-webkit-scrollbar-track`
- 任何需要滚轮/触控板滚动的内部区域（列表、横向芯片条、预览正文等）必须显式成对声明：

```css
.my-scroll-area {
  overflow-y: auto;
  overscroll-behavior: contain;
  scrollbar-width: none;
}

.my-scroll-area::-webkit-scrollbar {
  display: none;
}
```

### 明确边界（不在本规范隐藏范围内）

- **设置窗口**（`src/desktop/ui/windows/settings/`）与版本历史页（`VersionHistory.css`）：常规桌面窗口，按 [settings.md](settings.md) 正常滚动。
- **独立系统窗口**：独立剪贴板弹窗（`ClipboardPopup` 独立窗）与独立翻译窗（`TranslationWindow`）。
- **Agent 弹出通知卡的自定义叠加细指示条**（`.agent-notice-message__thumb`）：自绘 3px 叠加指示条（非原生滚动条，见 [agent.md](agent.md)），其原生滚动条本身已隐藏。

---

## 布局规范：合理设计页面结构

### 1. 页面根容器撑满面板（严禁外层硬滚）

所有 `island.page/v1` 页面根容器必须占满面板可用高度并锁住自身溢出，绝不靠撑破面板高度触发外层 `.plugin-slot` 滚动：

```css
.my-page {
  box-sizing: border-box;
  display: flex;
  flex-direction: column;
  gap: 8px;
  height: 100%;
  min-height: 0;
  min-width: 0;
  overflow: hidden;
}
```

### 2. 列表 / 信息流型页面：固定顶栏 + 唯一弹性内滚区

适用于待办、消息、剪贴板、文件中转、搜索结果、AI 会话、GitHub Issues、闹钟列表、文件搜索、启动台、自选股、外接存储、世界时钟等条目数不固定的页面：

- **固定区**（工具栏、搜索框、页签芯片、示例提示条、底部状态栏）：设 `flex: none;`，滚动列表时始终钉在视口内，不随内容滚走。
- **主列表区**：设 `flex: 1; min-height: 0; overflow-y: auto; overscroll-behavior: contain;`，自动吃满剩余高度：
  - **禁止写死主列表 `max-height: 2xx px`**：写死像素上限在默认矮面板（内容区约 240px）下会撑破根容器引发双重滚动，在用户拉高面板后又在底部留下大片空白。
  - **禁止嵌套纵向滚动**：同一视口内原则上只保留一个主纵向滚动区（多栏分栏布局各自独立占满列高时除外）。

### 3. 仪表盘 / 卡片 / 工具型页面：一屏自适应排布

适用于天气、系统监控、计算器、番茄钟、下班倒计时、倒数日、健康提醒、待办圆环、提词器等以固定信息块为主的页面：

- 面向默认展开面板（宽 560–752px、高约 274–306px）设计信息密度，**优先用横向分栏与容器查询（`container-type: inline-size`）在一屏内呈现全部核心信息**，而不是把多个大卡片竖向硬堆成 500px 长页：
  - 宽面板（如 `>= 520px`）：采用左右两栏（例如天气左侧当前温度 + 逐小时，右侧 7 天预报；系统监控多卡并排；计算器左导航右运算区）。
  - 窄面板（如侧边抽屉 `< 520px`）：平滑折返为单栏，由主内容区 `flex: 1; min-height: 0; overflow-y: auto;` 静默承接，保证不裁切也不露出滚动条。
- 卡片与自定义面板页（`panel:fuyu`）遵循 [island.md](island.md) 的按比例缩放与横向翻页规则，不上下滚动。

### 4. 无滚动条下的可滚提示

去掉原生滚动条后，长列表通过自然视觉线索传达「下方还有更多」：

- 尽量让列表底部自然露出半行或微裁边缘，不刻意留白挡住下一项；
- 内置长列表可使用 `useScrollFade`（参考 `src/desktop/ui/features/agent-status/AgentSessionsPanel.css`）在顶/底边缘叠加柔和渐隐遮罩；
- 顶部或分组标题保留条数徽标（如 `8 条未关闭`），让用户直观知道总量；
- 始终设置 `overscroll-behavior: contain`，防止滚到尽头时误触岛屿翻页或外层穿透。

---

## 自动化守卫

- **官方插件与脚手架门禁**：`pnpm check:plugins`（`scripts/check/check-plugins.mjs`）会扫描所有官方插件（`plugins/v3/official/*/src/*.css`，排除 `settings*.css`）与模板（`packages/create-plugin/template/src/*.css`），拒绝 `scrollbar-width: thin|auto`、`scrollbar-color` 以及未 `display: none` 的 `::-webkit-scrollbar*` 规则。
- **内置面板单测**：`tests/unit/island/panel-no-scrollbar.test.mjs` 检查岛内面板与浮层样式不再写回可见滚动条声明。
- **回归验证**：`tests/regression/plugin/plugin-island-page.tsx` 验证插件页容器保持静默滚动兜底且 `scrollbar-width` 计算值为 `none`。
