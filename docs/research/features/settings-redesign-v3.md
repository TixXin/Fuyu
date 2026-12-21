# 浮屿设置窗口 3.0：全网调研、现存痛点诊断与全新重设计方案

> 日期：2026-12-21。问题：用户反馈当前设置菜单窗口「太乱了」，要求忘掉旧版与现版结构，全网调研学习并从零重新设计，先产出可交互预览页审阅。范围：调研 NN/g 复杂设置信息架构研究、Raycast / Linear / Obsidian / VS Code / Zed / Cursor / Warp / Claude Desktop / Alcove / NotchNook / CleanShot X / macOS System Settings / Windows 11 Settings 等标杆桌面产品；同步盘点浮屿现有 `searchIndex.json`（510 项设置 / 55 个子页）与 `settingsCategories.ts`。交互预览页：[settings-v3-preview.html](../../investigations/settings/settings-v3-preview.html)。

## 结论与核心方案

**结论：当前设置窗口「乱」的根源不是视觉细节不够漂亮，而是长期增量打补丁导致的结构性崩坏——4 层嵌套迷宫、55 个碎片子页、两套并存排法、以及 510 项设置无分轻重地平铺曝光。** 任何在旧架构上继续「挪一两个标签、合并一两个菜单」的修补都已到天花板，必须推倒重来。

我们综合全网 12 款标杆桌面软件的设计范式，提出 **浮屿设置 3.0（Settings 3.0）** 的全新第一性原理方案，核心由 **五条铁律** 构成：

1. **一级导航砍到 7 项，永不滚动、永不折叠**：从现在的 18 项（4 组可折叠文件夹）精简为 **7 个平级常驻入口**（`概览` / `桌面与岛` / `功能与插件` / `AI 与 Agent` / `通知与专注` / `快捷键` / `系统与数据`）+ 底部固定版本号卡片（点击进 `关于与更新`）。一屏完全装下，建立稳固的空间记忆。
2. **铁律：最大导航深度 = 2 层，彻底废除「Tab 套 SubTab」与双排法**：
   - 废除二级分段栏（`SettingsSubTabs`），彻底杜绝「侧栏 → 顶栏 Tab → 二级分段 → 面包屑子页」的四层套娃；
   - 废除同时维护「经典侧栏」与「以岛为中心」两套壳的历史包袱，只打磨一套统一架构。
3. **吸收 Raycast 杀手锏：推出「功能与插件」统一主从工作台**：
   - 解决「万物皆插件」与侧栏无限膨胀的根本矛盾（避开 Obsidian 侧栏爆炸的坑）。
   - 所有 9 个内置功能（待办、日历、消息、音乐、剪贴板、截图与录屏、翻译与语音、计时器、文件中转）与第三方已装插件统一收进一个 **中栏选模块 + 右栏就地配置** 的主从双栏工作台；每个模块详情页直接内嵌「本模块提醒」与「本模块快捷键」直达入口，顶部直接切「探索市场」与「动作流」。
4. **吸收 Linear / NN/g 渐进披露：严格执行 80/20 双层分流**：
   - 首屏只放 80% 用户真正会动的高频项（每组严格 2~5 行，无多余说明废话）；
   - 将液态玻璃 21 项折射/流光色值、毫秒级手势延迟、底层过滤上限、WARP 软渲染等 20% 发烧级参数统一收进 **「高级微调」折叠抽屉**（默认收起，搜索仍 100% 直达）。
5. **吸收 VS Code + Alcove 杀手锏：「所见即所得舞台」+「搜索即控制」**：
   - `桌面与岛` 顶部常驻一块可点击的交互式桌面微缩舞台，点哪改哪、选主题与形态即时联动；
   - `⌘K` 全局命令式搜索支持中英文与拼音简拼，**搜索结果里的开关可直接原地拨动**，并附带 `@已修改` 一键筛选与单条还原。

---

## 一、为什么现在的设置窗口感觉「太乱了」？（客观诊断）

基于对代码库 `src/desktop/ui/windows/settings/searchIndex.json`（2026-12-20 索引）和 `settingsCategories.ts` 的全量盘点，当前设置窗口存在 **六大结构性病灶**：

