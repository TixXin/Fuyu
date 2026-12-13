# Codex / Antigravity / Claude 官网重置额度与消息订阅通知调研与方案

> 日期：2026-12-09。问题：为浮屿（Fuyu）的 AI Agent 模块增加 OpenAI Codex、Google Antigravity（AGY）与 Anthropic Claude 的「官网重置额度消息订阅通知」功能，全网调研各家机制、公开追踪源与同类开源方案，并形成适配浮屿架构的落地方案。范围：三家官方额度与重置卡接口、9 个全网公开重置追踪站点的一手 API/RSS 实测（2026-12-09）、GitHub 开源项目源码与文档（Quosparr、CodexBar、reset、codex-reset-radar、codex-reset-checker、codex-quota-monitor、codex-wechat-alert 等），以及浮屿现有额度与推送代码盘点。相关任务：B115（#1858，P0 实施）、B116（#1868，P1 实施）。

## 结论

在 2026 年的 AI 编程代理生态里，「官网重置额度消息订阅通知」实际涵盖**两条互补链路**，缺一不可：

1. **官网全员重置与福利重置卡公告订阅（Platform-Wide Official Resets & Banked Reset Offers）**：三家团队负责人高频在 X（Twitter）和官网设置页临时宣布**全员自动重置**（Global Reset）、**预告重置**（Scheduled Reset）以及**可手动兑换的免费重置卡**（Banked Reset / Reset Grant，有过期日）。截至 2026-12-09，`allresets.com` 已累计收录 107 次全员重置（Codex 76 次、Antigravity 19 次、Claude 12 次），其中 Codex 平均每 5.9 天一次、Antigravity 近期平均每 3.6 天一次，错过公告往往白白浪费或等到重置卡过期作废。
2. **个人账号官方窗口重置与重置卡到期提醒（Personal Quota Reset & Reset Credits）**：个人 5 小时 / 7 天 / 模型池（如 AGY 的 `3p5h`、`3p7d`）窗口刷新、未到预期时间却提前归零（实测命中全员重置），以及个人账号里的 Banked Reset Credits 临期提醒。

**核心建议（最契合浮屿定位与现有架构）**：

- **采用「双引擎 + 统一事件模型 + 复用现有推送体系」架构**：
  - **官网公告引擎**：客户端不直接爬 X，改为 Rust 后台低频（默认 15 分钟）拉取公开、免 Key 的结构化 JSON 追踪源——以 **`allresets.com/api/v1/status` 一站式覆盖三家为主源**，以 **`didcodexreset.com/api/status.json`（Codex）+ `agyreset.com/api/status.json`（AGY）+ `claude-reset.com/api/v1/status`（Claude）为按厂降级备源**；所有事件统一按原始 X `postId` 跨源去重，且**首次开启订阅时静默建立基线，绝不补推历史公告**。
  - **个人额度与重置卡引擎**：补齐浮屿现有 `quotaAlerts.ts` 的四大短板——接入 **Antigravity**（含 `3p5h`/`3p7d`）、改为持久化 `resetsAt` 订阅 + 到点轻复核（解决重启失忆与 Codex/Claude 静置不触发问题）、Claude 补 `?cedar_ember=1` 读重置卡、Codex 增可选只读 `wham/usage` 与 `wham/rate-limit-reset-credits`（绝不改写 `auth.json`）。
  - **多通道触达**：直接复用浮屿现有的**灵动岛胶囊 + 专属音效（`quotaReset.wav`）+ Bark 手机推送 + cc-connect（微信 / 飞书 / 钉钉 / Telegram / Discord）**；在提醒表（`tableEvents.ts`）中为额度重置与官网公告放开手机推送，官网公告默认支持「不受离开电脑时长限制、立即推送」。
- **明确红线（不做）**：
  - **不做**自动发 Prompt 预热 5 小时窗口（Auto-Wakeup / Auto-Ping），亦**不自动代用户兑换重置卡**（存在账号风控与 ToS 风险，Google Antigravity 2026 年已有针对第三方自动化的封禁/限流先例；重置卡消耗不可逆，仅提供跳转链接如 `clau.de/reset` 由用户手动点击）。
  - **不直连抓 X/Twitter**（无稳定免费接口、易失效且客户端拉取风险高）。
- **推荐分三期落地**：**P0（MVP）**先上官网三家重置订阅 + 补齐 AGY 本地告警 + 接通 Bark / cc-connect 推送；**P1** 做个人窗口一键铃铛订阅、Claude/Codex 个人重置卡到期提醒与「预告重置 vs 暂缓烧卡」联动建议；**P2** 视用户反馈在 `fuyu.tix.xin` 部署轻量 Cloudflare Worker 国内直连缓存镜像（附中文摘要）并补通用 Webhook / `ntfy`（支持合盖休眠预约投递）。

