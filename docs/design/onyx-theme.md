# 曜石（Onyx）界面风格

> 2026-12-19 定，总管授权下由「[任务] QuotaView 主题」会话定（用户睡前交代、不再询问）。参考：[QuotaView 界面拆解](../research/product/quotaview-ui-analysis.md)。任务：C285（#2183），C285.1 主题本体、C285.2 会话卡片与用量总览、C285.3 按天 token 历史（以后）。

## 一句话

在现有「主题 = 一组参数」之上加一个**界面风格**维度：`标准`（现在的样子，默认）和 `曜石`（QuotaView 那种近黑底、玻璃细边、按状态着色的卡片）。内置主题里加一套「曜石」，点一下就把界面风格、配色、圆角、玻璃参数一起换上。

## 关键取舍

| 问题 | 定了什么 | 为什么 |
|---|---|---|
| 做成主题预设还是新维度 | 新设置项 `uiSkin`（`"default"` \| `"onyx"`，存 `fuyu-settings`，缺省或不认识的值按 `"default"`）+ 第 13 套内置主题 `onyx` | 内置主题只能改颜色、圆角、材质这些数值，改不了卡片结构和状态色；单独一个维度也方便以后再加风格，且能和任意配色组合 |
| 默认值 | `"default"`，老用户升级后外观不变 | 用户还没看过，改默认外观风险太大 |
| 样式挂在哪 | 每个窗口的 `document.documentElement` 上挂 `data-skin="onyx"`，由 `lib/theme/` 里一个读设置的 hook 写（做法同 `useWindowAccent`），设置变化经 `storage` 事件同步到各窗口 | 一个属性所有窗口通用，CSS 选择器统一写 `:root[data-skin="onyx"] …`，不动现有组件结构 |
| 样式文件放哪 | 曜石的变量写进 `styles/tokens.css`（颜色检查只豁免这个文件）；各处的覆写写在组件旁的同名后缀文件：`windows/island/IslandSkinOnyx.css`、`features/agent-status/AgentSessionsOnyx.css`、`windows/settings/SettingsOnyx.css`，由对应组件 import | 守「组件样式放同目录」「颜色走变量」两条规则 |
| 材质 | 曜石内置主题用 `classic` 材质，玻璃感靠描边和内高光画出来；用户另开液态玻璃时两者叠加 | QuotaView 自己在 Windows 上也关了系统亚克力，只用底色 + 7 层内阴影；浮屿 Windows 的实时抓屏玻璃耗 CPU，不该因为选了主题就被打开 |
| 浅色 | 曜石以深色为主；浅色下用 QuotaView 浅色版的值（字 `#18191d`、玻璃 `rgb(245 248 255/84%)`）覆写同一组变量 | 回归页的浅色审计会对每页量对比度，曜石也要过 |
| 字体 | 不换，用浮屿现有字体；只给数字加 `tabular-nums` | Asta Sans 要另加 OFL 声明和包体积，收益小 |
| 品牌图标 | 只用浮屿已有的一套 | 商标不从对方仓库拿 |

## 曜石的变量（深色）

变量统一 `--onyx-` 前缀，定义在 `tokens.css` 的 `:root[data-skin="onyx"]` 里，浅色覆写在 `:root[data-skin="onyx"] .island-light`、`.settings-stage--light` 等现有浅色挂点里。

