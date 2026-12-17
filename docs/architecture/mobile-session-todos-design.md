---
status: implemented
task: E113.19.56
last_reviewed: 2026-12-17
---

# 手机会话页显示代理的待办清单

状态：第一期已实现并在模拟器验收过，第二期见问题单 Q-139（见第 11 节）。任务见 [E113.19.56](../tasks/0-archive/E/E113.19.56.md)。做法参照「本次编辑」那次的思路（[mobile-session-changes-redesign.md](mobile-session-changes-redesign.md)）：只在手机端把已经收到的会话块归并出结果，不加新协议；电脑端的补充写成第二期可选项。

## 0. 结论

1. **数据其实已经到了手机，只是没人认它。** 代理更新清单是一次普通的工具调用，内核把它原样解析成 `toolUse` 块（工具名 + 打码后的参数 JSON，上限 4 KiB），手机桥原样转发，手机会话页收到后只把它当成一张普通工具卡：Claude 桌面版的清单工具显示成原始名 `mcp__ccd_turn__update_plan`，`TodoWrite` 显示成「更新了待办」，参数里的清单从来没被解析过。**根因在手机端渲染层**，不在内核或中继。
2. 用户截图里那份七步清单来自 Claude 桌面版（Code 标签）的 `mcp__ccd_turn__update_plan`。它是**增量更新**：第一次给整份，之后多数调用只说「推进一步」或「第 1、2 步做完、开始第 3 步」。所以只看最后一次调用得不出清单，必须从头折叠；而本机实测约 30% 的增量调用，它所依赖的那次整份调用不在手机首屏加载的 80 条消息里（见 2.1）。
3. 推荐：手机端新增一个纯函数，从已加载的消息里折叠出「当前清单」；在输入框上方、置顶审批同一位置放一条**可折叠的固定条**（默认一行：`3/7 · 正在写解析器`，点开看全部步骤）；消息流里的清单工具卡改成一行「更新了计划 · 3/7」。整份清单不在已加载范围时，固定条先显示从工具结果里读出的「第 3/7 步」，并给「加载更早的对话」按钮，不在后台自动翻页。
4. 第一期不改内核、不改手机桥，老电脑照常可用。首页会话行的「3/7」和锁屏上的步数需要电脑端在 `agents.sessions` 里多给一个可选的数字字段，列为第二期，由用户拍板。

## 1. 为什么手机上看不到

逐层看同一次清单更新走到哪里：

| 层 | 现状 | 出处 |
|---|---|---|
| 会话记录 | 清单是一条 `tool_use`（Claude 系）或 `function_call`（Codex、WorkBuddy）记录，参数里有完整的步骤和状态 | 本机会话文件，见第 2 节 |
| 内核解析 | 统一转成 `TranscriptBlock::ToolUse { call_id, name, input, edit }`，`input` 是参数的 JSON 文本，打码后截到 4 KiB（超出会在末尾加 `\n...[truncated]`，不再是合法 JSON）；结果是 `ToolResult`，文本截到 8 KiB | `src/desktop/tauri/crates/fuyu-kernel/src/agent_status/transcript/mod.rs`、`src/desktop/tauri/crates/fuyu-kernel/src/agent_status/transcript/parsers.rs` |
| 手机桥 | `transcript.tail` / `transcript.subscribe` 原样转发内核结果，不挑字段 | `plugins/v3/official/mobile-bridge/src/handlers.ts` |
| 手机会话页 | `pairTools` 把调用和结果配对成 `tool` 块，`turns.ts` 把一轮里的工具收进「正在干活」卡；`ToolCard` 用 `toolLabel` 认名字：`TodoWrite`、`update_plan`、`todo_write`、`write_todos` 归到「更新了待办」但不显示内容，`mcp__ccd_turn__update_plan`、`update_steps`、`TaskCreate` 不认识，直接显示工具原名；底部「正在运行」那行在最近一个工具是清单工具时也会显示「正在调用 mcp__ccd_turn__update_plan」 | `src/mobile/src/ui/session/toolLabel.ts`、`src/mobile/src/ui/session/ToolCard.tsx`、`src/mobile/src/ui/session/turns.ts`、`src/mobile/src/ui/session/workingActivity.ts` |

电脑上也只有一个进度数字：内核在会话摘要里算了 `todos: { done, total, current }`（`src/desktop/tauri/crates/fuyu-kernel/src/agent_status/todo_list.rs`），岛上会话行显示「3/7」（`src/desktop/ui/features/agent-status/AgentSessionRow.tsx`）。但它只认 `TodoWrite`、Codex 的 `update_plan` 和几家整份覆盖型的工具，**不认 Claude 桌面版的 `mcp__ccd_turn__update_plan`**，所以用户主力用的那类会话在岛上也没有进度；而且给插件的 `AgentSessionEntry` 没有这个字段（`src/desktop/tauri/crates/fuyu-kernel/src/agent_status/host.rs`），手机拿不到。

## 2. 各家代理的清单在会话记录里长什么样

只看了字段结构和工具名，没有抄任何会话内容。「本机实测」指 2026-12-17 在这台 Mac 上对最近约 500 个会话文件按字段统计。

