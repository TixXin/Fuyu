# ADE 生态红海、原生桌面接管与浮屿插件化方向全面调研

> 日期：2026-12-09。问题：结合三条 X 推文（`@mkdir700` 全自动开发工作流、`@AyakaAteliers` 转引 `@yetone` 的 208 个开源 ADE 盘点、`@zsai010` RedPot 无感热迁移）及团队关于「改造 ADE / 接入原生 App 手机遥控 / 岛屿抽象为插件 / 桌面小组件」的讨论，做全面外部调研与仓内对照，给出战略判断与插件落地方案。范围：三条 X 推文原文与全部配图/视频（2026-12-09 抓取核实）；GitHub 头部 ADE 与手机远控项目（Orca、T3 Code、Paseo、Happy、Sozoro/CC Pocket、Magpie、RedPot）；主流大厂官方 2026 手机远控能力（Claude Code Remote Control、Cursor iOS Remote Control、Antigravity Remote Control、Codex/ChatGPT 配对）；浮屿仓内架构与已有调研（`v3-progress.md`、`roadmap.md`、`desktop-widget-sdk-and-market.md`、`orca-mobile-connection.md`、`autonomous-dev-pipeline.md`、`claude-desktop-open-session.md`、`workbuddy-open-session.md`、`antigravity-window-focus.md`）。相关任务：待定（关联既有 E88 插件路线图、E109 桌面组件开放）。

## 结论

**核心一句话判断：绝不要正面去卷传统「替代式 ADE」（208 个开源项目血海 + 大厂官方收编），你朋友提出的「不替代原生 App、手机看历史 + 遥控桌面原生会话」切中了极稀缺的真差异化生态位；技术上必须坚持「协议/文件/钩子优先，桌面 UI 操控兜底」，并把浮屿演进为「Fuyu Kernel（数据与能力底座）+ 多形态壳插件（灵动岛 / 桌面组件 / 手机桥 / 桌面操控）」，而桌面小组件是当下就能立刻打响的现成王牌。**

### 四个讨论方向的明确建议

| 讨论方向 | 建议结论 | 核心依据 |
|---|---|---|
| **1. 仿 Orca / T3 Code 改造做传统 ADE** | **不建议主攻**（最多留一个可选「多会话总控面板」插件） | GitHub 已有 **208 个开源 ADE**（167 活跃 + 40 减速/停更），头部 Orca 16.3 万星、T3 Code 9.2 万星；连 3.4 万星的 AionUi、2.8 万星的 Void 都已停滞。传统 ADE 同时被头部全职团队和大厂官方 Remote Control 夹击。 |
| **2. 接入原生 App + 手机看历史与遥控桌面** | **强烈推荐，做成核心差异化插件线** | 208 个 ADE 中绝大多数要求把会话迁进第三方壳；开发者真正痛点是「桌面用习惯的原生 App（Antigravity/Cursor/Claude Desktop/WorkBuddy/终端），离开工位想在手机一个统一入口看进度、审批、发下一句」。但**不能只靠找输入框/effort 框**，须走「L1 协议/文件/钩子 + L2 通用桌面操控兜底 + L3 大陆友好直连链路」。 |
| **3. 把岛屿本身也抽象成插件、全插件化互通** | **方向对，但必须渐进式演进，切忌推倒重写** | 浮屿 v3 已把 22 个内置功能做成插件并开源了 `tauri-cordis`；当前真正缺的是 **E88 路线图里的「插件间服务互通（`provides` + 依赖）」「按需加载」与「补齐真岛验收」**，而不是把岛壳拆掉重造一遍「程序员奶头乐」。 |
| **4. 岛内内容同步为桌面小组件** | **立刻推进商业化/传播破圈** | 仓内底子已完成约 60%+（Win/Mac 双端桌面层 C233、分级系统权限 #1783、2026-12-08 刚归档 E109 桌面组件开放方案）。这是与 208 个 ADE 完全错位竞争、极易出圈的现成王牌。 |

### 目标架构总览（Fuyu Kernel + 多形态壳插件）

