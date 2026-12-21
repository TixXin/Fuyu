# 插件系统级控制服务 `system-control/v1` 与分级授权（设计）

> 状态：**已实现**（2026-12-08）。对应 issue #1783 / 群反馈 `FB-89`。

## 一、背景与分级模型

桌面小组件与第三方插件需要读取硬件/系统状态，或构建自定义控制系统（如音量与音频切换面板、亮度条、演讲防休眠开关、快捷应用与内存清理卡片），同时需守住「源码可审、最小权限、崩溃不拖垮宿主、可随时撤销」的安全底线。

浮屿将插件与桌面小组件的系统能力分为四级（L0–L3），统一归口第 3 版插件权限体系，不另造独立的桌面小组件权限表：

| 分级 | 能力范围 | 权限声明与授权 | 受限宿主（手动未信任） |
|---|---|---|---|
| **L0 常规应用** | 现有业务服务（`timers/v1`、`todos/v1` 等）与 UI 插槽 | `fuyu.inject`，随安装生效 | 允许 |
| **L1 系统只读** | `system-context/v1` 及 `system-control/v1` 只读接口（音量/静音、亮度、音频输出设备、CPU/内存/网速/电池、高内存进程排行、防休眠状态） | `fuyu.permissions: ["system:read"]`，随安装生效，审核标黄 | 允许 |
| **L2 受控系统写操作** | `system-control/v1` 写接口，按域细分：`system:audio`、`system:display`、`system:power`（含锁屏、睡眠、关屏）、`system:apps`、`system:radio`（蓝牙、Wi-Fi，E119.22）；模拟键盘的 `input/v1` 用 `input:simulate`，同一张授权表的 `input` 作用域 | `fuyu.permissions` 声明（须同时含 `system:read`），**安装/更新默认关闭，须在插件详情显式授权**，支持按域撤销、限速与审计 | 拒绝（`forbidden`） |
| **L3 自定义 / 硬核系统对接** | 浮屿未内置的小众系统 API、硬件驱动、注册表/提权控制 | 两条合规路径：<br>1. 主宿主 `child_process`（开源审核 + 运行时访问记录）；<br>2. **本地伴生服务（Local Companion）**：独立运行本机服务，小组件仅作轻量 UI 通过 `127.0.0.1` 通信 | 伴生服务无需放开受限宿主 |

## 二、服务契约与安全护栏

- **服务名 / 提供者**：`system-control/v1`（`systemControlV1`），由 L0 内核常驻宿主 `plugin-kernel` 提供（E125.8 起自 `device-events` 上移），**禁止第三方 `replaces`**。
- **调用侧边界**：
  - 只读方法与 `changed` 事件允许宿主与窗口代码（含桌面小组件）调用，需声明 `system:read`；
  - 所有写方法（`setVolume`、`setMuted`、`setAudioOutput`、`setBrightness`、`setKeepAwake`、`launchApp`、`trimMemoryApps`）**仅限主宿主中的插件宿主代码调用**，前端窗口（含 `desktop-widgets`）须经 `ctx.host.call` 委托自己的宿主，受限宿主一律返回 `forbidden`。
- **Rust 侧防篡改持久化与限速**（`src/desktop/tauri/src/plugin_kernel/system_control_grants.rs`、`system_control.rs`）：
  - 授权表存 `<fuyuHome>/system-control-plugin-grants.json`（位于插件数据目录外，不给 `#[host_service]` 写入口）；
  - Tauri 命令按窗口 label 强校验：`set_plugin_system_grant` 仅 `settings` 可授予，`main` 与 `desktop-widgets*` 仅可撤销，`plugin-window-*` 一律拒绝；
  - 连续写操作（`setVolume` / `setBrightness`）10 秒最多 40 次；离散写操作（`setMuted` / `setAudioOutput` / `setKeepAwake` / `launchApp`）10 秒最多 5 次；`trimMemoryApps` 额外 30 秒冷却；
  - **资源自动回收**：`setKeepAwake` 按 `pluginId` 独立托管防休眠持有者，与用户手动防休眠互不干扰；插件停用、权限撤销、卸载或宿主断开时由 Rust 自动释放锁；
  - 保留最近 50 条审计日志（`get_plugin_system_audit`，仅 `settings` 可读）；卸载插件经 `systemControl.clearGrant` 清权。

## 三、桌面小组件开放与独立桌面层

1. **第三方 `island.widget/v1` 上桌面**：`src/desktop/ui/features/desktop-widgets/plugin/settings.tsx` 动态发现已加载且支持 `s`/`m`/`l` 尺寸的第三方插件小组件，在「设置 → 外观 → 桌面组件」提供开关。
2. **独立插件窗口桌面层**：`windows/v1`（`ctx.windows.create` / `update`）支持可选 `layer?: "normal" | "desktop"`（默认 `"normal"`），与 `alwaysOnTop: true` 互斥；`desktop` 层复用 `win32/desktop_layer.rs` 与 `macos/desktop_layer.rs` 附着在壁纸之上、普通窗口之下，且受 `plugin-windows/v1` 的 `hideAll` 护栏统一管辖。

## 四、本地伴生服务（Local Companion）推荐模式

当桌面小组件需要对接极小众系统 API（如硬件传感器驱动、串口外设、需 UAC 提权的系统服务）时，推荐采用**解耦架构**而非在插件包内塞原生二进制（市场红线禁止 `.exe`/`.dll`/`.node`）：

1. 独立分发并由用户自行运行本地伴生守护进程（监听 `127.0.0.1` 随机/配置端口并使用本机随机令牌鉴权）；
2. 浮屿插件仅承载桌面小组件 UI 与状态展示（可放在 `island.widget/v1` 或 `windows/v1` 的 `layer: "desktop"`），通过宿主访问本机环回接口；
3. 伴生进程的崩溃、内存与权限边界完全独立于浮屿主进程，不拖累悬浮岛稳定性。
