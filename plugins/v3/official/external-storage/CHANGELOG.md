# 更新记录 · Changelog

## 1.0.4

- 修复在较旧版本浮屿上因打包了新版宿主导出而无法启动的问题。

- Fixed startup failures on older Fuyu versions caused by statically importing newer host service exports.

## 1.0.3

- 保存设置时改为经临时文件原子替换写入 `config.json`；写入失败时不再静默吞掉错误或污染当前配置，并在设置页显示具体原因。

- Write `config.json` atomically via a temporary file and surface write failures in the settings UI without mutating active config instead of silently swallowing errors.

## 1.0.2

- 消除重复后台扫描：Windows 的 `WM_DEVICECHANGE` 监听正常运行时不再每 5 秒额外启动一次 PowerShell 全盘扫描（仅在监听异常退出时切回轮询兜底）；macOS 改用轻量的 `/Volumes` 目录项比对，盘符未变时不再每 5 秒调用 `diskutil`。关闭「插入询问」且无窗口连接时，15 秒后自动停止盘符监听并退掉 Windows 监听进程。

- Eliminated redundant background polling: on Windows, no longer spawns an extra PowerShell scan every 5 seconds while the `WM_DEVICECHANGE` watcher is healthy (falling back to polling only if the watcher exits); on macOS, compares `/Volumes` directory names first so `diskutil` is not invoked every 5 seconds while idle. When "Prompt on insert" is off and no windows are connected, stops the watcher (and exits the Windows watcher process) after a 15-second grace period.

## 1.0.1

- 适配展开面板统一布局与无滚动条规范：页面撑满面板高度、固定顶栏并由主内容区自适应剩余空间，不再写死列表高度、不再出现双重滚动或原生滚动条。

- Adopted the unified island panel layout and no-scrollbar design spec: the page fills the panel height with a pinned header and a flexible scroll area, eliminating hardcoded list max-heights, double scrollbars, and visible native scrollbars.

## 1.0.0

- 首个版本：支持插入 U 盘或移动硬盘时上岛弹出「是 / 否 / 稍候提醒」询问卡片（选「否」在拔出前不再打扰），在岛内浏览子目录、返回上级、重命名、复制/剪切/粘贴、删除（支持二次确认）、打开或在文件夹中显示、原生拖出到资源管理器/访达/微信、加入文件中转以及安全弹出；兼顾 Windows（`WM_DEVICECHANGE` + `Shell.Application`）与 macOS（`/Volumes` + `diskutil`）。

- Initial release: prompts on the island ("Yes / No / Remind later") when a USB drive or external disk is inserted (staying quiet until unplugged when "No" is chosen), browses subdirectories with breadcrumbs and up navigation, supports rename, copy/cut/paste, delete (with confirmation), open/reveal in folder, native drag-out to Explorer/Finder/WeChat, Send to File shelf, and safe eject on both Windows (`WM_DEVICECHANGE` + `Shell.Application`) and macOS (`/Volumes` + `diskutil`).