```mermaid
flowchart TB
  subgraph Kernel["Fuyu Kernel (Tauri Rust + Cordis Host)"]
    S1["数据服务总线: agents/v1 · approvals/v1 · todos/v1 · calendar/v1 · weather/v1"]
    S2["平台能力总线: system-control/v1 · desktop-layer · deep-link · focus"]
    S3["新增插件服务: computer-control/v1 (UIA/AX) · session-bridge/v1"]
  end

  subgraph Shells["形态壳插件 (按需启停、插件间互通)"]
    P1["灵动岛壳 (Island Shell)"]
    P2["桌面小组件画布 (Desktop Widgets / E109)"]
    P3["侧边翼 (Side Dock)"]
    P4["手机远控网关插件 (Mobile Bridge: LAN / Tailscale / 自建中继)"]
    P5["可选大窗总控插件 (Lightweight Session Board)"]
  end

  subgraph Native["用户本机原生工具 (零强制迁移)"]
    N1["Claude Desktop / Code"]
    N2["Cursor / Antigravity / WorkBuddy"]
    N3["终端 CLI (Codex / OpenCode / tmux)"]
    N4["任意桌面软件 (微信 / 浏览器等)"]
  end

  Kernel --> Shells
  P4 <-->|"实时历史 / 审批 / 指令"| S1
  P4 <-->|"无协议 App 兜底操控"| S3
  S1 <-->|"L1 读文件 / Hook 阻塞 / DeepLink / PTY"| Native
  S3 -.->|"L2 窗口定位 / AX·UIA 注入 / 截屏"| N2
  S3 -.->|"L2 通用电脑操控"| N4
```

---

## 一、三条 X 推文与外部生态深度拆解

### 1.1 `@AyakaAteliers`（转引 `@yetone`）：208 个开源 ADE 的红海真相

- **原帖核心观点**：`@yetone`（`avante.nvim` / `magpie` / `alma` 作者，11 万粉）在 2026-12-07 发文称 **「实现和打磨一个 ADE 是属于程序员自己的奶头乐」**（10.3 万浏览）[1]；`@AyakaAteliers` 于 2026-12-08 整理了一份截至 **2026-12-07** 的 8 页开源 ADE 对比表（6.3 万浏览），劝告开发者「如果一个赛道有超过 50 个同类产品，一窝蜂造轮子非常浪费时间」[2]。
- **8 页表格实据统计（截至 2026-12-07）**：
  - 总计收录 **208 个开源 ADE 项目**：1 个参考标杆（`Warp` 66.2k）、**167 个 Active**（30 天内有提交）、**21 个 Slowing**（30–120 天）、**19 个 Stalled**（超 120 天停更）。
  - **四大赛道极度内卷与头部集中**：

| 形态分类 | 代表头部项目（2026-12-07 Star 数） | 共同范式 | 典型阵亡/减速样本 |
|---|---|---|---|
| **Desktop / web**（占比最大） | `Orca` (162,772)、`T3 Code` (92,118)、`Vibe Kanban` (28,933)、`Agent Orchestrator` (15,552)、`OpenChamber` (13,583)、`bb` (6,514)、`Emdash` (6,358) | 自建桌面/Web 壳 + Git worktree 隔离 + 托管多 CLI Agent | `AionUi` (34.7k, Slowing)、`opcode` (22.5k, Slowing)、`Aperant` (14.6k, Stalled)、`1Code` (5.6k, Stalled)、`CodexMonitor` (4.4k, Stalled)、`Crystal` (3.1k, Stalled) |
| **Remote / mobile** | `Paseo` (27,398)、`Happy` (24,999)、`CloudCLI` (14,939)、`Zeron` (3,889)、`Happier` (2,624)、`Harness` (1,576)、`Sozoro/CC Pocket` (1,129) | 本地 daemon / bridge + 手机 App/PWA 驱动 CLI Agent | `VibeTunnel` (4.7k, Stalled)、`remodex` (3.4k, Slowing)、`takopi` (1.1k, Stalled) |
| **Terminal TUI** | `herdr` (54,645)、`cmux` (29,105)、`Claude Squad` (8,939)、`tuios` (6,924)、`Agent of Empires` (5,276) | tmux / 终端多路复用管理多 CLI 会话 | `dmux` (1.8k, Slowing)、`CCManager` (1.3k, Slowing) |
| **Agent IDE** | `Zed` (96,512)、`Paradev/Superset` (17,247)、`Athas` (3,319)、`Cate` (2,271) | 完整编辑器或 VS Code Fork | `Void` (28.7k, Stalled/已弃用)、`PearAI` (712, Stalled) |

