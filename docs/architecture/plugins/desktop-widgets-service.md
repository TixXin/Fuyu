---
status: active
last_reviewed: 2026-12-20
---

# 桌面组件逻辑与渲染分离及 `fuyu.desktop-widgets/v1` 服务设计

> 状态：**实施中**（E125.6 / issue [#2087](https://github.com/TixXin/fuyu/issues/2087)，「极简主体改造」阶段 1 第 6 步）。
>
> 相关文档：[极简主体改造计划](../history/micro-shell-plan.md)（阶段 1.6、决策 2B / 3C）、[极简主体与基础插件调研](../../research/plugin/micro-shell-and-foundation-plugins.md)（第 3.2、3.4、4.1–4.5 节）、[桌面组件容器设计](desktop-widget-container.md)（E116）、[无头内核计划](../headless-kernel-plan.md)（E113.11）。

## 一、现状与职责边界（决策 2B）

桌面组件目前已作为内置插件 `desktop-widgets` 登记在 `src/desktop/ui/features/builtins.json` 与 Rust `desktop_widgets::init` 的 `builtins::register("desktop-widgets", "windows", ...)` 中（E125.2），但代码仍混有两类职责：

1. **主体画布渲染器（留主体）**：
   - Rust 侧 `src/desktop/tauri/src/desktop_widgets/` 与 `companion_windows/`：每块活跃显示器一个桌面底层透明 WebView 窗口（`desktop-widgets-0..N`）、Windows `WorkerW` / `SHELLDLL_DefView` 挂载与 macOS 桌面层 `NSPanel`、24 FPS 鼠标命中穿透矩形、全屏遮挡自动休眠。
   - 前端侧 `src/desktop/ui/windows/desktop-widgets/`：画布 React 树、8 向缩放手柄 DOM 交互、拖拽跟手变换、毛玻璃/图片背景渲染、插槽组件挂载。
2. **实例数据、布局算法与公开服务（归逻辑层与 `desktop-widgets` 插件宿主）**：
   - 实例清单归一化、ID 分配、显示器归属分配、外观与配置校验、无重叠空位查找、碰撞/缩放/吸附纯几何计算（不依赖任何 DOM、`window` 或 `localStorage`，其中每帧拖拽/缩放要算的 `arrange`、`resize`、`bounds`、`frame` 作为纯模块供画布渲染与宿主服务共享）。
   - 公开实验服务 `fuyu.desktop-widgets/v1`（挂在内置插件 `desktop-widgets` 的 `host/index.mjs` 上）与设置页分区（`features/desktop-widgets/plugin/settings.tsx`）。

阶段 1 先在仓库内把「不依赖 DOM 的纯逻辑模块」与「WebView 本地缓存 / 画布渲染」拆清边界，使 Node 插件宿主中的 `fuyu.desktop-widgets/v1` 只依赖纯逻辑层与 Rust 内核接口，不引入任何浏览器全局对象。

---

## 二、实例清单存储与唯一写入方

### 1. 现状：数据存在哪

实例清单和全局画布设置存放在键 `fuyu-desktop-widgets`（`DesktopWidgetsSettings`：`{ enabled, monitorKey, locked, opacity, widgets: DesktopWidgetItem[] }`）中，原本存在两份副本：

- 窗口侧：`features/desktop-widgets/storage.ts` 直接读写 `window.localStorage["fuyu-desktop-widgets"]`，以同窗 `CustomEvent("fuyu:desktop-widgets")` 与跨窗口 `StorageEvent` 通知 React 重渲染。
- 内核侧：各窗口启动 `connectSettingsClient()` 后，将 `localStorage` 改动以 300ms 防抖经 `save_settings_changes` 写入 `<fuyuHome>/settings.json` 的 `keys["fuyu-desktop-widgets"]`，同时更新内核内存 `fuyu_kernel::settings::SettingsHub` 并触发 `companion_windows::refresh()` 起停画布窗口。

### 2. 方案选择：为什么把权威写入方收口到 Rust 内核协调器

宿主（Node）里的服务读写布局有两条候选路径：

| 方案 | 做法 | 结论与原因 |
|---|---|---|
| A. 经 Rust 命令/事件转发给持有布局的窗口 | Node 宿主调 Rust，Rust 发事件给某个前端窗口改 `localStorage` 并回传结果 | **不选**。① 岛窗口关闭（无头模式 E113.11）且桌面画布窗口未打开（例如 `enabled: false`、或当前 0 张活跃卡片尚未建画布窗口）时，没有任何存活的 WebView 窗口能应答 `status` / `list` / `add` / `update` / `remove`；② 多屏下同时存在 `desktop-widgets-0..N` 与 `settings` 等多个窗口，显示器插拔导致窗口销毁重建时会丢请求，且双端各自写 `localStorage` 后经 300ms 顶层字段合并会互相覆盖 `widgets` 数组。 |
| B. **Rust 内核协调器作为唯一持久化写入方，窗口订阅渲染并经同一入口提交** | `<fuyuHome>/settings.json`（连同内存 `SettingsHub`）中的 `fuyu-desktop-widgets` 为唯一权威源，所有写操作在 Rust 侧同一把锁内串行提交 | **采用**。① 严格保证**同一份数据只有一个写入方**；② 岛关着、画布窗口没开时，内核直接从 `SettingsHub` / `settings.json` 与 `available_monitors()` 应答全部读写；③ 0 张卡时插件调 `add()` 写入第 1 张卡，内核 `settings_saved` 立即触发 `companion_windows::refresh()` 自动拉起画布窗口。 |

### 3. 单一写入方的数据流

> 权威存储放在 `<fuyuHome>/settings.json`、窗口 `localStorage` 做镜像的方案已于 2026-12-20 由总管确认定案。

1. **权威读写协调器（Rust）**：
   - 读取时优先取内核 `SettingsHub` / `<fuyuHome>/settings.json` 中的 `fuyu-desktop-widgets`（文件尚未创建时返回 `raw: null` 与单调版本号 `version`）。启动头 1.5 秒内若 `main` 窗口存在且尚未完成首次设置同步，且 `settings.json` 尚无该键，宿主状态标记 `bootstrapping: true` 并让插件 `add()` 短暂等待窗口把旧 `localStorage` 布局回灌进 `settings.json`，避免用仅含 1 张新卡的布局盖掉老用户原有桌面布局。
   - 写入前校验体积上限：单张卡片 `config` 序列化 UTF-8 不超过 **16 KiB**，**单个外部插件全部卡片的 `config` 合计不超过 32 KiB**，插件侧写入整份 `fuyu-desktop-widgets` 布局序列化 UTF-8 不超过 **256 KiB**（超限一律返回明确错误 `too-large`）；用户自身在窗口侧的保存按扣除外部插件卡片 `config` 后的用户布局计量（≤ 256 KiB，且总存储安全上限 1 MiB 远低于 `settings.json` 的 4 MiB），确保用户自己的操作不会因多个插件写满各自配额而失败。
   - 写入时统一走持有 `settings_file::lock()` 的原子更新函数：校验可选的 `expectedVersion`（单调版本号）与 `before` 基线（CAS 乐观并发控制）-> 写入 `settings.json` -> 递增版本号 -> 调用 `kernel::settings_saved` 与 `kernel::announce`（驱动 `companion_windows::refresh()` 与同步标记）-> 向所有打开的 WebView 窗口广播带 `{ raw, version, source }` 的 `desktop-widgets-settings-changed` -> 经 `settings.changed` 通知插件宿主对比前后实例快照。
2. **Node 宿主服务（`fuyu.desktop-widgets/v1`）**：
   - `status()` / `list()` 调 Rust `#[host_service("desktopWidgets.state")]` 获取权威设置 JSON、版本号、启动引导标记、显示器列表和画布运行状态，用纯逻辑模块解析与按权限过滤。
   - `add()` / `update()` / `remove()` 读取当前 `desktopWidgets.state`，在纯逻辑模块中完成属主校验、体积校验与新快照计算，再调 `#[host_service("desktopWidgets.mutate")]` 带 `before` 基线原子提交；若并发窗口刚好改过布局导致 `conflict`，宿主自动拿最新快照重算并重试（最多 4 次），不丢任何一方的改动。`add()` 保持原有 `enabled` 值，用户关闭桌面组件总开关时照样写入卡片清单但不强行打开总开关。
3. **前端窗口（画布 `DesktopWidgetsApp` 与设置页 `settings.tsx`）**：
   - Tauri 运行态下，前端通过 `features/desktop-widgets/storageSync.ts` 做 120ms 防抖与单飞串行提交：`save()` 时锁定本轮本地改动所基于的权威版本号与快照基线，防抖或飞行期间收到其他来源（如插件 `add()` / `update()`）的广播回声时绝不改写 CAS 基线；经 `save_desktop_widgets_settings` 携带 `expectedVersion`、`before` 与窗口级 `source` 标识提交给 Rust 协调器。写入 `localStorage` 镜像时走 `withoutOwnWriteTracking` 屏蔽 `settingsClient` 的 300ms 重复回写，窗口发起的保存也不再触发 `tell_a_window` 整份重读。
   - 窗口监听 `desktop-widgets-settings-changed` 的 `{ raw, version, source }`：忽略 `version <= knownVersion` 的旧广播，并识别自身 `source` 回声（拖滑块等连续本地写入期间不用旧回声写回 UI）；若保存飞行期间收到了更新的外来版本回声，记下最新外来版本号并在本轮 `drain` 结束后若高于当前 `knownVersion` 则主动 `loadHost` 对账（此时若有新的待写改动则走三路合并）。
   - 若 Rust 返回 CAS 冲突（如防抖期间插件并发新增了卡片或更新了 `config`），前端通过 `storageRebase.ts` 将本轮本地改动按卡片实例 `id` 与修改字段三路重放到最新权威值上再次提交（本地未动过的卡片及属性一律取权威值，既不丢用户拖动/设置改动也不覆盖插件刚写的卡片与 `config`）；仅在连续重试耗尽或写盘失败（磁盘满等）时记录告警/错误日志并将界面回滚到 Rust 权威值。若 `localStorage.setItem` 触发配额异常（`QuotaExceededError`），同样记录错误日志并发出存储错误事件，同时保留内存镜像保证界面展示真实权威状态。
   - 纯前端浏览器回归页（`mockIPC` 未接入真实后端时）：`save_desktop_widgets_settings` 返回空值时自动保留本地 `localStorage` 更新，确保现有回归页与快照零变化。

---

## 三、显示器 ID 与 `system-control/v1` 对齐

`system-control/v1` 的 `displays()`（`plugin_kernel/system_control_power.rs`）枚举 `app.available_monitors()`，按原始物理像素生成 ID：

```text
{index}:{physWidth}x{physHeight}@{physX},{physY}
```

而 `desktop_widgets` 内部持久化的 `monitorKey`（`desktop_widgets/runtime.rs`）使用 `island::screen::{monitor_origin, monitor_size}` 生成：

```text
{origin.x},{origin.y}:{size.width}x{size.height}
```

注意：**在 macOS 上，`island::screen` 会把 `monitor.position()` 和 `monitor.size()` 除以 `scale_factor` 换算为逻辑点（points）**，而在 Windows 上保留物理像素。因此在 Retina 屏（如 2x）下，`monitorKey` 是逻辑尺寸（如 `0,0:1512x982`），`system-control/v1` 的 `display.id` 是物理尺寸（如 `0:3024x1964@0,0`），**绝不能在 TypeScript 侧靠字符串拆分硬转**。

对齐做法：

1. 在 Rust 侧抽出公共的显示器描述符构造函数，与 `systemControl.displays` 对同一个 `tauri::Monitor` 生成完全一致的 `DesktopDisplay`（`id`、`name`、`primary`、`bounds`、`workArea`、`scaleFactor`），同时附带内部映射字段 `monitorKey` 以及画布工作区逻辑宽高（`logicalWorkWidth`、`logicalWorkHeight`，与 `desktop_widgets/geometry.rs` 算法完全同源）。
2. **按 `"system:read"` 权限分级暴露显示器 ID**：
   - 调用方声明了 `"system:read"` 时，`status().displays`、`list()`、`add()` / `update()` 返回值及 `instanceAdded` / `instanceChanged` 事件中的 `instance.display` 全部使用上述 `DesktopDisplay.id`，可与 `system-control/v1` 的 `displays()` 直接互通。
   - 调用方**未声明** `"system:read"` 时：`status()` 省略 `displays` 字段；`list()`、`add()` / `update()` 返回值及发往该接收方的 `instanceAdded` / `instanceChanged` 事件中，`instance.display` 统一替换为基于宿主本地随机密钥 HMAC 生成的不透明标识符（`disp_<20位hex>`，同一显示器跨调用稳定、不可反推分辨率与坐标），插件亦可将该不透明 `display` 传回 `add({ display })` / `update({ display })` 定位同一显示器。
3. 卡片记录的 `monitorKey` 对不上任何已连接的屏幕时，先按左上角坐标（冒号前那段）找：恰好只有一块屏幕坐标相同，就认作同一块屏改了分辨率，卡片、`display` 和画布都跟着它，存档里的 `monitorKey` 不改写；没有或不止一块时按已拔出处理。规则在 `monitorMatch.ts` 的 `matchMonitorKey` 和 `desktop_widgets/geometry.rs` 的 `match_monitor_key`，两边要一起改（D278）。
4. 当某张卡片绑定的旧显示器当前已拔出时：读取实例列表保留确定性的离线标识（有 `"system:read"` 时为原 `monitorKey`，无 `"system:read"` 时同样转为不透明标识），画布渲染与 `status()` 仍按主屏回退规则工作，不篡改用户持久化的副屏归属；调用 `add` / `update` 传入未知 `display` 时抛 `bad-params`。

---

## 四、权限模型与决策 3C 四项守卫

### 1. 权限分级与实例隔离

| 操作 | 默认（不声明 `"desktop:layout"`） | 声明 `"desktop:layout"`（仅非受限宿主生效） |
|---|---|---|
| `status()` | 允许（返回画布开关、可见性与锁定态；仅同时声明 `"system:read"` 时才返回 `displays` 显示器名称与坐标） | 同左（`displays` 同样需要 `"system:read"`） |
| `list()` | **仅返回 `ownerPlugin === 调用方插件` 的实例**（无 `"system:read"` 时 `instance.display` 为稳定不透明 ID） | 返回桌面上全部实例（含内置与其他插件；无 `"system:read"` 时 `instance.display` 同样为不透明 ID） |
| `add()` | 服务端仅按清单 `fuyu.desktopWidgets.widgets` 声明与画布/岛运行时槽位注册表登记（`syncSlotOwners` 仅采信真实 `caller.window`）校验 `widgetId` 属于调用方自身（第三方插件应在清单里声明 `fuyu.desktopWidgets.widgets`，否则要等画布或岛登记了槽位才能 `add()`；不扫源码、不打入编译器依赖，禁止内置 `todos` 等 ID）；不强制改 `enabled: true`；单卡 `config` ≤ 16 KiB、单插件 `config` 总预算 ≤ 32 KiB、整份布局 ≤ 256 KiB；**单插件最多 8 个实例**；**首次 `add` 需用户同意一次**（应用不在前台时回 `reason: "not-foreground"` 且不计冷却）；**放不下回 `no-space` 绝不挤走已有卡片** | 同左（`add` 始终只能放自己插件的组件） |
| `update()` | 仅能修改本插件实例（动他人实例抛 `forbidden`）；单卡 `config` ≤ 16 KiB、单插件 `config` 总预算 ≤ 32 KiB、布局 ≤ 256 KiB；`locked === true` 时传 `bounds` 或 `display` 拒绝并回 `{ updated: false, reason: "locked" }`，改 `config` / `hidden` 允许 | 可修改任意插件实例；`locked === true` 时同样遵守用户锁定保护，拒绝改 `bounds` / `display` |
| `remove()` | 仅能删除本插件实例（删他人实例抛 `forbidden`） | 可删除任意实例 |
| `instanceAdded` / `instanceRemoved` / `instanceChanged` | **仅收到 `ownerPlugin === 调用方插件` 的事件**（按接收方是否有 `"system:read"` 独立脱敏 `instance.display`） | 收到全部实例的生命周期事件（按接收方是否有 `"system:read"` 独立脱敏 `instance.display`） |

与既有 `"desktop:bounds"` 的边界：`"desktop:bounds"` 继续管画布内单个组件渲染期调用 `props.requestBounds(patch)` 自适应微调（每实例 10 秒 10 次限速）；`fuyu.desktop-widgets/v1` 管插件宿主侧的实例增删改查。

### 2. 首次 `add` 的一次性用户同意

- **授权与槽位归属持久化及卸载清理**：存放在 `<fuyuHome>/desktop-widgets-plugin-grants.json`（`{ version: 1, grants: { <pluginId>: <grantedAtMs> }, denied?: { <pluginId>: <deniedAtMs> }, ownedWidgets?: { <pluginId>: [<widgetId>...] } }`）。插件卸载时在 `marketProvider.mjs` 中调 `desktopWidgets.clearGrant` 同时清理授权记录、拒绝冷却、槽位归属记录及该插件留在 `settings.json` 中的桌面组件卡片（卸载清卡与宿主服务共用同一套属主规则：显式 `pluginId` 匹配，或无 `pluginId` 非内置旧卡在 `ownedWidgets` 中仅有该插件这唯一一个候选属主时清除；不再按 `widgetId === pluginId` 猜测，零个或多个候选属主的旧卡一律归内置 `desktop-widgets`）。
- **与现有授权弹层对齐**：
  1. **设置页授权弹层与详情页管理**：扩展设置页现有的 `PluginGrantPrompt`（`pluginGrantNeeds.ts` / `usePluginGrants.ts`）与插件详情页的 `PluginDesktopWidgetsGrantGroup`（对应 Tauri 命令 `get_plugin_desktop_widget_grants`、`set_plugin_desktop_widget_grant`、`revoke_plugin_desktop_widget_grants` 与事件 `desktop-widgets-plugin-grants-changed`，**仅 `settings` 窗口可授予与撤销，`main` 窗口仅可撤销，`desktop-widgets*` 与 `plugin-window-*` 一律拒绝**）。用户在设置页**显式授予**时清除拒绝冷却；用户在设置页或主窗口**撤销或关闭授权**时写入 5 分钟拒绝冷却（防止插件趁设置窗口聚焦立即重弹窗）。
  2. **运行时首次 `add()` 非阻塞异步询问**：若插件调用 `add()` 时（已通过 `widgetId` 属主校验与 8 个上限预检）尚未在授权表中获准，Rust 侧 `desktopWidgets.ensureAddGrant` **不阻塞 4 线程的 `Serve` 宿主服务池**：
     - 同一插件同时只排 1 个待确认请求，重复并发调用立刻返回错误码 `pending-confirmation`；不同插件在独立队列串行弹出。活跃对话框平时仅由对话框回调释放（另设 10 分钟失联兜底超时主动关闭残留原生对话框并释放 `active`，迟到回调不再改动授权表），2 分钟 TTL 仅清理队列中尚未弹出的等待请求，保证全应用同一时刻最多只有 1 个授权确认框。
     - 确认框文案同时展示插件包名 ID、注明请求来自第三方插件（并非浮屿内置功能），并对插件 `displayName` 滤除控制字符/格式控制符（含 `U+00AD`、`U+3164`、`E0000` 标签段等）与换行、折叠连续空白、截断至 40 个字符以内（清洗后为空或与包名相同时仅展示包名）。
     - 对话框挂到当前前台可见且聚焦的 `main`（或 `settings`）父窗口上；岛和设置窗口均不在前台聚焦状态时不弹窗抢焦点、**不写入拒绝冷却**，直接返回 `{ placed: false, reason: "not-foreground" }`，与用户主动拒绝（`"denied"`）区分。
     - 通过 `tauri_plugin_dialog` 的非阻塞 `.show(callback)` 异步展示，用户点击允许/拒绝后经宿主事件 `desktopWidgets.grantDecision` 唤醒等待中的 `add()`。
     - 用户点击拒绝后将拒绝时间落盘 `denied` 并进入 **5 分钟冷却**（`DENY_COOLDOWN_MS`），冷却期内同一插件重试直接返回 `{ placed: false, reason: "denied" }` 不再弹窗；在设置页显式授予后立即解除冷却。

### 3. 受限宿主（`restricted`）与 `worker` 隔离池拦截

- 调用方身份与清单权限一律从主宿主 `ctx.loader` 的插件登记项（`SOURCE.declared` 与 `TIER`）读取，**绝不信任调用参数自报，绝不因包名以 `@fuyu/` 开头（官方插件）而跳过任何检查，也不设置「只给内置插件」的免检捷径**。旧卡无 `pluginId` 时不再按插件短名前缀猜测属主，内置组件 ID 恒定归 `desktop-widgets`，杜绝短名插件认领内置卡片。
- 跑在 `worker` 故障隔离池或 `restricted` 受限宿主里的插件调用 `fuyu.desktop-widgets/v1` 与订阅事件，同样走完整的实验接口校验（`fuyu.experimental` 必须含 `"fuyu.desktop-widgets/v1"`）、归属隔离、8 个实例上限与首次 `add` 授权检查。
- 受限宿主（`tier === "restricted"`）**禁用 `"desktop:layout"` 跨插件能力**：即便手动安装的未信任插件在 `package.json` 写了 `"desktop:layout"`，宿主也不赋予跨插件查看/修改/删卡/事件订阅权限（跨插件 `update` / `remove` 一律抛 `forbidden`，`list` 与事件只见自身实例）；同时受限宿主中的插件无法绕过用户授权静默 `add()`（在用户未信任/未授权前 `add()` 返回 `{ placed: false, reason: "denied" }`）。
- 宿主使用 `Services` 提供的 `provider.emitOwn(event, data, targetPlugin)` 向目标插件定向投递实例事件，覆盖主宿主、`worker` 池、`process` 隔离进程、`restricted` 对端与插件窗口，同时 `sockets.mjs` 保持 `peerPlugin` 过滤确保 `isolated.services` / `isolated.interest` 不会串发到其他受限插件进程。

### 5. 安全边界（客户端同 WebView 既有信任模型）

按照插件平台第 3 版当前的客户端渲染架构（参见 [settings-layout.md](settings-layout.md) 及 `system-control/v1` 等既有服务的同级信任边界），插件的客户端界面代码（`client.desktop`、`client.island`、`client.settings`）被直接挂载到桌面画布窗口（`desktop-widgets*`）、岛主窗口（`main`）或设置窗口（`settings`）同一个 WebView 上下文中运行：

- Rust 命令基于窗口 `label` 的白名单（如 `save_desktop_widgets_settings` 允许 `main` / `settings` / `desktop-widgets*`，`set_plugin_desktop_widget_grant` 仅允许 `settings`，`revoke_plugin_desktop_widget_grants` 允许 `settings` 与 `main`）用于隔离独立插件窗口（`plugin-window-*`）和无关伴随窗口，但不能阻止已被加载进同一特权 WebView 内的客户端脚本直接 `invoke` 该窗口自身获准的 Tauri 命令。
- `desktop-widgets-settings-changed` 通过 `app.emit` 向所有打开的 WebView 窗口（含 `plugin-window-*`）广播最新的 `fuyu-desktop-widgets` 快照，其中包含各卡片的 `config` JSON。因此卡片 `config` 仅用于存放非敏感的展示配置，插件不得在卡片 `config` 中存放 API 密钥、令牌或隐私凭据（敏感凭据须存入 `secrets/v1`）。
- 这一客户端同 WebView 边界属于项目现有的整体信任模型，本阶段保持一致不另起隔离机制；后续阶段引入纯数据视图 IR（`setView` / `push`）或客户端子帧隔离时再统一演进。

### 4. 访问记录与审核规则

- **访问记录**：所有方法调用（`status`、`list`、`add`、`update`、`remove`）和事件订阅（`on(instanceAdded)` 等）均通过 `Services` 的 `onUse` 回调自动记入 `AccessRecord`（`plugins-v3/access.json` 的 `services["fuyu.desktop-widgets/v1"]`）。
- **CLI 与市场审核规则**：
  - `packages/plugin-base/src/app/interfaces.mjs` 将 `"fuyu.desktop-widgets/v1"` 登记为 `{ kind: "service", since: "0.3.18-beta.3", experimental: true }`（自动进入 `EXPERIMENTAL_SERVICES`，未声明 `fuyu.experimental` 时运行时报 `experimental-required`，`fuyu-plugin check` 报错提示补上，`@fuyu/plugin-review` 按实验接口标红阻止直接上架市场）。
  - `packages/plugin-manifest` 的 `PERMISSIONS` 新增 `"desktop:layout"`。
  - `packages/plugin-cli`（`fuyu-plugin check`）新增源码使用 `fuyuDesktopWidgetsV1` / `"fuyu.desktop-widgets/v1"` 时对 `fuyu.inject` 的静态检查（不强制要求声明 `"desktop:layout"`，因为只操作自身实例无需该权限）。
  - `@fuyu/plugin-review` 将 `"desktop:layout"` 列入敏感权限黄标提示。

---

## 五、阶段 1 接口范围与「以后」（阶段 2）

### 1. 阶段 1 实现的接口（实验）

服务名：`"fuyu.desktop-widgets/v1"`，SDK 导出：`fuyuDesktopWidgetsV1`。

```ts
export type DesktopWidgetSize = "s" | "m" | "l" | "w" | "xl";
export type DesktopWidgetChrome = "glass" | "frameless";

export interface DesktopWidgetBounds {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface DesktopDisplay {
  id: string;
  name: string | null;
  primary: boolean;
  bounds: DesktopWidgetBounds;
  workArea: DesktopWidgetBounds;
  scaleFactor: number;
}

export interface DesktopWidgetInstance {
  instanceId: string;
  widgetId: string;
  ownerPlugin: string;
  display: string;
  size: DesktopWidgetSize;
  bounds: DesktopWidgetBounds;
  chrome: DesktopWidgetChrome;
  locked: boolean;
  hidden: boolean;
  config: Record<string, unknown>;
}

export interface DesktopWidgetsStatusResult {
  supported: boolean;
  enabled: boolean;
  visible: boolean;
  locked: boolean;
  displays?: DesktopDisplay[];
}

export type DesktopWidgetAddFailureReason = "limit" | "no-space" | "denied" | "not-foreground" | "unknown-widget";

export type DesktopWidgetAddResult =
  | { placed: true; instanceId: string; instance: DesktopWidgetInstance }
  | { placed: false; reason: DesktopWidgetAddFailureReason };

export type DesktopWidgetUpdateFailureReason = "locked" | "not-found" | "no-space";

export interface DesktopWidgetUpdateResult {
  updated: boolean;
  reason?: DesktopWidgetUpdateFailureReason;
  instance?: DesktopWidgetInstance;
}
```

方法与事件清单：

- `status(): Promise<DesktopWidgetsStatusResult>`
- `list(): Promise<{ instances: DesktopWidgetInstance[] }>`
- `add(params: { widgetId: string; size?: DesktopWidgetSize; display?: string; anchor?: "top-left" | "top-right" | "bottom-left" | "bottom-right" | "center"; position?: { x: number; y: number }; dimensions?: { width: number; height: number }; config?: Record<string, unknown>; chrome?: DesktopWidgetChrome }): Promise<DesktopWidgetAddResult>`
- `update(params: { instanceId: string; bounds?: Partial<DesktopWidgetBounds>; display?: string; config?: Record<string, unknown>; hidden?: boolean }): Promise<DesktopWidgetUpdateResult>`
- `remove(params: { instanceId: string }): Promise<{ removed: boolean }>`
- 事件 `instanceAdded`: `{ instanceId: string; widgetId: string; ownerPlugin: string; instance: DesktopWidgetInstance }`
- 事件 `instanceRemoved`: `{ instanceId: string; widgetId: string; ownerPlugin: string }`
- 事件 `instanceChanged`: `{ instanceId: string; instance: DesktopWidgetInstance; change: "bounds" | "display" | "config" | "visibility" }`

### 2. 与调研 4.3 草案的细微说明

1. **`DesktopDisplay` 字段定型**：草案中仅写出类型名 `DesktopDisplay` 并约定与 `system-control/v1` 共用 ID，本文明确其完整字段与 `system-control/v1` 的 `SystemDisplay` 完全同构（`id`、`name`、`primary`、`bounds`、`workArea`、`scaleFactor`）。
2. **`update()` 增加可选 `reason` 与越权错误码**：在兼容草案 `{ updated: boolean; instance?: DesktopWidgetInstance }` 的前提下，当因布局锁定（`"locked"`）、实例不存在（`"not-found"`）或目标位置与现有卡片重叠无空间（`"no-space"`）未更新时，附加可选 `reason` 方便插件分支处理；而无 `"desktop:layout"` 权限试图修改或删除他人实例时，与平台其余服务一致统一抛 `forbidden` 服务错误。
3. **存储项增量 `hidden?: boolean`**：`fuyu-desktop-widgets` 的 `DesktopWidgetItem` 新增可选布尔字段 `hidden`（默认 `false` 不落冗余字段，旧数据无缝直读）；`hidden: true` 的实例保留在清单中（`list()` 可见），但不参与画布 DOM 渲染、点击穿透矩形计算、防重叠占位及 `companion_windows` 的活跃卡片计数。

### 3. 明确留到「以后」（阶段 2）的内容

以下草案条目与耦合不在阶段 1（E125.6）实施，留待阶段 2 及视图 IR 就绪后推进：

1. **纯数据流推卡接口**：`setView({ instanceId, view })` 与 `push({ instanceId, data })`（依赖纯数据视图 IR 定型）。
2. **布局预设能力**：`presets()`、`savePreset()`、`applyPreset()`、`exportPreset()`（归阶段 2 桌面布局管理能力）。
3. **全局环境事件**：`displaysChanged`、`stateChanged`（阶段 1 按需调 `status()` 读取）。
4. **调研 4.4 末尾不阻塞本服务的其余 4 条硬耦合**：
   - 桌面内置待办卡片直接 import `features/todos/store.ts`（待 `todos` 拆为独立插件时改走 `todos/v1`）；
   - `DesktopWidgetsRunners.tsx` 直接挂载天气、系统状态、电量、待办 4 张内置卡片 runner 及 `BUILTINS` 开关桥（待各内置卡片迁出主体时按需加载）；
   - 点击内置卡片跳回岛硬编码 4 个页名 `"todo" | "calendar" | "timer" | "agent"`（待统一迁至命令 ID / `intents/v1`）；
   - 内置天气桌面卡片与 `@fuyu/weather` 双挂（待阶段 2 并回 `@fuyu/weather`）。
