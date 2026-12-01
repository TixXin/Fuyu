# 文件搜索 · File search

`@fuyu/file-search` · 浮屿官方插件 · Windows / macOS

按快捷键按文件名搜索电脑上的文件：Windows 用 Everything，macOS 用 Spotlight。

## 装好后在哪里

- **快捷键 `Ctrl+Alt+F`**：展开岛并切到「文件搜索」页，搜索框直接能打字。快捷键可以在「设置 → 插件」的插件详情里改。
- **岛的展开页**：多出「文件搜索」一页，也可以从页头的按钮进来。

## 怎么用

1. 按 `Ctrl+Alt+F` 打开「文件搜索」页：输入前会直接列出桌面、下载与文档中最近修改的文件，也可以点上方 **PDF / 文档 / 图片 / 笔记 / 表格** 快捷筛选胶囊直接检索。
2. 输入文件名的一部分，结果随输入出现（默认最多 50 个，可在设置调整）；用 ↑ ↓ 选择，Enter 打开文件，Ctrl+Enter（macOS 上 ⌘+Enter）或右边文件夹按钮打开所在文件夹并选中。
3. Esc 清空搜索。点搜索框右侧的设置按钮可直达本插件设置。

装了带统一搜索的浮屿时，在统一搜索（默认 Ctrl+Alt+Space，Mac 上是 ⌃⌥⌘Space）里输入两个字以上也会列出最多 6 个文件和文件夹，回车打开；输入 `f 关键词` 只搜文件。

## 设置

- **Spotlight 搜索范围**（仅 macOS）：用户目录（默认）/ 桌面与文档 / 全盘。
- **结果数量上限**：20 / 50（默认）/ 100。
- **输入前显示最近文件**：默认开，展示桌面、下载与文档中最近修改的文件。
- **重新打开时保留上次搜索词**：默认开。
- **打开文件后自动收起悬浮岛**：默认开。
- **Everything 路径**、**es.exe 路径**（仅 Windows）：默认留空，自动查找。装在别的盘或用便携版时，填 exe 文件或它所在的文件夹，填了就优先用；这个路径下找不到时设置页标黄提示，并先用自动找到的那个。下面会写明现在实际用的是哪个文件。统一搜索里的文件也用这两项。

## Windows：要装 Everything

