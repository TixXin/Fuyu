# 更新记录 · Changelog

## 0.1.1

- 不再和浮屿一起加载：第一次执行「搜索书签」时才启动，平时不占插件宿主的内存。

- No longer loads with Fuyu: it starts the first time you run the bookmark search, so it takes no plugin host memory until then.

## 0.1.0

- 第一版：在统一搜索里搜 Chrome、Edge 和 Brave 的书签（每个浏览器的每个用户都读），回车用浏览器打开，`Ctrl/⌘+K` 复制链接、复制为 Markdown 或看详情；别的结果都没有时，它出现在列表底部，拿你输入的字直接搜。

- First version: search Chrome, Edge and Brave bookmarks (every profile of each browser) from the quick panel. Enter opens one in the browser; `Ctrl/⌘+K` copies the link, copies it as Markdown or shows details. When nothing else matches, it shows at the bottom of the list and searches what you typed.
