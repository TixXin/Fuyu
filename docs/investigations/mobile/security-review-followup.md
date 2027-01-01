# 手机 App 上线前安全复审回归与补充审查（E113.19.14）

复审日期：2026-12-17 · 基线提交：`ee732729d` · 上一轮：[security-review.md](security-review.md)（基线 `8874891b7`） · 总纲：[mobile-app-launch-plan.md](../../architecture/history/mobile-app-launch-plan.md) · 总议题：#2058

本轮只读代码，不改产品代码，没跑测试，没起模拟器，没碰真机和线上中继。分两部分：一是把 12-13 那份报告里的 S-01 到 S-14 在当前代码里逐条核对；二是对 12-13 之后新加的面补一遍审查（会话附件、推送分类与静音、用量与失败原因、保持唤醒与叫醒地址、「现在插话」和「停下并发送」、「本次编辑」、深链、新协议方法的授权）。

---

## 结论

**上一轮 14 条里 13 条已修、1 条部分修，高危和中危已全部修掉。**新发现 1 条中危、6 条低危，都要已经配对的手机，或者要用户点 AI 给的链接，局域网里的陌生人或只知道中继地址的人都做不到。

| 状态 | 条数 | 编号 |
|---|---:|---|
| 已修 | 13 | S-01 ～ S-12、S-14（S-09 的 iOS 部分靠系统「显示预览」设置，按设计接受） |
| 部分修 | 1 | S-13：备份已关；全局明文流量仍放开，只是换了配置写法 |
| 没修 | 0 | — |
| 无法判断 | 0 | — |

| 新发现 | 级别 | 一句话 |
|---|---|---|
| **N-01** | **中** | 手机发消息时可以带 `permissionMode: "acceptEdits"`。电脑把手机审批权限设成「只能拒绝」或「不能审批」，手机照样能让 Claude 不经批准直接改文件 |
| N-02 | 低 | 往终端插话时，会话状态读不到（`phase` 为空）就跳过「正在等审批」的检查；读状态和真正输入之间也有时间差 |
| N-03 | 低 | 附件总配额满了，会删掉任何手机、任何会话 5 分钟前的附件；附件文件按默认权限写盘 |
| N-04 | 低 | 配对码明文带着电脑网卡的 MAC 地址和广播地址，手机存了却没有任何地方用 |
| N-05 | 低 | 「本次编辑」的路径会显出不可见字符，正文改动行不会，方向控制符能让一行代码看起来和实际不一样 |
| N-06 | 低 | 会话记录订阅在整个手机桥只有 32 个名额，所有手机共用，一台已配对手机就能占满 |
| N-07 | 低 | 会话正文里的 Markdown 链接、插件卡片的「打开链接」点了直接跳浏览器，不显示真实域名 |

**上线前建议必须修：N-01。**其余低危可以带着上线，记进下一轮。

---

## 一、S-01 ～ S-14 回归