---

## 三家官网额度重置机制与现状

截至 2026-12-09，三家厂商均未提供面向个人订阅用户的官方 Webhook 或原生手机推送来通知额度重置，但各自已形成清晰的窗口机制、官网重置惯例与内部接口：

| 维度 | OpenAI Codex | Google Antigravity（AGY） | Anthropic Claude（Claude Code） |
|---|---|---|---|
| **个人常规窗口** | 5h（`primary`）+ 7d（`secondary`）+ 模型专属窗口（如 `additional_rate_limits` 中的 Codex Spark） | Gemini 5h / Weekly + 3P（第三方模型）5h / Weekly，另有按模型 `quotaInfo`（`remainingFraction` + `resetTime`） | 5h 滑动窗口 + 7d 周窗口 + 按模型周额度（Opus / Sonnet / Fable）+ Extra Usage |
| **官网全员重置惯例** | 极高频（2026 年累计 76 次，平均间隔 5.9 天）；由 `@thsottiaux`（Tibo Sottiaux）在 X 发布，含**已完成重置**、**预告重置**（如“明日 PT EOD 前”）与**发放重置卡** | 高频（2026 年 5 月起累计 19 次，近期 5 次平均间隔 3.6 天，中位数 8 天）；由 `@_mohansolo`（Varun Mohan）及 `@_anshulr` 在 X 发布，多伴随里程碑/版本/故障修复 | 中低频（2026 年累计 12–16 次，平均间隔 ~12–14 天）；由 `@ClaudeDevs` / `@claudeai` / `@lydiahallie` 发布，近期偏向发**可手动兑换重置卡** |
| **官方手动重置卡（Banked Reset）** | **有**（Reset Credits），可在 Codex CLI `/usage` 或 ChatGPT `Settings > Usage & billing` 手动兑换，**带到期时间** | **暂无**（以直接全员刷新为主） | **有**（Reset Grants / 内部代号 `cedar_ember`），可在 `Settings > Usage` 或 `clau.de/reset` 兑换，**带截止日期**（如 2026-11-10 发放、12-10 到期；Fable 5.2 发放、2027-03-08 到期） |
| **官方实时查询接口（只读）** | 1. OAuth：`GET https://chatgpt.com/backend-api/wham/usage` + `GET .../wham/rate-limit-reset-credits`（读 `~/.codex/auth.json` 的 `access_token` + `ChatGPT-Account-ID`）<br>2. CLI RPC：`codex app-server` 的 `account/rateLimits/read`<br>3. 本地：`~/.codex/sessions/*.jsonl` 的 `token_count` | 1. 本地 LanguageServer：`RetrieveUserQuotaSummary` / `GetUserStatus` / `GetCommandModelConfigs`<br>2. CLI 非交互（1.1.11+）：`agy -p /usage --output-format json`<br>3. Cloud Code：`POST .../v1internal:retrieveUserQuotaSummary` & `fetchAvailableModels` | 1. 本地：`statusLine` 透传 `rate_limits` / `~/.claude.json` 的 `cachedUsageUtilization`<br>2. CLI 控制协议：`claude -p` 发 `get_usage`<br>3. OAuth：`GET https://api.anthropic.com/api/oauth/usage?cedar_ember=1`（429 限流严格） |
| **官方状态页能否代用** | `status.openai.com/feed.rss` **只报故障**，不报额度重置 | 无个人/全员额度状态页 | `status.claude.com`（RSS/Atom/Webhook）**只报故障**，不报额度重置 |
| **已知踩坑点** | 仅读本地 JSONL 时静置不更新；早先客户端曾因缓存/提前周重置出现假重置抖动，需双读确认；切勿自行刷新回写 `auth.json` | `agy` 1.2.2+ 本地无 CSRF 请求返回 401；子进程探查需加 `AGY_CLI_DISABLE_AUTO_UPDATE=true` 防后台自更新，且需阻断未登录时弹出浏览器；`daily-cloudcode-pa` 偶发字段缺失 | OAuth 接口多开易 429 且无 `Retry-After`；refresh token 单次有效，第三方刷新会顶掉 CLI 登录；桌面端不触发 `statusLine` |

---

## 全网公开追踪源与开源项目对比

### 1. 公开「官网重置公告」追踪源（2026-12-09 一手实测）