| 代理 / 工具 | 参数结构 | 更新方式 | 状态值 | 手机能收到吗 | 核实情况 |
|---|---|---|---|---|---|
| Claude 桌面版 `mcp__ccd_turn__update_plan` | `items: [{content, status, session?}]` + `scope`（`first_task` / `continuation` / `new_task`）+ 可选 `intro`；或 `advance: true`；或 `done: [序号]` + `start: 序号` | 混合：带 `items` 的整份覆盖，其余增量 | `pending` / `in_progress` / `completed` | 能（Claude 会话记录） | 本机实测，见 2.1；没有官方文档 |
| Claude 桌面版 `mcp__ccd_turn__wrap_up` | `recap`、`ask?`、`actions?`、`blocked?` | 一轮收尾的小结，不改清单 | — | 能 | 本机实测字段；它对清单的影响没核实到（实测清单状态和它无关） |
| Claude Code `TodoWrite` | `todos: [{content, status, activeForm}]` | 整份覆盖 | `pending` / `in_progress` / `completed` | 能 | 内核已有解析和测试；官方文档 |
| Claude Code `TaskCreate` / `TaskUpdate`（另有只读的 `TaskList` / `TaskGet`） | 创建：`subject`、`description`、`activeForm?`；更新：`taskId`（模型也可能写成 `id` / `task_id`）、`status?`、`activeForm?` 等 | 增量；任务编号不在创建参数里，在结果里 | `pending` / `in_progress` / `completed` / `deleted`（删除） | 能，但结构化结果 `tool_use_result` 内核没转发，只有结果文本 | 官方文档；结果文本「Task #N created successfully」「Updated task #N」只在本机 2.1.341 可执行文件的字符串里看到，未核实为稳定格式 |
| Codex `update_plan` | 参数是 JSON 字符串：`{explanation?, plan: [{step, status}]}` | 整份覆盖 | `pending` / `in_progress` / `completed` | 能（`function_call`） | openai/codex 源码；本机 Codex 记录太少没实测；「已改为默认关闭」只有一篇第三方博客，未核实 |
| Antigravity `update_steps` | `steps: [{title, status}]`，一半记录里 `steps` 是 JSON 字符串 | 整份覆盖（实测相邻两次 93% 标题完全一致，其余为换了一份） | `pending` / `in_progress` / `done` / `failed` | 能 | 本机实测；没找到官方文档。另有 `update_focus {focus}`（当前焦点一句话）和 `manage_task`（后台任务，和清单无关） |
| Cursor `TodoWrite` | `merge: bool`、`todos: [{id, content, status}]` | `merge: false` 整份覆盖；`merge: true` 按 `id` 合并 | `pending` / `in_progress` / `completed` | 能 | 本机实测（样本少）；官方文档没找到。计划模式另有 `CreatePlan {name, overview, plan, todos}` |
| Gemini CLI `write_todos` | `todos: [{description, status}]` | 整份覆盖 | 另有 `cancelled`、`blocked` | **不能**：内核没有 Gemini CLI 的会话记录格式 | 官方文档；新出的 `tracker_*` 工具是实验功能 |
| OpenCode `todowrite`、WorkBuddy `TodoWrite`、pi、droid、dsh | 与 `TodoWrite` 同构 | 整份覆盖 | 同上 | WorkBuddy 能；OpenCode、pi、droid 没有会话记录格式；dsh 的记录里没有工具调用 | 内核已有解析（`opencode.rs`、`workbuddy.rs`、`dsh.rs`） |

手机能看会话记录的代理只有 `claudeCode`、`antigravity`、`codex`、`dsh`、`workbuddy`、`cursor`（`src/desktop/tauri/crates/fuyu-kernel/src/agent_status/transcript/locate.rs`）。

### 2.1 Claude 桌面版 `update_plan` 的折叠规则（本机实测）

按下面的规则从头折叠，再和每次调用的结果文本对照（结果文本是工具自己写的进度，如 `Plan updated: step 3 of 6 is in progress.`）：

- 带 `items` 且带 `scope`：整份替换，状态按参数里的。结果是 `Plan shown (N steps).`。缺 `scope` 的会被工具拒绝，结果是错误，不改清单。
- `advance: true`：所有 `in_progress` 改成 `completed`，第一个 `pending` 改成 `in_progress`；没有剩下的就是全部完成，结果 `Plan updated: every step is done.`。
- `done: [...]`、`start: n`：**序号从 1 开始**（实测从没出现 0），`done` 里的标成完成，`start` 那步标成进行中。允许同时有两步在进行，结果会写 `steps 2, 4 of 6 are in progress`。
- 越界的序号忽略。

对照结果：整份 1598 次、推进 1373 次、标记 605 次，不一致 4 次，都是之前少看到一次整份调用造成的（错位后结果文本里的总步数和清单长度不一样，可以据此发现）。规则可用，同时说明**要拿结果文本兜底**。

增量调用离它所依赖的整份调用有多远（以会话记录里的用户 / 代理记录计，约等于手机上的消息条数）：中位 42 条，75% 在 101 条内，90% 在 202 条内，最远 2233 条。手机首屏加载 80 条（`src/mobile/src/core/transcriptSync.ts` 的 `FIRST_PAGE`），**约 30% 的增量调用首屏看不到整份清单**。有清单的会话里，清单调用中位 5 次、平均 10.5 次。整份调用的参数中位 364 字节、最大 887 字节，每份最多 12 步、单步最长 76 字，离 4 KiB 截断很远。

另外两点实测：Claude 会话文件里每条工具调用还会在 `api-request-blob` 类记录里再出现一次，内核只认 `user` / `assistant` 记录，不会重复；`items` 里偶尔有 `session` 字段，看起来是指向派生的子会话，含义没核实，第一期忽略。

