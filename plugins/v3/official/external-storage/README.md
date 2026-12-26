# 外部存储 · External storage

`@fuyu/external-storage` · 浮屿官方插件 · Windows / macOS

插入 U 盘或移动硬盘时上岛提醒，直接在岛内浏览、管理、拖出文件并安全弹出。

## 装好后在哪里

- **岛上提醒**：插入新的 U 盘或移动硬盘时，在岛上弹出询问卡片「是否读取其中的文件？」，提供「是 / 否 / 稍候提醒」三个按钮。
- **岛的展开页**：多出「外部存储」一页，可切换多个外接盘、查看可用空间、浏览子目录与面包屑、返回上级、重命名、复制/剪切/粘贴、删除、打开或定位到系统文件夹、直接拖出到资源管理器/访达/微信，以及一键安全弹出。
- **收起条**：默认不显示；在设置里打开后，仅在有外接存储连接时显示当前盘名或数量，点一下展开外部存储页。
- **设置 → 插件 → 外部存储**：配置插拔询问、稍候提醒间隔、排序方式、隐藏文件显示、删除确认与收起条展示。

## 怎么用

1. 插入 U 盘或移动硬盘后，岛上会自动询问「是否读取其中的文件？」：
   - 点「是」：立即展开外部存储页浏览该设备。
   - 点「否」：在该设备拔出前不再重复打扰；下次重新插入时照常询问。
   - 点「稍候提醒」：按设置里选的分钟数（默认 5 分钟）后再次询问。
2. 在外部存储页中：
   - 点文件夹进入子目录，点返回箭头或顶部面包屑回到上级。
   - 按住条目左侧拖动手柄拖动，即可通过原生系统拖拽将文件直接拖出到资源管理器、访达或微信；也可以点「加入文件中转」放进浮屿文件中转站。
   - 每行支持打开、在文件夹中显示、内联重命名、复制/剪切（顶栏出现「粘贴到此处」）、删除（默认二次确认）。
   - 点右上角「安全弹出」卸载当前外接盘；若仍有文件被占用会给出明确提示。

插件带一个命令「打开外部存储」，可在「设置 → 插件」的插件详情里设快捷键。

## 设置

改了马上生效，不用保存。

**插拔提醒**

- **插入外部存储时在岛上询问**：默认开。启动时本就插着的设备静默识别，不弹窗打扰。
- **稍候提醒间隔**：3 / 5（默认）/ 10 / 15 分钟。

**浏览与文件操作**

- **排序方式**：名称（默认）/ 修改时间 / 大小；文件夹始终排在文件前面。
- **显示隐藏文件与系统目录**：默认关（隐藏点文件、`System Volume Information`、`$RECYCLE.BIN`、`.Trashes` 等系统项）。
- **删除前先二次确认**：默认开。

**收起条**

- **有外部存储连接时在收起条显示**：新装默认关。

## 开销、平台差异与用到的系统程序

- **完全离线**：不访问网络，无任何外部联网域名。
- **Windows**：用 PowerShell（`Get-Disk` / `Win32_LogicalDisk`）识别可移动磁盘与 USB 外接硬盘，通过隐藏消息窗口监听 `WM_DEVICECHANGE` 实现实时插拔感知（监听正常时不重复轮询，异常退出时才切回 5 秒轮询兜底；关闭「插入询问」且无窗口连接 15 秒后自动退掉监听进程），通过 `Shell.Application` 安全弹出并校验盘符移除，用 `explorer.exe` 在文件夹中显示或打开文件。
- **macOS**：监听 `/Volumes` 挂载变化（辅以纯目录项名比对兜底，无变化时不调用 `diskutil`），仅在变化或打开页面时结合 `diskutil info -plist` 识别外置卷，通过 `diskutil eject` 安全弹出，用 `open` / `open -R` 打开或在访达中显示。
- **文件拖出**：复用浮屿 `file-shelf/v1` 的原生拖出能力（Windows OLE 拖拽 / macOS 原生文件拖拽）；若文件中转被关闭，仍可通过「在文件夹中显示」操作。
- **安全边界**：所有浏览、重命名、复制、剪切与删除均严格限制在当前已挂载的外部存储根目录内，拒绝路径穿越与修改根目录本身。按真实位置判断：盘上的文件夹链接指到盘外时，不能经过它重命名、剪切、粘贴或删除；删掉链接本身不动它指向的内容。
- **Finder 标签**：剪切到别的盘不保留 Finder 标签。

