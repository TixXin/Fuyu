---
status: accepted
last_reviewed: 2026-12-13
---

# GPUI 外壳 `fuyu-view/v1` 渲染对接契约

> **2026-12-23 用户定：下一代完全用 Rust，不留 Node。** 新版的界面树另起一版，有哪些组件看[界面组件清单](../rust-rewrite/view-components.md)，怎么传看[第 4 版插件平台方案](v4-rust-plugins.md)。这份讲的 `fuyu-view/v1` 只跟着旧版走；降级和容错的规则照旧可以参考。

> **定位**：定义未来 GPUI 原生外壳（`src/desktop/gpui/crates/plugin-view/`）与内核/插件宿主之间消费 `fuyu-view/v1` 声明式视图树的完整渲染、交互、降级与容错契约。
> **关联文档**：[GPUI 版方案](../history/gpui-shell-plan.md)、[后台搬出岛计划](../headless-kernel-plan.md)、[万物皆插件演进计划](../history/everything-plugin-plan.md)、[插件作者视图协议指南](../../plugins/view-protocol.md)。
> **当前实现基线**：JS 协议包 `@fuyu/plugin-view`（`packages/plugin-view/`）、Rust 零 Tauri 依赖 IR（`src/desktop/tauri/src/plugin_kernel/view_ir.rs`）、Rust 直调宿主 `service.call` 通道（`src/desktop/tauri/src/plugin_kernel/host_service_call.rs` + `packages/plugin-base/src/host/main.mjs`）。

---

## 1. 数据流与零 WebView 边界

```mermaid
flowchart LR
  P["插件宿主（Node / Worker）<br/>产出 fuyu-view/v1 JSON"] -->|"stdio JSON-RPC<br/>pluginKernel.trayCardSet / commands.view / viewUpdated"| K["Rust 内核（零 Tauri 依赖）<br/>view_ir::ViewDocument 校验与裁剪"]
  K -->|"只读视图树 + 增量 patch"| UI["GPUI 外壳<br/>src/desktop/gpui/crates/plugin-view/"]
  UI -->|"copy / openUrl"| OS["系统剪贴板 / 浏览器（外壳直办）"]
  UI -->|"command / callback / intent"| SC["Rust service.call 通道<br/>host_service_call::call_service"]
  SC -->|"stdio JSON-RPC service.call"| P
```

三条硬约束：
1. **绝不唤醒 WebView**：托盘卡片、快速面板、GPUI 岛页与桌面卡片的任何渲染或动作分发都不经过 `main` 或任何隐藏 WebView，不使用 `window.eval` 或 `localStorage` 传递状态。
2. **Rust 侧直调宿主 `service.call`**：内核通过 stdio JSON-RPC 方法 `service.call`（`{ service, method, params }`，宿主入口 `packages/plugin-base/src/host/main.mjs` 以 `window = "kernel"` 路由至 `serviceHub.windowCall`）直接调用 `commands/v1.list`、`commands/v1.run`、`commands/v1.view`、`commands/v1.action`、`intents/v1.dispatch` 等宿主服务。
3. **跨壳共用 Rust IR**：`src/desktop/tauri/src/plugin_kernel/view_ir.rs` 仅依赖 `serde` / `serde_json`（零 Tauri 依赖），阶段 1/2 抽取 `fuyu-kernel` 时整体迁入共享 crate，Tauri 外壳与 GPUI 外壳共享同一份强类型协议模型。

---

## 2. 协议版本与前向兼容

- 顶层必填字段：`protocol: "fuyu-view/v1"`、`block: ViewBlock`。
- **同主版本只加不改**：新增可选字段在 Rust 侧一律 `#[serde(default)]` 忽略未知键；`ViewBlock` 末尾保留 `#[serde(other)] Unknown`。
- **未知原语降级**：GPUI 渲染器遇到 `ViewBlock::Unknown` 时不得崩溃或报整页错，而应渲染统一占位提示卡（保留文档标题、副标题及顶层主动作）。
- **旧版协议兼容**：
  - 旧版 `TrayCard`（`status` / `list` / `controls`）在入核时经 `card_view::legacy_card_to_view` 自动提升为 `ViewDocument`。
  - 旧版 `CommandView`（`list` / `grid` / `detail` / `form`）在渲染层经 `fromCommandView` 归一化为 `ViewDocument`。
  - 旧版 `MobileCard`（`status` / `list` / `controls`）在 `mobile-bridge` 与 `src/mobile` 双向兼容，同时附带规范 `view`。

---

## 3. 表面能力矩阵（`SurfaceId`）

GPUI 外壳同时承载多个表面，必须严格遵守 `packages/plugin-view/src/surfaces.mjs` 与 `view_ir::SurfaceId::limits()` 定义的统一上限：