### 2.2 子代理、压缩、清空

- **子代理**：本机 Claude 会话的子代理记录在会话目录的 `subagents/` 下单独成文件（实测子代理的清单调用都在那里，主文件里没有）。内核按会话号只读主文件，所以主清单不会混进子代理的清单。代价是看不到子代理自己的清单，第一期不做。Claude Code 的 Task 工具支持多个会话或子代理共用一份任务清单（`CLAUDE_CODE_TASK_LIST_ID`），别处做的更新不在这条会话记录里，手机上看到的会落后，只能在说明里写清。
- **压缩**：Claude Code 的会话文件是追加写的，压缩后之前的记录还在文件里；内核跳过压缩摘要记录（`should_skip_claude_record`，`src/desktop/tauri/crates/fuyu-kernel/src/agent_status/transcript/clean.rs`），前面的清单调用仍能读到。官方文档说任务清单「跨压缩保留」；可执行文件的字符串显示 Claude Code 会把任务清单写进压缩标记里再重建，这部分内核不转发，手机靠压缩前的调用折叠，结果一样，只是更依赖翻页。
- **清空（`/clear`）**：会换一个新的会话号、新文件，手机上自然是空清单。
- **新模型默认不给清单工具**：官方文档写明 `TodoWrite` 和 Task 工具只在 Opus 4.7、Sonnet 4.6、Haiku 4.5 及更早的模型上默认提供。这台机器上 1300 多个 Claude 会话文件里一次 `TodoWrite` / `TaskCreate` 都没有，全是桌面版的 `update_plan`。**第一优先级是 Claude 桌面版的格式**。

## 3. 现状细节

### 3.1 内核与桌面岛

- `todo_list.rs` 的 `claude_todo_list`、`codex_plan`、`todo_items` 只取**最后一次**整份清单，算出完成数、总数和当前步（优先用 `activeForm`，截 60 字）；`unfinished` 让全部完成的清单不显示。读的是会话文件末尾 256 KiB（`session_scan.rs` 的 `TAIL_BYTES`）。
- 岛上三处显示同一个「done/total」小标，悬停显示当前步：`AgentSessionRow.tsx`、`AgentSessionCard.tsx`、`views/buildSessionItems.tsx`（都在 `src/desktop/ui/features/agent-status/`）。岛上没有会话记录视图，没有可直接复用的「整份清单」渲染。
- 可复用的是思路（最后一份覆盖、只显示没完成的）和测试用例，代码在 Rust 里，手机端用不上。

### 3.2 手机桥

- `agents.sessions` 原样转发 `AgentSessions`，只额外加 `pendingApprovals`（`plugins/v3/official/mobile-bridge/src/sessionCounts.ts`）。所以如果内核在 `AgentSessionEntry` 里加一个可选字段，**手机桥不用改**就能到手机。
- `transcript.tail` 支持 `before` 翻更早（声明在 `desktop.about` 的 `features` 里叫 `transcript.before`），老电脑没有。

### 3.3 手机会话页

- 页面在 `src/mobile/app/session.tsx`：倒序 `FlatList` 渲染 `buildTurns(pairTools(...))` 的结果；列表下方、输入框上方是置顶审批 `PinnedApprovalsTray`，外层 `View` 的高度变化交给 `useSessionScroll` 的 `onTrayLayout` 补偿滚动位置，不会让列表跳。这正是固定条该放的地方。
- 这个文件已经 400 行，到了行数上限，接入新组件前要先把输入框上方这一块搬到单独组件（搬迁单独提交）。
- 「本次编辑」的做法可以直接照搬：纯函数在 `sessionEdits.ts`，挂钩在 `useSessionEdits.tsx`，只统计已加载部分，用现成的 `loadEarlier` 翻更早。

## 4. 同类产品怎么放

| 产品 | 放在哪 | 出处与核实 |
|---|---|---|
| Claude Code 命令行 | 输入框上方的状态区，`Ctrl+T` 展开收起，一次最多显示 5 项 | 官方文档 interactive-mode「Task list」，已核实 |
| Gemini CLI | 输入框上方一个进度指示，`Ctrl+T` 看完整清单 | 官方文档 tools/todos，已核实 |
| Codex 命令行 | 消息流里一个「Updated Plan」条目，带勾选列表，每次更新一条 | openai/codex 源码 `tui/src/history_cell/plans.rs`，已核实 |
| Claude 桌面版 Code 标签 | 当前这轮消息的下方一份清单，标进行中 / 待做 | 只有用户截图，没有官方文档 |
| Claude 手机 App / 远程控制 | 官方文档只说手机上能看进度、子代理和工作流进度会同步，没写任务清单怎么显示 | 未核实 |
| Happy（开源） | 消息流里每次清单更新是一行「Updated · 3/7」带勾选框图标，点开看完整清单；另在会话状态里保留最近一份校验通过的 `TodoWrite` 结果（以成功结果为准，清空上下文时清掉，压缩不清） | slopus/happy 源码 `ChatTurnPlans.swift`、`ChatReducer.swift`，已核实；保留的那份在哪个界面显示没核实 |
| Codex 手机端、Cursor 手机端、Omnara | 没找到说明 | 未核实 |

归纳：在电脑命令行上，两家官方都把清单放在**输入框上方、可展开的固定区域**；消息流里的做法（Codex、Happy）都是一行摘要加点开，不是每次插一整张清单卡。