| 编号 | 原级别 | 状态 | 修在哪 | 测试守着没有 |
|---|---|---|---|---|
| S-01 中继 `RST` 打崩进程 | 高 | 已修 | `packages/mobile-relay/src/ws.mjs:8-15` 新增 `guardSocket`，升级入口 `relay.mjs:168-169`、`upgradeWebSocket` 开头、`connection` / `clientError` 都先挂兜底 `error` 监听；`_finalize`（`ws.mjs:346-358`）摘掉的只是 `_onError`，兜底监听还在 | `packages/mobile-relay/test/resetAndIsolation.test.mjs` |
| S-02 桌面直连口 `RST` 打崩宿主 | 高 | 已修 | `packages/mobile-client/src/node/wsServer.mjs:8-15` `guardSocket`；`directServer.mjs:50-51`、`wsServer.mjs:182-183` 入口先挂；`head` 也接上了（`wsServer.mjs:201`） | `packages/mobile-client/test/direct-reset.test.mjs` |
| S-03 演示模式免面容 ID 关保护 | 高 | 已修 | `src/mobile/src/ui/settings/BiometricApprovalCard.tsx:65` 演示中 `save` 是空操作，开关值另存在 `demoEnabled`（`biometricGate.ts:62-66`）；读钥匙串出错按「开着」处理（`biometricGate.ts:68-75`） | `tests/unit/mobile/mobile-biometric-approval.test.mjs`、`mobile-demo-isolation.test.mjs` |
| S-04 Codex 续聊参数注入 | 中 | 已修 | `src/desktop/tauri/crates/fuyu-kernel/src/agent_status/control/l1.rs:208-210` 先推 `--` 再推会话 id 和正文；`transcript/locate.rs:33` 拒绝以 `-` 开头的会话 id | `control/tests.rs:59-77`（含 `--remote=…` 和 `- 列表` 两种正文） |
| S-05 按全局 `deviceId` 计连接 | 中 | 已修 | `packages/mobile-relay/src/relay.mjs:96-97` 计数键改成 `roomId\0deviceId` | `resetAndIsolation.test.mjs`、`official.test.mjs` |
| S-06 房间不轮换、手机顶掉电脑 | 中 | 已修 | 房间号由密钥派生并要求证明（`rooms.mjs:18-50`、`roomProof.mjs`，前缀 `r2-`）；手机不能顶替同 id 的电脑（`rooms.mjs:68-76`）；解配后轮换房间（`mobile-bridge/src/runtime.ts:118-120`、`:248`，`roomState.ts:218`） | `packages/mobile-relay/test/roomProof.test.mjs`、`tests/unit/mobile/mobile-room-rotation.test.mjs`（Q-107 记过一次抖动） |
| S-07 直连口槽位、`seenNonces`、配对弹窗 | 中 | 已修 | 握手 10 秒截止（`directServer.mjs:6`、`:72-82`）；认证通过后才记 nonce，并有容量上限（`gateway.mjs:65-71`、`:254-268`）；被拒后退避（`recordPairDenial`，`gateway.mjs:207`） | `packages/mobile-client/test/direct-hardening.test.mjs`、`pair-request.test.mjs`、`tests/unit/mobile/mobile-pair-hardening.test.mjs` |
| S-08 限流和审计按可改的名字 | 中 | 已修 | TS 侧传 `deviceId`（`mobile-bridge/src/surfaces.ts:238-239`）；改名留痕（`gateway.mjs:270-276` 记 `pairedName` / `previousName`）；Rust 侧按 `deviceId` 计限流 | `tests/unit/mobile/mobile-bridge-hardening.test.mjs`、`fuyu-kernel/src/plugin_kernel/mobile_surface_tests.rs` |
| S-09 锁屏推送没脱敏 | 低 | 已修 | 审批详情、会话标题、末条回复都先过 `redactPushText` 再截断（`pushText.ts:81`、`:113`、`:118`，规则在 `pushRedact.ts`）；安卓 `Notices.kt:65-66` 设了 `VISIBILITY_PRIVATE` 和公开版文案。iOS 锁屏是否显示正文取决于系统「显示预览」设置，已写进说明 | `mobile-bridge-hardening.test.mjs`、`mobile-android-hardening.test.mjs` |
| S-10 自建版 Caddyfile 漏路由 | 低 | 已修 | `packages/mobile-relay/Caddyfile:18-21` 补齐 `/v1/push/grant`、`/v1/push/revoke` 和 `max_size 16KB` | `resetAndIsolation.test.mjs` |
| S-11 表面调用的链路取错 | 低 | 已修 | `surfaces.ts:323` 按当前请求的 `session.link.kind` 传链路 | `mobile-bridge-hardening.test.mjs` |
| S-12 深链数组参数崩溃、演示逃逸 | 低 | 已修 | `src/mobile/src/core/routeParams.ts:5-11` `firstParam` 统一取单值；新加的 `session-edits.tsx:27`、`session-edit-file.tsx:28-31` 也用它；`notifications.tsx:37`、`self-host.tsx:39` 演示中跳回首页；根部有 `RootErrorBoundary`（`app/_layout.tsx:54`） | `tests/unit/mobile/mobile-deep-link-hardening.test.mjs`、`mobile-push-links.test.mjs` |
| S-13 安卓明文、备份、钥匙串删除 | 低 | **部分修** | 已修：`src/mobile/plugins/withAndroidHardening.cjs:27-38` 关了 `allowBackup`，备份和设备迁移排除全部数据；`keychain.ts:61-70` 删除时两个 `accessGroup` 都删。**没改**：同一文件 `:21-25` 的 `network_security_config` 写的是 `<base-config cleartextTrafficPermitted="true" />`，安卓 7 起这个配置会盖过 `usesCleartextTraffic="false"`，所以明文流量照样全局放开。应用层只有自建中继地址过 `localCleartext.ts` 的私网检查（`selfHost.ts:2`），配对码里的局域网 `ws://` 地址没有这道检查 | `mobile-android-hardening.test.mjs`、`mobile-keychain.test.mjs` |
| S-14 坏请求地址打崩 | 高 | 已修 | `relay.mjs:146`、`:170`、`metrics.mjs:82`、`directServer.mjs:52` 都走不会抛错的 `parseRequestUrl`（`http.mjs:76-80`、`wsServer.mjs:17-23`） | `tests/unit/mobile/mobile-bad-urls.test.mjs` |