| 表面 `SurfaceId` | 支持原语 | 列表上限 | 控件类型与上限 | `stack` 深度 | 动作分发 | 特殊能力 |
|---|---|---:|---|---:|---|---|
| `island-gpui` | 全部 7 种 | 200 条 / 20 节 | `button`/`toggle`/`slider`（≤12） | ≤ 4 | 全部 5 种 | 搜索栏、右侧详情、快捷键、`confirm`、流式 `appendMarkdown` |
| `command-palette` | 全部 7 种 | 500 条 / 20 节 | `button`/`toggle`/`slider`（≤12） | ≤ 4 | 全部 5 种 | 统一搜索二级页，与 `island-gpui` 共享原语 |
| `desktop-card` | `metric`/`list`/`controls`/`stack` | 12 条 / 4 节 | `button`/`toggle`（≤6） | ≤ 2 | `command`/`callback`/`copy`/`openUrl` | 轻量桌面卡片，支持 `staleAfterMs` |
| `tray` | `metric`/`list`/`controls` | 5 条（拍平） | 仅 `button`（≤4） | 0（拍平首块） | `command`/`copy`/`openUrl` | 托盘弹窗，Rust 动作白名单门控 |
| `mobile` | `metric`/`list`/`controls` | 50 条（拍平） | `button`/`toggle`/`slider`（≤12） | 0（拍平首块） | `command`/`callback`/`openUrl` | `staleAfterMs` 过期灰显、`safetyLevel` 三档授权 |

---

## 4. 7 种原语到 GPUI 组件的映射规范

| 原语 `ViewBlock` | GPUI 组件（`fuyu-ui` / `plugin-view`） | 关键渲染与交互约束 |
|---|---|---|
| `metric` | `MetricCard` | 大数值采用等宽数字字体（tabular-nums）；`progress`（`0..=1`）渲染水平进度条；`trend` 渲染方向指示与文案；`staleAfterMs` 超期降低不透明度并标注过期时间 |
| `list` | `UniformList`（虚拟化） | 超过 20 条必须虚拟滚动；`searchBar.filtering == "host"` 时由 GPUI 本地按 `title` / `subtitle` / `keywords` 过滤，不往返 Node；`filtering == "plugin"` 时按 `throttle`（300 ms）节流请求 `commands.view` |
| `grid` | `GridView` | `columns` 支持 `3 \| 4 \| 5 \| 6`（默认 5），`aspect` 支持 `1 \| 3/2 \| 2/3 \| 4/3 \| 16/9`；色块项校验纯色格式 |
| `detail` | `MarkdownView` + `MetadataTable` | 禁用原生 HTML 注入；外链仅放行 `http:` / `https:`；支持 `viewUpdated` 事件的 `appendMarkdown` 流式追加，只增量更新文本模型不重建整树 |
| `form` | `FormView` | **所有输入法组字（IME）和中间编辑态由 GPUI 外壳本地托管**，禁止逐字往返 Node；点击提交或 `mod+enter` 时先本地校验 `required` 字段，再一次性把终值 `values` 发往宿主 |
| `controls` | `ControlsBar` | `button` 触发动作；`toggle` 乐观更新本地布尔态并回传 `{ value: bool }`；`slider` 在 `min..=max` 按 `step` 步进、拖拽结束或节流回传 `{ value: number }` |
| `stack` | `div().flex_col()` / `div().flex_row()` | 嵌套深度硬上限 4；`gap` 映射到设计令牌：`none=0`、`xs=4`、`sm=6`、`md=10`、`lg=14`（逻辑像素）；水平排布在窄宽下允许换行或等分压缩 |

---

## 5. 主题令牌与安全约束

### 5.1 语义色（`ViewTone` → `fuyu-ui` 令牌）

协议禁止在 IR 中硬编码前景/背景 HEX 色值（`grid` 的色块样本除外）。GPUI 渲染器按当前浅色/深色主题统一映射：

| `ViewTone` | 旧版兼容映射 | `fuyu-ui` 令牌角色 |
|---|---|---|
| `neutral` | `"default"` → `neutral` | `text_primary` / `surface_subtle` |
| `accent` | — | `accent_text` / `accent_fill` |
| `success` | — | `status_success`（对应 `--mint-text`） |
| `warning` | — | `status_warning`（对应 `--warning-text`） |
| `danger` | — | `status_danger`（对应 `--error-text`） |
| `info` | — | `status_info`（对应 `--info-text`） |

### 5.2 图标与 URL 安全边界