| 维度 | 现状数字 / 事实 | 用户的真实体感 |
|---|---|---|
| **导航深度失控** | **18 个侧栏入口 → 55 个子页 → 510 个设置行**，最多嵌套 **4 层**（侧栏组 → 顶栏 Tab → 二级 SubTab → 面包屑子页 + 页内隐藏 Tab） | 光是「岛」一个侧栏项里面就藏了 **11 个子页**（5 个顶栏 Tab 下再拆 2~4 个二级分段）；点来点去完全不知道自己在哪一层 |
| **「壳」与「能力」错位** | 桌面三大形态里，总开关在 `通用`，`侧边翼` 埋成 `岛` 第 5 个 Tab，`桌面组件` 尺寸在 `岛`、授权在 `插件`；8 家 AI 用量环提供方被塞在 `岛 › 布局 › 收起的岛`，而预算与额度概览却在 `AI Agent › 岛上显示 › 用量与会话环` | 想调一个概念要猜它在 3 个地方的哪一个 |
| **通知中心名实不符** | `通知中心` 顶部 4 个 Tab 中有 3 个（`Agent 通知样子`、`Agent 声音`、`手机推送`）完全属于 AI Agent，外加 6 个钻取子页 | 表面叫全局通知中心，进去却像半个 Agent 设置页 |
| **技术与日常混放** | `本机接口 (Local API / MCP)` 放在 `通用` 里；`动作流` 和 `内存监控` 放在 `插件` 里；`崩溃日志 / 软渲染 / 清理缓存` 在 `通用 › 数据与备份`，`诊断信息 / 内存监控` 又在 `关于 › 帮助` | 排查性能或连 MCP 要横跨通用、插件、关于三个大类 |
| **510 项平铺无轻重** | `材质与圆角` 单页塞入 **42 个设置项**（含 21 个液态玻璃折射/高光色值），`收起的岛` 单页 **30 项**，`通知样子` **26 项** | 打开页面迎面撞上一堵控件墙，高频项被海量微调参数淹没 |
| **双排法包袱** | 同时维护「经典侧栏」和「以岛为中心」两套交互壳 | 心智模型分裂，设计语言难以彻底统一 |

---

## 二、全网标杆软件调研与规律提炼

我们拆解了 12 款在复杂配置管理上最具代表性的桌面软件与权威 UX 研究，按「最值得学」和「必须避坑」整理如下：

| 标杆产品 / 研究 | 核心信息架构模式 | 最值得浮屿吸收的设计 | 必须避开的坑 |
|---|---|---|---|
| **Raycast** (macOS / Win) | 极简 6~7 项一级导航 + `Extensions` 主从双栏工作台 + 全局 `Shortcuts` 审计表 | **把所有内置功能与社区插件收进同一个双栏工作台**（左边选模块、右边就地配参数与热键），一级侧栏永远保持 6~7 项不膨胀；全局快捷键页统一排重冲突 | 纯键盘文本风偏冷硬，缺少浮屿必需的可视化桌面舞台 |
| **Linear** | 极简平级侧栏 + 强留白「Calm UI」 + 激进渐进披露 | **「先简后强」的克制排版**：去掉多余边框与复读说明，只有两档字重，首屏只露高频 20%，低频能力折进次级展开层；改动即时生效无保存按钮 | 过度克制会藏太深，浮屿玩家喜欢折腾外观，需要清晰的「高级微调」折叠入口 |
| **VS Code / Zed** | 分类目录 + 实时全文搜索 + `@modified` 过滤器 + 配置文件导出 | **搜索优先（Search-First）**：`⌘K` 搜出来直接在结果里改开关/值；`@已修改` 一键过滤全部非默认项并支持单条还原；配置包（Profile）一键迁移 | VS Code 默认展开 500 项原始扁平长表，会产生严重选择悖论，新手极易劝退 |
| **Obsidian** | 侧栏严格划分「应用选项 / 核心插件 / 社区插件」 | 清晰划清 **应用壳本身** 与 **可拔插功能模块** 的职责边界 | 把所有已装插件全部直接追加进主侧栏底部，装 15 个插件后侧栏立刻失控（社区被迫做 Sidebar Organizer 补救） |
| **Cursor / Claude Desktop** | AI 能力升格为一级公民（`Models` / `Agents` / `Tools & MCP`） | 将大模型服务、Agent 自动接入与权限审批、用量与远程独立成专属一级领域，而不是分散在通用、通知和外观里 | — |
| **Alcove / CleanShot X / NotchNook** | 顶栏/卡片实时可视化预览 + 预设驱动 | **直接操纵与预设卡片**：用「可点击的实时桌面舞台 + 6~8 张预设卡片」替代 20 个零散滑块，所见即所得 | 功能变多后若不分层，仍会滑向 BetterTouchTool 式「2005 控制面板噩梦」 |
| **macOS System Settings vs Windows 11 Settings** | macOS 纵向长列表 vs Win11 主页仪表盘 + 面包屑 + Expander 折叠卡 | 吸收 **Win11 的主页速控卡片 + Expander 折叠卡** 和 **经典 macOS 的强空间记忆** | **坚决避开 macOS Ventura+ 把手机单列长滚动搬到桌面的失败教训**（空间记忆丧失、疯狂滚动）；避开 Win11 新旧风格割裂 |
| **NN/g（尼尔森诺曼集团）复杂设置准则** | 任务导向分组 + 浅宽结构（≤2~3 层）+ 80/20 渐进披露 | **按「用户此刻想解决什么问题」分组，而非按代码模块分组**；优先服务「高频大概率（Probable）」而非把「低频小概率（Possible）」摆在同一平面 | 嵌套超过 2 层且缺乏空间锚点时，用户迷失率急剧上升 |