S-13 剩下的明文问题，维持原来的低危判断：会话内容走自己的 3DH 加 AES-GCM，明文 `ws://` 不会泄露消息内容；安卓的网络安全配置也只能按域名放行，按网段放行做不到。建议在 `network_security_config` 里写明原因，或者只给 `localhost` 和 Tailscale 的 MagicDNS 域名放行，再在应用层把配对码给的直连地址也过一遍 `isLocalCleartextHost`。

**S-13 复核结论（E113.19.61）**：`base-config` 的明文放开是有意保留的，不改。安卓系统的网络安全配置只能按域名放行，不支持网段，而电脑的局域网地址（192.168.x.x 等）和 Tailscale 地址（100.64.0.0/10）每台都不一样，关掉就会让局域网直连和 Tailscale 直连全断。真正拦公网明文的是原生层：`FuyuNetworkPackage` 给 React Native 的网络客户端装了 `LocalCleartextInterceptor`（`modules/fuyu-push/android/.../LocalCleartextPolicy.kt`），`http` / `ws` 只放行本机、`.local`、私网、链路本地、Tailscale 和 IPv6 私有地址，其余一律拒绝；自建中继地址另过 `localCleartext.ts`。`mobile-android-hardening.test.mjs` 现在把这个分工写成断言，别人想改成全局关或想加域名白名单时会先撞上它。配对码里的直连地址在 JS 层仍没过 `isLocalCleartextHost`（安卓上原生层会拦；iOS 没有这道原生拦截，另记）。

---

## 二、新协议方法在授权关着时会不会被拒

下表按 `plugins/v3/official/mobile-bridge/src/handlers.ts`、`pushHandlers.ts`、`surfaces.ts` 和电脑端 `src/desktop/ui/features/agent-status/host/controlHost.mjs` 逐个核对。「允许远程控制」指手机远控设置里的 `allowDesktopControl`；「审批权限」指电脑上给手机桥的审批档位（不能审批 / 只能拒绝 / 批准和拒绝 / 加本会话放行）。

| 方法 | 12-13 之后新加或改过 | 「允许远程控制」关着 | 审批权限是「只能拒绝 / 不能审批」 | 结论 |
|---|---|---|---|---|
| `control.uploadStart / Chunk / Done / Cancel` | 新加（会话附件） | 四个都拒（`handlers.ts:151-158`、`:169-193`，Q-56 修的）；`uploadStart` 还会核对会话确实存在（`:159-166`） | 不看审批权限 | 合理 |
| `control.sendPrompt`（含 `steer`） | 加了 `steer` | 不拒。只是不准把窗口切到前台（`:282`，`foregroundAllowed`）；终端和命令行续聊照常能发。设置页文案写明了「不打开时只能静默发送到终端」（`text.ts:118`） | **不看审批权限**，`permissionMode` 也照传，见 **N-01** | 有缺口 |
| `control.interrupt`（「停下并发送」先调它） | 不是新加，现在多了一个入口 | 不拒。只杀手机自己起的命令行子进程，或者往 tmux / WezTerm 发 Esc，不切前台（`control/interrupt.rs:110-140`） | 不看 | 和「静默发送」同一档，可以接受 |
| `control.slashCommands` | 新加 | 电脑端没授权的插件直接拒（`controlHost.mjs:339-342`）；手机桥本身是放行的 | 不看 | 合理（读描述的问题 Q-60 已修） |
| `agents.usage`（含 `refresh`） | 新加 | 不看 | 不看 | 只读；`refresh` 有 10–60 秒间隔，受限插件用不了（Q-101） |
| `push.register / setPrefs / unregister / status / presence` | 加了分类、静音、「正在看」 | 不看 | 不看 | 只影响本机自己的推送；`presence` 只压给这台手机的推送（`pushPrefs.ts:129-145`）；静音压不掉审批推送（`pushPrefs.ts:120`，Q-61） |
| `desktop.about` | 加了版本号、保持唤醒状态 | — | — | 只回布尔值和版本号（`handlers.ts:199-211`），没有路径和账号 |
| `surfaces.call`（剪贴板写图、收藏、删除等） | 剪贴板多了写方法 | 按每个方法声明的 read / write / control 档位查授权（`surfaces.ts:237-247`；`clipboardSurface.ts:138-200` 的新方法都是 `write`） | — | 合理 |
| `transcript.subscribe` | 改成增量推送 | 不看 | 不看 | 只读；名额问题见 N-06 |

