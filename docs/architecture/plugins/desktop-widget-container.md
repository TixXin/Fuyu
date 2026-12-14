# 桌面组件容器开放、附带悬浮窗与 L2 全局鼠标权限（设计方案）

> 状态：**已实现**（E116 已归档；2026-12-10 起草，同日维护者确认全部按推荐推进；对应 issue [#1882](https://github.com/TixXin/fuyu/issues/1882) / 群反馈 `FB-105`，父任务 `E116`，拆为 `E116.1` [#1893](https://github.com/TixXin/fuyu/issues/1893)、`E116.2` [#1894](https://github.com/TixXin/fuyu/issues/1894)、`E116.3` [#1895](https://github.com/TixXin/fuyu/issues/1895)）。
>
> 相关基线：[桌面组件架构方案](../history/desktop-widgets-plan.md)（`C233` / `#1609`，含阶段 3 防重叠与参考线 `FB-106`）、[系统控制服务与分级授权](system-control.md)（`#1783`）、[桌面组件 SDK 调研](../../research/plugin/desktop-widget-sdk-and-market.md)（`E109` / `#1791`）。

## 一、背景与已拍板方向

群友（Windows 插件作者）在 `FB-105` 中提出希望桌面组件的分工更彻底：「浮屿只提供容器、能力和权限申请，内容、样式、位置、尺寸全部交给插件，不重叠底线和参考线由浮屿统一把关」。具体包含 5 项诉求：

1. 容器完全空白、样式可整体重写；
2. 去掉右下角固定缩放按钮，改为 8 向边缘拖动缩放；
3. 位置和尺寸下放给插件，但防重叠底线、占位框和参考线由浮屿统一管；
4. 组件支持附带悬浮窗：默认隐藏、鼠标悬停才显示，鼠标事件直接交给插件处理；
5. 权限逐项申请、由用户决定授权（全局鼠标监听单独列项）。

### 已拍板的核心方向（2026-12-10）

| # | 决策点 | 结论 |
|---|---|---|
| 1 | 空白容器协议 | **合并做法**：将现有 `frameless` 改为彻底空白（0 内边距、0 圆角、0 边框、0 悬停描边），同时新增 `lockChrome` 声明字段锁定宿主外壳不被覆写 |
| 2 | 缩放交互 | 去掉右下角固定视觉手柄，统一改为宿主提供的 **8 向透明边缘命中区**（4 边 + 4 角） |
| 3 | 布局与防重叠分工 | 开放插件声明初始尺寸与受控调整自身边界，所有落点统一走 `C233` 阶段 3 的互斥防重叠、占位框与参考线仲裁 |
| 4 | 附带悬浮窗 | 复用已转正的 **`windows/v1`** 独立窗口（增量支持与桌面组件实例绑定生命周期、非激活显隐），原生接收完整鼠标事件 |
| 5 | 全局鼠标监听与权限 | 允许 **L2 级全局鼠标监听**（`pointer-monitor/v1`），沿用 `system-control/v1` 的 Rust 防篡改授权表：逐项申请、默认关闭、仅设置页可授予、岛上常驻监听提示与一键急停 |

---

## 二、逐项详细设计

### 2.1 需求 1：彻底空白容器与外壳锁定

#### 现状核实

- `src/desktop/ui/windows/desktop-widgets/DesktopWidgetsApp.css` 中，`.desktop-widget-card` 固定了 `padding: 12px 14px`、`border-radius: 18px`、`overflow: hidden`；即使切到 `.desktop-widget-card--frameless`（第 52–63 行），仍保留 `padding: 4px`、继承的 `18px` 圆角以及 `:hover` / `[data-dragging="true"]` 下的描边。
- `src/desktop/ui/windows/desktop-widgets/DesktopWidgetCard.tsx`（第 144–147 行）在 `frameless` 下仍扣减 `paddingX = 4` / `paddingY = 4`，传给插件的 `width` / `height` 比卡片外框小 8px。
- `DesktopWidgetAppearancePopover.tsx`（第 50 行）默认材质回退为 `"solid"` 而非 `defaultMaterialFor(entry?.desktopMeta)`，且用户可覆写已声明 `defaultChrome: "frameless"` 的插件材质。
- 宿主顶栏 `.desktop-widget-card__bar` 悬停时浮在 `top: 4px`，容易遮挡无框卡片顶部的插件交互区。

#### 改动方案

1. **`frameless` 改彻底空白**：
   - `.desktop-widget-card--frameless` 设为 `padding: 0; border: none; border-radius: 0; background: transparent; box-shadow: none; backdrop-filter: none;`，移除 `:hover` 描边。
   - `DesktopWidgetCard.tsx` 在 `frameless` 下令 `paddingX = 0`、`paddingY = 0`，`contentWidth = width`、`contentHeight = height`，`.desktop-widget-card__body` 铺满 100%；`DesktopWidgetBackdrop` 直接返回 `null`。
2. **新增外壳锁定字段 `lockChrome`**：
   - 在 `DesktopWidgetSlotMeta`（`src/desktop/ui/features/plugin-kernel/slots.ts`）与 `SLOTS["desktop.widget/v1"].meta`（`packages/plugin-base/src/protocol.mjs`）新增可选字段 `lockChrome?: boolean`（默认 `false`）。
   - `packages/plugin-manifest/src/manifest.mjs` 的 `fuyu.desktopWidgets` 同步允许可选 `lockChrome?: boolean`（用于市场与设置页展示提示，旧清单完全兼容）。
   - 当插件声明 `defaultChrome: "frameless"` 且 `lockChrome: true` 时：
     - 宿主强制以 `frameless` 渲染，忽略任何历史 `item.appearance?.material`；
     - `DesktopWidgetAppearancePopover` 隐藏材质、透明度、模糊度与背景图区块，仅保留插件自身的 `configSchema` 表单（若无 `configSchema`，顶栏隐藏外观按钮）；
     - 顺手修复 `DesktopWidgetAppearancePopover` 初始材质回退为 `defaultMaterialFor(entry?.desktopMeta)`。
3. **宿主工具条收纳与自定义拖动把手**：
   - 锁定态（`locked: true`）彻底隐藏 `lockChrome` 卡片的宿主顶栏（通过设置页或右键菜单解锁）。
   - 非锁定态下，工具条仅在悬停/编辑态出现，且尽量收窄为轻量浮动胶囊、优先停靠在卡片外缘上方（紧贴屏幕顶边时回落内顶边）；悬停展开的外置工具条区域计入 `reportRects` 上报给 Rust 动态穿透，避免移向按钮时穿透回桌面。
   - 支持无框卡片在内容元素上标注 `data-fuyu-drag-handle`（或使用 `DesktopWidgetSlotProps` 提供的 `beginDrag` 回调）作为自定义拖动把手，不必依赖宿主顶栏的拖动手柄。

---

### 2.2 需求 2：8 向边缘缩放替代右下角固定手柄

#### 现状核实

- `DesktopWidgetCard.tsx`（第 331–341 行）仅在右下角渲染单个 `.desktop-widget-card__resize`（14×14 可见角线）。
- `useDesktopCardTransform.ts` 的 `ResizeState` 只更新 `width` / `height`，不支持改变 `x` / `y`。

#### 改动方案

1. **移除右下角固定手柄**：删掉 `.desktop-widget-card__resize` 及其可见边线样式。
2. **8 向透明命中区**：
   - 在 `allowFreeResize` 为真且 `!locked` 时，在卡片四周内缘渲染 8 个透明绝对定位命中区（`z-index: 7`，`data-resize-dir="n|s|e|w|ne|nw|se|sw"`）：
     - 四边：`n` / `s` 高 `6px`（左右各缩进 `10px`，`cursor: ns-resize`）；`e` / `w` 宽 `6px`（上下各缩进 `10px`，`cursor: ew-resize`）；
     - 四角：`nw` / `se`（`cursor: nwse-resize`）与 `ne` / `sw`（`cursor: nesw-resize`），各 `10px × 10px`。
   - 命中区全部落在卡片边框以内，与 `getBoundingClientRect()` 上报给 Rust 的动态点击穿透矩形严格对齐，不会出现边缘穿透回桌面的问题。
   - 默认完全透明；仅在拖动缩放进行中（`resizing`）给出极轻外框或尺寸读数反馈，遵循 `fuyu-motion`、`prefers-reduced-motion` 与 `data-motion="none"`。
3. **锚点不变的纯函数几何计算**：
   - 在 `src/desktop/ui/features/desktop-widgets/layout.ts` 新增纯函数 `computeResizedRect(origin, dir, dx, dy, bounds, viewport)`（便于 `node:test` 全方向覆盖）：
     - 拖东/南边固定左上角；拖西边固定右边缘 `right = origin.x + origin.width`，先钳位 `nextWidth` 再反推 `nextX = right - nextWidth`（同时不越过左边界 `DESKTOP_CANVAS_MARGIN`）；拖北边固定下边缘 `bottom = origin.y + origin.height`，同理反推 `nextY`；
     - 步进优先取 `desktopMeta.resizable.step`（默认 `DESKTOP_GRID_STEP = 16`），最小/最大宽高受 `resizable` 与全局上下限共同约束。
   - `useDesktopCardTransform` 扩展 `ResizeState` 携带 `dir`、`originX`、`originY`、`x`、`y`，松手一次提交 `updateDesktopWidgetRect` 原子更新位置和尺寸。

---

### 2.3 需求 3：位置和尺寸下放给插件 + 宿主防重叠底线

#### 分工边界

- **下放给插件的能力**：
  1. **初始尺寸与停靠倾向**：`DesktopWidgetSlotMeta` 新增可选 `defaultDimensions?: { width: number; height: number }`（优先于 `defaultSize` 预设盒，受 `resizable` 与全局上下限钳位）和 `defaultAnchor?: "top-right" | "top-left" | "bottom-right" | "bottom-left" | "center"`（首次添加时的优先落点区域）。
  2. **运行时受控读写自身边界**：`DesktopWidgetSlotProps` 新增只读 `x`、`y`、`locked` 与回调 `requestBounds(patch: { x?: number; y?: number; width?: number; height?: number }): DesktopWidgetBoundsResult`，返回 `{ applied, reason?, rect }`（`reason` 为 `"locked" | "rate-limited" | "overlap-rejected" | "clamped"`）。
  3. **清单权限**：插件调用 `requestBounds` 需在 `fuyu.permissions` 中声明 `"desktop:bounds"`（L1，受用户锁定状态和宿主底线约束）。
- **由浮屿统一守住的底线（与 `C233` 阶段 3 合流）**：
  - `C233` 阶段 3（`#1609` / `FB-106`）负责实现统一布局仲裁器（互斥防重叠、半透明占位框、约 8px 邻近边缘与中线吸附、参考线、拔屏回落与新加卡片防重叠）。
  - 用户的拖动、8 向缩放以及插件的 `requestBounds` 全部经过同一个布局仲裁函数：
    - `locked === true` 时一律拒绝插件改位/改尺寸（返回 `reason: "locked"`）；
    - 插件 `requestBounds` 限频（每实例 10 秒最多 10 次），防止高频抖动刷写 `localStorage` 与 Rust 穿透矩形；
    - 任何与现有卡片相交的落点都会被推到最近合法空位，找不到空位则退回原位并返回 `reason: "overlap-rejected"`，保证「所有组件绝不重叠」。

实现记录（2026-12-11，C233 阶段 3 + E116.2）：仲裁器在 `src/desktop/ui/features/desktop-widgets/arrange.ts`，插件请求在 `bounds.ts` 与 `windows/desktop-widgets/useDesktopWidgetBounds.ts`。和上面的差别：被推到空位仍算应用成功，返回 `applied: true, reason: "clamped"`；没声明权限返回 `reason: "permission-undeclared"`；`defaultDimensions` / `defaultAnchor` 只对带 `fresh` 标记的新卡片生效一次。

---

### 2.4 需求 4：组件附带悬浮窗（默认隐藏、悬停显示、完整鼠标事件）

不新建平行窗口体系，直接复用已转正的 **`windows/v1`**（`src/desktop/tauri/src/plugin_kernel/plugin_windows.rs`、`plugin_windows_driver.rs`）与 `plugin-window.view/v1` 插槽，做以下增量扩展：

1. **非激活透明悬浮窗**：
   - `ctx.windows.create` / `update` 新增可选字段 `focusable?: boolean`（默认遵循现有规则；附带悬浮窗可设为 `false`，显示时不激活、不抢当前前台应用键盘焦点；Windows 使用 `SW_SHOWNOACTIVATE` + `WS_EX_NOACTIVATE`，macOS 复用非激活 `NSPanel` 语义）。
   - 窗口显示后（`visible: true, clickThrough: false`），透明 WebView 直接接收完整原生 DOM 鼠标事件（`pointerenter` / `pointermove` / `pointerdown` / `pointerup` / `wheel` / `contextmenu`），由插件自由处理，不经宿主转译。
2. **与桌面组件实例绑定生命周期**：
   - `ctx.windows.create` 新增可选字段 `ownerWidgetInstanceId?: string`：
     - 当对应的桌面组件实例被移除、桌面组件总开关关闭、插件停用或卸载时，宿主自动关闭并清理所有归属于该实例的附带悬浮窗，杜绝孤儿窗口；
     - 继续纳入既有 `plugin-windows/v1` 护栏（单插件最多 8 窗、全局最多 24 窗，以及用户可随时开启的「禁止置顶 / 禁止穿透 / 隐藏全部窗口」规则）。
3. **默认隐藏、鼠标悬停才显示的触发路径**：
   - 插件初始化时以 `visible: false` 创建悬浮窗，并配合下一节的 `pointer-monitor/v1` 实现悬停唤醒：
     - **轻量路径（`pointer:region`）**：只向宿主登记一个屏幕触发热区矩形（支持 `enterDelayMs` / `leaveDelayMs` 防抖），鼠标进入热区时收到 `regionEnter` 事件并 `show` 悬浮窗，移出热区与悬浮窗组合区域后 `hide`；插件拿不到热区外的任何鼠标位置；
     - **全能力路径（`pointer:global`）**：订阅全局鼠标坐标与按键事件，由插件宿主按任意自定义手势或位置逻辑控制悬浮窗显隐与跟随定位。

---

### 2.5 需求 5：逐项权限申请与 L2 全局鼠标监听（`pointer-monitor/v1`）

完全复用 `#1783`（`system-control/v1`）的分级权限模型与防篡改设计，不另造独立权限体系：

#### 权限清单（`fuyu.permissions` 逐项声明）

| 权限名 | 分级 | 能力范围 | 授权方式 | 受限宿主 |
|---|---|---|---|---|
| `desktop:bounds` | L1 | 桌面组件调用 `requestBounds` 读写自身尺寸与位置（仍受锁定、边界、防重叠与限频约束） | 清单声明，随安装生效，审核可见 | 允许 |
| `pointer:region` | L2 | 通过 `pointer-monitor/v1` 登记固定屏幕悬停热区（单插件最多 8 个），仅接收 `regionEnter` / `regionLeave` | **默认关闭**，须在「设置 → 插件 → 详情」逐项手动授权 | 拒绝（`forbidden`） |
| `pointer:global` | L2（高敏） | 通过 `pointer-monitor/v1` 订阅全局鼠标坐标、按键按下/抬起（左/右/中键）与滚轮方向；**绝不含键盘事件** | **默认关闭**，须在「设置 → 插件 → 详情」单独手动授权，市场审核标红提示 | 拒绝（`forbidden`） |

#### 服务契约：`pointer-monitor/v1`（`pointerMonitorV1`）

- 由宿主内核直接提供，**禁止第三方 `replaces`**。
- 调用边界：仅限主宿主中的插件宿主代码调用（前端窗口通过 `ctx.host.call` 委托自己的宿主，与 `system-control/v1` 写接口保持一致）。
- 方法与事件：
  - `permissions()`：查询当前插件已获授的 `{ region: boolean; global: boolean; osReady: boolean; osReason?: string }`；
  - `setRegions({ regions: Array<{ id, x, y, width, height, enterDelayMs?, leaveDelayMs? }> })`（需 `pointer:region`）：原子更新本插件悬停热区表；
  - `subscribe({ move?: boolean; buttons?: boolean; wheel?: boolean; throttleMs?: number })` / `unsubscribe()`（需 `pointer:global`，`throttleMs` 下限 33ms）；
  - 事件：`regionEnter`、`regionLeave`、`move`、`button`、`wheel`、`paused`（因锁屏或敏感窗口暂停/恢复时通知插件）。

#### 防篡改持久化、状态指示与安全护栏

1. **独立授权表（Rust 侧）**：
   - 新增 `src/desktop/tauri/src/plugin_kernel/pointer_grants.rs`，授权记录存 `<fuyuHome>/pointer-plugin-grants.json`（位于插件数据目录之外，不向 `#[host_service]` 暴露写接口）；
   - Tauri 命令按窗口 label 强校验：仅 `settings` 窗口可授予权限，`main` 与 `desktop-widgets*` 只能撤销，`plugin-window-*` 一律拒绝；
   - 保留最近 50 条授权变更、订阅启停与越权拦截审计日志（仅 `settings` 可读）；
   - 插件停用、卸载、撤销权限或宿主断连时，Rust 侧自动清空热区与订阅并在无订阅者时停止原生采集线程。
2. **岛上常驻状态提示与一键急停**：
   - 当任意第三方插件正在活跃监听 `pointer:global`（或 `pointer:region`）时，悬浮岛收起条/通知区显示清晰的状态提示（列出活跃监听的插件名），点击可直达权限页或**一键撤销停止监听**。
3. **敏感场景自动静默**：
   - 锁屏 / 屏保时（复用 `system-context/v1`）立即暂停推送；
   - 前台窗口命中密码管理器、系统安全授权窗（Windows UAC / macOS `SecurityAgent`）或浮屿自身 `settings` 窗口时自动暂停推送（与 `E113.7` 复用同一份硬黑名单），避免泄露隐私点击轨迹；
   - 只暴露鼠标几何坐标、按键与滚轮方向，严禁扩展到任何键盘击键内容。
4. **双端原生采集策略（`unsafe` 收敛在 `win32/` 与 `macos/`）**：
   - **Windows**：
     - 仅有 `pointer:region` 或 `move` 订阅时，使用按需启停的轻量 `GetCursorPos` 轮询（最高 30Hz / 33ms，省电模式 10Hz，可与 `desktop_widgets/runtime.rs` 共享光标采样，零全局钩子卡顿风险）；
     - 仅当获授 `pointer:global` 且订阅了 `buttons` / `wheel` 时，按需在独立消息泵线程挂载 `SetWindowsHookExW(WH_MOUSE_LL)`，回调内仅将事件写入无锁队列后立即 `CallNextHookEx`（耗时 < 10µs）。
   - **macOS**：
     - `pointer:region` 与 `move` 使用 `NSEvent.mouseLocation` 轮询（无需额外系统权限）；
     - `buttons` / `wheel` 需要系统「输入监控 / 辅助功能」权限：未授权时立即返回结构化状态 `osReady: false, osReason: "os_permission_required"` 并在设置页提供跳转系统设置入口，绝不在启动期同步弹系统权限窗阻塞主线程。

---

## 三、分阶段实施路线与任务边界

不与进行中的 `C233`（`#1609`）抢同一套布局引擎代码：防重叠互斥、占位框、邻近吸附与参考线继续留在 `C233` 阶段 3，本方案分三期落地：

| 阶段 | 范围 | 依赖 | 主要改动范围 |
|---|---|---|---|
| **阶段 1：空白容器 + 8 向缩放 + 工具条收纳** | `frameless` 彻底空白、`lockChrome` 声明与清单字段、外观弹窗默认材质修复、8 向透明缩放命中区与 `computeResizedRect`、自定义拖动手柄与工具条外置收纳、单测与回归页更新 | 无（开工前与 `C233` 协调 `windows/desktop-widgets/` 改动时机） | `packages/plugin-base/`、`packages/plugin-manifest/`、`src/desktop/ui/features/desktop-widgets/`、`src/desktop/ui/windows/desktop-widgets/`、`tests/` |
| **阶段 2：尺寸/位置下放 + 合流防重叠引擎** | `defaultDimensions` / `defaultAnchor`、`desktop:bounds` 权限与受控 `requestBounds`（锁定拦截 + 限频）、接入 `C233` 阶段 3 的互斥防重叠与参考线 | 阶段 1、`C233` 阶段 3 | 同上 + `docs/plugins/services-and-slots.md` |
| **阶段 3：附带悬浮窗联动 + `pointer-monitor/v1` 与 L2 逐项授权** | `windows/v1` 增量支持 `focusable` / `ownerWidgetInstanceId`；Rust 新增 `pointer_grants.rs` 与双端 `pointer_monitor`；设置页逐项授权、岛上监听状态提示与一键急停、审计日志与双端真机验收 | 可与阶段 2 并行（改 Rust，合并前走 `mq:try` / `mq:verify`） | `src/desktop/tauri/src/plugin_kernel/`、`win32/`、`macos/`、`packages/plugin-manifest/`、`packages/plugin-services/`、`src/desktop/ui/features/plugin-kernel/` |

---

## 四、定稿确认记录（2026-12-10，维护者拍板）

1. **分期拆任务**：采用三期拆分，对应 `E116.1`（#1893，阶段 1 空白容器 + 8 向缩放）、`E116.2`（#1894，阶段 2 尺寸位置下放 + 合流 `C233` 阶段 3 防重叠）、`E116.3`（#1895，阶段 3 附带悬浮窗 + `pointer-monitor/v1` 与 L2 权限）。
2. **空白卡片的宿主工具条策略**：对 `lockChrome: true` 的彻底空白卡片，非锁定态采用「悬停卡片外缘上方浮动胶囊（贴近屏幕顶边时自动回落卡片内顶边）」，外置工具条纳入点击穿透矩形上报；锁定态彻底隐藏宿主工具条。
3. **`pointer:global` 首版事件范围**：首版先交付「悬停热区进出（`pointer:region`）+ 节流全局鼠标坐标轮询（`pointer:global`）」，免去全局低级钩子卡顿与 macOS 输入监控权限门槛；全局按键/滚轮事件视插件实际需求在二期按需补齐。
