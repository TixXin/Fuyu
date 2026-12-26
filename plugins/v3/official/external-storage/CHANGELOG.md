# 更新记录 · Changelog

## 1.0.6

- 盘上的文件夹链接指到别处时，不再能经过它删除、重命名或剪切那边的文件；删掉链接本身不动它指向的内容。
- 剪切到另一块盘时，只删掉已经复制好、核对过大小并写进磁盘的文件；复制期间新写进来或改过的留在原处，并告诉你还剩几项。Mac 上复制、剪切到别处的文件也保留原来的修改日期（Windows 上本来就保留）。
- 几秒内换了另一块盘时，之前留下的「确认删除」、剪切和复制不会作用到新盘；动手前会再核对一次是不是同一块盘。

- A folder link on the drive that points elsewhere can no longer be used to delete, rename or cut the files there. Deleting the link itself leaves what it points at alone.
- Cutting to another drive now removes only files that were copied, checked for size and written to disk. Anything added or changed during the copy stays where it was, and you are told how many items are left. On macOS, files copied or cut to another place now keep their modification date too (on Windows they already did).
- When another drive takes the place of the last one within seconds, a pending delete confirmation, cut or copy no longer applies to it: the drive is checked again right before anything is changed.

## 1.0.5

- 修复 Windows 上一直显示「未检测到外部存储」；盘名是中文时也能正常显示。
- 读取盘符超时或失败时保留原来的列表并自动重试，不再清空或误报新插入。
- 名字里带 & 等符号的文件可以正常打开。
- 复制、移动、删除大文件和弹出磁盘时浮屿不再卡住；复制到一半失败会清掉残留的半个文件。
- 一次插入带多个分区的磁盘时逐个询问，按钮只作用于当前显示的那一个。
- 扫描途中又插拔磁盘会再扫一次，不再漏掉。
- 打不开的文件夹会说明原因并回到磁盘根目录，不再显示成空文件夹。
- 重命名时可以只改大小写；macOS 上盘名带 & 时正常显示；没插卡的读卡器不再列出来。

- Fixed Windows always showing "No external storage detected", and garbled drive names with non-English characters.
- When listing drives fails or times out, the previous list stays and is retried instead of being emptied or prompting again.
- Files with characters like & in the name open correctly.
- Copying, moving or deleting large files and ejecting no longer freeze Fuyu, and a copy that fails halfway removes the partial file.
- A disk with several partitions asks about them one at a time, and the buttons act on the one being shown.
- Plugging or unplugging during a scan triggers another scan instead of being missed.
- A folder that cannot be opened now says so and returns to the drive root instead of looking empty.
- Renaming can change only letter case; drive names with & show correctly on macOS; card readers without a card are no longer listed.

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
