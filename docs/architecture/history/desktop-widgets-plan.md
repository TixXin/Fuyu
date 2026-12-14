---
status: implemented
last_reviewed: 2026-12-08
---

# 桌面组件（Desktop Widgets）架构方案

> 状态：**方案已定（2026-12-07，总管代用户拍板：6 项全选 A）**，任务 C233（原 C232 因与 Mac 端撞号改号），对应 issue #1609。已完成并归档；现行的尺寸和位置规则见 [desktop-widget-container.md](../plugins/desktop-widget-container.md)。

## 1. 目标与边界

用户希望将待办、日历、天气、计时器、系统监控以及插件提供的小组件**直接常驻显示在桌面壁纸之上、普通应用窗口之下**，回到桌面即可一眼看到信息，而不是只嵌入在展开后的悬浮岛首页。

核心约束：
- **不抢焦点、不占任务栏、不进 Alt+Tab / Cmd+Tab**，不干扰正常窗口切换与全屏应用。
- **不遮挡桌面图标的正常操作**：空白桌面区域的鼠标点击、框选、右键菜单照常直达桌面。
- **零闲置开销**：未开启或桌面无卡片时不创建窗口、不常驻进程；被全屏/最大化窗口遮挡或省电模式下自动降频与休眠。
- **复用现有生态**：尽量复用已转正的第 3 版插件界面能力（`island.widget/v1`、`fuyu-plugin/ui`、`windows/v1`），不另造一套平行插件体系。

---

## 2. Windows 桌面层实现：方案对比与选型

在 Windows 上把 WebView2 放在桌面层，历史上主要有两条路线：

| 维度 | 方案 W1（推荐）：独立透明顶层窗口 + `Progman` Owner + 锁 `HWND_BOTTOM` | 方案 W2（不推荐）：`0x052C` 拆分 `WorkerW` + `SetParent` 挂载 |
| --- | --- | --- |
| **Win11 24H2 兼容性** | **高**。不依赖 `0x052C` 私有消息拆分独立 `WorkerW`（Win11 24H2 Build 26100+ 重构了 `Progman`/`WorkerW` 与 `SHELLDLL_DefView` 层级，旧挂载法频繁出现被壁纸盖住或失踪） | **差**。强依赖未公开 Shell 内部层级，且受「关闭 Windows 动画」系统设置影响 |
| **透明、圆角与高 DPI** | **完整支持**。顶层窗口直接走现有 Tauri 透明窗口与 Per-Monitor V2 DPI 管线 | **缺陷多**。`SetParent` 为子窗口后 DirectComposition / WebView2 透明易黑底、跨屏 DPI 坐标错位 |
| **`Win+D`（显示桌面）** | 设 `WS_EX_TOOLWINDOW` 并把 `GWLP_HWNDPARENT` 设为桌面顶层窗口（`Progman`），利用 Win32 Owner 语义让窗口在 `Win+D` 时随桌面留住不被最小化；另监听 `TaskbarCreated` 在 Explorer 重启后自愈 | 随 `WorkerW` 留住，但 Explorer 重启时子窗口会被连带销毁 |
| **鼠标交互** | 原生接收卡片区域内的点击/悬停/拖动；空白区靠 `WS_EX_TRANSPARENT` 穿透给桌面 | 被 `SHELLDLL_DefView`（桌面图标层）拦住输入，常需全局低级鼠标钩子手工转发 |
| **置底稳定性** | 窗口过程拦截 `WM_WINDOWPOSCHANGING` 强制 `hwndInsertAfter = HWND_BOTTOM`，拦截 `WM_MOUSEACTIVATE` 返回 `MA_NOACTIVATE`，点击卡片也不会浮到普通窗口前面 | 靠父子层级保证在普通窗口之下 |

### 推荐做法（W1）实现细则