## 5. 方案

### 5.1 数据来源：只用已加载的会话块

新增纯函数 `derivePlan(messages)`，输入是配对后的消息（和 `turns.ts` 同一份），输出：

```ts
type PlanStep = { text: string; status: "done" | "active" | "todo" | "failed" | "skipped" | "blocked" };
type SessionPlan = {
  source: string;
  steps: PlanStep[] | null;
  done: number;
  total: number;
  position: number;
  current: number[];
  allDone: boolean;
  partial: boolean;
  uncertain: boolean;
  intro?: string;
  turn: number;
  turns: number;
  lastSeq: number;
};
```

`position` 是「第几步」：有进行中的步骤时取第一个进行中的序号，否则取第一个没做完的序号，全部完成时等于 `total`；`current` 是进行中的序号（从 1 起）；`turn` 是清单最后一次被改动所在的轮，`turns` 是已加载消息里的总轮数。`steps` 为 `null` 表示只知道进度不知道步骤内容（整份调用不在已加载范围）。不读磁盘、不加电脑端方法，显示的每个字都来自已经发给手机的会话块，隐私面和看工具卡一样。

### 5.2 归并规则

按消息顺序遍历主会话的工具块，结果是错误的调用跳过；还没有结果的调用先按参数生效（流式时立刻看到），之后结果是错误再重算时自然去掉（纯函数每次从头算，不存中间状态）。

| 类别 | 工具（名字不区分大小写，精确匹配） | 怎么改当前清单 |
|---|---|---|
| 整份覆盖 | `TodoWrite`（无 `merge` 或 `merge: false`）、`todowrite`、`todo_write`、`write_todos`、Codex `update_plan`、`update_steps`、`mcp__ccd_turn__update_plan` 带 `items` 和 `scope` | 用参数里的清单替换，`partial` / `uncertain` 清零 |
| 按编号合并 | Cursor `TodoWrite` 且 `merge: true` | 按 `id` 改状态和文字，新 `id` 追加到末尾 |
| 增量 | `mcp__ccd_turn__update_plan` 的 `advance` / `done` / `start`（规则见 2.1）；`TaskCreate`（追加一项，编号先从结果文本 `#N` 取，取不到按创建顺序 1、2、3）；`TaskUpdate`（按 `taskId` / `id` / `task_id` 找，`deleted` 删掉，其余改状态和 `activeForm`，找不到的编号忽略） | 在当前清单上改；当前没有清单就进入「只知进度」 |
| 不改清单 | `TaskList`、`TaskGet`、`update_focus`、`mcp__ccd_turn__wrap_up`、`CreatePlan` | 忽略（`CreatePlan` 是计划模式里的方案，不是执行进度） |

细节：

- 状态映射：`completed` / `done` → 完成；`in_progress` → 进行中；`pending` 和不认识的 → 待做；`failed` → 失败；`cancelled` → 跳过；`blocked` → 受阻。
- 每步文字：进行中且有 `activeForm` 时用它（「正在写解析器」），否则用 `content` / `step` / `title` / `description` / `subject`。
- Antigravity 的 `steps` 和 Codex 的参数可能是 JSON 字符串，先再解一次。
- 参数被截断（末尾是 `...[truncated]`）或解不开：这一次调用当作没看懂，不改清单，标 `uncertain`。实测清单参数远小于 4 KiB，基本不会发生。
- 结果文本兜底（只对 Claude 桌面版）：从 `Plan updated: step N of M` / `steps a, b of M` / `every step is done` / `Plan shown (N steps)` 读出进度。和折叠结果对不上时，以结果文本的「第几步、共几步」为准显示进度，标 `uncertain`（展开后在清单底部写一句「清单可能不完整，加载更早的对话可修正」）。增量调用前没有整份清单时，`steps = null`、`partial = true`，进度全部来自结果文本；连结果文本也没有（`TaskUpdate`、其他代理）就不显示。
- 多份清单：只要最新的一份。Claude 桌面版每轮可能新给一份（`scope: new_task` / `continuation`），直接替换，不保留历史。
- 子代理：主会话记录里本来就没有子代理的清单调用，不需要额外过滤；若以后内核把子代理记录并进来，按 `isSidechain` 一类标记排除，规则不变。

### 5.3 什么时候显示

「一轮」= 从一条用户发言到下一条（`turnStart.ts` 的 `startsTurn`）。

- 清单最后一次被改动发生在**最近一轮**里：显示。
- 最近一轮还没碰过清单，但会话正在跑、上一份清单没做完：继续显示（代理常用 `continuation` 接着做）。
- 其他情况不显示：上一轮的清单已全部完成、或用户开了新一轮而代理这一轮没再提清单且已经停下。
- 已加载消息里一次清单调用都没有：不显示，**没有空壳**。
- 会话没在跑而清单没做完（被停下、出错、等你回复）：显示成「停在第 3/7 步」，不高亮、不转动。
- 全部完成：收成一行「✓ 7 步全部完成」，保留到下一轮开始。

### 5.4 放在哪里

