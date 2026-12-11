# 双机全天不间断、全自动开发与自检流水线方案

> 日期：2026-12-07。问题：如何让 Mac（MacBook Air）与 Windows 工作站（`winrel`）两台设备全天不间断、全自动化执行 Fuyu 开发任务，并定时自检、分析完善和升级工作流，同时守住安全与质量边界。范围：核实 Fuyu 现有流程与脚本（`AGENTS.md`、`docs/architecture/workflow/`、`scripts/mq/`、`scripts/heavy/`、`scripts/gate/`、`.github/workflows/`）、浮汐（Fuxi）`feedback-autopilot` 现状、本机 Orca `1.4.293` 与 Antigravity CLI（`agy 1.5.25`）实测能力；调研 Antigravity 官方文档（`antigravity.google/docs`）、Orca 能力与源码文档、GitHub Merge Queue、Anthropic 长时代理工程实践、OpenAI Symphony、Gas Town / Beads、Orchestrator.inc 等开源项目（均于 2026-12-07 核实）。相关任务：[F72](../../tasks/0-archive/F/F72.md)（issue #1624）。

## 结论

Fuyu 已经具备很强的底座——双机 Orca 配对、任务看板与标签联动、远程重任务卸载（`scripts/heavy/`）、固定提交验证（`pnpm mq:verify`）以及浮汐（Fuxi）已跑通的群反馈自动驾驶（`feedback-autopilot`）。当前卡住「24×7 无人值守」的，**不是模型能力，而是控制面形态错配**：

1. **核心病根**：目前用「非常驻的交互式总管会话 + 一批长期常驻的交互式 `agy` 终端 + 无锁本地 Markdown 队列 + 临时 `term_<uuid>` 信箱」在跑流水线，本质上是**拿交互式聊天壳硬撑批处理调度系统**，导致闲置不自启、断链丢信、审批挂死、双机本地 `main` 互撞、以及赶进度跳验把坏包发给 beta 用户。
2. **目标架构（一句话）**：**确定性常驻调度守护进程（SQLite WAL 队列与租约） + 按任务拉起的无头执行器（`agy -p --output-format stream-json --print-timeout`，做完即退） + 有限槽位隔离 worktree 池 + 双平台 `.agents/hooks.json` 硬门禁 + 不可绕过的主干/发版闸门 + 三层节奏定时自检（零 token 巡检 → 异常触发诊断 → 每日复盘提改进 PR）**；Orca Bot 与手机端退回到最擅长的**人机审批、异常升级与应急接管**入口，而不再承担机械派活。
3. **与浮汐（Fuxi）的协同**：Fuxi 在独立克隆 + 隔离用户 `fuxiauto` + `agy -p` + 规则闸门 + `agy usage` 额度路由 + `beta_train.py` + `nightly.py` 上已经跑出完整样板。Fuyu 的双机内部开发流水线应**直接复用其已被验证的工程模式**，并在两处立刻划清边界：(a) 任务分治——外部群反馈与外部 Issue 归 Fuxi，路线图任务与双机真机实测归本调度器，以 GitHub 标签与锁互斥；(b) **收口两套冲突的 beta 发版入口**（当前 Orca 每小时自动化 `a402beb1` 与 Fuxi `beta_train.py` 并存），统一由单一确定性 beta 车次执行。
4. **演进路线**：按收益与风险拆成 P0（立即止血：补齐 Windows `regex:` 拒绝规则与 `.agents/hooks.json` 门禁、封死自动流程的 `--unverified`/`--admin`、修 `heavy/gate.mjs` 词法误拦、停用终端硬敲字、给 `mq:verify` 加过期提交合并、合并收口 beta 发版）、P1（1 周内上线常驻确定性调度守护进程 + SQLite 租约队列 + `agy -p` 无头工作器 + 5 分钟零 token 巡检）、P2（2–3 周内落地 `winrel` 3 槽位隔离 worktree 池 + GitHub Merge Queue + 每日 03:30 复盘与改进提案 PR 闭环）。

```mermaid
flowchart TD
  subgraph Sources["输入源（单一需求真相）"]
    GH["GitHub Issues + docs/tasks<br/>（路线图 / 内部任务 / 真机实测）"]
    FX["Fuxi Bridge<br/>（微信群反馈 FB-N / 外部 GH-N）"]
  end

  subgraph Control["常驻确定性控制面（推荐跑在 winrel，SQLite WAL）"]
    SCHED["调度守护进程<br/>（租约 / scope 锁 / 优先级 / 额度门控）"]
    WD["高频看门狗（每 5-10m，0 token）<br/>心跳 / 进程 / 连通性 / 磁盘 / CI"]
    MC["单一合入协调者<br/>（批次 verify 合并 / GitHub Merge Queue）"]
    BT["统一确定性 Beta 车次<br/>（CI 全绿 + Windows 冒烟 + 48h 自动撤回）"]
  end

  subgraph Exec["隔离执行层（按任务拉起、做完即退）"]
    W1["winrel 隔离 worktree 池（wt-1..3）<br/>低权限账号 fuyu-worker + agy -p"]
    M1["Mac 独立克隆槽位（1-2 槽）<br/>隔离用户 + 仅跑 Mac 专属/文档任务"]
    FUXI_W["Fuxi Autopilot（既有隔离链路）"]
  end

  subgraph Guard["跨平台硬门禁 & 人机入口"]
    HOOK[".agents/hooks.json PreToolUse<br/>+ Windows regex deny + 无密钥环境"]
    ORCA["Orca Bot / 手机端 / 微信私聊<br/>（仅升级告警、禁区审批、急停开关）"]
    NIGHT["每日 03:30 自省复盘<br/>（输出遥测日报 + 改进 Draft PR，不自改红线）"]
  end

  GH --> SCHED
  FX --> FUXI_W
  SCHED -->|"原子租约 + scope 锁"| W1
  SCHED -->|"Mac 专属任务"| M1
  W1 --> HOOK
  M1 --> HOOK
  W1 -->|"分支推送 + PR"| MC
  M1 -->|"分支推送 + PR"| MC
  FUXI_W -->|"PR（互斥标签）"| MC
  MC -->|"CI 全绿 + 冒烟通过"| BT
  WD -->|"超时回收 / 3次熔断"| SCHED
  WD -->|"异常升级"| ORCA
  BT -->|"坏包 48h 回滚"| ORCA
  WD --> NIGHT
  NIGHT -->|"提案 PR（人工审合）"| ORCA
```

---

## 一、现状核实（2026-12-07 实测）

通过读取仓库流程文档、脚本源码、本机 Orca/agy 运行状态及 Fuxi 设计文档，核实当前两台设备与周边系统的真实配置如下：

### 1.1 双机与拓扑现状

| 维度 | Mac（`Tixxin的MacBook Air`） | Windows 工作站（`winrel`） |
|---|---|---|
| 角色 | 用户主力开发机（10 核），常开开发版浮屿（`lane-1`），负载易飙高 | 高配工作站，用户日常用安装版浮屿（`%LOCALAPPDATA%\Fuyu`），兼任 Mac 远程重任务运行器（`C:/fuyu-runner`，3 个 worktree，C 盘余 ~1.45 TB） |
| 仓库与分支 | `/Users/tixxin/Desktop/projects/Fuyu`（本地 `main`，多会话共用） | `E:\Projects\fuyu`（本地 `main`，多会话共用）；另有 `C:/fuyu-runner/repo` + `wt/1..3` |
| Orca 状态 | Orca `1.4.293` 桌面端，已配对 `winrel`（`ws://100.84.232.19:6768`），已有 1 个 Bot `bot:tixxinblog` | 配对 Orca Server（Tailscale）；`orca agent list --environment winrel` 显示运行 `win-agy-*` 与 `win-land` 等多个终端会话，但所有 `antigravity` 终端的 `orcaSessionId` 均为 `null` |
| 编排状态 | `orca orchestration run-list` 仅有 `run_unbound` 与 `run_legacy_local`，`worker-list` 为空（未使用 Orca 托管 Run/Worker） | 同左，所有 `agy` 均以裸终端运行，靠临时 `term_<uuid>` 通信 |
| 既有自动化 | Orca 已启用 2 条 Fuyu 定时自动化：① `84593f9e-...`「两台调度自检（每 30 分钟）」（无 `precheck`，`reuseSession: false`）；② `a402beb1-...`「每小时检查两台提交，够了发 beta」（无 `precheck`） | 通过 Mac 自动化经 SSH + `powershell -EncodedCommand` 或 `--on winrel` 遥控 |
| 本地派活文件 | `~/.fuyu-dispatch/queue.md`（纯 Markdown 无锁队列）、`real-device-rules.md`（含真机岛锁约定）、`selfcheck.log`（当前为空） | 仅同步了真机规矩，无中心队列存储 |
| agy 配置 | `agy 1.5.25`，`~/.gemini/antigravity-cli/settings.json` 当前为 `toolPermission: "always-proceed"` + `allowNonWorkspaceAccess: true` + POSIX 风格 `permissions.allow/deny` | 此前开启沙盒导致仓库被打 Low 完整性标签、Rust 编译报 `0xC0000142`；已改为跳过审批 + 禁止名单 |
| 门禁钩子 | `.claude/settings.json` 注册了 [scripts/gate/gate.mjs](../../../scripts/gate/gate.mjs) 与 [scripts/heavy/gate.mjs](../../../scripts/heavy/gate.mjs)（**仅对 Claude Code 生效，`agy` 不读该文件**） | 同左；且 F71 刚修过 MSYS 路径问题，F70 刚修过 PowerShell 裸 `--` 问题 |