| 变量 | 值 | 用在 |
|---|---|---|
| `--onyx-shell` | `#000` | 岛外壳、收起条 |
| `--onyx-rim` | `rgba(255,255,255,.17)` | 外壳、胶囊描边 |
| `--onyx-rim-shadow` | QuotaView 的 7 层 `inset` + `0 4px 14px rgb(0 0 0/22%)` | 外壳、卡片的玻璃边 |
| `--onyx-card` / `--onyx-card-hover` | `rgba(12,12,15,.76)` / `rgba(28,28,32,.82)` | 会话卡 |
| `--onyx-card-line` / `--onyx-card-line-hover` | `rgba(255,255,255,.16)` / `rgba(255,255,255,.28)` | 会话卡描边 |
| `--onyx-detail` / `--onyx-detail-line` | `rgba(15,15,19,.82)` / `rgba(255,255,255,.09)` | 展开的进度块 |
| `--onyx-code` / `--onyx-code-line` / `--onyx-code-head` | `#0c0c10` / `rgba(255,255,255,.08)` / `rgba(255,255,255,.024)` | 命令块 |
| `--onyx-data-card` / `--onyx-data-line` | `rgba(18,18,20,.88)` / `rgba(255,255,255,.125)` | 用量卡、设置卡 |
| `--onyx-chip` / `--onyx-chip-active` / `--onyx-chip-line` | `rgba(255,255,255,.04)` / `rgba(255,255,255,.12)` / `rgba(255,255,255,.16)` | 标签胶囊、分段切换 |
| `--onyx-icon-btn` / `--onyx-icon-btn-line` | `rgba(255,255,255,.067)` / `rgba(255,255,255,.15)` | 24px 圆形图标按钮 |
| `--onyx-text-1..4` | `#f3f3f5` / `#d2d2da` / `#96969f` / `#858590` | 文字四级 |
| `--onyx-state-thinking` … `--onyx-state-failed` | RGB 三元组：`147,93,228` / `52,178,230` / `240,155,41` / `62,191,117` / `235,93,84` | 卡片状态色，用 `rgba(var(--onyx-state-x), a)` |
| `--onyx-quota-ok` / `-warn` / `-danger` / `-track` | `#62d66a` / `#e4b849` / `#ec7770` / `rgba(128,128,128,.25)` | 额度环；余量 >30% / ≤30% / ≤10% |

圆角：卡片 17、详情块 16、命令块 10、数据卡 18、胶囊 22/30、图标按钮 50%。间距：卡片列表 8、卡片内边距 11×12、用量网格 12。动效：一律用 `--motion-*`，展开用 `--motion-slow` + `--motion-ease-out`。

## 覆盖哪些面

**C285.1（主题本体，先做）**

1. 设置：外观 → 风格页加一行「界面风格」：标准 / 曜石（分段选择，带 `hint`）；内置主题列表加「曜石」卡片。中英文案：曜石 / Onyx，「近黑底、玻璃细边、按状态着色的卡片」/ “Near-black glass with state-tinted cards”。改设置项后跑 `pnpm settings:index`。
2. 岛：外壳底色、玻璃细边和外投影；收起条的额度胶囊（环 + 百分比 + 天数）样式；展开面板顶栏的图标按钮改成 24px 圆形玻璃按钮。
3. Agent 会话页（只换皮，不改结构）：会话行变成圆角 17 的卡片，按状态着色底色和描边，选中/悬停态；数字 `tabular-nums`。
4. 设置窗口：两种布局下的窗口底、侧栏、卡片、选中态换成曜石的灰阶和描边。
5. 回归页：新页覆盖曜石下的岛（收起、展开在会话页，各状态都有）和设置外观页；默认风格的已有快照不变。

**C285.2（会话卡片与用量总览，接着做）**

1. 曜石下会话卡片改成两行两列：左「标题 / 状态 · 当前动作」，右「模型 · 档位 | 用时 + 品牌图标 / 上下文 token」；思考中的卡片背后加 CSS 点阵颗粒（宽度跟进度，减少动画时静止）。
2. 展开详情：「进度」标题块（最后消息或待办进度）+ 等宽「命令」卡（`currentTool`），右上「打开对话」沿用现有跳转。
3. 列表底部汇总行：「N 个会话 · 1 思考 · 1 工作 · 1 完成」。
4. 用量总览：各家一张卡，单窗口画单环、有 5h 和周两个窗口画同心双环、只有余额的画大数字；绿黄红阈值同上。入口和切换方式按 `fuyu-view-controls` 定。标准风格下也能用，但不改标准风格现有的默认画面。

**C285.3（以后）**：Token 概览（1 天 / 1 周 / 1 月 / 1 年）、按来源占比条、全年活动热力图。前提是按天 token 汇总落盘（现有账本只留本周、只解析 Claude Code 和 Codex）。tok/s 浮屿不采集，不显示。

## 不做

- 不改默认外观，不把曜石设为新装默认。
- 不搬 WebGL 粒子、SVG 色散折射透镜（Windows 上开销大，浮屿已有自己的液态玻璃）。
- 不拿对方的 logo、字体、截图、二维码。

## 出处

借用的颜色、阴影、圆角数值来自 `Duoasa/quotaview-windows`（MIT，Copyright (c) 2026 Duoasa），登记在 [THIRD_PARTY_NOTICES.md](../THIRD_PARTY_NOTICES.md)「QuotaView (Duoasa)」。