| 位置 | 好处 | 问题 | 结论 |
|---|---|---|---|
| A 输入框上方可折叠固定条 | 和命令行的 Claude Code、Gemini CLI 一致；看最新消息时始终可见；和置顶审批同一槽位，滚动补偿现成 | 占一行高度；键盘弹出、有审批时要让位 | **推荐，第一期做** |
| B 消息流里原位卡片 | 和 Claude 桌面版、Codex、Happy 相近，有时间顺序 | 一个会话平均 10 次更新，每次一张会刷屏；增量调用所在位置的清单要从更早的消息算；倒序列表里往上翻就看不到 | 只把现有工具卡改成一行「更新了计划 · 3/7」，不插整张清单 |
| C 头部进度「3/7」 | 不占内容区 | 头部右侧已经有本次编辑、额度、静音三个按钮，窄屏放不下；数字离开上下文不好懂 | 不做 |
| D 首页会话行「3/7」 | 不进会话就知道进度 | 手机端没加载会话记录算不出来，需要电脑在 `agents.sessions` 给数字 | 第二期，需电脑端可选字段 |

A 的具体规则：

- 放在 `PinnedApprovalsTray` 同一个外层容器里、审批卡片之上，高度变化走现有的 `onTrayLayout` 补偿。
- 默认折叠成一行：左边状态图标和「3/7」，中间当前步文字（单行省略），右边展开箭头。点整行展开。
- 展开后列出所有步骤，最大高度取会话正文高度的 40% 和 8 行中较小的，超出在条内滚动；进行中的那步自动滚到可见。
- 有置顶审批时固定条强制折叠成一行且不能展开，审批优先；键盘弹出时折叠（和审批托盘的做法一致）。全部完成的那一刻读屏播报一次「计划完成」，其余更新不播报。
- 展开 / 折叠状态按会话记在内存里，不持久化，换会话回到折叠。
- 消息流里清单工具卡：`toolLabel` 把上表的工具都归到「更新了计划」，目标位置显示这一次调用自己能读出的进度（整份型从自己的清单算，桌面版增量从自己的结果文本读，如 `3/7`）；读不出来或全部完成时只显示「更新了计划」，不再从整条会话折叠（实现时的取舍：工具卡拿不到前后文）；`mcp__ccd_turn__wrap_up` 顺带改成「这一轮小结」（见第 10 节，可拆出去）。

### 5.5 每步的样子

| 状态 | 图标 | 颜色 | 文字处理 | 读屏 |
|---|---|---|---|---|
| 完成 | 对勾 | 次要色 | 正常字重，不加删除线（删除线在小字号上难读） | 「已完成：…」 |
| 进行中 | 实心圆点；会话在跑且没开减少动态效果时用现有 `PulseDot` 呼吸 | 运行色 `run` | 加粗，用 `activeForm` | 「进行中：…」 |
| 待做 | 空心圆 | 次要色 | 正常 | 「待做：…」 |
| 失败 | 叉 | 危险色 | 正常 | 「失败：…」 |
| 跳过 | 横线 | 次要色 | 正常 | 「已跳过：…」 |
| 受阻 | 暂停 | 等待色 `wait` | 正常 | 「受阻：…」 |

折叠行文案：跑着时 `3/7 · {当前步}`；同时两步进行时 `3/7 · {第一步} 等 2 项`；只知进度时 `第 3/7 步`；停下时 `停在第 3/7 步`；完成时 `7 步全部完成`。英文对应 `3/7 · {step}`、`Step 3 of 7`、`Stopped at step 3 of 7`、`All 7 steps done`。折叠行的读屏标签是一整句「计划，第 3 步，共 7 步，正在写解析器，点按展开」，展开状态用 `accessibilityState.expanded`。

Claude 桌面版的 `intro` 在展开后放在清单上方一行小字；Antigravity 的 `update_focus` 第一期不显示（拍板点 8）。

### 5.6 上限与清洗

- 步数：渲染前 50 项，多出的显示「还有 N 项」（实测最多 12 项，Claude Code 命令行一次只显示 5 项）。
- 单项文字：把换行和连续空白合成一个空格；去掉控制字符和零宽字符；把双向文字覆盖字符（`U+202A`–`U+202E`、`U+2066`–`U+2069`）换成可见的转义，免得一项把后面的文字方向翻过来；截到 200 字。折叠行一行省略，展开后每项最多 3 行。清洗后为空的显示「第 N 步」。
- 清单文字只当纯文本，不按 Markdown 渲染，不识别链接。
- 遍历量：只遍历已加载的消息（`useTranscript` 已经限制在几百条量级），每次渲染用 `useMemo` 按消息数组算一次；纯函数里不分配大对象，测 2000 条消息的耗时作为单测上限。

### 5.7 流式更新时不跳动

- 折叠行高度固定（一行，最小触控高度 44），内容变化只换字，不改高度。
- 展开后每行以序号为键，状态变化只换图标和颜色；只有步数变了高度才变，变化走外层 `onTrayLayout` 补偿，列表不跳。
- 固定条的出现和消失才用 `animateLayout`，减少动态效果时直接切换；更新时不做动画、不自动展开、不震动。
- 正在看更早消息（滚动冻结，`scroll.frozen`）时，固定条仍按最新消息算——它表示「现在的进度」，和列表冻结无关。

### 5.8 无障碍、字号、深色、中英文

- 折叠行和每一步都用主题色（`useTheme`），不写死颜色，深色自动适配。
- 字号跟随系统；折叠行用 `fontScale.ts` 里的上限常量防止最大字号把一行撑成三行；展开后的步骤允许换行，最大字号下仍在条内滚动。
- 读屏：见 5.5；进行中那步变化时不主动播报（避免每次推进都打断），用户点开再读。
- 中英文：新文案放进一对新文件（仿 `src/mobile/src/i18n/sessionEditsZh.ts`），并进 `zh.ts` / `en.ts`；数字格式用现有插值，窄屏下折叠行只省略步骤文字，不省略「3/7」。