---

## English

`@fuyu/external-storage` · Official Fuyu plugin · Windows / macOS

Spot USB drives and external disks on the island to browse, manage, drag out files, and safely eject.

### Where it shows up

- **Island insert prompt**: plugging in a USB drive or external disk pops up a prompt asking "Browse files on this drive?" with **Yes**, **No**, and **Remind later**.
- **Island page**: an "External storage" page with drive switcher, free/total space, directory browsing, breadcrumbs, up navigation, rename, copy/cut/paste, delete, open/reveal in folder, direct drag-out to Explorer, Finder or WeChat, and safe eject.
- **Collapsed bar**: off by default; when enabled, shows connected drives only while at least one is mounted, and clicking opens the page.
- **Settings → Plugins → External storage**: prompt behavior, snooze interval, sorting, hidden files, delete confirmation, and collapsed bar toggle.

### How to use it

1. Plug in a USB drive or external disk and answer the prompt:
   - **Yes**: opens the External storage page right on that drive.
   - **No**: stays quiet for that drive until it is unplugged and plugged back in.
   - **Remind later**: prompts again after the configured delay (5 minutes by default).
2. On the External storage page:
   - Click a folder to enter it, or use the Up arrow and breadcrumbs to go back.
   - Drag the grip handle on the left of any row to drag files directly out to Explorer, Finder, or WeChat via native OS drag-and-drop, or click "Send to File shelf".
   - Use row actions to open, reveal in folder, rename inline, copy/cut and paste, or delete (with inline confirmation by default).
   - Click **Safe eject** in the top bar to unmount the active drive; busy drives report a clear message.

The plugin provides an "Open External storage" command that you can bind to a shortcut in Settings → Plugins.

### Settings

Changes apply immediately without a Save button.

**Insert prompt**

- **Prompt on the island when a drive is inserted**: on by default. Drives already attached at startup are listed quietly without prompting.
- **Remind later delay**: 3 / 5 (default) / 10 / 15 min.

**Browsing & file actions**

- **Sort by**: Name (default) / Modified / Size; folders are always listed first.
- **Show hidden files and system folders**: off by default.
- **Ask for confirmation before deleting**: on by default.

**Collapsed bar**

- **Show on the collapsed bar when drives are connected**: off on new installs.

### Overhead, platform differences & system tools

- **Fully offline**: no network hosts declared or contacted.
- **Windows**: detects removable and USB external disks via PowerShell (`Get-Disk` / `Win32_LogicalDisk`), listens to `WM_DEVICECHANGE` in a hidden message window (only falling back to 5-second polling if the watcher exits, and exiting the watcher 15 seconds after no windows are connected when insert prompts are off), ejects via `Shell.Application` and verifies unmount, and opens/reveals via `explorer.exe`.
- **macOS**: watches `/Volumes` (with lightweight directory-name comparison so `diskutil` is never called while idle), inspects mounts via `diskutil info -plist`, ejects via `diskutil eject`, and opens/reveals via `open` / `open -R`.
- **Drag-out**: uses Fuyu's native `file-shelf/v1` drag service (Windows OLE / macOS native drag). If File shelf is disabled, Show in folder remains available.
- **Safety**: every file operation is strictly confined inside currently mounted external drive roots, judged by where files really are: nothing is renamed, cut, pasted or deleted through a folder link that leads off the drive, and deleting the link itself leaves what it points at alone.
- **Finder tags**: cutting to another drive does not keep Finder tags.

---

## 给开发者 · For developers

- 服务：`commands`、`messages/v1`（必需），`island`、`settings`、`file-shelf/v1`（可选）
- 插槽：`island.page/v1`、`island.collapsed/v1`、`settings.section/v1`
- 命令：`open`
- 界面组件：`fuyu-plugin/ui`（`ui/v1`），需要浮屿 0.3.16-beta.2 或更新
- 联网清单：无
- 系统程序：Windows `powershell.exe`、`explorer.exe`；macOS `diskutil`、`open`