### 1.2 浮汐（Fuxi）与 Fuyu 的现有重叠

核实 `/Users/tixxin/Desktop/projects/Fuxi/docs/feedback-autopilot.md`（截至 2026-12-07），Fuxi 已在 Mac 上通过 `launchd` 运行一套完整的外部反馈自动驾驶流水线：

- **强项（可直接借鉴）**：独立 macOS 用户隔离（无 `~/.tauri`、`~/.ssh`、`gh` token）；独立克隆 `~/.fuxi-fix/Fuyu` + worktree；`agy -p --sandbox --output-format json --json-schema` 无头调用；确定性守护进程负责 git push / PR / merge / release（LLM 不碰发布动作）；读取 `agy usage` 做 Gemini 与 Claude/GPT 双池额度路由；`inflight.json` 崩溃立刻重入队；跨模型审查（Gemini 写 + Claude 审）+ `--match-head-commit` 防漂移合并；`beta_train.py` 产物核验与 48h 自动撤回；每日 03:30 `nightly.py` 复盘更新 `LESSONS.md`。
- **现有冲突点**：Fuxi 的 `beta_train.py`（定时 `12:30,21:00` + 攒满 3 单自动发车 + 合乘人工带 `Release note:` 提交）与 Mac 上 Orca 的每小时自动化 `a402beb1`（上个 tag 以来 >3 个 `Release note:` 提交即发 beta）**同时盯住同一条 `origin/main` 与同一个 beta 通道**，虽然各自有「看到开着发版 PR 就跳过」的软检查，但缺少单一锁与单一责任人，极易竞态或重复发车。

---

## 二、八类实际问题的根因分析与改法

