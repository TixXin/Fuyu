# 统一搜索

一个框里搜应用、命令，以及别的插件交来的待办、笔记、剪贴板、AI 会话。拼音全拼、首字母都认。默认快捷键 `Ctrl+Alt+Space`，Mac 上是 `⌃⌥⌘Space`（没在 Mac 真机上试过能不能注册），再按一次收起。

行为和没做的部分见 [CHECKLIST.md](CHECKLIST.md)。

## 别的插件怎么让自己的东西被搜到

用 `search.source/v1` 登记，写法见 `sdk/contracts/search/src/source.rs` 开头的例子。整份交得出来的（待办、笔记、命令）交清单，以后只交增减；东西太多或要现找的（文件、剪贴板）登记成现查。`search/v1` 给想打开搜索、或借搜索查东西的插件用。

应用和插件命令由搜索自己接（`apps/v1`、`commands/v1`），不用再登记。启动台里排除了应用时，只显示启动台交来的那份清单里有的。

## 数据

都在插件自己的 `search.db` 里：

| 表 | 内容 |
|---|---|
| `mine` | `uses` 用过几次、最近一次是什么时候（最多 300 项）；`pins` 固定的（最多 9 项）；`fallbacks` 兜底项（没改过就没有这一行）；`schema` 版本，注音的办法变了就加一，下次启动把存着的拼音重算一遍 |
| `sources` | 谁登记了哪一家、清单的记号 |
| `items` | 清单里的每一条和它的拼音 |

`sources` 和 `items` 丢了会重新向各家要，`mine` 丢了就没了。

旧版的 `fuyu-search-usage`、`fuyu-search-pins`、`fuyu-search-fallbacks` 按「哪一家 + 编号」记，新版多一个插件 id：

| 旧的来源 | 新的插件 id | 新的来源 |
|---|---|---|
| `commands` | `@fuyu/search` | `commands`，编号是 `插件 id#命令 id` |
| `launcher` | `@fuyu/search` | `apps`，编号是应用的 `path` |
| `todos`、`clipboard` 等 | 各自的插件 id | 看那个插件登记的 id |