---

## 三、新发现

### N-01 · 中 · 手机能用 `permissionMode: "acceptEdits"` 绕过电脑上设的审批档位

- **谁能做到**：已配对但恶意的手机；或者拿到已解锁手机的人。
- **前提**：会话能走命令行续聊（Claude Code 的 L1 `ClaudeCli` 通道），电脑上给手机桥的审批权限是「只能拒绝」或「不能审批」。是否打开「允许远程控制」都一样，因为续聊本来就不切前台。
- **现象**：用户想让手机只能看、只能拒，不能放行改动；可手机发一句「把 X 改了」，同时带上 `permissionMode: "acceptEdits"`，电脑就会用 `claude --resume <id> -p … --permission-mode acceptEdits` 起这一轮，所有文件编辑不经审批直接写盘。审批档位只拦 `approvals.decide`，不拦这条路。
- **位置**：
  - `plugins/v3/official/mobile-bridge/src/handlers.ts:45-53`（`PERMISSION_MODES` 含 `acceptEdits`）、`:268`（读参数）、`:283`（原样传给 `services.control.sendPrompt`）；`:128-132` 的 `capabilitiesForPhone` 只按「允许远程控制」改写能力，不看审批档位，也不从 `permissionModes` 里去掉 `acceptEdits`。
  - `src/desktop/ui/features/agent-status/host/controlHost.mjs:19`、`:85-91`、`:234-241`：照单收下并转给 Rust。
  - `src/desktop/tauri/crates/fuyu-kernel/src/agent_status/control/l1.rs:28`、`:152-158`：拼成 `--permission-mode acceptEdits`。
  - 对照：`approvalScope.ts:134-137` 在审批档位是 `none` 时会拒掉「本会话放行」，说明设计上确实想让审批档位管住手机的放行能力。
- **依据**：读代码推理，没有实跑。这个参数是 12-11 的 b7874ed56 加的，早于上一轮复审，上一轮漏了。手机界面 `RunOptions.tsx` 切模式时有确认框，但它只防手滑，防不了恶意手机。
- **建议修法**：手机桥在 `control.sendPrompt` 里，先用 `approvals.permission()` 拿审批档位；不是 `allow-and-deny` 或 `allow-session-and-deny` 时，拒绝 `acceptEdits`，返回 `PERMISSION_DENIED`。`control.capabilities` 回给手机的 `permissionModes` 同步去掉 `acceptEdits`。另补一条单测：审批档位是 `deny` 时带 `acceptEdits` 被拒，`plan` 和 `default` 照常放行。

### N-02 · 低 · 往终端插话时，会话状态缺失就跳过「等审批」检查

- **谁能做到**：已配对但恶意的手机，或误操作的正常用户。
- **现象**：68e4dd850 给 tmux、WezTerm、VS Code 三条终端通道加了检查：代理正在等审批或等回答时，不往终端里打字，免得手机发的文字带着回车落进审批框，选中默认项。但这道检查写在 `if let Some(phase) = ctx.phase` 里面，会话摘要缺失、`phase` 为空时整段跳过。另外，读状态和真正打字之间有时间差：代理刚弹出审批框、状态还没更新时，插进去的「1」加回车可能被当成「同意」。
- **位置**：`src/desktop/tauri/crates/fuyu-kernel/src/agent_status/control/l1.rs:728-736`；`control/mod.rs:41-51`（`busy_for`）。
- **依据**：读代码推理。时间差窗口有多大取决于钩子上报的延迟，拿不准。
- **建议修法**：终端通道在 `phase` 为空且会话还在跑（`ctx.running`）时一律拒发。审批档位低于「批准」时，插话只允许在代理明确处于 `running` 的时候发，或者干脆不给插话。

