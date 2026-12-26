---
status: active
last_reviewed: 2026-12-23
---

# 行为清单：窗口分屏

- 范围：官方插件 `plugins/v3/official/window-snap/`（版本 0.1.3，实验，不上市场）和它调用的主程序窗口管理（`windows.manage/v1`）里摆窗口的部分。
- 依据是 `cacf1d2f0` 的代码，只写现状。没跑过任何东西，没在多屏机器上试过；「推出来的」是照代码读出的结果，「没核实」是代码和提交里看不出来的。
- 路径缩写：`S/` = `plugins/v3/official/window-snap/src/`，`T/` = `src/desktop/tauri/src/`，`K/` = `src/desktop/tauri/crates/fuyu-kernel/src/plugin_kernel/`。
- 编号：G 是现状规则，M 是修过、必须保住的规则。
- 新版的分法见 [features/capture-ai.md](../features/capture-ai.md)「window-snap：窗口分屏」，不重复。

## 1. 命令和快捷键

插件只有命令和提示，没有页面、设置项、组件，不存数据不联网。按第一次快捷键才启动，闲置 15 分钟卸载。

| 编号 | 命令 | 默认快捷键（Mac 上 Alt 是 Option） |
|---|---|---|
| G1 | 左半 / 右半 / 上半 / 下半 | `Ctrl+Alt+←/→/↑/↓` |
| G2 | 左上 / 右上 / 左下 / 右下角 | `Ctrl+Alt+U / I / J / M` |
| G3 | 铺满屏幕 | `Ctrl+Alt+Enter` |
| G4 | 移到屏幕中间（保持大小） | `Ctrl+Alt+C` |
| G5 | 搬到下一块 / 上一块屏 | `Ctrl+Alt+Shift+→ / ←` |

代码：`S/model.ts:3-34`、`S/host.ts:58-60`。快捷键能在插件详情里改。

## 2. 授权

| 编号 | 规则 | 代码 |
|---|---|---|
| G6 | 要两项授权「读取窗口列表」「移动和分屏窗口」，默认都关；摆窗口两项都要 | `K/windows_manage.rs`、更新记录和插件说明 |
| G7 | 没授权：提示去哪里打开 | `S/host.ts:41`、`S/text.ts:31` |
| G8 | Mac 还要系统「辅助功能」权限，没有时提示 | `T/plugin_kernel/windows_manage.rs`、`T/macos/managed_windows.rs` |
| G9 | 手动装的、未受信任的插件不许管窗口 | `K/windows_manage.rs` |
| G10 | 限频：每个插件 10 秒内读 30 次、改 20 次，超了这次不做、不提示 | `K/windows_manage.rs`、`S/host.ts:15,43` |
| G11 | 每次调用记进访问记录（时间、动作、目标程序名、结果） | 同上 |

## 3. 摆哪个窗口

| 编号 | 规则 | 代码 |
|---|---|---|
| G12 | 只摆最前面（有焦点、没最小化）的那一个；没有就提示「最前面没有能摆的窗口：浮屿自己和系统的窗口不会被移动。」 | `S/model.ts:84-90`、`S/host.ts:50` |
| G13 | 浮屿自己的窗口和系统进程（任务栏、开始菜单、搜索、锁屏、授权弹窗、Dock、控制中心等，按程序名）一律不给 | `K/windows_manage_layout.rs` 的 `PROTECTED_APPS`、`is_protected` |
| G14 | Windows 上还排除：不可见、有属主、被隐藏（如别的虚拟桌面）、桌面和任务栏窗口类、没标题、工具窗口和不可激活的、边长小于 8 像素 | `T/win32/managed_windows.rs` 的 `describe` |
| G15 | Mac 上只认普通层级的屏幕窗口；焦点算前台应用最靠前的那个 | `T/macos/managed_windows.rs` 的 `on_screen` |

## 4. 尺寸怎么算

| 编号 | 规则 | 代码 |
|---|---|---|
| G16 | 按目标屏幕的工作区（去掉任务栏、菜单栏和 Dock）算 | `T/plugin_kernel/windows_manage.rs` 的 `host_snap` |
| G17 | 半宽、半高向下取整，右半和下半拿剩下的，中间不留缝 | `K/windows_manage_layout.rs` 的 `snap_rect`、`S/model.ts:42-74` |
| G18 | 居中：保持当前大小，超过工作区就缩到工作区 | 同上 |
| G19 | 「铺满」是把窗口设成工作区大小，不是系统的最大化 | 同上 |

## 5. 多屏和缩放