- `ViewIcon`：`name` 映射内置图标集；`emoji` 渲染文本字形；`url` 仅允许 `http:`、`https:`、非 SVG 的 `data:image/(png|jpeg|jpg|gif|webp|avif);base64,...` 以及不含 `..` 的插件包内相对路径（由 `view_ir::is_safe_view_url` 强校验）。
- `openUrl`：内核与外壳双重校验 `is_safe_http_url`，严格拦截 `javascript:`、`file:`、`data:`、`cmd:` 等协议。
- 资源上限：单文档 JSON ≤ 1 MB、总节点 ≤ 500、嵌套深度 ≤ 4、列表项 ≤ 500（`island-gpui` ≤ 200）。

---

## 6. 5 种统一动作（`ViewActionDispatch`）路由表

| `dispatch.kind` | 执行方 | 路由机制 | 确认与安全 |
|---|---|---|---|
| `copy` | 外壳 / Rust 内核直办 | 直接写系统剪贴板（Windows `arboard` / macOS `pasteboard`），不唤醒插件宿主 | `safetyLevel: "read"` |
| `openUrl` | 外壳 / Rust 内核直办 | `is_safe_http_url` 校验后调用系统默认浏览器打开 | `safetyLevel: "read"` |
| `command` | Rust 内核直调宿主 | `host_service_call::run_command(plugin, command, args)` → `service.call("commands/v1", "run", ...)` | 托盘侧额外经 `tray_menu::cards::resolve_action` 白名单核对 |
| `callback` | Rust 内核直调宿主 | `service.call("commands/v1", "action", { plugin, command, viewId, action, item, values })` 或手机端 `surfaces.call` | 支持 `confirm` 二次弹窗与 `safetyLevel` 门控 |
| `intent` | Rust 内核直调宿主 | `service.call("intents/v1", "find" / "dispatch", { payload })`；无指定目标时外壳弹出「发送到…」选择器 | 按目标插件声明的 `accepts` 校验载荷类型 |

快捷键保留表（外壳始终保留、插件动作不得抢占）：`mod+k`（打开动作面板）、`escape`（返回/关闭）、`enter`（执行主动作）、`mod+tab`。

---

## 7. 增量更新与故障隔离

- **流式增量更新**：宿主推送 `viewUpdated` 事件（`{ viewId, patch }`），支持整文档 `replace`、同类型 `block` 浅合并以及 `detail` 块的 `appendMarkdown`。GPUI 侧仅标脏受影响的插件视图实体，不触发岛其余区域重绘。
- **单插件故障隔离**：单个 `ViewDocument` 校验失败、渲染异常或宿主调用超时，只在该插件所在面板区域显示错误文案与「重试」按钮，不崩溃主进程、不影响其他插件或内置功能。
- **旧 React 插件过渡**：尚未迁至 `fuyu-view/v1` 的第三方 `island.page/v1` 插件在 GPUI 壳层中仅展示入口卡，点击后在按需创建、用完销毁的独立 WebView 窗口中打开。

---

## 8. 端到端验证矩阵

| 验证维度 | 覆盖链路 | 测试位置 |
|---|---|---|
| Rust 协议解析与裁剪 | `fuyu-view/v1` 7 原语解析、`default`→`neutral`、未知块前向兼容、安全 URL、深度上限、托盘白名单 | `src/desktop/tauri/crates/fuyu-kernel/src/plugin_kernel/view_ir_tests.rs`、`tray_menu/cards_tests.rs`、`tray_menu/mod.rs` |
| Rust 直调宿主通道 | `host_service_call::parse_tray_commands`、宿主 `rpc.handle("service.call")` 零 WebView 调用 `commands/v1` | `src/desktop/tauri/src/plugin_kernel/host_service_call.rs`、`tests/unit/plugin/fuyu-view-convergence-e2e.test.mjs` |
| 托盘卡片全链路 | `PluginTrayCards` (`tray.mjs`) → `trayCardView` (`pluginCards.ts`) + 旧 `TrayCard` 兼容 | `packages/plugin-base/test/tray-card.test.mjs`、`tests/unit/island/tray-menu.test.mjs` |
| 快速面板全链路 | `command-view-check.mjs` → `viewV1.ts` 7 原语 & 5 动作分发 + 旧 `CommandView` 兼容 | `packages/plugin-base/test/command-views.test.mjs`、`tests/unit/tools/search-command-view.test.mjs` |
| 手机端全链路 | `mobile-bridge` (`viewCard`/`viewSurface`/`mobileService`) → `src/mobile` (`surfaces`/`viewProtocol`) | `tests/unit/mobile/mobile-view-cards.test.mjs`、`tests/unit/mobile/mobile-plugin-cards.test.mjs` |
| 跨 5 表面一致性 E2E | 同一份 `fuyu-view/v1` 文档贯通 `tray` / `command-palette` / `mobile` / `island-gpui` / `desktop-card` | `tests/unit/plugin/fuyu-view-convergence-e2e.test.mjs` |