- **最残酷的两个规律**：
  1. **高星不保命**：连 3.4 万星的 `AionUi`、2.8 万星的 `Void`、2.2 万星的 `opcode`、1.4 万星的 `Aperant` 都在半年内进入减速或停更——说明「把 CLI Agent 装进自己的壳」缺乏不可替代的护城河，一旦官方或更新的壳出现，用户零成本迁移。
  2. **超 140 个活跃项目在 1,000 星以下互相消耗**：表格第 3–6 页密密麻麻全是 2026 年上半年诞生、高度同质化的多 CLI 封装壳。

### 1.2 2026 大厂官方手机远控收编潮（必须看清的外部变量）

调研核实（2026-12-09），四家主流 Agent 官方均已推出自己的手机远控通道：

| 官方产品 | 官方手机入口 | 运行机制 | 遗留痛点（浮屿的机会窗口） |
|---|---|---|---|
| **Claude Code** | Claude 手机 App「Code」页 / `claude.ai/code` [3] | `claude remote-control` / `/rc`，本地进程出站连 Anthropic 云端，手机实时看对话和审批 | 仅限 Claude 订阅账号（不支持纯 API Key / 第三方中转）；只管 Claude 一家；大陆直连不稳 |
| **Cursor** | Cursor iOS App / `cursor.com/agents` [4] | 支持 Remote Control 遥控本地电脑会话或云端 Agent，推送审批通知 | 仅限 Cursor 生态；强绑定账号与云端链路 |
| **Antigravity** | Antigravity Remote PWA / Web App [5] | 桌面设置开启 Remote Control 或 `agy --remote-agent`，手机收推送并审批 | 仅限 Google 个人订阅体系；大陆网络依赖代理 |
| **OpenAI Codex** | ChatGPT 手机 App [6] | 桌面 App `Control this Mac or PC` 扫码配对，手机跟进线程、审批高危命令 | 仅限 OpenAI 生态 |

**结论**：单做「某一家 CLI 的手机套壳」已被官方收编；但开发者实际每天同时开 **3–5 个不同厂商的原生桌面 App + 终端 + 国产工具（WorkBuddy / TRAE / 豆包 / DeepSeek Harness）**，且中国大陆用户对海外云中继极度痛苦（见仓内实测 [orca-mobile-connection.md](../agent/orca-mobile-connection.md)）。**「跨全厂商、不替代原生 App、本机直连/Tailscale/国内自建中继」的统一远控层**，官方永远不会帮你做（各家只愿锁定自家生态）。

### 1.3 `@mkdir700`：Agent 全自动开发工作流状态机与社区反思

- **原帖内容**：Mark（`@mkdir700`，2026-12-08，1.8 万浏览）展示了受 `yetone/magpie` 启发的 Agent 全自动开发工作流状态图 [7]（注：经核实 `yetone/magpie` 本身是开源的本地多模型/多订阅聚合路由网关 `usemagpie.ai` [8]，`@mkdir700` 借鉴的是其背后配套的无人值守修单/开发编排思路）。
- **状态机亮点**：
  - `Open`（人工 `status:triage` 或 CI 红灯自动建单）→ `Fencing`（`Wait15s` + `CheckLock` 抢锁退让，防多 Agent 撞单）→ `Claimed`（90 分钟软租约 + 独立 worktree）→ 超时 30 分钟预警 `Warned` / 接管，或触碰红线（改 `docs/contracts`、`>8 文件`、Nix hash、产品/UI 拍板）自动升级 `NeedsDecision`。
  - CI 红灯或 CodeRabbit 意见**唤醒同一原会话复用 KV Cache 修复**，最终强制**人工 Review + Merge（绝不自动合并/发版）**。