### 5.9 兼容

- **老电脑**：只用到 `toolUse` 的 `name` / `input` 和 `toolResult` 的 `output` / `isError`，这是会话记录功能一开始就有的字段，所有能看会话的电脑都能用。不支持翻更早的老电脑（没有 `transcript.before`），「只知进度」时不显示加载按钮，改一句「电脑版本较旧，看不到更早的对话」。
- **老手机**：电脑端第一期没有任何改动，老手机照旧显示工具卡。第二期给 `agents.sessions` 加的可选字段老手机会忽略。
- **演示模式**：演示数据里给「正在跑」的那条会话加一份清单（`src/mobile/src/core/demo/` 下的会话样本），保证不连电脑也能看到。

### 5.10 隐私

- 清单文字和会话内容同级：只在会话页里显示，受现有的打开 App 闸门保护；不进推送、不进锁屏实时进度、不进首页会话行的文字、不进诊断报告。
- 不新增本地存储：清单从已缓存的消息里现算，缓存怎么加密、多久清理都不变。
- 文字已经过内核的 `redact_secrets` 打码，和工具卡同一份数据，不是新暴露。

### 5.11 和锁屏实时进度、首页会话列表的关系

- 锁屏实时进度（[mobile-live-activity-design.md](mobile-live-activity-design.md)）的原则是电脑只发枚举和数字、不发句子。清单的「3/7」是纯数字，可以作为一级信息加上（如 `Claude 正在改文件 · 3/7`），步骤文字一律不上锁屏。但锁屏更新由电脑推送，手机端折叠的结果用不上，必须电脑端算出数字，所以挂在第二期，等 E113.19.29 做到对应步骤时再加。
- 首页会话行：同样需要电脑给数字，第二期加一个小标「3/7」（会话在跑或清单没做完时），不显示步骤文字。

### 5.12 第二期：电脑端可选改动（要拍板）

| 改动 | 为什么 | 碰哪里 |
|---|---|---|
| 内核 `todo_list.rs` 认 `mcp__ccd_turn__update_plan`（按 2.1 折叠）、Task 工具、`update_steps`、Cursor 的 `merge` | 岛上的「3/7」对 Claude 桌面版会话一直是空的；这也是下一项的前提 | Rust，内核；增量折叠要读比末尾 256 KiB 更多的内容，或用结果文本兜底 |
| `AgentSessionEntry` 加可选 `todos: { done, total }`（不带文字） | 首页会话行和锁屏能显示数字；手机桥原样转发不用改 | `src/desktop/tauri/crates/fuyu-kernel/src/agent_status/host.rs`、生成类型（`pnpm gen:rust-types`）、`packages/plugin-services/src/generated/rust.d.mts`；`agents.sessions` 是插件服务，属于手机远控闸门的范围，要总管审 |
| 手机桥只读方法 `transcript.plan` | 只有当实际使用中「只知进度」很常见时才做：电脑在本机往前翻会话记录、只返回清单，省掉手机经中继翻几百条消息 | `plugins/v3/official/mobile-bridge/src/`（闸门路径）；只读 `agents.transcript` 的输出，不新增读取面；折叠逻辑和手机共用一份 |

## 6. 测试方案

### 6.1 纯函数单测

新测试文件放在 `tests/unit/mobile/`（如 mobile-session-plan.test.mjs），并补现有的 `tests/unit/mobile/mobile-tool-cards.test.mjs`、`tests/unit/mobile/mobile-turns.test.mjs`：

1. `TodoWrite` 多次整份覆盖，取最后一份；进行中用 `activeForm`。
2. Codex `update_plan` 参数是字符串；`explanation` 不影响清单。
3. Claude 桌面版：整份 + 连续 `advance` 到全部完成；`done` + `start` 用 1 起的序号；越界序号忽略；同时两步进行中；缺 `scope` 且结果是错误的调用不生效；没有结果的调用先生效。
4. 增量调用前没有整份：`steps = null`，进度来自结果文本；结果文本和折叠结果不一致时标 `uncertain`、以结果文本为准。
5. `TaskCreate` 从结果文本取编号、取不到时按顺序编号；`TaskUpdate` 三种编号字段名；`deleted` 删除；不认识的编号忽略；错误结果不生效。
6. Cursor `merge` 为真和为假；Antigravity `steps` 为列表和为字符串、`failed` 状态；`write_todos` 的 `cancelled`、`blocked`。
7. 参数被截断（末尾 `\n...[truncated]`）和不是 JSON：不崩、不改清单。
8. 显示条件：清单在最近一轮 / 在上一轮且全部完成 / 在上一轮没做完且正在跑 / 在上一轮没做完且已停下 / 没有清单。
9. 清洗：换行、控制字符、零宽字符、方向覆盖字符、200 字截断、50 项上限、清洗后为空。
10. 工具卡标签：上表工具都显示「更新了计划」，目标是这一次之后的进度；底部「正在运行」那行不再显示 `mcp__` 原名。
11. 性能：2000 条消息、每 10 条一次清单调用，单次计算在 10 ms 内（以单测机器为准，作为回归上限）。

### 6.2 假电脑

`SCENARIOS` 加了 `plan` 场景，会话数据和控制命令在 `scripts/mobile/fake-desktop/plan.mjs`（`fake-desktop.mjs` 只加帮助文字、一行导入和一行分派）。场景里的会话：