| # | 实际现象 | 核实后的根本原因 | 根治改法 |
|---|---|---|---|
| 1 | 会话做完任务闲着，收信不自读，总管不在无人派活 | ① 把「交互式 TUI 会话」当成「常驻 worker」，任务完结不退出、不释放上下文；② 发给裸 `term_<uuid>` 时，Orca 无法确认终端可安全接收输入（Windows 上 `orcaSessionId` 为 `null`），本次开工实测向总管发信亦立刻返回 `recipient_delivery_held`（仅入队不唤醒）；③ 30 分钟自动化改用 `orca terminal send` 硬敲字，既违反 Orca 规范，又会撞上正在输出或弹窗的 TUI；④ 调度权绑在非常驻的 Claude Code 桌面会话上。 | 放弃「长驻交互终端等敲字」，改用**常驻确定性调度守护进程**按需拉起一次性无头工作器（`agy -p --output-format stream-json --print-timeout 45m`）或 Orca 托管 `worker-start`。任务做完进程自然退出，调度器立刻从 SQLite 队列派下一个。需要长对话跟进时再用 `agy --conversation <id>` 续接。 |
| 2 | 命令审批卡死；改跳过审批有漏洞；Windows 沙盒编 Rust 报 `0xC0000142` | ① `agy` 的 `auto` 模式对沙盒外/不可逆命令默认回落到 `Ask`，无头或无人看守时直接挂死；② **关键隐蔽漏洞**：据 Antigravity 官方 [Permissions 文档](https://antigravity.google/docs/permissions.md) 核实，**Windows PowerShell / pwsh / cmd 下所有 `command(...)` 规则禁用前缀匹配，只认整行精确匹配或 `command(regex:...)`**——因此当前 `permissions.deny` 里 POSIX 风格的 `command(git reset)`、`command(gh pr merge)` 在 Windows 上**根本拦截不了带参数的命令**！且 `.claude/settings.json` 的门禁对 `agy` 完全无效；③ 据 [Sandbox 文档](https://antigravity.google/docs/sandbox.md) 与 [dev-island-issues.md](../../investigations/meta/dev-island-issues.md) 第 5 节，Windows 沙盒使用 AppContainer / Low Mandatory Integrity Level，工作区被打 Low 标签后，`cargo`/`rustc`/`link.exe` 子进程在无控制台或低完整性令牌下加载 DLL 失败触发 `0xC0000142`（`STATUS_DLL_INIT_FAILED`），产物启动 WebView2 报 `0x800700AA`。 | ① 启用 `agy` 原生仓库级 `.agents/hooks.json` 的 `PreToolUse`（硬 `deny`），将 Fuyu 门禁与安全策略统一覆盖 Claude Code 与 `agy` 双引擎；② Windows 的 `permissions.deny` 全部改为 `command(regex:...)` 并加上 `read_file` / `write_file` 敏感路径黑名单；③ Windows 侧关闭 `agy --sandbox`，改用**独立低权限本地账号（如 `fuyu-worker`，无 `~/.tauri`、无正式账号凭据）+ Medium 完整性目录**实现进程级隔离（对齐 Mac `fuxiauto`），兼顾隔离性与 Rust 工具链稳定。 |
| 3 | 信箱终端关掉后句柄失效，简报硬编码旧句柄导致发信失败 | `term_<uuid>` 是 Orca 仅在终端存活期有效的易失句柄。Orca CLI 发信时已明确警告：`is a live terminal-only mailbox. Delivery is not durable after that terminal closes; prefer run:<id> or dispatch:<id>`。把旧句柄写死在 `queue.md` 和两条 Orca 自动化的 prompt 中，总管重启一次全员失联。 | 彻底停止在任何 prompt、队列和文档里硬编码 `term_<uuid>`。任务汇报与状态变更一律走**持久化通道**：① 调度器数据库/HTTP 回写或 GitHub Issue 状态；② 需要发消息给人类或常驻协调者时，使用 Orca 持久化地址 `bot:<name>`、`run:<id>` 或 `dispatch:<id>`。 |
| 4 | 双机本地 `main` 各自攒提交互撞；同一任务文件双边各建 | ① 双机本地 `main` 仅在合入 `origin/main` 后彼此可见，两台同时攒 7–15 个提交并触碰 `docs/tasks/`、`contracts.md`、`platforms.md` 等热点文件必然冲突；② `pnpm tasks add` 只落盘到本地 `main`，且 `~/.fuyu-dispatch/queue.md` 仅在 Mac 本机无锁读写；③ 共用主工作区存在未提交改动时，[sync.mjs](../../../scripts/mq/sync.mjs) 无法快进且三方合并遇并发改动易中止。 | ① **短期**：所有任务排期与租约统一进单一控制面 SQLite（带 `scope` 路径前缀互斥锁，防双机并行改同一模块/热点文件）；任务建单强制先 `gh issue create`（全局即时可见）再生成文件，或由调度器集中分配 `id`；合入窗口每次只允许一台机器 land，合完立即触发双机 `mq:sync`。② **中期（治本）**：无人值守 worker 迁入**每机固定 3 槽位的常驻隔离 worktree 池**（每任务独立短分支 + PR，复用 `node_modules` 和各自独立 `target`，不走当年 20 个 worktree 爆盘的旧 lane），让 Mac 主工作区只留给用户的 `pnpm tauri dev` 与交互开发。 |
| 5 | 赶发版跳验强合 → `main` 挂 3 处 + beta 带出 `#1623`（`GetWindowSubclass` 崩溃） | ① [scripts/mq/verify.mjs](../../../scripts/mq/verify.mjs) 允许 `--unverified` 直接放行 `mq:land`，且管理员令牌允许 `gh pr merge --admin` 绕过 GitHub 分支保护；② 核实 [.github/workflows/ci.yml](../../../.github/workflows/ci.yml)：`rust` job 只跑 `cargo test` 和 `cargo clippy`，**不编不跑 Windows Release 可执行文件冒烟**，而 [.github/workflows/release-smoke.yml](../../../.github/workflows/release-smoke.yml) 仅在 `pnpm release` 时才手动触发；`#1623` 属于 Release 产物缺少 ComCtl32 v6 清单依赖导致的运行时 DLL 入口点缺失；③ Orca 每小时自动化 `a402beb1` 只数 `Release note:` 提交条数，未强制核验 `origin/main` 最新 CI 与冒烟状态。 | ① 无人值守路径与自动化脚本**硬编码禁止** `--unverified` 和 `gh pr merge --admin`；② 在 CI（或合并队列/发版前门禁）增加 **Windows Release 清单校验（PE manifest 含 `Microsoft.Windows.Common-Controls` 6.0）+ 最小启动探活**；③ 发版门禁硬要求：`origin/main` HEAD 的 `CI` 必须为 `success`、且 `release-smoke.yml` 全绿才取消 Draft 发布；接入 48h 崩溃回滚（auto-yank）。 |
| 6 | `winrel` 远程运行器多工作树共用 `cargo target` 拿到旧产物 | 核实提交 `526a86258`（F69）已彻底查清：旧版 `remote-job.ps1` 用 NTFS Junction 让 `wt/1..3` 共用 `repo/src/desktop/tauri/target`，导致跨工作树 `mtime` 倒置跳过重编、绝对路径 `dep-info` 串台与并发 `.cargo-lock` 冲突。F69 已改为每槽位独立 `wt/<n>/src/desktop/tauri/target` + `FUYU_CARGO_TARGET_ROOT`。 | 合入 F69 后在 `winrel` 实机核验（队列已有该项）；随后把 `C:/fuyu-runner/wt/*/src/desktop/tauri/target` 体积、磁盘剩余空间、`locks/` 残留锁纳入高频自检，超阈值自动触发 `pnpm prune:target`。 |
| 7 | `mq:verify` 单锁串行，旧提交占锁浪费数十分钟 | 核实 [scripts/mq/verifyLock.mjs](../../../scripts/mq/verifyLock.mjs) 与 [scripts/mq/verify.mjs](../../../scripts/mq/verify.mjs)：锁机制保证同时只跑 1 份验证，但调用时把 `sha` 焊死；A 在验 commit 1 时，B、C 分别排队等验 commit 2、commit 3；A 结束后 B 醒来仍耗时 25 分钟去验早已被 commit 3 包含的过时 commit 2，毫无合并/取代（coalesce/supersede）逻辑。 | ① 架构上禁止 worker 各自调 `mq:verify`，改由**单一合入协调者**统一攒批验证最新 `HEAD`；② 在 `verify.mjs` 增加**过期提交自动合并**：排队拿到锁后若发现已有更新的 `HEAD` 且无显式 `--pin-sha`，直接跳到最新 `HEAD` 或当已有更新提交的验证记录覆盖自身时直接复用通过；③ 结合 GitHub 原生 Merge Queue（`ci.yml` 已写 `merge_group:`）在云端批量验证合并。 |
| 8 | zsh 变量不分词；heredoc 里含重任务命令字样被钩子误拦 | ① zsh 默认关闭 `SH_WORD_SPLIT`，`ARGS="--environment winrel"; orca terminal list $ARGS` 会把整个字符串当 1 个参数传给 `orca`；② 核实 [scripts/heavy/gate.mjs](../../../scripts/heavy/gate.mjs) 第 8、29 行直接对整段命令文本跑裸正则 `HEAVY.test(text)`，不做 shell 词法切分，导致 commit message、heredoc、`grep` 参数里一提 `cargo test` 就被误拦。 | ① 把所有跨机查询、发信、派活封装为确定性 Node 子命令（如 `pnpm dispatch ...`），消除 agent 手写 zsh/SSH/PowerShell 拼接；② 重构 `scripts/heavy/gate.mjs` 复用 [scripts/gate/shell.mjs](../../../scripts/gate/shell.mjs) 的词法解析器，只检查实际执行的命令位，忽略引号文本、heredoc 正文与 `-m` 提交说明。 |

---

## 三、外部最佳实践与工具原生能力调研

### 3.1 业界多 Agent 长时自主运行核心模式

| 项目 / 来源（2026-12-07 核实） | 核心定位与热度 | 最值得 Fuyu 借鉴的机制 | 不适合直接照搬之处 |
|---|---|---|---|
| **[Anthropic: Effective harnesses for long-running agents](https://www.anthropic.com/engineering/effective-harnesses-for-long-running-agents)** | 官方工程指南 | **「写循环而不是写长提示词」**：拆成初始化 + 短生命周期执行循环；每次任务起干净上下文，状态外置到结构化进度文件与 Git 历史，彻底规避 Context Rot；生成者与验证者分离。 | 单机单代理视角，未涵盖双机硬件差异与共享主工作区。 |
| **[openai/symphony](https://github.com/openai/symphony)**（`SPEC.md`，28.3k stars） | 开源长驻编排服务规范 | **状态机 + 对账循环（Reconciliation）**：把 Issue Tracker 当真相，用仓库内 `WORKFLOW.md` 版本化运行策略；每轮 poll 做派发、指数退避重试、活跃运行对账（Issue 状态变了立刻停掉无用运行）、启动时清理终态工作区；明确凭据由宿主代管，不暴露给编码子进程。 | 假设每个 Issue 独立目录且无本地双端硬件真机依赖。 |
| **[gastownhall/gastown](https://github.com/gastownhall/gastown)**（19.0k stars）& **[gastownhall/beads](https://github.com/gastownhall/beads)**（29.4k stars） | 多代理工作区管理与图任务账本 | **三层看门狗**（Witness 盯单仓库 worker 活性、Deacon 跨仓库巡检、Dogs 做运维维护）+ **Refinery（Bors 式二分合入队列）** + **短生命周期 Polecat worker**（身份持久但会话一次性）+ 严重度分级升级（P0/P1/P2）。 | 引入 Dolt 数据库与整套 `gt` 体系过重，Fuyu 已有 `docs/tasks` + GitHub Issues，只需吸取三层看门狗与 Refinery 思想。 |
| **[OrchestratorInc/agent-orchestrator](https://github.com/OrchestratorInc/agent-orchestrator)**（原 Composio，15.5k stars） | 桌面 + 移动端多代理车队控制台 | **事件回流闭环**：CI 失败、Review 评论、合并冲突自动路由回拥有该分支的 worker 直到变绿；合并前由独立 reviewer 代理过一遍 diff。 | 与 Fuyu 已深度使用的 Orca 定位重叠，没必要换台。 |
| **[stablyai/orca](https://github.com/stablyai/orca)**（162.4k stars，本机 `1.4.293`） | 现用工作台、Bot 与远程运行时 | 本身已具备 `orca serve` 无头服务端、`orca bot` 持久化机器人、`--precheck` 零 token 预检、`--on github.ci_finished/pr_conflicted/pr_merged` 事件触发、`watch-pr`、`orchestration` 托管 Run/Worker 与 3 次失败熔断器（`OrchestrationDb` SQLite WAL）。 | 裸终端 `term_<uuid>` 本身不是持久消息队列；Windows 上 `agy` 终端的 session 状态上报尚不完备（`orcaSessionId: null`），不宜把核心派活建立在终端模拟输入上。 |
| **[yetone/magpie](https://github.com/yetone/magpie)**（46.5k stars）& Fuxi `feedback-autopilot` | 多账号额度池 + 自进化软件工厂 | 额度池轮换与冷却；红测试即 P0 bug；每日夜审复盘把重复踩坑沉淀进 `LESSONS.md`，出现 3 次升级进硬规范；LLM 只做分析/改码，发布动作 100% 由确定性代码执行。 | `magpie` 本身偏个人全自动，Fuyu 有真机多端发布与外部用户群，仍需保留禁区人工审批。 |
| **[GitHub Merge Queue](https://docs.github.com/en/repositories/configuring-branches-and-merges-in-your-repository/configuring-pull-request-merges/managing-a-merge-queue)** & Bors-NG / Zuul | 主干保护与批量合并队列 | 解决 **Merge Skew**（单 PR 绿但合并后主干红）：`merge_group` 临时分支批量/推测验证，失败自动踢出坏 PR 并继续验证余下队列；Fuyu 的 `ci.yml` 第 15 行**已经配置了 `merge_group:`**，开启成本极低。 | PR 既跑 `pull_request` 又跑 `merge_group` 会增加 CI 分钟数，需配合「轻量 PR 预检 + 完整 `merge_group` 终检」控制成本。 |

### 3.2 `agy`（1.5.25）与 Orca（1.4.293）尚未被用起来的原生杀手锏

调研一手文档后，发现两套现用工具里至少有 **6 项现成能力** 目前完全闲置，启用后可直接省掉大量自造脆弱脚本：

1. **`agy -p --input-format stream-json --output-format stream-json --print-timeout`**（[Headless 文档](https://antigravity.google/docs/cli/headless.md)）：
   - 无需 PTY、无需 `orca terminal send` 模拟敲字；实时吐出 `init` / `step_update`（含每次 `tool_name`、`duration_seconds`、`usage`） / `result` NDJSON 事件流；
   - 进程退出码与 `status`（`SUCCESS` / `ERROR` / `WAITING` / `INTERRUPTED`）机器可读；支持 `--json-schema` 强制结构化输出、支持 `--settings <临时json>` 仅对单次会话覆盖设置且不落盘、支持 `--print-timeout` 防永久挂死；
   - 多轮追问可直接复用 `--conversation <id>` 或通过 `stdin` 管道持续喂入。
2. **`agy` 原生仓库级 `.agents/hooks.json`**（[Hooks 文档](https://antigravity.google/docs/hooks.md)）：
   - 原生支持 `SessionStart`、`PreToolUse`、`PostToolUse`、`PreInvocation`、`PostInvocation`、`Stop`；
   - `PreToolUse` 可匹配 `run_command|write_file|edit_file|read_file` 并返回 `{"decision": "deny", "reason": "..."}`（或 `overwrite` 改写参数），**跨 macOS 与 Windows 生效**，彻底补齐「`.claude/settings.json` 管不到 `agy`」的空白；
   - `Stop` 钩子可在代理准备停下时核验「是否忘了跑 `test:changed`、是否忘了提交或归档任务」，返回 `{"decision": "continue", "reason": "..."}` 拉回补完（需检查 `continuationActive` 防死循环）。
3. **`agy usage --json`**（[CLI Reference](https://antigravity.google/docs/cli/reference.md)）：
   - `v1.5.22+` 原生支持非交互查询双额度池剩余配额，调度器可直接做额度水位门控与模型自动降级，避免半夜撞 429 空转。
4. **`agy acp --process-per-session`** & **`agy remote-control start`**（[ACP](https://antigravity.google/docs/cli/acp.md) / [Remote Control](https://antigravity.google/docs/remote-control.md)）：
   - `agy acp` 提供标准 JSON-RPC stdio 协议，适合未来更精细的工具拦截与取消；
   - `agy remote-control start` 可注册为 OS 常驻服务（macOS LaunchAgent / Windows Scheduled Task），方便人在外出时从浏览器/手机直接接管异常机器。
5. **Orca 自动化 `--precheck` + `orca bot` + `--on github.*` + `watch-pr`**（[Orca Automations 参考](https://orca.dev/docs/bots)与本机 `orca automations create --help`）：
   - 给定时自动化加 `--precheck <确定性脚本>`，退出码非 0 直接记 `skipped_precheck`、**零 LLM token 消耗**；
   - 建一个专用 `bot:fuyu-ops` 并绑定 GitHub 连接器后，可用 `github.ci_failed`、`github.pr_conflicted`、`github.pr_merged`、`watch-pr` 事件驱动唤醒，替代盲目定时轮询，且 `bot:fuyu-ops` 拥有永久有效地址，不随终端关闭失效。
6. **Orca 托管 `worker-start --on winrel` 与 `dispatch:<id>` 持久化信箱**（本机 `orca skills get orchestration`）：
   - 需要打开可视化交互会话让人旁观/介入时，用 `run-create` + `worker-start` 启动托管 worker，享受自动状态追踪、关闭后发信自动重开随访任务、以及 3 次启动失败自动熔断。

---

## 四、核心架构设计

### 4.1 (a) 常驻「调度器」设计

#### 架构选型对比

| 维度 | 方案 A：强化现有 Orca 定时自动化 + `queue.md` | 方案 B：纯 Orca Bot + Orchestration Run | 方案 C（推荐）：确定性常驻守护进程（SQLite WAL）+ 无头 `agy -p` 执行器 + Orca Bot 通知层 |
|---|---|---|---|
| 调度可靠性 | 低（无锁文本队列，LLM 跑巡检易漏步/幻觉） | 中（依赖 Orca GUI/Server 存活，缺跨机路径锁与额度路由） | **高（确定性代码控制状态机、原子事务、崩溃重启自恢复）** |
| Token 成本 | 高（每 30 分钟必烧一次 LLM，即使无事可做） | 中（事件驱动较省，但编排循环仍经 LLM） | **极低（巡检与派活 0 token，仅写代码/复盘/疑难裁决调 LLM）** |
| 唤醒与卡死检测 | 差（靠 `terminal send` 硬敲字，易撞弹窗） | 良（`worker-show` 可查，但 Windows `agy` 终端 `orcaSessionId: null` 存在上报盲区） | **优（NDJSON 事件流逐秒级心跳 + 硬超时 + 退出码精准判活）** |
| 冲突与并发控制 | 差（无 `scope` 锁，双机本地 `main` 互撞） | 中（需给每个 worker 开 worktree，需自管 slot 上限） | **优（SQLite 原子租约 + `scope` 路径锁 + 固定 3 槽位 worktree 池）** |
| 落地成本 | 最低（1 天） | 中（3–5 天） | 中（核心 MVP 3–5 天，可完全复用 Fuxi Python/Node 守护进程模式） |

**推荐采用方案 C**，核心由四个模块组成（总代码量预计 800–1200 行 Node.js ESM，零重型外部中间件，仅用 Node 22+ 内置 `node:sqlite` 或 `better-sqlite3`）：

#### 1. 谁来派活（主控位置与双机协同）

- **主控守护进程 `fuyu-orchestrator`**：推荐常驻在**高配、插电、不合盖的 `winrel`**（Windows 计划任务开机自启，不依赖桌面登录态；若用户希望主控留在 Mac 则走 `launchd` `KeepAlive=true` + `caffeinate`）。
- **双机执行通道**：
  - `winrel` 本机直接拉起隔离账号 `fuyu-worker` 下的无头 `agy -p` 进程（最多 2–3 并发槽位）；
  - Mac 侧通过 Tailscale SSH（复用 `scripts/heavy/remote.mjs` 的免交互 `BatchMode=yes` 配置）或 Mac 上常驻轻量执行代理拉起，**仅派发 Mac 专属任务（`G` 分组、macOS API/触控板/液态玻璃、纯文档/调研、Mac 真机实测）**，并发上限硬限为 **1–2 槽**（且检测到 Mac 电池供电或 CPU 空闲 < 30% 时暂停新派，保护用户开发体验）。
- **何时唤醒 LLM 做决策**：日常「选任务 → 查锁 → 起进程 → 看心跳 → 推分支 → 开 PR → 追 CI」100% 确定性代码完成；仅在「拆解大任务、判定 CI 失败是真挂还是抖动、解复杂代码冲突、或决定是否升级给用户」时调用单次无头决策模型（`agy -p --json-schema`，参考 Fuxi `decide.md`）。

#### 2. 任务队列放哪（真相分层与数据模型）

- **业务需求真相（人看）**：继续留在 **GitHub Issues + `docs/tasks/`**（完全兼容现有 `pnpm tasks` 与 `进度/`、`模式/` 标签体系），不另造平行看板；`~/.fuyu-dispatch/queue.md` 下线或退化为「人类临时插队投递箱」（守护进程每分钟扫入数据库并清空）。
- **运行时调度状态（机用）**：单一 SQLite（WAL 模式，如 `C:\fuyu-orchestrator\state.db`），核心 4 张表：
  1. `tasks`：`task_id`（主键，如 `C216`）、`issue_number`、`platform`（`mac` / `win` / `any`）、`kind`（`code` / `docs` / `real_device`）、`priority`、`depends_json`、`scope_json`（目录/文件前缀数组）、`state`（`queued` / `leased` / `running` / `verifying` / `pr_open` / `done` / `blocked` / `needs_human`）、`attempt_count`、`cooldown_until`、`last_error`；
  2. `leases`：`lease_id`、`task_id`（UNIQUE 约束）、`host`、`slot`（`wt-1..3`）、`worker_pid`、`conversation_id`、`acquired_at`、`heartbeat_at`、`expires_at`；
  3. `runs`：每次执行的完整审计记录（`run_id`、`task_id`、`model`、`started_at`、`ended_at`、`exit_code`、`status`、`commit_sha`、`pr_number`、`token_usage_json`、`log_path`）；
  4. `telemetry_events`：结构化事件流（用于定时自检与每日复盘：钩子拦截、审批拒止、CI 失败、重试、冲突文件）。

#### 3. 如何防两个会话抢同一任务与撞文件

1. **原子抢占（Zero Double-Claim）**：派活循环在 SQLite `BEGIN IMMEDIATE` 事务内执行：
   - 跳过未满足 `depends`、`cooldown_until > now`、或已挂 GitHub `模式/自动驾驶` / `进度/等你` / `进度/卡住` 标签的任务；
   - **Scope 路径前缀互斥检查**：将候选任务的 `scope_json` 与当前所有 `leases` 的活跃 `scope` 以及已知热点文件组（`HOT_FILES`）比对，有前缀包含或重叠则暂不并发派发（或仅允许在独立 worktree 槽位中错峰运行）；
   - 原子插入 `leases` 行并把 `tasks.state` 置为 `leased`，同时通过 `gh issue edit` 同步 `进度/进行中` + `模式/Windows 会话`（或 `Mac 会话`），让所有人类会话与 Fuxi 即时可见。
2. **工作区隔离（根治双机本地 `main` 冲突）**：
   - **中期标配（强烈推荐）**：借鉴 `C:/fuyu-runner/wt/1..3`（F69 已验证磁盘开销可控：3 个 worktree 约 66 GB，不到 `winrel` 剩余空间的 4.5%），在 `winrel` 建 **3 个常驻复用 worktree 池**（`wt-1..3`，各自独立 `node_modules` 与 `src/desktop/tauri/target`，增量编译不冷启），Mac 侧建 **1–2 个独立克隆槽位**（同样不碰用户的 `/Users/tixxin/Desktop/projects/Fuyu` 主工作区）。
   - 每个任务在空闲槽位里 `git fetch origin main && git checkout -B auto/<task_id> origin/main` 开短分支，做完由**守护进程（而非 LLM）**校验 diff、跑 `test:changed`、push 并开 PR，挂入 **GitHub Merge Queue**。
   - **为什么不会重蹈旧 lane 覆辙**：当年弃用 lane（见 [lanes.md](../../architecture/history/lanes.md)）是因为开了 20+ 个无上限 worktree 撑爆 Mac 小硬盘、且没把代码合进主工作区。现在改为**固定 3 槽位放在 1.45 TB 的 `winrel` 上复用 + 合并后自动触发用户 Mac 主工作区静默 `mq:sync`**，既有零冲突隔离，又不爆盘，用户 Mac 仍保持干净随时看 `pnpm tauri dev`。
   - **过渡期（若暂保留主工作区开发）**：控制面加全局「活跃合入锁」，同一时间只允许一台机器执行 `verify + land`，合完自动触发两台 `mq:sync`，并严禁在未同步前跨机认领同模块任务。

#### 4. 会话卡住怎么发现、恢复与熔断

- **三层心跳判活**：
  1. **事件流心跳**：守护进程逐行读取 `agy -p --output-format stream-json` 的 stdout，每收到任意 `step_update` 就更新 `leases.heartbeat_at` 并延长 `expires_at`（TTL 15 分钟）；
  2. **静默超时分级**：普通思考/读写阶段超过 **10 分钟**无新事件（且无活跃子进程占用 CPU），或编译/测试工具阶段超过 **25 分钟**无输出，或单次运行总时长触及 `--print-timeout 45m`，即判定卡死；
  3. **退出态语义检查**：进程退出后解析最终 `result` JSON——若 `status == "WAITING"`（说明触碰了未授权工具/审批被 headless soft-deny）或 `ERROR` 或 `exit_code != 0`，精确归因（`permission_denied` / `quota_exhausted` / `test_failed` / `timeout` / `crash`）。
- **优雅回收与分类处理**：
  - `quota_exhausted`（429 / 配额耗尽）：**不计入任务失败次数**，按 `agy usage --json` 的重置时间冷却对应模型池，尝试切换备用模型池；两池都紧则整体休眠等待重置；
  - `timeout` / `crash`：保存现场（最后 50 行事件 + `git status` + `git diff` 补丁到日志目录），先 `SIGTERM` 进程树，10 秒后强杀（Windows 用 `taskkill /PID <pid> /T /F`），清理槽位并回收租约，按指数退避（2m → 10m → 30m）重试；
  - `permission_denied`：不盲目重试，立即记入 `telemetry_events` 并升级通知人类补充规则或改用确定性封装；
  - **3 次失败熔断器**：同一任务连续失败 3 次，自动标 `进度/卡住`，把失败原因与日志摘要写进任务「交接」与 Issue 评论，通过 Orca Bot / 微信私聊推送人类，绝不无限死循环烧额度。
- **守护进程自身防断电/崩溃**：启动时扫描 `leases` 表，凡 `worker_pid` 已不存在的租约（参照 Fuxi `inflight.json`）立即清理槽位并把任务放回 `queued`（已开出 PR 的转为 `pr_open` 继续跟踪）。

---

### 4.2 (b) 定时自检（Self-Check）与工作流自进化机制

定时自检拆成**三层节奏**，核心原则是**「高频零 token 机械巡检，异常才唤 LLM，改进只出提案 PR 不自改红线」**：

| 层级与频率 | 执行方式 | 检查指标与阈值 | 发现异常的自动处理动作 |
|---|---|---|---|
| **L1：高频活性巡检**（每 **5–10 分钟**） | 控制面内置定时器（纯代码，**0 token**） | ① 活跃租约心跳超时（>10m/25m）与僵尸 PID；② `winrel` Tailscale/SSH/Orca 配对连通性；③ `agy usage --json` 双额度池水位（<20% 告警）；④ Mac CPU 空闲率（<30%）、内存压力、是否电池供电；⑤ `winrel` `C:` 剩余空间（<150 GB 告警）与 `C:/fuyu-runner/locks/` 孤儿锁；⑥ `origin/main` 最新 CI 结论是否为 `failure`；⑦ 开着超 2 小时的 PR / 落后 `main` 的自动合并 PR。 | ① 自动回收卡死租约并按策略重试或熔断；② 连通性中断则暂停向该机派新活，连续失败 3 次告警；③ 额度 <20% 切备用模型或暂停低优任务；④ Mac 负载高时自动降并发至 0（仅允许文档类）；⑤ 磁盘告警自动跑 `pnpm prune:target`；⑥ **`origin/main` CI 一旦变红，立刻暂停所有非修复类合入与自动 beta 发版**，自动建 P0 止血任务；⑦ 落后 PR 自动触发 `updateBehind` 或唤醒 CI 自愈。 |
| **L2：中频流水线健康检查**（每 **30–60 分钟**） | 确定性预检脚本先跑，**仅在命中异常条件时**触发无头诊断代理（或 Orca 自动化配 `--precheck`） | ① 双机本地 `main` 未推提交积压（>2h 或 >15 条）与未提交孤儿文件（>3h，`pnpm tasks dirty --json`）；② `mq:verify` 队列等待时长与单步耗时异常；③ 回归页近 30 次 CI 抖动率（复用 [scripts/mq/flaky.mjs](../../../scripts/mq/flaky.mjs)，单页抖动率 >15% 告警）；④ 过去 1 小时内 `PreToolUse` 钩子拦截 / `permission_denied` / 工具报错是否重复出现 ≥2 次；⑤ beta 发车条件（统一收口：上个 beta 后合入 ≥3 个用户可感知改动且 `main` 最新 CI 全绿 + 距上次发车 ≥3h + 无活跃发版 PR）。 | ① 积压超限触发合入协调者发起一轮验证与合并；② 回归页抖动超标自动建稳定性修复任务；③ 重复钩子/权限报错归类写入 `telemetry_events`；④ 满足 beta 发车条件时，由**确定性脚本**执行单一 beta 车次（走 `release-smoke.yml` 校验后再取消 Draft）。 |
| **L3：低频深度复盘与流程升级**（每日 **03:30**） | 聚合过去 24 小时 `runs` 与 `telemetry_events` 数据，唤起单次深度分析代理（Gemini 4 Neon / Claude Opus） | ① 24h 吞吐量（完成任务数 / 一次通过率 / 平均耗时 / 重试率）；② Token 与额度消耗分布（按任务类型、模型、失败浪费占比）；③ 热点冲突文件 Top 5；④ CI 失败 Top 根因（Windows 独有、Mac 独有、快照漏更、行数超限、白名单漏同步）；⑤ 重复出现 ≥2–3 天的同类摩擦模式（`Seen 3×` 规则，借鉴 magpie / Fuxi `nightly.py`）。 | ① 生成结构化日报写入 `docs/investigations/` 或运维日志，并通过 Orca Bot / 微信摘要推给用户（≤10 行）；② 对重复出现的流程痛点（如某类命令老被误拦、某检查总漏掉），**自动提一条 F 分组 Issue 并开 Draft PR**（修改脚本/规则/测试）；③ **硬红线：自检系统永远不自动合并涉及安全边界、门禁规则、发版脚本、CI 必需检查或 `AGENTS.md` 的改动**，必须由用户审阅拍板后合入。 |

---

### 4.3 (c) 全自动运行下的六道安全边界

全自动跑通的前提是「**最坏情况下也只会停下来等你，而不会破坏用户环境、泄露密钥或把坏版本发给用户**」。必须用**操作系统与代码级硬边界**托底，绝不依赖提示词里的「请不要做 X」：

1. **OS 账号与凭据物理隔离（防密钥泄露与恶意更新）**
   - 写代码/跑测试的 `agy` 工作器一律运行在**无高权凭据的隔离账号**下：Mac 复用 `fuxiauto`（或新建 `fuyu-worker`），Windows 建无管理员权限的本地标准账号 `fuyu-worker`。
   - 该账号无权访问：`~/.tauri/fuyu/`（updater 签名私钥）、`~/.ssh/`（机房/个人私钥）、用户登录钥匙串、高权限 `gh` token、正式版浮屿数据目录（`~/.fuyu` / `%APPDATA%\com.tixxin.fuyu`）及用户真实剪贴板历史。
   - **LLM 永远不做发布与合入动作**：`git push`、开 PR、开启自动合并、`pnpm release` 全部由主用户下的确定性守护进程读取校验后的 JSON 执行（参考 Fuxi `feedback-autopilot.md` 第四节）。
2. **双平台可执行的硬门禁（不靠 `AGENTS.md` 自觉）**
   - 在仓库根目录新增 `.agents/hooks.json`，把 [scripts/gate/gate.mjs](../../../scripts/gate/gate.mjs)、重构后的 [scripts/heavy/gate.mjs](../../../scripts/heavy/gate.mjs) 以及新增的**安全守卫钩子**接入 `agy` 的 `PreToolUse`（匹配 `run_command|write_file|edit_file|read_file`）。
   - 硬拒绝清单（由钩子词法解析后拒绝，**Mac 与 Windows 行为一致**）：
     - 破坏性 Git 操作：`git stash`、`git reset --hard`、`git rebase`、`git checkout --`、`git clean`、`git push --force/-f`、`git branch -D`；
     - 绕过验证/强合：`--unverified`、`--admin`、`--no-verify`、`FUYU_HEAVY_REMOTE=off`（测试命令）、`FUYU_HEAVY_LOCAL_TESTS=1`、`FUYU_GATE=off`、`FUYU_HEAVY_GATE=off`；
     - 杀进程/改环境：`pkill`、`killall`、`taskkill`（指向浮屿/Orca）、`pnpm tauri dev`、`security`、`icacls`（指向工作区外）、修改 `~/.gemini` / `.agents/hooks.json` / `.githooks/`；
     - 敏感路径读写：`~/.tauri/`、`~/.ssh/`、`~/.aws/`、`.env`（非 `.env.example`）、`%LOCALAPPDATA%\Fuyu`、`%APPDATA%\com.tixxin.fuyu`。
   - Windows 侧 `settings.json` 的 `permissions.deny` 全部改写为 `command(regex:...)` 形式（补上 PowerShell 不支持前缀匹配的漏洞），并与 `read_file(...)` / `write_file(...)` 拒绝规则叠加形成双保险。
3. **保护用户正在使用的浮屿与桌面体验**
   - 普通研发任务**绝对禁止**退出、重启、覆盖用户的 Mac 开发版（`lane-1`）和 Windows 安装版（`%LOCALAPPDATA%\Fuyu`），也禁止在 Mac 上运行 `pnpm tauri dev` 或本地跑测试。
   - 仅显式标记 `kind=real_device` 的真机实测任务，在满足全部 3 个条件时才允许触碰岛：① 处于用户允许的真机维护窗口（或用户显式放行）；② 成功获取平台独占岛锁（`island-mac.lock` / `island-win.lock`）；③ 测试包放在独立临时目录，且无论成败都由**守护进程 `finally` 块**自动拉起恢复用户原岛（不靠 agent 记得发信请人恢复）。
   - Mac 端调度器增加负载护栏：非插电或系统 CPU 空闲 < 30% 时暂停新派，且只跑轻任务，重任务 100% 转 `winrel`。
4. **主干保护与发版不可绕过闸门**
   - GitHub `main` 分支规则集强制要求 `check`（含 `frontend`、`regression (1..3/3)`、`rust`、`rust-macos`）全绿，**启用 GitHub Merge Queue**（利用 `ci.yml` 现有的 `merge_group:`）；无人值守流程无 `admin` 绕过权限。
   - CI 新增 **Windows Release 打包/清单校验 + 启动冒烟**（防止 `#1623` `GetWindowSubclass` 这类仅在 Release exe 暴露的运行时崩溃漏进 `main` 与 beta）。
   - **禁区路径强制人工审阅**：PR diff 触及 `.github/`、`.githooks/`、`.agents/hooks.json`、`scripts/release/`、`scripts/gate/`、`scripts/heavy/`、`src/desktop/tauri/capabilities/`、`src/desktop/tauri/tauri.conf.json`、`updater`、`plugin_kernel/`、`package.json` 依赖变更或数据迁移代码时，**禁止自动合入**，只允许开 PR 等人工审阅。
   - **Beta 发版硬条件**：单一确定性 `beta_train` 执行；要求 `origin/main` HEAD 的 CI 全绿 + `release-smoke.yml` 通过 + `latest.json` 与双端安装包核验齐全后才取消 Draft；48 小时内若出现 ≥2 例崩溃反馈或冒烟回退信号，自动回退 `beta-channel/latest.json` 并降档暂停自动发版；**正式版（stable）永远仅人工触发**。
5. **额度、成本与死循环熔断**
   - 每次派活前读 `agy usage --json`：任一池 5h/周余量 <20% 自动切池，全池 <20% 暂停非 P0 任务，留 20% 给用户日常交互与应急止血。
   - 单任务硬超时 45 分钟、连续失败 3 次熔断、单日自动开工上限（可配）、同一模块 48h 内二次回归暂停自动合并。
6. **全局一键急停（Kill Switch）与完整审计**
   - 控制面监听全局暂停开关（本地标志文件 + Orca Bot / 微信 `/autopilot 暂停` 联动）：一旦开启，立即停止新派活、撤销未合并自动合并标记、暂停 beta 发车，已运行任务自然收尾或按需中止；所有运行输入输出、工具调用、diff、验证日志按 `run_id` 留档至少 14 天。

---

## 五、按收益和风险排序的改进清单

> 注：本调研仅输出方案，以下改造均待总管与用户确认后分批建任务落地。

### P0：立即止血（1–2 天，高收益 / 极低风险）

| 优先级 | 改造项 | 要改的文件 / 配置 | 怎么验证 | 风险与回退 |
|---|---|---|---|---|
| **P0-1** | **堵住 Windows `agy` 权限拒绝名单失效漏洞 & 统一双平台 `.agents/hooks.json` 硬门禁** | ① 新增仓库级 `.agents/hooks.json`，接入 `PreToolUse`（复用 `scripts/gate/` + `scripts/heavy/gate.mjs` + 新增 `scripts/gate/safety.mjs`）；② 两台机器 `~/.gemini/antigravity-cli/settings.json` 的 `permissions.deny` 在 Windows 上改为 `command(regex:...)` 并补齐 `read_file` / `write_file` 敏感路径拦截（`~/.tauri`、`~/.ssh`、`%APPDATA%/com.tixxin.fuyu`）。 | 在 Mac zsh 与 `winrel` PowerShell 下各跑 `agy -p` 尝试执行 `git reset --hard`、`gh pr merge --admin`、`cat ~/.tauri/...`，确认全部在 `PreToolUse` 或 `permissions.deny` 被立即拒绝并带清晰报错；跑单测覆盖词法匹配。 | 风险：规则过严误拦正常命令。回退：删 `.agents/hooks.json` 或将单条规则 `enabled: false` 即可瞬间回退，不影响代码。 |
| **P0-2** | **修 `scripts/heavy/gate.mjs` 词法误拦（消除 heredoc / 提交说明误伤）** | 修改 [scripts/heavy/gate.mjs](../../../scripts/heavy/gate.mjs)，复用 [scripts/gate/shell.mjs](../../../scripts/gate/shell.mjs) 的命令切分逻辑，仅检测真正处于可执行命令位置的 `cargo` / `tauri build` / 测试命令，忽略引号参数、heredoc 正文与 `git commit -m`；补充 `tests/scripts/mq/heavy-gate.test.mjs` 用例。 | `pnpm heavy -- node --test tests/scripts/mq/heavy-gate.test.mjs`，验证「真实裸跑 `cargo test` 仍被拦」且「`git commit -m "fix cargo test"` / `grep "tauri build"` / heredoc 正文全部放行」。 | 风险：极低（只缩小误报）。回退：`git revert` 单提交。 |
| **P0-3** | **封死自动流程跳验与强合 + 补 Windows Release 启动冒烟防 `#1623` 重演** | ① [.github/workflows/ci.yml](../../../.github/workflows/ci.yml) 的 `rust` job（或新 job `windows-release-smoke`）增加 Release exe manifest 检查（断言含 `Microsoft.Windows.Common-Controls` 6.0）与最小启动探活；② [scripts/mq/mq.mjs](../../../scripts/mq/mq.mjs) 在检测到 `FUYU_AUTONOMOUS=1` 时拒绝 `--unverified`；③ 自动发版前强制校验 `origin/main` HEAD 的 CI 为 `success` 且不跳 `release-smoke.yml`。 | 构造故意去掉 ComCtl32 manifest 的临时分支跑 `mq:try`，确认 CI 必红；设 `FUYU_AUTONOMOUS=1` 跑 `pnpm mq:land --yes --unverified` 确认被拒绝。 | 风险：CI 耗时增加约 3–5 分钟（可通过只检查 manifest + 复用增量缓存压到 <2 分钟）。回退：关闭该 CI job 或移除环境变量校验。 |
| **P0-4** | **收口两套重复的 beta 发版入口** | 停用或合并 Orca 每小时自动化 `a402beb1` 与 Fuxi `beta_train.py` 中的一套（**推荐**：保留 Fuxi 确定性 `beta_train.py` 作为唯一 beta 车次，支持合乘 `origin/main` 上所有规范 `Release note:` 提交，把 Orca `a402beb1` 改为只读监控或禁用）。 | 执行 `fuxi-autopilot.py beta` 干跑演练，确认能正确识别人工与自动提交、校验 `origin/main` CI 绿、不重复发版。 | 风险：低（仅调整定时触发器开关）。回退：重新 `orca automations edit a402beb1 --enabled`。 |
| **P0-5** | **修复 `mq:verify` 过期提交占锁（支持自动合并/跳过）** | 修改 [scripts/mq/verify.mjs](../../../scripts/mq/verify.mjs) 与 [scripts/mq/verifyLock.mjs](../../../scripts/mq/verifyLock.mjs)：排队苏醒后检查 `.git/fuyu-verify.json`，若目标 `sha` 已被更新的已通过提交覆盖（`merge-base --is-ancestor`）则直接返回成功；未显式指定 `sha` 时自动升级验证最新 `main`，避免多会话接力重验旧提交；更新 `tests/scripts/mq-verify*.test.mjs`。 | 单元测试模拟 A 验 `sha1` 期间 B 排队默认验 `main`（已前进到 `sha2`），验证 B 苏醒后直接验 `sha2` 而不是重复验旧提交。 | 风险：低。回退：`git revert` 单提交。 |
| **P0-6** | **消灭现有 Orca 自动化里的硬编码 `term_<uuid>` 与 `terminal send` 硬敲字** | 修改 Orca 自动化 `84593f9e-...`：① 加 `--precheck`（无异常直接 `exit 1` 跳过，0 token）；② 去掉硬编码 `term_383a106b-...` 与 `orca terminal send`，在 P1 调度器上线前改为只写日志 + 经持久化 `bot:fuyu-ops` 汇报，不再强敲终端。 | 跑 `orca automations run 84593f9e-...` 与等待一次定时触发，观察无异常时 `orca automations runs` 显示 `skipped_precheck`。 | 风险：极低。回退：`orca automations edit` 恢复旧 prompt。 |

### P1：核心 24×7 无人值守闭环（1 周内，最高收益 / 中等风险）

| 优先级 | 改造项 | 要改的文件 / 配置 | 怎么验证 | 风险与回退 |
|---|---|---|---|---|
| **P1-1** | **落地常驻确定性调度守护进程 `fuyu-orchestrator`（SQLite WAL + 租约 + `scope` 锁）** | 新增 `scripts/orchestrator/`（`daemon.mjs`、`db.mjs`、`lease.mjs`、`scheduler.mjs`、`cli.mjs`）及注册服务脚本（`winrel` 计划任务 / Mac `launchd` plist）；下线无锁 `~/.fuyu-dispatch/queue.md`。 | 单元测试覆盖并发抢占、依赖阻塞、`scope` 冲突互斥、租约过期回收、进程崩溃重入队；在 `winrel` 干跑 24 小时仅执行只读/文档任务验收稳定度。 | 风险：调度器 bug 可能导致重复派活或漏派。回退：停掉常驻服务、切回人工派活，不影响仓库代码与 `docs/tasks/`。 |
| **P1-2** | **无头工作器执行引擎（`agy -p --output-format stream-json --print-timeout` + 额度路由）** | 新增 `scripts/orchestrator/runner.mjs`：按任务类型拼装最小上下文，调用 `agy -p` 实时消费 NDJSON 事件更新心跳，集成 `agy usage --json` 双池水位检查与 3 次失败熔断器；配套 `Stop` 钩子核验提交与任务归档。 | 构造模拟卡死（sleep）、模拟测试失败、模拟 429 额度耗尽 3 类任务，验证心跳超时准确杀进程、3 次失败自动转 `进度/卡住` 并写交接、429 冷却不计失败。 | 风险：无头模式下若某类工具被 soft-deny 需及时补规则。回退：守护进程支持降级切回 Orca `worker-start` 模式。 |
| **P1-3** | **建 Orca 持久化运维机器人 `bot:fuyu-ops`（取代临时总管终端）** | 通过 `orca bot create` 创建专用运维 Bot（绑定 GitHub 连接器，开启手机端推送），配置 `--on github.ci_failed`、`watch-pr` 与告警接收，作为人类审批禁区 PR、查看日报、下发急停指令的持久化入口。 | 从 `winrel` 与 Mac 分别向 `bot:fuyu-ops` 发测试告警，关掉所有终端后确认消息仍持久化送达并在 Orca 桌面/手机端收到推送。 | 风险：极低（只增不改现有会话）。回退：停用 Bot 即可。 |
| **P1-4** | **上线 L1 高频（5–10m 零 token）与 L2 中频（30–60m）定时自检** | 在 `scripts/orchestrator/watchdog.mjs` 实现 L1/L2 巡检：租约活性、SSH/Tailscale 连通、`agy usage`、Mac CPU/电量、`winrel` 磁盘与 `C:/fuyu-runner` 锁（含 F69 独立 target 体积监控）、`main` CI 红灯刹车、回归页抖动率。 | 人工制造断网、低磁盘阈值、模拟 `main` CI 失败，验证 5 分钟内触发对应保护动作（暂停派活/触发 prune/冻结自动发版）且不烧 LLM token。 | 风险：阈值过敏感导致频繁误停。回退：支持热改阈值配置或单独关掉某项自检规则。 |
| **P1-5** | **Windows 侧落地低权限隔离账号 `fuyu-worker`** | 在 `winrel` 创建标准本地账号 `fuyu-worker`（仅赋予调度器工作目录与开发工具链权限，不可读主用户 `~/.tauri` / `~/.ssh` / `%APPDATA%\com.tixxin.fuyu`），并确保工作目录为 Medium 完整性标签，彻底告别 Windows `agy --sandbox` 的 `0xC0000142`。 | 用 `fuyu-worker` 跑一次完整 `pnpm heavy -- cargo test` + `pnpm test:regression` 确认无 `0xC0000142`；同时尝试读取主用户 `~/.tauri` 与 `%APPDATA%\com.tixxin.fuyu`，确认操作系统返回拒绝访问。 | 风险：首次配置需处理 Rust/pnpm 缓存路径与 `agy` 登录态归属。回退：临时切回原用户运行（仍受 `.agents/hooks.json` 保护）。 |

### P2：架构治本与自进化飞轮（2–3 周，高长期收益 / 中等风险）

| 优先级 | 改造项 | 要改的文件 / 配置 | 怎么验证 | 风险与回退 |
|---|---|---|---|---|
| **P2-1** | **无人值守执行器迁入「固定 3 槽位隔离 worktree 池」+ 启用 GitHub Merge Queue** | ① 在 `winrel` 建 3 个常驻复用 worktree 池（`wt-1..3`，每槽独立 `node_modules` 与 `target`，参考 F69），Mac 建 1–2 个独立克隆槽位，每任务一短分支一 PR；② GitHub 仓库 Ruleset 开启 Merge Queue（复用 `ci.yml` 已有 `merge_group:`），按批合并；③ PR 合入后由控制面自动触发用户 Mac 主工作区 `mq:sync`。 | 同时派 3 个不冲突代码任务到 `winrel` 3 槽位，验收零本地 `main` 冲突、零 `index.lock` 争用、3 个 PR 经 Merge Queue 自动排队变绿合入且 Mac 主工作区自动同步。 | 风险：Merge Queue 会增加一次 `merge_group` CI 耗时（可优化为 PR 跑轻量预检、Merge Queue 跑全量）；用户需习惯在主工作区只做交互开发。回退：关闭 GitHub Merge Queue，调度器切回 `mq:land` 单线模式。 |
| **P2-2** | **上线 L3 每日 03:30 深度自省与流程升级提案闭环** | 新增 `scripts/orchestrator/nightly.mjs`：统计 24h 吞吐、失败率、Token 效率、热点冲突文件、重复钩子拦截与 CI 根因，更新 `LESSONS.md`（与 Fuxi `nightly.py` 共用同一份 `LESSONS.md` 规范），对连续 ≥2–3 天出现的流程问题自动建 F Issue 并开 Draft PR 等人工审批。 | 连续观察 7 天日报与提案 PR 质量，确认零越权自改红线、提案准确率 >70%。 | 风险：低质量提案带来审阅噪音。回退：提高聚类阈值（如出现 ≥3 次才开 Draft PR）或切回仅出日报模式。 |
| **P2-3** | **封装真机实测自动化框架（自动恢复原岛 + 时段护栏）** | 把 `~/.fuyu-dispatch/real-device-rules.md` 固化为 `scripts/orchestrator/real-device.mjs` 包装器：自动加解锁、检查用户空闲窗口、临时目录启停测试包、`finally` 强制恢复用户原岛（Windows 计划任务会话 1 拉起，Mac 经 LaunchAgent 拉起开发版或通知恢复）。 | 在 Mac 与 Windows 上各用空测试任务演练「抢锁 → 测临时包 → 故意抛异常 → `finally` 自动恢复原岛并删锁」。 | 风险：桌面自动化受锁屏/UAC/权限弹窗影响大。回退：真机实测任务回退为「仅在用户明确开启维护窗口时派发」。 |

---

## 六、需要用户拍板的问题（附推荐）

1. **常驻控制面（调度守护进程 + SQLite）部署在哪台机器？**
   - 选项 A（**推荐**）：部署在 **`winrel`**（高配、插电常开、不合盖、硬盘充裕），通过 Tailscale SSH 遥控 Mac 跑轻任务；Mac 合盖休眠时 `winrel` 仍可 24×7 持续推进全部非 Mac 专属任务。
   - 选项 B：部署在 **Mac**（`launchd` 常驻，离现有 Fuxi autopilot 更近），但 Mac 合盖/外出断网时两台都会停摆。
2. **无人值守工作器是否切换到「固定 3 槽位隔离 worktree 池 + GitHub Merge Queue」？**
   - 选项 A（**推荐**）：**切换**——`winrel` 开 3 个常驻复用 worktree 池、Mac 开 1–2 个独立克隆槽位，每任务独立分支开 PR 进 GitHub Merge Queue；用户的 Mac `/Users/tixxin/Desktop/projects/Fuyu` 主工作区保持干净只供交互开发和 `pnpm tauri dev`，PR 合入后自动 `mq:sync`。彻底根治双机本地 `main` 冲突，且硬盘开销固定可控（~66 GB）。
   - 选项 B：继续让所有无人值守会话挤在双机本地 `main` 上，仅靠 `scope` 锁与串行 land 缓解（短期改动小，但无法根治热点文件与未提交文件互相卡死）。
3. **两套 beta 发版入口（Orca 每小时 `a402beb1` vs Fuxi `beta_train.py`）如何收口？**
   - 选项 A（**推荐**）：**统一收口到确定性脚本 `beta_train.py`**（停用 Orca 的 LLM 发版自动化 `a402beb1`），保留「攒满 >3 个用户可感知提交 + `origin/main` CI 全绿 + `release-smoke.yml` 全绿 + 48h 坏包自动撤回」，消除 LLM 直接跑发版的不可控风险和双入口竞态。
   - 选项 B：保留 Orca `a402beb1`，但改为由 `--precheck` 触发确定性发版脚本，并关闭 Fuxi 的自动 beta 车次。
4. **Windows 侧 `agy` 的安全隔离方式怎么定？**
   - 选项 A（**推荐**）：在 `winrel` 新建无特权本地账号 **`fuyu-worker`**（屏蔽主用户 `~/.tauri` / `~/.ssh` / 正式版浮屿数据）+ 关闭 `agy --sandbox` + 启用仓库 `.agents/hooks.json` 与 `command(regex:...)` 拒绝名单，彻底避免 `0xC0000142` 且守住密钥边界。
   - 选项 B：暂不建新账号，仅靠 `.agents/hooks.json` + Windows `regex:` 拒绝名单做进程内软拦截（风险：脚本逃逸仍能读到当前用户的签名私钥）。
5. **全自动合并与真机实测的放权边界？**
   - 选项 A（**推荐**）：非禁区路线图 PR 在 **CI 全绿（含 Windows Release 冒烟）+ 跨模型审查通过 + `--match-head-commit`** 后自动入队合并；**禁区路径**（CI、钩子、发版、权限、updater、插件内核、依赖变更、数据迁移）始终挂人工审阅；**真机实测**（会重启用户在用的岛）默认仅在夜间空闲窗口（如 `01:00–07:00`）或用户手动解锁时执行，且必须有 `finally` 自动恢复原岛。
   - 选项 B：所有路线图 PR 都停在待人工点确认，只自动写码和测试（更保守，但夜间吞吐会受人工审批队列限制）。
6. **每日 03:30 定时自检发现流程问题后怎么落地？**
   - 选项 A（**推荐**）：只读统计 + 自动建 F 分组 Issue + 开 **Draft PR**（写清根因、改动与测试），由用户在白天一键审阅合入；**严禁自检自动修改安全边界、门禁脚本、发版脚本与 `AGENTS.md`**。
   - 选项 B：允许对极低风险项（如更新 `LESSONS.md`、调整回归页 `timings.json`）在 CI 全绿后自动合并，其余流程脚本一律人工审阅。

## 总管定的（2026-12-07）

用户授权总管按本方案第六节推荐拍板，并结合同日生效的新合入规则定下以下结论（后续按此分批建任务落地）：

1. **控制面宿主机**：部署在 **`winrel`**（插电常开、高配、硬盘充裕），经 Tailscale SSH 调度 Mac 轻任务。
2. **固定槽位 worktree 池 + GitHub Merge Queue**：**做**，排在 **P2** 推进（先在 P0/P1 落地安全门禁与常驻调度器）。
3. **双 beta 发版入口收口**：**只留 Orca 每小时那条**（`a402beb1`，用户点名要保留的），Fuxi 的自动 beta 车次由总管去请 Fuxi 关掉。
4. **Windows `fuyu-worker` 隔离账号**：需用户本人点头再建，**先挂起**；当前先通过 P0-1 的 `.agents/hooks.json` 与安全守卫钩子落底线保护。
5. **自动合入与真机实测放权边界**：**禁区路径 PR 必须挂人工审阅**（开 PR 后关掉自动合并），非禁区路径 PR 由 CI 必过项全绿自动合入；**真机实测不限夜间**，按用户既定口径「两台都可以退出、重启岛」（仍遵守独占岛锁与恢复原岛规矩）。
6. **每日夜间自检**：发现流程问题时**只开 Draft PR、绝不自动修改安全红线**，由人工审阅合入。
7. **不采纳「自动流程拒绝 `--unverified`」**：用户同日已定下新协作规则——每个功能单元提交后直接 `pnpm mq:land --yes --upto <提交> --unverified`，由 GitHub 分支保护的 CI 必过项 `check` 把关；因此不再封禁 `--unverified`，改为把 `#1623` 这类 Windows 启动/清单问题补进 CI 必过项（对应 **P0-3**）。

## 七、来源

### 仓库内与本机实测一手材料（2026-12-07）
- 仓库总规则与协作流程：[AGENTS.md](../../../AGENTS.md)、[workflow.md](../../architecture/workflow.md)、[land.md](../../architecture/workflow/land.md)、[verify.md](../../architecture/workflow/verify.md)、[shared-workspace.md](../../architecture/workflow/shared-workspace.md)、[tasks-and-machines.md](../../architecture/workflow/tasks-and-machines.md)、[rust-build.md](../../architecture/workflow/rust-build.md)、[gate.md](../../architecture/workflow/gate.md)、[dev-and-release.md](../../architecture/workflow/dev-and-release.md)、[troubleshooting.md](../../architecture/workflow/troubleshooting.md)、[lanes.md](../../architecture/history/lanes.md)
- 任务、调研规范与历史排查：[docs/tasks/README.md](../../tasks/README.md)、[docs/research/README.md](../README.md)、[dev-island-issues.md](../../investigations/meta/dev-island-issues.md)
- 核心脚本与工作流：[scripts/mq/mq.mjs](../../../scripts/mq/mq.mjs)、[scripts/mq/land.mjs](../../../scripts/mq/land.mjs)、[scripts/mq/verify.mjs](../../../scripts/mq/verify.mjs)、[scripts/mq/verifyLock.mjs](../../../scripts/mq/verifyLock.mjs)、[scripts/heavy/heavy.mjs](../../../scripts/heavy/heavy.mjs)、[scripts/heavy/gate.mjs](../../../scripts/heavy/gate.mjs)、[scripts/heavy/remote.mjs](../../../scripts/heavy/remote.mjs)、[scripts/heavy/remote-job.ps1](../../../scripts/heavy/remote-job.ps1)、[scripts/build/dev-integrity.mjs](../../../scripts/build/dev-integrity.mjs)、[.github/workflows/ci.yml](../../../.github/workflows/ci.yml)、[.github/workflows/release-smoke.yml](../../../.github/workflows/release-smoke.yml)、[.github/workflows/update-behind-prs.yml](../../../.github/workflows/update-behind-prs.yml)
- 关联事件与提交：F69（提交 `526a86258`、issue #1614）、Windows 启动崩溃（issue #1623）、本机 Orca `1.4.293` 自动化 `84593f9e-eb9e-48c7-8d00-55d09cc2b6e1` 与 `a402beb1-e082-457b-a203-49c67267e037`、浮汐 `/Users/tixxin/Desktop/projects/Fuxi/docs/feedback-autopilot.md`

### 外部一手官方文档与开源项目（均于 2026-12-07 核实）
- Antigravity CLI 官方文档：[CLI Reference](https://antigravity.google/docs/cli/reference.md)、[Headless Mode](https://antigravity.google/docs/cli/headless.md)、[Agent Permissions](https://antigravity.google/docs/permissions.md)、[Terminal Sandbox](https://antigravity.google/docs/sandbox.md)、[Hooks](https://antigravity.google/docs/hooks.md)、[ACP](https://antigravity.google/docs/cli/acp.md)、[Remote Control](https://antigravity.google/docs/remote-control.md)、[Sidecars](https://antigravity.google/docs/sidecars.md)、[Schedule](https://antigravity.google/docs/commands/schedule.md)、[CLI Best Practices](https://antigravity.google/docs/cli/best-practices.md)
- Orca 项目与文档：[stablyai/orca](https://github.com/stablyai/orca)（162,357 stars，2026-12-07）、[Orca Bots Docs](https://orca.dev/docs/bots)、[Orca Orchestration Docs](https://orca.dev/docs/cli/orchestration) 及本机 `orca 1.4.293` 内置 `orca-cli` / `orchestration` 技能文档
- 长时自主代理与多代理编排实践：
  - Anthropic Engineering：[Effective harnesses for long-running agents](https://www.anthropic.com/engineering/effective-harnesses-for-long-running-agents)
  - OpenAI Symphony：[openai/symphony](https://github.com/openai/symphony)（28,314 stars，2026-12-07）及 `SPEC.md`
  - Gas Town & Beads：[gastownhall/gastown](https://github.com/gastownhall/gastown)（19,017 stars，2026-12-07）、[gastownhall/beads](https://github.com/gastownhall/beads)（29,449 stars，2026-12-07）
  - Orchestrator.inc：[OrchestratorInc/agent-orchestrator](https://github.com/OrchestratorInc/agent-orchestrator)（15,549 stars，2026-12-07）
  - Magpie：[yetone/magpie](https://github.com/yetone/magpie)（46,514 stars，2026-12-07）
- 合并队列与主干保护：[GitHub Docs — Managing a merge queue](https://docs.github.com/en/repositories/configuring-branches-and-merges-in-your-repository/configuring-pull-request-merges/managing-a-merge-queue)
