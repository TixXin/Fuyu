# 更新记录 · Changelog

## 0.1.4

- 修复只要有一条书签的网址写坏了，或几条网址特别长，整个列表就打不开的问题：写坏的跳过，放不下的那几条不列出，其余照常显示。

- Fixed the whole list failing to open when one bookmark had a malformed address or a few addresses were extremely long: malformed ones are skipped, ones that do not fit are left out, and the rest show as usual.

## 0.1.3

- 修复在较旧版本浮屿上因打包了新版宿主导出而无法启动的问题，并按实际用到的接口与权限修正最低版本要求（>=0.3.17）。

- Fixed startup failures on older Fuyu versions caused by statically importing newer host service exports, and aligned engines.fuyu (>=0.3.17) with the interfaces and permissions actually required.

## 0.1.2

- 启用 15 分钟空闲卸载（`idleUnload: "15m"`）：关闭书签搜索视图且闲置 15 分钟后自动释放解析后的书签缓存，视图打开期间保持运行，下次搜索自动唤醒。

- Enabled 15-minute idle unload (`idleUnload: "15m"`): releases the parsed bookmark cache after 15 minutes of inactivity once the search view is closed, stays loaded while the view is open, and wakes automatically on the next search.

## 0.1.1

- 不再和浮屿一起加载：第一次执行「搜索书签」时才启动，平时不占插件宿主的内存。

- No longer loads with Fuyu: it starts the first time you run the bookmark search, so it takes no plugin host memory until then.

## 0.1.0

- 第一版：在统一搜索里搜 Chrome、Edge 和 Brave 的书签（每个浏览器的每个用户都读），回车用浏览器打开，`Ctrl/⌘+K` 复制链接、复制为 Markdown 或看详情；别的结果都没有时，它出现在列表底部，拿你输入的字直接搜。

- First version: search Chrome, Edge and Brave bookmarks (every profile of each browser) from the quick panel. Enter opens one in the browser; `Ctrl/⌘+K` copies the link, copies it as Markdown or shows details. When nothing else matches, it shows at the bottom of the list and searches what you typed.