| 编号 | 规则 | 代码 |
|---|---|---|
| G20 | 内部统一用「逻辑像素」。Windows 每块屏的换算比例是它的缩放（DPI ÷ 96）；Mac 系统坐标本来就是逻辑值，比例当 1 | `T/win32/managed_windows.rs` 的 `describe_monitor`、`T/macos/managed_windows.rs` 的 `displays` |
| G21 | 屏幕的逻辑原点：坐标为正的部分按主屏比例换，为负的按自己比例换，让不同缩放的屏在逻辑坐标里不重叠 | `K/windows_manage_layout.rs` 的 `arrange` |
| G22 | 屏内换算：逻辑 = 原点 +（物理 − 屏左上角）÷ 比例；回去反过来；都取整 | 同上 `to_logical`、`to_native` |
| G23 | 窗口属于和它重叠面积最大的屏；一块都没重叠就取中心最近的 | 同上 `display_of` |
| G24 | 「下一块 / 上一块」按逻辑坐标从左到右（同一竖线从上到下）排，首尾相接 | 同上 `ordered_displays`、`pick_display` |
| G25 | 搬屏时：原来最大化或铺满的在新屏铺满；原来正好在某个半屏、角落（误差 2 像素内）的在新屏放同一位置；其余保持逻辑大小放中间 | `S/model.ts:36,76-96` |
| G26 | 只有一块屏时提示「只连着一块屏幕，没有别的屏可以搬。」 | `S/model.ts:92` |
| G27 | 窗口「看起来铺满工作区」也算最大化 | `K/windows_manage_layout.rs` 的 `managed_window` |

## 6. 实际移动

| 编号 | 规则 | 代码 |
|---|---|---|
| G28 | 摆完读一次，没落到目标上（跨缩放常见）就再摆一次 | `T/plugin_kernel/windows_manage.rs` 的 `apply_frame` |
| G29 | Windows：最小化、最大化的先还原；把看不见的边框算进去，让看得见的边贴齐；不抢焦点、不改层级 | `T/win32/managed_windows.rs` 的 `set_frame` |
| G30 | Mac：原生全屏的窗口拒绝移动；最小化的先还原；位置、大小、位置各设一次 | `T/macos/managed_windows.rs` 的 `set_frame` |
| G31 | Mac 读屏幕信息要在主线程，最多等 2 秒 | `T/plugin_kernel/windows_manage.rs` 的 `read_displays` |

## 7. 提示和语言

| 编号 | 情形 | 中文 |
|---|---|---|
| G32 | 窗口受保护、已关闭、限频 | 不提示 |
| G33 | 其他失败 | 「这个窗口没能摆好：」+ 主程序给的原因（英文） |

提示停 4 秒，没有声音（`S/host.ts:14,32-37`）。中英文一一对应（`S/text.ts:12-60`）。

## 8. 修过、必须保住的规则

| 编号 | 规则 | 提交 |
|---|---|---|
| M1 | 第一次按快捷键才启动，闲置卸载后再按要能叫醒 | `e59f546eb`、更新记录 0.1.1 |
| M2 | 旧版浮屿上不能因为缺新接口启动失败 | `084b69a36` |

这个插件提交少，没有专门的摆放 bug 修复。

## 9. 能直接搬的现有测试

| 文件 | 内容 |
|---|---|
| `K/windows_manage_layout_tests.rs` | 分半不留缝、不同缩放逻辑矩形不重叠、物理和逻辑来回换算、左右循环、搬到缩放屏落在工作区、点归属、受保护窗口 |
| `tests/unit/plugin/e119-window-snap.test.mjs` | 插件算的矩形和主程序一致、搬屏时保持布局否则居中、只摆有焦点的可见窗口、声明全部命令且不上市场 |

Rust 这组是纯计算，新版可原样带走。看过测试名，没逐条读，也没跑。

## 10. 看着像旧版的 bug

读代码推出来的，没跑过复现；没改代码。

| 现象 | 依据 |
|---|---|
| 中文界面下失败原因是主程序的英文句子 | `S/host.ts:44`、`S/text.ts:33` |
| 尺寸换算规则在插件和主程序各写了一份，靠测试保持一致 | `S/model.ts:42-74`、`K/windows_manage_layout.rs` |
| 坐标为负的屏（主屏左边或上面）按自己比例换原点，混合缩放加上下错位时，逻辑排列可能和实际摆放不一样，「下一块」的顺序会跟着变 | `K/windows_manage_layout.rs` 的 `arrange` |

## 11. 没核实

- 从命令面板（在浮屿里）运行命令时，最前面是浮屿自己，会不会一直报「没有能摆的窗口」。
- `Ctrl+Alt+方向键` 和显卡驱动的旋转屏幕快捷键冲突时的表现。
- 管理员权限运行的程序、游戏、固定大小的窗口摆不摆得动。
- Windows 上 125%、150% 缩放下半屏有没有一像素的缝或重叠。
- Mac 上台前调度、多个空间、分屏全屏下的表现。