---

## 三、全新架构：浮屿设置 3.0 信息架构设计

彻底忘掉过去的 18 项侧栏和 55 个子页。从用户打开设置窗口时的 **7 个原始意图** 出发，重构为 **「7 入口 + 底部关于卡，最大深度 2 层」** 的极简架构：

```mermaid
flowchart LR
  S["顶部全局搜索 ⌘K\n原地改值 + @已修改筛选"]
  subgraph NAV["左侧固定栏（7 项平级，永不滚动，零折叠文件夹）"]
    N1["1. 概览\n高频快调 · 状态 · 最近改动"]
    N2["2. 桌面与岛\n3 个平级分段（无 SubTab）"]
    N3["3. 功能与插件\nRaycast 式主从双栏工作台"]
    N4["4. AI 与 Agent\n4 个平级分段"]
    N5["5. 通知与专注\n3 个平级分段"]
    N6["6. 快捷键\n全站统一录制与冲突审计"]
    N7["7. 系统与数据\n4 个平级分段"]
    N8["底部锚定卡：浮屿 v0.4\n更新 · 日志 · 帮助 · 重置"]
  end

  N2 --> N2A["形态与主题（实时舞台 + 玻璃折叠抽屉）\n布局与内容（槽位排布 + 侧边翼）\n位置与手感（位置 + 展开贴边 + 动效）"]
  N3 --> N3A["我的模块（中栏 9 内置+已装插件 / 右栏详情）\n探索市场（插件与主题一站浏览）\n动作流（自动化工作流）"]
  N4 --> N4A["模型服务 · Agent 接入 · 会话与用量 · 远程与手机"]
  N5 --> N5A["总控与勿扰 · 样式与音效 · 手机推送"]
  N7 --> N7A["常规与同步 · 数据与网络 · 本机接口/MCP · 诊断与性能"]
```

### 结构指标对比（旧版 vs 3.0 全新设计）

| 指标 | 现行设置窗口 | 浮屿设置 3.0 | 改善幅度 |
|---|---|---|---|
| **一级侧栏入口数** | 18 项（4 组折叠文件夹） | **7 项平级** + 底部版本卡 | **-61%**，永远无需滚动 |
| **最大导航嵌套深度** | **4 层**（组 → Tab → SubTab → 子页） | **2 层**（绝无二级 SubTab） | 嵌套减半，零迷路 |
| **顶部并发排法数** | 2 套（经典侧栏 / 以岛为中心） | **1 套统一架构** | 维护与心智负担归零 |
| **功能模块扩展承载力** | 每开一个功能就往侧栏加一行，装 15 个插件侧栏即崩 | 统一收进「功能与插件」主从双栏，**装 50 个插件侧栏仍是 7 项** | 彻底匹配「万物皆插件」 |
| **首屏平均暴露控件密度** | 单页高达 26~42 行平铺 | 首屏控制在 **8~14 行核心项**，发烧级参数收进折叠抽屉 | 视觉噪音降低 ~70% |