新增平台模块 `src/desktop/tauri/src/win32/desktop_layer.rs`（遵循 `src/desktop/tauri/AGENTS.md`：`unsafe` 全部收敛在 `win32/`）：
1. **窗口样式**：无边框透明窗口，移除标题栏，加 `WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE`（不进任务栏与 `Alt+Tab`，点击不抢前台焦点）。
2. **Owner 绑定防 `Win+D` 最小化**：通过 `FindWindowW("Progman", None)` 找到桌面宿主句柄，用 `SetWindowLongPtrW(hwnd, GWLP_HWNDPARENT, progman)` 建立 Owner 关系（**绝不调用 `SetParent`**）。
3. **锁在最底层**：
   - 在子类化窗口过程里处理 `WM_WINDOWPOSCHANGING`：除非处于「临时置前编辑」态，强制 `SWP_NOACTIVATE` 且将 `hwndInsertAfter` 改为 `HWND_BOTTOM`（并清除 `SWP_NOZORDER` 防止被系统抬升）。
   - 处理 `WM_MOUSEACTIVATE` 返回 `MA_NOACTIVATE`。
4. **Explorer 重启与显示变更自愈**：
   - 监听 `RegisterWindowMessageW("TaskbarCreated")`，重新绑定新 `Progman` 并执行一次 `SetWindowPos(HWND_BOTTOM)`。
   - 监听 `WM_DISPLAYCHANGE` / `WM_DPICHANGED`，同步更新画布尺寸与卡片工作区边界钳位（防止拔掉副屏后卡片丢在屏外）。
5. **与 `win32::desktop` 协作**：注意 `src/desktop/tauri/src/win32/desktop.rs` 已有的「最小化全部窗口」（新手引导用），桌面组件因为有 `WS_EX_TOOLWINDOW` + `Progman` Owner，不会误被引导流程最小化或干扰。

---

## 3. macOS 桌面层实现

macOS 原生窗口层语义远比 Windows 干净，新增平台模块 `src/desktop/tauri/src/macos/desktop_layer.rs`（通过 `objc2-app-kit` 操作 Tauri `WebviewWindow` 的底层 `NSWindow`）：

1. **窗口层级**：
   - 设为 `CGWindowLevelForKey(kCGDesktopIconWindowLevelKey) + 1`（位于桌面壁纸与桌面图标之上、所有普通应用窗口 `NSNormalWindowLevel` 之下）。
   - 若用户希望「连桌面图标也压在组件上面」，可备选 `kCGDesktopWindowLevel + 1`（但该层级无法接收点击，仅适合纯展示）。
2. **空间与调度行为（`NSWindowCollectionBehavior`）**：
   - `canJoinAllSpaces`：切换桌面 Space 时随桌面常驻。
   - `stationary`：Mission Control（调度中心）和显示桌面（`F11` / 触控板张开）时原地停留在桌面上，不飞出屏幕。
   - `ignoresCycle`：不进入 `Cmd+Tab` / `Cmd+~` 窗口循环。
   - `fullScreenNone`：绝不参与原生全屏 Space 覆盖。
3. **焦点与首击**：
   - 透明无阴影、隐藏标题栏；`acceptsFirstMouse = true` 允许用户不激活浮屿即可直接点勾选待办或切页。
   - 非编辑态不抢主窗口焦点（`nonactivatingPanel` 或拦截 `canBecomeKey`）。
4. **为何不走 macOS 原生 WidgetKit**：WidgetKit 要求独立 SwiftUI App Extension，只能按静态 Timeline 刷新，无法承载浮屿已有的 React 小组件与第 3 版第三方插件，且维护两套界面成本过高。桌面层 `NSWindow` 能与 Windows 共用同一套前端画布与组件协议。

---

## 4. 窗口形态：单画布 vs 每卡片独立窗口

这是影响内存、开发复杂度和体验的最关键架构决策：

