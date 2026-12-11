# 窗口分屏 · Window snap

`@fuyu/window-snap` · 浮屿官方插件 · Windows / macOS · 实验

按快捷键把最前面的窗口摆到左右半屏、四个角、铺满屏幕，或搬到另一块屏幕。

## 怎么用

装好后先在「设置 → 插件 → 窗口分屏」的详情里打开两项授权：「读取窗口列表」和「移动和分屏窗口」，两项默认都关。Mac 上还要在「系统设置 → 隐私与安全性 → 辅助功能」里允许浮屿。

| 命令 | 默认快捷键 |
|---|---|
| 移到左半屏 / 右半屏 | Ctrl+Alt+← / → |
| 移到上半屏 / 下半屏 | Ctrl+Alt+↑ / ↓ |
| 移到左上角 / 右上角 / 左下角 / 右下角 | Ctrl+Alt+U / I / J / M |
| 铺满屏幕 | Ctrl+Alt+Enter |
| 移到屏幕中间 | Ctrl+Alt+C |
| 搬到下一块屏 / 上一块屏 | Ctrl+Alt+Shift+→ / ← |

快捷键可以在插件详情里改，命令也能在命令面板里运行。搬到另一块屏时，原来摆在半屏或角落的窗口在新屏幕上摆在同一个位置，别的窗口保持大小放到新屏幕中间。浮屿自己和系统的窗口不会被移动。

## 实验接口

这个插件用的是实验接口 `windows.manage/v1`，只在开发版或作为官方插件随浮屿一起时加载，市场暂不上架；两台机器都验过后转正。

## 数据

不联网，不存任何数据。每次按快捷键读一次窗口列表，再摆一个窗口；每次调用都记在插件详情的访问记录里。

---

# Window snap

`@fuyu/window-snap` · Official Fuyu plugin · Windows / macOS · experimental

Snap the front window to the left or right half, a corner, the whole screen, or another display with a shortcut.

## How to use

After installing it, open Settings → Plugins → Window snap and switch on both grants in its details: "Read the window list" and "Move and snap windows". Both are off by default. On a Mac, also allow Fuyu in System Settings → Privacy & Security → Accessibility.

| Command | Default shortcut |
|---|---|
| Snap to the left / right half | Ctrl+Alt+← / → |
| Snap to the top / bottom half | Ctrl+Alt+↑ / ↓ |
| Snap to the top-left / top-right / bottom-left / bottom-right quarter | Ctrl+Alt+U / I / J / M |
| Fill the screen | Ctrl+Alt+Enter |
| Center on the screen | Ctrl+Alt+C |
| Move to the next / previous display | Ctrl+Alt+Shift+→ / ← |

You can change the shortcuts in the plugin details or run the commands from the command palette. Moving to another display keeps a window snapped to a half or corner in the same place on the new display; other windows keep their size and land in the middle. Fuyu's own windows and system windows are never moved.

## Experimental interface

The plugin uses the experimental `windows.manage/v1` interface, so it only loads in development builds or as an official plugin shipped with Fuyu, and it is not in the market yet. It leaves experimental once both platforms are verified.

## Data

No network, nothing stored. Each shortcut reads the window list once and moves one window; every call shows up in the access log in the plugin details.
