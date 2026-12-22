# 更新记录 · Changelog

## 1.1.6

- 修复开着「自动将未完成任务写入下一天」时，后来已经做完的待办又从更早那天冒出来算作逾期的问题。

- Fixed a to-do carried over and finished on a later day coming back as overdue from the earlier day.

## 1.1.5

- 修复在较旧版本浮屿上因打包了新版宿主导出而无法启动的问题，并按实际用到的接口与权限修正最低版本要求（>=0.3.11）。

- Fixed startup failures on older Fuyu versions caused by statically importing newer host service exports, and aligned engines.fuyu (>=0.3.11) with the interfaces and permissions actually required.

## 1.1.4

- 保存设置时改为经临时文件原子替换写入 `todo-ring.json`；写入失败时不再静默吞掉错误或改动当前设置，并将失败反馈到设置页显示「设置没保存上，再试一次」。

- Write `todo-ring.json` atomically via a temporary file and surface write failures to the settings UI without mutating active settings instead of silently swallowing errors.

## 1.1.3

- 适配展开面板统一布局与无滚动条规范：页面撑满面板高度、固定顶栏并由主内容区自适应剩余空间，不再写死列表高度、不再出现双重滚动或原生滚动条。

- Adopted the unified island panel layout and no-scrollbar design spec: the page fills the panel height with a pinned header and a flexible scroll area, eliminating hardcoded list max-heights, double scrollbars, and visible native scrollbars.

## 1.1.2

- 界面语言改跟浮屿的 设置 → 通用 → 界面语言 走，不再跟系统语言；在设置里切换后，已打开的页面不用重启就跟着变。浮屿 0.3.14 以前的版本照旧按系统语言显示。

- The interface language now follows Fuyu's Settings → General → Interface language instead of the system language, and open pages switch as soon as you change it. Fuyu versions before 0.3.14 keep using the system language.

## 1.1.1

- 图标换成和浮屿设置一致的风格：浅底色加同色线条。
- 市场页的截图换成了新的，更清楚。
- 补了搜索关键词，在市场里搜「进度」「完成度」也能找到。

- New icon in the same style as Fuyu's settings: a tinted tile with a line glyph in the same color.
- New, sharper screenshots on the market page.
- Search keywords added, so "progress" or "tasks" find it in the market.

## 1.1.0

有了设置，岛上更清爽，不再一点就完成。

- **点待办不再直接完成**：原来点一下就标为完成、没法撤销，容易误点。现在默认只看不改；想在岛上勾掉待办，到 设置 → 插件 → 待办进度环 打开「点待办勾选完成」，打开后点完几秒内可以撤销。没打开时点待办，页面上会提示去哪里打开（新版浮屿上有「去设置」按钮）。
- 新设置：统计范围（今天 / 今天加逾期）、列出几条待办（只显示圆环 / 3 / 5 / 8，默认 3）、全部完成后圆环变完成色（默认开）、收起条显示（默认开）和样式（圆环 + 3/7 / 只圆环 / 剩 4 条）。改了马上生效。
- 岛页去掉刷新按钮（待办一变就会更新）和与百分比重复的「X / N 已完成」，默认列 3 条。
- 过了零点自动换到新的一天；读不到待办、没能标为完成时有中英文提示。
- 名字统一成「待办进度环 / To-do progress ring」，说明改成一句话。
- 岛的页头有了中英文标题；点收起条打开待办进度环页（需要浮屿支持）。

More settings, a cleaner island page, and no more ticking a to-do by accident.

- **Clicking a to-do no longer finishes it straight away**: it used to mark it done with no undo, which was easy to hit by mistake. The page is now read-only by default; to tick to-dos off on the island, turn on "Click a to-do to mark it done" in Settings → Plugins → To-do progress ring, and you can undo for a few seconds after each click. While it is off, clicking a to-do says where to turn it on (with a Settings button on newer Fuyu versions).
- New settings: count today or today + overdue, how many to-dos to list (ring only, 3, 5 or 8; 3 by default), the done color when everything is done (on), and whether and how the ring shows on the collapsed bar (ring + 3/7, ring only, or "4 left"). Changes apply right away.
- The island page drops the refresh button (it updates as soon as to-dos change) and the "X / N done" line that repeated the percentage, and lists 3 to-dos by default.
- It moves on to the new day after midnight, and says so in Chinese or English when it can't read your to-dos or mark one done.
- The name is now "To-do progress ring" everywhere and the description is one sentence.
- The island header has a title in Chinese and English; clicking the collapsed bar opens the To-do progress ring page (when Fuyu supports it).

## 1.0.0

首个版本。

First release.