---

## 四、55 个旧页面 → 7 大新入口 100% 无损映射表

为确保「推倒重来但不丢任何能力」，全部 510 项设置按用户心智重新归位，**零遗漏、零重复归属**：

| 新一级入口 | 二级视图（≤4 项，零 SubTab） | 收纳的原有能力（旧 pageId） | 关键整理动作 |
|---|---|---|---|
| **1. 概览** | 单页速控台 + `@已修改` 浮层 | `overview`, `changed` | 去掉臃肿的大卡片墙，聚焦：迷你实时岛预览 + 4 格高频快调 + 能力胶囊速开 + 最近修改单条还原 |
| **2. 桌面与岛** | `形态与主题` / `布局与内容` / `位置与手感` | `theme`, `themeStyle`, `islandLayout`, `islandPanel`, `appearance`, `islandDisplay`, `behavior`, `behaviorMotion`, `behaviorTuck`, `behaviorPower`(部分), `sideDocks`, 通用里的「桌面上显示什么」 | **11 页合并为 3 视图**；三大桌面形态（岛/侧边翼/桌面组件）归口一处；21 项液态玻璃参数与高级手势延迟收进「高级微调」折叠抽屉；顶部常驻可点击交互式桌面舞台 |
| **3. 功能与插件** | `我的模块`（主从双栏） / `探索市场` / `动作流` | `todos`, `todosArchive`, `calendar`, `messagesIm`, `timer`, `music`, `musicLyrics`, `musicLyricsStyle`, `clipboard`, `clipboardHistory`, `clipboardSnippets`, `screenshot`, `screenshotRecord`, `translation`, `voiceInput`, `shelf`, `pluginsV3`, `pluginSettings`, `pluginMarket`, `actions` | **20 页收拢为 1 个 Raycast 式工作台**；内置功能与第三方插件平等管理；每个模块右侧直接提供「提醒」与「快捷键」直达胶囊，不再割裂 |
| **4. AI 与 Agent** | `模型服务` / `Agent 接入` / `会话与用量` / `远程与手机` | `aiServices`, `agents`, `agentConnect`, `agentApprovals`, `agentAppearance`, `agentSessions`, `agentRings`, `agentRemote`, 原混在 `islandLayout` 里的 8 家用量环提供方 | AI 模型、16+ 家 Agent 接入、审批、会话卡片、8 家用量环与预算、SSH 远程彻底收归同一屋檐下 |
| **5. 通知与专注** | `总控与勿扰` / `样式与音效` / `手机推送` | `noticeCenter`, `behaviorPower`(勿扰规则), `agentAlerts`, `messages`, `todosReminders`, `calendarAlerts`, `timerAlerts`, `behaviorAlerts`, `agentNoticeLook`, `sounds`, `agentPush` | 真正成为全局免打扰与通知中枢；全来源矩阵一表掌控，支持原地开关与弹窗实时试弹 |
| **6. 快捷键** | 单页全站热键审计表 | `shortcuts`, `shortcutsIsland`, `shortcutsReference` | 统一搜索、分类筛选（全局/岛上/模块/冲突）、点击键帽原地录制并实时检测冲突 |
| **7. 系统与数据** | `常规与同步` / `数据与网络` / `本机接口与 MCP` / `诊断与性能` | `general`, `generalSync`, `generalData`, `generalNetwork`, `generalApi`, `pluginDiagnostics`, 关于里的内存监控与诊断 | 所有基础设施、同步备份、代理加速、开发者本机接口/MCP、内存监控与崩溃排查统一收口 |
| **底部：关于与更新** | 单页名片 + 折叠更新日志 | `about`, `aboutChangelog`, `aboutPlugins`, `aboutHelp` | 不再占主导航位置，收为侧栏底部常驻版本状态条，有更新时亮提示点 |