- **评论区泼冷水**：高赞回复指出「做过递归 DAG 最后全关了，单 router agent + 轻量 md checklist 质量分毫不差」「本地脚本监听 issue 标签拉起 agent 更简单」。
- **与浮屿现状对照**：浮屿自己仓内已经在 [autonomous-dev-pipeline.md](../agent/autonomous-dev-pipeline.md)（F72）及浮汐（Fuxi）`feedback-autopilot` 跑出了比这张图更落地的双机流水线（SQLite WAL 租约 + `agy -p` 无头执行器 + 跨模型审查 + 确定性 beta 车次）。因此这条推文更适合作为**内部研发自动化参考**，而不是浮屿要面向普通用户重做一遍的工作流画布。

### 1.4 `@zsai010`（RedPot）：GPU 虚拟机「无感热迁移」的双重启示

- **视频实测核实**：`@zsai010`（2026-12-08，8.2k 浏览）演示了其自研的 **RedPot Hypervisor Console**（`redpot.top`，轻量跨平台原生虚拟化套件）[9][10]：一台正在运行 Ubuntu 24.04 + **NVIDIA RTX 5090 / RTX PRO 6000 Vulkan 3D 渲染**（旋转多面体）且持续 `ping baidu.com` 的虚拟机，在两个物理节点 `@hw` 与 `@gbox` 之间双向执行 **在线热迁移（Live Migration）**——11 秒传完内存脏页与非共享本地磁盘增量，中断时间约 **30ms**，3D 渲染画面与网络 ping 全程不断线。
- **对浮屿的两层深层启示**：
  1. **壁垒对照**：把 `@AyakaAteliers`（208 个同质化 ADE 壳）和 `@zsai010`（死磕底层 3D GPU 热迁移）放在一起看，高下立判——**外壳极易被 AI 一夜复刻，真正的护城河在底层系统能力与跨端无缝衔接**。
  2. **体验标杆（「会话无感接管」）**：AI 开发场景下，用户梦寐以求的「无感热迁移」不是真去迁虚拟机，而是**人在设备之间移动时，工作流零中断**——桌面原生 App 里跑着的 Agent，起身拿手机立刻无缝看到同一条上下文、批掉弹窗、发下一轮指令；回到电脑前，原生窗口里任务已经继续推进完，无需把会话导出/导入任何第三方 ADE。

---

## 二、聊天讨论中四个方向的逐项评估与可行性分析

### 2.1 方向 A：要不要把浮屿改造成 ADE？

- **结论：坚决不做重型「替代式 ADE」；如果想要大窗口集中看会话，做成按需安装的轻量工作台插件。**
- **三个否决理由**：
  1. **赛道回报比极低**：Orca（16.3 万星，2.9 万次提交）和 T3 Code（9.2 万星，1.7 万次提交）已经把「多 worktree + WebGL 终端 + diff 批注 + GitHub/Linear + 手机 App」卷到极致，浮屿哪怕投入半年也很难在传统 ADE 维度打赢。
  2. **自我毁灭差异化**：浮屿目前最大的口碑资产是「Tauri 轻量常驻、桌面效率岛、17+ 家 Agent 旁路监控与审批、不抢你原本的编辑器和终端」。一旦做成重壳 Electron/大窗 ADE，老用户会觉得「越来越杂、越来越重」，新用户则会直接拿你和 Orca 比。
  3. **资源错配**：团队规模有限，同时维护桌面岛 + 桌面组件 + 插件市场 + 重型 ADE 会把每条线都拖成半成品。

### 2.2 方向 B：非侵入式接入原生 App + 手机看历史与遥控（朋友的核心方案）

你朋友在聊天里说的两段话非常精准：
> 「区别于他们第三方的：去接入原生的 app，而不是自己搞个 app 把所有会话在这里打开。」
> 「不用接入得那么完善，能在桌面上找到这个会话在哪打开的、输入框在哪里、effort 框在哪里就行了，然后对话历史可以在手机上看到，核心就这几个功能，去操控电脑的路子。」

