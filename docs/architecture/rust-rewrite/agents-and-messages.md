---
status: active
last_reviewed: 2026-12-23
---

# 重写验收清单：AI 代理、消息、邮件、应用通知、提醒、防睡眠

换成纯 Rust 之后，对着这份逐条验收。以代码为准，基线是 `b49c50feb`（2026-12-23），之后到 `b2ed0c930` 的修复逐笔补过。只读了代码和提交记录，没跑程序，没在真机上看。

- 每个功能七节：做什么、设置项、用户看得到的行为、两个系统的差别、必须保住的规则、数据和接口、能搬的测试。
- 规则后面是来源提交号；`git show <提交>` 能看到当时的坏样子。写「功能提交」的，是做功能时就定下的，不是修 bug 得来的。
- 路径缩写：`kernel/` = `src/desktop/tauri/crates/fuyu-kernel/src/`，`shell/` = `src/desktop/tauri/src/`，`ui/` = `src/desktop/ui/`。
- 「不同步」指不经浮屿自己的跨设备同步。同步只带 `settings_whitelist.json` 里的键、待办、片段、收藏的剪贴板、快捷链接、市场插件的名单、配置、存储和密钥；插件自己数据目录里的文件和内置插件的配置不带。
- 待办、日历、计时、剪贴板、截图、本地接口的其余部分不在这份里。

## 目录

1. AI 代理：会话列表与状态
2. AI 代理：完成/失败/等待的提醒
3. AI 代理：钩子安装
4. AI 代理：审批与提问
5. AI 代理：用量、额度与花费
6. AI 代理：远程电脑
7. AI 代理：手机推送
8. 消息：消息页、横幅与未读
9. 消息来源：QQ、微信、其他聊天软件
10. 邮件
11. 应用通知
12. 提醒（公共队列、休息提醒、健康提醒）
13. 防睡眠

## AI 代理：会话列表与状态

### 1. 一句话做什么、从哪进

读本机各家 AI 代理自己写的会话文件（加上钩子写的状态文件），列出最近的会话和它们的状态，点一下跳回那个终端 / 编辑器 / 桌面端。

入口：岛的 Agent 页；收起条的标题、状态灯、悬停预览；托盘计数；岛内和桌面小组件「会话」；命令 `next-waiting`（默认 `Alt+Shift+W`，跳到下一个等你的会话）。

会话从哪来：

| 来源 | 说明 |
|---|---|
| 21 家内置（`kernel/agent_status/harness.rs`） | codex、claudeCode、workbuddy、antigravity、dsh、opencode、qoder、codebuddy、qwen、trae、traeCn、zcode、kimiCode、mimo、grok、copilot、droid、pi、cursor、doubao、hermes |
| 其中有状态灯的 17 家 | 没有的：opencode、mimo、doubao、hermes |
| 其中有钩子的 19 家 | 没有的：doubao、hermes |
| 通用第三方 | `agent-providers.json`，最多 64 家 |
| 插件 / 本机接口上报 | 最多 16 个来源，第 17 个回 429；来源名 1–32 位小写字母、数字、`-`；名字 40 字、标题 120、host 64、cwd 260、`taskId` 100；超长直接报错。`agent` 只收 codex、claudeCode、antigravity、dsh、opencode、pi；同时带 `host` 和 `agent` 的才进会话列表 |
| Orca 里浮屿没列出的会话 | `agentOrcaSessions`；最多 200 条 |

主要读取位置（自定义目录由 `agent-config-dirs.json` 覆盖）：
- Claude Code：`~/.claude/projects/*/*.jsonl`、登记表 `~/.claude/sessions/<pid>.json`、桌面版 `claude-code-sessions/…/local_<id>.json`（标题、模型、档位、父会话）。
- Codex：`~/.codex/state_5.sqlite`（只读，跳过归档和子代理）、`~/.codex/sessions` 最近 2 个日期目录，加库里指到的文件。
- opencode / mimo / zcode / hermes 读各自的 SQLite；workbuddy / kimiCode / grok / copilot / droid / pi 读各自会话目录；cursor 读 vscdb + 钩子 + jsonl。
- trae / traeCn / antigravity 读钩子存下的输入（保留 24 小时），antigravity 另读 `~/.gemini`；doubao 只看窗口标题和进程。

### 2. 设置项

都在 `fuyu-settings`（localStorage + 设置文件），进备份。默认值见 `ui/lib/settings/agentSettings.ts`，同步依据 `sync/settings_whitelist.json`。

| 键 | 默认 | 取值 | 跨设备同步 |
|---|---|---|---|
| `agentStatusEnabled` | true | 开关，对应内置插件 `agents` | 只在首次合并时 |
| `agentTitleEnabled` | true | 收起条显示标题 | 只在首次合并时 |
| `agentTitleMode` | changes | changes / running | 是 |
| `agentLightStyle` | mark | mark / dot | 是 |
| `agentHostDisplay` | icon | both / icon / name / off | 是 |
| `agentSessionView` | focused | focused / split / bento / projects / minimal（旧值 list→focused，cards→bento，compact→minimal） | 是 |
| `agentSessionSort` | status | status / recent / firstSeen | 是 |
| `agentSessionGroup` | computer | computer / project / status / none | 是 |
| `agentArchiveMotion` | dissolve | slide / dissolve | 是 |
| `agentCardEffects` | sparkle | off / sparkle / gradient / orbit | 是 |
| `agentSessionHours` | 24 | 1 / 2 / 6 / 24 | 是 |
| `agentHiddenProviders` | [] | 隐藏的代理 id | 是 |
| `agentHideFinished`、`agentShowElapsed`、`agentExpandChildren` | false | 开关 | 是 |
| `agentHideClosed`、`agentOrcaSessions` | true | 开关 | 是 |
| `agentShowModel`、`agentShowActivity` | true | 开关 | 是 |
| `agentEmptyStyle` | sleep | sleep / standby / recent / quota / tide / minimal | 是 |
| `autoTuckHoldAgent` | true | 有等你的会话时不自动贴边 | 是 |

单独的键：

| 键 | 内容 | 同步 | 备份 |
|---|---|---|---|
| `fuyu-agent-session-filters` | 隐藏规则，最多 50 条。文件夹规则含子目录，不分大小写和斜杠方向，支持 `*`；提示词规则看标题和最近一次提示 | 是 | 是 |
| `fuyu-agent-hidden-sessions` | 移除的会话，最多 200 | 否 | 否 |
| `fuyu-agent-seen-turns` | 看过的回合，最多 300 | 否 | 否 |
| `fuyu-agent-editor-extension-dismissed` | 不再提示装扩展，最多 20 | 否 | 否 |

### 3. 用户看得到的行为

**状态怎么定**（`session_phase` / `settle`，从上往下先中先算）

| 条件 | 状态 |
|---|---|
| 回合进行中或停在提问，但会话已退出 | completed |
| 正在压缩上下文（最多认 10 分钟） | running |
| 进行中且有「等你」通知 | waiting |
| 回合失败 | failed（原因：quota / rateLimit / network / stopped / other） |
| 进行中但 10 分钟没写文件（Codex 记录的进程还活着时不算） | stale |
| 进行中 | running |
| 停在提问或计划确认 | waiting |
| 其余 | completed |

- waiting 不会变 stale。「等你」通知要求：通知时间 + 2 秒 ≥ 会话最后写入时间；`dsh-` 开头的通知文件只要还在就一直算，最多 24 小时。
- 一轮结束后看回复结尾：`↩` = 轮到你，`⋯` = 后台还在跑，`✓` = 完成。没有标记时，回复像在问 → 轮到你；否则还有后台任务 → 后台。
- 已退出 = 有 SessionEnd 记录，或记录的进程已不在（还要核对进程开始时间）。没有记录时，Claude 看登记表，WorkBuddy 还要程序没在运行；最后写入 30 秒内不算退出。
- 总状态灯：有 failed 或 stale → 需要注意；否则有运行中 → 运行；否则空闲。隐藏的代理按空闲算。
- 上报来源 running 满 10 分钟没更新也变 stale。Orca 条目 30 分钟没更新算 stale，运行条目最长 6 小时离列。

**列表**

- 本机会话（含第三方代理和 Orca 的）合计最多 12 条（运行 / 等待在前，其余按更新时间新的在前）；远程会话另加，不占这 12 条。
- 标题：手动改名 > 代理起的标题 > 首句提示 > 文件夹名。
- 按状态排序：等你 / 失败 → 轮到你 → 运行 → stale → 完成，同级按更新时间。按状态分组：等你、运行、待看、完成。按电脑分组且只有一台本机时不显示组标题。
- 没看过的等你 / 完成 / 失败保持高亮（浮屿启动前就完成、又不是在问你的，算看过）；点它，或它的窗口到前台（每 2 秒查一次），就算看过。
- 子代理：只有本机 Claude Code、未关闭的会话，最多 12 个，30 分钟没写就不列。Claude 桌面版派生的会话挂在父会话下（只在 focused / minimal 视图）；父会话不在列表时独立成行；收起的父行显示最急的子会话。
- 归档（移除）：5 秒内可撤销；只隐藏，不删文件。`Delete` / `Backspace` 归档，方向键 / `Home` / `End` 移动，右键或 `Shift+F10` 开菜单（切到窗口、打开文件夹、复制路径、复制 ID、归档、隐藏此文件夹等）。

**各种情况**

| 情况 | 表现 |
|---|---|
| 没有会话 | 按 `agentEmptyStyle` 显示空状态 |
| 读列表出错 | 保留上一次的列表，只写日志 |
| 读状态出错 | 各家都当空闲 |
| 断网 | 本机会话只读本地文件，按代码不受影响（没在程序里核实） |
| 岛收起 | 默认（`agentTitleMode` = `changes`）只在变化时插话 4 秒：新会话、等你、完成、失败，以及到点的重复提醒；选 `running` 时一直显示最近更新的运行 / 等待 / 失败 / stale 会话标题，完成标题留 3 秒。等你时橙色脉动，完成时绿光约 2.6 秒 |
| 贴边 | 有等你的会话时不自动贴边（`autoTuckHoldAgent`） |
| 岛关掉 | 后台照常扫描；提醒改走系统通知（见下一个功能） |
| `agentStatusEnabled` 关 | 停掉扫描，列表空，不亮灯 |

**点击跳转**：先按记录的进程链找窗口，再按文件夹和标题找。只到窗口、没到标签时提示 3 秒；找不到时行内提示「没找到窗口」3 秒；VS Code 系缺扩展时提示安装。`next-waiting` 按最早等待轮流跳，算上等你、轮到你和失败的，不算已关闭的，窗口没找到就打开 Agent 页；没有等你的就弹一条「没有等你的」。

**手机 / 本机接口（要点）**

- 读：会话列表、变化监视（最多 8 个连接）、转录尾部和流。会话里的最后回复截到 120 字。
- 发消息通道：tmux、WezTerm、VS Code 桥、Claude / Codex / agy 命令行；Mac 另可走桌面端和终端（要辅助功能权限）。没有通道就只读，并给原因码。
- 正在等你的会话拒绝发消息（`SESSION_BUSY`）；运行中只有 claudeCode、codex 能插话；最长 32 KiB，含控制字符报 `BAD_TEXT`。
- 新建会话限制：间隔 30 秒，每 10 分钟 3 个，每天 20 个，同时运行 2 个（`kernel/plugin_kernel/mobile_new_session_log.rs:18-23`）。

### 4. Windows 和 Mac 不一样

| 项 | Windows | Mac |
|---|---|---|
| 豆包会话 | 有 | 没有 |
| 跳到终端标签 | 认出控制台属于哪个 Windows Terminal 窗口和标签 | AppleScript 选 Terminal / iTerm2 / Ghostty 标签 |
| 系统不让置前 | 任务栏闪烁，算找到 | 用辅助功能抬窗 |
| 手机回复到桌面端 / 终端 | 没有 | 有 |

### 5. 必须保住的规则