| 维度 | 方案 A（推荐）：单画布窗口 + 动态矩形点击穿透 | 方案 B：每张卡片一个独立 Tauri 窗口 |
| --- | --- | --- |
| **内存占用（摆 5 张卡片）** | **~35–45 MB**（仅 1 个 WebView2 / WKWebView 进程） | **~150–220 MB**（5 个独立渲染进程） |
| **空白桌面穿透** | 复用悬浮岛已成熟的鼠标命中轮询机制：前端上报各卡片 CSS 像素矩形列表（`set_desktop_widget_rects`），光标不在任何卡片内时原生层开启点击穿透（`WS_EX_TRANSPARENT` / `ignoresMouseEvents = true`），空白处点选/框选/右键直达桌面 | 天然无空白区，但每张卡片都要各自管理 DPI、层级与 `Win+D` |
| **布局体验** | **极佳**：同一画布内自由拖动、网格吸附、防重叠参考线、统一编辑/锁定浮条，启动无多窗口闪烁错拍 | 跨窗口对齐吸附复杂，多窗口同时出现时易闪烁 |
| **多屏扩展** | 每块启用的显示器最多 1 个画布窗口（`desktop-widgets-<screenKey>`），MVP 可先只开主屏/指定单屏 | 任意跨屏拖动，但仍需每窗口维护各自 DPI |

**结论**：采用 **方案 A（单画布窗口 `?window=desktop-widgets` + 原生卡片矩形动态点击穿透）**。它与悬浮岛 `main` 窗口的透明舞台 + 原生命中穿透架构一脉相承，内存开销降低 70% 以上。

---

## 5. 与悬浮岛、插件 `windows/v1` 及界面组件包的衔接

### 5.1 复用现有 `island.widget/v1`（一套代码，双端运行）

仓库目前已有 17 个内置小组件和官方天气插件注册在 `island.widget/v1`（见 `src/desktop/ui/windows/island/slots/widget.ts`、`plugins/v3/official/weather/`）：
- 桌面画布（`?window=desktop-widgets`）直接作为 `island.widget/v1` 的第二个承载容器渲染 `SlotView`（每个卡片自带错误边界，单个插件异常不影响其他桌面卡片或主岛）。
- 传递相同的 `IslandWidgetProps`（`width`、`height`、尺寸档位）与主题 CSS 变量（`tokens.css`、深浅色、强调色、液态玻璃/经典底色，并支持独立的桌面卡片透明度）。
- **状态零重复**：
  - 内置小组件（待办、日历、天气、计时器、系统监控等）：直接复用各自 `features/<领域>/` 的 Tauri 命令、事件和 `localStorage` `storage` 同步（在桌面勾选待办，悬浮岛立即同步；在岛上新建日程，桌面立即刷新）。
  - 第三方插件小组件：桌面画布通过同一本机 WebSocket 连入第 3 版插件宿主（复用 `src/desktop/ui/features/plugin-kernel/`），渲染插件提供的 `island.widget/v1` 组件包（含 `fuyu-plugin/ui`）。

### 5.2 与 `windows/v1`（插件独立窗口）的关系

`src/desktop/tauri/src/plugin_kernel/plugin_windows.rs` 已经实现了 `plugin-window-<n>`（支持 `kind: "overlay" | "widget"`、`alwaysOnTop`、`clickThrough` 与 `plugin-windows/v1` 护栏）。
- **推荐分工**：
  - **桌面卡片**（网格、小尺寸、信息展示）走 **桌面画布 + `island.widget/v1`**，统一由浮屿管理排版、透明度、锁定与省电休眠，用户可在「设置 → 桌面组件」或岛首页右键一键「放到桌面」。
  - **独立插件桌面窗口**（需要自定义任意形状或独立生命周期的插件）在阶段 2 可为 `windows/v1` 的 `create` / `update` 增量扩展可选字段 `layer?: "normal" | "desktop"`（默认 `"normal"`，与 `alwaysOnTop: true` 互斥，并受 `plugin-windows/v1` 的「隐藏全部窗口」护栏管辖），底层直接复用 `win32/desktop_layer.rs` 与 `macos/desktop_layer.rs`。