### N-03 · 低 · 附件配额满时会删别的手机、别的会话的附件；附件按默认权限落盘

- **现象**：总配额（200 MB、200 个）满了以后，`evictOldest(() => true, …)` 会按时间从旧到新删任何 5 分钟前的附件，不管是哪台手机、哪条会话传的。一台已配对手机连着上传，就能把另一台手机已经发出去、代理还没来得及读的附件删掉，代理读的时候文件已经不在了。另外临时文件用 `openSync(part, "w")` 创建，没有指定权限，在 macOS 上通常是 0644；能不能被别的本机用户读到，要看插件数据目录本身的权限，这点拿不准。
- **位置**：`plugins/v3/official/mobile-bridge/src/sessionAttachments.ts:183-201`（淘汰逻辑）、`:259`（创建文件）。
- **建议修法**：总配额满时先拒（返回 `QUOTA_EXCEEDED`），或者只淘汰同一台手机的旧附件；创建文件时传 `0o600`。

### N-04 · 低 · 配对码明文带电脑的 MAC 地址，手机存了却没用

- **现象**：37b745223 把电脑各网卡的 MAC 地址和广播地址写进了配对码（二维码和「粘贴配对码」都有）和 `welcome`，手机把它们存进 `pairStore`。可手机上找不到任何发网络唤醒包的代码，只在 `keepAwakeState.ts` 里判断了一下「有没有」。配对码会被截图、通过聊天工具转发，MAC 地址可以用来长期追踪这台设备。
- **位置**：`plugins/v3/official/mobile-bridge/src/runtime.ts:230-236`（写进配对码）、`:143-144`（写进 `welcome`）；`packages/mobile-client/src/pairing.mjs:43-49`；`packages/mobile-client/src/node/endpoints.mjs:24-39`；`src/mobile/src/core/pairStore.ts:58`；唯一读取处 `src/mobile/src/core/keepAwakeState.ts:44`。
- **建议修法**：配对码里不放 MAC 地址，只在加密的 `welcome` 里给；没有真正的网络唤醒功能之前，干脆两边都不发。手机端校验过广播地址只能是私网或 `255.255.255.255`（`wake.mjs:31-35`），所以恶意二维码让手机往公网发包这条路已经堵上了。

### N-05 · 低 · 「本次编辑」的正文改动行不显出不可见字符

- **现象**：「本次编辑」的路径会把控制字符、零宽字符和方向控制符都显出来（`src/mobile/src/ui/session/editsPath.ts:9-44`）。但改动行原样交给 `<Text>` 显示，用了 `U+202E` 这类方向控制符的代码（Trojan Source）在手机上看起来和实际写进文件的不一样。这个页面只用来看，不是审批入口；审批卡走的是 `visibleText.ts`，已经会显出这些字符，所以定为低危。
- **位置**：`src/mobile/src/ui/session/DiffLines.tsx:12-16`、`src/mobile/src/ui/session/diffView.ts:9-18`。
- **建议修法**：改动行先过一遍审批卡用的同一套不可见字符显出逻辑（`src/mobile/src/ui/approvals/visibleText.ts`），至少要把方向控制符换成可见标记。

### N-06 · 低 · 会话记录订阅 32 个名额，所有手机共用

- **现象**：Rust 端每条宿主连接最多 32 个订阅（`watch.rs:27`、`:166-170`），手机桥是一条连接，所有手机共用这 32 个。`transcript.subscribe` 只检查会话 id 的格式，不检查会话是否存在，也不按手机限数（`handlers.ts:243`、`:89-99`）。一台已配对手机订 32 个就能占满，别的手机打开会话时实时更新就订不上。
- **位置**：`plugins/v3/official/mobile-bridge/src/handlers.ts:89-99`、`:243`；`src/desktop/tauri/crates/fuyu-kernel/src/agent_status/transcript/watch.rs:27`、`:166-170`。
- **建议修法**：在 `TranscriptFanout` 里给每台手机设上限（比如 8 个），订阅前先确认会话在 `agents.sessions` 里。

### N-07 · 低 · 正文链接和插件卡片的「打开链接」不显示真实域名