为避免客户端直接爬取 X/Twitter，全网已演化出一批免 Key、低延迟、机器可读的社区追踪源。以下端点均于 2026-12-09 实测返回 `HTTP 200`：

| 站点 | 覆盖厂商 | 实测可用端点 | 响应结构与优势 | 局限与风险 |
|---|---|---|---|---|
| **[allresets.com](https://allresets.com)** | **Codex + AGY + Claude**（+ Grok） | `GET /api/v1/status`<br>`GET /api/v1/resets`<br>`GET /feed.xml`<br>`POST /mcp` | **单次请求拿全三家**；含 `latest_reset`、`scheduled_reset`、`active_watch`、`reset_offers`（含过期日与适用套餐）、`upstream` 健康字段；带 `Cache-Control: public, max-age=30, stale-while-revalidate=120`，CORS 全开，支持简体中文页 | 属于二级聚合（上游为 `codex-resets.com`、`agyresets.com`、`clauderesets.com`），需配单厂备源防单点故障 |
| **[didcodexreset.com](https://didcodexreset.com)** & **[agyreset.com](https://agyreset.com)** | Codex / AGY（姊妹站，Schema v1 完全同构） | `GET /api/status.json`<br>`GET /openapi/v1/status`（Codex）<br>`GET /rss/reset.xml` | **Quosparr 生产环境直接采用**；字段最严谨，含 `signalId`、`kind`（`reset_completed` / 预告）、`resetType`（`global` / `banked`）、`confidence`、`scheduleBasis`、`manualCompletions`、原始 X `postId` | **不含 Claude**；`Cache-Control: no-cache`，客户端需自行控制轮询间隔 |
| **[clauderesets.com](https://clauderesets.com)** & **[claude-reset.com](https://claude-reset.com)** | Claude | `clauderesets.com/feed.json` & `/feed.xml`<br>`claude-reset.com/api/v1/status` & `/data/summary.json` & `/rss.xml` | 专注 Claude 全员重置与 **Banked Reset Offers**，记录适用套餐、过期日（`usable_until` / `expires_on`）以及官方变更后的修订说明（`correction`） | 仅覆盖 Claude |
| **[geminireset.app](https://geminireset.app)** | Antigravity / Gemini | `GET /api/v1/latest`<br>`GET /api/v1/resets.json`<br>`GET /rss.xml`<br>`GET /calendar.ics` | **原生内置 `zh` / `en` / `ja` / `ko` 四语标题与摘要**，附原始 X 链接与引言，对中文客户端极其友好 | 仅覆盖 Antigravity / Gemini |
| **[quotareset.dev](https://quotareset.dev)** | Codex + Claude + AGY + Muse + Grok | `GET /api/events`<br>`GET /feed.xml` | 扁平事件流，带 `verification: curated \| provisional` 核实状态标签与 `usable_until` | `Cache-Control: no-store`，字段略简 |
| **[geminiresets.net](https://geminiresets.net)** / **[antigravity-resets.com](https://antigravity-resets.com)** / **[aireset.me](https://aireset.me)** / **[nextreset.net](https://nextreset.net)** | AGY / Codex / Claude | 均有 `/feed.xml` 或 `/rss.xml` 及 `/api/v1/status` | 生态活跃，可作为备用镜像或供用户在自定义订阅源中填写 | 部分站点的结构或停更风险需持续观察 |

### 2. 开源竞品与代表项目做法学习（2026-12-09 查询）

| 项目 | 形态 / 热度 | 核心亮点（值得浮屿借鉴） | 值得避开的坑 |
|---|---|---|---|
| **[Licoy/Quosparr](https://github.com/Licoy/Quosparr)**（原 `codex-runway`） | Go 跨平台托盘/菜单栏（★348，2026-12-08 更新） | 1. 同时支持 Codex / Claude / AGY / Grok；<br>2. `internal/resettoday` 统一接入 `didcodexreset.com` 与 `agyreset.com`；<br>3. 四类告警清晰拆分（`quota`、`resetCredit`、`rateLimitResetDetected`、`rateLimitResetUpcoming`），预告重置在 **60m / 30m** 仅触达一次；<br>4. 实现了 Claude `?cedar_ember=1` 重置卡解析与 `coalesce` 别名去重 | 客户端直接直连第三方站，未配多源降级与中文摘要回退；暂无移动推送（Bark / 微信 / 飞书） |
| **[steipete/CodexBar](https://github.com/steipete/CodexBar)** | macOS 菜单栏（行业标杆） | 1. Codex OAuth `wham/usage` + `wham/rate-limit-reset-credits` + 到期前 3 天汇总 & 1 天 / 1 小时提醒；<br>2. **防假周重置双读确认状态机**（至少隔 60s 二次核对，避免接口抖动误报重置）；<br>3. AGY 用 `agy -p /usage --output-format json` 兜底，并注入 `AGY_CLI_DISABLE_AUTO_UPDATE=true` + 阻断浏览器拉起；<br>4. 标准化外部 Hook 事件（`quota_low`、`quota_reached`、`quota_reset`、`provider_unavailable`） | 不追踪全员官网公告；仅限 macOS 菜单栏 |
| **[msfbeast/reset](https://github.com/msfbeast/reset)** | macOS 菜单栏（★3，2026-12-04 更新） | 1. **合盖休眠手机也能收重置提醒**：提前把 `resetsAt` 预约写入 `ntfy` 延迟投递队列；<br>2. **消耗速率预测**（“按当前速度 10:07 耗尽，早于重置时间”）；<br>3. 通知带快捷动作按钮 | 提供可选 Auto-start（发一词 Prompt 自动开新窗口），存在平台风控争议，浮屿不宜默认引入 |
| **[whmc76/codex-reset-radar](https://github.com/whmc76/codex-reset-radar)** | Chrome / Edge 扩展（★3） | 首创**「重置卡决策建议」**：把“官网是否可能很快全员重置”与“手头 Banked Reset 何时过期”放在一起，只读提示「暂缓消耗」或「临期快用」 | 仅限浏览器与 Codex |
| **[doggy8088/codex-reset-checker](https://github.com/doggy8088/codex-reset-checker)** | Node CLI（★88，2026-11-27 更新） | 清晰规范了只读 `auth.json` 查 `wham/usage` 与 `wham/rate-limit-reset-credits` 的安全实践（绝不输出 token、绝不未经确认消耗重置卡） | 仅手动 CLI 查询，无常驻订阅 |
| **[Wang-JDong/codex-quota-monitor](https://github.com/Wang-JDong/codex-quota-monitor)** & **[adfsfsa/codex-wechat-alert](https://github.com/adfsfsa/codex-wechat-alert)** | 自托管脚本 / GitHub Actions | 1. **首次运行基线静默**，避免历史帖轰炸；<br>2. 事件五态细分（已完成 / 进行中 / 未来计划 / 疑似 / banked），低置信度明确提示“请确认”；<br>3. 持久化去重 + 飞书 / Server酱微信推送 | 依赖自托管免费 X 抓取或 RSSHub，维护脆弱，不适合内置进桌面客户端 |

---

## 浮屿现状盘点与短板

核对当前仓库 `main` 分支代码，浮屿已经具备良好的用量与推送地基，但距离「三家官网重置额度消息订阅通知」还有 5 处明显缺口：

1. **告警逻辑写死两家且漏掉模型窗口**：`src/desktop/ui/features/agent-status/quotaAlerts.ts` 中 `QuotaAgent = "claude" | "codex"`、`QuotaWindow = "fiveHour" | "sevenDay"`，完全不包含 **Antigravity**（以及它的 `models` 字段里的 `3p5h` / `3p7d`）。
2. **个人重置检测过于脆弱**：`takeQuotaAlerts` 依赖内存里的 `state.reached` 记录曾触发 ≥80% 提醒线，随后观测到用量下跌 ≥30% 才触发 `reset`；且 `isStale()` 超过 15 分钟即跳过、`liveUsage()` 过了 `resetsAt` 会直接把窗口置 `null`。结果是：**重启应用即丢失状态；用满额度停手后，Codex（仅读本地 JSONL）和 Claude（`statusLine`）静置不更新，根本收不到重置通知**。
3. **额度提醒未接通手机推送**：`src/desktop/ui/features/agent-status/reminder-settings/tableEvents.ts` 中 `quotaLow` 与 `quotaReset` 两行的 `push` 字段均为 `null`；尽管浮屿已有完整的 **Bark**（`src/desktop/tauri/src/phone_push/mod.rs`）和 **cc-connect**（`src/desktop/ui/features/agent-status/push/sendPush.ts`，支持微信/飞书/钉钉/Telegram/Discord），但目前只推会话事件（`waiting` / `completed` / `failed`）。
4. **完全没有「官网全员重置公告」与「手动重置卡」能力**：
   - 无任何官网重置公告源拉取、去重与展示。
   - `src/desktop/tauri/src/claude_usage/source.rs` 请求 `/api/oauth/usage` 未附带 `?cedar_ember=1`，未读取个人重置卡。
   - `src/desktop/tauri/src/agent_status/codex_usage.rs` 仅解析本地 `~/.codex/sessions/*.jsonl`，未接只读 OAuth `wham/usage` 与 `wham/rate-limit-reset-credits`。
5. **岛上提醒偏瞬时**：`useQuotaAlert.ts` 的 `QUOTA_ALERT_MS = 4000`，仅闪现 4 秒且不进最近通知记录，用户离开工位几秒就会错过，也没有入口查看「最近官网何时重置过」或「手头有没有快过期的重置卡」。

---

## 浮屿落地方案设计

### 1. 总体架构（双引擎 + 统一事件总线 + 多通道触达）

```mermaid
flowchart LR
  subgraph Sources["数据源层（Rust 后台）"]
    F1["官网重置主源<br/>allresets.com/api/v1/status"]
    F2["按厂降级备源<br/>didcodexreset / agyreset / claude-reset"]
    P1["Claude 个人额度与重置卡<br/>statusLine / CLI / OAuth?cedar_ember=1"]
    P2["Codex 个人额度与重置卡<br/>JSONL + 可选只读 wham API"]
    P3["AGY 个人额度<br/>Local LS / agy CLI / Cloud Code"]
  end

  subgraph Core["重置订阅核心（Rust + 前端 Store）"]
    DEDUP["归一化与跨源去重<br/>按 provider + X postId / eventId<br/>首次基线静默 · 持久化水印"]
    TIMER["个人窗口订阅调度器<br/>持久化 resetsAt + 到点轻复核<br/>防假重置双读确认"]
    ADVISOR["重置卡与预告联动判断<br/>3d / 24h / 1h 临期提醒<br/>预告重置时提示暂缓烧卡"]
  end

  subgraph Delivery["多通道通知层（复用浮屿现有能力）"]
    ISLAND["灵动岛通知胶囊 + 最近通知栏<br/>含跳转原帖 / clau.de/reset 动作"]
    PANEL["Agent 页额度条轻量动态徽标<br/>不抢占会话列表主视觉"]
    SOUND["专属音效<br/>quotaReset.wav / quotaLow.wav"]
    PUSH["手机 / 远端推送<br/>Bark · cc-connect · P2 Webhook/ntfy"]
  end

  F1 --> DEDUP
  F2 -. "主源失败/超时时降级" .-> DEDUP
  P1 --> TIMER
  P2 --> TIMER
  P3 --> TIMER
  P1 --> ADVISOR
  P2 --> ADVISOR
  DEDUP --> ADVISOR

  DEDUP --> ISLAND
  DEDUP --> PANEL
  DEDUP --> SOUND
  DEDUP --> PUSH
  TIMER --> ISLAND
  TIMER --> SOUND
  TIMER --> PUSH
  ADVISOR --> ISLAND
  ADVISOR --> PANEL
  ADVISOR --> PUSH
```

### 2. 官网重置订阅引擎（`src/desktop/tauri/src/reset_feed/`）

**拉取策略**：
- **默认轮询间隔**：15 分钟（设置可调 5–60 分钟），支持手动「立即检查」（最小间隔 60 秒防刷）。
- **代理复用**：复用浮屿现有用量代理配置（`claude_usage` 的 `proxy` 设置），确保国内网络环境下可达。
- **主备降级**：
  - 优先单次请求 `GET https://allresets.com/api/v1/status`（一次拿到 Codex / AGY / Claude 三家最新重置、预告与重置卡活动；携带 `If-None-Match` / `If-Modified-Since`，并在解析前校验各厂商 `upstream.ok` 与 `upstream.stale`）。
  - 若 `allresets.com` 请求失败、超时（8 秒）或某家 `upstream.stale == true`，按厂商精准降级：
    - Codex → `https://didcodexreset.com/api/status.json`
    - Antigravity → `https://agyreset.com/api/status.json`（标题中文化备选 `https://geminireset.app/api/v1/latest`）
    - Claude → `https://claude-reset.com/api/v1/status`（或 `https://clauderesets.com/feed.json`）
  - 失败时指数退避（最大 60 分钟），保留上次缓存状态并在设置页展示健康状态与上次成功检查时间，**不弹打扰用户的网络报错**。

**统一事件模型（前后端共享契约）**：
```ts
type ResetProvider = "codex" | "antigravity" | "claude";

type ResetEventKind =
  | "global_reset_completed"   // 官网已全员重置
  | "global_reset_scheduled"   // 官网预告将在某时间窗口重置
  | "banked_reset_granted"     // 官网新发放手动重置卡/活动
  | "banked_reset_expiring"    // 重置卡临期（3d / 24h / 1h）
  | "personal_window_reset";   // 个人 5h / 7d / 3P / 模型窗口刷新

type ResetNoticeEvent = {
  id: string;                  // 跨源去重键，如 "antigravity:x:2129336314948681895"
  provider: ResetProvider;
  kind: ResetEventKind;
  confidence: "confirmed" | "provisional";
  announcedAt: number;         // Unix ms
  effectiveAt?: number | null; // 预告重置目标时间
  expiresAt?: number | null;   // 重置卡截止时间
  plans?: string[];            // 适用套餐，如 ["pro", "max", "ultra", "team"]
  models?: string[];           // 涉及模型池，如 ["gemini"] / ["fable"]
  title: string;               // 简明标题（支持中英）
  summary: string;             // 原文摘要或说明
  sourceUrl?: string | null;   // 权威原帖 URL（X status 链接）
  redeemUrl?: string | null;   // 手动兑换链接（如 https://clau.de/reset）
  sourceAuthor?: string | null;
};
```

**防误报与去重铁律**：
1. **跨源统一主键**：从 `source_url` 中抽取 X `status/<postId>` 作为规范主键（无 `postId` 时退回 `provider + kind + utc_day + slug`）。主源与备源都报同一条公告时严格合并，永不重复推两条。
2. **首次开启基线静默**：用户首次打开订阅开关时，拉取当前快照把既有事件 ID 全部写入持久化水印文件（`<数据目录>/reset-feed-state.json`），展示在面板动态区但**不触发弹窗、音效或手机推送**，只通知开启之后新出现的公告。
3. **预告重置单次递减提醒**：参考 Quosparr，针对同一条 `global_reset_scheduled` 仅在距离生效 **60 分钟内 / 30 分钟内**各最多提醒一次；若错过 60 分钟窗口直接落入 30 分钟内，只发更紧迫的那一条。
4. **置信度诚实标注**：若上游标为 `provisional` 或 `contextual_inference`，文案统一前缀「疑似」并附原帖链接，不误导用户。

### 3. 个人窗口重置订阅与重置卡增强

- **纳入 Antigravity 全窗口**：把 `quotaAlerts.ts` 扩展为按 `AgentUsageSource` 驱动，覆盖 `claude`（`fiveHour`、`sevenDay`、`models`）、`codex`（`fiveHour`、`sevenDay`、`models`）、`antigravity`（`fiveHour`、`sevenDay`、`models` 中的 `3p5h` / `3p7d`）。
- **一键铃铛订阅（One-shot）+ 常驻规则（Standing）**：
  - 在岛上悬停卡片或 Agent 页额度行增加轻量铃铛按钮「重置时提醒我」，点击后把 `{ provider, windowKey, resetsAt }` 写入持久化订阅存储（`localStorage` key `fuyu-quota-reset-subs`），**重启与休眠恢复不丢**。
  - 达到 `resetsAt + 15s` 时，按各家能力做一次轻量复核（Claude 走已有 `fallback`、AGY 走本地 LS/Cloud、Codex 若开启 OAuth 只读则查 `wham/usage`）；若成功且确认用量归零，发出「已确认重置」通知；若离线或遇到 429 限流，优雅降级发出「已到官网预计重置时间（待联网确认）」，绝不静默吞掉通知。
- **提前全局重置实测感知**：当本地/OAuth 读到某窗口距上次 `resetsAt` 仍有 > 30 分钟，但已用比例突然从 ≥ 20% 归零且 `resetsAt` 前移时，参考 CodexBar 间隔 ≥ 60 秒二次复核确认后，发出「检测到账号额度提前重置」提示（与官网公告相互印证）。
- **个人手动重置卡读取（P1）**：
  - **Claude**：`src/desktop/tauri/src/claude_usage/source.rs` 改为请求 `https://api.anthropic.com/api/oauth/usage?cedar_ember=1`，解析 `cedar_ember.grants`（单条字段异常则整块丢弃防误报，保持不刷新 token 原则）。
  - **Codex**：新增可选（默认关闭或随用量开启）只读路径读取 `~/.codex/auth.json` 调用 `GET https://chatgpt.com/backend-api/wham/usage` 与 `GET .../wham/rate-limit-reset-credits`（遵守 `config.toml` 的 `chatgpt_base_url`，不修改 `auth.json`）。
  - **到期与决策联动**：剩余可用卡在到期前 **3 天 / 24 小时 / 1 小时** 提醒；当同时存在「官网预告即将全员重置」与「手头有可用重置卡」时，提醒文案附注“官网预告即将全员重置，可暂缓手动消耗”。

### 4. 订阅配置、岛上交互与推送通道

- **设置页组织（设置 → AI Agent → 提醒 / 额度重置订阅）**：
  - **厂商订阅开关**：`Codex`、`Antigravity (AGY)`、`Claude` 三项独立勾选（被用户在「显示哪些 Agent」中隐藏的厂商默认不打扰）。
  - **事件订阅粒度**：
    - `官网全员重置（已生效）`（默认开）
    - `官网预告重置（提前 60m / 30m）`（默认开）
    - `官方免费重置卡发放与临期提醒`（默认开）
    - `个人窗口重置提醒`（可选：仅触发过低额度提醒线 / 每次重置 / 仅手动点铃铛订阅的窗口）
  - **推送表集成（`tableEvents.ts`）**：
    - 为 `quotaLow`、`quotaReset` 与新增的 `officialReset` 行开放 `push` 列开关。
    - 官网公告支持勾选**「立即推手机（忽略离开电脑时长）」**——区别于会话完成/等待（人在电脑前不用推手机），官网突发全员重置或免费领卡往往需要在外出/手机端第一时间知道。
- **灵动岛展示与交互**：
  - **收起态提醒胶囊**：收到官网重置/领卡时弹出，停留时间可与普通提醒对齐（支持悬停驻留、写入最近通知栏，不再 4 秒一闪即逝），点击可直接打开原帖或官方兑换页（如 `clau.de/reset` / ChatGPT Usage 页）。
  - **展开态 Agent 页**：在顶部额度行旁以极轻量的动态提示条呈现（如 24 小时内刚全员重置，或有 72 小时内即将过期的重置卡时才显示一行紧凑提示，平时不占空间），悬停查看详情、来源作者与原帖链接。
- **推送通道**：
  - **P0 直接复用**：现有 **Bark**（iOS / Apple Watch）与 **cc-connect**（微信 / 飞书 / 钉钉 / Telegram / Discord），零新增账号配置成本。
  - **P2 可选扩展**：通用 **Webhook**（适配飞书机器人、钉钉、企业微信、Slack、Discord、Server酱）与 **`ntfy`**（利用 `At: <unix_ts>` 延迟投递头，让用户电脑合盖休眠后手机依然准点收到个人窗口重置提醒）。

---

## 分期实施计划与开放问题

### 实施路线

| 阶段 | 核心交付 | 改动面（预估） | 风险与验证 |
|---|---|---|---|
| **P0（MVP）** | 1. Rust 后台 `reset_feed` 模块（主源 `allresets.com` + 三家备源降级 + X `postId` 去重 + 首次基线静默 + 复用代理）；<br>2. 前端设置项（三家开关 + 事件粒度 + 立即推手机选项）与提醒表接入；<br>3. 灵动岛胶囊 + 最近通知 + 音效 + **Bark / cc-connect** 推送；<br>4. Agent 页轻量重置动态条 + 原帖/兑换链接；<br>5. 补齐 `quotaAlerts.ts` 支持 **Antigravity**（含 `3p5h` / `3p7d`） | Rust：`src/desktop/tauri/src/reset_feed/` + 命令封装<br>前端：`agent-status/` 提醒表、推送、额度区、i18n | 风险低、不碰账号凭据；单测覆盖主备解析/去重/基线静默 + 回归页验证 |
| **P1（个人深化）** | 1. 个人窗口一键铃铛持久化订阅 + 到点轻复核；<br>2. Claude `source.rs` 补 `?cedar_ember=1` 读重置卡；<br>3. Codex 增可选只读 `wham/usage` + `wham/rate-limit-reset-credits` + 双读防假重置；<br>4. 重置卡 3d/24h/1h 到期提醒与「预告重置 vs 暂缓烧卡」联动提示 | Rust：`claude_usage/source.rs`、`agent_status/codex_usage.rs`<br>前端：`quotaAlerts.ts`、额度悬停卡片 | 需注意 OAuth 429 限流与不修改官方凭据文件；需在 Mac/Win 真机核对三家样本 |
| **P2（生态与国内优化）** | 1. 在 `fuyu.tix.xin` 部署 Cloudflare Worker 轻量聚合镜像（5 分钟边缘缓存 + 中文摘要，国内免代理直连）；<br>2. 补通用 Webhook 与 `ntfy`（合盖预约推送）；<br>3. 可选自定义 RSS/JSON 源 | `src/website/` 或独立 Worker + `phone_push` 扩展 | 几乎零运维成本（CF Worker 免费额度充裕） |

### 需要确认的决策点

在正式建单开工前，以下 4 点建议先拍板：

1. **范围优先级**：是否先按 **P0（官网全员重置订阅 + AGY 进告警 + 接通 Bark / cc-connect 推送）** 起步，再在 P1 补齐 Codex 官方只读接口与重置卡？还是希望 P0 直接把个人窗口铃铛订阅或重置卡一起做完？
2. **数据源策略**：是否接受客户端默认直连 `allresets.com`（降级 `didcodexreset.com` / `agyreset.com` / `claude-reset.com`），还是希望同步在 `fuyu.tix.xin` 挂一个极简 Cloudflare Worker 做统一中转与国内直连加速？
3. **推送通道优先级**：P0 先复用现有的 **Bark + cc-connect** 是否足够，还是首版就需要补**通用 Webhook（飞书/钉钉/企业微信/Telegram）**或 **`ntfy`（合盖休眠提醒）**？
4. **个人 Codex 官方接口态度**：Codex 的 `wham/usage` 与 `rate-limit-reset-credits` 需要只读读取 `~/.codex/auth.json` 的 OAuth token（与 CodexBar / Quosparr / codex-reset-checker 一致，不改写文件）；在浮屿里你希望它「默认关闭、用户勾选开启」（参考 Claude 的「向 Anthropic 查用量」开关），还是默认开启？

---

## 来源

以下来源均于 2026-12-09 核对：

- 公共重置追踪站与实测端点：
  - AllResets（多平台聚合主源）：https://allresets.com 、https://allresets.com/api/v1/status 、https://allresets.com/api/v1/resets 、https://allresets.com/feed.xml 、https://allresets.com/llms.txt
  - Did Codex Reset & Agy Reset（Codex / AGY 姊妹站，Schema v1）：https://didcodexreset.com/api/status.json 、https://didcodexreset.com/openapi/v1/status 、https://didcodexreset.com/llms.txt 、https://agyreset.com/api/status.json
  - Claude Resets / Claude Reset：https://clauderesets.com/feed.json 、https://claude-reset.com/data/summary.json 、https://claude-reset.com/api/v1/status
  - Gemini Reset / Gemini Resets / Antigravity Resets：https://geminireset.app/api/v1/latest 、https://geminiresets.net/feed.xml 、https://antigravity-resets.com/api/v1/status
  - QuotaReset / AI Reset / NextReset：https://quotareset.dev/api/events 、https://aireset.me/rss.xml 、https://nextreset.net/api/status
  - 厂商官方状态页：https://status.openai.com/feed.rss 、https://status.claude.com
- 开源参考项目与源码文档：
  - Licoy/Quosparr（`internal/resettoday/feed.go`、`client.go`、`internal/claude/resetgrants.go`、`internal/alerts/alerts.go`、`internal/runway/quota_alerts.go`）：https://github.com/Licoy/Quosparr
  - steipete/CodexBar（`docs/codex.md`、`docs/antigravity.md`、`docs/configuration.md`）：https://github.com/steipete/CodexBar
  - msfbeast/reset（ntfy 合盖预约推送与窗口追踪）：https://github.com/msfbeast/reset
  - doggy8088/codex-reset-checker（Codex `wham/usage` 与 `rate-limit-reset-credits` 只读规范）：https://github.com/doggy8088/codex-reset-checker
  - whmc76/codex-reset-radar（重置信号 + 重置卡决策建议）：https://github.com/whmc76/codex-reset-radar
  - Wang-JDong/codex-quota-monitor（可信白名单 + 首次基线静默 + 飞书推送）：https://github.com/Wang-JDong/codex-quota-monitor
  - adfsfsa/codex-wechat-alert（GitHub Actions + Server酱微信推送）：https://github.com/adfsfsa/codex-wechat-alert
- 仓库内既有参考与现状代码：
  - [claude-code-usage-sources.md](claude-code-usage-sources.md)
  - [harnesses.md](/docs/architecture/agent/harnesses.md)
  - [quotaAlerts.ts](/src/desktop/ui/features/agent-status/quotaAlerts.ts) 、[runner.rs](/src/desktop/tauri/crates/fuyu-kernel/src/agent_status/quota/runner.rs) 、[tableEvents.ts](/src/desktop/ui/features/agent-status/reminder-settings/tableEvents.ts)
  - [codex_usage.rs](/src/desktop/tauri/crates/fuyu-kernel/src/agent_status/codex_usage.rs) 、[antigravity.rs](/src/desktop/tauri/crates/fuyu-kernel/src/claude_usage/antigravity.rs) 、[source.rs](/src/desktop/tauri/crates/fuyu-kernel/src/claude_usage/source.rs) 、[phone_push/mod.rs](/src/desktop/tauri/src/phone_push/mod.rs)