Windows 上的搜索交给 [Everything](https://www.voidtools.com/)（voidtools 出品，免费），浮屿通过它的命令行工具 `es.exe` 来查，两样都要装。

- **一键安装**：没装时搜索页和设置页里有「一键安装」按钮，用 Windows 自带的 winget 依次安装 Everything 和 `es.exe`，一步步显示进度；装好后自动启动 Everything 并重新搜索。Everything 要装进 Program Files，会弹出一次系统的管理员授权，点「是」继续；`es.exe` 装在你自己的用户目录下，不用授权。装不上时写明原因（例如取消了授权、连不上网络、被策略禁止），并给出可以自己在终端里运行的命令。
- **没有 winget 时**：提示去 Everything 的下载页手动下载，先装 Everything，再下载 ES（命令行工具）把 `es.exe` 放进 Everything 的安装目录，或者在设置里填它的路径。
- 自己在终端里装：

```
winget install voidtools.Everything
winget install voidtools.Everything.Cli
```

- 自动查找的位置：Program Files 和 `%LOCALAPPDATA%\Programs` 下的 `Everything`、`Everything 1.5a`、`Everything 1.5` 目录；`es.exe` 在 Everything 同目录、winget 的 `Links` 和 `Packages` 目录、`PATH` 上找。
- 没装 Everything、没装 `es.exe`、Everything 没在运行时，搜索页里会分别说明，并给出「一键安装」「打开下载页」和「启动 Everything」按钮。
- Everything Lite 版不能给其他程序用，要装完整版。
- 搜索语法就是 Everything 的语法，例如 `报告 ext:pdf`、`*.psd`。

## macOS：用 Spotlight

macOS 上用系统自带的 Spotlight（`mdfind -name`）按文件名搜你的用户目录，不用另外安装。Spotlight 隐私设置里排除的文件夹、系统目录搜不到。

## 它会用到什么

- **运行程序**：Windows 上运行 `es.exe` 查询、用资源管理器打开文件或文件夹、按你的要求启动 Everything，点「一键安装」时运行 `winget install`；macOS 上运行 `mdfind` 查询、用 `open` 打开文件或在访达中显示。
- **网页**：只在你点「打开下载页」时用默认浏览器打开 Everything 的下载页（www.voidtools.com），插件自己不联网；点「一键安装」时由 winget 下载 Everything 和 `es.exe` 的安装包。
- 不保存搜索记录：上次的搜索词只留在内存里，浮屿重启就没了。

---

## English

`@fuyu/file-search` · Official Fuyu plugin · Windows / macOS

Press a shortcut and search every file on your computer by name: Everything on Windows, Spotlight on macOS.

### Where to find it

- **Shortcut `Ctrl+Alt+F`**: expands the island on the "File search" page with the search box ready for typing. Change it in the plugin's details under Settings → Plugins.
- **Island page**: a new "File search" page, also reachable from the header button.

### How to use it

1. Press `Ctrl+Alt+F` to open "File search": before typing, it shows recently modified files from Desktop, Downloads and Documents, plus one-click filter chips (**PDF / Docs / Images / Notes / Sheets**).
2. Type part of a file name; results appear as you type (up to 50 by default, configurable). Use ↑ ↓ to select, Enter to open, Ctrl+Enter (⌘+Enter on macOS) or the folder button to reveal in folder.
3. Esc clears the search. Click the settings icon beside the search box to open plugin settings.

With a Fuyu that has unified search, typing two or more characters there (Ctrl+Alt+Space by default, ⌃⌥⌘Space on the Mac) also lists up to 6 files and folders; press Enter to open one, or type `f <words>` to search only files.

### Settings

- **Spotlight scope** (macOS only): Home folder (default) / Desktop & Docs / Whole Mac.
- **Max results**: 20 / 50 (default) / 100.
- **Show recent files before typing**: on by default.
- **Remember the last search**: on by default.
- **Collapse the island after opening a file**: on by default.
- **Everything path** and **es.exe path** (Windows only): blank by default, so they are found automatically. If they live on another drive or you use the portable version, enter the .exe file or the folder that holds it, and it is used first; when nothing is found there, the setting turns yellow and the automatically found one is used meanwhile. Below each box you see which file is actually in use. Files in the unified search use the same two settings.

### Windows: needs Everything

On Windows the search is done by [Everything](https://www.voidtools.com/) (free, by voidtools). Fuyu talks to it through its command-line tool `es.exe`, so both are needed.

- **Install for me**: when they are missing, the search page and the settings show an "Install for me" button. It installs Everything and then `es.exe` with winget, which comes with Windows, showing each step; when done it starts Everything and searches again. Everything goes into Program Files, so Windows asks once for administrator approval (choose Yes); `es.exe` goes into your own user folder and needs no approval. If installing fails it says why (approval declined, no network, blocked by policy and so on) and shows the commands to run yourself.
- **Without winget**: it points you to Everything's download page. Install Everything, then download ES (the command-line tool) and put `es.exe` in Everything's folder, or enter its path in the settings.
- To install from a terminal yourself:

```
winget install voidtools.Everything
winget install voidtools.Everything.Cli
```

- Where it looks by itself: the `Everything`, `Everything 1.5a` and `Everything 1.5` folders under Program Files and `%LOCALAPPDATA%\Programs`; for `es.exe`, Everything's folder, winget's `Links` and `Packages` folders, and `PATH`.
- When Everything or `es.exe` is missing, or Everything is not running, the page says which and offers "Install for me", "Open download page" and "Start Everything".
- Everything Lite cannot be used by other apps; install the full version.
- The search uses Everything's syntax, such as `report ext:pdf` or `*.psd`.

### macOS: uses Spotlight

On macOS it uses the built-in Spotlight (`mdfind -name`) to search your home folder by file name; nothing to install. Folders excluded in Spotlight's privacy settings and system folders are not searched.

### What it uses

- **Runs programs**: on Windows, `es.exe` to search, File Explorer to open a file or folder, Everything when you ask to start it, and `winget install` when you click "Install for me"; on macOS, `mdfind` to search and `open` to open a file or show it in Finder.
- **Web page**: only when you click "Open download page" does it open Everything's download page (www.voidtools.com) in your browser. The plugin itself does not go online; when you click "Install for me", winget downloads the Everything and `es.exe` installers.
- No search history is stored: the last search stays in memory only and is gone when Fuyu restarts.