- **现象**：AI 的回复里写 `[官网](https://别的地址)`，手机上一点就跳浏览器（只限 `http` / `https`）；插件卡片的 `openUrl` 动作也是。链接文字和真实地址可以不一样，可以用来钓鱼。
- **位置**：`src/mobile/src/ui/session/markdown/InlineText.tsx:44`；`src/mobile/src/ui/computer/PluginCard.tsx:39-41`。
- **建议修法**：链接文字和真实域名对不上时，先弹确认框，显示真实域名。

---

## 四、补充审查里确认没问题的

| 范围 | 结论 | 依据 |
|---|---|---|
| 附件文件名和落盘位置 | 通过 | 落盘名由电脑端生成（`<时间>-<随机>.<扩展名>`，`sessionAttachments.ts:329-330`）；目录是会话 id 的哈希（`sessionAttachmentRules.ts:128-136`）；每一步都过 `assertInsideRoot`（`sessionAttachmentDisk.ts:22-29`）；手机传来的名字只拿来显示，经 `safeDisplayName` 清洗 |
| 附件类型 | 通过 | 扩展名白名单只有图片、PDF 和纯文本类，其余一律落成 `.bin`（`sessionAttachmentRules.ts:22-46`、`:94-104`，Q-55）；不收 `.svg`、`.html` |
| 附件大小 | 通过 | 单个文件直连 20 MB、中继 5 MB，每次写分块都按当前链路重新判断（`sessionAttachments.ts:223-227`）；单会话 50 MB、总共 200 MB；每台手机同时最多 3 个上传；分块的序号和长度都严格校验（`:300-308`）；上传任务按 `deviceId` 隔离（`:220`、`:371`） |
| 推送分类和静音 | 通过 | 中继和推送网关只看得到 `alert` / `update` 两种 `kind`，加一个随机的 `collapseId`（`pushDelivery.ts:86-98`、`pushCoalesce.ts:68-76`）；分类、标题、正文都在端到端密文里；静音列表只存在电脑上 |
| 用量与失败原因 | 通过 | 失败原因只是一个枚举（`quota`、`rateLimit`、`network`、`stopped`、`other`，见 `failure_reason.rs:116-123`）；用量的 `error` 截到 48 字，过滤了内部码（`agentUsageBalance.ts:88-93`）；`plan` 截到 48 字；不带密钥、邮箱或接口地址 |
| 保持唤醒 | 通过 | 开关只在电脑端设置（`runtime.ts:81`），手机没有能改它的方法，只能读到 `keepAwake` 和 `keepAwakeActive` 两个布尔值 |
| 「停下并发送」与「现在插话」的授权 | 部分通过 | 都在手机端，由 `control.interrupt` 加 `control.sendPrompt` 组成，没有新的授权面。终端插话拒收控制字符（`control/mod.rs:28-36`，Q-68）；代理在等审批时不打字（68e4dd850），缺口见 N-02 |
| 「本次编辑」超大输入 | 通过 | Q-108、Q-109、Q-111、Q-116 已修，又经过四轮独立复审；路径长度上限 1024，显出不可见字符（`editsPath.ts`） |
| 深链 | 通过 | 新路由都走 `normalizeSessionParams` / `firstParam`；旧路由 `session-changes`、`session-diff` 把参数原样转过去，由新路由再清洗一遍；演示模式禁进 4 个页面（`routeParams.ts:1`） |
| 诊断复制 | 通过 | `diagnosticsReport.ts:25-90` 会遮掉配对码、链接、房间号、IP、域名、邮箱、用户名路径和长令牌 |
| 本机缓存加密（Q-26 当时说要换模型审） | 通过 | 用 AES-256-GCM，每次随机 IV，AAD 绑定 `desktopId` 和条目（`localCacheCrypto.ts:88-133`）；密钥按电脑分开放在钥匙串；解配时清掉（`localCache.ts:111`） |

## 五、没查的

- 没在真机或模拟器上跑过：推送实收、锁屏样子、附件上传的真实耗时和内存。
- 没核对 Claude Code 在 `-p --permission-mode acceptEdits` 下，是否真的对所有编辑类工具都不再走 PermissionRequest 钩子（N-01 的实际效果）；按官方说明推断是这样，拿不准。
- 「查看改动」（`git.status` / `git.diff`）功能已关（Q-83、Q-87），本轮没审。
- Q-112（v3 插件宿主不限制 `node:child_process`）属于插件平台，不在本轮范围。