### 5.3 与悬浮岛的交互边界

- **焦点安全**：桌面组件默认**不获取键盘焦点**（遵循 `docs/architecture/history/plugin-windows.md` 既有安全原则：常驻桌面的小组件不应能伪装密码框或劫持输入）。
- **轻量直操 + 深度跳岛**：桌面卡片支持单击操作（勾选待办、切日历月份、刷新天气、启停计时器）；需要输入文字或查看完整列表时（如点待办「+」或标题按钮），通过现有 `islandAction` 唤起悬浮岛并打开对应页面。
- **独立布局数据**：桌面卡片列表、位置、尺寸、锁定状态、不透明度独立存放在新契约键（如 `fuyu-desktop-widgets`，或经 `settings-backup` 一并备份），不影响岛首页的 `custom-panels` 排版。

---

## 6. 性能、内存与省电设计

桌面组件是长时间常驻窗口，必须严格遵循浮屿轻量化目标并与 D158（`src/desktop/ui/lib/refresh-scheduler/`）对齐：

1. **按需创建与销毁**：
   - 功能默认关闭；仅当总开关开启且至少有 1 张卡片时才创建 `desktop-widgets` 窗口。
   - 用户关闭总开关或移除最后一张卡片时直接 `destroy()` 窗口，内存回归 0 MB。
2. **遮挡检测 + 刷新降频**：
   - Rust 侧低频（2–3 秒或前台窗口切换事件触发）判断桌面画布所在显示器是否被**全屏应用、最大化窗口、锁屏或休眠**完全遮挡。
   - 被完全遮挡时向前端同步 `desktopVisible = false`，接入 `refresh-scheduler`（`smart` 档降频、`saver` 档暂停所有非关键轮询；停止秒级时钟/系统监控采样）。
3. **WebView2 自动挂起（Windows）**：
   - 复用已有 `src/desktop/tauri/src/win32/webview_suspend.rs`（`ICoreWebView2_3::TrySuspend` / `Resume`）：
     - 桌面被持续遮挡超过阈值（例如 30 秒）或进入省电模式时，自动挂起桌面画布 WebView2（CPU 归零、释放脚本定时器与部分工作集内存）。
     - 检测到用户返回桌面（`Win+D`、最大化窗口切走/最小化、鼠标进入卡片矩形）时立刻 `resume()`（实测恢复通常 < 50ms），并触发一次 `refreshOnWake` 补齐最新时间/待办/天气。
4. **零装饰动效与减少动画**：
   - 桌面常驻卡片不做无限呼吸/流动动画（液态玻璃流动层默认静止，避免持续 GPU 合成）。
   - 拖动与缩放遵循跟手无过渡，其余状态切换严格遵守 `fuyu-motion`、`prefers-reduced-motion` 与 `html[data-power-motion="reduce"]`。

---

## 7. 分阶段实施路线

| 阶段 | 范围 | 验收重点 |
| --- | --- | --- |
| **阶段 0：Windows 桌面层原型** | 实现 `win32/desktop_layer.rs` + 最小 `?window=desktop-widgets` 画布与动态点击穿透，挂载 1–2 张静态/待办卡片 | Windows 10 / 11（含 24H2）真机验证：`Win+D` 留存、点击不浮上普通窗口、空白区可框选/右键桌面图标、100%/150% DPI 定位准确、重启 `explorer.exe` 后自动恢复 |
| **阶段 1：Windows MVP** | 接通首批内置 `island.widget/v1`（待办、日历、天气、计时器、系统监控），自由拖动/网格吸附、调整大小、锁定位置、透明度与毛玻璃底色、遮挡降频 + `webview_suspend`、设置页入口与备份 | 5 张卡片常驻内存 < 60 MB，被全屏/最大化遮挡 30s 后 CPU ~0%，桌面与岛状态双向实时同步 |
| **阶段 2：macOS 适配与插件开放** | 实现 `macos/desktop_layer.rs`，开放第三方 `island.widget/v1` 插件放到桌面，评估多屏画布与 `windows/v1` 的 `layer: "desktop"` | macOS Mission Control / 显示桌面 / 多 Space 行为符合预期，第三方天气等插件可直接上桌面 |