#### 1) 为什么这个方向极有价值？
- 它是 **208 个开源 ADE 里几乎没人做透的空白带**（现有 `Sozoro/CC Pocket`、`Happy`、`Paseo`、`Orca` 95% 以上都只驱动自己拉起的 CLI/PTY 进程，管不到用户在 Claude Desktop、Cursor GUI、Antigravity 2.0、WorkBuddy 里随手开的原生会话）。
- 浮屿**已经完成了约 70% 的前半程地基**：
  - 本地会话发现与历史读取：已接入 17+ 家 Agent（`src/desktop/tauri/src/agent_status/` 覆盖 Claude Code/Desktop、Codex、Cursor、Antigravity、WorkBuddy、DeepSeek Harness、TRAE、OpenCode、Copilot、Droid、Grok、ZCode、豆包等）。
  - 精确窗口跳转与深链：已落地 `claude://claude.ai/epitaxy/local_<id>`（[claude-desktop-open-session.md](../agent/claude-desktop-open-session.md)）、`cursor://anysphere.cursor-deeplink/agent?id=`、`workbuddy://chat/<id>`（[workbuddy-open-session.md](../agent/workbuddy-open-session.md)）、终端/tmux/WezTerm/VS Code 扩展跳转。
  - 阻塞式审批与推送：已有 `agent_approval` 钩子审批队列、`phone_push`、`cc_connect` 和 `local_api`。

#### 2) 技术可行性拆解：哪里极稳，哪里是深坑？

**必须提前避开的最大技术陷阱：不要把「靠 UI 找输入框 + effort 框」当成所有 App 的主通道！**

| 能力模块 | 推荐技术路径 | 稳定性 | 已知硬限制 / 避坑点 |
|---|---|---|---|
| **手机看全量对话历史** | 直接增量读取浮屿已接好的各家本地会话文件/DB，经本地桥推给手机 | **极高（95%+）** | 注意部分加密/压缩格式（如 DSH zstd、Antigravity pbtxt/transcript）增量解析与脱敏；不碰别人加密凭据。 |
| **手机一键审批 / 回答提问** | **L1 钩子阻塞通道**（复用 `agent_approval`） | **极高（90%+）** | 远比模拟点击屏幕上的 Allow 按钮稳；无锁屏限制、不抢桌面焦点。 |
| **手机发消息 / 切换模式（CLI & 有协议 App）** | **L1 协议/PTY 注入**：终端/tmux/WezTerm 直接写 PTY；支持 CLI resume / 本地 RPC 的走协议 | **高（85%+）** | 后台静默完成，完全不抢前台窗口。 |
| **手机发消息 / 切 effort（无协议原生 GUI App，如 Antigravity 2.0 / 微信等）** | **L2 通用桌面操控引擎（Computer Control）**：Win32 UIA / macOS AX 树 + 窗口后台投递/剪贴板粘贴 + 可选截图视觉兜底 | **中（60–75%）** | **三大现实坑**：① Electron/WebView 默认无障碍树常不全，且软件一升级 DOM 结构就变，为 10 家硬写 effort 框选择器会陷入维护地狱；② **锁屏/息屏时 OS 会拦截 GUI 输入**（Windows Secure Desktop / macOS Screen Lock）；③ 前台聚焦+粘贴会打断正在电脑前办公的人。 |
| **手机 ↔ 电脑网络链路** | **L3 直连优先链路**：局域网直连 → Tailscale / WireGuard → 用户可选自建国内/香港中继 | **高** | 吸取 [orca-mobile-connection.md](../agent/orca-mobile-connection.md) 教训：绝不强绑海外单点中继，默认支持局域网与 Tailscale。 |

#### 3) 修正后的最佳工程落地策略
1. **默认体验做到 90 分（零脆性）**：手机端优先把 **「全厂商会话列表 + 实时对话历史流 + 一键审批 + CLI/有协议会话直接回复 + 精确唤起原生会话 + 桌面实时截屏」** 做到极致稳。
2. **「找输入框 / 操控电脑」抽成独立的 `computer-control` 插件服务**：
   - 不给 15 家 App 写死脆性的「effort 框像素坐标」，而是提供**通用的可插拔桌面操控原语**（列窗口、读 AX/UIA 控件树、低侵入定位输入框发送文本、截图回传、可选让用户/小模型在手机上看图点选或确认）。
   - 同时保留「按 App 写轻量适配器（Adapter）」的扩展口，社区谁常用哪家（比如 Antigravity / Cursor / Claude Desktop），就给哪家写一个几十行的 UIA/AX 定位规则插件，坏了能独立热更新，不绑死主程序发版。
