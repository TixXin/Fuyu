# 手机上的 AI Agent 会话页：别人怎么做，浮屿该借鉴什么

> 日期：2026-12-11。问题：浮屿手机 App（`src/mobile`，Expo 58 + RN 0.88）的会话列表页和会话详情页要做得更好，看看开源项目和闭源产品是怎么在手机上做「AI Agent 会话页」的，给出改进建议。范围：GitHub 上能找到的手机或网页端远控编程代理（Happy、Orca mobile、Sozoro、CloudCLI、Vibe Kanban，另看了 Omnara、opcode、cc-connect 等后排除）；开源聊天客户端（Open WebUI、LibreChat、LobeChat、Chatbox、Jan、Vercel AI Elements / Streamdown、assistant-ui）；闭源产品（Claude App 的 Code 标签和 Remote Control、ChatGPT 的 Codex、Cursor iOS、GitHub Mobile 的 Copilot、Devin）；RN 的 Markdown、代码高亮、长列表和键盘库。开源项目看了 README 和源码（`gh api`），闭源产品看官方文档、更新日志和博客，没有登录任何产品。star 数、版本号和发布日期都是 2026-12-11 查的。没有在模拟器上看实际画面（Mac 上唯一的 iPhone 17 模拟器另外两个会话正在用），现状来自代码和设计稿。相关任务：E113（手机远控 App）。

## 结论

1. **列表：只给一个状态，按「要我处理」排最前。** 几乎所有产品都这样做：GitHub Mobile 有「Needs-attention first」排序，Claude 写「Waiting for you」，Orca 默认按状态分组、要你处理的组排第一，Happy 每行只显示一个按优先级挑出来的信号（等审批 > 运行中 > 完成未读 > 时间）。我们现在只按更新时间排序，状态全靠一只小水母表示，没有文字。
2. **审批要能「不进会话就批」，进了会话也要钉在眼前。** Sozoro 在列表的运行中卡片上直接嵌审批区；Happy、Orca、Sozoro 在详情页把审批放在工具卡下面或输入框位置。我们的审批只在单独的「审批」页，会话详情里看不到，列表上也看不出哪条会话在等批。
3. **工具调用折叠成「一行动词标题」，每轮的工具调用再合成一组。** Open WebUI 专门给 Claude Code / Codex 做了 7 类视图（运行了、读取了、编辑了…），编辑显示 diff 和 +N/−M；LibreChat 合成「用了 N 个工具」；Happy 运行时展开、退到后台自动收起。我们现在工具调用和结果是两到四行的等宽截断文本，点了也看不全。
4. **思考过程收成一行，可展开、限高。** 进行中显示「思考中」加最新一行预览，结束后写「思考了 N 秒」（AI Elements、LobeChat、Sozoro）；展开后限高、内部滚动（Orca、assistant-ui）。我们现在是三行斜体，展不开。
5. **Markdown 用原生渲染。** Software Mansion 的 `react-native-enriched-markdown` 1.2.0 是今天最合适的选择：原生文字视图、能选中复制、tree-sitter 高亮、内置流式淡入，Callstack 的 Expo 58 / RN 0.88 示例和 PocketPal 都在用。我们现在只用 `<Text>` 显示原文，没有 Markdown。我们已经是开发包（`expo-dev-client`），不受「不能跑 Expo Go」的限制，但要重编开发包。
6. **跳到最新、跟随、断线提示三件套。** 离底部超过约 300pt 出「跳到最新」按钮（Happy）；自己拖动就停止跟随，发送或点按钮再接上（Orca）；断线先等一会儿再提示（Sozoro 说局域网重连通常 50–200 ms），提示用不挤内容的横幅加「重试」（Orca）。我们详情页没有跳到最新，断线时只有输入框上方一行灰字。
7. **输入框：一个主按钮在发送 / 停止 / 语音之间切换，一条模式栏打开设置弹层。** Happy、Orca 都有「停止」；Codex 和 Claude 区分 Queue（等这轮结束再发）和 Steer（插进当前工作）；Claude 手机端能切权限模式，但不给 Bypass。我们只能选强度和模型，没有停止、没有模式，这两样要先改协议。

最值得先做的三条：**列表按状态分组并标出待审批**、**会话详情钉住本会话的审批卡**、**工具调用和思考改成可展开的一行**。三条都只改手机端，协议已有的数据够用（详见文末「浮屿该借鉴什么」）。

## 我们现在的样子

| 界面 | 文件 | 现状 |
|---|---|---|
| 会话列表 | `src/mobile/src/ui/home/SessionList.tsx`，挂在 `PairedHome.tsx` 首页 | 一个平铺 FlatList，按 `updatedAt` 倒序。每行：水母（由 `light` 决定表情）、标题、「代理 · 文件夹 · 远程主机」、相对时间。没有分组、没有状态文字、没有待审批数、没有最后一条消息预览。下拉刷新，订阅 `agents.changed`。 |
| 会话详情 | `src/mobile/app/session.tsx` | 顶栏：返回、水母、标题、代理名。中间是 inverted FlatList，顶上「加载更早」。底部 `Composer`。离线时只显示 `pairedOffline` 文字。 |
| 消息 | `src/mobile/src/ui/session/MessageView.tsx` | 用户消息黑色气泡靠右，助手白色气泡靠左。`text` 用纯 `<Text selectable>`，不渲染 Markdown；`thinking` 三行斜体；`toolUse` 两行等宽，输入截到 160 字；`toolResult` 四行等宽，截到 400 字，出错变红；`approval`、`error` 各一行彩色字。都不能展开。 |
| 输入框 | `Composer.tsx`、`RunOptions.tsx` | 多行输入框加发送按钮；上面一个齿轮胶囊，点开弹层选强度和模型（记在本会话）。没有模式、附件、语音、停止。 |
| 同步 | `useTranscript.ts`、`core/transcriptSync.ts` | `transcript.tail` 首屏 80 条，断线回来按 `seq` 补齐；`transcript.appended` 推整条消息，没有逐字流式。 |
| 审批 | `app/(tabs)/approvals.tsx`、`ui/approvals/ApprovalCard.tsx` | 单独一页，卡片有工具名、项目、8 行命令、允许 / 拒绝、拒绝时可写原因。`Approval` 带 `sessionId`，但会话页没用到。 |
| 协议 | `plugins/v3/official/mobile-bridge/src/handlers.ts` | 有 `agents.sessions`、`transcript.*`、`control.capabilities`、`control.sendPrompt`（带 effort、model）、`approvals.list/decide`（只有 allow / deny）。没有中断、切模式、流式增量。 |
| 设计稿 | `docs/design/mobile-app/preview.html` 第 4–6 屏 | 设计稿比实现多了：首页钉住审批、底部「按住说话」、换会话弹层按「等你处理 / 运行中 / 空闲」分组、行上带「批准」胶囊。设计稿末尾还留了一个待定问题：会话里钉住的审批要不要留。 |

