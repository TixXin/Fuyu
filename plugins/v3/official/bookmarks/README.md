# 书签搜索 · Bookmark search

`@fuyu/bookmarks` · 浮屿官方插件 · Windows / macOS

在统一搜索里搜浏览器书签。这是命令声明式视图（列表、详情、动作面板）的官方示例。

## 怎么用

在统一搜索里输入「书签」或 `bookmark`，回车打开「搜索书签」：

- 输入几个字按标题、网址、文件夹过滤，按浏览器分组；
- 回车用系统浏览器打开选中的书签；
- `Ctrl/⌘+K` 打开动作面板：复制链接（`Ctrl/⌘+C`）、复制为 Markdown 链接（`Ctrl/⌘+Shift+C`）、查看详情（`Ctrl/⌘+D`）；
- 详情页列出浏览器、用户、文件夹和添加日期，`Esc` 返回列表。

统一搜索里别的结果都没有时，「搜索书签」出现在列表底部，回车直接拿输入的字搜书签。

支持 Chrome、Edge、Brave，读每个浏览器下的全部用户（`Default`、`Profile 1`…）。需要浮屿 0.3.17-beta.6 或更新版本；旧版里运行这条命令只会提示升级。

## 数据

不联网，不存任何数据。每次打开或搜索时只读浏览器自己的 `Bookmarks` 文件（文件没变就用上次读到的），不改它。

---

# Bookmark search

`@fuyu/bookmarks` · Official Fuyu plugin · Windows / macOS

Search your browser bookmarks from the quick panel. It is the official example of declarative command views (list, detail and the action panel).

## How to use

Type "bookmark" in the quick panel and press Enter on "Search bookmarks":

- type to filter by title, link or folder; results are grouped by browser;
- Enter opens the selected bookmark in your browser;
- `Ctrl/⌘+K` opens the action panel: copy the link (`Ctrl/⌘+C`), copy it as a Markdown link (`Ctrl/⌘+Shift+C`) or show details (`Ctrl/⌘+D`);
- the details list the browser, profile, folder and the date it was added; `Esc` goes back.

When nothing else matches in the quick panel, "Search bookmarks" shows at the bottom of the list and searches what you typed.

Chrome, Edge and Brave are supported, with every profile (`Default`, `Profile 1`, …). Needs Fuyu 0.3.17-beta.6 or later; on older versions the command only says to update.

## Data

No network, nothing stored. Each time you open it or type, it reads the browsers' own `Bookmarks` files (reusing what it read if a file has not changed) and never changes them.