---

## 六、2026-12-17 默认值变更对复审结论的影响

用户 2026-12-17 确认「按这套方案改默认值」（任务 E113.19.63，清单见 [remote-control-defaults.md](remote-control-defaults.md)）：手机桥的开启、允许远程控制桌面、保持唤醒，电脑端手机面板的音乐、计时器、文件中转、音量、动作、剪贴板粘到光标处、桌面视图，以及手机 App 的提醒和保持连接，都改成默认开；审批权限（最高档）和桌面操控等授权放进装完后的「允许」框、默认勾选，用户点一次才生效；不做的有在线语音识别同意、第三方插件的手机面板、官方托管中继和推送、生物识别确认。老用户明确设过的值不动。

本节只重新评估上面和 12-13 那份复审里**当初依赖「默认关」**的结论，没有重新读代码，也没有重新跑测试，上面各节的正文一字没改。「点一次允许」之后的状态等于「用户开了」，风险和原来用户手动打开之后一样；变的是**有多少人会处在这个状态里**，以及**用户是不是清楚自己开了什么**。

| 原结论 | 当初依赖什么 | 现在意味着什么 | 风险变化 |
|---|---|---|---|
| S-01、S-02、S-14（崩溃类，高危，已修）和 S-07（直连口的槽位、配对弹窗，已修） | 12-13 报告第 137-138 行的前提是「用户启用了手机远控」，装了不动的人没有监听 | 装完就在 `0.0.0.0:47821` 监听并用 mDNS 广播电脑名和公钥，同一 Wi‑Fi 的陌生人不用任何前提就能碰到直连口。修复本身没变，但「已修」现在是**唯一**一道防线，之前还有「没主动开的人不监听」这一层 | 变大：暴露面从「主动开启的人」扩到「装了插件的人」，已修项的回归测试成了硬要求 |
| S-07 里 `discoverable` 默认开、局域网陌生人每换一个随机 `deviceId` 就弹一次 60 秒配对通知的那一部分 | 该弹窗只在用户开了手机远控后才会出现 | 现在装完就会被弹。修复里的退避是按被拒绝的设备算的，换随机 `deviceId` 的问题已核：被拒后的退避同时按来源 IP 和 `deviceId` 记（`gateway.mjs` 的 `pairSourceKeys`，延迟 15 秒、5 分钟、15 分钟，最多记 256 条），所以同一个 IP 换随机设备号躲不开，要多个 IP 才能绕过 | 变大：从少数人变成默认状态；同一 IP 的骚扰有上限，多 IP 的没有
| 本报告第二部分整张表的「允许远程控制关着」那一列 | 表里「关着时四个上传方法全拒、不准把窗口切到前台」是默认状态下的保护 | 新装默认「允许远程控制桌面」开着，那一列只在老用户或用户自己关了之后才成立；会话附件上传（落盘到 `session-attachments`）、拉前台代为输入对新装用户默认可用 | 变大：N-03 已在 `3baabe296` 修好（配额满只回收上传者自己的附件，目录 0700、文件 0600），但附件上传本身从「要先开控制才碰得到」变成默认可达，附件会默认落到电脑磁盘 |
| N-01（中，`permissionMode: "acceptEdits"` 绕过审批档位） | 当初说的是电脑把手机设成「只能拒绝」或「不能审批」时手机仍能让 Claude 不经批准改文件 | 新装的审批档位默认勾选最高档（允许按会话放行和拒绝）后，这条绕过不再绕过档位，但它仍绕过**逐条审批**：手机一句话就能让 Claude 自动接受后续编辑。对想把档位调低的人，这条仍是缺口 | N-01 已在 `f2867d017` 修好（手机桥 `editApproval.ts`：审批档位不是「允许和拒绝」或「加本会话放行」时，带 `acceptEdits` 的发送回 `PERMISSION_DENIED`，档位读不到也拒）。但新装默认勾选最高档后，这道检查对新装用户基本都放行，等于手机一句话仍能让 Claude 自动接受后续编辑；它只对用户主动调低档位的人有保护作用 |
| 12-13 报告表 D 行（第 582 行）：默认档不是 `allow-session-and-deny` 时剥离 `sessionAllow`，并在入口拒绝 `allowSession` | 默认档是最低档（只能拒绝），剥离几乎总是生效；复审明确依赖这一点 | 新装用户在「允许」框点一次后就是最高档，`sessionAllow` 不再被剥离，手机上一次点击就能放宽后续同类审批。剥离逻辑本身没改，对停在低档的老用户仍然生效，但对新装用户基本不会触发 | 变大：这是整条链路里权力最大的一项，现在由「用户进插件详情亲手选」变成「点一次默认勾好的允许」，用户未必看清「本会话放行」意味着什么 |
| 第 333 行（限速、审计、岛上提示的前提：电脑开了某个面板的 `write` 或 `control`） | 默认只有只读和剪贴板读写，控制档要用户亲手打开并二次确认 | 动作（电脑上跑用户配的命令）、粘到光标处（可以带回车，焦点在终端时等于输入一行并执行，不需要桌面操控授权）和桌面视图的读取（窗口列表、界面文字、截图）对新装用户默认可用，不需要点「允许」；音量和亮度要「允许」框里的音频、显示授权，点按钮和输入文字要桌面操控授权，这几项在点允许前不可用。原来的「二次确认」变成默认开。S-08（限流和审计按设备 id 而不是可改的名字）的修复现在必须在真实使用里长期站得住；控制档的岛上提示仍是用户知道有事发生的唯一提示 | 变大：动作和桌面视图是最强的两项，原来靠「用户明确点过二次确认」兜底 |
| 桌面视图的保护（密码管理器、钥匙串、系统设置在 Rust 里写死拒绝，急停 30 秒） | 假设用户主动打开才用得到 | 保护本身没变，仍有效。**看窗口列表、读界面文字、截图不需要点「允许」，但现在每次读取都会写进记录并在岛上提示（同一台手机同一分钟内合并成一条，`d799fee4a`）**（只要桌面视图开着就能看，`computer:read` 只要声明就算有），只有点击和输入要桌面操控授权；macOS 上截图和读界面还要浮屿自己已有的屏幕录制和辅助功能权限，Windows 上没有这层系统授权，所以配对后马上就能看 | 变大：「看」从要先打开桌面视图并二次确认，变成配对后默认可看；这是上面「允许」框写「看屏幕」时容易被误解的地方，框里的授权只管点和输入 |
| S-09（锁屏推送脱敏，已修） | 提醒要用户先开 | 手机 App 新装提醒默认开，但系统通知权限仍由系统弹窗问，且官方托管推送仍然没有启用（自建网关才发），所以现实里能发出锁屏提醒的仍是填了网关的人 | 基本不变；官方推送上线时要重看 |
| S-03（演示模式免面容 ID 关保护，已修）、生物识别确认 | 本次不改，仍是「关，用户自己开」 | 没变 | 不变 |
| S-05、S-06 及中继相关结论 | 本次不开官方托管中继和推送 | 没变 | 不变 |
| N-02、N-04、N-05、N-06、N-07 | 都要已配对的手机，或用户点链接 | 本次变更不改配对门槛（配对仍要电脑上点确认）。N-02 已在 `185d82063` 修、N-04 在 `d628b22d4` 修、N-06 在 `454e7d0cd` 修（每台手机最多 8 个订阅，满了回收最久没用的）；N-05、N-07 本节没有核对是否已修 | 基本不变 |

综合：**已配对手机现在默认拥有的权力明显变大（最高档审批、桌面视图的读取、动作、粘到光标处（可带回车）、远程输入、附件上传），而配对本身的门槛没变**，所以「手机被盗或配对被钓鱼」的后果比 12-13 和 12-17 两轮复审评估时更重；这两轮的「高危和中危已全部修掉」仍然成立，但它们成立时假设的纵深（默认关）少了一层。其中最高档审批要用户在「允许」框里点一次允许才有，不点就仍是未授权；桌面视图读列表和读界面文字现在也有提示和记录，不再静默。建议：N-01 虽已修，但「默认最高档」让它对新装用户基本不起作用，所以「允许」框和商店文案要写清最高档意味着什么；「允许」框的文案必须逐项写清每一项能做什么，尤其是最高档审批、桌面操控和动作；官方托管中继和推送上线前重新过一遍 S-01、S-05 前置修复。
