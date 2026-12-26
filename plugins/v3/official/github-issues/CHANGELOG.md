# 更新记录 · Changelog

## 1.2.6

- 修复：文件一时读不出或损坏时，你添加的仓库会在下次保存时丢掉；现在读不出就不写，坏了会留底，有备份就从备份恢复。
- 「载入示例」不会再盖掉刚读回来的内容。
- GitHub 一直不回应时，页面写「连不上 GitHub，检查网络后再试。」，不再显示英文报错。
- 修复：靠代理上网时刷不出 issue；现在按浮屿里设置的代理联网。

- Fixed: the repositories you added could be lost on the next save when the file couldn't be read or was damaged. An unreadable file is now left alone, and a damaged one is kept aside and restored from the backup if there is one.
- “Load sample” no longer replaces what was just read back.
- When GitHub doesn't answer, the page says it couldn't reach GitHub instead of showing a raw error.
- Fixed: issues could not be loaded when you need a proxy to get online. Requests now use the proxy set in Fuyu.

## 1.2.5

- 刷新途中改了排序、标签或仓库列表，会按新设置再刷一次，不再停在旧结果上。
- 新 issue 提醒：改标签筛选后不再把旧 issue 当成新的提醒；原本没有 issue 的仓库出现第一个 issue 时会提醒。
- 仓库曾经打不开（404）、之后恢复时，issue 会重新显示，不再一直是空的。
- 同时添加两个仓库时不会再丢掉其中一个。
- 最新 50 条全是 PR 的仓库，隐藏 PR 时会继续往后找 issue，不再显示成没有 issue。

- Changing the sort order, labels or repository list during a refresh now refreshes again with the new settings instead of keeping the old result.
- New issue alerts: changing the label filter no longer reports old issues as new, and the first issue of a repository that had none is reported.
- Issues come back after a repository was unavailable (404) for a while; the list used to stay empty.
- Adding two repositories at the same time no longer loses one of them.
- When the newest 50 entries of a repository are all pull requests and pull requests are hidden, older pages are searched for issues instead of showing none.

## 1.2.4

- 修复在较旧版本浮屿上因打包了新版宿主导出而无法启动的问题，并按实际用到的接口与权限修正最低版本要求（>=0.3.11）。

- Fixed startup failures on older Fuyu versions caused by statically importing newer host service exports, and aligned engines.fuyu (>=0.3.11) with the interfaces and permissions actually required.

## 1.2.3

- 适配展开面板统一布局与无滚动条规范：页面撑满面板高度、固定顶栏并由主内容区自适应剩余空间，不再写死列表高度、不再出现双重滚动或原生滚动条。

- Adopted the unified island panel layout and no-scrollbar design spec: the page fills the panel height with a pinned header and a flexible scroll area, eliminating hardcoded list max-heights, double scrollbars, and visible native scrollbars.

## 1.2.2

- 界面语言改跟浮屿的 设置 → 通用 → 界面语言 走，不再跟系统语言；在设置里切换后，已打开的页面不用重启就跟着变。浮屿 0.3.14 以前的版本照旧按系统语言显示。

- The interface language now follows Fuyu's Settings → General → Interface language instead of the system language, and open pages switch as soon as you change it. Fuyu versions before 0.3.14 keep using the system language.

## 1.2.1

- 请求 GitHub API 时附带 `User-Agent` 头与超时保护，修复开启代理时返回 `HTTP 403` 的问题。
- 刷新失败时保留已加载的缓存列表并在上方提示错误，避免顶部未关闭总数与列表状态不一致。

- Send a `User-Agent` header and request timeout to GitHub API, fixing `HTTP 403` errors when using a proxy.
- Keep showing previously loaded issues under the error note when a refresh fails so the header count stays consistent with the list.

## 1.2.0