- `s-plan-desk`：Claude 桌面版、正在跑，整份 7 步，已推进到第 3 步，最后一个工具还在跑。
- `s-plan-far`：Claude 桌面版，整份在 180 多条消息之前，首屏只有 `done` / `start`，测「只知进度」和「加载更早的对话」；配合 `history off` 测老电脑。
- `s-plan-todo`：Claude Code `TodoWrite` 整份型，带 `activeForm`，第 2/5 步。
- `s-plan-done`：Codex `update_plan` 已全部完成；`s-plan-after` 是完成后用户又发了新消息（不显示）。
- `s-plan-long`：30 步，含零宽字符、方向覆盖字符、表情、超长单项和换行的清单。
- `s-plan-none`：没有任何清单（测不显示空壳）。

控制命令 `plan [会话] [advance|done|new]`（默认 `s-plan-desk`，可用 desk / far / todo / long）：往会话里追加一次清单调用，0.7 秒后追加结果，经 `transcript.appended` 推给手机，用来看流式更新时会不会跳；`new` 换一份新清单（`scope: new_task`）。`TaskCreate` / `TaskUpdate` 没做假电脑场景，只有单测。演示模式的「重构搜索框与快捷键提示」会话带一份 5 步的 `TodoWrite` 清单。

### 6.3 模拟器验收

先加载 `fuyu-mobile-sim` skill，iOS 模拟器和 winrel 上的安卓模拟器各走一遍：

1. 假电脑 `plan` 场景配对后打开「正在跑」的会话：折叠行显示 `3/7 · …`，点开看到 7 步，进行中的高亮。
2. 连续执行三次 `plan … advance`：折叠行文字原地变化，列表位置不动，最后变成「7 步全部完成」。
3. 发一条新消息后完成的清单消失；没有清单的会话不出现固定条。
4. 「整份在更早」的会话：显示「第 N/M 步」，点「加载更早的对话」后变成完整清单；`history off` 后按钮换成说明文字。
5. 同时来一条审批（`approve`）：固定条折叠成一行，审批卡片完整可点；弹出键盘时固定条折叠。
6. 深色、系统最大字号（含辅助功能大字号）、英文界面各截一张图；读屏（VoiceOver / TalkBack）读折叠行和每一步。
7. 消息流里清单工具卡显示「更新了计划 · 3/7」，不再出现 `mcp__ccd_turn__update_plan`。
8. 真实电脑走一次：开一个 Claude 桌面版会话让它做多步任务，手机上看清单随进度变化，和电脑上的清单对照。

## 7. 分步实现

每步单独提交，提交前 `pnpm test:changed`。第一期都在 `src/mobile/`、`tests/unit/mobile/`、`scripts/mobile/`，**不碰手机远控闸门路径**。

| 步 | 内容 | 闸门 | 粗估 |
|---|---|---|---|
| 1 | 纯函数：折叠、显示条件、清洗、结果文本兜底，放在 `src/mobile/src/ui/session/` 下的新文件（各家参数解析单独一个文件，保持每个文件 400 行以内）；单测 6.1 的 1–9、11 | 否 | 1 天 |
| 2 | 工具卡标签：`toolLabel.ts` 认这些工具、显示进度；底部「正在运行」行同步；单测 6.1 的 10 | 否 | 0.5 天 |
| 3 | 搬迁：把 `src/mobile/app/session.tsx` 里输入框上方那一块（置顶审批的外层容器）搬到单独组件，零行为变化 | 否 | 0.5 天 |
| 4 | 固定条组件、文案、深色与大字号、读屏；接进第 3 步的组件 | 否 | 1 天 |
| 5 | 「只知进度」与「加载更早的对话」按钮，复用 `useTranscript` 的 `loadEarlier`；老电脑的说明 | 否 | 0.5 天 |
| 6 | 假电脑 `plan` 场景和控制命令；演示数据 | 否 | 0.5 天 |
| 7 | 模拟器验收（6.3），截图写进任务文件，方案状态改 `implemented` | 否 | 0.5 天 |
| 8（第二期，可选） | 内核认 Claude 桌面版等格式，`AgentSessionEntry` 加 `todos` 数字；岛上和手机首页会话行显示 | **是**（插件服务契约，要总管审） | 1–1.5 天 |
| 9（第二期，可选） | 手机桥 `transcript.plan` | **是**（`plugins/v3/official/mobile-bridge/src/`） | 1 天 |
| 10（随 E113.19.29） | 锁屏实时进度带「3/7」 | 随该任务 | 0.5 天 |

第一期合计约 4.5 个工作日。

## 8. 要拍板的点

1. 显示位置：**推荐输入框上方的可折叠固定条**，消息流里只留一行摘要。备选是只在消息流里放卡片。
2. 默认状态：**推荐折叠成一行**。备选是有清单时默认展开。
3. 全部完成后：**推荐保留一行「全部完成」到下一轮**。备选是立刻消失或显示几秒后淡出。
4. 整份清单不在已加载范围时：**推荐用户点按钮加载更早的对话**。备选是自动多翻 1–3 页（流量和等待都在中继上），或直接做第二期的 `transcript.plan`。
5. 第二期电脑端改动做不做：内核认 Claude 桌面版清单并给 `agents.sessions` 加 `todos` 数字（顺带修好岛上的「3/7」，并让首页会话行能显示进度）。**推荐做第 8 步**，第 9 步等第一期用一段时间看「只知进度」多不多再定。
6. 锁屏实时进度带不带「3/7」：**推荐带**（只有数字），在 E113.19.29 里做。
7. 消息流里的清单工具卡：**推荐改成一行「更新了计划 · 3/7」**。备选是整轮里都不显示这类卡片。
8. Antigravity 的 `update_focus`（当前焦点一句话）要不要显示在固定条上：**推荐第一期不显示**。