3. **锁屏场景诚实告知与兜底**：明确标出「L1 协议/钩子会话（锁屏也可用）」与「L2 GUI 操控会话（需桌面亮屏解锁，配合防休眠锁使用）」。

### 2.3 方向 C：「把岛屿本身也抽象成插件，能抽的都抽成插件，插件间互通」

- **现状核对**：根据 [v3-progress.md](../../architecture/plugins/v3-progress.md) 与 [roadmap.md](../../architecture/plugins/roadmap.md)，浮屿 v3 的插件内核（独立 Node 宿主 + Cordis + `tauri-cordis` v0.4.0）已经把 **22 个内置功能全部迁成插件**，岛的页面/收起条/提醒通过 `islandContributions.ts` 解耦。
- **冷静诊断当前真正的短板**：
  - `roadmap.md` 明确记录了现状：**市场仅 21 个插件（16 官方 + 5 第三方，来自 2 位作者）**；E36 真岛验收和 Windows 内存测量尚未收口；**第三方插件之间互相提供服务（`provides` + 依赖声明）** 和 **按需加载** 还在 E88.3 待做清单里。
- **架构判断**：
  - **「核（Kernel）+ 多形态壳（Shell Plugins）」的愿景完全正确**——把「岛屿 UI」「桌面组件画布」「手机远控网关」「桌面操控引擎」视为平级的一等插件，共享同一套底层数据服务（`agents/v1`、`todos/v1`、`calendar/v1`、`approvals/v1`、`weather/v1`）。
  - **但落地顺序不能反**：不要现在停下来把 `src/desktop/ui/windows/island` 推倒重构成一个全新的「岛壳插件加载器」（那会重蹈「打磨框架当奶头乐」的覆辙）；**应该立刻先做两件真正解锁互通的事**：
    1. **打通插件间服务互通（E88.3.4）**：让插件能声明 `provides` 供其他插件 `inject`（例如 `@fuyu/computer-control` 提供操控服务给 `@fuyu/mobile-bridge` 调用；`@fuyu/weather` 提供天气数据给桌面组件调用）。
    2. **让新形态直接以插件方式生长**：桌面组件（E109）、手机远控桥、电脑操控引擎、可选轻工作台，**从第一行代码就按插件写**；等这些新壳都跑顺了，再顺势把岛屿外壳本身挂成可开关/可替换的 `shell-island` 插件，零风险、零空转。

### 2.4 方向 D：桌面小组件（同步待办等岛内内容）

- **结论：这是最确定、最快见效的增长抓手，立刻沿着 E109 推进。**
- 仓内 2026-12-08 刚归档的 [desktop-widget-sdk-and-market.md](../plugin/desktop-widget-sdk-and-market.md)（#1791 / E109）已经证明：
  - Win/Mac 双端壁纸上层透明画布、多屏独立画布、动态鼠标穿透、遮挡休眠（C233）与 `system-control/v1` 分级授权（#1783）已合入 `main`。
  - 岛内已有待办、日历、番茄钟、音乐歌词、Agent 状态/额度环、剪贴板等 20+ 现成数据服务。
  - 一旦补齐「官方插件开放 `provides` 数据 + 桌面专槽 `desktop.widget/v1`（真壁纸液态玻璃/轮播背景）+ 市场一级分栏『桌面组件』」，用户把岛上的待办、Agent 状态灯、额度环、天气时钟直接钉在桌面上，**体验上对标 macOS 原生小组件 + Rainmeter，且比它们多出「与浮屿岛和 AI Agent 实时双向同步」的独门优势**。

---

## 三、推荐的浮屿产品定位与插件体系演进蓝图

### 3.1 新一代产品定位（避开 ADE 血海）

