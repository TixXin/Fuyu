# 更新记录 · Changelog

## 1.3.7

- 修复：文件一时读不出或损坏时，你指定的 Everything 路径会在下次保存时丢掉；现在读不出就不写，坏了会留底，有备份就从备份恢复。

- Fixed: the Everything paths you set could be lost on the next save when the file couldn't be read or was damaged. An unreadable file is now left alone, and a damaged one is kept aside and restored from the backup if there is one.

## 1.3.6

- 固定在统一搜索里的文件，重启后都能打开：同名文件很多、文件名只有一个字时，以前会提示找不到。

- Files pinned in search open again after a restart even when many files share the name or the name is a single character.

## 1.3.5

- 「最近文件」不再漏掉新文件：以前每个文件夹只看前 40 项，下载文件夹东西一多，刚下载的文件就不出现。
- 改了搜索词后马上按回车，不会再打开上一次搜索的结果；新结果出来后回车才生效。
- 用输入法选字时按回车只确认文字，不会顺手打开文件。

- Recent files no longer miss new ones: only the first 40 items of each folder were looked at, so a fresh download did not show up in a full Downloads folder.
- Pressing Enter right after changing the search text no longer opens a result of the previous search; Enter works once the new results are in.
- Pressing Enter to confirm text in an input method no longer opens a file.

## 1.3.4

- 保存设置时改为经临时文件原子替换写入 `config.json`；写入失败时不再静默吞掉错误或改动当前配置，并将原因返回给设置页展示。

- Write `config.json` atomically via a temporary file and surface write failures to the settings UI without mutating active settings instead of silently swallowing errors.

## 1.3.3

- 改为按需激活并在闲置 15 分钟后休眠（`activation: ["extends:search/v1", "command:open"]`、`idleUnload: "15m"`），接入 `ctx.lifecycle.onSuspend` / `onResume` 在休眠前后保留上次查询与最近打开文件列表。
- 需要浮屿 0.3.18-beta.1 或更新的版本，更早的浮屿继续用上一版。

- Switched to on-demand activation with 15-minute idle unload (`activation: ["extends:search/v1", "command:open"]`, `idleUnload: "15m"`), and wired `ctx.lifecycle.onSuspend` / `onResume` to preserve the last query and recently opened files across hibernation.
- Needs Fuyu 0.3.18-beta.1 or later; older Fuyu stays on the previous version.

## 1.3.2

- 适配展开面板统一布局与无滚动条规范：页面撑满面板高度、固定顶栏并由主内容区自适应剩余空间，不再写死列表高度、不再出现双重滚动或原生滚动条。

- Adopted the unified island panel layout and no-scrollbar design spec: the page fills the panel height with a pinned header and a flexible scroll area, eliminating hardcoded list max-heights, double scrollbars, and visible native scrollbars.

## 1.3.1

- 界面语言改跟浮屿的 设置 → 通用 → 界面语言 走，不再跟系统语言；在设置里切换后，已打开的页面不用重启就跟着变。浮屿 0.3.14 以前的版本照旧按系统语言显示。

- The interface language now follows Fuyu's Settings → General → Interface language instead of the system language, and open pages switch as soon as you change it. Fuyu versions before 0.3.14 keep using the system language.

## 1.3.0

Windows 上可以一键安装 Everything，也可以自己填它的路径。

- 没装 Everything 或 `es.exe` 时，搜索页和设置页里有「一键安装」：用 winget 依次安装，一步步显示进度，装好后自动启动 Everything 并重新搜索。Everything 装进 Program Files 时会弹出一次管理员授权。装不上时写明原因并给出终端命令；电脑上没有 winget 时提示去官网下载。
- 设置里新增「Everything 路径」「es.exe 路径」，可以填 exe 文件或它所在的文件夹，装在别的盘或用便携版也能搜；留空照旧自动找，填错了设置页会提示。统一搜索里的文件也用这两项。
- winget 没能建好 `es.exe` 的链接时，也会到 winget 的安装目录里找它。