## 详细：逐个看

### 开源远控前端

**Happy**（[slopus/happy](https://github.com/slopus/happy)，25,044★，MIT）：手机远控 Claude Code / Codex 的开源 App 里最成熟的一个。2026-11-05 删掉了 RN / Expo 版本（[e46a907d](https://github.com/slopus/happy/commit/e46a907d269ac87e3c1836e9ff1f9f48e87cbc01)），改成原生 iOS（Swift + UIKit，[happy-ios](https://github.com/slopus/happy/blob/main/packages/happy-ios/README.md)）和原生 Android。下面 RN 的做法看的是删除前的提交 `c33cc63`。
- 列表：默认按活跃时间平铺，可切成按项目分卡片；多台电脑各有一个标题；归档的按日期排在最后（[SessionsList.tsx](https://github.com/slopus/happy/blob/c33cc63c61ba1d2a992dd69be38e1e24a8fd0e3b/packages/happy-app/sources/components/SessionsList.tsx)）。每行只显示一个信号：等审批或等输入是橙点，思考中标题闪光，完成未读是蓝点，其余显示时间（[flatSessionRowPresentation.ts](https://github.com/slopus/happy/blob/c33cc63c61ba1d2a992dd69be38e1e24a8fd0e3b/packages/happy-app/sources/utils/flatSessionRowPresentation.ts)）。只有归档或电脑离线时才变淡，代码注释说空闲的会话不该看着像「墓地」（[FlatSessionRow.tsx](https://github.com/slopus/happy/blob/c33cc63c61ba1d2a992dd69be38e1e24a8fd0e3b/packages/happy-app/sources/components/FlatSessionRow.tsx)）。原生版：右滑归档、长按出菜单（[HOME-RENDERERS.md](https://github.com/slopus/happy/blob/main/packages/happy-ios/docs/HOME-RENDERERS.md)）。
- 详情：一条用户消息到最终回答之间的工具调用合成一个「工作组」，流式时展开，有待审批或还在运行时保持展开，App 退到后台时自动收起；展开时把组内的行直接插进平铺列表，不用修正滚动位置（[ChatList.tsx L105–L112、L300–L330](https://github.com/slopus/happy/blob/c33cc63c61ba1d2a992dd69be38e1e24a8fd0e3b/packages/happy-app/sources/components/ChatList.tsx#L300-L330)）。思考内容不显示（[MessageView.tsx](https://github.com/slopus/happy/blob/c33cc63c61ba1d2a992dd69be38e1e24a8fd0e3b/packages/happy-app/sources/components/MessageView.tsx)）。每种工具一个视图（Bash、Edit、Codex patch、Todo…），自己写了 diff 引擎。审批 `PermissionFooter` 就在工具卡下面：允许、本会话都允许、接受编辑、跳过权限、拒绝（[PermissionFooter.tsx](https://github.com/slopus/happy/blob/c33cc63c61ba1d2a992dd69be38e1e24a8fd0e3b/packages/happy-app/sources/components/tools/PermissionFooter.tsx)）。
- 输入框：权限模式、模型（按厂商分组）、强度选择器；图片附件；周用量和上下文用量条；一个主按钮在发送、停止、语音之间切：代理在干活且输入框空时是「停止」，一打字变回「发送」（[agentInputPrimaryAction.ts](https://github.com/slopus/happy/blob/c33cc63c61ba1d2a992dd69be38e1e24a8fd0e3b/packages/happy-app/sources/components/agentInputPrimaryAction.ts)、[AgentInput.tsx](https://github.com/slopus/happy/blob/c33cc63c61ba1d2a992dd69be38e1e24a8fd0e3b/packages/happy-app/sources/components/AgentInput.tsx)）。
- 小屏：离最新消息 300pt 以上出「回到底部」；只在 socket 没连上时显示连接状态（[homeConnectionStatus.ts](https://github.com/slopus/happy/blob/c33cc63c61ba1d2a992dd69be38e1e24a8fd0e3b/packages/happy-app/sources/components/homeConnectionStatus.ts)）。原生版逐字吐出，列表跟随落后两行，刚发的消息钉在输入框上方（[CHAT-RENDERERS.md](https://github.com/slopus/happy/blob/main/packages/happy-ios/docs/CHAT-RENDERERS.md)）。
- 技术：FlashList 2.3 **inverted**。注释解释了原因：弹键盘时普通列表离最新消息差了 582pt，inverted 的不动（[ChatList.tsx L28–L57](https://github.com/slopus/happy/blob/c33cc63c61ba1d2a992dd69be38e1e24a8fd0e3b/packages/happy-app/sources/components/ChatList.tsx#L28-L57)）。自写 Markdown 解析和简单高亮，用 keyboard-controller、Reanimated 4。

**Orca mobile**（[stablyai/orca](https://github.com/stablyai/orca) 的 `mobile/`，MIT，GitHub API 显示 174,908★）：和我们技术栈完全一样（Expo 58、RN 0.88、expo-router），做得最细。
- 列表：可按状态（默认）、工作区、项目、代理、电脑分组；要你处理的组排第一，组内按最近活跃；空闲的代理折成最后一行；**只有一台以上电脑时才显示电脑名**，离线的电脑保留标题并写「上次在线」，让人看出是离线不是空闲（[agent-list-model.ts](https://github.com/stablyai/orca/blob/main/mobile/src/agents/agent-list-model.ts)）。状态点：运行中转圈，等待或要权限是问号气泡，完成、失败（红）、被打断、未确认（黄）、空闲各一种颜色，无法确认的是虚线圈；行不在屏幕上或开了减少动态效果时停止转圈（[AgentStateDot.tsx](https://github.com/stablyai/orca/blob/main/mobile/src/agents/presentation/AgentStateDot.tsx)）。行支持滑动操作和 400ms 长按（[MobileAgentListRows.tsx](https://github.com/stablyai/orca/blob/main/mobile/src/agents/MobileAgentListRows.tsx)）。
- 详情：思考是限高、内部滚动的一行，流式时不会无限变长（[ReasoningRow](https://github.com/stablyai/orca/blob/main/mobile/src/session/native-chat/transcript/message-content/MobileNativeChatReasoningRow.tsx)）；工具调用按段合并，展开后高 288pt、内部滚动、只跟随新内容（[ToolRun](https://github.com/stablyai/orca/blob/main/mobile/src/session/native-chat/transcript/tool-results/MobileNativeChatToolRun.tsx)）；diff 卡片展开才挂载行，每轮有改动汇总（[DiffCard](https://github.com/stablyai/orca/blob/main/mobile/src/session/native-chat/transcript/tool-results/MobileNativeChatDiffCard.tsx)）；长的用户消息也折叠（[UserMessageFold](https://github.com/stablyai/orca/blob/main/mobile/src/session/native-chat/transcript/message-content/MobileNativeChatUserMessageFold.tsx)）。
- 流式：文字按节奏放出，手机上每秒最多 30 步（[paced-text](https://github.com/stablyai/orca/blob/main/mobile/src/session/native-chat/transcript/message-content/use-mobile-native-chat-paced-text.ts)）；代码块没写完前不做高亮（[CodeBlock](https://github.com/stablyai/orca/blob/main/mobile/src/components/markdown/blocks/MobileMarkdownCodeBlock.tsx)）。
- 审批卡：写明原因、要访问的路径、计划文件，有「详情」开关和「去终端回答」的退路（[Permission](https://github.com/stablyai/orca/blob/main/mobile/src/session/native-chat/input/prompts/MobileNativeChatPermission.tsx)）。文件在 `input/prompts` 下，推测是占输入框的位置（未核实）。
- 输入框：模式、计划两个胶囊，上下文用量，附件，听写；发送和停止 150ms 渐变互换（[control-swap](https://github.com/stablyai/orca/blob/main/mobile/src/session/native-chat/input/mobile-native-chat-control-swap.tsx)）。
- 小屏：一个不带动画的「跟随器」贴住最新消息，自己拖动就脱开，发送或「跳到最新」再接上（[tail-follow](https://github.com/stablyai/orca/blob/main/mobile/src/session/native-chat/transcript/viewport/use-mobile-native-chat-tail-follow.ts)）。断线横幅浮在顶栏下面、不挤内容，掉线久了才出「重试」，请求卡住时写「等待电脑…」（[ConnectionBanner](https://github.com/stablyai/orca/blob/main/mobile/src/session/MobileSessionConnectionBanner.tsx)）。电脑不在时发的消息按顺序排队；App 重启后排队的消息变成暂停，点一下才发（[offline-sends](https://github.com/stablyai/orca/blob/main/mobile/src/session/native-chat/composer/delivery/mobile-native-chat-offline-sends.ts)）。
- 技术：`markdown-it` + `lowlight` 高亮，终端用 WebView 里的 xterm；**不倒置**的普通 FlatList，`windowSize` 7、`initialNumToRender` 16、`maintainVisibleContentPosition`（[RowList](https://github.com/stablyai/orca/blob/main/mobile/src/session/native-chat/transcript/MobileNativeChatRowList.tsx)、[package.json](https://github.com/stablyai/orca/blob/main/mobile/package.json)）。截图：[mobile-companion poster](https://github.com/stablyai/orca/blob/main/docs/assets/readme-features/mobile-companion.poster.jpg)。

**Sozoro**（原 CC Pocket，[K9i-0/sozoro](https://github.com/K9i-0/sozoro)，1,131★，MIT，Flutter，支持 Codex、Claude Code、Antigravity）：
- 列表：「运行中」一节在最上面（节标题带套餐用量），下面是最近会话和筛选；电脑用卡片区分。状态只有三种：运行中、等你、就绪；运行中的卡片左边缘按状态色发光，看过的就绪卡片不亮（[status_accent.dart](https://github.com/K9i-0/sozoro/blob/main/apps/mobile/lib/widgets/session_card/status_accent.dart)）。**运行中卡片直接嵌审批区**：工具、计划、Codex 计划、提问都能在列表上答（[session_card.dart](https://github.com/K9i-0/sozoro/blob/main/apps/mobile/lib/widgets/session_card.dart)、[approval_areas.dart](https://github.com/K9i-0/sozoro/blob/main/apps/mobile/lib/widgets/session_card/approval_areas.dart)）。
- 详情：思考气泡默认收起，流式时预览最新两行，结束后显示前 80 字（[thinking_bubble.dart](https://github.com/K9i-0/sozoro/blob/main/apps/mobile/lib/widgets/bubbles/thinking_bubble.dart)）；子代理的工具结果合成一个摘要气泡（[tool_use_summary_bubble.dart](https://github.com/K9i-0/sozoro/blob/main/apps/mobile/lib/widgets/bubbles/tool_use_summary_bubble.dart)）。底部审批栏：批准、拒绝、总是（或本会话）、「接受并清上下文」、「继续规划」带反馈框（[approval_bar.dart](https://github.com/K9i-0/sozoro/blob/main/apps/mobile/lib/widgets/approval_bar.dart)）。
- 模式栏浮在聊天上方，用代理的颜色显示代理标志、模型、强度，再用图标显示权限、沙箱、计划；整条是一个按钮，点开设置弹层；Codex 改权限要确认重启会话（[session_mode_bar.dart](https://github.com/K9i-0/sozoro/blob/main/apps/mobile/lib/features/chat_session/widgets/session_mode_bar.dart)）。
- 小屏：重连横幅延迟出现，因为局域网或 Tailscale 重连通常 50–200 ms 就好（[reconnect_banner.dart](https://github.com/K9i-0/sozoro/blob/main/apps/mobile/lib/features/chat_session/widgets/reconnect_banner.dart)）；倒置列表加滚动锚点，内容变长时保持阅读位置，可以跳到某条用户消息（[chat_message_list.dart](https://github.com/K9i-0/sozoro/blob/main/apps/mobile/lib/features/chat_session/widgets/chat_message_list.dart)）。截图：[screenshots.png](https://github.com/K9i-0/sozoro/blob/main/docs/images/screenshots.png)。

**CloudCLI / Claude Code UI**（[siteboon/claudecodeui](https://github.com/siteboon/claudecodeui)，14,979★，AGPL-3.0，响应式网页）：
- 列表：项目 → 会话的侧栏，有置顶；脉冲点：黄 = 要你处理，紫 = 后台在跑，绿 = 刚活跃；每行标代理（[SidebarSessionItem.tsx](https://github.com/siteboon/claudecodeui/blob/main/src/modules/sidebar/SidebarSessionItem.tsx)）。手机上行操作走底部弹层。
- 详情：工具用配置驱动，简单的一行（Bash 是深色胶囊加绿色 `$`，Read 只写文件名），内容多的可折叠，出错红框（[tools/README.md](https://github.com/siteboon/claudecodeui/blob/main/src/modules/chat/tools/README.md)）；思考在流式时展开并显示时长（[Reasoning.tsx](https://github.com/siteboon/claudecodeui/blob/main/src/modules/chat/transcript/Reasoning.tsx)）；流式 Markdown 在块边界切开，只重新解析最后一块（[StreamingMarkdown.tsx](https://github.com/siteboon/claudecodeui/blob/main/src/modules/chat/transcript/StreamingMarkdown.tsx)）；审批是输入框上方的横幅，可记住「总是允许」（[PermissionRequestsBanner.tsx](https://github.com/siteboon/claudecodeui/blob/main/src/modules/chat/composer/PermissionRequestsBanner.tsx)）；输入框有模型、权限、语音、定时消息、排队 / 纠偏消息卡（[composer/](https://github.com/siteboon/claudecodeui/tree/main/src/modules/chat/composer)）。
- 技术：不用虚拟列表库，屏幕外的行换成按上次测量高度的占位（[LazyMessageRow.tsx](https://github.com/siteboon/claudecodeui/blob/main/src/modules/chat/transcript/LazyMessageRow.tsx)）。

**Vibe Kanban**（[BloopAI/vibe-kanban](https://github.com/BloopAI/vibe-kanban)，28,975★，Apache-2.0，网页，以桌面为主）：审批在对话流里，带超时倒计时，「拒绝」会弹出写原因的表单（[PendingApprovalEntry.tsx](https://github.com/BloopAI/vibe-kanban/blob/main/packages/web-core/src/shared/components/NormalizedConversation/PendingApprovalEntry.tsx)）；思考折成一行「Thinking」（[ChatCollapsedThinking.tsx](https://github.com/BloopAI/vibe-kanban/blob/main/packages/ui/src/components/ChatCollapsedThinking.tsx)）；TanStack Virtual 贴底，配「回到底部」按钮（[useConversationVirtualizer.ts](https://github.com/BloopAI/vibe-kanban/blob/main/packages/web-core/src/features/workspace-chat/model/useConversationVirtualizer.ts)）。

**看过后排除的**：Omnara（[omnara-ai/omnara](https://github.com/omnara-ai/omnara)）2026-08 改版后仓库里已经没有手机 App（最后一次动 `apps/mobile` 是 [0f96db66](https://github.com/omnara-ai/omnara/commit/0f96db663025fb35a7c5a61b447fca79ad5321ad)）；opcode（原 Claudia，[winfunc/opcode](https://github.com/winfunc/opcode)）只有桌面端；cc-connect（[chenhg5/cc-connect](https://github.com/chenhg5/cc-connect)）没有自己的界面，把代理接到飞书、Slack、Telegram，用 `/mode`、`/model`、`/reasoning` 斜杠命令切换。

### 开源聊天客户端

- **Open WebUI**（和我们最接近）：工具调用改写成动词标题，进行中和完成各一种说法（Running/Ran、Reading/Read、Editing/Edited…），还有「Allow X?」批准；展开分 Input / Output，命令输出前加 `$ cmd`，内部滚动、最高 80 单位，超过 10000 字先截断再给「Show all (N characters)」，非 0 退出码红字（[ToolCallDisplay.svelte](https://github.com/open-webui/open-webui/blob/main/src/lib/components/common/ToolCallDisplay.svelte)）。专门给 Claude Code / Codex 归了 7 类：command、edit、read、search、list、web、fetch；edit 用 `old_string` / `new_string` 生成 patch 显示 diff，标题带 +/− 行数，单次编辑超过 2000 字不做 diff（[agentViews.ts](https://github.com/open-webui/open-webui/blob/main/src/lib/components/chat/Messages/agentViews.ts)）。思考进行中写「Thinking...」，结束写「Thought for N seconds」（[Collapsible.svelte](https://github.com/open-webui/open-webui/blob/main/src/lib/components/common/Collapsible.svelte)）。
- **LibreChat**：工具调用状态分 Preparing / Running / Completed / Failed / Cancelled（[ToolCall.tsx](https://github.com/danny-avila/LibreChat/blob/main/packages/chat/src/components/parts/ToolCall.tsx)）；先给输出，参数收在「Parameters」后面（[ToolCallInfo.tsx](https://github.com/danny-avila/LibreChat/blob/main/packages/chat/src/components/parts/ToolCallInfo.tsx)）；连续的工具调用合成一组，标题写「Used N tools」或「N of N actions failed」（[ToolCallGroup.tsx](https://github.com/danny-avila/LibreChat/blob/main/packages/chat/src/components/parts/ToolCallGroup.tsx)）；代码块横向滚动，正文换行（[CodeBlock.tsx](https://github.com/danny-avila/LibreChat/blob/main/packages/chat/src/components/parts/CodeBlock.tsx)）。
- **LobeChat**（[lobehub/lobehub](https://github.com/lobehub/lobehub)）：工具一行里放标题、状态和耗时；参数还在流式传来时就先解析出文件路径显示（[Inspector](https://github.com/lobehub/lobehub/blob/canary/src/features/Conversation/Messages/AssistantGroup/Tool/Inspector/index.tsx)）；每个工具自己声明默认收起还是展开，Claude Code 的 Read 读到图片就展开、读到源码就收起（[Tool/index.tsx](https://github.com/lobehub/lobehub/blob/canary/src/features/Conversation/Messages/AssistantGroup/Tool/index.tsx)）；思考收起时标题滚动显示最新一行，展开后限高并贴底（[Thinking](https://github.com/lobehub/lobehub/blob/canary/src/features/Conversation/components/Thinking/index.tsx)）。
- **Chatbox**：需要用户操作时工具卡自动展开，处理完自动收起（[ToolCallPartUI.tsx](https://github.com/chatboxai/chatbox/blob/main/src/renderer/components/message-parts/ToolCallPartUI.tsx)）；思考进行中显示最后一行、完成后显示第一行，**小屏直接隐藏摘要**（[ReasoningInlineSummary.tsx](https://github.com/chatboxai/chatbox/blob/main/src/renderer/components/message-parts/ReasoningInlineSummary.tsx)）；代码块超过 7 行默认可折叠，每块有换行开关，流式文字逐段淡入（[Markdown.tsx](https://github.com/chatboxai/chatbox/blob/main/src/renderer/components/Markdown.tsx)）。
- **Jan**：直接用 AI Elements 加 Streamdown（[RenderMarkdown.tsx](https://github.com/janhq/jan/blob/main/web-app/src/containers/RenderMarkdown.tsx)），工具卡分输入 / 输出两节，终端和子代理另有组件（[ToolCallCard.tsx](https://github.com/janhq/jan/blob/main/web-app/src/containers/message/ToolCallCard.tsx)）。
- **Vercel AI Elements / Streamdown**：工具卡六种状态各一个图标（待运行空心圆、运行中闪烁时钟、完成绿勾、出错红叉、**等批准黄时钟**、已拒绝橙叉）（[tool.tsx](https://github.com/vercel/ai-elements/blob/main/packages/elements/src/tool.tsx)）；思考开始流式时自动展开，结束 1 秒后自动收起，标题变成「Thought for N seconds」（[reasoning.tsx](https://github.com/vercel/ai-elements/blob/main/packages/elements/src/reasoning.tsx)）。Streamdown（2.8.2，2026-12-09）先补全没写完的 Markdown，按块 memo，逐词淡入 150ms，代码块里不做动画（[termination](https://github.com/vercel/streamdown/blob/main/apps/website/content/docs/termination.mdx)、[memoization](https://github.com/vercel/streamdown/blob/main/apps/website/content/docs/memoization.mdx)、[animation](https://github.com/vercel/streamdown/blob/main/apps/website/content/docs/animation.mdx)）。
- **assistant-ui 的 RN 包**（`@assistant-ui/react-native` 0.1.53，2026-12-10）：可点区域至少 48dp，跟随系统减少动态效果，向上加载历史时保持可见消息不动（[RN elements](https://github.com/assistant-ui/assistant-ui/blob/main/apps/docs/content/docs/react-native/elements.mdx)）。它的 [markdown-text.tsx](https://github.com/assistant-ui/assistant-ui/blob/main/packages/ui/src/components/react-native/assistant-ui/elements/markdown-text.tsx) 是纯 JS 流式渲染的参考写法：`react-native-marked`，50ms 节流加 `useDeferredValue`，切成顶层块分别 memo，代码块有语言名、复制按钮、横向滚动。思考展开后限高、贴底，用户一往上拖就停止跟随（[reasoning.tsx](https://github.com/assistant-ui/assistant-ui/blob/main/packages/ui/src/components/react-native/assistant-ui/elements/reasoning.tsx)）。

### 闭源产品

**Claude App 的 Code 标签（云端会话 + Remote Control）**
- 列表：云端会话和 Remote Control 会话在同一个列表（[mobile 文档](https://code.claude.com/docs/en/mobile.md)）。跑着 `claude remote-control` 的电脑在顶部显示成设备卡片，点卡片选目录就能在那台电脑上开新会话（[2026-W34](https://code.claude.com/docs/en/whats-new/2026-w34.md)）。Remote Control 会话行有电脑图标，在线时带绿点；手机上改名会同步回电脑（[remote-control 文档](https://code.claude.com/docs/en/remote-control.md)）。行上显示 diff 行数或「Waiting for you」（第三方描述，未核实：[vanja.io](https://vanja.io/claude-code-mobile-tabs)）。会话可以归档、取消归档、Fork（[web 文档](https://code.claude.com/docs/en/claude-code-on-the-web.md)）。有用户反映列表行上的 Approve 按钮在 9 月被拿掉，现在要点进会话才能批（未核实：[claudeissues 93985](https://claudeissues.com/issue/93985-bug-mobile-regression-approve-control-no-longer-available-from-the-code-tab-sess)）。
- 详情：云端会话有 **Changes** 卡片（如 `+42 -18`），点进 diff，可以给某几行写评论，随下一条消息发回（[web 文档](https://code.claude.com/docs/en/claude-code-on-the-web.md)）。输入框能切权限模式（Remote Control 有 Manual、Accept edits、Plan、Auto，**不给 Bypass**），也能切模型和强度（[mobile 文档](https://code.claude.com/docs/en/mobile.md)）。照片直接给 Claude 看，并存到电脑的 `~/.claude/uploads/`。子代理和后台任务的进度同步到手机，能单独停掉某一个（[remote-control 文档](https://code.claude.com/docs/en/remote-control.md)）。
- 已知的坑（用户报告，未核实）：审批卡只显示命令的前约 100 字，展不开（[37235](https://claudeissues.com/issue/37235-feature-remote-control-allow-expanding-permission-prompts-on-ios-to-see-the-full)）；工具调用之间的助手文字被换成一行灰色摘要（[97418](https://claudeissues.com/issue/97418-remote-control-mobile-assistant-text-before-between-tool-calls-is-replaced-by-a)）；手机点了允许、电脑没收到（[62553](https://claudeissues.com/issue/62553-remote-control-phone-app-approval-dismisses-popup-but-never-reaches-local-proces)）。
- 小屏：推送只有两个开关，「需要我操作」和「Claude 决定通知」；用户正在电脑上打字时不推（[remote-control 文档](https://code.claude.com/docs/en/remote-control.md)）。断线时显示「Remote Control disconnected」或「Can't reach」，文档自己承认这两条看不出 Claude 是否还在跑。代理工作时发的消息进队列，网页端可以点 ✕ 撤回到输入框（[web 文档](https://code.claude.com/docs/en/claude-code-on-the-web.md)）。

**ChatGPT App 的 Codex**（2026-05-14 预览上线，[公告](https://openai.com/index/work-with-codex-from-anywhere/)）
- 电脑扫码配对、走中继；手机上看实时状态、终端输出、截图、diff、测试结果，能审批、换模型、往进行中的线程里加话。云端和各台电脑上的任务在同一处看，标出哪些需要你处理（[mobile 文档](https://learn.chatgpt.com/docs/mobile.md)）。
- 线程可以置顶、改名、归档。审批分「只这一次 / 整个线程 / 更大范围」，也可以拒绝并让 Codex 换个更安全的做法。每轮结束给改动文件摘要，diff 能展开收起、换行、高亮、按行评论。跟进分 **Queue**（默认，等这轮结束）和 **Steer**（插进当前工作），排队的消息看得到；可以编辑最后一条已发的提示。输入框能附文件、拍照，常显剩余上下文（[Codex Remote 博客](https://developers.openai.com/blog/mastering-codex-remote-for-engineering.md)）。
- 社区有人要求审批也推送、列表上一直显示「Waiting for approval」，说明这里曾是痛点（[社区帖](https://community.openai.com/t/codex-approval-requests-should-trigger-mobile-push-notifications/1381134)）。

**Cursor**：2025-06 出 cursor.com/agents 网页版（可装 PWA），看板式视图、看 diff、建 PR、给代理发跟进（[博客](https://cursor.com/blog/agent-web)）。2026-06-29 iOS 原生 App 公测：语音输入、斜杠命令，锁屏 **Live Activities**，完成、需要输入、可评审时推送，能看演示视频、日志、diff 并直接合并 PR，Remote Control 能控制本机代理并有「让电脑保持唤醒」（[博客](https://cursor.com/blog/ios-mobile-app)、[更新日志](https://cursor.com/changelog/ios-mobile-app)）。论坛有人报告代理在干活、Live Activity 却显示 Waiting（[论坛](https://forum.cursor.com/t/cursor-ios-agents-live-activity-shows-waiting-while-agent-is-actively-working/172561)）。

**GitHub Mobile 的 Copilot**：会话列表有搜索和筛选（[文档](https://docs.github.com/en/copilot/how-tos/use-copilot-agents/cloud-agent/use-cloud-agent-on-mobile)）；2026-04 改版后会话日志原生渲染，能停止运行中的会话（[更新日志](https://github.blog/changelog/2026-04-01-github-mobile-stay-in-flow-with-a-refreshed-copilot-tab-and-native-session-logs)）；2026-07 加了按状态、仓库、类型、代理筛选，排序里有 **Needs-attention first**，换排序保留筛选（[更新日志](https://github.blog/changelog/2026-07-10-github-mobile-improved-filters-and-sorting-for-copilot-sessions)）。Live 通知 iOS 用 Live Activities、Android 用 Live Updates，状态只有进行中、完成、失败、取消（[更新日志](https://github.blog/changelog/2026-02-26-github-mobile-track-coding-agent-progress-in-real-time-with-live-notifications)）；CLI 会话的 Live 通知是 in progress、waiting for user input、idle、finished 四种（[更新日志](https://github.blog/changelog/2026-07-08-github-mobile-live-notifications-for-copilot-cli-sessions)）。日志下方的输入框能中途纠偏，写明「当前工具调用结束后才读到」（[文档](https://docs.github.com/en/copilot/how-tos/use-copilot-agents/coding-agent/track-copilot-sessions)）。

**Devin**（网页，适配手机）：同类请求（凭据、审批、网络访问）合并成一张卡；「总是允许」写明作用于你所有会话还是整个组织；会话顶部「Syncing」动画直到和服务器追平；发消息时可选打断或排队；「Mark done」带撤销横幅（[release notes](https://docs.devin.ai/release-notes/overview.md)）。

### RN 技术选型（2026-12-11 查 npm）

| 用途 | 推荐 | 版本 / 发布 | 为什么 | 备选 |
|---|---|---|---|---|
| Markdown | [react-native-enriched-markdown](https://github.com/software-mansion/enriched-markdown) | 1.2.0 / 2026-11-12 | 原生文字视图，能选中复制，tree-sitter 高亮（可只编需要的语言），代码块顶栏有语言名和复制；`streamingAnimation` 淡入，代码块等围栏闭合才上色；main 分支已内置 `streaming` 和匀速吐字（[流式文档](https://github.com/software-mansion/enriched-markdown/blob/main/docs-md/MARKDOWN_STREAMING.md)）。只支持新架构，要开发包。 | 纯 JS：[react-native-marked](https://github.com/gmsgowtham/react-native-marked) 8.3.4，照 assistant-ui 的分块 memo 写法。C++：[react-native-nitro-markdown](https://github.com/JoaoPauloCMarra/react-native-nitro-markdown) 0.18.1（文字选择未核实）。不要用已停更的 `react-native-markdown-display` 7.0.2（2023）。 |
| 代码高亮 | 跟 enriched-markdown 内置 | 同上 | 少一个依赖 | [react-native-code-highlighter](https://github.com/gmsgowtham/react-native-code-highlighter) 1.3.1（PocketPal 在用）；[react-native-shiki-engine](https://github.com/skiniks/react-native-shiki-engine) 0.5.0（可与官网共用 shiki 主题） |
| 键盘 | [react-native-keyboard-controller](https://github.com/kirillzyusko/react-native-keyboard-controller) | 1.25.0 / 2026-12-03 | `KeyboardChatScrollView` 专为聊天做，`keyboardLiftBehavior` 有 `always`、`whenAtEnd`、`persistent`（文档说这就是 Claude App 的行为）、`never`，输入框长高时用 `extraContentPadding`（[文档](https://github.com/kirillzyusko/react-native-keyboard-controller/blob/main/docs/docs/api/components/keyboard-chat-scroll-view.mdx)）。可以套在现有 FlatList 外面。 | 现在的 `KeyboardAvoidingView` |
| 长列表 | 先留 FlatList；要换就 [@legendapp/list](https://legendapp.com/open-source/list/v3/guides/) | 3.9.4 / 2026-12-08 | LegendList 文档建议不用 inverted，改 `alignItemsAtEnd` + `maintainScrollAtEnd` + `initialScrollAtEnd`，并有 `KeyboardAwareLegendList` | [FlashList](https://github.com/Shopify/flash-list) 2.3.3（Happy 用 inverted，Android 上滚动条在左边，[#751](https://github.com/Shopify/flash-list/issues/751)） |

和我们技术栈一模一样的参考：Callstack 的 [ai 示例](https://github.com/callstackincubator/ai/blob/main/apps/example/app/(tabs)/chat/index.tsx)（Expo 58、RN 0.88）用 `KeyboardAwareLegendList` + `KeyboardStickyView` 包输入框 + `EnrichedMarkdownText flavor="github" streamingAnimation`（[MessageRow.tsx](https://github.com/callstackincubator/ai/blob/main/apps/example/src/chat/MessageRow.tsx)）。Orca 的做法则是普通 FlatList 加 `maintainVisibleContentPosition`，没换列表库。

## 浮屿该借鉴什么

### 一、马上能改的（只改手机端，协议已有的数据够用）

| # | 改什么 | 参考 | 我们的文件 / 界面 |
|---|---|---|---|
| 1 | **列表按状态分组**：「等你处理」（`light` 为 `needs` / `yourTurn`）→「运行中」（`working`）→「其他」，组内再按时间；行的副标题前加状态文字（「等你批准」「运行中」「出错了」），不只靠水母。设计稿第 6 屏已经是这三组。 | GitHub「Needs-attention first」、Orca、Happy | `ui/home/SessionList.tsx`、`ui/agents.ts`（加状态文案映射），i18n |
| 2 | **列表行显示待审批**：客户端用 `approvals.list` 按 `provider + sessionId` 对上会话，行尾出「N 个待批」小标，代替时间。 | Happy 的橙点、Claude「Waiting for you」 | `SessionList.tsx`（再订阅 `approvals.arrived/closed`） |
| 3 | **会话详情钉住本会话的审批卡**：列表顶部（inverted 列表的 header，也就是贴着输入框上方）放这条会话的 `ApprovalCard`，批完就消失。这也回答了设计稿留的「会话里钉住的审批要不要留」：别家几乎都留。 | Happy `PermissionFooter`、Sozoro 底部审批栏、Orca 占输入框位置 | `app/session.tsx`，复用 `ui/approvals/ApprovalCard.tsx` |
| 4 | **审批卡命令可展开**：现在 8 行截断，加「展开全部」。 | Claude 被投诉只显示 100 字 | `ApprovalCard.tsx` |
| 5 | **工具调用改成一行动词标题，点开看详情**：按工具名映射「运行了 `cmd`」「读取了 `文件名`」「编辑了 `文件名`」「搜索了…」；出错红色图标；点开分「输入 / 输出」两节，输出限高内部滚动，超长给「显示全部（N 字）」。`toolUse` 和对应的 `toolResult` 用 `callId` 并成一张卡。 | Open WebUI `agentViews`、LibreChat、CloudCLI | `ui/session/MessageView.tsx`（拆出 `ToolCard.tsx`，守 400 行上限） |
| 6 | **思考收成一行**：「思考」加第一行摘要，点开看全文，展开后限高。 | AI Elements、Sozoro、Orca | `MessageView.tsx` |
| 7 | **长的用户消息折叠**：超过约 8 行收起，点「展开」。 | Orca `UserMessageFold` | `MessageView.tsx` |
| 8 | **跳到最新**：inverted 列表 `contentOffset.y > 300` 时右下角出圆形按钮，点了 `scrollToOffset(0)`；有新消息时按钮上加小点。 | Happy 300pt、Vibe Kanban | `app/session.tsx` |
| 9 | **断线横幅**：详情页掉线时，在顶栏下方浮一条不挤内容的横幅「已断开 · 重试」，断开不到约 1 秒不显示；已加载的历史继续显示，不要整页换成一行字。 | Orca、Sozoro | `app/session.tsx`，复用 `connection.reconnect()` |
| 10 | **离线的电脑淡显**：SSH 远程主机或桌面离线时，行变淡并写「上次在线」；空闲不淡。 | Happy、Orca | `SessionList.tsx` |

### 二、要设计稿的（界面变化大，或要加原生依赖、重编开发包）

| # | 改什么 | 参考 | 我们的文件 / 界面 |
|---|---|---|---|
| 1 | **Markdown 和代码块**：接 `react-native-enriched-markdown`，代码块顶栏语言名 + 复制、横向滚动，超过约 7 行折叠。要重编开发包，几个会话共用一台模拟器，要排时间。先出代码块、表格、列表在深浅两色下的样子。 | Callstack 示例、PocketPal、Chatbox | `MessageView.tsx` 的 `text`；`src/mobile/package.json` |
| 2 | **每轮工作组**：一条用户消息到最终回答之间的工具调用合成「用了 N 个工具 · 改了 M 个文件」，运行中或有待审批时展开，结束后收起；结尾放一张「改动摘要」卡（`+42 −18`，文件列表）。 | Happy、LibreChat、Claude Changes 卡、Codex | `session.tsx` 的列表数据要先分组，`MessageView.tsx` |
| 3 | **列表行上直接批准**：等你处理的行下面展开审批区（命令一行 + 允许 / 拒绝）。设计稿里空首页的「首页预览」卡已经在等批的行上画了「批准」胶囊。 | Sozoro、Claude 早期版本 | `SessionList.tsx`、设计稿第 6 屏「换会话」 |
| 4 | **模式栏**：把现在的齿轮胶囊换成一条「代理标志 · 模型 · 强度」栏，用代理色，整条点开设置弹层；有模式以后放进同一栏。 | Sozoro、Happy | `RunOptions.tsx`、`Composer.tsx` |
| 5 | **主按钮三态**：输入框空且代理在干活时变「停止」，空闲时变语音（设计稿的「按住说话」），有字时是发送。停止要先做下面协议第 2 条。 | Happy、Orca | `Composer.tsx` |
| 6 | **键盘和列表**：用 keyboard-controller 的 `KeyboardChatScrollView` 套现有 FlatList，选 `whenAtEnd`（贴底时随键盘上移，翻看历史时不动）。现在的 `KeyboardAvoidingView` 先保留，验证有问题再换 LegendList。 | keyboard-controller 文档、Callstack 示例 | `app/session.tsx` |
| 7 | **多台电脑的列表**：配对多台以后，只有一台以上才出电脑标题，离线的保留标题写「上次在线」。设计稿里电脑页页头有多台电脑的菜单。 | Orca、Claude 设备卡片 | `SessionList.tsx`、`PairedHome.tsx` |

### 三、要改协议的（手机桥 `plugins/v3/official/mobile-bridge/src/handlers.ts` 和桌面端）

| # | 改什么 | 参考 | 现在缺什么 |
|---|---|---|---|
| 1 | **`agents.sessions` 多给几个字段**：最后一条助手消息的一行摘要、待审批数、本轮开始时间（显示「运行 4 分钟」）、未读、改动行数。 | Claude 行上的 diff 行数、设计稿「运行中 · 6 分钟」 | `SessionEntry` 只有标题、目录、灯、更新时间、远程主机 |
| 2 | **停止 / 打断**：加 `control.interrupt`；发消息时可选「排队」（这轮结束再发）或「插入」。 | Codex Queue / Steer、GitHub「Stop session」、Devin | 只有 `control.sendPrompt` |
| 3 | **切权限模式**：`control.capabilities` 返回可选模式，`sendPrompt` 或单独的方法带上模式；手机上不给 Bypass。桌面端 `agent_status/sessions.rs` 已经读得到 Claude 的 `permissionMode`。 | Claude 手机端、Happy、Sozoro | `PromptChoice` 只有 effort、model |
| 4 | **审批作用范围**：`approvals.decide` 除了 allow / deny，加「本会话都允许」；拒绝可带「换个做法」的说明（已有 message）。 | Codex、Happy、Sozoro | 只有 allow / deny |
| 5 | **结构化工具调用**：`toolUse` 现在是一段字符串；Edit / MultiEdit / apply_patch 给出 old / new 或 patch，命令给退出码和耗时，`toolResult` 截断时给一个「取完整输出」的方法。 | Open WebUI 由 `old_string` / `new_string` 生成 diff | `Block` 里只有 `input` 字符串和截断过的 `output` |
| 6 | **流式增量**：现在 `transcript.appended` 推整条消息，回答写完才出现。加增量事件后才能做逐字显示（每秒约 30 步，Orca）和「思考中…」的实时预览。 | Orca、Streamdown、enriched-markdown 的流式 | 只有整条消息 |
| 7 | **离线发送排队**：手机断线时发的消息先排队，重连后按顺序发；`sendPrompt` 要带幂等 id，防止重发两次。App 重启后排队的消息要点一下才发。 | Orca offline-sends | 没有幂等 id |
| 8 | **推送和 Live Activity**：只分「需要我操作」和「完成 / 出错」两类；人在电脑前时不推；状态只用运行中、等你、完成、失败四种，并且要准。 | Claude、GitHub、Cursor（误报 Waiting 被投诉） | 没有推送通道 |

## 来源

正文每条都带了链接，这里只列入口：

- 开源远控前端：[slopus/happy](https://github.com/slopus/happy)、[stablyai/orca](https://github.com/stablyai/orca)、[K9i-0/sozoro](https://github.com/K9i-0/sozoro)、[siteboon/claudecodeui](https://github.com/siteboon/claudecodeui)、[BloopAI/vibe-kanban](https://github.com/BloopAI/vibe-kanban)、[omnara-ai/omnara](https://github.com/omnara-ai/omnara)、[winfunc/opcode](https://github.com/winfunc/opcode)、[chenhg5/cc-connect](https://github.com/chenhg5/cc-connect)
- 开源聊天客户端：[open-webui](https://github.com/open-webui/open-webui)、[LibreChat](https://github.com/danny-avila/LibreChat)、[lobehub](https://github.com/lobehub/lobehub)、[chatbox](https://github.com/chatboxai/chatbox)、[jan](https://github.com/janhq/jan)、[ai-elements](https://github.com/vercel/ai-elements)、[streamdown](https://github.com/vercel/streamdown)、[assistant-ui](https://github.com/assistant-ui/assistant-ui)
- 闭源产品：[Claude Code mobile](https://code.claude.com/docs/en/mobile.md)、[Remote Control](https://code.claude.com/docs/en/remote-control.md)、[Claude Code on the web](https://code.claude.com/docs/en/claude-code-on-the-web.md)、[Codex 远程公告](https://openai.com/index/work-with-codex-from-anywhere/)、[Codex mobile 文档](https://learn.chatgpt.com/docs/mobile.md)、[Cursor iOS](https://cursor.com/blog/ios-mobile-app)、[GitHub Copilot on mobile](https://docs.github.com/en/copilot/how-tos/use-copilot-agents/cloud-agent/use-cloud-agent-on-mobile)、[Devin release notes](https://docs.devin.ai/release-notes/overview.md)
- RN 库：[enriched-markdown](https://github.com/software-mansion/enriched-markdown)、[react-native-marked](https://github.com/gmsgowtham/react-native-marked)、[react-native-keyboard-controller](https://github.com/kirillzyusko/react-native-keyboard-controller)、[Legend List](https://legendapp.com/open-source/list/v3/guides/)、[FlashList](https://github.com/Shopify/flash-list)、[callstackincubator/ai](https://github.com/callstackincubator/ai)
- 相关的已有调研：[island-agent-approvals.md](../agent/island-agent-approvals.md)、[orca-mobile-connection.md](../agent/orca-mobile-connection.md)