- **对外定位**：不是又一个替代 IDE/终端的 ADE，而是 **「你的桌面 AI 与效率中枢（AI-Native Desktop Hub）」**——
  - **在电脑前**：浮屿以「灵动岛 + 桌面小组件」安静陪伴，管住你所有的原生 AI Agent（状态、额度、审批、一键跳回原会话）和日常效率（待办、日历、剪贴板、歌词、天气）。
  - **离开电脑时**：装上手机远控插件，通过局域网 / Tailscale / 自建中继无缝接管桌面上的**原生 Agent 会话与电脑本身**（看历史、批权限、发指令、看截屏）。
  - **底层哲学**：**万物皆插件、服务全互通**——你想要极简灵动岛、酷炫桌面组件、手机远控还是电脑自动化，全按插件按需组合，互不臃肿。

### 3.2 「插件怎么安排、搞几个？」——首批插件分层蓝图

直接回答聊天中提到的「插件怎么安排、搞几个」，建议按 **4 层、首批 6 个关键插件** 收口，做到「边界清晰、互相调用、个个能独立交付价值」：

| 层级 | 插件名（建议） | 职责边界 | 对外提供的服务（`provides`） / 消费的服务（`inject`） | 优先级 |
|---|---|---|---|---|
| **① 形态壳层** | `shell-desktop-widgets`（沿 E109 推进） | 桌面小组件画布、多实例、真壁纸液态玻璃、单卡配置 | 消费 `todos/v1`、`agents/v1`、`calendar/v1`、`fuyu.weather/v1` 等全部岛数据 | **P0（立刻收口发布）** |
| **① 形态壳层** | `shell-island`（现有主岛，渐进解耦） | 灵动岛、收起条、展开页、刘海提醒（后续支持可关闭仅留桌面组件/远控） | 维持现有插槽，不推倒重写 | **P2（渐进解耦）** |
| **② 原生接入与操控层** | `@fuyu/computer-control`（新） | **桌面操控引擎**：窗口枚举、UIA/AX 控件树查询、后台安全文本注入、区域/窗口截图、防休眠锁联动（受分级授权与审计约束） | **提供 `computer-control/v1`**，既给手机远控用，也暴露 MCP 工具给本机 AI Agent 操控电脑 | **P1（核心差异化）** |
| **② 原生接入与操控层** | `@fuyu/native-agent-adapters`（新） | **各家原生 GUI App 轻适配器包**：针对无协议 App（Antigravity、Claude Desktop、Cursor、WorkBuddy 等）的会话切换 + 输入框/模式定位规则，支持市场独立热更新 | 消费 `agents/v1` + `computer-control/v1`，**提供 `agent-control/v1`**（统一封装 `sendPrompt` / `focusSession` / `switchMode`） | **P1（与远控配套）** |
| **③ 跨端远控层** | `@fuyu/mobile-bridge`（新） | **手机端轻远控网关 + 内置 PWA**：WebSocket/HTTP 加密配对、LAN/Tailscale/自建中继切换；手机端看全厂商会话历史、审批卡片、回复指令、查看桌面截屏、同步待办 | 消费 `agents/v1`、`approvals/v1`、`agent-control/v1`、`computer-control/v1`、`todos/v1` | **P1（MVP 2–3 周可出）** |
| **④ 可选工作台层** | `@fuyu/session-board`（可选，后置） | 给重度多开用户的「独立大窗口多会话总控看板」（只做聚合监控、跳转、审批与历史浏览，不做编辑器/终端重壳） | 消费 `agents/v1`、`approvals/v1`、`agent-control/v1` | **P2（按社区呼声做）** |

> **关键设计亮点（为什么这套划分能打通所有需求）**：
> 1. **插件互通产生复利**：`@fuyu/computer-control` 写一次，同时赋能「手机遥控无协议原生 App」和「本机 AI 代理操控电脑软件（经浮屿已有 MCP 通道）」。
> 2. **隔离易碎代码**：各家原生 App 的 UI 定位规则放在独立可热更新的 `@fuyu/native-agent-adapters` 插件里，某家软件改版了当天推个插件小版本就修好，主程序稳如泰山。
> 3. **尊重用户自由**：只想要轻量桌面岛/桌面小组件的用户完全不装远控和电脑操控插件，零额外权限、零内存开销。

### 3.3 务实落地节奏（与现有路线图对齐）

1. **第 1 阶段（当下 1–2 周）：收口地基 + 打响桌面组件**
   - 收口 `E88.1`（E36 真岛验收）与 `E88.3.4` 里的核心一项：**插件间 `provides` / `inject` 服务互通**。
   - 交付 `E109` 桌面组件开放 + 首批高颜值同步小组件（待办、Agent 会话灯与额度环、日历、天气时钟），形成第一波社区传播点。
