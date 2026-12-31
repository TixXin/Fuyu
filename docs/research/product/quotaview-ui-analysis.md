# QuotaView 界面拆解与浮屿对照

> 日期：2026-12-19。问题：用户觉得 QuotaView 的界面好看，想搬进浮屿做成可切换的主题；要拆清它好看在哪、能不能直接用它的代码、浮屿已有什么缺什么。范围：`Duoasa/QuotaView`（main 分支，Swift 主体 + `Windows/` 子目录）、`Duoasa/quotaview-windows`（Windows 版 Electron/WebView 渲染层）、作者组织下其余仓库的列表；用户给的两张参考截图（会话列表、用量总览）。相关任务：C285（#2183），方案见 [onyx-theme.md](../../design/onyx-theme.md)。

## 结论

1. **能直接用**。QuotaView 主仓库现为 GPL-3.0-only（README「许可证」一节；0.9.9 Build 1 及更早的版本是 MIT），Windows 渲染层的独立仓库 `quotaview-windows` 是 MIT，内置字体 Asta Sans 是 SIL OFL 1.1。浮屿是 AGPL-3.0：GPLv3 第 13 条明确允许把 GPLv3 的部分和 AGPLv3 的作品合在一起发布，MIT 本就兼容。借用的数值和片段在 `docs/THIRD_PARTY_NOTICES.md` 登记出处与原版权声明（以 MIT 的 Windows 渲染层为主要来源，免得 GPL 条款的范围说不清）。
2. **不拿的**：各家 AI 产品的 logo（只用浮屿已有的一套）；Asta Sans 字体（浮屿已有自己的字体体系，换字体收益小、要另加 OFL 声明和包体积）；README 截图、宣传图、QQ 群二维码这类素材。
3. **用户说的「Electron 代码」确实有**：`quotaview-windows`（和主仓库的 `Windows/` 目录同源）是 WebView2 + 原生 JS 的渲染层，`windows/renderer/` 下 `app.css`（3113 行）、`native-ui.css`、`glass/material.css` 和 `ElectronEffects/src/effects.css` 是纯 CSS，可以直接拿数值。注意 Windows 版的用量页用的是横向进度条，参考图里的**圆环网格、Token 概览、来源占比、热力图来自 Mac 版 SwiftUI**，这些只能照着画。
4. **好看的关键不在组件多，而在四件事**：近黑的底 + 一层很薄的白描边和内高光（7 层 `inset` 阴影做出玻璃边）；卡片按状态着色（思考紫、工作蓝、等待橙、完成绿、失败红，底色和描边都跟着变）；信息排成固定的两行两列（左标题/状态，右模型·档位 | 用时 / token）；数字用大号半粗体 + 等宽数字。浮屿的液态玻璃（C135）和状态灯、用量环已经有，缺的主要是一套「卡片化 + 状态色」的皮肤和用量总览页。
5. **数据缺口**：tok/s 浮屿没有采集；按天的 token 历史没有落盘（费用账本只留本周、只算 Claude Code 和 Codex），所以热力图、1M/1Y 汇总、按来源占比现在做不了，记为 C285.3，不做假数据。

## 详细

### 配色与材质（数值取自 `quotaview-windows/windows/renderer/`）

| 用途 | QuotaView 值 | 出处 |
|---|---|---|
| 岛外壳 | `#000`，液态玻璃时 `rgb(24 27 35 / 72%)`，描边 `rgba(255,255,255,.17)` | `app.css` 449–487、`glass/material.css` 3–17 |
| 玻璃边 | 7 层阴影：左上 `inset 1px 1px .5px -.5px rgb(255 255 255/46%)`，右下 24%，`inset 0 0 0 .5px` 12%，顶部 `inset 0 6px 8px -6px` 24%，左右各一层 12%/8%，外投影 `0 4px 14px rgb(0 0 0/22%)` | `material.css` 10–17 |
| 玻璃背衬 | `::before` 从上到下 `#000 → 94%（--black-ratio 45%）→ 40% → 透明`，顶部和刘海融成一体、底部透出背景 | `material.css` 37–42 |
| 会话卡 | 底 `#0c0c0fc2`，描边 `rgba(255,255,255,.16)`，悬停 `#1c1c20d1` / `#ffffff47`，完成态底 `#081810b8` | `app.css` 543–590 |
| 详情块 | 底 `#0f0f13d1`，描边 `.09`，圆角 16 | `app.css` 884–890 |
| 命令 / 代码块 | 底 `#0c0c10`，描边 `.08`，圆角 10，表头 `#ffffff06`、字 `#9b9ba7` 10px，正文等宽 11px 行高 1.6 | `app.css` 978–1001 |
| 用量数据卡 | `rgba(18,18,20,.88)`，描边 `#ffffff20`，圆角 18，内边距 16 | `native-ui.css` 91–94 |
| 文字四级 | `#f3f3f5` / `#d2d2da` / `#96969f` / `#858590` | `app.css` 25–30、629、1130 |
| 状态色（RGB） | 思考 `147,93,228`，工作 `52,178,230`，等待 `240,155,41`，完成 `62,191,117`，失败 `235,93,84`，压缩 `190,204,226`，未知 `113,116,127` | `app.css` 548–586 |
| 额度色 | 余量 >30% 绿 `#62d66a`，≤30% 黄 `#e4b849`，≤10% 红 `#ec7770`，轨道 `#80808040` | `app.css` 348–367 |
| 浅色 | 有，`.theme-light`：字 `#18191d`，玻璃 `rgb(245 248 255/84%)` | `app.css` 2516–2521、`material.css` 21–30 |

