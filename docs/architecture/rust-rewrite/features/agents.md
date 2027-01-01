---
status: accepted
last_reviewed: 2026-12-23
---

# AI 代理一族：怎么拆，难在哪，哪些不带过去

> 状态：2026-12-23 已点头。是 [PRD](../prd.md) 的细节，总表在[功能拆分总表](../features.md)。只读代码得出，没编译也没跑过。写「估」的没有实测。
>
> 行数以 `main` 的 `1493e86c2` 为准，行号对着 `6247406dc` 核过，都是 2026-12-23。

路径缩写：**K** = `src/desktop/tauri/crates/fuyu-kernel/src/`，**S** = `src/desktop/tauri/src/`，**P** = `src/desktop/tauri/crates/fuyu-platform/src/`，**U** = `src/desktop/ui/`，**M** = `plugins/v3/official/mobile-bridge/src/`，**A** = `plugins/v3/official/antigravity-approval/src/`，**C** = `packages/mobile-client/src/`。

「清单」指[行为清单](../agents-and-messages.md)，「规则 N」指那一节「必须保住的规则」第 N 条。系统能力的名字见[系统能力](../system-capabilities.md)，界面组件见[界面组件](../view-components.md)。

## 一页结论

1. **拆成 17 项，装起来是 30 个插件。** 中间几个和厂商无关：会话表、审批、提醒、额度、花费、终端、推送、防睡眠。各家代理竖着拆：一家的会话、钩子、审批格式、发消息都在它自己的插件里。
2. **每轮扫描放得进沙箱，但不能照搬。** 照搬现在的读法，最忙的一小时占单核 2.5–5%，过不了 [M0 定的 2%](../../history/rust-rewrite-m0-spikes.md#快慢和内存)。改成只喂新增的行，最忙的一小时约 0.2–0.4%，就不是问题了（都是折算的，M0 要量）。
3. **扛不住的是整份读日志，有三处。** 花费每次启动读一周，Token 历史读 400 天，手机第一次翻大记录。要由主程序先挑好行、抽好字段，插件只拿结果。
4. **审批请求由主程序拿着，插件只管决定。** 插件崩了、更新了，主程序再送一遍。主程序自己崩了，重新起来也接着问。没人答就交回终端，绝不自动放行。
5. **去掉 Node，这一族只断一处：Antigravity 审批。** 断了没有提示，命令从此不再经过浮屿。其余钩子本来就不靠浮屿的 Node。
6. **本机的 1,358 行钩子脚本换成一条 `fuyu relay` 命令。** 写法要一次定死，因为它一变，Codex 就要用户重新信任一次。这条命令被删了，AI 工具也要照常干活。
7. **手机远控能做成插件**，前提是连接、密钥、加密序号都留在主程序。
8. **卸载时没有插件在跑。** 改过别的程序哪些文件，要由主程序记还原单、由主程序还原。
9. **接管按家来。** 哪家的插件做好了接哪家，手机最后接，没接的照旧归旧版。

## 怎么拆

| 插件 | 从哪来 | 现有行数 rust / js / 界面 | 大小 | 批 | 先要有 |
|---|---|---|---|---|---|
| `agent-claude` Claude Code | agent-status | 4,098 / 73 / 0 | L | 1，先做一截 | — |
| `agent-approval` 审批和提问 | agent-status、agent_approval、antigravity-approval、local-api | 5,785 / 1,930 / 2,808 | L | 1，先做一截 | agent-claude |
| `agents` AI 会话 | agent-status、session-ring | 14,476 / 2,029 / 16,284 | XL | 1，先做一截 | agent-claude |
| `agent-notices` 会话提醒 | agent-status | 1,369 / 0 / 5,973 | L | 1，先做一截 | agents |
| `agent-codex` Codex | agent-status | 1,223 / 0 / 0 | M | 2 | agents |
| `terminals` 终端和编辑器 | agent-status | 4,809 / 41 / 277 | L | 2 | — |
| `agent-usage` AI 额度 | claude-usage、agent-status、reset_feed | 10,785 / 3 / 6,980 | XL | 2 | — |
| `keep-awake` 防睡眠 | agent-status、`system/keep_awake` | 814 / 0 / 527 | S | 2 | agents |
| `agent-antigravity` Antigravity | agent-status、antigravity-approval | 2,413 / 40 / 0 | M | 3 | agents、agent-approval |
| `ssh-hosts` SSH 主机和隧道 | ssh-tunnel、agent-status | 1,226 / 3 / 567 | M | 3 | — |
| `agent-remote` 远程电脑的会话 | agent-status | 1,480 / 0 / 500 | M | 3 | ssh-hosts、agents、agent-approval |
| `push` 推送到手机 | phone_push、agent-status | 470 / 0 / 535 | S | 3 | — |
| `agent-cost` 花费和 Token 历史 | agent-status | 1,650 / 0 / 1,386 | M | 3 | agent-claude、agent-usage |
| `mobile-bridge` 手机远控 | mobile-bridge、mobile-grants、agent-status | 3,962 / 12,101 / 2,200 | XL | 3 | agents、agent-approval |
| 其余 17 家代理和 Orca，14 个小插件 | agent-status | 8,306 / 946 / 0 | XL | 4 | agents |
| `cc-connect` cc-connect | cc-connect | 3,427 / 3 / 2,040 | L | 4 | ssh-hosts、push |
| `agent-history` 会话历史 | agent-history | 0 / 536 / 656 | S | 4 | agents |

- 合计 rust 66,293、js 17,705、界面 40,733，共 124,731 行。数法：git 里的文件逐个归类，一个文件只算给一个插件；单独的测试文件不算，写在正式文件里的测试算在内。
- 手机的白名单和新建会话授权只算在 `mobile-bridge` 里：K 和 S 里的 `plugin_kernel/mobile_*` 2,923 行，U `features/plugin-kernel/host/mobileGrantsHost.mjs` 255 行，设置里的授权界面 338 行。
- 写 MCP 配置的 343 行归本机接口，不在这里。没数进去的还有钩子脚本（`.sh`、`.ps1`、`.cmd`）1,427 行和中英文案。

第 1 批只要 Claude Code 一家走通（里程碑 M2），四个插件各做这一截：

| 插件 | 第 1 批做 | 后面补 |
|---|---|---|
| `agent-claude` | 读会话、装卸钩子、翻译审批和提问的格式 | 续聊、新开会话、接管状态栏、桌面版发消息：第 2 批 |
| `agent-approval` | 排队、出卡、提问和计划、没人答就交回 | 「到终端」（要等 `terminals`，第 1 批只能交回，不切窗口）、快捷键：第 2 批；`ask_user`：第 3 批，跟着本机接口来；代答、只读判断和 AI 分诊：第 3 批，跟着手机和 Antigravity 来 |
| `agents` | 会话列表：排序、归档、看没看过 | 分组、第二种视图、连接页、发消息和打断：第 2 批；正文分页：第 3 批，手机要用 |
| `agent-notices` | 做完、失败、等你三种提醒 | 声音包、预览、错过的补看：第 2 批 |

设置窗口 M3 才有。在那之前，外壳在岛上画一页「插件设置」，这四个各占一节，用的是同一份声明。

旧的去了哪。左边写的是旧代码的文件夹名；`agent-status` 的插件 id 其实是 `agents`。改了名和合并掉的旧 id 都留作别名：

| 旧功能 | 归到 |
|---|---|
| agent-status | agents、agent-notices、terminals、agent-remote、push、agent-cost、keep-awake，各家的部分进各家插件，额度那块进 agent-usage |
| agent_approval | agent-approval |
| session-ring | agents，当一种收起样式 |
| claude-usage、reset_feed | agent-usage |
| cc-connect | cc-connect |
| ssh-tunnel | ssh-hosts，连同会话模块里的主机名单 |
| phone_push | push |
| antigravity-approval（官方） | 和内置重复：判断和 AI 分诊并进 agent-approval，装钩子并进 agent-antigravity，原插件下架 |
| mobile-bridge（官方） | 原样留下，把散在主程序里的手机授权收进来 |
| agent-history（官方） | 原样留下，和内置不重复 |

为什么这样分：

- **一家一个。** 没装 Codex 的人不该为它花内存。加一家、修一家也不用动别家。现成的「harness 描述 + 适配器」设计可以直接用（[接入协议](../../agent/harness-protocol.md)），把「适配器」换成插件就行。
- **审批单独。** 它是整个重写最难的一块，适合当试点。它只需要一家代理就能跑通，不用等会话表。
- **花费单独。** 它一次要忙几秒。一个插件同一时刻只能算一件事，和会话表放一起会把列表卡住。
- **SSH 主机单独。** 名单和连接现在归会话模块，隧道和 cc-connect 直接引用它（K `ssh_tunnel/mod.rs:20`、K `cc_connect/remote.rs:7`）。三家共用的东西要有自己的服务。
- **共用的代码做成普通 Rust 库**，不做成插件：`sdk/libs/agent-kit` 放解析一行会话记录、拼钩子条目、回复标记。改别人的配置还保住注释的算法也是 `sdk/libs` 里的一个库。各家插件编译时带上。
- **契约放 `sdk/contracts/agents/`**（`push/v1` 谁都能用，放 `sdk/contracts/messages/`），各家插件只依赖契约，不互相依赖。每家一份脱敏的真实记录加旧版的输出，放 `plugins/<id>/tests/samples/`，当验收用例。

## 会话文件怎么扫

**现在怎么做**

- 忙时 1 秒一轮，闲时 3 秒，5 分钟没事后 10 秒（S `agent_status/notices/mod.rs:48-52`）。全程只有一路扫描（K `agent_status/scan_hub.rs:29`）。
- 系统只告诉它「这棵目录变了」，不说是哪个文件（P `win32/tree_watch.rs:20-34`、P `macos/tree_watch.rs:118-128`）。所以每 10 秒整树重列一遍，10 分钟内动过的文件每轮再看一眼时间（K `agent_status/session_files.rs:13-14`、`:84-99`）。
- 文件一变，就把末尾 256 KB 整块重新解析。长回合放宽到 2 MB，找标题要读开头 4 MB（K `agent_status/session_scan.rs:38-40`）。

**实际多大**（2026-12-23 在一台 Mac 上用脚本数的，重度使用，几十个会话同时开；只数字节和行数）

| 项 | 数 |
|---|---|
| Claude 会话文件 | 1,956 个，11.07 GB，最大 676 MB |
| 近 24 小时动过的 | 299 个，其中会话主文件 36 个，其余是子代理 |
| 近 24 小时新增 | 约 1.2 GB，19 万行 |
| 有写入的一秒里写多少 | 中位 9.8 KB，99% 在 629 KB 内，最多 5.6 MB |
| 同一秒变几个文件 | 中位 1 个，99% 在 5 个内，最多 22 个 |
| 超过 1 KB 的文字都换成编号后 | 1.2 GB 剩 372 MB（31%） |

**放进沙箱要多少 CPU**（估，按插件每秒解析 10–20 MB 算，这是从[小样](../../../investigations/plugins/rust-plugin-kernel-spike.md)折算的，没直接量过，[M0 第 7 样](../../history/rust-rewrite-m0-spikes.md#快慢和内存)要量）

| 做法 | 要喂多少 | 单核时间 |
|---|---|---|
| 照搬：变一次重读 256 KB | 一个文件 0.26 MB | 13–26 毫秒一次；同一秒变 5 个是 66–131 毫秒 |
| 同上，最忙一小时 | 6,904 次 | 90–181 秒，占 2.5–5% |
| 同上，全天 | 5.8 万次 | 760–1,520 秒，占 0.9–1.8% |
| 同上，启动时补齐 36 个会话 | 9.4 MB | 0.5–0.9 秒 |
| **只喂新增的行，全天** | 约 1.2 GB | 60–120 秒，占 0.07–0.14% |
| 同上，最忙一小时 | 约 0.14 GB（照上面次数的占比分摊） | 7–14 秒，占 0.2–0.4% |
| 同上，最坏的一秒 | 5.6 MB | 0.28–0.56 秒，要切成小批 |
| 让插件自己每秒列一遍目录 | 约 235 KB 清单 | 12–24 毫秒，常年占 1.2–2.4%，所以列目录归主程序 |

现在的原生版每轮中位 4.2 毫秒（400 个文件，Windows 实测，见[闲时优化](../../../investigations/performance/idle-optimization-plan.md)）。只喂新增的行，两边都不高。

**怎么设计**

1. 主程序盯目录（`fs` 的 watch），直接说哪个文件变了，插件不列目录、不看时间。系统漏报时由主程序整树补列。
2. 插件说「跟着这个文件，从这里开始」（`scan.tail`），主程序以后只送新增的整行。文件被截断或换掉了，说一声，从末尾重来。
3. 解析写成「旧状态 + 一行 → 新状态」。第一次喂末尾一段，之后喂新增的行，走同一个函数。验收：整份喂一次和一行一行喂，结果一样。旧版想过增量读，因为要重构解析、风险高没做（[D215](../../../tasks/0-archive/D/D215.md)），重写正好补上。
4. 很长的文字换成编号，带开头一小段和总长。一张截图几 MB，插件用不到。
5. 一批最多 1 MB，约 50–100 毫秒。一条消息的上限约 0.7 秒，离得远。
6. 全程仍只有一路扫描（「会话列表与状态」规则 22）：各家插件把会话交给 `agents`，别的插件都从它那里读。

**三处整份读日志**

| 哪里 | 整份喂 | 主程序先抽字段 |
|---|---|---|
| 花费：每次启动后第一次算，都从头读本周的日志（账本只在内存，K `agent_status/cost/ledger.rs:113-133`） | 近 7 天 4.04 GB，200–400 秒 | 只留 11.9 万行、每行约 200 字节，共 24 MB，1.2–2.4 秒 |
| Token 历史：首次读 400 天，之后每 10 分钟把变过的文件整份重读（K `agent_status/token_history/store.rs:12`、`mod.rs:25`、`scan.rs:138`） | 首次约 12.6 GB（含 Codex），11–21 分钟 | 约 74 MB，4–7 秒；之后只读新增 |
| 手机翻记录：每条消息的序号是「整份里第几条」，要先数完全文（K `agent_status/transcript/paging.rs:277-311`，现在最多开 4 个线程） | 正在用的最大一份 338 MB，17–34 秒 | 4.1 万行共约 8 MB，0.4–0.8 秒；数过的存盘，下次只数新增 |

- 前两处用 `scan.lines`：说清哪些文件、从哪接着读、要哪些行、取哪几个字段，结果可以直接写进插件自己的数据库。第三处用 `scan.json`。
- 抽字段不能只数行。一行算几条消息要看内容，所以给插件的是「这行的几个字段」，由插件判断。要拿真实记录对一遍，两种数法结果必须一样，因为序号是和手机的约定（[会话协议](../../plugins/mobile-agent-protocol.md)）。
- 原生读一遍要多久没有单独量。Python 单线程读完这 4 GB 再筛行用了 6 秒（文件多半已在系统缓存里），可以大致当上限看。

## 钩子怎么说话，去掉 Node 以后怎么办

**现在是两条路**

- **报状态的只写文件。** 脚本往浮屿目录里放标记、通知、会话记录，再加锁改 `agent-status.json`（K `agent_status/hooks/fuyu-agent-running.sh:50-75`、`fuyu-agent-session.sh:50-63`）。主程序有代理在跑时每 200 毫秒去看一次（K `agent_status/status_watch.rs:12`）。
- **审批走本机端口。** 脚本读端口和令牌、算签名、用 curl 连 127.0.0.1，连不上就退出（K `agent_status/hooks/fuyu-agent-approval.sh:66-85`）。照脚本数，一次要起十几个小程序。
- 现在没有命令行转发，`fuyu` 命令只有 `mcp`、`health`、`activity`（`src/desktop/tauri/crates/fuyu-cli/src/main.rs:48-51`）。

**去掉 Node 会断在哪**

- 只有 Antigravity 审批。它把浮屿 Node 的路径写进了钩子（A `host.ts:223`），命令是「中转脚本和 Node 都在才跑，不在就算成功」（A `install.ts:79-84`）。Node 一没，审批就悄悄消失。
- 给 opencode、MiMo、DSH、pi 装的 JS 由它们自己运行，不受影响，只需改里面连浮屿的那一段。编辑器里的浮屿扩展也一样。

**改成一条命令**（能力是 `http-server.from_command`）

1. 形如 `fuyu relay <通道>`：读标准输入，经本机管道交给主程序，主程序转给登记了这个通道的插件。不用端口、不用令牌、不用签名，管道只许本用户连。
2. 一并带上：父进程编号和启动时间、所在目录、tty、点名的几个环境变量。现在的脚本靠 `ps` 一层层往上找（K `agent_status/hooks/fuyu-agent-session.sh:33-48`）。
3. 只报信的，送到就退出。要等答复的，等到通道登记的时限。
4. 浮屿没开：报信的存进暂存目录，下次启动时补送；要答复的什么都不打印、退出 0，终端照常问。
5. 一个事件只起一个程序。现在 Claude Code 的「要审批」「提交问题」「停下」都各起两个（K `agent_status/claude_hooks.rs:107-130`、`:138-156`）。

**五个要小心的地方**

- **路径要固定**，比如家目录下的 `bin/`（默认 `~/.fuyu/bin/`），不带版本号，也不跟着安装位置变。只有用户换了家目录才重装一次。Codex 按钩子内容记信任，命令变一次就要用户再点一次（[钩子说明](../../../features/agent-status-hooks.md)）。
- **主程序被删后要安静。** Mac 没有卸载程序，用户把 App 拖进废纸篓，钩子还在（「钩子安装」规则 12）。固定目录里的小命令留着，找不到主程序就退出 0。
- **小命令自己没了，AI 工具也要照常干活。** 家目录被删、被杀毒软件隔离，都会这样。现在的钩子先看脚本在不在，不在就安静退出（K `agent_status/claude_hooks.rs:194-198`、`:238`）。以前 Windows 上没看，Claude Code 每个钩子都报 exit 127（[B96](../../../tasks/0-archive/B/B96.md)）。直接调一个 exe 就丢了这层保护。[M0 第 10 样](../../history/rust-rewrite-m0-spikes.md#旧数据和旧环境)要试：把它删掉，Claude Code 和 Codex 照常干活、不报错。做不到，就留着带这个检查的外壳。主程序每次启动也看一眼，它不在就先按还原单撤掉钩子，再告诉用户。
- **三种壳都要能跑。** 同一行命令会被 Git Bash、PowerShell、cmd 执行。现在的通用写法要多包一层 PowerShell，每次多约 140 毫秒（同上）。直接调 exe 能不能省掉它，路径带空格或中文时行不行，M0 一起试。
- **正在跑的代理已经读了旧钩子。** 旧脚本要留一阵，改成薄薄一层去调新命令。

## 审批为什么不能丢

代理把请求交给钩子后就停在那里等。[实测](../../../investigations/agent/agent-island-interaction-notes.md)：

- Codex 在钩子返回前，终端里不显示审批框。返回空以后约 29 毫秒才弹出来。
- 所以请求丢了，用户看到的就是代理卡死，最长 150 秒（K `agent_status/claude_hooks.rs:15`）。Claude Code 2.1.319 起会同时显示自己的框，Codex 不会。
- 浮屿没开时，脚本约 92 毫秒就退出，终端照常问。**「浮屿不在」是安全的，「浮屿在但不吭声」才危险。**

**设计**

1. 请求先记在主程序里，再叫醒插件。插件只交回一个决定。
2. 插件登记通道时，就要写好「没人答时回什么」。各家不一样：多数回空，Cursor 回「询问」（K `agent_approval/decision.rs:10-28` 共 17 家）。主程序检查不了这份答复是不是放行，所以由契约测试逐家查。最先搬 `no_answer_from_the_island_never_lets_a_tool_run` 这条测试（K `agent_approval/tests.rs:828`）。
3. 插件崩了、更新了：没答完的请求带着原来的编号和到达时间，重新送给新的一份。10 分钟崩 3 次被停用，就全部按登记的答复交回。
4. 有请求挂着时不放掉闲置实例。更新不等它答完：请求在主程序手里，换好以后重送就行。审批最长挂 120 秒（K `agent_approval/mod.rs:54`），`ask_user` 最长 600 秒（K `local_api/ask_store.rs:15`），所以主程序最长能挂 11 分钟，多留一点。
5. 对方断开（用户按了 Esc）要立刻告诉插件收卡。现在靠每 250 毫秒探一次（K `agent_approval/server.rs:25`、`:404-416`），改成系统通知。
6. 主程序正常退出时，先告诉命令「不用等了」，命令什么都不打印，终端照常问。主程序崩了，没答的请求已经存盘；命令等几秒，主程序被拉起来就接着问，等不到也照常交回终端。
7. 没有地方能显示卡片时马上交回，不让代理白等（「审批与提问」规则 8）。靠主程序发给插件的「看得见了、看不见了」判断。
8. 审批和提问的卡片算不算打断、连着被关怎么办，见[外壳「谁能占岛」](../shell-framework.md#三谁能占岛一套仲裁)。

**谁能替人点「允许」**：同一时间只认一个代答的插件，设置里写明是谁、能一键关，每次代答留回执。旧版按插件分的审批等级（`approval-plugin-grants.json`）不带过来，只把手机那一条搬进手机远控自己的设置。

## 手机远控

**现在**：自己听 47821 端口，最多 16 个连接，30 秒一次心跳（M `model.ts:16`、C `node/directServer.mjs:7-8`）；自己做局域网广播（C `node/mdns.mjs:1-3`）；还往中转服务器连一条长连接，断了 1–30 秒内重连（C `relayLink.mjs:3-5`）。加密是 P-256 换密钥、AES-256-GCM，每帧一个递增序号，随机数就由序号拼成（C `channel.mjs:15-21`）。

**直接搬进沙箱会坏三样**

- **连接断。** 插件更新、崩溃、闲置放掉，连接就断，手机上显示电脑离线。
- **序号从头数。** 要让连接不断，密钥和序号就不能放在插件里。插件一重启就从头数，同一把密钥、同一个随机数会用两次，这种加密最怕这个。
- **传文件太慢。** 100 MB 按 64 KB 一块（M `shelfTransfer.ts:7`）切成 1,600 块，每块要解密、两层 base64、解析 JSON。全在解释器里做，估计要 30–60 秒 CPU。

**设计**

1. 听端口、心跳、重连、局域网广播都归主程序（`http-server`、`net`）。插件换实例时连接不断，这段时间收到的消息排队，有上限。
2. 私钥和会话密钥放主程序，插件只拿编号（`crypto`）。序号由主程序发，发过的绝不再发。
3. 发出去的内容由「一段文字 + 第几块文件 + 一段文字」拼成，主程序边读边编码、加密、发送。收进来的大字段换成编号，直接写进文件。AI 看图、邮件附件也要用这两样。
4. 协议一个字不改，旧 App 至少再支持 12 个月。拿旧 App 的真实对话录成用例。
5. 不再拆小。它有三块：连接和配对、别的插件上手机、推送和锁屏进度。三块共用设备名单和密钥，拆开反而要多出几份契约。
6. 看窗口、点鼠标、调音量、锁屏这几样，旧版经 `computer-control/v1` 和 `system-control/v1`，新版直接用系统能力 `screen`、`windows`、`apps`、`input`、`accessibility`、`clipboard`、`audio`、`power`。手机上的剪贴板历史走 `clipboard-history/v1`。
7. 手机新建会话照旧要在电脑上点过才行，因为手机会丢，防的是外人。限制原样搬：两次隔 30 秒、10 分钟 3 次、一天 20 次、同时 2 个（K `plugin_kernel/mobile_new_session_log.rs:18-23`）。手机的审批等级和文件夹白名单当作这个插件自己的设置。
8. 手机跟着电脑换水母样子，靠主程序外观开的只读服务 `app-look/v1`。手机那头的协议名 `appearance.get`（M `handlers.ts:241`）不变。
9. 它提供 `mobile/v1`，让别的插件的内容上手机。旧名 `fuyu.mobile/v1` 由主程序自动转。

**已配对的手机要接着能用，得搬这些**

| 东西 | 在哪 |
|---|---|
| 电脑身份私钥、中转访问码、房间 | 系统凭据，服务名 `com.tixxin.fuyu.plugin.@fuyu/mobile-bridge`，条目 `identity`、`relayAccessCode`、`relayRooms`（M `store.ts:10-11`、M `roomState.ts:4`、K `plugin_kernel/secrets.rs:12`） |
| 电脑编号、房间、手机名单 | 旧插件数据目录的 `devices.json`（M `store.ts:9`） |
| 开关、端口、推送设置 | 同目录 `config.json` |
| 新建会话的文件夹白名单、手机能看哪些功能、手机的审批等级 | 主程序的授权文件（K `plugin_kernel/mobile_new_session_grants.rs`、`mobile_surface_grants.rs`，K `agent_approval/` 的 `approval-plugin-grants.json`） |

名单读不出时重试三次，仍不行就报错、不覆盖，坏文件改名留底（`37340b982`，M `bookKeeper.ts:7`、`:49-65`），见[数据清单](../data-and-contracts.md) 4.5。新版照做。

## 主程序要新做的能力

都已经列进[系统能力](../system-capabilities.md)，这里只写这一族要它们做到什么。

| 能力 | 要做到什么 | 这一族谁用 |
|---|---|---|
| `fs` 盯目录 | 说出哪个文件变了，合并通知，漏报时自己补列 | 各家代理 |
| `scan.tail` | 从某处起只送新增的整行，长文字换编号 | 各家代理 |
| `scan.lines`、`scan.json` | 一批文件里按词挑行，只取几个字段；后台慢跑，可取消、可接着读，能读压缩日志 | 花费、手机翻记录 |
| `fs` 写别人的文件 | 写文件和记还原单一步做完；遇到软链接拒绝 | 装钩子的都用 |
| `http-server.from_command` | `fuyu relay`，见上文 | 钩子、审批 |
| `http-server` 挂着的请求 | 主程序拿着并存盘，预先登记没人答时回什么，插件换新、主程序重启后重送 | 审批、`ask_user` |
| `db.open_readonly` | 打开别的程序的 SQLite；没有日志文件或正被占用也能读 | Codex、Cursor、opencode、Hermes |
| `accessibility` | 在别的窗口里按条件找控件、读、点，一次调用做完 | 终端、桌面版发消息 |
| `input.paste`、`windows.console_of` | 「存剪贴板→粘贴→确认还是那个窗口→回车→还原」「临时改标题→找标签→改回来」各是一整步，中途出事也保证还原 | 终端 |
| `process` | 长期子进程、原始字节、随主程序结束；进程树、命令行、环境变量、谁在听哪个端口 | SSH、cc-connect、额度 |
| `http-server`、`net` 长连接 | 网页请求和长连接同一个端口、局域网广播、往外的长连接自动重连 | 手机远控 |
| `crypto` 密钥给编号 | 密钥不出主程序；要序号的加密，由主程序发号 | 手机远控 |
| `power` | 「离开了」「回来了」，第 3 批 | 推送 |
| `secrets.read_other` | 读别的程序的条目时可以说「不许弹」，读不到就算了 | 额度 |

**还原单为什么必须在主程序**：Windows 卸载时安装包只跑 `--uninstall-cleanup`（`src/desktop/tauri/windows/installer.nsi:1088-1090`），现在由内核逐家清（K `agent_status/uninstall.rs:194-207`）。新版的内核里没有任何一家代理，插件也没起来，只能照单还原。插件被停用、删掉时也走同一张单。

另外两块也要各加一样：

- **内核加一条启动条件**：插件能写明「某个文件夹在才启动」。这一族有 30 个插件，没装那家代理就不该占内存（小样里 30 个小插件约 19 MB）。
- **外壳有三个接入点是这一族要用的**，规则见[接入点表](../shell-framework.md#四接入点插件的界面能放到哪)：页头按钮（`keep-awake` 放在 AI 会话页）、悬停卡（`agents` 交）、首次引导里的一步（`agents` 和 `push` 交；旧版见 U `features/agent-status/plugin/onboarding.tsx`、U `features/cc-connect/plugin/onboarding.tsx`）。

界面组件不用新加：会话环、额度环用 `progress` 的环，手机配对和飞书扫码用 `image` 的二维码，走时间用 `time-text`。

## 逐个说明

**agent-claude**

- 依据：装 10 个状态事件、2 个审批入口、6 个报信事件（K `agent_status/claude_hooks.rs:107-156`、`:13`）；接管状态栏命令（K `agent_status/claude_statusline.rs:39`）；桌面版在 Mac 上靠读控件发消息（S `agent_status/claude_desktop_send.rs`）。
- 难点：注释和末尾逗号要保住，移除后逐字节还原（「钩子安装」规则 3）。现成的 K `agent_status/json_text.rs`（450 行）搬进 `sdk/libs`。
- 难点：终端里答过了，Claude Code 并不断开钩子，只能靠 6 个报信事件收卡（[审批交互记录](../../history/agent-island-interaction.md)）。这 6 个不能省。
- 不带：Windows 上包一层 PowerShell 的写法。

**agent-approval**

- 依据：一个请求一个线程，标准库听端口（K `agent_approval/server.rs:217-247`）；同一会话一次只出一张（K `agent_approval/queue.rs:207`）；快捷键只在卡片可点时占用（S `agent_status/approval_hotkeys.rs`）。
- 合并：antigravity-approval 的只读判断、AI 分诊、放行名单并进来，给所有「动手前先问」的代理共用；装钩子那半归 agent-antigravity。`ask_user`（K `local_api/ask_store.rs`）也并进来，它的卡片排在审批后面。
- 难点：只读判断要按每种壳各读一遍（「审批与提问」规则 7），直接搬那 6 万轮随机测试（`tests/unit/plugin/antigravity-approval-shells.test.mjs`）。
- 按钮出现 0.5 秒后才能点（U `features/agent-status/approvals/useApprovalCard.ts:5`），用 `button` 的「出现多久才能点」，不靠插件计时。
- 旧端口 47830 要留着：远程电脑和没重装的旧钩子还在用。

**agents**

- 依据：21 家登记在 K `agent_status/harness.rs:8-30`；分支和改动数靠跑 `git`、`gh`（K `agent_status/git_state.rs:205`、`:302`）。
- 合并：session-ring 只是把同一张表画成环，745 行，并进来当一种收起样式。
- 难点：各家只交「这几个会话变了」，这里合并、排序，只把变了的行交给界面。
- 难点：会话正文给手机看，按上文的办法数序号，结果存盘。
- 悬停卡：鼠标停在收起条上先长出的那一小块，AI 会话那张由它交（旧版的来源叫 `agent`，U `lib/settings/hoverPreviewSettings.ts:1-9`）。
- 截图卡片上的「发给 Agent」由它往 `screenshot.actions/v1` 登记，现在写死在截图里（U `features/screenshot/ScreenshotNotice.tsx:60`）。截图在第 2 批，这个按钮一起接。
- 会话视图先做两种：「分层聚焦」（默认）和「极简清单」。不做「完整对话和工具过程」页。
- 没有会话时的 6 种画面全留。M3 先有默认的「水母打盹」，M4 补齐；会动的水母要等 M4 的 `sprite`，之前是不动的图。

**agent-notices**

- 依据：判断、盯着、声音、弹窗在 K `agent_status/notices/`（detect、watch、sounds、toast）；界面 5,973 行，七成是卡片样式和设置里的预览。
- 难点：重启后不能把旧会话当新会话提醒（「会话列表与状态」规则 9）。「提醒过哪些」每次都交主程序存好再弹。
- 难点：几十个会话一起跑，10 分钟里远不止 3 件事。要叠成一叠，不能一件弹一次。哪些算打断、哪些不算，见[外壳「谁能占岛」](../shell-framework.md#三谁能占岛一套仲裁)。
- 单独成插件的理由：样式改得最勤，单独更新不影响会话表。

**agent-codex**

- 依据：读 `state_5.sqlite`、`thread_history_1.sqlite`，没有日志文件时按不可变方式打开（K `agent_status/codex_threads.rs:16-17`、`:124-133`）；钩子写在 `config.toml` 的标记块里，块内的信任记录要原样放回（K `agent_status/codex_hooks.rs:14-43`）。
- 难点：第一次换成新命令，用户必须在 Codex 里重新信任。升级后要主动提示一次，不然状态和审批都没有。

**terminals**

- 依据：认标签靠给控制台临时改标题，最多 900 毫秒，再改回来（K `agent_status/wt_focus.rs:8`、`:31-48`）；粘贴前后要查锁屏和前台窗口（S `agent_status/paste_submit.rs:18-55`）；VS Code 靠装一个扩展（K `agent_status/editor_extension.rs:113`）。
- 难点：都是「做一半会留下烂摊子」的动作，要由主程序当一整步做完。
- 也给会话以外的插件用：动作、启动台都可以「在当前终端里跑这句」。

**agent-usage**

- 依据：30 秒查一次额度、15 秒查一次订阅（K `agent_status/quota/runner.rs:56-57`）；替用户跑一次 `claude -p` 并关掉它的钩子（K `claude_usage/cli.rs:19-23`）；从进程参数和监听端口找 Antigravity 的服务（K `claude_usage/antigravity.rs:179-191`）；Cursor 的登录要解密（K `claude_usage/cursor.rs:217-230`）。
- 合并：claude-usage（环）、quota（提醒）、reset_feed（四个网址，K `reset_feed/mod.rs:24-27`）看的是同一份数字，现在分在三处。
- 太大，按来源拆：Claude、Codex、Antigravity 的取法放各家插件，经 `agent-usage.source/v1` 交进来；GLM、Kimi、中转站这类不跟代理走的留在这里。
- 7 种额度布局全留：M3 先有默认的「一行胶囊」，M4 补齐。额度环 6 种先做「悬停展开」（默认）和「环 + 数字」。
- 难点：后台查询绝不弹钥匙串框（「用量、额度与花费」规则 4）。

**keep-awake**

- 依据：规则和计时在 K `system/keep_awake.rs`（341 行）、K `system/keep_awake_service.rs`（396 行），命令在 S `system/keep_awake.rs`（77 行）；界面在 U `features/agent-status/keep-awake/` 五个文件加 U `features/agent-status/AgentKeepAwakeSettings.tsx`，共 527 行。真正拦睡眠的 P `win32/keep_awake.rs`、P `macos/keep_awake.rs`（152 行）归系统能力 `power`，不算在这里。
- 做什么：代理在跑、手动限时、手机连着，任一成立就不睡。默认只在手机连着时才因为代理不睡，用电池时放掉代理那一份（K `system/keep_awake.rs:38-54`）。
- 手机连没连，现在是从审批那边顺手得知的（K `agent_approval/audience.rs:87`）。新版由 `mobile-bridge` 经 `keep-awake/v1` 告诉它，手机没连、没装都算没连。
- 难点：三份要分开记。关掉代理插件只放掉代理那一份；代理刚开跑就关，晚到的扫描不能再把电脑叫醒（清单「防睡眠」）。
- 按钮只在 AI 会话页头，和旧版一样（U `features/agent-status/plugin/island.tsx:145`）。它走「页头按钮」这个接入点，由 `keep-awake` 自己放、自己画，`agents` 不用认识它。
- 手机远控在第 3 批才有。在那之前，默认设置下只有手动限时管用，设置里要写明。

**agent-antigravity**

- 依据：主程序的钩子在 Antigravity 的 `config/plugins/fuyu/`，审批插件另装一套在 `fuyu-antigravity-approval/`（清单「审批与提问」）。
- 难点：两套合成一套，接管钩子时就把带 Node 路径的旧钩子换掉。
- 放行、交回、出错都要空输出、退出 0（「审批与提问」规则 14），和别家的 `{}` 不同。

**ssh-hosts**

- 依据：隧道是 `ssh -N -T -v -R`（K `ssh_tunnel/tunnel.rs:56-61`），15 秒查一次（K `ssh_tunnel/mod.rs:24`）；本机代理自动找（K `ssh_tunnel/local_proxy.rs:10-14`）。
- 难点：ssh 进程归主程序看管，插件换实例不断。名单读不出绝不覆盖（「远程电脑」规则 1）。

**agent-remote**

- 依据：每 3 秒一次，出错等 60 秒（K `agent_status/remote_sessions.rs:22-23`）；取末尾 256 KB（K `agent_status/remote_fetch.rs:18`）；远程脚本靠 openssl 和 curl 回传审批（K `agent_status/hooks/fuyu-agent-remote-approval.sh:11`、`:51-54`）。
- 设计：镜像目录登记成「多一个家目录」（`agents.home/v1`），各家插件不用知道什么是远程。
- 以后再说：给 Linux 也编一个 `fuyu`，远程就能和本机用同一条命令。

**push**

- 依据：Bark 地址和凭据名在 K `phone_push/mod.rs:8-9`；一次最多推 3 条（K `agent_status/notices/push.rs:18`）。
- 人离开了才推：锁屏了，或多久没动键鼠，由 `power` 告诉它。
- 做成谁都能用的推送：计时、下载完成也能推。手机 App 的锁屏通知不归它，归 mobile-bridge。

**agent-cost**

- 依据：单价表每天更新；先用 `"usage"`、`"output_tokens"` 筛行再解析（K `agent_status/cost/entries.rs:80`）；历史每批 24 个文件（K `agent_status/token_history/mod.rs:26`）。
- 合并：花费和 Token 历史现在各读一遍同一批日志，合成一份存盘的索引。抽哪几个字段由各家插件用数据写明。
- 难点：同一会话出现在两处只算一次，单行超过 32 MB 只跳过那一行（「用量、额度与花费」规则 21）。

**mobile-bridge**：见上文「手机远控」。

**其余 17 家代理和 Orca**

- 分成 14 个小插件，合起来的三个是因为写法几乎一样：

| 插件 | 管哪几家 |
|---|---|
| `agent-qoder` | Qoder、CodeBuddy、Qwen Code |
| `agent-opencode` | opencode、MiMo Code |
| `agent-trae` | TRAE、TRAE CN |
| `agent-workbuddy`、`agent-dsh`、`agent-zcode`、`agent-kimi`、`agent-grok` | WorkBuddy、DeepSeek Harness、ZCode、Kimi Code、Grok CLI |
| `agent-copilot`、`agent-droid`、`agent-pi`、`agent-cursor`、`agent-hermes` | Copilot CLI、Droid、pi、Cursor、Hermes |
| `agent-orca` | Orca 里的会话 |

- 难点：Cursor 的库里一条对话最大 1 MB，现在整条取出来解析（K `agent_status/cursor.rs:598`），改成在主程序里只取几个字段。
- 「写个 JSON 文件就能接入」（K `agent_status/third_party.rs`）先留着，由 `agents` 读；新接入一律写插件。
- 现有行数里含豆包的 397 行，豆包不带。

**cc-connect**

- 依据：固定 v1.5.5 加写死的校验值（K `cc_connect/install.rs:16-18`）；掉线重开从 5 秒起翻倍，最长 120 秒（K `cc_connect/runner.rs:54`）；别人能改的程序不跑（K `cc_connect/locate.rs:56-67`）。
- 难点不大，都是进程和文件，但要先有 ssh-hosts 和 push。

**agent-history**

- 依据：订阅会话变化，3 秒合并一次（`plugins/v3/official/agent-history/src/host.ts:19`），一天写一个文件（`plugins/v3/official/agent-history/src/store.ts:68`）。
- 必须保住（0.4.1 起）：设置读不出又没有备份时，暂停记录、不清理历史，让用户重新选保留多久，选之前不接受别的设置改动；写不进某一天的文件时留着稍后再写；某一天的文件读不出时不覆盖它，读得出了再合并。
- 只用 `agents/v1`，和内置不重复，留成独立小插件，正好检验契约够不够用。

## 不带过去的旧行为

| 旧行为 | 为什么不带 |
|---|---|
| 每 200 毫秒看一次状态文件；脚本加锁改 `agent-status.json`；拿不到锁先存一份 | 命令直接送到，不用再看文件 |
| 一个事件起两个脚本；`.sh`、`.ps1`、`.cmd` 各写一遍 | 合成一条命令，两个系统一样 |
| 每 10 秒整树重列；变一次重读 256 KB | 改成主程序说哪个文件变了、只送新增 |
| 花费账本只放内存，每次启动重读一周 | 存盘，接着读 |
| 会话视图另外 3 种、额度环另外 4 种（U `lib/settings/agentSettings.ts:30`、`:49`） | 先各做两种，以后能加 |
| 会话卡片的「粒子流苏」（现在的默认）和「流光边框」 | GPUI 画不出来。「渐变带」留着 |
| 豆包会话 | 只看窗口标题，只有 Windows，每个会话都标成「完成」，分不清忙闲（K `agent_status/doubao.rs:19`、`:156`） |
| 岛开着时，暂停期间的提醒直接丢；岛关着时存起来补发 | 两边不一致。统一成补发，见[外壳「谁能占岛」](../shell-framework.md#三谁能占岛一套仲裁) |
| FocuSD 旧名、旧的 Bearer 令牌 | 重装钩子后本机用不到；远程旧钩子提示重装 |

清单里有 5 处和「不设权限」冲突，验收时划掉或改写：

- 「会话列表与状态」规则 21：只有手机远控或拿到「控制电脑」授权的插件才能发消息和打断。改成谁都能发，规则 29「等审批时一律不发」照旧。
- 「会话列表与状态」规则 33：没被信任的插件不能读会话正文、不能强制刷新用量。划掉；刷新仍守 1 分钟下限。
- 「审批与提问」设置项「手机 / 插件的审批权限」，连同读写它的两条命令、一个事件。改成「只认一个代答的插件」；代答记录照留。
- 「审批与提问」里 `approvals/v1` 只收 Antigravity 提交的审批。改成谁都能提交，每个插件最多 4 个在等照旧。
- 「防睡眠」里「给手机远控点了电源权限的允许后马上生效」。划掉，没有这个授权了。

## 新旧两版同装

- 会抢五样：47830（审批）、47821（手机）、局域网广播名、中转房间、各家配置里的钩子。
- **默认全归旧版，按家接。** 哪家代理的插件做好了，用户在内部版或预览版里点那一家的「接管」：拿掉它的旧钩子，换成 `fuyu relay`，记进还原单，能一键还回去。新钩子不占 47830，没接的几家照旧走旧版，所以两版能同时开。见 [PRD「数据」](../prd.md#数据)。
- **先后**：Claude Code 在 M2，Codex 在 M3，别家跟着自己的插件。远程电脑的会话和手机，等 M4 做好 `agent-remote`、`mobile-bridge` 再接，手机放最后。接这两样之前，请用户先在旧版里关掉同一样，不然两版会改同一台远程电脑、抢同一个 47821。
- **手机没接之前，已经接过来的那几家，审批到不了手机。** 手机连的是旧版，旧版收不到它们的审批。点「接管」时要写明这一条。
- **接之前，请用户在旧版里关掉两个开关**：「自动连接新 Agent」和「自动更新旧版连接」（`agentHooksAutoInstall`、`agentHooksAutoUpdate`）。不关的话，只要还有一家连着旧版，它每 10 分钟就会把没连的、过期的补装回来（K `agent_status/auto_hooks.rs:88-97`）。还给旧版时，提醒用户再打开。
- **新钩子不能长得像旧的。** 旧版靠两样认自己的钩子：文件名（opencode、MiMo、pi 的 `fuyu-island.js`，Grok、Copilot 的 `fuyu-island.json`，Antigravity 的 `config/plugins/fuyu/`），和配置里的 `fuyu-agent-` 字样（K `agent_status/mod.rs:176-178`、`hooks_state.rs:90-96`）。认出来又和它要写的不一样，就当成过期的。用户忘了关开关，或者在旧版里点一下更新，新钩子就被改回去。所以新版换文件名，命令里不带 `fuyu-agent-`，Codex 的标记块也别以 `# BEGIN Fuyu ` 开头（K `agent_status/codex_hooks.rs:208-211`）。
- 旧的 Antigravity 审批插件每次启动都重装自己的钩子（A `host.ts:223`），不看那两个开关。默认的 `turbo` 不装钩子，改过模式的人才会碰到。接 Antigravity 之前，要提示用户先在旧版里停用它。
- 开发时想试审批又不想接管，有现成的办法：`agent-approval.lane-<编号>.json`（K `agent_approval/lane_file.rs:8`）让旧脚本依次问多个端口，新版借它就能收到审批，不用动钩子。
- 换代后旧版不在了，第一次启动就把各家、远程和手机一起接过来：换掉旧钩子、改写 Antigravity 那套、提示 Codex 重新信任、接过手机。也记进还原单，退回旧版时照单还回去。

## 没核实的

- 每秒 10–20 MB 是小样折算的，那组数还含主程序那头的编解码，M0 要拿真实日志测。手机传 100 MB 文件那项，是两层 JSON 共约 310 MB 按这个速度，再加 133 MB 的 AES-GCM 按每秒 5–10 MB 估的。
- 数据量只来自一台 Mac。Windows 和轻度用户没数，会更小。
- 新命令放在带空格、带中文的路径下，三种壳能不能用同一行跑；它被删掉以后，各家 AI 工具报不报错。
- 新程序去读旧程序存的钥匙串条目弹不弹框。多半看两版的应用标识和签名是不是一样，没有试，因为会弹窗。
- 长期开着写的文件，Windows 会不会晚报变化。现在的代码每轮再看一眼时间，新版主程序也要照做。
- 新旧两版抢钩子的那几条只看代码推出来，没有同时跑过两版。在旧版里关掉手机远控，47821 是不是马上让出来，也没有试。
- 会话历史没有行为清单。手机远控只有锁屏提醒那部分（「手机推送」规则 10–17）。Antigravity 审批只有「审批与提问」的设置项和规则 6、7、13–15、28。开工前先补齐。手机远控有现成用例：`tests/unit/mobile/` 里 62 个文件用到它的代码，手机协议包自己还有 11 个测试文件。

## 附：每个功能的接口表

写契约和建插件文件夹时照这张表开头，之后以代码为准。

| 名字 | 批 | 验收对着 | 系统能力 | 提供 | 用到 | 放在哪 | 界面组件 |
|---|---|---|---|---|---|---|---|
| Claude Code<br>`agent-claude` | 1 | agents-and-messages.md「会话列表与状态」「钩子安装」里 Claude Code 和 Claude 桌面版那几条 | `fs`、`scan`、`http-server`、`process`、`timer`、`windows`、`accessibility` | — | `agents.harness/v1`、`approvals.source/v1`、`agent-usage.source/v1` | `settings` | `form`、`toggle`、`button`、`text` |
| 审批和提问<br>`agent-approval` | 1 | agents-and-messages.md「审批与提问」；Antigravity 审批看那一节的设置项和规则 6、7、13–15、28，其余没有行为清单，开工前先补 | `http-server`、`crypto`、`hotkey`、`timer` | `approvals/v1`、`approvals.source/v1` | `agents/v1`、`terminals/v1`、`ai/v1` | `banner`、`settings`、`command` | `text`、`icon`、`button`、`list`、`code`、`diff`、`markdown`、`choice`、`textarea`、`form`、`toggle` |
| AI 会话<br>`agents` | 1 | agents-and-messages.md「会话列表与状态」；「钩子安装」里的连接页 | `fs`、`scan`、`process`、`timer`、`windows` | `agents/v1`、`agents.transcript/v1`、`agents.control/v1`、`agents.harness/v1`、`agents.home/v1` | `terminals/v1`、`approvals/v1`、`screenshot.actions/v1` | `island.page`、`trail`、`widget`、`settings`、`command`、`tray`、`island.hover`、`onboarding.step`、`island.line` | `list`、`grid`、`text`、`time-text`、`badge`、`icon`、`button`、`empty`、`form`、`toggle`、`select`、`progress`、`context-menu`、`popover`、`sprite` |
| 会话提醒<br>`agent-notices` | 1 | agents-and-messages.md「完成/失败/等待的提醒」 | `audio`、`notify`、`windows`、`timer`、`fs` | — | `agents/v1`、`approvals/v1`、`push/v1` | `banner`、`settings` | `text`、`icon`、`button`、`list`、`markdown`、`form`、`toggle`、`slider`、`select`、`progress`、`preview` |
| Codex<br>`agent-codex` | 2 | agents-and-messages.md「会话列表与状态」「钩子安装」里 Codex 那几条 | `fs`、`scan`、`db`、`http-server`、`process`、`timer` | — | `agents.harness/v1`、`approvals.source/v1`、`agent-usage.source/v1` | `settings` | `form`、`toggle`、`text` |
| 终端和编辑器<br>`terminals` | 2 | agents-and-messages.md「会话列表与状态」里点会话跳回去、往终端发消息那几条 | `windows`、`process`、`accessibility`、`input`、`clipboard`、`power`、`fs` | `terminals/v1`、`terminals.host/v1` | — | `settings` | `form`、`button`、`text` |
| AI 额度<br>`agent-usage` | 2 | agents-and-messages.md「用量、额度与花费」里花费和 Token 历史以外的部分 | `net`、`secrets`、`process`、`fs`、`scan`、`db`、`crypto`、`timer` | `agent-usage/v1`、`agent-usage.source/v1` | `agents/v1` | `island.page`、`trail`、`widget`、`banner`、`settings` | `progress`、`metric`、`table`、`list`、`text`、`time-text`、`form`、`select`、`toggle`、`popover` |
| 防睡眠<br>`keep-awake` | 2 | agents-and-messages.md「防睡眠」 | `power`、`timer` | `keep-awake/v1` | `agents/v1`、`approvals/v1` | `island.header`、`settings` | `button`、`context-menu`、`time-text`、`form`、`toggle`、`select`、`text` |
| Antigravity<br>`agent-antigravity` | 3 | agents-and-messages.md「钩子安装」「会话列表与状态」里 Antigravity 那几条 | `fs`、`scan`、`db`、`http-server`、`accessibility`、`process`、`timer` | — | `agents.harness/v1`、`approvals.source/v1`、`agent-usage.source/v1` | `settings` | `form`、`toggle`、`text` |
| SSH 主机和隧道<br>`ssh-hosts` | 3 | agents-and-messages.md「远程电脑」里主机名单和 SSH 隧道那几条 | `process`、`fs`、`net`、`timer` | `ssh-hosts/v1` | — | `settings` | `list`、`form`、`button`、`toggle`、`text` |
| 远程电脑的会话<br>`agent-remote` | 3 | agents-and-messages.md「远程电脑」 | `fs`、`scan`、`http-server`、`crypto`、`process`、`timer` | — | `ssh-hosts/v1`、`agents.home/v1`、`approvals/v1` | `settings` | `list`、`form`、`button`、`text` |
| 推送到手机<br>`push` | 3 | agents-and-messages.md「手机推送」里 Bark 和聊天那几条 | `net`、`secrets`、`timer`、`power` | `push/v1`、`push.channel/v1` | — | `settings`、`onboarding.step` | `form`、`input`、`toggle`、`select`、`button` |
| 花费和 Token 历史<br>`agent-cost` | 3 | agents-and-messages.md「用量、额度与花费」里花费、预算和 Token 历史那几条 | `scan`、`db`、`net`、`timer` | `agent-cost/v1` | `agents.harness/v1`、`agent-usage/v1` | `island.page`、`settings` | `chart`、`metric`、`table`、`tabs`、`form`、`select` |
| 手机远控<br>`mobile-bridge` | 3 | agents-and-messages.md「手机推送」规则 10–17 只管锁屏提醒；其余没有行为清单，开工前先补。协议在 docs/architecture/plugins/ 的 mobile-agent-protocol.md、mobile-surface.md、mobile-push.md | `http-server`、`net`、`crypto`、`secrets`、`fs`、`blob`、`image`、`timer`、`power`、`audio`、`screen`、`windows`、`apps`、`input`、`accessibility`、`clipboard` | `mobile/v1` | `agents/v1`、`agents.transcript/v1`、`agents.control/v1`、`approvals/v1`、`agent-usage/v1`、`keep-awake/v1`、`todos/v1`、`clipboard-history/v1`、`media/v1`、`timers/v1`、`file-shelf/v1`、`actions/v1`、`commands/v1`、`messages/v1`、`app-look/v1` | `settings`、`banner` | `image`、`list`、`form`、`toggle`、`select`、`button`、`text` |
| 其余 17 家代理和 Orca<br>`agent-others` | 4 | agents-and-messages.md「会话列表与状态」「钩子安装」里各家那几条 | `fs`、`scan`、`db`、`http-server`、`process`、`windows`、`timer` | — | `agents.harness/v1`、`approvals.source/v1`、`agent-usage.source/v1` | `settings` | `form`、`toggle`、`text` |
| cc-connect<br>`cc-connect` | 4 | agents-and-messages.md「远程电脑」里 cc-connect 那几条；「手机推送」里聊天渠道 | `process`、`net`、`fs`、`archive`、`crypto`、`image`、`timer` | `cc-connect/v1` | `push.channel/v1`、`ssh-hosts/v1` | `settings` | `form`、`list`、`button`、`image`、`progress`、`text` |
| 会话历史<br>`agent-history` | 4 | 没有行为清单，开工前先补 | `fs`、`timer` | — | `agents/v1` | `island.page`、`settings` | `list`、`input`、`select`、`text`、`button`、`form`、`empty` |