2. **第 2 阶段（3–5 周）：推出 `@fuyu/mobile-bridge` MVP（L1 稳态闭环）**
   - 手机端先做零安装的 **Web/PWA**，配对扫码，走「局域网直连 → Tailscale → 可选国内自建中继」。
   - 首期只打磨 4 个最稳核心功能：**全厂商原生会话实时列表 + 完整对话历史查看 + 一键审批（复用 `agent_approval`）+ CLI/终端会话直接回复**。
3. **第 3 阶段（6–8 周）：补齐 `@fuyu/computer-control` + `@fuyu/native-agent-adapters`（L2 操控闭环）**
   - 落地 Windows UIA / macOS AX 通用窗口操控与截图查看（严格受权限分级与审计日志保护）。
   - 优先打通你们最常用的 2–3 个原生 GUI App（如 Antigravity、Claude Desktop、Cursor）的「找会话 + 找输入框发送 + 截屏确认」闭环；验证稳定后再开放社区 adapter 规范。

---

## 来源

1. `@yetone` on X（2026-12-07）：<https://x.com/yetone/status/2129950979500261495>（「实现和打磨一个 ADE 是属于程序员自己的奶头乐」，2026-12-09 核实）
2. `@AyakaAteliers` on X（2026-12-08）：<https://x.com/AyakaAteliers/status/2130193418387435869>（含 8 页 *Agentic Development Environments (ADE) Open-Source Comparison (2026)*，数据截至 2026-12-07，共 208 个项目）
3. Anthropic Claude Code Remote Control 文档与生态报道（2026-12-09 检索）：`claude.com`、`claude remote-control` / `/rc` 功能说明
4. Cursor 官方移动端与 Remote Control（2026-12-09 检索）：`cursor.com`、`cursor.com/agents`、iOS App Remote Control
5. Google Antigravity Remote Control（2026-12-09 检索）：`antigravity.google`、桌面设置与 `agy --remote-agent`
6. OpenAI Codex 手机端配对（2026-12-09 检索）：ChatGPT 桌面端 `Control this Mac or PC` 与移动端配对
7. `@mkdir700` on X（2026-12-08）：<https://x.com/mkdir700/status/2130243860865699892>（Agent 全自动开发工作流状态机流程图）
8. `yetone/magpie`：<https://github.com/yetone/magpie> / <https://usemagpie.ai>（开源本地多模型/多订阅路由网关，2026-12-09 核实）
9. `@zsai010` on X（2026-12-08）：<https://x.com/zsai010/status/2130351805590876596>（RedPot Hypervisor 3D GPU 虚拟机「无感热迁移」52 秒实录视频）
10. RedPot 官网：<https://redpot.top>（原生轻量跨平台虚拟化套件，2026-12-09 核实）
11. 头部开源 ADE 与手机远控参考：`stablyai/orca`（<https://github.com/stablyai/orca>）、`pingdotgg/t3code`（<https://github.com/pingdotgg/t3code>）、`getpaseo/paseo`（<https://github.com/getpaseo/paseo>）、`slopus/happy`（<https://github.com/slopus/happy>）、Sozoro / CC Pocket（2026-12-09 核实）
12. 浮屿仓内关联文档：
    - [插件平台 v3 进度](../../architecture/plugins/v3-progress.md)
    - [插件平台 v3 之后路线图（E88）](../../architecture/plugins/roadmap.md)
    - [桌面组件开放与独立市场方案（E109 / #1791）](../plugin/desktop-widget-sdk-and-market.md)
    - [Orca 手机端连 Mac 慢排查](../agent/orca-mobile-connection.md)
    - [双机全自动开发流水线方案（F72）](../agent/autonomous-dev-pipeline.md)
    - [Claude 桌面版精准跳转](../agent/claude-desktop-open-session.md)、[WorkBuddy / Cursor / Antigravity 精准跳转](../agent/workbuddy-open-session.md)、[Antigravity 窗口焦点](../agent/antigravity-window-focus.md)