1. Codex 长时间思考超过 10 分钟没写文件，只要记录的进程还活着就必须一直显示运行。(a67807f84)
2. 在「等你」时退出的会话必须变成完成，不能一直等你。(8c82cec3b)
3. WorkBuddy 会话不在登记表、但程序在跑时，不能标成已退出；`WorkBuddy-app.exe`、`WorkBuddyAI-app.exe` 也要认。(7ed06b5bf、499cb015c)
4. 后台子代理没结束时，父会话这一轮不能算完成。(d44e0ac69)
5. 后台任务唤醒会话不能算新一轮：提示词和计时都不变。(1f5bf2acc)
6. `⋯` 标记超过 10 分钟且没有后台任务，或会话已关闭，必须不再显示运行。(4f52794ea)
7. Codex 的子代理和内部线程不能单独列成会话。(1c8bbb37b)
8. 归档的会话必须只在开始新一轮时回来；看过的状态重启后必须还在。(3e7c8311c)
9. 启动时就存在的会话必须当成已知，不能当新会话。(88cbbbdaf)
10. 设置里隐藏的代理不能点亮岛。(d5950d757)
11. Orca 里同一个会话只能有一张卡，等再久也不能分裂成两张；没更新的运行条目 30 分钟算 stale、6 小时离列。(6f3419f04、c80ed9b9c、60841e88c)
12. DSH 的提问文件还在时，会话必须一直是等你（文件最多认 24 小时）。(d07fab1f2)
13. 回复结尾是「同意的话…」「要的话…」这类话，必须算在问用户。(6e708dc17)
14. 提问和审批必须分开显示。(ded270164)
15. `/clear`、`/resume` 换了会话 id 后，点击仍必须跳回原窗口；Windows 不让置前时闪任务栏并算找到。(ddfcd058a)
16. 开着多个 Windows Terminal 窗口时必须跳到正确的窗口和标签；认不准时不能乱抬别的窗口。(455533b7b)
17. Claude 桌面版必须先抬窗口，再发会话链接。(57a70c738)
18. 父进程已退出时，必须还能靠环境变量找到终端。(b57c17fe2)
19. WezTerm 后台标签里的会话也必须能跳到。(cf24d8574)
20. 按标题找编辑器窗口时必须忽略 `[SSH: host]`。(b9a59f807)
21. 只有手机远控，或声明并拿到「控制电脑」授权的插件，才能给会话发消息和打断。(f2d5e68fb)
22. 全程只能有一路会话扫描，其他读者共用结果（最多 2 秒旧）。(f28eafd10)
23. Orca 会话单独列出满 2 分钟后，只能靠标题、回复、进程或会话记录和别的会话合并，不能只因同一文件夹就被新会话吞掉。(60a0134de)
24. Orca 会话等你超过 1 小时没更新，仍留在列表里，但不能再让扫描保持快速、不让电脑睡。(60a0134de)
25. 查得到 Orca 聊天 id 时，点会话必须切到那一个聊天标签，不能只把窗口提到前面。(14f474733、41c30835e) 切机器人聊天和终端标签要等 Orca 回答（最多 6 秒），它说 `ok` 才算跳到；没跳到就按「只到了窗口」提示用户，并把错误码写进 `agent-focus.log`。机器人文件夹里认不出是哪个聊天时，打开这个机器人最近有动静的那个，但照样提示「只到了窗口」；普通聊天认不出就不猜。(#2492)
26. WorkBuddy 收在托盘、没有可见窗口时，点会话必须能把它叫出来（Windows）。(cfcf7092f)
27. 点远程会话按标题和文件夹找本机窗口，不能拿会话 id 去找本机进程。(745341b34)
28. Claude 桌面版塞进记录里的系统内容不能当成标题或首句提示。(4964c4039)
29. 往终端发消息前必须先看会话状态，正在等审批或提问的一律拒绝，不能把文字和回车打进提问框。(68e4dd850)
30. Mac 上往终端粘贴前、按回车前，都要再核对一次前台窗口、标签和锁屏，不对就停。(e4b868085、351f4861f)
31. 手机发消息不能在 Mac 上弹出「自动化」授权框；没有授权就直接报原因。(80f8e050a)
32. 以 `-` 开头的消息必须原样送到，不能被命令行当成参数；以 `-` 开头的会话 id 一律拒绝。(b09d093bc)
33. 手动安装、没有被信任的插件不能读会话正文（`agents.transcript/v1`），也不能让用量强制刷新。(223aacb75、78bca6698)

### 6. 数据和对外接口

**文件**（应用数据目录）

| 文件 | 内容 |
|---|---|
| `agent-status.json`、`agent-status-pending/` | 钩子写的状态；phase 只认 idle / running / completed / failed / stale，其余（含 waiting）当 idle |
| `agent-<id>-running.flag`、`agent-<id>-running-hold.flag` | 运行标记；满 10 分钟算 stale |
| `agent-notifications/*.json`、`agent-<id>-notification.json` | 等你通知，保留一天 |
| `agent-sessions/<id>.json` | 会话开始 / 结束和进程 |
| `agent-sessions-seen.json` | 会话对应的进程，48 小时、最多 256 条 |
| `agent-orca-chats/<聊天 id>.json` | Orca 聊天对应的会话 |
| `agent-attention.json` | 看过的回合（最多 300）和归档的会话（最多 200） |
| `agent-providers.json`、`agent-config-dirs.json` | 第三方代理、自定义目录 |
| `agent-focus.log` | 跳转日志，64 KiB，不含标题正文 |

**Tauri 命令**：`get_agent_status`、`clear_agent_status`、`list_agent_sessions(windowHours?)`、`focus_agent_window`、`agent_sessions_in_front`、`adopt_agent_seen_turns`、`mark_agent_session_seen`、`report_agent_hidden_sessions`、`get_agent_host_icon`、`list_agent_effort_labels`、`get_editor_extension_states`、`install_editor_extension`。

**事件**：`agent-status-changed`、`agent-sessions-changed {windowMs}`（只在岛开着且列表有变化时发）、`agent-seen-turns-changed`、`agent-focus-window-only`、`agent-focus-not-found`、`agent-editor-extension-missing`。

**刷新节奏**

- 会话扫描：忙 1 秒（省电且岛不活动 3 秒）；闲 3 秒；连续 5 分钟不忙后 10 秒。
- 状态文件：有代理在跑、普通模式、或智能省电且岛在用时 200 毫秒；没有代理在跑时，智能省电且岛不活动、或省电且岛在用为 500 毫秒，省电且岛不活动为 1 秒。界面另有 60 秒兜底。
- Orca 列表：岛在用时忙 10 秒、闲 20 秒；不用时忙 20 秒、闲 60 秒，省电模式忙 45 秒、闲 180 秒；连续失败 3 次改 5 分钟一次。
- 读取量：尾部 256 KiB，长 Claude 回合放宽到 2 MiB；头部 4 MiB；一次最多解析 2000 个文件，等你的不受此限。

**别的程序怎么连**：本机接口 `PUT` / `DELETE /v1/agent-status/<source>`，phase 只收 idle / running / waiting / completed / failed。插件服务 `agents/v1`、`agents.control/v1`、`agents.transcript/v1`。环境变量 `FUYU_AGENT_STATUS=off` 关掉钩子上报。

### 7. 能直接搬去验收的现有测试

看过测试名和前几条，没有逐条读完，也没跑。

`tests/unit/agent/` 下（`.test.mjs`）：
- `agent-session` 收起条选哪个会话、完成标题留多久；`agent-status` 总状态灯优先级；`session-light` 状态 + 结尾标记 → 灯。
- `agent-status-groups` 状态分组、轮流跳；`agent-session-children` 子会话嵌套；`agent-interjection` 收起条插话。
- `agent-unseen` 看没看过；`agent-hidden-sessions` 归档、撤销、回来；`session-filters` 隐藏规则。

`kernel/agent_status/` 下（`.rs`）：
- `session_scan_tests` 缓存、解析上限、等你的不被挤掉；`subagents_tests` 只列还在跑的子代理。
- `orca_sessions_tests` Orca 去重、截断、上限；`failure_reason_tests` 失败原因分类。

## AI 代理：完成/失败/等待的提醒

### 1. 一句话做什么、从哪进

会话做完、失败或等你时，在岛上弹卡片、出声；岛关着时改发系统通知。

入口：自动弹出；岛上「最近提醒」栏；设置里的提醒设置和「在岛上试一下」。要不要提醒、出什么声由内核定（`kernel/agent_status/notices/`），卡片怎么显示、留多久由界面定（`ui/features/agent-status/notice/`）。

### 2. 设置项

`fuyu-settings` 里，都同步，都进备份：

| 键 | 默认 | 取值 |
|---|---|---|
| `agentAlertCompleted`、`agentAlertFailed`、`agentAlertApproval`、`agentAlertQuestion` | true | 开关（旧键 `agentAlertWaiting` = 审批或提问） |
| `agentAlertStarted` | off | everyTurn / newSession / off / hidden（老数据缺字段按 everyTurn）。off 只是不弹卡，收起条仍为新会话插话；hidden 连插话也没有 |
| `agentAlertSeconds` | 8 | 0 / 3 / 5 / 8 / 15 / 30，0 = 看过为止（老数据缺字段按 5） |
| `agentRemindSeconds` | 0 | 0 / 30 / 60 / 120 / 300，0 = 不再提醒（老数据缺字段按 60） |
| `agentNoticeYourTurnSeconds` | 10 | 0 / 10 / 15 / 30 |
| `agentNoticeFailedSeconds` | 0 | 0 / 10 / 30，0 = 看过为止 |
| `agentNoticeHoverHold` | true | 悬停时暂停倒计时 |
| `agentNoticeAfterHoverSeconds` | 3 | 1 / 2 / 3 / 5 / 8 |
| `agentNoticeHoverMaxSeconds` | 120 | 30 / 60 / 120 / 0（不限） |
| `agentNoticeStyle` | status | status / compact / wings |
| `agentNoticeNotch` | band | band / below |
| `agentNoticeStack` | peek | peek / count / wings |
| `agentNoticeMessageLines` / `HoverLines` / `CommandLines` | 6 / 24 / 3 | 4·6·8·12·0 / 12·16·24·36·0 / 1·2·3·5 |
| `agentNoticeWidth` | 480 | 360–1200 |
| `agentNoticeMaxHeight` | 0（自动） | 0 或 180–840 |
| `agentNoticeResizable`、`RememberSize`、`Markdown`、`Shortcuts` | true | 开关 |
| `agentNoticeMeta` / `Scrollbar` | hover / auto | hover·inline / auto·always |
| `agentNoticeClick` | window | window / page |
| `agentNoticeButtonOrder` | allowRight | allowRight / allowLeft |
| `agentNoticeRecentBar` / `RecentLimit` | true / 5 | 开关 / 3·5·10 |

`fuyu-agent-sounds`（进备份）：

| 字段 | 默认 | 取值 | 同步 |
|---|---|---|---|
| enabled | true | 开关 | 只在首次合并时 |
| volume | 70 | 0–100 | 可选项 |
| pack | builtin | 声音包 | 可选项 |
| events | 全开 | 逐事件开关 | 是 |
| quietWhenInFront | false | 开关 | 是 |
| quietHours | 关，22:00–08:00 | 可跨午夜；起止相同 = 不静音 | 是 |

已保存但缺字段时按旧默认：start / ack / idle 关，quietWhenInFront 开。

### 3. 用户看得到的行为

**什么时候提醒**（和上次看到的状态比）

| 变化 | 提醒 |
|---|---|
| 变成 waiting | 等待（审批、提问各有开关） |
| 变成 failed | 失败 |
| 运行 / 等待 / stale → 完成，结尾是 `↩` 或像在问 | 等待（提问） |
| 同上，结尾是 `⋯` 或还有后台任务 | 不提醒 |
| 同上，其余 | 完成 |
| 新会话、完成或失败的会话又运行 | 开始（默认关） |

- 两次查看之间整轮开始又结束，也提醒一次。启动后第一次扫描不提醒，但仍在等你且没看过的、15 秒内刚做完的会提醒（声音仍不响）。
- 重复提醒：每次等待只再提醒一次，带提醒音；只对 waiting 或明确 `↩` 的会话；看过或正在看就不提醒。

**岛开着**

- 只有岛收起，或已被提醒打开时才弹卡；用户自己展开着时不打断。不同时发系统通知。
- 页面等列表显示同一状态才弹，最多等 10 秒。
- 停留：等审批 / 提问的卡一直留到处理完；失败默认留到看过；轮到你 10 秒；完成 / 开始 8 秒。
- 叠放：等待 > 失败 > 轮到你 > 完成 > 开始，同级新的在前；同一会话的新提醒替换旧的。
- 悬停暂停倒计时，离开后至少再留 3 秒，悬停最多顶 120 秒；期间在岛上动鼠标、滚动或选字会重新计这 120 秒。
- 「看过为止」的卡，鼠标停过再离开，也在 3 秒后收起。
- 点卡片：跳到会话并关掉这张卡，最后一张关掉后岛收起。非等待卡点岛外即收。
- 收起或换页时清掉卡片，放进「最近提醒」。

**最近提醒**：旧版只在内存里，重启清空；新版随插件状态保存，插件闲置会停，只放内存里离开十分钟就没了。同一会话只留最新一条，测试提醒不进；点开回看后移除，可单条删或清空。

**其他情况**

| 情况 | 表现 |
|---|---|
| 岛关着 | 发系统通知，按钮「查看会话」，点正文或按钮跳到会话；一次超过 3 条合并成一条汇总 |
| 关岛那一刻 | 仍在等你且没看过的补发一次，同一次等待发过的不重发 |
| 会话往前走、被看过、岛打开 | 撤回系统通知 |
| 正在看那个会话 | 不弹卡、不发通知，算看过；声音默认仍响，`quietWhenInFront` 开了才不响 |
| 暂停提醒（一小时 / 到早上 / 一直）或游戏勿扰 | 不弹、不响。暂停提醒时会话也不推送手机，排队的推送一起清掉；游戏勿扰不拦手机推送。岛关着时等待 / 失败先存着，结束后补发；**岛开着时直接丢弃，不补** |
| 全屏且勿扰开 | 弹卡、系统通知和声音全静，手机推送照常 |
| 全屏且勿扰关、岛被全屏应用贴边 | 新的等待 / 失败发系统通知，每次变化一次，点击打开 Agent 页。要开着 `gameAutoTuck`，且全屏应用和岛在同一块屏幕；进全屏时已经在等的不发，暂停提醒时不发 |
| 断网 | 本机提醒不依赖网络（按代码，没在程序里核实） |

**声音**

- 同时有多个只响一个：error > approval > question > complete > compact > idle > start > ack。
- 新会话开始响 start，完成过的会话又运行响 ack；完成后 5 分钟没看响一次 idle。
- 状态变化、5 分钟没看、重复提醒三类各自挑一个声音。start 和 ack 不受 `quietWhenInFront` 影响；音量 0 不响。
- 声音包缺文件时用内置音。岛关着也响。提醒卡的种类开关不影响声音，两者各管各的。

**试一下**：等待类测试卡 30 秒自动关；岛关着时会把岛叫出来。

### 4. Windows 和 Mac 不一样

| 项 | Windows | Mac |
|---|---|---|
| `gameDoNotDisturb` 默认 | 开 | 关 |
| 点岛外收起提醒卡 | 有（卡片开着时每 40 毫秒看一次鼠标） | 没有，命令是空的（`shell/island/outside_click_unsupported.rs`） |
| 系统通知 | WinRT Toast；系统里关掉时命令返回 false | 系统通知（文档标待实测） |
| 快捷键提示 | Alt 等 | ⌃⌥ |

### 5. 必须保住的规则

1. 岛关着时也必须提醒和出声；岛开着时不能同时再发系统通知。(4b79090f4)
2. 会话往前走、被看过或岛打开后，已发的系统通知必须撤回。(4b79090f4)
3. 关岛时不能重发已经通知过的等待；一次超过 3 条必须合并。(53af01b1f)
4. 启动时不能响声、不能报「开始」、不能重复推送。(88cbbbdaf)
5. 两次查看之间整轮开始又结束，也必须提醒一次；只刷新元数据不能再提醒。(73c9cce28)
6. `⋯` 之后被后台任务唤醒，不能报「开始」也不能响。(1f5bf2acc)
7. 前台程序里有多个会话时分不清在看哪个，必须照常提醒。(4971abbb0)
8. 只有窗口标题的会话（豆包）不能报完成。(b2ff1a420)
9. 等待处理完那一刻必须撤卡；紧接着的下一次等待必须当成新的一次。(35cc8fca7)
10. 自动弹出的卡只能因为鼠标真的悬停而保持，且有上限；不能靠窗口焦点。(cd775bc84)
11. 鼠标离开卡片后不能立刻收起，至少再留设定的秒数。(655806f7b)
12. 「轮到你」的卡默认必须留 10 秒。(793408523)
13. 提醒弹出时只能显示触发它的那个会话。(a87dd0e75)
14. 提问卡必须写「等你回答」并显示问题原文。(fe03ce67c)
15. 点过提醒后那张卡必须关闭。(57a70c738)
16. 从「最近提醒」回看过的，不能再回到栏里。(a237614de)
17. 全屏应用把岛贴边、勿扰没开时，等待和失败必须发系统通知。(c3a42d035)
18. 岛关着时点「在岛上试一下」必须把岛叫出来。(d3480e73e)
19. 提问和审批必须是两种提醒，开关分开。(ded270164)
20. 岛是被提醒或审批卡自动打开的，最后一张卡处理完后必须自己收起；用户自己打开的不收。(b986a21ea)
21. 刘海形态下，会话标题插话要落到刘海下面显示，不能被刘海挡住只剩「+N」。(7fdcc0516)

### 6. 数据和对外接口

- 键：`fuyu-settings`、`fuyu-agent-sounds`、`fuyu-agent-seen-turns`。
- 文件：`notice-pause.json`（hour / morning / always）、`agent-attention.json`。
- 事件 `agent-alerts {alerts:[{kind,key,phase}]}`：内核 → 岛页。
- 事件 `agent-notification-opened`：点了全屏时的系统通知；点会话通知却找不到窗口、点额度提醒时，也用它打开 Agent 页。
- 命令 `agent_notify(tag,title,body) → bool`：tag 最多 64 字节（`[host/]provider:id`），标题 512 字节，正文 4096 字节；tag 和标题不能空，`todo:` 开头的 tag 拒收。
- 系统通知 id `agent-session:<provider>:<sessionId>`，来源 `@agents`；汇总 id `reminders:more`。
- 声音包：认 fuyu 清单，也认旧名 focusd 的清单，两个都有时用 fuyu 的。

### 7. 能直接搬去验收的现有测试

看过测试名和前几条，没有逐条读完，也没跑。

`tests/unit/agent/` 下（`.test.mjs`）：
- `agent-alerts` 哪种变化发哪种提醒；`agent-island-alerts` 等列表跟上再弹，跟不上就丢。
- `agent-notice-dwell` 停留、叠放、悬停（没传设置时回退 2 秒 / 30 秒，和设置默认 3 秒 / 120 秒不同）。
- `agent-recent-notices` 去重、上限、回看不加回；`agent-notice-settings` 25 个设置的默认和回退。
- `agent-sounds` 静音时段、设置回退、声音包清单；`front-sessions` 独占前台程序才算在看；`fullscreen-agent-alerts` 全屏时的系统通知和 tag 长度。

`kernel/agent_status/notices/` 下（`.rs`）：
- `detect_tests` 提醒判定；`watch_tests` 岛开 / 关、撤回、关岛补发、暂停和游戏；`sounds_tests` 声音选哪个、5 分钟 idle。
- `attention_tests` 看过的回合、重启保留；`toast_tests` 通知文字中英文、项目名。

## AI 代理：钩子安装

### 1. 一句话做什么，从哪里进

把浮屿的钩子写进各家 AI 代理自己的配置，代理开始、结束、等人时通知浮屿。入口：设置 → AI Agent 的连接页（每家一张卡：连接 / 修复 / 已连接、`⋯` 菜单、开关；顶上「全部连接」「全部修复」；底部「连接设置」）。

内置 21 家，19 家有钩子；豆包、Hermes 只列会话。家目录不存在的那家跳过（`absent`）。

| 代理 | 写哪个文件（括号里是能改目录的环境变量） | 岛上审批 | 回复标记写进 |
|---|---|---|---|
| Codex | `~/.codex/config.toml`（`CODEX_HOME`），`# BEGIN/END Fuyu Agent Status Hooks` 之间；装完要用户在 Codex 的 `/hooks` 里信任 | 有 | `AGENTS.md` |
| Claude Code | `~/.claude/settings.json`（`CLAUDE_CONFIG_DIR`），钩子加 `statusLine` | 有，含提问、计划 | `CLAUDE.md` |
| WorkBuddy | `~/.workbuddy`、`~/.workbuddy-ai` 的 `settings.json`（`WORKBUDDY_CONFIG_DIR`） | 有 | `CODEBUDDY.md` |
| Antigravity | `~/.gemini/config/plugins/fuyu/`（`plugin.json`、`hooks.json`）；CLI 的 `~/.gemini/antigravity-cli/settings.json` 的 `statusLine` | 只能靠官方插件 | 插件里的 `rules/AGENTS.md` |
| DSH | 浮屿家目录的 `dsh-plugin/`，加 `~/.dsh`、`~/.dsh-beta` 的 `cordis.patch.yml`（`DSH_HOME`、`DSH_DESKTOP_NEXT_HOME`；也认 DSH 桌面端自己选的家目录） | 有 | `AGENTS.md` |
| opencode | `~/.config/opencode/plugin/fuyu-island.js`（`XDG_CONFIG_HOME`） | 有，含提问 | `AGENTS.md` |
| MiMo Code | `~/.config/mimocode/plugin/fuyu-island.js`（设了 `MIMOCODE_HOME` 时是 `$MIMOCODE_HOME/config/plugin/`，否则认 `XDG_CONFIG_HOME`） | 有，含提问 | `AGENTS.md` |
| Qoder / CodeBuddy / Qwen | `~/.qoder`（`QODER_CONFIG_DIR`）、`~/.qoder-cn`（`QODERCN_CONFIG_DIR`）/ `~/.codebuddy`（`CODEBUDDY_CONFIG_DIR`）/ `~/.qwen`（`QWEN_HOME`）的 `settings.json` | 有 | `AGENTS.md` / `CODEBUDDY.md` / `QWEN.md` |
| TRAE / TRAE CN | `~/.trae/hooks.json` / `~/.trae-cn/hooks.json` | 有（PreToolUse） | 无 |
| ZCode | `~/.zcode/cli/config.json` 的 `hooks.events`，并打开 `hooks.enabled` | 有，含提问 | `AGENTS.md` |
| Kimi Code | `~/.kimi-code/config.toml`（`KIMI_CODE_HOME`），标记块 | 无 | `AGENTS.md` |
| Grok | `~/.grok/hooks/fuyu-island.json`（`GROK_HOME`） | 无 | `rules/fuyu-island.md` |
| Copilot CLI | `~/.copilot/hooks/fuyu-island.json`（`COPILOT_HOME`） | 有 | `copilot-instructions.md` |
| Droid | `~/.factory/hooks.json`，没有就写 `settings.json`（`FACTORY_HOME`） | 有（PreToolUse） | `AGENTS.md` |
| pi | `~/.pi/agent/extensions/fuyu-island.js`（`PI_CODING_AGENT_DIR`） | 仅环境变量 `FUYU_PI_APPROVAL=1` 时 | `AGENTS.md` |
| Cursor | `~/.cursor/hooks.json`，只报状态 | 无 | 无 |

### 2. 设置项

| 键 | 默认 | 取值 | 存在哪 | 同步 |
|---|---|---|---|---|
| `agentHooksAutoInstall`（自动连接新 Agent） | `true` | 开 / 关 | `fuyu-settings` | 不同步（`local`） |
| `agentHooksAutoUpdate`（自动更新旧版连接） | `true` | 开 / 关 | `fuyu-settings` | 不同步（`local`） |
| `agentHiddenProviders`（关掉的代理） | `[]` | 代理 id 列表 | `fuyu-settings` | 同步 |
| 自定义配置目录 | 空 | 绝对路径，`~` 会展开；20 家可改，豆包不行 | 浮屿家目录 `agent-config-dirs.json` | 不同步 |
| 回复状态标记开关 | 看各家提示文件里有没有标记块 | 开 / 关 | 各家提示文件本身 | 不适用 |

### 3. 用户看得到的行为

| 情形 | 表现 |
|---|---|
| 平常 | 卡片显示「已连接」；有旧版时显示「修复」；没装显示「连接」 |
| 一家都没连 | 顶上提示还没有连接任何 Agent；自动安装不动手 |
| 代理里关了浮屿插件（Antigravity） | 显示「已在 Antigravity 里关闭」，不自动重装 |
| 自动装 / 更新成功 | 出一条提醒（岛关着时走系统通知），写明哪几家、重启后生效；Codex 的条目有变时加一句：下次启动 Codex 看到「Hooks need review」时选「Trust all and continue」（`66dcd5673`）；点开进连接设置 |
| 自动装失败 | 不弹提醒；整次装不了时写日志，只有某一家失败时连日志也没有 |
| 手动装，一家失败 | 分别报「某家没连上：原因」，点「连接 / 修复」的其他家照装 |
| 关掉一张已连接的卡 | 问「只关闭」还是「关闭并断开连接」；重新打开会马上装回 |
| 断开全部连接 | 行内确认；清掉本机各家和已开启的 SSH 主机；回复标记不动 |
| 别处正在改钩子 | 最多等 30 秒，仍占用就报错 `agentHooks.busy`，什么都没改 |
| 断网 | 本机安装不受影响；SSH 主机各自报失败 |
| 岛收起 / 展开 / 贴边 / 关掉 | 安装和自动检查都在后台，和岛的形态无关（代码推断，没真机看） |

**自动检查**：启动 20 秒后第一次，之后每 10 分钟。条件：已有至少一家连接、该家没被关掉、不是开发版、家目录不是 `FUYU_HOME` 指定的。同一家同一状态，一次运行只试一次。

**为什么手动移除后不会自动装回**：没有单独的「移除过」记录。单家移除靠进了 `agentHiddenProviders`；断开全部靠「一家都没连」。因此断开全部后再手动连一家，别的没关掉的家也会被自动装上（代码推断）。

**回复状态标记**：在提示文件末尾加一段 `<!-- fuyu: reply marker v5 -->` 到 `<!-- /fuyu: reply marker -->`，让代理每次回复最后一行写 `↩`（等你）、`⋯`（后台在跑）或 `✓`（做完）。旧措辞在启动时自动换新。

**状态栏接续**：接管 Claude Code 和 Antigravity CLI 的 `statusLine.command`，先存下用量数据，再把同样的输入交给用户原来的命令，输出原样打印。以后别的工具再接管，浮屿不抢，直到用户点连接 / 修复。

### 4. Windows 和 Mac 不一样的地方

| | Windows | Mac |
|---|---|---|
| 脚本 | `fuyu-agent-running.cmd`，其余 `.ps1` | 同名 `.sh`，权限 755，LF 换行 |
| Claude Code、Codex、Cursor、CodeBuddy、WorkBuddy、Qoder、Qwen Code、Grok、TRAE 的命令 | `powershell.exe … -Command "if (Test-Path …) { & … }"`，cmd、PowerShell 5.1、PowerShell 7、Git Bash 都能跑；Qwen Code 的命令不带引号，直接写脚本路径。程序写全路径（Claude Code 的仍只写程序名） | `[ -f … ] && exec /bin/sh …` |
| 其余各家的命令 | `cmd.exe /d /s /c "if exist … (…) else exit /b 0"`，只有 cmd 能跑 | 同上 |
| Codex 两个只写标记的钩子的超时 | 5 秒 | 1 秒、2 秒 |
| 用户原状态栏命令 | 找得到 Git Bash 就用它，否则 `cmd` | `sh` |
| 状态文件锁 | 最多等 2 秒 | 最多 0.8 秒，用 perl 的 `flock` |
| 卸载程序时 | 安装包先跑 `fuyu.exe --uninstall-cleanup`，更新和覆盖安装跳过 | 没有卸载程序，要用户自己先断开、关标记再删 App |

### 新版的钩子命令怎么写

新版钩子直接调 `fuyu relay …`，不再带脚本。实测和耗时见 [M0 第 10 样](../../investigations/rust-rewrite/m0-10.md)。

- Claude Code：`shell: "bash"` 直接调。装钩子时先查有没有 Git Bash，没有就用明文写法；浮屿每次启动顺带复查。
- 其余各家（Qwen Code 除外）：明文写法，即 `…/powershell.exe -NoProfile -ExecutionPolicy Bypass -Command "if (Test-Path -LiteralPath '…') { & '…' relay … }"`。
- Qwen Code：它把命令里的双引号写成 `\"`，带双引号的命令从 cmd、PowerShell 启动时不执行。写**不带引号**的命令；路径有空格或符号时用短文件名，取不到才带引号（那时只有从 Git Bash 启动才执行）。程序被删掉时它会显示一行警告。**不要给它写 `shell` 字段**。
- 所有写法里的程序名都写全路径。

各家在 Windows 上用什么外壳跑钩子（旧版 w114 查的，2026-12-23）：

| 代理 | 外壳 | 依据 |
|---|---|---|
| Codex 0.128 起 | 默认外壳，有 PowerShell 就用 PowerShell | 源码、真跑 0.180.0 |
| CodeBuddy、WorkBuddy | Git Bash，没有才用 PowerShell | 2.191.6 真跑；WorkBuddy 桌面版没跑 |
| Qoder | Git Bash | 程序文件、官方文档，没真跑 |
| TRAE、TRAE CN | PowerShell | 官方文档，没真跑 |
| Grok CLI | PowerShell 7、5.1、Git Bash 里自动挑，`GROK_SHELL` 可改 | 1.0.116 真跑 |
| Qwen Code | 随启动方式变：Git Bash、PowerShell 或 cmd | 0.31.0 源码、真跑 |
| ZCode、Antigravity、Droid、Kimi Code | cmd | 源码或官方文档，没真跑 |

已知不行的一种：用户自己把 `GROK_SHELL` 设成 `cmd` 时，Grok 不执行钩子（旧版也一样），不管它。没查实的一种：TRAE 在外面改了钩子文件后，要不要在它里面重新启用。

### 5. 必须保住的规则

1. 安装、修复、移除必须只动浮屿自己的条目；用户和别的工具的钩子一条不少。`3a07fb56f`
2. 配置读不出来（没权限、被占用、不是 UTF-8）时必须报错并一个字不写，不能当成空文件。`3a07fb56f` `4e7d44f0c`
3. 带注释、末尾逗号的 JSON 必须能装；移除后逐字节还原；会丢注释的改动必须拒绝。`f4df1b740`
4. Codex 的 `config.toml` 必须保持原来的换行符。`684f4f27e`
5. Codex 写在标记块里的信任记录和其他表，检查时不能算过期，修复后必须还在。`91ea7c24f` `740527a47` 命令或超时变一个字，Codex 就当成没信任、跳过这个钩子，所以改了就必须告诉用户重新信任；没信任时审批留在 Codex 自己的界面里，不能放行。
6. Codex 用行内写法写的钩子必须拒绝安装，文件不动。`a72440589`
7. 移除后不能留下空文件、空文件夹；只装过浮屿内容的配置要整个删掉。`5ee3d08ac`
8. 移除 ZCode 钩子后，`hooks.enabled` 必须回到安装前的值。`33c947338`
9. 移除 DSH 时必须先改 patch、最后删 `dsh-plugin/`；还有 patch 引用它就不能删。`a72440589`
10. 移除时必须还回用户原来的状态栏命令；换过配置目录的，每个目录各还各的。`7b7761eff` `222b228c0` `e5efe91d1`
11. 所有改钩子的动作必须排队，一次一个，不能互相覆盖。`8ffedc87e` `6d8aa62a4`
12. 脚本被删或浮屿被删后，代理必须照常工作，钩子静默退出 0。`f1b65e2a3`
13. Claude Code 的钩子必须写成一整条 `command`，不用 `args`；Cursor 读到这些钩子时必须什么都不做。`65a98b59b`
14. Windows 路径里有 `%TEMP%` 字样、弯引号、`$`、反引号时钩子必须照跑。`690602ded` `f806b01c8` `b0e02411c`
15. Windows 钩子和状态栏脚本不能改动用户终端的代码页。`c26d568bc` `5dcb1c83f`
16. 几个钩子同时触发时，每一份输入都要存下，状态以最新的为准。`706f69a2d` `740d41635`
17. 上一个脚本被杀、锁没放时，下一次状态必须还能存进去。`40f0a8971`
18. 审批钩子必须每次现读端口和令牌，岛换端口后不用重装。`27285434a`
19. 开发版读不到正式版的审批端点时，不能删掉已装的审批钩子。`0a866658b`
20. 家目录来自 `FUYU_HOME` 时，不能自动改写用户的全局钩子。`760ba52d2`
21. 浮屿家目录换了位置后，钩子必须重装一次指到新位置。`cd89b76ab`
22. 代理插件在运行中被打开时，启动时那套一次性修复也要跑。`3db19a5e4`
23. 残留的旧 Cursor 审批钩子必须在启动时清掉，用户自己的条目保留。`1cd24b45d`
24. 移除 Cursor 钩子时若没有浮屿的条目，文件必须原封不动。`df7d12320`
25. 提示文件里已有旧版标记段的，启动时换成新措辞；没有标记段的不加。`aab10b221`
26. 替换配置文件失败时必须留着原文件，不能先删再换。`e6800891a`
27. 状态文件的锁拿不到时，状态必须先存进 `agent-status-pending/`，岛要能读到，脚本要在代理的超时前退出。`aba3a3605` `16decc663`
28. Mac 上锁文件打不开时必须删掉重建，不能从此一直不加锁地写。`11851c5d8`
29. Windows 钩子必须按 UTF-8 读 `agent-status.json`，中文名称不能变乱码。`0fcd4b704`
30. 移除 Codex、Kimi 钩子后，配置必须逐字节回到原样；DSH 的文件也一样。`52099de1e` `ae4d2f93b`
31. 移除时只清理空的默认文件夹，而且钩子得就装在那里；用户自己选的文件夹空了也留着。`092177cb9`

没有对应 fix 提交、但代码里就这样的：
- 代理配置文件是符号链接时拒绝写并说明指向哪里；提示文件是符号链接时写进目标，几家指向同一份只写一段，悬空链接报错。
- 换配置目录先清旧目录的钩子；清不掉时新目录照样生效，并报 `agentConfigDirs.oldHooks`。
- 写文件是原子替换，保留原权限。**不留备份副本**（`fs_write.rs` 没有备份代码）。

### 6. 数据和对外接口

- 浮屿家目录：脚本 `fuyu-agent-{running,status,session,approval}`、`fuyu-claude-statusline`、`fuyu-antigravity-statusline`；`claude-statusline.json`、`claude-statusline-{next.txt,installed,parked.json}` 和 `antigravity-` 同名一套；`agent-zcode-hooks-enabled.json`；`agent-status.json`、`agent-status-pending/`；钩子输入暂存在 `agent-notifications/`、`agent-antigravity/`、`agent-trae/`、`agent-traeCn/`、`agent-terminals/`、`agent-orca-chats/`；`agent-config-dirs.json`（`{version:1, overrides}`）；`uninstalled-hooks.json`（`{hooks, replyMarker}`）。
- 命令：`install_agent_hooks(providers, automatic?)`、`uninstall_agent_hooks(provider)`、`install_agent_status_hooks`、`uninstall_agent_status_hooks`、`get_agent_hooks_state`、`get_agent_config_dirs`、`set_agent_config_dir`、`reset_agent_config_dirs`（后两个只有设置窗口能调）、`get_reply_marker_state`、`set_reply_marker`。
- 命令行：`fuyu.exe --uninstall-cleanup [--delete-data]`。不带后者：清钩子、标记、MCP 条目和右键菜单等系统集成；原来装过钩子或标记的才留 `uninstalled-hooks.json`，重装后首次启动恢复，全部成功才删掉它，有一家失败就留到下次启动再试；恢复会装**所有**检测到的家，不只原来那几家。带后者：另删编辑器扩展、正式版凭据和家目录（自定义目录只删浮屿自己的文件）。
- 环境变量 `FUYU_AGENT_STATUS=off`：四个 `fuyu-agent-*` 脚本直接退出 0，DSH、opencode、pi 的插件也不上报；两个状态栏脚本不认它。所有脚本只读写自己所在的文件夹，没有环境变量能改到别处（0.4.2-beta.3 起）；它们按名字找程序（Windows 上找 Git、macOS 上找系统工具）时只认 `PATH` 里的完整路径（0.4.3-beta.2 起），状态栏原来的命令拿到的 `PATH` 不变；`ORCA_AGENT_SESSION_ID`、`ORCA_TERMINAL_HANDLE` 只含字母、数字、`-`、`_`（后者还可以有 `.`）时才用来命名文件。

### 7. 能直接搬去当验收的现有测试

看过文件开头和测试名，没逐行读完。Rust 的在 `kernel/agent_status/`。

| 文件 | 测什么 |
|---|---|
| `auto_hooks_tests.rs` | 哪些家该自动装 / 更新、试过不再试、开发版不动、提醒文案 |
| `tests/unit/agent/agent-hook-plan.test.mjs` | 界面侧同一套规则：没连过不装、关掉的不装、只有脚本旧时修一家 |
| `json_text_tests.rs` | 16 种排版的 JSON 加入再拿走后逐字节还原，会丢注释就拒绝 |
| `hook_config_safety_tests.rs` | 读不懂的配置不碰、BOM、换行、Codex 块里用户的内容（用临时目录） |
| `reply_marker_tests.rs` | 标记段只有一份、干净移除、跟随链接、旧版升级（用临时目录） |
| `config_dirs_tests.rs` | 覆盖 > 环境变量 > 默认、路径校验、换目录清旧钩子（用临时目录） |

`hook_lifecycle_tests.rs`、`uninstall_tests.rs`、`claude_statusline_tests.rs`、`windows_hook_scripts_tests.rs`、`mac_hook_scripts_tests.rs` 只看了测试名，覆盖上面第 7–17 条，部分要真跑脚本。

## AI 代理：审批与提问

### 1. 一句话做什么，从哪里进

代理要运行命令、改文件或提问时，岛上弹卡片，直接允许、拒绝、作答，或交回原界面。入口：卡片自动弹出；开关在设置 → AI Agent →「在岛上审批」。

| 能力 | 哪几家 |
|---|---|
| 允许 / 拒绝 | Claude Code、Codex、WorkBuddy、DSH、opencode、Qoder、CodeBuddy、Qwen、TRAE、TRAE CN、ZCode、MiMo、Copilot、Droid；pi 要 `FUYU_PI_APPROVAL=1` |
| 岛上「始终允许」、计划审阅 | 只有 Claude Code |
| 提问作答 | Claude Code、opencode、MiMo、ZCode |
| 任何支持 MCP 的代理 | 用浮屿 MCP 的 `ask_user` 提问，不需要钩子 |
| Antigravity | 主程序不拦；装官方插件 `antigravity-approval` 后只管 `run_command` |
| Cursor、Kimi Code、Grok | 不支持 |

opencode 2.x 不走钩子：浮屿轮询它的后台服务（运行时 1.5 秒，空闲 5 秒）。

### 2. 设置项

| 键 | 默认 | 取值 | 存在哪 | 同步 |
|---|---|---|---|---|
| `onIsland` | 新装 `true`；旧用户没存过为 `false` | 开 / 关 | `fuyu-agent-approval` | 同步；也进设置备份 |
| `whenInFront`（终端在前台时也弹） | 同上 | 开 / 关 | `fuyu-agent-approval` | 同步；也进设置备份 |
| `agentAlertApproval`（审批自动展开） | `true` | 开 / 关 | `fuyu-settings` | 同步 |
| `agentAlertQuestion`（提问自动展开） | `true` | 开 / 关 | `fuyu-settings` | 同步 |
| 允许提问的 MCP 调用方 | 空 | 客户端 + 目录 | `fuyu-agent-ask-callers` | 不同步，不进设置备份 |
| 手机 / 插件的审批权限 | 无 | `deny-only`、`allow-and-deny`、`allow-session-and-deny` | `approval-plugin-grants.json` | 不同步 |
| Antigravity 插件 `mode` | `turbo`（不装钩子） | `turbo`、`triage`、`strict` | 插件数据目录 `config.json` | 不同步 |
| 同上 `skipReadOnly` / `followCliRules` / `allowCloudAi` | `true` / `true` / `false` | 开 / 关 | 同上 | 不同步 |
| 同上 `allowPrefixes` | `[]` | 最多 50 条，每条 200 字 | 同上 | 不同步 |

### 3. 用户看得到的行为

| 情形 | 表现 |
|---|---|
| 平常 | 卡片显示代理、项目、命令或文件；按钮出现 0.5 秒后才能点，防误点 |
| 卡片预览 | 改动最多 80 行、每行 240 字；其他输入最多 600 字，可展开、可复制 |
| 用户正在打字 | 先不展开，每 1 秒再试 |
| 关了自动展开 | 收起的岛只亮灯和徽标，请求仍在等 |
| 多个请求 | 一次一张，写「还有 N 个」；同一会话一个接一个 |
| 2 分钟没处理 | 收回卡片，代理用自己的界面问；Antigravity 插件在「严格」下改为拒绝并写明原因 |
| 点「到终端 / 回到某应用」 | 交回，并把那边窗口切到前面 |
| 会话窗口在前台且 `whenInFront` 关 | 直接交回，不弹 |
| 游戏模式、勿扰、岛不可用 | 已经在等的卡片留 3 秒，仍不可用就交回；这期间新来的请求马上交回 |
| 在终端已答 | 卡片自动收回，显示下一个 |
| 手机处理了 | 岛上显示 4 秒回执，可「撤销授权」 |
| 岛关着 | 只有保存的设置允许、没暂停、没在游戏勿扰、有手机在线且有允许权限时才等；否则马上交回 |
| 浮屿没开 | 脚本 0.3 秒连不上就退出，代理用自己的界面 |
| 断网 | 本机审批不受影响；手机和云端 AI 用不了（代码推断） |

- **快捷键**：Ctrl+Alt+Y 允许、Ctrl+Alt+N 拒绝、Ctrl+Alt+E 交回；只在卡片可点时占用。提问卡只有 E。被别的程序占用时不弹错；和浮屿自己的快捷键重复时设置里会提示。
- **提问**：只有一个单选题时点了就答；其他要全部答完才能提交。A–I 或 1–9 选项；打的字优先于选项。
- **计划**：允许、允许并自动接受编辑、写意见退回。
- **`ask_user`**：新调用方先问「拒绝 / 允许一次 / 总是允许」，按客户端 + 目录记。默认等 300 秒，最多 600 秒，最多排 8 个。排在审批后面。
- **超时链**：岛 120 秒 < 脚本 140 秒 < 钩子 150 秒。后台的动静上报（`/claude/activity`）在 Windows 上由脚本自己限 5 秒：Claude Code 2.1.354 对 `async` 钩子不执行 `timeout`，新版也要自己限时。Antigravity 插件：AI 判断 15 秒，转发等 145 秒，钩子 150 秒；插件自己在收到请求后 138 秒内一定回话，剩不到 20 秒还没轮到的不再弹卡。
- **远程会话**：请求经 SSH 转发到本机，卡片写主机名；签名不对、时间差超过 5 分钟、没有 openssl 时留在远程终端，设置里说明原因。
- **敏感内容**：岛上卡片原样显示命令，没找到遮挡代码；只有推给手机的通知文字会脱敏。

### 4. Windows 和 Mac 不一样的地方

- 快捷键 Mac 显示 `⌃⌥Y / N / E`，按键相同。
- Windows 上正式版让位给开发版时不占快捷键；Mac 没有让位。
- 审批脚本 Windows 是 `.ps1`，Mac 是 `.sh`；协议一样。
- Antigravity 插件判断只读命令时，Windows 还要按 PowerShell 和 cmd 的读法各看一遍，任何一种读法有疑问就要问。

### 5. 必须保住的规则

**绝不自动批准**
1. 岛没给出明确的「允许」，任何代理都不能收到允许：超时、交回、退出、岛关着都一样。`b0c209b16` `0d2547732`
2. 旧 Cursor 钩子打进来必须回「询问」，不回允许，也不弹卡。`1cd24b45d`
3. 回包签名不对或没有签名时，脚本必须当作岛不在。`07c81dd6a`
4. 「始终允许」只能生效按钮上列出的那几条，只在本会话；顺带的模式、目录改动必须丢掉。`0c5409d25`
5. 手机「本会话允许」只给一小份安全清单；带通配的解释器、`sudo`、管道、隐藏字符一律不给。`67ca6e592`
6. Antigravity 插件只有确定只读的命令才静默放行；看不懂的必须问。`236fe4086` `57bf5b297`
7. 一条命令要按每种可能运行它的 shell 都读一遍，都只读才放行。`2a56e8715` `e44ad9145` `951b0146f`

**交回和收卡**
8. 没有人能回答时必须立刻交回，不能让代理白等 2 分钟。`0d2547732`
9. 只有手机在线、而提问无法整理成手机能显示的格式时，必须立刻交回。`6c35f613c`
10. 用户在终端里答过后，卡片必须马上消失。`e1a0b77aa`
11. 勿扰只闪一下（3 秒内）不能丢掉正在等的卡片。`c9273fc19`
12. Codex 设成自己审批时不能弹卡，直接交回。`3fb3ee275`
13. 主程序不能在 Antigravity 上装拦命令的钩子；连续自动执行和只读命令不受打扰。`a556510de`
14. Antigravity 的钩子放行、交回、连不上浮屿时必须输出为空并退出 0，不能输出 `{}`。`afa829e32`
15. Antigravity 的钩子等待时间必须长过「AI 判断 + 岛上等人」。`2b3d77282`

**作答**
16. 问题原文和选项原文必须一字不差写回（含首尾空格），界面上可以去空格显示。`832882166` `3359391fb`
17. 选项有说明时必须显示说明；交回按钮必须写真实的应用名。`0680b0e7f`
18. 计划卡在点击、移开焦点时不能缩放，第一次点「发送意见」就要生效。`c9273fc19`
19. 默认快捷键不能和浮屿自己的其他默认快捷键重复（交回用 E 不用 T）。`17fedcfbf`

**接口安全**
20. 审批令牌每次启动必须换新，端口不变；文件写不进去时沿用旧令牌。`0908cda6e`
21. 钩子请求必须签名；300 秒外或用过的随机数必须拒绝。`07c81dd6a` `7b2dac27f`
22. 远程主机时间差超过 5 分钟、旧钩子、签不了名，必须在设置里说清。`df13e1fe9` `0908cda6e`
23. 开发版不能占正式版的端口、不能改正式版的端点文件；两边都开时先问正式版。`f0480ff90`
24. 已退出的开发版留下的端点文件，启动时必须清掉。`b55778b51`
25. 收到畸形的分块长度不能崩溃。`17233eea5`
26. Mac 上存审批令牌的端点文件必须只有本人能读写（0600）。`20af86e13`
27. 手机插件跑在独立线程或进程里时，也要算「有手机在线」；插件停掉后才到的登记必须忽略。`79b7fda7e` `ef2d35cb3`
28. Antigravity 插件有一次删不掉钩子文件夹（文件被占用）后，设置页和审批必须还能用，不用重启浮屿。`22710a156`

### 6. 数据和对外接口

- **本机接口**：`127.0.0.1`，首选端口 47830，占用时换随机端口并保存。`agent-approval.json` 存 `{port, token}`；开发版写 `agent-approval.lane-<编号>.json`（`{port, token, pid}`）。请求体上限 4 MB。
- **路径**：`/claude/permission-request`、`/claude/ask-user-question`、`/claude/activity`、`/codex/permission-request`、`/workbuddy|qoder|codebuddy|qwen|zcode|copilot/permission-request`、`/zcode/ask-user-question`、`/dsh/permission`、`/dsh/pre-tool-use`、`/opencode|mimo/permission`、`/opencode|mimo/question`、`/pi/permission`、`/trae|traeCn|droid/pre-tool-use`、`/cursor/permission`。
- **签名头**：`X-Fuyu-Nonce`、`X-Fuyu-Time`、`X-Fuyu-Signature`（HMAC-SHA256）；远程另加 `X-Fuyu-Remote`。记住最近 4096 个随机数。旧钩子的 `Authorization: Bearer` 仍收。带 `Origin` 的拒绝。
- **回空对象或空输出 = 交回**；TRAE、TRAE CN、Droid 在用户点交回或没人能回答时回 `ask`，超时、审批没开时回 `{}`。
- **命令**：`set_agent_approval_enabled`、`agent_approval_decide`（`allow` / `deny` / `allowAlways` / `acceptEdits` / `terminal` / `answer`；`allowSession` 只有插件的决定能用）、`agent_approval_pending`、`get_plugin_approval_grants`、`set_plugin_approval_grant`、`get_plugin_approval_audit`、`set_agent_approval_hotkeys`。
- **事件**：`agent-approval-requested`、`agent-approval-closed`（原因 `decided`、`timeout`、`disconnected`、`handedBack`、`shutdown`、`answeredElsewhere`）、`agent-approval-plugin-grants-changed`、`agent-approval-hotkey`。
- **插件接口 `approvals/v1`**：手机插件靠它收请求和回决定，每 10 秒最多 5 次，记录留最近 50 条。提交审批只接受 Antigravity：每插件最多 4 个在等、每 10 秒 10 个、输入 16 KB。调高权限要先存盘成功才生效，撤销立刻生效。Antigravity 插件（0.4.6 起）在自己这边排队：同时最多提交 4 条，同一会话一次一条，被限流就每秒再试；太长的命令截成开头和结尾、写明总长再提交，判断用全文。没弹出卡片的、138 秒到了卡片还没等满 2 分钟的、等的时候插件停下或重启的，「严格」和「AI 分诊」都拒绝并写明原因；卡片等满 2 分钟没人处理的，「严格」拒绝、「AI 分诊」交回；对方先断开又还没提交的直接出队；审批关着时照旧交回。
- **提问上限**（手机 / 插件作答）：32 题、每题 32 个选项、题目 4000 字、选项 500 字、选项说明 2000 字、回答 2000 字。题目或选项超出时手机不能答，岛上照样能答。
- **`ask_user`**：`fuyu mcp` → 本机接口 `POST /v1/ask`。
- **Antigravity 插件**：装在 `~/.gemini/config/plugins/fuyu-antigravity-approval/`，停用或卸载时删掉；每次启动重写钩子文件，换端口和密钥。Windows 上钩子命令里的 `cmd.exe` 写全路径（`b2ed0c930`）；Antigravity 开新会话才读到新的。

### 7. 能直接搬去当验收的现有测试

看过文件开头和测试名，没逐行读完。Rust 的在 `kernel/agent_approval/`。

| 文件 | 测什么 |
|---|---|
| `always_allow_tests.rs` + `always_allow_cases.json` | 建议规则进、实际生效规则出的对照表，界面和内核共用 |
| `session_allow_tests.rs` | 手机「本会话允许」哪些命令给、哪些绝不给，附中英说明 |
| `question_tests.rs` | 提问整理、答案校验、原文写回 |
| `hook_auth_tests.rs` | 签名算法标准向量、过期、重放、旧令牌兼容（部分开本机端口） |
| `submit_tests.rs` | 插件提交的字段校验和限流 |
| `audience_tests.rs` | 岛开 / 关、手机在 / 不在时等还是交回（要开本机端口） |
| `tests/unit/agent/agent-approvals.test.mjs` | 卡片预览文字、新旧用户默认值、始终允许列表 |
| `tests/unit/agent/agent-questions.test.mjs` | 单选多选、打字优先、字母数字选项 |
| `tests/unit/agent/agent-asks.test.mjs` | `ask_user` 排序、按客户端 + 目录授权 |
| `tests/unit/agent/approval-shortcut.test.mjs` | 三个快捷键和两个平台的写法 |
| `tests/unit/plugin/antigravity-approval-read-only.test.mjs` | 只读命令放行表和必须询问表 |
| `tests/unit/plugin/antigravity-approval-shells.test.mjs` | 6 万轮随机命令对照各 shell 的拆词 |
| `tests/unit/plugin/antigravity-approval.test.mjs` | 允许前缀、CLI 规则、高风险判断、默认配置；一部分要真跑 node |

`tests.rs` 里的 `no_answer_from_the_island_never_lets_a_tool_run` 对应第 1 条：每一家在「没答、交回、只作答」时的回包都不含允许字样。看过全文，最该先搬。

## AI 代理：用量、额度与花费

### 1. 一句话

读出各家 AI 代理的额度、余额和花费，画在 Agent 页、收起条和悬停卡片上，快用完或已重置时提醒。入口：岛的 Agent 页；设置 → AI Agent；内置插件「用量环」(`claude-usage`) 和「会话环」(`session-ring`)，两个都默认关。

### 2. 设置项

| 键 | 默认 | 取值 | 存在哪 | 跨设备同步 |
|---|---|---|---|---|
| `claudeCode` | true | 布尔 | `claude-usage` 插件配置（plugins.yml，等于默认值不写） | 否（同步名单只收 `@作者/名字` 形式的插件 id，内置插件不进） |
| `codex` `antigravity` `glm` `kimi` `cursor` `workbuddy` `dsh` | false | 布尔 | 同上 | 否 |
| `workbuddyBalance` | true | 布尔：读 WorkBuddy 国内版的可用积分；只在关掉时写 `false`，写成别的值也算关；`plugins.yml` 里这一段读不出（写坏、写成一行、缩进认不出）时算关，存不进去时开关下面写原因 | 同上 | 否，也不随配置档走 |
| `show` | used | used / remaining | 同上 | 否 |
| `collapsedBar` / `collapsedBarThreshold` | off / 75 | off、high、always / 60、70、75、80、90 | 同上 | 否 |
| `askWhenStale` | true | 布尔：本地数字旧了去补查 | 同上 | 否 |
| `askAnthropic` | false | 布尔：定时直接查 Anthropic | 同上 | 否 |
| `proxy` / `intervalMinutes` | 空 / 5 | http 代理地址 / 5–120 | 同上 | 否 |
| `style` / `showCount` | grid / true | grid、ring、bar、signal / 布尔 | `session-ring` 插件配置 | 否 |
| `agentQuotaAlertPercent` | 80 | 0（关）/ 70 / 80 / 90 | `fuyu-settings` | 是，默认组 |
| `agentCostBudgetDaily` / `agentCostBudgetWeekly` | 0 / 0 | 0（关）–100000 整数美元 | 同上 | 是 |
| `agentShowUsage` | true | 布尔 | 同上 | 是 |
| `agentUsageHidden` / `agentHiddenProviders` | 空 | 来源列表；前者还收 `fiveHour`、`sevenDay`、`models` 三个列名 | 同上 | 是 |
| `agentUsageTightest` | false | 布尔：每家只显示最紧的一个窗口 | 同上 | 是 |
| `agentUsageLayout` | chips | strip、chips、rings、tiles、lead、ruler、table | 同上 | 是 |
| `agentUsageStyle` / `agentUsageShow` / `agentUsageReset` | number / used / tightest | number、bar、ring / used、remaining / tightest、each、off | 同上 | 是 |
| `agentUsageRingStyle` | hoverExpand | dualArc、multiArc、concentric、withNumber、hoverExpand、dockTray | 同上 | 是 |
| `fuyu-official-reset-feed` | `enabled` false；三家和三类事件都 true；`intervalMinutes` 15；`pushImmediately` true；`codexOfficialUsage` false | 间隔 5 / 15 / 30 / 60 | localStorage | 是，整键 |

各家 Key 在系统凭据里（GLM / Kimi：服务名 `com.tixxin.fuyu.plan-usage`），不进同步。

### 3. 用户看得到的行为

**各家数字从哪来**

| 来源 | 读哪里 | 缓存 / 手动最短间隔 | 超时 |
|---|---|---|---|
| Claude Code | 先看 Magpie；否则在 claude-hud 快照、浮屿状态栏快照、`~/.claude.json` 自带缓存里取最新的 | 见下 | — |
| Claude 补查 | 本机 `claude` 的 `get_usage`，不行再走 Anthropic 接口。本地数字满 30 分钟、窗口全过了重置时间或没有本地数字才查；开着 `askAnthropic` 时不走这条 | 自动 15 分钟，失败翻倍到 2 小时 / 手动 60 秒 | 30 秒 |
| Claude 定时直查 | `api.anthropic.com/api/oauth/usage` | 5–120 分钟，失败最多翻到 60 分钟（间隔设得更长就按间隔；服务器说了等多久就按它等，手动也一样）/ 60 秒 | 20 秒 |
| Codex | 本地会话日志；开了 `codexOfficialUsage` 再查官方，取较新的。`config.toml` 的 `chatgpt_base_url` 只用 https 或本机（`127.0.0.1`、`localhost`、`[::1]`）的 http 地址，没填用默认地址，填了别的地址时不查官方用量；本机 http 地址不走代理（0.4.3-beta.3 起） | 5 分钟 / 30 秒，出错等 15 分钟 | 8 秒 |
| Antigravity | 本机正在跑的语言服务；没有再问云端 | 60 秒 / 10 秒 | 本机 2 秒，云端 8 秒 |
| Cursor | 本机 `state.vscdb` 的登录，问 `api2.cursor.sh` | 5 分钟 / 60 秒 | 15 秒 |
| GLM、Kimi | 存的 Key，或 Claude 配置 / 环境变量里的 Key | 60 秒 / 10 秒 | 15 秒 |
| OpenRouter、New API、Sub2API | 用户填的 Key 和地址 | 5 分钟 / 10 秒 | 15 秒 |
| DSH | 本机凭据，问 DeepSeek 余额或平台账户 | 60 秒 / 10 秒 | 8 秒 |
| WorkBuddy 已用积分 | 只读本地日志，不联网；数字是最近 7 天用掉的积分 | 30 秒 / 2 秒 | — |
| WorkBuddy 国内版可用积分（B132，默认开） | 交给本机正在运行的 WorkBuddy 去查：`~/.workbuddy/wbipc/endpoint.json` 给的命名管道（Mac 是 Unix socket）。只查写死的 `/billing/meter/get-user-resource-summary`，结果是空的才查 `/v2/billing/meter/get-enterprise-user-usage` | 5 分钟 / 60 秒；没开、开着没连上、没登录、连不上等 60 秒，其他失败从 5 分钟翻倍到 1 小时 | 15 秒 |

- **平常**：界面每 30 秒读一次，只在页面可见时读。已用 ≥70% 变黄、≥90% 变红；选「显示剩余」时颜色仍按已用算。环外圈 5 小时、内圈 7 天（没有周限额的用月）。
- **WorkBuddy 可用积分**：只在 Agent 页打开着，或收起条用量环的悬停卡片正显示它时才查；后台和手机都不触发，手机只收到已有的结果，并和其他用量一起加密存在手机上。设置里的说明要写清：会读 WorkBuddy 留在本机的连接密钥、结果存在哪、可能不符合它的用户协议（最重可能封号甚至注销账号）。岛自己弹出的提醒卡、审批卡不算打开 Agent 页，不查；卡收起的那一下也不查。个人积分里剩余是负数的按 0 算（透支就是没有剩余，和 WorkBuddy 自己的算法一致），单位不是积分的包（例如 GB）不计入；缺字段、格式不认识才算「认不出」，不显示 0。手机在数字旁写它自己的读取时间。主数字跟着选的「已用 / 剩余」，另一个数紧跟在旁边（「3,404 可用积分 · 已用 596」；选「已用」时是 7 天已用，旁边写「可用 3,404」），没有总量时旁边写 7 天已用；只读到一个数时只写那一个；悬停卡片写可用积分、已用（共多少）和 7 天、今日已用；不限额写「不限额」。读不到时写原因，不写 0；有上次的结果就留着并写明时间，最多留 24 小时；积分数和时间存在 `workbuddy-credits.json`，重启后先显示它并写「还没刷新」，再去查，不是当天读的还写日期（B133）。找不到连接文件或通道不存在时，再看国内版的程序在不在运行（新旧程序名都认，国际版不算），在就写「开着但没连上」，不叫人去打开。选「剩余」而读不到时，主数字写「—」和原因，不拿已用积分占这个位置；选「已用」时旁边写「可用 —」。状态或停在的那一步变了才写一行 `workbuddy-credits.log`，关于页的诊断信息带上最近一行。(B133)悬停卡片写明怎么读到的、能在设置里关掉。国际版不读，只给「查看积分」。
- **过期**：数字超过 15 分钟算旧，环变灰，多一行「数据旧了」，写来源和原因。快照之后已过重置时间的窗口不再显示；全过期的那家写成「已过期」，不消失。
- **空的**：没快照时环是灰底空轨道。Cursor 没装、没登录或没数字时，环整个不出现。会话环没有会话时不出现。`agents` 插件关掉时 Claude、Codex 没数字并说明原因。
- **出错**：原因分开说（没登录、登录过期、被拒、限流、没代理、断网、接口变了等）。限流、断网、接口变了时保留上次的数字，再加一行原因。没登录、登录过期、被拒、自定义网关这几种，Antigravity、Cursor、GLM、Kimi、中转站、DSH 会清掉旧数字只写原因；Claude 一直保留。
- **断网**：本地来源照常；联网来源保留旧数字加错误。官网重置订阅保留旧快照。价格表用已下载的，没有就用内置的。
- **收起条**：`high` 只在达到阈值且数字不旧时出现，`always` 挑最紧的窗口、优先新鲜的。都没勾选时回落到 Claude Code + Codex。
- **会话环**：红 = 要你处理（含失败），黄 = 轮到你，绿 = 干活中，浅绿 = 干活中但很久没更新，灰 = 完成。看过的「等你」「轮到你」「失败」都算完成。格子最多 9 格（第 9 格是「更多」），信号条每列最多 7 根；点开进 Agent 页；悬停列出最多 3 个在等的会话。
- **额度提醒**：后台每 30 秒看一次用量，不依赖岛窗口，只覆盖 Claude、Codex、Antigravity，隐藏的代理跳过。到阈值提醒一次；降到阈值减 30 以下算重置，再提醒一次。第一次看就已过阈值的只记下；数字超过 15 分钟算旧，不拿来判断。
- **额度提前重置**：原来已用 ≥20%、离重置还有 30 分钟以上，突然降到 ≤5% 且重置时间往后移，持续 60 秒，也提醒一次。
- **窗口重置订阅（铃铛）**：重置时间过 15 秒后提醒；还没被新数字证实时说「已到预计重置时间」；超过 24 小时没机会提醒就作废。
- **个人重置卡**：到期前 72 / 24 / 1 小时提醒，只提最近的一档。
- **官网重置订阅**：默认关。第一次只记基线不提醒；只提 7 天内的公告；预告在前 60 / 30 分钟提；官网发的重置卡在到期前 72 / 24 / 1 小时也提；存疑的标「疑似：」。失败等 2 分钟起翻倍到 60 分钟；手动最短 60 秒。
- **花费**：Claude 和 Codex 的本地日志按公开单价估算，美元；分 5 小时块、今天（本地零点起）、本周（周一零点起）。没单价的模型列名字、不算钱。
- **预算**：Claude + Codex 合计超过时提醒一次；同一天 / 同一周、同一预算值在一次运行里不重复；不推手机。
- **Token 历史**：按本地日期存 400 天，热力图 53 周；最多每 10 分钟扫一次。

### 4. Windows 和 Mac 不一样

| | Windows | Mac |
|---|---|---|
| Claude 登录 | 只读 `~/.claude/.credentials.json` | 同样读文件；只有开了 `askAnthropic` 才读钥匙串，一次读失败就不再读，直到重开开关 |
| 系统代理 | 注册表 | `scutil --proxy` |
| Cursor 加密登录 | 用 Cursor 的 Local State 密钥解 | 用钥匙串 `Cursor Safe Storage` 解 |
| 凭据长度 | 单条 2560 字节上限，中转站 Key 要分片 | 无此上限，同样分片 |

### 5. 必须保住的规则

1. 查用量时绝不刷新、改写别家的登录；过期就说过期，等它自己的程序续。只有用户自己填在浮屿里的 Sub2API refresh token 例外：遇 401 会换新并写回浮屿的凭据。`353b4f753`
2. 只装 Claude 桌面端、没装命令行时，也必须能通过它自带的 Claude Code 查到新用量。`353b4f753`
3. 替用户问 Claude Code 用量时，必须关掉它的钩子，不能在岛上多出一个会话。`353b4f753`
4. 「旧了去补查」绝不弹 Mac 钥匙串授权框。`0e750f067`
5. 没有代理时，直接查 Anthropic 必须停下并报「没代理」，且连登录令牌都不读。`0e750f067`
6. 没登录和连不上必须是两种说法；重新登录后立刻重查，不等退避时间。`dd21e69fb`
7. 正在查的时候又点刷新，必须等同一次的答案，不能发第二次。`0404590e6`
8. 手动刷新要跳过长退避，但仍守 1 分钟下限，并告诉用户还剩几秒。`0404590e6`
9. 中途放弃的一次查询不能让下一次白等，且只能撤回它自己记下的时间。`4811117a0` `6da27e544`
10. 旧数字只写一行：多旧 + 为什么；快照后已重置的窗口不再显示旧百分比。`26fac14b5`
11. 换 Key 或删 Key 后立刻生效，不能再显示上一个账号的余额。`f982c4b00` `66e8a67c4`
12. 没填 Key 的来源不能每次刷新都去翻凭据（「没有」要记 5 分钟）。`66e8a67c4`
13. 钱包余额截断到 2 位小数，不四舍五入，不能显示得比实际多。`6726d1df3`
14. 只有勾选的来源才在收起条占位置。`3060b5110`
15. Antigravity 用光的窗口显示 100%，不能消失；停用或过期的额度桶不算。`ecbcdefa9`
16. Antigravity 2.35 起从它的 daemon 文件找服务，过时的文件要跳过。`f801e5154`
17. Antigravity 的 Gemini 和 Claude / GPT 两组额度分开标名，不能混成一条。`f864085fd`
18. DSH 换到第三方模型后仍显示官方余额；自定义网关绝不去查。`8f8db6dc5`
19. Mac 上能读系统代理；查不到时把原因写给用户。`5f59e472f`
20. 归档的 Codex 会话（含 `.zst`）要算进花费。`ecd8976d8`
21. 单行超过 32 MiB 的日志只跳过那一行，其余照算；同一会话在两处只算一次。`1b6c50048`
22. 用量环在浅色和深色下都看得清。`d04966027`（只核对了提交和颜色变量，没实际看画面）
23. 把用量环或用量栏的来源全部关掉后，必须还留着能重新打开的地方。`011325393`
24. WorkBuddy 可用积分：不读、不解登录令牌；两个查询地址写死，页面和插件都传不进地址；握手用的 `ticket` 不进日志、不给页面、不落盘。存到本机的只有积分数、是否不限额和时间，不存套餐名、分组小计和账号。(B132、B133)
25. WorkBuddy 可用积分：发任何东西之前先确认管道另一头是当前用户的进程，再验过对方的证明才发自己的；认不出就停。(B132)
26. WorkBuddy 可用积分：没有国内版会话记录的电脑完全不连；关掉开关立刻断开、清掉内存里的结果并删掉 `workbuddy-credits.json`；`plugins.yml` 还没读出来时只是不用，不删那份文件；`plugins.yml` 还没读出来、这一段读不出，或文件里没有这一项而 `builtin-switches.json` 记着「关」（恢复了旧备份、退回旧版再升上来）时，都不能当成默认开去连，设置里也显示成关。(B132)

### 6. 数据和对外接口

- 数据目录文件：`agent-quota-state.json`（已提醒过的重置卡，≤200）、`quota-reset-subs.json`、`reset-feed-state.json`（≤500 个 id）、`agent-prices.json`（每 24 小时更新，失败 1 小时后再试）、`agent-token-history.json`（≤2 MiB、≤2000 条文件记录）。额度 / 预算「已提醒」只在内存：重启后额度先静默记一次，预算仍超就再提醒一次。
- 只读别家：`~/.claude/projects`、`~/.config/claude/projects`、`CLAUDE_CONFIG_DIR`、Codex 的 `sessions` 与 `archived_sessions`、`~/.gemini/antigravity*/daemon`、Cursor `state.vscdb`、`.dsh*`、`~/.workbuddy*`。
- 命令：`refresh_claude_usage`（返回 null 或剩余秒数）、`get_agent_usage`、`get_codex_usage`、`get_antigravity_usage`、`get_cursor_usage`、`get_plan_usage`、`get_hover_usage`、`get_workbuddy_balance`（只收 `refresh`）、`set_plan_key`、`has_plan_key`、`get_plan_key`、`has_plan_config_key`、`set_relay_key`、`get_relay_key`、`get_agent_cost`、`get_agent_token_history`、`get_quota_reset_subs`、`set_quota_reset_subs`、`get_official_reset_feed`、`check_official_reset_feed`、`get_agent_tide`。
- 事件：`quota-reset-subs-changed`、`official-reset-feed-updated`、`agent-tide-updated`。
- 插件服务 `agents/v1` 的 `usage({ refresh? })` → `claude`、`codex`、`extra`、`prefs`；会话环用 `sessions()`。
- 提醒 id 前缀 `agent-quota:`、`agent-reset:`；点提醒进 Agent 页，官网重置只开 https 链接。
- 官网重置来源：`allresets.com`，备用 `didcodexreset.com`、`agyreset.com`、`claude-reset.com`。

### 7. 能直接搬的测试

| 文件 | 测什么 |
|---|---|
| `kernel/agent_status/quota/alerts_tests.rs` | 额度、预算、重置卡、订阅各提醒一次；免打扰；只开 https |
| `kernel/claude_usage/cli_tests.rs` | 补查的等待、合并、放弃、换登录（末尾一条连真 Claude，默认跳过） |
| `kernel/claude_usage/tests.rs` | 接口回答解析、状态码对应错误、代理挑选顺序 |
| `kernel/claude_usage/antigravity_tests.rs` | 额度桶解析、用光和停用的处理 |
| `kernel/claude_usage/relay_tests.rs` | 三种中转站余额解析、长 Key 分片 |
| `kernel/agent_status/cost/tests.rs` | 单价、去重、5 小时块、日 / 周边界（一条读真日志，默认跳过） |
| `kernel/agent_status/token_history/tests.rs` | 跨零点分天、删日志不丢过去、上限 |
| `kernel/reset_feed/tests.rs` | 多来源去重、第一次静默、预告只提一次 |
| `tests/unit/agent/claude-usage.test.mjs`、`claude-usage-compact-bar.test.mjs` | 环颜色、过期、收起条何时出现（引用 `ui/` 的纯函数） |
| `tests/unit/agent/session-ring.test.mjs` | 会话灯到环颜色、格子和信号条规则 |

## AI 代理：远程电脑

### 1. 一句话

经 SSH 看别的电脑上的 AI 会话并在岛上审批；把本机代理借给远程（`ssh-tunnel`）；用 cc-connect 把代理接到 Telegram / Discord / 飞书（`cc-connect`）。入口：设置 → AI Agent 的 SSH 远程页和「提醒」里的 cc-connect 一节。两个插件默认关。

### 2. 设置项

| 键 | 默认 | 取值 | 存在哪 | 跨设备同步 |
|---|---|---|---|---|
| 打开的主机 | 空 | ≤8 台 | 数据目录 `agent-remote-hosts.json` 的 `hosts` | 否（不在同步名单里） |
| 自己加的主机 | 空 | ≤16 台；名字 1–64 个 `[A-Za-z0-9._@-]`，不以 `-` 开头、不能全是点；端口 1–65535 | 同文件 `custom` | 否 |
| `ssh-tunnel.localProxy` | auto | auto、clash-verge、v2rayn、custom | 插件配置 | 否 |
| `ssh-tunnel.customPort` | 7897 | 1–65535 | 插件配置 | 否 |
| 每台隧道 | 关 | 远程端口 1024–65535，≤32 台 | `ssh-tunnels.json` 的 `hosts` | 否 |
| `cc-connect.path` / `run` | 空（自动找）/ false | 程序路径 / 布尔 | 插件配置 | 否 |
| `fuyu-cc-connect-remote-paths` | 空 | ≤20 台的程序路径 | localStorage | 否（不在同步名单里） |

### 3. 用户看得到的行为

**SSH 主机**
- 候选 = `~/.ssh/config` 里不带通配符的 Host + 自己加的。同名再加就是替换；有空位时加完自动打开。只有自己加的能删。
- 每台一条长连接，每 3 秒取一次，出错后 60 秒再连。连不上的 10 秒超时；连着但没回应约 15 秒断开。不弹密码框，只能用免密登录。
- 会话和本机的排在一起，标出主机名。设置行显示状态点、上次取到的时间、会话数；出错显示原因。没有主机时给空提示。
- 断网：保留已镜像的会话，状态点变红。关掉 `agents` 插件：断开全部连接。岛收起、关掉不影响后台取数。
- **钩子**：点「安装 / 修复」才往已打开的主机写，各台并行、各报各的错。
- **审批**：远程钩子经连接反向转发到本机审批口，卡片标出主机名。任何一步失败，审批留在远程终端里问，不替用户决定。审批钩子最多等 145 秒（钩子时限 150 秒）。
- 审批用不了时说明原因：缺 openssl、钩子过旧、时钟差 5 分钟以上、本机审批口没开。
- 用户自己的 SSH 配置让转发失败时，退回只看会话、不能审批。
- **关掉或删掉主机只断开**，不清远程钩子，也不删本机镜像。远程钩子只由「移除钩子」清理，且只清当时打开着的主机。

**SSH 隧道**
- 自动找本机代理：Clash Verge 设置 → 正在跑的 v2rayN → 系统代理（只认本机地址）→ 7897 → 10808，取第一个在监听的；每 15 秒复查，端口变了重连。
- 打开前先查远程端口：被占或查不出来时问用户。状态：关、连接中、已连接、端口被占、出错。
- 断了按 5、10、20… 最多 120 秒重试，稳定 60 秒后归零。远程只在回环地址监听。给一行可复制的 `export …`。
- 关掉保留端口；清空端口删掉这台的记录。关插件或退出时结束 ssh。

**cc-connect**
- 找程序：设置里的路径 → 正在跑的 → PATH → 浮屿下载的 → 常见位置。没有就下载固定的 v1.5.5，核对写死的 sha256。
- 由岛启动时：别处已在跑就只标「外部运行」；没配置就等，每 15 秒看一次；崩溃按 5→120 秒重启；最后一行日志当原因显示。岛退出时一起结束。
- 加机器人：Telegram / Discord 填 token 并指定谁能用；飞书扫二维码，同时只能一个。微信列着但不能用。
- 远程能装、加项目、扫码、重启。远程填 token 加项目后不会自动重启，飞书扫码成功后会自动重启；本机由岛启动时，两种都会自动重启。
- 那台主机的 SSH 隧道开着时，远程 cc-connect 重启和扫码都带上隧道的代理。
- 设置里的程序路径填网络路径（`\\服务器\…`）一律拒绝（`fca03c494`）。

### 4. Windows 和 Mac 不一样

- 三块功能两边都有。cc-connect 包：Windows 是 zip，Mac 是 tar.gz。
- 跟着岛一起结束：Windows 用作业对象，Mac 用进程组。
- 系统代理：Windows 注册表，Mac `scutil`。
- cc-connect 可信检查：Mac 看程序、各级文件夹和路上每个链接的属主与权限；Windows 看程序的真实位置（链接解开后）是否在 `%USERPROFILE%`、`%LOCALAPPDATA%`、`%APPDATA%` 或 Program Files（含 x86）里面，不看属主和权限；链接在外、真身在内时改跑真身。浮屿自己下载的不查。

### 5. 必须保住的规则

1. 主机名单或隧道名单读不出时，绝不用新内容覆盖，要报错并原样保留。`4f4ad4c51`
2. 两次保存撞在一起（如同时开两条隧道），两处改动都要在。`2167e4dae`
3. 远程会话文件变了以后，会话不能从列表里消失。`e18a90dd6`
4. 用户 SSH 配置里的转发等选项让连接失败时，会话仍要能看。`7f4cee3b6`
5. 审批令牌不写进远程 `settings.json`，端口文件只有本人能读。`7f4cee3b6`
6. 远程审批请求必须签名，令牌不出现在命令行或请求里；回答没有正确签名就不转给代理。`7b2dac27f`
7. 令牌每次启动都换新；不会签名的旧钩子要在那台主机的行里提示重装。`0908cda6e`
8. 远程时钟差 5 分钟以上要直说，下一次正常请求后自动消掉提示；只有签名正确的请求能触发它。`df13e1fe9`
9. 装钩子要保留用户自己的钩子，重复安装不重复写；链接文件和读不懂的 JSON 不改，要报错。`2bcd73895`（功能提交）
10. 隧道断开后显示真正的原因，不能是传输统计。`6edd08e34`
11. 检查端口期间关掉开关，检查回来后不能又自己打开。`866390122`
12. 两台主机的端口提问互不顶掉；端口填错时也关得掉开关。`866390122`
13. 已有更新的 cc-connect 时绝不换成旧版，本机和远程都一样。`28c5de6b4`
14. 远程重启 cc-connect 不能改变用户自己的文件权限习惯。`28c5de6b4`
15. 自动找到的 cc-connect 若别人能改（Windows 上是不在上面几个文件夹里），就跳过；只剩这种时说出位置。用户自己填的路径照用。`fca03c494` `803e405f2`
16. 下载的包校验不对就拒绝，不留文件。`28c5de6b4`
17. 用记事本存过（带 BOM）的配置，也要认出第一个项目、查到重名。`615e56558`
18. 飞书应用已建好的那一刻点取消，要保留它的密钥，不能还原旧配置。`d4300a53d`
19. 机器人必须指定谁能用，空和 `*` 都不收。`1e9541da9`（功能提交）
20. 远程配置在读和写之间被改过，就什么都不写并说明。`582bf3187`（功能提交）
21. 读远程状态只传回节标题和 `name` / `type` 行，机器人 token 不离开那台电脑。`456bb2155`
22. 新机器人的工作文件夹必须是空的 `cc-connect/work` 或用户指定的，不能默认用用户的家目录。`23d6d6389`
23. SSH 设置里的路径带空格（Windows 用户名、密钥文件、1Password 的 agent）也要连得上：浮屿从 `ssh -G` 的输出生成 `ssh/*.conf`，带空格的值要加引号，已知主机那一行有几个路径，要逐个加；不带空格的照原样写。`74994691e`

### 6. 数据和对外接口

- 本机：`agent-remote-hosts.json`、`remote-sessions/<主机>/`（镜像：会话记录取末尾 256 KiB 加开头 40 行，不到 256 KiB 的整份取；`.json`、`.db`、`.pbtxt` 整份取，超过 512 KiB 的跳过）、`ssh/<主机>.conf`、`ssh/tunnel-<主机>.conf`、`ssh-tunnels.json`（`{ hosts: [{ host, enabled, remotePort }] }`）、`cc-connect/<版本>/`、`cc-connect/cc-connect.log`。
- 远程：`~/.fuyu/agent-notifications/*.json`、`~/.fuyu/approval-port`（`<远程端口> <本机端口> <节点名> <令牌>`，0600，断开即删）、`~/.fuyu/fuyu-agent-remote-approval.sh`、`~/.claude/settings.json` 里浮屿的钩子条目；装了 Antigravity CLI 的还有它的钩子和 `~/.fuyu/agent-antigravity/`。远程要有 GNU `stat` 才能读会话，要有 `openssl` 和 `curl` 才能审批。
- 审批请求头：`X-Fuyu-Remote`、`X-Fuyu-Nonce`、`X-Fuyu-Time`、`X-Fuyu-Signature`（HMAC-SHA256）。
- cc-connect：`~/.cc-connect/config.toml`，改前备份 `config.toml.bak-fuyu-<时间>`，本机留 2 份，远程的不清。
- 主机命令：`list_ssh_hosts`、`get_agent_remote_hosts`（每台含 `approvalError`）、`set_agent_remote_hosts`、`get_agent_custom_hosts`、`add_agent_remote_host`、`remove_agent_remote_host`、`refresh_agent_remote_hosts`。
- 隧道命令：`get_ssh_tunnels`、`get_ssh_tunnel_proxy`、`set_ssh_tunnel`、`check_ssh_tunnel_port`。
- cc-connect 命令：`get_cc_connect_status`、`send_cc_connect_message`、`install_cc_connect`、`check_cc_connect_bot`、`detect_cc_connect_agents`、`add_cc_connect_project`、`get_` / `cancel_cc_connect_feishu_setup`；远程版 `get_cc_connect_remote_status`、`send_cc_connect_remote_message`、`install_cc_connect_remote`、`add_cc_connect_remote_project`、`restart_cc_connect_remote`、`start_` / `get_` / `cancel_cc_connect_remote_feishu_setup`。
- 窗口服务 `cc-connect/v1`：`targets({ host })`、`send({ host, project, key, text })`。
- 错误码：`remoteHosts.*`、`sshTunnel.*`、`ccConnect.*`。

### 7. 能直接搬的测试

| 文件 | 测什么 |
|---|---|
| `kernel/agent_status/remote_hosts.rs`、`remote_sessions.rs`、`remote_setup.rs` 内联测试 | 主机名单规则；镜像增删；钩子只装一份、保留用户的 |
| `kernel/agent_status/remote_approval_tests.rs` | 远程脚本签名、验回签、缺 openssl（只在非 Windows 跑，要 `sh`） |
| `kernel/ssh_tunnel/tests.rs` | 找本机代理、名单保存、ssh 输出判断、端口解析、重试间隔 |
| `kernel/cc_connect/install/tests.rs` | 校验不对就拒绝、不装旧版（有一条要真下载） |
| `kernel/cc_connect/config_file.rs` 内联测试 | 项目检查、写入内容、备份、BOM |
| `tests/unit/agent/ssh-tunnel.test.mjs` | 端口输入、export 行、默认值 |
| `tests/unit/agent/remote-approval-text.test.mjs` | 三种审批故障的说法 |

## AI 代理：手机推送

### 1. 一句话

人不在电脑前时，把「等你、完成、失败、额度」推到手机。入口：设置 → AI Agent → 提醒。实际有两套，互不相干：

- **推送设置**（`fuyu-agent-push`）：通道只有 **Bark** 和 **cc-connect 聊天**。代码里没有 ntfy。
- **手机 App 锁屏提醒**：由官方插件「手机远控」(`mobile-bridge`) 发，设置在手机上。

### 2. 设置项

| 键 | 默认 | 取值 | 存在哪 | 跨设备同步 |
|---|---|---|---|---|
| `enabled` | false | 布尔 | localStorage `fuyu-agent-push` | 可选组 `agentPushDelivery` |
| `channel` | bark | bark / ccConnect | 同上 | 可选组 |
| `server` | 空 = `https://api.day.app` | http(s)，≤200 字符 | 同上 | 不同步 |
| `events.waiting` / `completed` / `failed` | true | 布尔 | 同上 | 是 |
| `events.quotaLow` / `quotaReset` / `officialReset` | false / true / true | 布尔 | 同上 | 是 |
| `awayMinutes` | 5 | 0（总是推）/ 2 / 5 / 10 | 同上 | 是 |
| `titleOnly` | false | 布尔，只管聊天通道 | 同上 | 是 |
| `mutedHosts` | 空 | ≤20 台 | 同上 | 不同步 |
| `ccConnect` | 空 | 每台 `{ chats ≤20, viaLocal }`，≤20 台 | 同上 | 不同步 |
| Bark 设备 Key | 无 | ≤128 个 `[A-Za-z0-9_-]`，可粘贴 App 里的整条网址 | 系统凭据 `com.tixxin.fuyu.bark` / `device-key` | 不同步 |
| 手机 App 提醒 | 开，但要用户点过「打开提醒」才生效 | 四类各自开关、单会话静音 ≤200、隐藏正文（默认关） | 手机 `fuyu.push.v1` | 手机本地；分类和静音发给配对的电脑 |
| `pushGatewayUrl` / `pushMode` | 空 / custom | https，或本机 http / off、custom、hosted | `mobile-bridge` 插件数据目录 `config.json` | 不同步 |

### 3. 用户看得到的行为

**Bark 和聊天**
- 总开关关着时，其余选项都不显示。
- 会话变成等你、完成、失败时排队，满足三条才发：这条还没看过；会话还停在那个状态；人离开了（锁屏，或没动键鼠达到设定分钟，或查不到空闲时间）。`awayMinutes` 是 0 就不看人在不在。
- 人在电脑前：不推，先留着；看过或会话往下走了就丢掉。
- 同一会话新的替换旧的；一次最多发最新 3 条，再旧的丢掉。开始干活从不推。
- 关掉推送或暂停提醒，排队的全清。静音的电脑不推。不依赖岛展开、收起或贴边。
- **Bark 只写要点**：标题是会话标题，正文只说发生了什么，不带对话内容。每段最多 300 字。
- **聊天写得更全**：标题 + 问题、工具或最后一条消息，正文最多 600 字（Discord 3500 字）；开了「只推标题」就没有正文。会话走它所在电脑自己的机器人、且项目是同种代理（Claude Code 或 Codex）时，会附 `/cd`、`/switch` 接管命令。
- 远程电脑的会话走它自己的机器人；没设过的借本机聊天，不附接管命令。
- **失败不重试**：Bark 10 秒超时，失败只记日志，不提示用户。测试按钮会直接显示错误。
- cc-connect 插件关着时，设置里说明，推送不发。
- 额度类也看人在不在，但人在电脑前时直接丢掉，不留着等，也不受「暂停提醒」影响；官网重置、铃铛订阅的窗口重置和个人重置卡到期，在 `pushImmediately` 开着时立即推。预算提醒不推。

**手机 App 锁屏提醒**
- 四类：要审批、等你回复、做完、出错（含额度用到 100%）。标题「电脑名 · 会话或代理 + 状态」，正文最多 240 字。
- **看的是手机，不是电脑**：手机 App 在前台、正看着这条会话（或没说在看哪条）时不推；人坐在电脑前照样推。
- 会话类先等 1.5 秒合并；同一会话 15 秒内再来的只静默更新。
- 审批处理完后，手机上那条换成「这条审批已处理」。App 在前台时来的审批，切到后台且仍在等才补发一次。
- 失败最多试 3 次（隔 2 秒、10 秒；限流按服务器说的等，最多 60 秒），5 分钟后放弃。手机令牌失效就删登记。
- 没填推送网关时不登记、不发，并告诉手机原因。官方网关地址在代码里现在是空的。
- 手机上另有「实时活动」（每台电脑一份）和安卓「保持连接」（默认开）。

### 4. Windows 和 Mac 不一样

- 空闲时间和锁屏状态两边都支持，读法不同。凭据：Windows 凭据管理器 / Mac 钥匙串。
- 手机端：安卓锁屏自动只显示通用文案，解锁后看全文；iOS 靠系统的「显示预览」设置。

### 5. 必须保住的规则

1. 人在电脑前时，会话推送一律先不发；离开后只发一次。`c1c15e7c6`
2. 等人离开期间，会话看过了或状态变了，就不再推。`c1c15e7c6`
3. Bark 设备 Key 只存系统凭据，界面只能知道「有没有」，拿不回原文。`92fc104a5`
4. 发到聊天的标题和正文都要把密钥打码，接管命令保持原样。`5312c6b9a` `b74e2b4d7`
5. 开了「只推标题」，聊天里不能出现任何会话内容。`5312c6b9a`
6. 每台电脑的会话走它自己的机器人。`f0aac98b5`
7. 没设过推送的远程电脑，要借本机的聊天推，不能静默不推。`456bb2155`
8. cc-connect 自己跑出来的会话不能再推回同一个聊天。`c1c15e7c6`（功能提交；现在由 `shell/agent_status/notices/push.rs` 拦：会话记录的 `entrypoint` 是 `sdk-cli` 就不发。只拦聊天通道，只认 Claude Code 会话）
9. 推送由后台决定，岛窗口关着也要能推。`4b79090f4`
10. 手机上静音一条会话，不能压掉它的审批提醒。`775c00aa3`
11. AI 提问时锁屏直接显示问题，不能显示 `AskUserQuestion`。`caa5aac3a`
12. 锁屏标题用代理的显示名，不能露出内部代号。`1e5e647db`
13. 手机推送里的常见密钥、令牌、网址口令要打码，App 内看全文不受影响。`14fa327d0`
14. 安卓锁屏上不显示解密后的正文。`29347068b`
15. 全新安装的手机 App，用户点「打开提醒」之前不能登记推送。`dcbf3556a`
16. 安卓「保持连接」刚打开后的第一条审批也要提醒。`4c3f08977`
17. 推送内容端到端加密，网关只看到密文。`a2f62e0b2`（功能提交）
18. 有没有锁屏必须每次现问系统，不能靠别的窗口记下的标记。`c2dd260f0`
19. 配对名单 `devices.json` 读不出时，不能换电脑编号，也不能写空名单，不然所有手机要重新配对、重新允许新建会话；只有文件不存在才算第一次用。等的时候直连口照样应答，握手一律用原因 `records-unreadable` 拒绝，手机显示暂时读不了配对记录并接着试，不能说成「已被移除」；旧手机 App 显示一般的连不上，走中转的只看到电脑没应答。`37340b982`
20. 直连端口打不开、启动失败时，已经建好的推送和用量检查要一起停掉，不然每失败一次就多一套，还拿着旧的手机名单。`f65917399`
21. 手机上的锁屏提醒说明，安卓写「锁屏和通知」，不提灵动岛；系统字体调到最大时，审批数字角标不能被切掉（最多放大到 1.3 倍）。`f8b0372dc`

### 6. 数据和对外接口

- 键 `fuyu-agent-push`，进设置备份；旧格式的单个 cc-connect 项目读成本机的。
- 命令：`has_bark_key`、`save_bark_key`、`delete_bark_key`、`send_bark_push`、`get_user_idle_seconds`、`is_session_locked`、`get_agent_push_detail`。
- Bark 请求：`POST {server}/push`，JSON `device_key`、`title`、`body`、`group: "Fuyu"`，走应用代理。错误码 `bark.noKey`、`bark.key`、`bark.server`、`bark.scheme`、`bark.unreachable`、`bark.unknownKey`、`bark.status`。
- 聊天经窗口服务 / 后台 `cc-connect` 发送。
- 手机 App：RPC `push.register`、`push.unregister`、`push.setPrefs`、`push.presence`、`push.status`、`push.liveToken`、`push.liveOrder`；网关 `POST /v1/wake`，有效期 3600 秒，请求带 HMAC。登记存在配对设备列表里，只存网关给的凭证，不存手机令牌原文。

### 7. 能直接搬的测试

| 文件 | 测什么 |
|---|---|
| `kernel/agent_status/notices/push_tests.rs` | 等人离开、只发一次、最新三条、打码、只推标题、走哪台的机器人 |
| `kernel/phone_push/mod.rs` 内联测试 | 服务器地址、Key 从网址里取、截到 300 字 |
| `tests/unit/agent/agent-push.test.mjs` | 默认值、坏数据读法、旧格式迁移 |
| `tests/unit/mobile/mobile-push-desktop-parts.test.mjs` | 重试和积压上限、网关地址、签名、标题和提问正文 |
| `tests/unit/mobile/mobile-push-desktop.test.mjs` | 审批只推一次、处理后替换、前台不推（要起假的 APNs 和中继） |
| `tests/unit/mobile/mobile-push-categories-security.test.mjs` | 四类开关、静音、合并、审批不受静音影响（同样要假中继；只看了用例名和开头） |

## 消息：消息页、横幅与未读

### 1. 做什么，从哪里进

把 QQ、微信、8 款聊天软件和邮件的新消息合到岛上：先弹提醒，再在消息页里看、复制、清掉、点开原应用。

- 岛上消息页：页面 id `qq`（旧的 `wechat` 仍认）。页头铃铛按钮有未读时带点；点铃铛先开有未读的来源，顺序 QQ → 微信 → 其他聊天软件。
- 收起条：新消息预览；可另加「未读」项（默认不显示）和「邮件」项。侧边栏、桌面/岛上组件 `unread`、悬停卡片都显示同一个未读数。
- 设置：`messagesIm`（来源、布局）、`messages`（提醒方式）。旧页名 `qq`、`wechat`、`mail`、`messagesMail` 都落到 `messagesIm`。
- 由内置插件 `messages` 提供，默认开。关掉后消息页、监听、插件通知都停。
- 邮件由邮件模块提供，这里只是合进同一列表。

### 2. 设置项

| 键 | 默认 | 取值 | 存在哪 | 同步 |
|---|---|---|---|---|
| `messageNotice` | `banner`；旧设置里没有这个字段时按 `line` | `line` 一行预览 / `banner` 横幅 / `panel` 自动展开 | `fuyu-settings` | 默认同步 |
| `messageBarContent` | `auto` | 收起条上新消息：`auto` 在任务栏上只显示图标、别处图标加内容 / `full` / `icon`（只在 `line` 时显示） | `fuyu-settings` | 默认同步 |
| `messagePanelSeconds` | 8 | 3、5、8、15、30（只在 `panel` 时显示） | `fuyu-settings` | 默认同步 |
| `revealOnMessage` | 开 | 贴边收起时来消息滑出来 | `fuyu-settings` | 默认同步 |
| `autoTuckHoldMessages` | 开 | 有未读就不自动贴边 | `fuyu-settings` | 默认同步 |
| `gameDoNotDisturb` | Windows 开，Mac 关 | 全屏时不打扰 | `fuyu-settings` | 不同步 |
| `messages.config.layout` | `reader` | focus / inbox / reader / stacks / board / timeline，不认识按 reader | `plugins-v3/plugins.yml` | 不同步 |
| `messages.config.otpCopy` | 开 | 显示验证码复制按钮 | 同上 | 同上 |
| `messages.config.autoClear` | 开；没存时，旧的分来源开关有任一个关就算关 | 看过后从岛上去掉，管全部聊天来源 | 同上 | 同上 |
| `fuyu-notice-pause` | 不暂停 | 1 小时 / 到早上 8 点 / 一直 | localStorage，另写数据目录 `notice-pause.json` | 白名单里没有 |
| `fuyu-plugin-notice-mutes` | 空 | 静音的插件 | localStorage | 默认同步，进备份 |
| `fuyu-message-handled` | 空 | 标过已读的 `来源:id`，最多 500 条 | localStorage | 白名单里没有 |

### 3. 用户看得到的行为

| 情况 | 表现 |
|---|---|
| 列表 | 所有来源合一条线，新的在上；按「15 分钟内 / 今天 / 昨天 / 更早」分段；同一会话 10 分钟内连着的并成一串 |
| 点一条 | 聊天：标已读并打开原应用；邮件：在岛上打开阅读页 |
| 标已读 | 聊天只在浮屿里算已读，不动原应用；邮件是真的标已读 |
| 清空 | 清 QQ、微信、其他聊天；不删邮件，也不删系统通知中心和聊天软件里的消息。自动展开的面板里点「清空」不同：面板上列出的未读邮件会真的标成已读 |
| 保留 | QQ、微信、每个聊天来源各最多 20 条，只在内存，退出就没。已读邮件只显示 48 小时内的 |
| 关掉某来源 | 它的条目和未读立即消失 |
| 空 | 没开来源：提示并给「打开设置」；开了但没消息：显示已看完、最近一条和今天条数 |
| 来源出错 / 缺权限 | 页上写明是哪个来源，给「打开 / 授权 / 去设置 / 刷新」按钮；其他来源照常 |
| 断网 | 聊天来源读本机通知，不受影响；邮件报连接问题（见邮件篇） |
| 正文 | 明显是 Markdown（表格、粗体、链接、代码块）才排版；其他原样保留换行；过长折叠，可展开 |
| 复制 | 右键横幅或点复制按钮得到原文；验证码按钮只复制码 |

提醒按岛的状态：

| 岛 | `line` | `banner` | `panel` |
|---|---|---|---|
| 收起 | 岛内预览 5 秒；连续来消息最多 10 秒；太长先加宽、再换行到 92 px 高、再滚动 | 岛下弹卡片 5 秒（插件通知按它自己的 `durationMs`）；后来的换掉内容并显示「还有 N 条」；点一下打开原应用，邮件在岛上打开阅读页，插件通知只收起 | 展开岛只列新到的（最多 6 条），到时自己收 |
| 贴边收起 | 开了 `revealOnMessage` 就滑出来预览；关了不弹 | 开了 `revealOnMessage` 先滑出来，再在岛下弹横幅；关了不弹 | 开了 `revealOnMessage` 就直接展开成新到面板；关了不弹 |
| 已展开 | 只更新列表，不打断 | 同左 | 不另开面板 |
| 鼠标停在上面 | 预览不消失，移开后走完剩下的时间 | 倒计时暂停 | 到时后先不收，移开约 1 秒内收；一直停着最多再留 30 秒 |

- 自动展开的面板：点过列表就不再自动收，点列表以外的地方转成完整消息页。
- 选横幅时，带播放控制的通知（切歌）不弹横幅，改为展开面板；会话提醒开着或有聊天预览时，这种通知不弹。

- 岛关掉：微信（Windows）、只闪图标的提醒、邮件改发系统通知，带「打开 / 复制验证码 / 5 分钟后再提醒」；QQ 等自己会弹系统通知的不重复发。
- 暂停提醒或全屏勿扰：岛上不弹预览、横幅、面板，消息照样进列表。
- 锁屏且系统设置为锁屏不显示内容：只写来源和「收到 N 条新消息」，没有验证码按钮。
- 插件通知：岛开着弹在岛上；岛关着改发系统通知，标题「插件名 · 标题」；没有按钮的一闪而过类（切歌、贴靠）岛关着就不发。
- 岛开着，但暂停提醒、全屏勿扰、已展开在别的页，或贴边且没开 `revealOnMessage` 时，插件通知和其他应用的通知不弹也不补，插件拿到 `shown: false`。

### 4. Windows 和 Mac 不一样的地方

| | Windows | Mac |
|---|---|---|
| 聊天内容 | 能读到系统通知的有发送人和正文 | 只有「N 条未读」 |
| 岛关着时的微信提醒 | 浮屿发系统通知 | 不发，微信自己会弹 |
| 全屏勿扰默认 | 开 | 关 |
| 锁屏是否藏内容 | 看系统的「锁屏显示通知」设置 | 看通知设置里的预览和锁屏开关；读不到就藏 |
| 刘海形态 | 无 | 刘海旁只放图标和发送人，正文在下面一行 |

### 5. 必须保住的规则

1. 在消息页标已读后，铃铛、侧边栏、未读组件、悬停卡片和贴边保持必须一起变，且几个窗口互相跟上（30d320dcd）
2. 只有角标数字的来源，未读必须按最新那个数算一次，不把历次数字相加（30d320dcd）
3. 关掉的来源必须一条未读都不算（30d320dcd）
4. 新装必须默认弹横幅，不能每条消息都展开整个面板；已存过设置的人方式不变（1df9c8507）
5. 横幅出现后它的区域必须马上能点、能悬停，不能让点击穿到后面的窗口（a62035c87）
6. 收起条正在显示消息时，鼠标停上去不能把岛展开，否则点到的是面板而不是消息（802a4f154）
7. 悬停超过消失时间的长预览必须保持多行、可滚动，不能缩成一行残句（e6ef6469c）
8. 两行就放得下的预览不能出现竖向滚动条，超过最大高度才滚动（7151efa99）
9. 同一条内容短暂消失又回来，进场动画和边框闪光不能重放（c85283af8、cd8a0897b）
10. 边框闪光必须按时结束，中途换颜色也不能卡在常亮（9b0a461c5）
11. 自动展开的面板关闭时，收起动画里必须还是那张卡片，不能闪出整个消息页（249495966）
12. 验证码复制必须不进系统剪贴板历史、云剪贴板和浮屿自己的历史（5b39979db）
13. 聊天里的 `snake_case`、`5*3`、`#2` 必须原样显示，不当 Markdown；没有链接协议的地址和 `javascript:` 不能变成链接（f966ccbd3）
14. 插件发通知时必须返回真实的「有没有显示」，岛没应答就回没显示，插件不能卡住（0ee98b930）
15. 岛关着时插件通知必须改发系统通知，写明插件名；岛正在打开时等它，最多 12 秒，每条只出现一次（5c751daee）
16. 没有按钮的短通知只在岛上出现，岛关着就不发（f9ea4916d）
17. 岛反复开关不能把已经发过系统通知的提醒再弹一次；一次补发超过 3 条要合并（53af01b1f）
18. 关掉或移除来源后，它的「连接出问题」提醒必须一起撤掉（e0392e65a）
19. 岛上的插件活动跟「消息」开关走，不跟「本机接口」开关走（e4abca6ae、26aed7b1a）
20. 暂停提醒到点必须自己恢复；关掉一类提醒再打开，恢复的是原来开着的那几项（19f6dea2c）
21. 清空微信提醒后，来源标签上的点也要一起去掉（a482786b0）

### 6. 数据和对外接口

- 文件：`plugins-v3/plugins.yml` 的 `messages.config`；`notice-pause.json`（坏了按没暂停）；`messages-background.json`（`{ "healthDismissed": { "mail:<邮箱>" 或 "im:<来源>": 签名 } }`，已经提醒过的连接问题；恢复正常或移除来源后删掉）。
- 命令：`copy_message_text`、`copy_concealed_text`、`set_notice_pause`、`set_builtin_plugin_config`、`set_island_banner_rect`。
- 事件：`island-banner-hover-changed`，以及三个来源事件（见下一篇）。
- 插件服务 `messages/v1`：`notify` 收 `source`、`title`、`body`、`pluginId`、`receivedAt`、`durationMs`、`iconUrl`、`layout`、`controls`、`actions`，多余字段报 `bad-params`；事件 `arrived`、`changed`、`action`；另有 `sources()`（列出来源）和 `clear({ source? })`（清一个或全部来源）。插件可以登记新来源，或用同名 id 顶替内置来源，停掉后内置的回来。
- 本机接口 `POST /v1/notify`：`source`（1–32 位小写字母、数字、`-`）、`title`（≤120 字）、`body`（≤500）、`name`（≤40）、`durationMs`（1000–30000，默认 5000）。每个来源每分钟 10 条、同时最多 16 个来源，超了回 429；「消息」关着或岛没开回 503；设置里没允许本机接口发消息回 403。
- 岛关着时的系统通知 id：`msg:mail:…`、`msg:wechat:…`、`msg:qq`、`msg:im:<来源>`；同一 id 的后一条顶掉前一条并写「另有 N 条」。
- 备份：QQ、微信、邮件三个来源开关写进 `fuyu-qq-notifications-enabled`、`fuyu-wechat-reminders-enabled`、`fuyu-settings.mailEnabled`，恢复时写回插件配置；另外 8 个来源、`layout`、`otpCopy`、`autoClear` 不进备份。

### 7. 能直接搬去当验收的现有测试

| 文件 | 测什么 |
|---|---|
| `tests/unit/messages/message-feed.test.mjs` | 合流排序、已读、多微信分账号、旧邮件过滤、分段、布局兜底 |
| `tests/unit/messages/chat-unread.test.mjs` | 未读怎么数、扣掉已读、先开哪个来源 |
| `tests/unit/messages/handled-store.test.mjs` | 已读标记跨窗口合并、旧数据兼容（要把假的 `window` 换掉） |
| `tests/unit/messages/message-banner.test.mjs` | 横幅换内容、「还有 N 条」、闪烁升级成正文 |
| `tests/unit/messages/message-arrivals.test.mjs` | 新到面板的去重、上限、排序 |
| `tests/unit/messages/message-preview.test.mjs` | 预览文案兜底、最新的优先、过期不翻旧账 |
| `tests/unit/messages/qq-notification-timing.test.mjs` | 5 秒 / 连续 10 秒 |
| `tests/unit/messages/message-summary-fit.test.mjs` | 加宽、换行、滚动、悬停剩余时间 |
| `tests/unit/messages/message-markdown.test.mjs` | 什么算 Markdown、链接规则、一行预览 |
| `tests/unit/messages/message-otp.test.mjs`、`kernel/messages/otp_tests.rs` | 两套验证码样例，规则相同 |
| `tests/unit/messages/unread-widget.test.mjs` | 组件的行和总数 |
| `kernel/messages/engine_tests.rs` | 岛关着时发不发、合并、锁屏藏内容、连接提醒门槛 |
| `kernel/plugin_kernel/message_notices_tests.rs` | 插件系统通知的标题、按钮、锁屏、短通知 |

## 消息来源：QQ、微信、其他聊天软件

### 1. 做什么，从哪里进

- 从本机拿到聊天软件的「来新消息了」，交给消息页。不登录账号、不读聊天数据库、不联网。
- 来源：QQ、微信（默认开）；Telegram、Discord、WhatsApp、TIM、飞书、钉钉、企业微信、LINE（默认关）。
- 设置 → 消息 → 来源：每行写明能看到什么、缺什么权限、怎么看到内容。装了的排前面并标「已安装」，其余折叠。

### 2. 设置项

| 键 | 默认 | 取值 | 存在哪 | 同步 |
|---|---|---|---|---|
| `messages.config.qq` / `.wechat` | 开（第一次由旧键或默认值写入） | 布尔，必须是真 `true` 才起监听 | `plugins-v3/plugins.yml` | 不同步 |
| `messages.config.<8 个来源>` | 关 | 布尔 | 同上 | 同上 |
| `fuyu-wechat-expose-ui` | 关 | 显示联系人和消息摘要（Windows） | localStorage | 不同步，进备份 |
| `fuyu-wechat-hide-taskbar-button` | 开 | 微信最小化时不占任务栏（Windows，依赖上一项） | localStorage | 不同步，进备份 |
| `fuyu-wechat-watch-contacts` | 空 = 全部 | 只提醒这些联系人；换行、逗号、顿号分隔，不分大小写去重；会话名里包含名单里的字就算 | localStorage | 不同步，进备份 |
| `fuyu-wechat-watch-allow-mentions` | 开 | 名单外的群 @我 也提醒 | localStorage | 不同步，进备份 |
| `fuyu-qq-notification-access-requested` | 无 | 自动请求过一次授权 | localStorage | 不进备份 |
| `fuyu-qq-auto-clear`、`fuyu-wechat-auto-clear`、`<来源>AutoClear` | 开 | 旧开关，只在没有 `autoClear` 时参考 | localStorage / plugins.yml | — |

### 3. 用户看得到的行为

Windows 各来源默认能看到什么：

| 来源 | 能看到 | 靠什么 |
|---|---|---|
| QQ、Discord、WhatsApp、飞书 | 发送人和内容 | 系统通知 |
| 钉钉 | 群里 @ 你的有内容，其他只提示 | 系统通知 + 任务栏闪烁 |
| Telegram、LINE | 只提示；在软件里改用系统通知后有内容 | 同上 |
| TIM、企业微信 | 只提示 | 任务栏闪烁 |
| 微信 | 默认只提示；开「显示联系人和消息摘要」后有内容 | 任务栏闪烁 + 读会话列表 |

| 情况 | 表现 |
|---|---|
| 第一次用 | 自动请求一次系统通知权限；拒绝后不再自动问，设置里可重新授权 |
| 权限没给或被收回 | 来源行显示缺权限。QQ 列表清空；其他聊天软件已有条目保留 |
| 系统里关了 QQ 的通知 | 收不到，设置里写明原因（被应用、用户或策略关掉） |
| 只关横幅、通知仍进通知中心 | 没核实。浮屿读的是系统通知列表，不接管也不关闭系统弹窗 |
| 没装 | 微信报找不到；聊天软件不标「已安装」，仍可打开开关 |
| 没登录 / 没运行 | 不报错，只是没消息；点「打开 QQ」提示先启动 QQ |
| 微信读不到内容 | 仍提示，并写原因：在托盘里、界面读不到、第一次只作基准、看不出是哪个聊天、免打扰的聊天 |
| 多开微信 | 每个都提醒；两个以上时写「· 账号」（昵称，读不到用 #1、#2） |
| 看过之后 | 原应用切到前台、从岛上点开、Mac 角标清零，都会去掉那一刻之前到的，之后到的留着 |
| 点微信某条 | 唤回那个微信并点开对应聊天；3 秒内找不到就只唤回微信 |
| 点其他软件 | 已有窗口直接切过去，否则请系统打开；TIM 收在托盘时提示自己从托盘打开 |
| 岛收起、展开、贴边、关掉 | 监听都照常；怎么提醒见上一篇 |

### 4. Windows 和 Mac 不一样的地方

| | Windows | Mac |
|---|---|---|
| 怎么知道来消息 | 每秒读一次系统通知；任务栏闪烁兜底 | 每 3 秒读一次程序坞图标上的未读数 |
| 要的权限 | 系统通知访问（微信的闪烁提醒不用） | 辅助功能；没给时每个来源都等，只算一个问题 |
| 内容 | 看来源 | 都只有「N 条未读」；非数字角标算 1 |
| 前提 | 软件开着并发通知 | 软件开着，角标没关 |
| 微信的联系人、任务栏按钮、名单 | 有 | 设置不显示，命令不起作用 |
| TIM | 总显示 | 没装也没开就不显示 |

### 5. 必须保住的规则

1. 浮屿启动、来源刚打开时已经在的通知和未读只当基准，不能当新消息弹（35c858175）
2. Mac 上聊天软件重开、程序坞重启后，数字没变大就不能再提醒（35c858175）
3. Mac 上读不到程序坞时什么都不能改；角标连续两次读不到才算清零（b62bc1c62）
4. Mac 上软件打开满 3 分钟且没有未读，之后第一条必须提醒（2117cb8e7）
5. 微信一直没打开时，安静 10 秒以上再闪必须再提醒；间隔不到 10 秒的连续闪动不管持续多久都只提醒一次（034590a75、9b0a461c5）。其他聊天软件不同：上一条闪动提醒还在列表里时，再闪不再提醒，也只留一条（f13ffe854）
6. 自己从电脑或手机发出的微信消息不能当新消息；只有未读数变大才算，正打开的聊天也一样（73d76d48f、6172a91c9）
7. 公众号、订阅号、服务号和微信自己的通知行不能提醒；同一次闪动里有好友消息的仍要提醒（e3e2cc921）
8. 免打扰的聊天只有微信自己标的「有人@我 / @所有人」才提醒，正文里写了「@我」不算（9a75a12c1）
9. 没打开「显示联系人和消息摘要」就绝不能显示联系人和正文，哪怕读屏软件已经让微信公开了界面（8bcf934cd）
10. 改微信内存只试排第一的一个地址，不成就写回；关开关、关提醒、退出时必须写回，被强行结束的下次启动补上（8bcf934cd、6402bd7ed）
11. 点微信提醒必须等会话列表稳定、同一位置连续两次对上才点，不能点到正在移动的行（097feb513）
12. 唤回微信用它自己注册的入口，不能强行显示隐藏窗口，否则白屏；不能多开一个登录窗口（6f70c7ea7）
13. 打开 QQ 走它自己的托盘图标，只用已在运行的 QQ，不新开（e9ef8fc4c、6f70c7ea7）
14. 微信、QQ 装在任何位置（所有用户、便携版、别的盘）都要找得到；微信后来才打开也要自己连上（e4d137fa0）
15. 多个微信各算各的：一个在前台不能压住另一个的提醒，看过一个只清那一个的（6402bd7ed）
16. 设了联系人名单后，名单外和看不出是谁的微信提醒都不能弹；群 @我 按开关放行。关掉「显示联系人和消息摘要」后名单仍然生效，这时微信的闪动提醒全都不弹（910653cc5）
17. 看过后去掉只看时间：信号之后到的必须留着；别的应用到前台、角标变小、应用退出都不算看过（da2f28f04）
18. 只能提示的来源必须写明原因和做法，不能叫人去开软件里没有的设置（1cd2a9c16）
19. QQ 修复用的测试通知不能出现在消息里，三种标题都要认：Fuyu 英文、FocuSD 英文、FocuSD 中文，正文也要对上（a39da7fa2、e9f70f92f）
20. 关掉某个消息来源后，它通知中心里的旧通知不能被「应用通知」当新的弹出来（cfb0912ae）
21. 没装检测要等打开设置才做，不能拖慢启动（e1a37310a）
22. Windows 上读系统通知不能按固定每秒读：来源的软件没在运行不读（应用通知和有应用商店版的聊天软件除外），通知库文件变了才读、另留几十秒兜底；有的电脑上每读一次通知服务就写盘，一天几百 GB（见 [排查](../../investigations/performance/windows-disk-writes.md)）

没有对应修复提交、但代码和测试都写死的：闪烁后 2 秒内来了正文，必须原地换成正文，不多出一条；正文后 2 秒内的闪烁不再提醒（`kernel/im_sources/tests.rs`）。

### 6. 数据和对外接口

- 只在内存：各来源的消息；QQ 和其他聊天软件的正文只留前 4000 字。日志和诊断里只有条数，没有正文；错误文字要去掉密码、令牌、邮箱。
- 文件：`wechat-gate/gate-on.json`（`{"gates":[{"pid","address"}]}`，旧的单个对象也要认）、`wechat-gate/gate-cache.json`；QQ 通道修复前把注册表备份到 `%LOCALAPPDATA%\com.tixxin.fuyu\diagnostics\`。
- QQ 命令：`get_qq_notification_state`、`request_qq_notification_access`、`open_qq_notification_settings`、`clear_qq_notifications`、`open_qq`、`set_qq_auto_clear`。
- 微信命令：`open_wechat`、`set_wechat_expose_ui`、`set_wechat_hide_taskbar_button`、`clear_wechat_reminders`、`set_wechat_auto_clear`、`set_wechat_watch_filter`。
- 其他来源命令：`get_im_sources_state`、`set_im_source_auto_clear`、`clear_im_source_notifications`、`open_im_source`、`retry_im_source`、`request_im_notification_access`、`open_im_notification_settings`。
- 事件：`qq-notifications-changed`、`wechat-reminder-changed`、`im-sources-changed`。
- QQ 通知通道缺发送者记录（`0x80070490`）时自动修一次，最长 30 秒；用户或管理员关掉的不动。
- 开发版和正式版同时开着时，让位的那个只更新列表，不弹提醒。

### 7. 能直接搬去当验收的现有测试

| 文件 | 测什么 |
|---|---|
| `kernel/im_sources/unread.rs`（内联） | Mac 未读数什么时候算新消息 |
| `kernel/im_sources/dock_icon.rs`（内联） | 读不到程序坞、角标消失两次才算、应用退出 |
| `kernel/im_sources/tests.rs` | 应用识别名单、闪烁和正文合并、看过后去掉、错误去敏感信息 |
| `kernel/qq_notifications/tests.rs` | 启动不重放、去重、最多 20 条、清空后不回来、诊断不含正文 |
| `kernel/toast_notifications/tests.rs` | 按应用名和 id 匹配、最近应用去重 |
| `shell/wechat_reminders/tests.rs` 里的规则部分 | 自己的消息、公众号、重复闪动、多微信、旧格式 `gate-on.json`。文件在 Windows 专用模块里，另有几条要真窗口的不能搬 |
| `tests/unit/messages/message-source-switches.test.mjs` | 旧开关搬迁、合并后的「看过后去掉」 |
| `tests/unit/messages/message-source-rows.test.mjs` | 每个来源标什么、缺权限怎么算 |
| `tests/unit/messages/im-sources.test.mjs` | 来源排序、Mac 藏 TIM、预览原地替换 |
| `tests/unit/messages/wechat-watch-filter.test.mjs` | 联系人名单的拆分和去重 |

## 邮件

### 1. 做什么，从哪里进

- 用 IMAP 收、SMTP 发，最多同时连 5 个邮箱；在岛上看列表、读正文、存附件、写信和回复。
- 加邮箱、暂停、重新授权、断开：设置 → 消息 → 来源。岛上只看信：消息页的邮箱标签、收起条预览、横幅。

### 2. 设置项

| 键 | 默认 | 取值 | 存在哪 | 同步 |
|---|---|---|---|---|
| `fuyu-qq-mail-settings` | 没有 | `{ accounts: [{ email, host, enabled }] }`，最多 5 个；兼容旧的单账户 `{ email, enabled }` | `localStorage` + `settings.json` | 可选组 `qqMail` |
| `fuyu-qq-mail-remote-images` | `false` | `true` / `false` | 同上 | 同步 |
| 消息插件的 `mail` 开关 | 开（只有明确的 `false` 才算关） | 布尔 | `plugins-v3/plugins.yml` 的 `messages.config` | 只在首次合并时（经 `fuyu-settings.mailEnabled`） |
| 授权码 | — | 1–256 字节，不含控制字符 | 系统凭据，服务名 `com.tixxin.fuyu.qq-mail`，账号是邮箱地址；开发版另用自己的服务名 | 不同步 |

### 3. 用户看得到的行为

| 情形 | 表现 |
|---|---|
| 平常 | 列最近 20 封；未读数是整个收件箱的。支持 IDLE 时来信即到，另每 60 秒核对一次；不支持或被拒时每 5 秒查一次 |
| 首次连接、启动、恢复接收 | 只记基线，不弹历史邮件 |
| 新邮件 | 只报 UID 比上次大且未读的，一次同步只报最新一封 |
| 读信 | 点开才取正文，不改已读；有「标为已读」「全部标为已读」「复制正文」「在网页打开」，有验证码时可直接复制。正文超过 512 KB 不在岛上显示，提示去网页打开 |
| 验证码邮件 | 新邮件标题像验证码、标题里却没有码时，后台会自己取正文找码；要开着 `otpCopy`，且没因锁屏藏内容 |
| HTML 正文 | 有 HTML 就用 HTML；只留白名单标签；内嵌图最多 8 张、单张 512 KB、合计 1.5 MB；远程图默认拦下并显示张数，可一键加载 |
| 附件 | 列最多 50 个；点「保存」才下载到系统「下载」文件夹并在文件管理器里选中；单个上限 25 MB |
| 写信 | 纯文本；收件人加抄送最多 20 个，主题 500 字，正文 200 KB；失败时保留已写内容 |
| 没有邮箱 | 「在设置中添加邮箱」按钮 |
| 授权失效 | 状态 `authRequired`，停止重试，面板改成去设置重新授权 |
| 断网、连不上 | 保留上次列表和同步时间，按 5、15、30、60、120、300 秒重试 |
| 限流 | 单独的错误 `mail.rateLimited`，不当成授权失效 |
| 第一次就连接失败 | 邮箱不保留 |
| 岛关着 | 内核照常收信；新邮件改发系统通知（见「消息」） |

### 4. Windows 和 Mac

| | Windows | Mac |
|---|---|---|
| 授权码 | 凭据管理器 | 钥匙串 |
| 跟随系统代理 | WinHTTP 读当前用户的代理、PAC、WPAD | `scutil --proxy`、CFNetwork 执行 PAC |

收发、限额和界面两边一样。

### 5. 必须保住的规则

- 电脑自己没网时的失败不累计，恢复后不报「连接异常」（`7b8723532`）。
- 邮件服务器连不上，要持续 30 分钟且失败至少 8 次才提醒，一轮只提醒一次（`7b8723532`）。
- 其他失败（限流、配置有误、代理要登录等），连续 3 次或持续 30 分钟才提醒；聊天来源也是这个门槛（`7b8723532`）。
- 授权码被拒或读不出已存的授权码时，第一次就提醒，因为它不会再重试（`6c3e7473e`）。
- 关掉或移除邮箱时，它在屏幕上的「连接异常」提醒一起撤掉（`e0392e65a`）。
- 遇到要求加密连接的代理（PAC 的 `HTTPS host:port`），绝不用明文去连；列表里还有别的代理或直连就接着试（`689ffc48c`）。
- 几条路都失败时，报最有用的那个原因，不让 IPv6 不可达盖住超时或被拒（`5b4f462a9`）。
- 跟随系统代理时必须认 PAC 和 WPAD，连接失败要说清是哪一种（`24ac62359`）。
- 离开那封信或换了一封以后，晚到的回复草稿和它的报错都丢掉（`af5c075e8`）。
- 正文重绘时链接节点不能被换掉，否则点链接没反应（`88b47ae85`）。
- 后台线程崩了自动重启并显示错误；10 分钟内超过 3 次才停；断开后的崩溃不再重启也不再报状态（`350b3865a`）。
- 服务器声明支持 `ID` 时，登录后先发 `ID`（名称 `fuyu`），否则 163、126 不让开收件箱（`9e41433f4`、`bfc020d1c`）。
- 正文分段要整段取回，不用 `<0.n>` 部分取回：QQ 邮箱不应答，会挂到超时（`a65443100`）。
- 一次取回被拆成多条响应、续包不带 UID 时，合并全部响应，缺的分段再单独补取（`c97efef69`）。
- 只有一段的邮件改取整封的报文头，不然 HTML 邮件会报「邮件已移除」（`1701ccfed`）。
- 内嵌图失败不影响正文；`cid:image1` 不能命中 `cid:image10`；替换要连 `cid:` 前缀一起换（`40eea5461`、`00a0fd224`）。
- 只有带表头的数据表才画边框；加载失败的图片就地隐藏（`370505ea0`）。
- 「有未读就不贴边」只看新到的邮件，收件箱里原有的未读不算；弹过预览不等于看过，打开消息页才算（`b95371005`、`a860c8c06`）。
- 未读组件的大数字要把邮件算进去（`17db751fe`）。
- 「全部标为已读」只标搜到的那些未读，中途新到的不受影响（`d20bc5f0e`）。

代码里还守着、没有对应修复提交的：换了 `UIDVALIDITY` 就不读、不标、不下载；暂停或断开后，在途的旧结果一律作废；错误文字里抹掉邮箱和授权码；附件名里的非法字符换成 `_`，最长 150 字，同名另起「(2)」，不覆盖。

### 6. 数据和接口

- 命令：`get_qq_mail_state`、`connect_qq_mail`、`set_qq_mail_enabled`、`refresh_qq_mail`、`read_qq_mail`、`mark_qq_mail_read`、`mark_all_qq_mail_read`、`save_qq_mail_attachment`、`get_qq_mail_reply`、`send_qq_mail`、`disconnect_qq_mail`、`copy_message_text`。
- 事件：`qq-mail-changed`，`{ snapshot, newestId, windowVisible }`；`snapshot.revision` 只增，页面丢掉更旧的。
- 邮件 id 是 `<UIDVALIDITY>:<UID>`。邮件列表和正文只在内存里，不落盘。
- 收信默认 `imap.<域名>:993`；发信 `smtp.<域名>:465`，手填了 `imap.xxx` 就用 `smtp.xxx`；始终走 TLS。
- 代码：`kernel/mail/`、`shell/mail/mod.rs`、`ui/features/messages/mail/`。

### 7. 能搬去验收的测试

| 文件 | 测什么 |
|---|---|
| `kernel/mail/tests.rs` | 用假的 IMAP 应答测基线、缓存、IDLE、合并响应、内嵌图、附件、重启上限、离线不累计 |
| `kernel/mail/net_error_tests.rs` | 每种连接失败各有自己的错误码 |
| `kernel/mail/send.rs`、`smtp_proxy.rs` 内联测试 | 组信、回复串、防头部注入、经代理发信 |
| `kernel/integration_health/tests.rs` | 错误分类、敏感内容抹除 |
| `tests/unit/messages/mail-accounts.test.mjs` | 旧格式迁移、顺序、未读合计 |
| `tests/unit/messages/mail-{compose,domain,provider}.test.mjs` | 收件人拆分、网页入口、服务商识别 |

## 应用通知

### 1. 做什么，从哪里进

把用户勾选的应用发的 Windows 系统通知，搬到岛上弹横幅。设置 → 消息 → 来源 →「其他应用的通知」。

### 2. 设置项

| 键 | 默认 | 取值 | 存在哪 | 同步 |
|---|---|---|---|---|
| 内置插件 `app-notices` 开关 | 关 | 布尔 | `plugins-v3/plugins.yml` | 不同步 |
| `app-notices.config.apps` | 空 | JSON 字符串 `[{ id, name }]`，最多 50 个，按 id 不分大小写去重 | 同上 | 不同步 |

### 3. 用户看得到的行为

| 情形 | 表现 |
|---|---|
| 平常 | 横幅停 6 秒：应用图标、「应用名 · 标题」、正文，加一个「打开」按钮 |
| 刚打开或改了勾选 | 第一次读取只记下已有的通知，不弹 |
| 一次来很多 | 每次读取最多弹最新 5 条 |
| 列表 | 浮屿启动以来发过通知的应用，最多 100 个；勾过但还没发过的也留着并注明 |
| 已有专门来源（QQ、飞书等开着） | 注明由谁提醒，这里不弹 |
| 没授权 / 被拒绝 | 显示「授权」/「去设置」 |
| 岛关着、岛窗口不可见、本插件的通知被静音 | 不弹，也不补发系统通知 |
| 暂停提醒、全屏勿扰、岛展开在别的页 | 不弹横幅（和其他消息预览同一个判断） |
| 断网 | 无关 |

标题最多 120 字、正文最多 300 字。

### 4. Windows 和 Mac

只有 Windows 能用。Mac 上开关变灰并说明原因，四个命令都返回「不支持」。

### 5. 必须保住的规则

- 关掉 QQ、飞书等专门来源时，它们留在通知中心的旧通知不能重新弹出来：先全部记为见过，再剔除（`cfb0912ae`）。
- 同一条通知不能由专门来源和这里各弹一次（`b3b1501cc`）。
- `plugins.yml` 坏了时，这个默认关的插件必须保持关（`44d7638a2`）。
- 收起条上两行的通知不能冒出滚动条，超过最大高度才滚（`7151efa99`）。
- 通知内容不落盘、不进消息页；只存勾选的应用 id 和名称（`b3b1501cc`）。
- 「打开」只能打开最近发过通知或已勾选的应用（`b3b1501cc`）。

### 6. 数据和接口

- 命令：`get_app_notices_state`、`request_app_notices_access`、`open_app_notices_settings`、`open_notice_app`。
- 事件：`app-notices-arrived`（发给岛）、`app-notices-changed`（发给设置窗口，状态变了才发）。
- 状态：`disabled`、`waiting`、`listening`、`permissionDenied`、`permissionRequired`、`error`。
- 横幅走窗口服务 `island-notices/v1`，按钮 id 是 `open:<AUMID>`。
- 代码：`kernel/app_notices/`、`shell/app_notices/`、`ui/features/app-notices/`。

### 7. 能搬去验收的测试

- `kernel/app_notices/tests.rs`：勾选解析、首次只记基线、不重放、截断。
- `kernel/toast_notifications/tests.rs`：应用匹配、去重、谁负责哪个应用。
- `tests/unit/core/app-notices.test.mjs`：勾选上限、列表顺序、横幅内容。

## 提醒（公共队列、休息提醒、健康提醒）

待办、日历、计时各自什么时候提醒，不在这份里；它们都经过下面的公共队列。

### 1. 做什么，从哪里进

- **公共队列**：所有「要你处理」的提醒排队。岛开着就在岛上显示，岛关着就发系统通知。
- **休息提醒**：内置，按间隔提醒起身、远眺。设置 → 通知中心 → 计时与休息。
- **健康提醒**：官方插件 `@fuyu/health-reminders`，久坐、喝水、护眼，有自己的岛上页面和设置页。

### 2. 设置项

| 键 | 默认 | 取值 | 存在哪 | 同步 |
|---|---|---|---|---|
| `fuyu-break-reminders`.`enabled` | `false` | 布尔 | `localStorage` + `settings.json` | 不同步 |
| 同上 `items` | 久坐 60 分钟、护眼 20 分钟 | 最多 8 项；间隔 1–480 分钟；名字最多 40 字；图标 6 种 | 同上 | 不同步 |
| `fuyu-notice-pause` | 没有 | `hour`（1 小时）、`morning`（到早上 8 点）、`always` | `localStorage`，内核另存 `notice-pause.json` | 不在同步名单里 |
| 健康提醒 久坐 | 开，45 分钟，离开 5 分钟重置，稍后 10 分钟 | 10–180 / 1–60 / 1–60 | 插件数据目录 `config.json` | 不同步 |
| 健康提醒 喝水 | 开，60 分钟，8 杯，每杯 250 ml，稍后 10 分钟，达标后不再提醒 | 15–240 / 1–20 / 100–600 / 1–60 | 同上 | 不同步 |
| 健康提醒 护眼 | 开，20 分钟，休息 20 秒，稍后 5 分钟 | 5–120 / 10–300 秒 / 1–30 | 同上 | 不同步 |
| 健康提醒 其他 | 勿扰时暂停：开；声音：关；收起条显示：关，内容 `next` | `next` / `water` / `sedentary` | 同上 | 不同步 |

### 3. 用户看得到的行为

| 情形 | 公共队列 |
|---|---|
| 岛开着 | 收起条显示第一条和「还有 N 条」；按钮按提醒给：完成（或去处理）、5 分钟后再提醒、跳过 |
| 前台全屏、暂停提醒 | 岛上先压住，结束后再出来，不丢 |
| 岛关着 | 每条发一次系统通知；游戏免打扰或暂停时压住。前台全屏但没有触发免打扰时照发 |
| 岛再打开 | 收回系统通知，全部未处理的回到岛上 |
| 一次补发超过 3 条 | 最新 2 条单独发，其余合成一条汇总，点它叫出岛 |
| 稍后 | 5 分钟后原样再来；由来源自己管推迟的除外 |
| 点跳过，或点通知正文 | 当作跳过；日历、AI 会话、更新、消息类点正文是打开 |
| 直接关掉系统通知 | 提醒仍算没处理，岛打开后还在 |

| 情形 | 休息提醒 |
|---|---|
| 计时 | 每 15 秒加一次，一次最多加 60 秒 |
| 锁屏或 5 分钟没操作 | 暂停，不清零 |
| 到点 | 停在到点，不再累加 |
| 稍后 / 跳过 | 退到还差 5 分钟 / 从 0 开始 |
| 关掉功能或计时插件 | 进度清零，撤掉已显示的 |
| 重启 | 从 0 开始，进度不落盘 |

健康提醒：一锁屏，或离开、睡眠达到「离开重置」的分钟数，久坐和护眼清零，喝水不清；跨天时当天计数和三项计时都从 0 开始；手动暂停或勿扰时停住；到点发一条停 12 秒的通知，带「处理」和「稍后」两个按钮。

### 4. Windows 和 Mac

- 空闲和锁屏各用系统接口，规则一样。
- Mac 上通知授权框没点之前到的提醒先留着（最多 8 条），点了允许后补发。Windows 没有这一步。

### 5. 必须保住的规则

- 每条没处理的提醒最多发一次系统通知；反复开关岛不重发，内容变了或推迟到期才再发（`53af01b1f`）。
- 岛关着时提醒不能丢：队列、推迟、暂停、全屏判断都不依赖岛的页面（`32dcd67ee`）。
- 同一条提醒不能岛上和系统通知各出一次（`32dcd67ee`）。
- 替换某个来源的提醒时，它推迟中的旧副本也要去掉，否则做完的事会再提醒（`80a346646`）。
- 事情已经处理完，提醒要收回，推迟中的也收（`26b4ba261`）。
- 能「完成」的提醒必须有按钮，不能只剩稍后和跳过；更新、消息连接类的按钮是去设置（`300fd1743`、`ebc467ebe`）。
- 岛上按钮和系统通知按钮写同样的话（`d6485060e`）。
- 插件消息在岛关着时改发系统通知，标题开头写插件名；一分钟最多 20 条（`5c751daee`）。
- 没有按钮的短提示（换歌、窗口吸附）只在岛上显示，岛关着就不发（`f9ea4916d`）。
- 休息提醒在岛关着时照样计时；电脑睡一觉醒来不能一下子到点（`1230018c6`）。
- 计到一半关掉休息提醒，不能再冒出一条，进度也不能留着（`2574b1d03`）。
- 关掉计时插件后，正在走的番茄钟仍要到点提醒（`4c89872c9`）。
- 健康提醒：关机和没开浮屿的时间不算久坐；很快重启则保留已坐的时间（`69b7b0c96`）。
- 健康提醒：通知上的「稍后」必须对应到正确的那一项（`0c002a97a`）。
- 没能显示出来的提醒不能记成已提醒（`2ac0e0e02`，外设低电量）。

### 6. 数据和接口

- 命令：`get_island_reminders`（只答岛窗口）、`push_island_reminder`、`act_on_island_reminder`、`set_notice_pause`、`get_break_progress`、`reset_break_progress`。
- 事件：`island-reminders-changed`（`{ reminders, held }`，发给岛）；岛和插件宿主另收动作事件 `island-reminder-action`。
- 一条提醒：`{ id, source, icon, title, detail?, snoozable, completable, ownerSnoozes }`；动作 `complete`、`snooze`、`dismiss`。来源以 `@` 开头的由岛自己画。
- 插件入口：`reminders/v1`（内置插件 `timer` 提供）、`messages/v1`。
- 文件：`notice-pause.json`；健康提醒的 `config.json`、`state.json`。
- 健康提醒的插件命令：`drink`、`stand`、`eyeRestDone`、`togglePause`。
- 代码：`kernel/reminders.rs`、`kernel/outlet.rs`、`kernel/timer/breaks.rs`、`shell/kernel/shell.rs`、`ui/features/timer/`、`plugins/v3/official/health-reminders/`。

### 7. 能搬去验收的测试

| 文件 | 测什么 |
|---|---|
| `kernel/reminders_tests.rs` | 排队、替换、推迟、撤回、每条一次通知 |
| `kernel/outlet_tests.rs` | 岛开关之间的去向、暂停和全屏、合并汇总 |
| `kernel/timer/breaks_tests.rs` | 休息提醒的计时和离开判断 |
| `tests/unit/timer/break-reminders.test.mjs` | 默认值、设置清洗 |
| `tests/unit/timer/health-reminders.test.mjs`（前 6 条） | 久坐、喝水、护眼、勿扰、数值范围 |
| `tests/unit/plugin/official-reminders-notices.test.mjs` | 关机时间不算、快速重启保留（要起插件宿主） |

## 防睡眠

### 1. 做什么，从哪里进

有 AI 代理在跑时不让电脑自动睡；也能手动限时不睡。设置 → AI 代理的「防休眠」一组，或岛上 AI 页头的咖啡杯按钮。

### 2. 设置项

都在 `fuyu-settings` 里，**都不同步**。

| 键 | 默认 | 取值 |
|---|---|---|
| `agentKeepAwake` | `true` | 布尔 |
| `agentKeepAwakeScope` | `mobileConnected` | `mobileConnected`（手机连着才生效）、`always` |
| `agentKeepAwakeOnBattery` | `false` | 布尔 |
| `agentKeepAwakeDisplay` | `false` | 布尔，连屏幕一起不灭 |
| 手动 | 关 | 30、60、120 分钟或一直；只在内存里，重启就没了；命令最多收 24 小时 |
| 手机远控插件的 `keepAwake` | `true`（老用户没存过的按 `false`） | 布尔，手机连着就不睡；存在插件的 `config.json` |

### 3. 用户看得到的行为

- 三个来源任一成立就不睡：代理、手动、插件。都没有就恢复。
- 代理算忙：有会话在运行或等待，或有审批没处理。Orca 会话等待超过 1 小时没更新的不算（`60a0134de`）。
- 默认允许息屏；开了「屏幕常亮」或插件要求时屏幕也不灭。
- 用电池且没允许时，代理这一份放掉；手动和插件的不受影响。
- 咖啡杯按钮：生效时点亮，显示原因和剩余时间；到点自动结束。
- 系统拒绝时，设置里显示错误，状态退回原样。
- 岛收起、贴边、关掉、断网：照常工作。退出浮屿：立刻放开。

### 4. Windows 和 Mac

| | Windows | Mac |
|---|---|---|
| 做法 | `SetThreadExecutionState`，固定在一条线程上设和清 | IOKit 断言，名字 `Fuyu Keep Awake` |
| 不睡 / 不灭屏 | `ES_SYSTEM_REQUIRED` / 加 `ES_DISPLAY_REQUIRED` | `PreventUserIdleSystemSleep` / `PreventUserIdleDisplaySleep` |
| 查看 | `powercfg /requests` | `pmset -g assertions` |

### 5. 必须保住的规则

- 代理刚开跑就关掉 AI 代理插件，电脑必须能睡；晚到的扫描不能再把它叫醒（`20fe1d6c4`）。
- 关插件只放掉代理那一份，手动和插件的不动（`20fe1d6c4`）。
- 拔掉或插上电源后几秒内跟上，不依赖「耳机与充电」提示是否打开（`31cc61ba1`，是测试提交，行为从做功能时就有）。
- 用量后台只认 2 小时内更新过的会话，一天前停在提问的会话不能让电脑一直醒着（`2ce3379b7`）。
- 这些设置只属于这台电脑，不同步（`7a0b434b4`）。
- 旧配置里存过 `agentKeepAwake: true` 而没有范围的，按 `always`（`37b745223`）。
- 给手机远控点了电源权限的「允许」后马上生效，不用重连手机（`78f51c036`）。
- 岛关着也要工作（`1ae052970`）。
- Mac 换级别时先建新断言再放旧的，中间不能有空档；系统报错时退回原状态（`9da5e1c70`）。

### 6. 数据和接口

- 命令：`get_keep_awake_state`、`set_keep_awake_manual`（`enabled`、`durationMinutes`）、`set_keep_awake_policy`。
- 事件：`keep-awake-changed`，`{ active, agentActive, manualActive, keepDisplay, manualExpiresAt }`，变了才发。
- 插件经 `system-control/v1` 占用，按插件各记一份；快照多 `pluginHolders`、`heldByPlugin`。
- 不落盘。代码：`kernel/system/keep_awake.rs`、`keep_awake_service.rs`，`fuyu-platform` 的 `win32/keep_awake.rs`、`macos/keep_awake.rs`。

### 7. 能搬去验收的测试

- `kernel/system/keep_awake_tests.rs`：合并来源、到期、升降级、失败回退、范围和电池。
- `kernel/system/keep_awake_service.rs` 内联测试：只通知一次、跟随电源、关插件后不残留、旧配置迁移。
- `tests/unit/agent/keep-awake.test.mjs`：剩余时间文案、预设、默认值。

## 和文档对不上的地方

### 会话与提醒

| # | 文档 | 代码 |
|---|---|---|
| 1 | `docs/features/agent-status-hooks.md:138`：`agentSessionHours` 默认 2 | 默认 24：`ui/lib/settings/agentSettings.ts:145`、`kernel/background_defaults.json:9` |
| 2 | 同文件 `:130`：会话来源默认显示图标和名称 | 默认只显示图标：`ui/lib/settings/agentSettings.ts:139` |
| 3 | 同文件 `:150`：看过的状态只在内存里 | 存 `agent-attention.json`（`kernel/agent_status/notices/attention.rs`）和 `fuyu-agent-seen-turns` |
| 4 | 同文件 `:105`：列表读最近两小时，每秒被要一次 | 按显示范围（默认 24 小时），后台一路扫描 1 / 3 / 10 秒并发事件：`shell/agent_status/notices/mod.rs:49-56` |
| 5 | 同文件 `:79`：标记文件每 200 毫秒查一次 | 省电时 500 毫秒或 1 秒：`kernel/agent_status/status_watch.rs:12-14` |
| 6 | `docs/architecture/contracts/agent.md:23`：`agentSessionView` 是 list / cards / compact，默认 cards | 5 个新值，默认 focused：`ui/lib/settings/agentSettings.ts:29,140` |

代码自己前后不一致（不是文档问题）：

- 远程代理名单 `kernel/agent_status/harness.rs` 含 opencode，界面的 `agents.ts` 里 opencode 标成不支持远程。
- 装过旧版、从没存过声音设置时：界面按旧默认（start / ack / idle 关）并在打开时写回；写回之前内核按新默认，start 会响。

### 钩子与审批

1. **脚本放哪**：`docs/features/agent-status-hooks.md:23-27` 写 `%APPDATA%\com.tixxin.fuyu\`；代码装到浮屿家目录（默认 `~/.fuyu`），`shell/agent_status/mod.rs:165` 一带。同一文档第 42 行写的是 `~/.fuyu`。
2. **「某一家失败不影响其他家」**：界面文案 `ui/i18n/sections/settings/agent.ts:560` 说全部重新连接也包括 SSH 主机、失败互不影响；代码 `kernel/agent_status/mod.rs:321-323` 只要本机有一家失败就提前返回，回复标记修复和 SSH 主机都跳过。本机其他家确实照装。
3. **ZCode 环境变量**：`docs/architecture/agent/harnesses.md:212` 和 `kernel/agent_status/zcode.rs:20` 用 `ZCODE_SESSION_DB_PATH`；`kernel/agent_status/config_dirs.rs:46` 认的是 `ZCODE_DB_PATH`。
4. **Antigravity 钩子位置**：`docs/architecture/contracts/agent.md:28` 写进 `~/.gemini/config/hooks.json`；代码写进 `config/plugins/fuyu/`，`kernel/agent_status/antigravity_plugin.rs:24`。
5. **Claude 状态栏命令**：`docs/architecture/contracts/agent.md:35` 写 `powershell.exe -File`；代码是 `-Command` 加 `Test-Path`，`kernel/agent_status/claude_hooks.rs:198`、`claude_statusline.rs:159`。
6. **审批支持几家**：`docs/architecture/agent/harnesses.md:90` 写「现在有六家」；`kernel/agent_approval/decision.rs:10-28` 有 17 个值。
7. **按钮名字**：`docs/features/agent-status-hooks.md:52、124` 写「钩子设置、自动配置新 Agent、全部重装、全部移除、安装」；界面是「连接设置、自动连接新 Agent、全部重新连接、断开全部连接、连接」，`ui/i18n/sections/settings/agent.ts:532-568`。

待确认，没算进上面：审批开关的说明（`agent.ts:762`）写「卡片显示期间终端里不出审批框」，而提交 `e1a0b77aa` 记录 Claude Code 2.1.319 会同时显示自己的审批框。没在真机上看过。

### 用量、远程、推送

1. **移除钩子的返回**：`docs/architecture/contracts/agent.md:14` 写 `remotes: [{ host, ok, detail }]`；代码是 `{ host, error }`（`kernel/agent_status/remote_setup.rs:24-27`、`uninstall.rs:53`）。
2. **花费返回少一项**：`docs/architecture/contracts/agent.md:37` 列的 `get_agent_cost` 返回没有 `breakdown`；代码有（`kernel/agent_status/cost/mod.rs:31`）。
3. **远程主机返回少一项**：`docs/architecture/contracts/agent.md:25` 列的 `get_agent_remote_hosts` 没有 `approvalError`；代码有（`kernel/agent_status/remote_sessions.rs:57`）。
4. **cc-connect 下载**：`docs/architecture/contracts/builtin-plugins.md:15` 写下最新正式版、按同一发布的 `checksums.txt` 核对；代码固定 v1.5.5 和写死的 sha256（`kernel/cc_connect/install.rs:16-24`，`docs/features/cc-connect.md:43` 是对的）。
5. **cc-connect 备份名**：`docs/architecture/contracts/builtin-plugins.md:15` 写 `config.toml.bak-focusd-…`；代码是 `config.toml.bak-fuyu-…`（`kernel/cc_connect/config_file.rs:191`）。
6. **cc-connect 支持的代理**：`docs/architecture/contracts/builtin-plugins.md:15` 只写 `claudecode` 和 `codex`；代码收 7 种（`kernel/cc_connect/agents.rs` 的 `AGENTS`，和 `docs/features/cc-connect.md` 一致）。
7. **用量环配置少两项**：`docs/architecture/contracts/builtin-plugins.md:20` 没有 `collapsedBar`、`collapsedBarThreshold`（整个 `contracts/` 都没提）；代码有（`ui/features/claude-usage/usageConfig.ts`）。
8. **cc-connect 代码位置**：`docs/features/cc-connect.md:3` 写在 `src/desktop/tauri/src/cc_connect/`；实现在 `kernel/cc_connect/`，那边只剩命令封装。

### 消息

1. 「看过后从岛上去掉」存在哪：`docs/features/im-sources.md:12` 说每个来源一个 `<source>AutoClear`；代码是一个合并的 `autoClear`，旧值只兜底（`ui/features/messages/plugin/sourceSwitches.ts:20`、`kernel/messages/engine.rs:682`）。
2. 这个开关在哪：`docs/features/qq-notifications.md:21`、`docs/features/wechat-reminders.md:35` 说在各来源里、存 `fuyu-qq-auto-clear` / `fuyu-wechat-auto-clear`；代码只有「提醒方式」页一个开关（`ui/features/messages/settings/NoticeSection.tsx:68`）。
3. `messageNotice` 默认值：`docs/architecture/contracts/island.md:35` 写 `line`；代码是 `banner`（`ui/lib/settings/settingsDefaults.ts:105`），`line` 只给没有这个字段的旧设置（同文件 `:207`）。
4. QQ、微信开关存在哪：`docs/features/qq-notifications.md:17`、`docs/features/wechat-reminders.md:20` 说存 `fuyu-qq-notifications-enabled`、`fuyu-wechat-reminders-enabled`；代码存 `plugins.yml`，旧键只用来搬迁和备份（`ui/lib/settings-backup/backup.ts:134-139`）。
5. 上面两个旧键是不是镜像：`docs/architecture/contracts/storage-keys.md:81`、`:84` 说是插件配置的镜像；代码里写它们的函数没人调用（`ui/features/messages/qq-notifications/storage.ts:8`、`ui/features/messages/wechat/storage.ts:56`），`contracts/builtin-plugins.md:79` 也说不再回写。
6. 微信重复闪动：`docs/features/wechat-reminders.md:18` 说合并成一项、不重复计数；代码在安静 10 秒后再闪会新加一条并再提醒（`shell/wechat_reminders/mod.rs:90`、`:267`）。
7. 要不要读微信联系人和内容：`docs/features/wechat-reminders.md:128` 写「决定不做」；同一文档上文和代码都已实现，默认关（`shell/wechat_reminders/gate.rs`、`reader.rs`）。
8. 合并开关的旧值有几个：`docs/architecture/contracts/builtin-plugins.md:11` 写 7 个 `<source>AutoClear` 加 QQ、微信；代码现在有 8 个 `<source>AutoClear`，多了 LINE（`ui/features/messages/plugin/sourceSwitches.ts:3-5、:20-24`）。

### 邮件、提醒

| 文档 | 文档说 | 代码 |
|---|---|---|
| `docs/features/mail.md`「岛内正文阅读」 | 优先纯文本，没有才用 HTML | 有 HTML 就用 HTML（`kernel/mail/content.rs` 的 `text_part`） |
| 同上 | 清理时移除图片 | 保留图片；远程图默认拦下，可以加载（`MailPanel.tsx`） |
| `docs/features/break-reminders.md`「数据」 | 计时在 `useBreakReminders.ts` | 该文件已不在；计时在 `kernel/timer/breaks.rs` 和 `service.rs` |
| 同上「通用提醒队列」 | 队列在前端，有 `replaceIslandReminders`、`dismissIslandReminder`、`snoozeIslandReminder` | 队列在内核，前端只有 `pushIslandReminder`、`actOnIslandReminder` |

## 没核实

- 全部内容都没在真机上看过；Mac 的行为只来自代码、提交说明和文档。
- 断网时会话、审批、钩子安装的表现，是从「只读本地文件、只走本机接口」推出来的。
- 岛贴边收起时消息提醒的先后（先滑出再弹横幅、直接展开面板），只由代码推出。
- 没存 `autoClear` 时，内核不看 `fuyu-qq-auto-clear`、`fuyu-wechat-auto-clear`（`kernel/messages/background.rs`），界面起来后才按旧键改回；不确定是不是有意。
- Windows 上只关掉某个应用的横幅、仍进通知中心时，还能不能收到。代码读的是通知列表，按理能。
- 暂停或勿扰期间，岛开着时会话提醒直接丢弃，岛关着时存着补发：代码如此，不确定是不是有意。
- 用量环在深浅两种底色下的实际画面。
- 防睡眠拦不拦得住合上盖子、手动点睡眠。
- 唤回微信、打开 QQ 的两条规则：提交没有正文，依据是标题、功能文档和当前代码。
- 「能搬去验收的测试」多数看过测试名和前几条，没逐条读完，也没跑。