- 首次安装默认关注示例仓库（`TixXin/fuyu`），装完即看真实 issue 列表；添加第一个自定义仓库时自动替换示例，清空后支持一键恢复示例。
- 重新设计岛页 UI：顶栏改用紧凑的刷新与快捷设置图标按钮，示例模式提供「更换仓库」横条；每条 issue 增加状态点、PR 语义标签与更清晰的评论数徽章。

- Fresh installs start with a sample repository (`TixXin/fuyu`); adding your first repository replaces it automatically, and the empty state offers one-click sample restore.
- Redesigned the island UI with compact Refresh and quick Settings icon buttons, a "Change repo" banner for sample mode, status dots, PR badges, and cleaner comment pills.

## 1.1.0

中英文都叫 GitHub Issues；仓库在设置里按列表管理，岛上每行只留标题、编号、更新时间和评论数。

- 设置改了马上生效，去掉「保存设置」按钮。
- 仓库改成列表：添加时先核对仓库存在（可以粘贴链接），可以删除；原来文本框里的仓库自动转成列表。
- 新的列表设置：每个仓库显示几条（默认 10，多的折叠成「还有 N 条」）、排序（最近更新 / 最新创建 / 评论最多）、按标签筛选、包含 PR（默认关）。
- 每行显示：更新时间改成「3 天前」（默认开）、评论数（默认开）、作者（默认关，原来总是显示）；去掉绝对日期。
- 打开页面时立即刷新（默认开，一分钟内不重复请求）。
- 收起条可以显示未关闭的总数（默认关），点一下打开 GitHub Issues 页。
- 筛选框只在一共多于 10 条时出现；还没添加仓库时，岛上的「去设置里添加」直接打开设置（需要浮屿支持，老版本显示文字提示）。
- 命令「立即刷新」接上了，设置里的运行按钮和快捷键都能用。
- 仓库改名或换主人（GitHub 返回 301）时跟着改成新名字，不再显示加载失败。
- 新 issue 提醒只提醒编号比已见过的都大的 issue，按更新时间排序时老 issue 被更新不会误报。
- 岛的页头按钮有了中英文标题。
- 图标换成和浮屿设置一致的风格：浅底色加同色线条。
- 还没添加仓库时，浮屿的插件页会标出「待设置」，并带一个去设置的按钮（需要较新的浮屿）。
- 市场页的截图换成了新的，多了一张收起条的。
- 补了搜索关键词，在市场里搜「工单」「仓库」也能找到。

Named GitHub Issues in both languages; repositories are managed as a list in the settings, and each row on the island keeps just the title, number, last update and comment count.

- Settings take effect as you change them; the Save button is gone.
- Repositories are a list: adding one checks that it exists (links can be pasted), and you can remove them. The repositories in the old text box become the list.
- New list settings: issues per repository (10 by default, the rest fold into "N more"), order (recently updated, newest or most comments), a label filter, and including pull requests (off by default).
- Each row: the last update now reads "3d ago" (on by default), comment count (on), author (off; it used to be always shown). The full date is gone.
- Refresh when the page opens (on by default, at most once a minute).
- The collapsed bar can show the total number of open issues (off by default); clicking it opens the GitHub Issues page.
- The filter box only appears with more than 10 issues in all. With no repositories yet, "Add in settings" on the island opens the settings (when Fuyu supports it; older versions show a hint instead).
- The "Refresh now" command now works, from the Run button in the settings and from a shortcut.
- Renamed or transferred repositories (GitHub answers 301) switch to the new name instead of showing a load error.
- New-issue notifications only fire for issue numbers higher than any seen before, so an old issue getting updated no longer counts as new.
- The island header button has a title in Chinese and English.
- New icon in the same style as Fuyu's settings: a tinted tile with a line glyph in the same color.
- Until you add a repository, Fuyu's plugin page marks the plugin as "Needs setup" with a button that opens its settings (needs a newer Fuyu).
- New screenshots on the market page, with one more for the collapsed bar.
- Search keywords added, so "repo" or "bug tracker" find it in the market.

## 1.0.0

首个版本。

First release.