## 9. 不建议做

- 锁屏、推送、首页会话行上显示步骤文字：和会话内容同级，路人可见。
- 为凑全清单在后台自动翻完整条会话记录：大会话要经中继传几 MB，和「本次编辑」的取舍一致。
- 在手机上勾选或编辑代理的清单：清单是代理自己维护的工具调用，没有写回的通道，写了代理也不知道。
- 每次清单更新都在消息流里插一整张清单卡：一个会话平均 10 次更新，会刷屏。
- 把子代理的清单并进主清单：需要读另一组文件，内核现在不读，界面也难说清是谁的。
- 解析 `TaskList` 的输出文本或读 Claude Code 的任务目录来补全清单：前者格式没核实、容易坏；后者是新增的磁盘读取面。

## 10. 顺带发现、不在本任务里

- 手机工具卡对所有 MCP 工具都显示原始名（`mcp__服务__工具`），底部「正在运行」行也会显示「正在调用 mcp__…」。Claude 桌面版每轮结束的 `mcp__ccd_turn__wrap_up` 带一段本轮小结（`recap`），手机上只能看到工具名。建议另开小任务：MCP 工具名做通用的美化（去前缀、下划线换空格），`wrap_up` 显示成「这一轮小结」并能展开看小结。
- 岛上的会话进度「3/7」不认 Claude 桌面版、Claude Code 的 Task 工具、Antigravity、Cursor 增量清单（第 3.1 节），即第二期第 8 步要修的。
- Gemini CLI、OpenCode、pi、droid 没有会话记录格式，手机看不了这几家的会话内容，清单更无从谈起。
- Claude Code 在新模型上默认不提供清单工具（官方文档），Codex 的清单工具可能改成了默认关闭（单一来源，未核实）——以后命令行会话里有清单的会越来越少，Claude 桌面版的格式是主力。
- `src/mobile/app/session.tsx` 已到 400 行上限，`scripts/mobile/fake-desktop.mjs` 391 行，后续往这两个文件加东西都要先拆。

## 11. 第一期实现与方案的出入

- 文件：折叠与解析在 `src/mobile/src/ui/session/plan*.ts`（`planDerive.ts` 折叠、`planOps.ts` 按工具名分派、`planParseWhole/Cursor/Desktop/Tasks.ts` 各家参数、`planView.ts` 显示条件、`planCall.ts` 工具卡进度），界面是 `SessionPlanBar.tsx`，放在 `SessionTray.tsx`（从 `session.tsx` 搬出的输入框上方那块）里、审批托盘之上。
- 工具卡进度只用这一次调用自己的参数或结果文本，全部完成时不带数字（见 5.4）。
- 带 `items` 的桌面版调用不再要求有 `scope`：缺 `scope` 的调用工具本身会拒绝，结果是错误，已经被「错误结果跳过」挡掉。
- 「只知进度」时桌面版增量调用没有结果文本就不显示（和 5.2 一致）；`TaskUpdate` 在没有任何 `TaskCreate` 之前被忽略。
- 单项文字用「本次编辑」的同一套转义（`escapeHidden`）：零宽、控制、方向覆盖字符都换成可见的 `⟦U+XXXX⟧`，而不是删掉；先把输入截到 1200 个字符再展开。工具参数超过 8 KiB 直接当作读不懂（内核本来就只给 4 KiB）。
- 固定条的出现和消失用 `animateLayout`，展开收起也用；更新时不动画。
- 模拟器验收（6.3）还没做，状态保持 proposed，验收后改 implemented。

## 来源

- Claude Code 官方文档：Agent SDK「Track todos」（`https://code.claude.com/docs/en/agent-sdk/todo-tracking.md`）、interactive-mode「Task list」（`https://code.claude.com/docs/en/interactive-mode.md`）、remote-control（`https://code.claude.com/docs/en/remote-control.md`）。
- Gemini CLI：`https://geminicli.com/docs/tools/todos/`、`https://geminicli.com/docs/tools/tracker`。
- openai/codex：`codex-rs/protocol/src/plan_tool.rs`、`codex-rs/tui/src/history_cell/plans.rs`、`codex-rs/core/src/tools/handlers/plan.rs`。
- slopus/happy：`packages/happy-ios/Sources/HappyUI/Agents/ChatTurnPlans.swift`、`packages/happy-ios/Sources/HappyCore/Chat/ChatReducer.swift`、`packages/happy-android/app/src/main/kotlin/com/slopus/happy/conversation/ToolCalls.kt`。
- Codex 清单工具改为默认关闭：`https://codex.danielvaughan.com/2026/08/31/codex-cli-update-plan-tool-opt-in-external-planning-competing-surfaces/`（第三方，未核实）。
- 本机实测：`~/.claude/projects` 下的 Claude 会话文件、`~/.gemini/antigravity*/brain/*/.system_generated/logs`、`~/.cursor/projects/*/agent-transcripts`、本机 Claude Code 2.1.341 可执行文件里的字符串；只统计字段结构、工具名和数量。