---

## 8. 待用户/总管拍板的决策点

1. **Windows 桌面层实现方式**：
   - **A（推荐）**：独立透明顶层窗口 + `Progman` Owner（防 `Win+D` 最小化）+ `WM_WINDOWPOSCHANGING` 锁 `HWND_BOTTOM`（兼容 Win11 24H2、透明与高 DPI 稳定）。
   - **B**：经典 `0x052C` 拆分 `WorkerW` + `SetParent` 挂载。
2. **窗口架构**：
   - **A（推荐）**：单画布透明窗口 + 原生卡片矩形动态点击穿透（多卡片只占 1 个 WebView2 进程、支持网格吸附）。
   - **B**：每张卡片一个独立窗口（内存随卡片数线性增长）。
3. **组件接入路线**：
   - **A（推荐）**：直接复用 `island.widget/v1`（内置与第三方插件一套代码同时支持岛首页与桌面）；阶段 2 再视需要给 `windows/v1` 加 `layer: "desktop"`。
   - **B**：不复用 `island.widget/v1`，专门另做一套桌面组件协议或仅走 `windows/v1`。
4. **桌面卡片交互与焦点策略**：
   - **A（推荐）**：支持轻量点击（勾选待办、切月、刷新、启停计时），**不抢键盘焦点**，新建/输入类操作点击后直接唤起悬浮岛对应页。
   - **B**：允许桌面卡片直接获取键盘焦点并原地输入文字。
5. **MVP 首批内置组件与管理入口**：
   - **A（推荐）**：首批开放待办、日历、天气、计时器、系统监控（默认总开关关闭）；在「设置 → 外观/桌面组件」提供管理页，并支持从桌面右键或岛首页小组件一键添加/锁定/移除。
   - **B**：首批仅开放待办 + 日历 + 天气三项，全部只在设置页开关。
6. **多显示器支持节奏**：
   - **A（推荐）**：阶段 0/1 先支持单块指定显示器（默认主屏，设置里可切换目标屏），阶段 2 再扩展每屏一块画布。
   - **B**：阶段 1 即支持同时在多块显示器上摆放组件。

---

## 9. 拍板记录（2026-12-07，总管定）

总管审核后拍板：**第 8 节 6 项决策全部采用推荐的方案 A**，作为阶段 0/1 实施基线：

1. **Windows 桌面层**：独立透明顶层窗口 + `Progman` Owner（`GWLP_HWNDPARENT`，不调 `SetParent`）+ `WM_WINDOWPOSCHANGING` 锁 `HWND_BOTTOM` + `WM_MOUSEACTIVATE` 返回 `MA_NOACTIVATE` + `TaskbarCreated` 自愈。
2. **窗口架构**：单画布透明窗口（`desktop-widgets` / `?window=desktop-widgets`）+ 原生卡片矩形动态点击穿透（空白桌面 `WS_EX_TRANSPARENT`）。
3. **组件生态**：复用 `island.widget/v1`（内置与第三方插件一套代码同时支持岛首页与桌面）；阶段 2 再评估 `windows/v1` 增量加 `layer: "desktop"`。
4. **交互与焦点**：允许轻量点击（勾选待办、切月、刷新天气、启停计时），绝不抢占键盘焦点；文字输入或新建类操作唤起悬浮岛对应页。
5. **首批内置组件与开关**：默认关闭总开关；首批支持待办、日历、天气、计时器、系统监控 5 类内置小组件，设置页提供开关/屏幕/透明度/锁定管理。
6. **多屏策略**：阶段 0/1 先支持单块指定显示器（默认主屏，设置页可切换目标屏），阶段 2 再扩展多屏独立画布。
