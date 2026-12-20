# 更新记录 · Changelog

## 0.1.3

- 修复在较旧版本浮屿上因打包了新版宿主导出而无法启动的问题，并按实际用到的接口与权限修正最低版本要求（>=0.3.17）。

- Fixed startup failures on older Fuyu versions caused by statically importing newer host service exports, and aligned engines.fuyu (>=0.3.17) with the interfaces and permissions actually required.

## 0.1.2

- 启用 15 分钟空闲卸载（`idleUnload: "15m"`）：闲置 15 分钟后自动休眠宿主部分，下次按分屏快捷键时按需唤醒。

- Enabled 15-minute idle unload (`idleUnload: "15m"`): unloads the host part after 15 minutes of inactivity and wakes on demand on the next snap shortcut.

## 0.1.1

- 不再和浮屿一起加载：第一次按快捷键或执行命令时才启动，平时不占插件宿主的内存。

- No longer loads with Fuyu: it starts the first time you press one of its shortcuts or run one of its commands, so it takes no plugin host memory until then.

## 0.1.0

- 第一版：快捷键把最前面的窗口摆到左右上下半屏、四个角、铺满或居中，搬到下一块或上一块屏。用实验接口 `windows.manage/v1`。

- First version: shortcuts snap the front window to halves, quarters, the whole screen or the center, and move it to the next or previous display. Uses the experimental `windows.manage/v1` interface.