思考中的卡片背后那层「闪点颗粒」：CSS 兜底是两层 `radial-gradient` 点阵（3×4、5×3 像素）加一道斜向扫光，`steps(4)` 1.9 秒循环；实际运行时换成 WebGL2 粒子。浮屿可以只用 CSS 那一版，宽度跟着进度走（`--progress`），并在减少动画时停掉。

### Mac 版会话卡的玻璃（2026-12-31 读源码，`115aee1`）

卡片没有自己画高光，用的是系统的 `glassEffect`（`IslandBoardChrome.swift` 的 `islandTintedDarkCardGlass`，颜色在 `IslandTaskCardView.swift` 的 `IslandTaskCardAppearance`）：

- macOS 27：先铺一层染色，再盖 `.clear` 玻璃；macOS 26：`.regular` 玻璃直接带染色。染色是黑 42%，悬停 32%。没做完的状态往黑里掺 14% 状态色，悬停 18%；做完的不掺。圆角 16，内边距 10，卡片之间 8。
- 外壳是一整块 `.clear` 玻璃，上面盖黑色渐变，默认上面 55% 全黑，再往下淡到透明。
- 关掉液态玻璃或开了「减少透明度」时，换成纯色底加 12% 白的细边。

在参考图上量到的样子（每 pt 约 1.9 像素）：

| 部位 | 数值 |
|---|---|
| 底色 | 约等于 `#2e2e2e` 盖 28%，黑底、暗紫底、亮紫底都吻合；工作中再叠约 8% 的蓝 |
| 上下亮边 | 对称：最外半 pt 是 46% 白，往里半 pt 27%，再从 10% 用 6pt 淡到零 |
| 左右 | 没有亮边，是半 pt 的暗线，约 60% 黑；亮边沿圆角淡掉 |

Fuyu Next 照这组数值用 GPUI 的内阴影画（`src/fuyu/app/kit/src/glass.rs`），没有用系统玻璃：系统玻璃只能垫在 GPUI 画面下面，会被岛的黑色渐变盖住，滚动时还要逐帧跟位置，Windows 上也没有。差别是卡片边缘不会真的折射后面的桌面。

### 圆角、间距、字体

- 圆角阶梯：3（热力图格、进度条）/ 7（按钮）/ 10（代码块）/ 16–18（详情、卡片、数据卡）/ 22（标签胶囊）/ 30（顶部胶囊）/ 50%（圆形按钮）；展开岛底角 25。
- 间距：列表 `gap 8`，卡片内边距 `11×12`，用量网格 `gap 12`（窄于 570px 时 8–9）。
- 字号很小、层级靠字重：基础 12px，标题 600；次要 10–11px；用量大数字 20–25px 600，`tabular-nums`。
- 底栏 45px 高：左「N 个会话」，右状态计数 + 两个 24px 圆形图标按钮（底 `#ffffff11`，描边 `#ffffff26`，`inset 0 .5px #ffffff1a`；激活态反白 `#ffffffe0`）。

### 组件对照：浮屿已有 / 缺 / 要改

| QuotaView | 浮屿现状 | 判断 |
|---|---|---|
| 液态玻璃外壳 | C135 已有：Windows 抓屏模糊、Mac 原生 `NSGlassEffectView`，另有 19 个玻璃参数、5 套预设 | **已有**，曜石主题只调预设参数和描边高光 |
| 近黑底 + 白细描边内高光 | 外壳有填充和透明度变量，没有这套 7 层阴影 | **缺**，加在曜石皮肤里 |
| 会话卡片（两行两列、状态着色、圆角 17） | 5 种视图（默认 focused），行式为主，状态用水母/圆点灯；字段有模型、档位缩写、用时、上下文 token、当前工具 | **要改**：曜石下把行改成卡片、加状态色；字段够用，tok/s 没有就不显示 |
| 展开的进度块 + 命令块 | 有待办进度、`currentTool`（工具名 + 命令/路径）、最后消息 | **要改**：曜石下排成「进度」标题块 + 等宽命令卡 |
| 底部状态汇总 | 筛选条里有各状态计数，没有底栏 | **缺**，曜石下加汇总行 |
| 顶部额度胶囊（环 + 百分比 + 天数） | 用量条有 7 种布局，含用量环 | **已有**，曜石下套胶囊样式 |
| 用量页：各家额度圆环网格 | 有各家 5h / 周 / 月 / 余额数据和环形组件，但没有一页总览 | **缺**，C285.2 做 |
| Token 概览、来源占比、热力图 | 没有按天 token 历史 | **做不了**，C285.3 |
| 设置窗口（Win11 式深灰） | 两套布局（经典、岛屿优先），已有深浅色 | **要改**：曜石下换卡片底色、描边和选中态 |

### 动效

全局一条 `0.38s cubic-bezier(0.22, 1, 0.36, 1)`，对应浮屿的 `--motion-slow` + `--motion-ease-out`；详情展开 `content-appear 0.23s`；思考颗粒 `steps()` 循环。浮屿禁止写死曲线和 50–999ms 的时长，搬过来一律换成 `--motion-*` 变量。

## 来源

- QuotaView 仓库与许可：https://github.com/Duoasa/QuotaView （`LICENSE` GPL-3.0，`LICENSES/MIT.txt`，`Resources/Fonts/AstaSans-OFL.txt`；2026-12-19 查，276 star）
- Windows 渲染层：https://github.com/Duoasa/quotaview-windows （MIT，2026-11-12 最后更新）
- 参考截图：用户提供，存本机 `~/.fuyu-dispatch/quotaview/ref-sessions.webp`、`ref-usage.webp`（不进仓库）
- 逐行拆解的原始报告（含行号与原样 CSS）：本机 `~/.fuyu-dispatch/quotaview/work/qv-css-report.md`
- 浮屿现状摸底：本机 `~/.fuyu-dispatch/quotaview/work/fuyu-theme-report.md`