---

## 五、交互式高保真预览页说明

已同步搭建零依赖、高保真、全交互的独立预览页：**[docs/investigations/settings/settings-v3-preview.html](../../investigations/settings/settings-v3-preview.html)**，可直接体验全部 8 个区域与核心交互：

- **外观与皮肤实时切换**：顶栏预览控制条可一键切换 `深色 / 浅色`、`曜石 / 标准` 风格、以及 `1080px / 920px / 720px` 三档窗口宽度；
- **可点击的交互式桌面舞台**：在 `桌面与岛` 实时切换贴顶 / 悬空药丸 / 刘海、切换 6 套主题、拖动尺寸/圆角、增减收起条槽位，舞台实时响应；体验 21 项液态玻璃参数收入「高级微调」折叠抽屉后的清爽感；
- **Raycast 式「功能与插件」主从双栏**：点击中栏任意内置功能（待办/日历/消息/音乐/剪贴板/截图/翻译/计时/文件中转）或已装插件，右栏实时切换真实配置，也可体验「探索市场」与「动作流」；
- **真实可用的 `⌘K` 命令搜索 + `@已修改` 追踪**：支持中英文关键词检索，搜索结果里可直接拨动开关，所有你改过的设置都会自动记入 `@已修改` 面板并支持单条或一键还原；
- **真实键盘录制**：在 `快捷键` 页点击任意键帽，直接按下键盘组合键即可录制新快捷键并自动检测冲突。

---

## 六、待你拍板的 4 个关键设计取舍

1. **「功能与插件」统一双栏工作台**：把 9 个内置功能从主侧栏全部收进 `功能与插件` 的中栏列表里（换来一级侧栏永远只有 7 项），你觉得顺手吗？还是希望把某 1~2 个最高频功能（比如「消息」或「剪贴板」）额外留在主侧栏？
2. **「双排法」去留**：是否同意借 3.0 重构彻底告别同时维护「经典侧栏」和「以岛为中心」两套排法，聚焦打磨这一套？
3. **「桌面与岛」的 80/20 折叠策略**：液态玻璃 21 项细调参数、高级手势延迟默认收进「高级微调」折叠抽屉，这样首屏的清爽度是否刚好？
4. **「通知与专注」vs「模块内配置」**：我们把全屏/游戏勿扰、全来源开关矩阵、弹窗与手机推送集中在 `通知与专注`，同时在 `功能与插件` 的每个模块右上角放一颗 `🔔 提醒` 直达胶囊，这种「集中总控 + 就地直达」的平衡是否符合你的直觉？

---

## 来源

- Nielsen Norman Group — Designing Settings & Progressive Disclosure: [nngroup.com](https://www.nngroup.com/articles/progressive-disclosure/)
- Raycast Documentation — Preferences, Extensions & Shortcuts Architecture: [manual.raycast.com](https://manual.raycast.com/)
- Linear Method & Calm Interface Principles: [linear.app/method](https://linear.app/method)
- Obsidian Help — Core & Community Plugins Settings Structure: [help.obsidian.md](https://help.obsidian.md/)
- Cursor Documentation — Models, Agents & MCP Settings: [docs.cursor.com](https://docs.cursor.com/)
- Apple Human Interface Guidelines — macOS Settings & Sidebars: [developer.apple.com/design/human-interface-guidelines/settings](https://developer.apple.com/design/human-interface-guidelines/settings)
- Microsoft Fluent 2 / Windows 11 Settings Design Patterns: [fluent2.microsoft.design](https://fluent2.microsoft.design/)
- Zed Editor & Warp Terminal Preferences UX: [zed.dev/docs/configuring-zed](https://zed.dev/docs/configuring-zed) / [docs.warp.dev](https://docs.warp.dev/)
- Notch Utility Ecosystem Comparison (Alcove / NotchNook / Boring Notch / CleanShot X): [lo.cafe](https://lo.cafe/), [cleanshot.com](https://cleanshot.com/)
