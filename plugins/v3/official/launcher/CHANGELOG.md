# 更新记录 · Changelog

## 1.2.7

- 修复：文件一时读不出或损坏时，你隐藏的应用和附加文件夹会在下次保存时丢掉；现在读不出就不写，坏了会留底，有备份就从备份恢复。

- Fixed: your hidden apps and extra folders could be lost on the next save when the file couldn't be read or was damaged. An unreadable file is now left alone, and a damaged one is kept aside and restored from the backup if there is one.

## 1.2.6

- 名字里带 uninstall、help 等字样的正常应用（如 Geek Uninstaller、HelpNDoc）不再被当成卸载程序或帮助文件藏起来。
- 两个附加文件夹里的同名应用都会列出来，不再只留一个。
- 附加文件夹可以直接粘贴带引号的路径，也认正斜杠写法（C:/Tools）。
- 附加文件夹里应用很多时，开始菜单里的应用不会再被挤掉。
- 用输入法选字时按回车只确认文字，不会顺手启动应用。

- Ordinary apps with words like uninstall or help in their name (Geek Uninstaller, HelpNDoc) are no longer hidden as uninstallers or help files.
- Apps with the same name in two extra folders are both listed instead of only one.
- Extra folders accept a pasted path with quotes, and forward slashes (C:/Tools).
- A large extra folder no longer pushes Start menu apps out of the list.
- Pressing Enter to confirm text in an input method no longer starts an app.

## 1.2.5

- 修复应用启动台搜索框在撑满面板高度时被 `flex: 1` 垂直拉高的问题，改为固定单行高度并由应用列表占满剩余空间，同时锁定标题与列表项不随容器伸缩变形。

- Fixed the launcher search input stretching vertically inside the full-height island panel by switching it to `flex: none` so the search bar stays single-line while the app list fills the remaining space, and locked headings and list items against unwanted flex stretching.

## 1.2.4

- 保存设置与启动台状态时改为经临时文件原子替换写入 `launcher.json`；保存设置或清理记录失败时不再静默吞掉错误或改动当前配置，并将原因返回给界面展示。

- Write `launcher.json` atomically via a temporary file and surface settings/clear-history write failures to the UI without mutating active settings instead of silently swallowing errors.

## 1.2.3

- 改为按需激活并在闲置 15 分钟后休眠（`activation: ["extends:search/v1", "command:open", "command:rescan"]`、`idleUnload: "15m"`）：闲置后释放已扫描的应用列表内存，下次搜索或打开启动台时自动唤醒。
- 需要浮屿 0.3.18-beta.1 或更新的版本，更早的浮屿继续用上一版。

- Switched to on-demand activation with 15-minute idle unload (`activation: ["extends:search/v1", "command:open", "command:rescan"]`, `idleUnload: "15m"`): frees the scanned app index after 15 minutes idle and wakes automatically on search or launcher open.
- Needs Fuyu 0.3.18-beta.1 or later; older Fuyu stays on the previous version.

## 1.2.2

- 适配展开面板统一布局与无滚动条规范：页面撑满面板高度、固定顶栏并由主内容区自适应剩余空间，不再写死列表高度、不再出现双重滚动或原生滚动条。

- Adopted the unified island panel layout and no-scrollbar design spec: the page fills the panel height with a pinned header and a flexible scroll area, eliminating hardcoded list max-heights, double scrollbars, and visible native scrollbars.

## 1.2.1

- 界面语言改跟浮屿的 设置 → 通用 → 界面语言 走，不再跟系统语言；在设置里切换后，已打开的页面不用重启就跟着变。浮屿 0.3.14 以前的版本照旧按系统语言显示。

- The interface language now follows Fuyu's Settings → General → Interface language instead of the system language, and open pages switch as soon as you change it. Fuyu versions before 0.3.14 keep using the system language.

## 1.2.0

应用进了浮屿的统一搜索。

- 按统一搜索的快捷键（默认 Ctrl+Alt+Space，Mac 上是 ⌃⌥⌘Space）打开岛上的搜索框，直接输入应用名、拼音或首字母缩写就能找到应用，回车打开；打开次数和启动台页面共用，越常用越靠前。
- 排除的应用不会出现在统一搜索里；重新扫描、改额外文件夹后统一搜索里的应用列表跟着更新。
- 需要带统一搜索的浮屿，旧版本里照常只有启动台页面。

Apps are now in Fuyu's unified search.

- Press the unified search shortcut (Ctrl+Alt+Space by default, ⌃⌥⌘Space on the Mac) to open the search box on the island, type an app's name, pinyin or initials, and press Enter to open it; launches count the same as from the launcher page, so frequent apps move up.
- Excluded apps stay out of the unified search; rescanning or changing extra folders updates the list there too.
- Needs a Fuyu with unified search; older versions keep just the launcher page.

## 1.1.0

设置补完整，岛上的页面只留搜索框和结果。

- 搜索框为空时默认只显示最近使用的 8 个应用，不再把全部应用列出来；设置里可以改成显示全部，或者改显示几个。
- 岛上的页面去掉了文件夹名、「最近 · N 次」徽标、底部的按键提示和「重新扫描」按钮。文件夹和打开次数可以在设置里打开；名字相同的两个应用照样会显示文件夹，好分清。
- 新设置：排除的应用、额外扫描的文件夹（Windows 上还能找到里面的 .exe）、自动重新扫描的间隔（5 分钟）、是否记住打开过的应用、最多记住几个（200 个），「重新扫描」挪到了设置里。
- 新设置「打开应用后收起岛」（开）；新命令「打开应用启动台」，可以在插件详情里设快捷键。这两项需要较新的浮屿，旧版本里不出现。
- 命令「重新扫描应用」接上了，在插件详情里能运行、能设快捷键。
- 名字相同、位置不同的两个应用不再被合成一个。
- 名字统一为「应用启动台 / App launcher」，岛的页头按钮有了中英文标题；补了截图和新的说明。
- 原来的最近启动记录照旧保留；新设置取默认值。
- 图标换成和浮屿设置一致的风格：浅底色加同色线条。
- 市场页的截图换成了新的，更清楚。
- 补了搜索关键词，在市场里搜「启动器」「打开应用」也能找到。

Fuller settings; the island page keeps just the search box and the results.

- With an empty search the page now shows only your 8 most recent apps instead of every app; in the settings you can show all apps instead, or change how many recent ones appear.
- The island page drops the folder name, the "Recent · Nx" badge, the key hints at the bottom and the "Rescan" button. Folders and launch counts can be turned on in the settings; two apps with the same name always show their folders so you can tell them apart.
- New settings: excluded apps, extra folders to scan (on Windows they can also hold .exe files), how often to rescan (every 5 minutes), whether to remember the apps you open, and how many to remember (200). "Rescan" moved into the settings.
- New setting "Collapse the island after opening an app" (on) and a new "Open App launcher" command you can give a shortcut in the plugin's details. Both need a newer Fuyu and are hidden on older versions.
- The "Rescan apps" command now works: run it or give it a shortcut in the plugin's details.
- Two apps with the same name in different places are no longer merged into one.
- The name is now "应用启动台 / App launcher" everywhere, the island header button has a title in Chinese and English, and there are screenshots and a new description.
- Your recent history carries over; new settings start at their defaults.
- New icon in the same style as Fuyu's settings: a tinted tile with a line glyph in the same color.
- New, sharper screenshot on the market page.
- Search keywords added, so "launchpad" or "open app" find it in the market.

## 1.0.0

首个版本。First release.