Everything can now be installed in one click on Windows, and you can point to it yourself.

- When Everything or `es.exe` is missing, the search page and the settings offer "Install for me": winget installs them one after the other, each step is shown, and Everything is started and the search run again when done. Installing Everything into Program Files asks once for administrator approval. If installing fails you see why and the terminal commands; on a PC without winget you are sent to the download page.
- New "Everything path" and "es.exe path" settings take the .exe file or its folder, so an install on another drive or the portable version works too; leave them blank to find them automatically, and a wrong path is flagged in the settings. Files in the unified search use them as well.
- `es.exe` is also found in winget's install folder when winget could not link it.

## 1.2.0

文件进了浮屿的统一搜索。

- 在统一搜索（默认 Ctrl+Alt+Space，Mac 上是 ⌃⌥⌘Space）里输入两个字以上，会一起列出最多 6 个文件和文件夹，回车打开；输入 `f 关键词` 只搜文件。
- 用的还是 Windows 上的 Everything、macOS 上的 Spotlight，输入停下 0.15 秒才去查，查得慢的结果会晚一点补进来。
- 需要带统一搜索的浮屿，旧版本里照常只有文件搜索页面。

Files are now in Fuyu's unified search.

- Type two or more characters in the unified search (Ctrl+Alt+Space by default, ⌃⌥⌘Space on the Mac) to see up to 6 matching files and folders, and press Enter to open one; type `f <words>` to search only files.
- It still uses Everything on Windows and Spotlight on macOS, waits until you pause for 0.15 s, and slow results join the list a moment later.
- Needs a Fuyu with unified search; older versions keep just the file search page.

## 1.1.0

- 未输入搜索词时默认展示桌面、下载与文档中最近修改的文件（支持直接回车打开或定位到文件夹），并提供 PDF / 文档 / 图片 / 笔记 / 表格一键快捷筛选胶囊。
- 新增设置页与页内快捷设置入口，支持配置结果数量上限（20 / 50 / 100）、macOS Spotlight 搜索范围、是否显示最近文件、是否保留上次搜索词以及打开后自动收起。
- 重新设计岛页 UI：按文件类型分色显示徽章、高亮匹配关键字、缩短主目录路径，并在底部提供快捷键提示栏。

- Shows recently modified files from Desktop, Downloads and Documents before typing (ready for Enter to open or reveal), plus one-click quick filter chips (PDF, Docs, Images, Notes, Sheets).
- Added a Settings section and a quick settings button next to the search box for max results (20 / 50 / 100), macOS Spotlight scope, recent files toggle, query memory, and auto-collapse.
- Redesigned the island UI with color-coded file-type badges, highlighted query matches, shortened `~` paths, and a keyboard shortcut footer.

## 1.0.0

第一版。

- 快捷键 `Ctrl+Alt+F` 展开岛到「文件搜索」页，输入即搜，回车打开文件，Ctrl+Enter（macOS 上 ⌘+Enter）或文件夹按钮打开所在文件夹。
- Windows 上通过 Everything 的命令行工具 `es.exe` 搜索；没装 Everything、没装 `es.exe`、Everything 没在运行时分别提示，给出 winget 命令、下载页和「启动 Everything」按钮。
- macOS 上用 Spotlight（`mdfind -name`）搜索用户目录。
- 再次打开时保留上次的搜索词。

First release.

- `Ctrl+Alt+F` expands the island on the "File search" page; results appear as you type, Enter opens a file, and Ctrl+Enter (⌘+Enter on macOS) or the folder button opens the folder that holds it.
- On Windows it searches through Everything's command-line tool `es.exe`; when Everything or `es.exe` is missing, or Everything is not running, it says which and offers the winget commands, the download page and a "Start Everything" button.
- On macOS it searches your home folder with Spotlight (`mdfind -name`).
- Reopening the page keeps your last search.
