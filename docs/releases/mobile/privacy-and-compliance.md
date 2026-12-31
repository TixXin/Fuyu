# 隐私问卷、Google Play 数据安全表与加密出口合规填写指南

> 本文逐条对照 `src/mobile/`、`packages/mobile-client/`、`packages/mobile-relay/` 与 `plugins/v3/official/mobile-bridge/` 当前源码整理，供上架 App Store Connect 与 Google Play Console 时填写。
> 加密出口合规与国内特殊合规申报涉及法律判断，本文仅列源码事实与选项，**必须由维护者本人最终确认**。

---

## 一、源码实核摘要（填写问卷的共同依据）

| 核查维度 | 源码实核结果 | 代码依据 |
|---|---|---|
| 账号体系 | 无注册、无登录、无姓名/邮箱/手机号 | `src/mobile/src/core/identity.ts`（仅本地生成随机设备 id `m-<12 字节随机>` 与 P-256 密钥对） |
| 业务数据传输 | 全部走 ECDH P-256 + HKDF-SHA256 + AES-256-GCM 端到端加密 | `packages/mobile-client/src/crypto.mjs`、`handshake.mjs`、`channel.mjs` |
| 推送正文加密 | 电脑与手机各自派生内容密钥 `K`，AES-256-GCM 加密；服务器与 APNs/FCM 只看到固定兜底文案 + 密文信封 | `packages/mobile-client/src/push.mjs`、`src/mobile/targets/notify/PushCipher.swift`、`src/mobile/modules/fuyu-push/` |
| 中继与推送网关可见数据 | 盲中继：随机 `roomId`、随机 `deviceId`、角色、帧时间/大小、IP（官方模式 IPv6 按 `/64` 归并，60 分钟空闲房自动回收，防重连按设备限流桶内存保留 2 分钟）；推送网关：房间号 16 字节 SHA-256 哈希、推送令牌（原值仅单次请求驻留内存；官方模式按令牌 SHA-256 哈希在内存记每日 300 条上限，最长保留 48 小时）、平台/环境/语言、电脑 id、消息类型（`alert`/`update`）、随机 `collapseId`、时间/密文大小、IP；**官方模式把已作废凭据的随机编号与到期时间写入 `0600` 文件（不含令牌、IP、房间号或内容，到期自动清理），反代 Caddy 日志已过滤删除客户端 IP 与请求路径**；自托管默认纯内存 | `packages/mobile-relay/src/relay.mjs`、`rooms.mjs`、`http.mjs`、`pushGateway.mjs`、`pushGrant.mjs`、`revokedStore.mjs`、`rateLimit.mjs`、`Caddyfile.official`、`OFFICIAL.md` |
| 第三方统计 / 广告 / 崩溃 SDK | **无**。仅含 Expo / React Native 基础组件、本地加密库；安卓端仅在开启推送时含 `firebase-messaging`（不含 `firebase-analytics`） | `src/mobile/package.json`、`src/mobile/modules/fuyu-push/android/build.gradle` |
| iOS 隐私清单 | `NSPrivacyTracking: false`；已声明 `NSPrivacyCollectedDataTypes`（仅 `NSPrivacyCollectedDataTypeDeviceID`：`Linked = false`、`Tracking = false`、`Purposes = [AppFunctionality]`，与下方商店隐私问卷保持一致）；已声明 4 类 Required Reason API：`UserDefaults` (`CA92.1`)、`FileTimestamp` (`C617.1`, `0A2A.1`, `3B52.1`)、`SystemBootTime` (`35F9.1`)、`DiskSpace` (`E174.1`, `85F4.1`) | `src/mobile/app.config.ts:55-76` |
| 语音识别音频 | 优先设备端离线识别；若语言不支持离线，先弹同意框（`VoiceConsentModal`），用户同意后由系统框架直接发往 Apple（iOS）或 Google/系统服务（Android）；浮屿不保存也不经手音频 | `src/mobile/src/ui/session/speechNative.ts`、`VoiceConsentModal.tsx` |
| 剪贴板敏感项 | 带 `masked` 标记的电脑剪贴板条目永不传给手机 | `docs/architecture/plugins/mobile-surface.md`（剪贴板适配器） |
| 数据删除路径 | 手机内「取消配对」会调 `device.unpair` 通知电脑删记录并调网关 `/v1/push/revoke` 作废凭据；卸载 App / 清除存储清除全部本地密钥与偏好 | `src/mobile/src/core/pairStore.ts`、`src/mobile/app/(tabs)/settings.tsx`、`packages/mobile-relay/src/pushGateway.mjs` |
| Android 手动检查更新 | 仅非 Google Play 安装的 Android 在「设置 › 关于」显示；只在用户主动点击时向 GitHub (`api.github.com`) 发不带用户信息的只读 GET（查版本标签，有新版时再读那条发布），GitHub 可见请求方 IP；iOS 不包含 | `src/mobile/src/core/androidUpdate.ts`、`src/mobile/src/ui/settings/UpdateCheckRow.tsx` |

---

## 二、App Store 隐私问卷（App Privacy Nutrition Label）填写建议

### 1. 前置总问题

- **“Do you or your third-party partners collect data from this app?”**
  - **情况 A（上线时若仅开放局域网直连 + 用户自托管中继，不提供官方托管中继 / 官方推送网关）**：按苹果定义，所有数据仅在用户自己的设备与用户自建服务器之间流转，开发者不接收任何数据，可选 **No, we do not collect data from this app**（前提：确认正式版未连向官方中继或官方推送网关）。
  - **情况 B（上线时若启用官方托管推送网关或官方托管中继 — 推荐按保守口径提前核对）**：官方推送网关在唤醒与登记时会短暂经手 APNs 推送令牌与随机设备标识，建议选 **Yes**，并仅勾选下方 **Identifiers → Device ID** 一项。

### 2. 逐类数据填写建议（按启用官方推送网关 / 官方中继口径）

| App Store 数据类型 | 是否勾选收集 | 用途（Purpose） | 是否关联身份（Linked to You） | 是否用于跟踪（Tracking） | 代码依据与说明 |
|---|---|---|---|---|---|
| **Identifiers → Device ID**（设备标识符） | **是**（与 `src/mobile/app.config.ts` 中 `NSPrivacyCollectedDataTypes` 保持一致） | **App Functionality**（应用功能） | **否（No）** | **否（No）** | `packages/mobile-relay/src/pushGateway.mjs`、`rooms.mjs`、`src/mobile/app.config.ts`：启用官方推送网关或官方中继时，服务器会经手 APNs 设备令牌（及按令牌 SHA-256 哈希的每日限流计数）与随机 `desktopId`/`deviceId`；无账号、不关联真实身份、原始令牌不落盘、不用于广告或跟踪。 |
| **User Content**（会话、消息、照片/视频、文件、音频、剪贴板等） | **否** | — | — | — | `packages/mobile-client/src/handshake.mjs`、`crypto.mjs`：全部端到端加密且仅在用户自己的手机与电脑间流转，官方服务器不可解密也不保存。语音识别若走云端系由系统 `SFSpeechRecognizer` 经用户明确同意后直接交由 Apple 处理，不经过浮屿服务器（`speechNative.ts`）。 |
| **Diagnostics**（崩溃日志、性能数据） | **否** | — | — | — | `src/mobile/package.json`：无任何崩溃上报或性能遥测 SDK。诊断页 `app/diagnostics.tsx` 仅本机展示，不上报。 |
| **Usage Data**（产品交互、广告数据） | **否** | — | — | — | `src/mobile/package.json`：无任何埋点或广告 SDK；`NSPrivacyTracking: false`。 |
| **Contact Info / Financial / Location / Health / Contacts / Browsing / Search / Sensitive Info** | **否** | — | — | — | 全仓未采集以上任何数据；不读取通讯录、精确定位或支付信息。关于客户端 IP：仅在内存中用于 60 秒滑动窗口限流（`rateLimit.mjs`），不用于定位推断、不落盘、不关联用户。 |

> **清单一致性说明**：`src/mobile/app.config.ts` 已同步配置 `NSPrivacyCollectedDataTypes`（`NSPrivacyCollectedDataTypeDeviceID`、`Linked: false`、`Tracking: false`、`Purposes: ["NSPrivacyCollectedDataTypePurposeAppFunctionality"]`），与上表保持逐项一致。官方托管模式中唯一写入磁盘的状态文件（`FUYU_PUSH_REVOKED_FILE`）仅存 12 字节随机凭据编号与到期时间，不含令牌、IP、房间号或内容，不新增可识别数据类型。客户端 IP（官方模式 IPv6 按 `/64` 归并）仅驻留内存约 2 分钟用于限流，且官方 Caddy 已过滤访问日志中的 IP 与路径（`packages/mobile-relay/Caddyfile.official`）。

---

## 三、Google Play 数据安全表（Data Safety）填写建议

### 1. 总览问题

| Google Play 表单问题 | 建议回答 | 代码依据 |
|---|---|---|
| Does your app collect or share any of the required user data types?（是否收集或分享用户数据） | **按是否启用官方托管节点决定**：仅直连/自托管 → **No**；启用官方托管推送网关 / 中继 → **Yes**（仅勾选「Device or other IDs」，且勾选 **Collected**、**Not shared**；若说明临时内存处理则勾选 **Processed ephemerally**） | `packages/mobile-relay/src/pushGateway.mjs`（令牌与房间哈希不落盘、单请求内存处理）；`src/mobile/modules/fuyu-push/android/build.gradle`（含 `firebase-messaging`，不含 `firebase-analytics`） |
| Is all of the user data collected by your app encrypted in transit?（传输中是否全部加密） | **Yes**（全部通过 HTTPS / WSS 或 ECDH P-256 + AES-256-GCM 端到端加密传输） | `packages/mobile-client/src/pushWake.mjs`（强制 `https://` 推送网关，仅本地调试允许 `localhost`）；`handshake.mjs`（所有直连与中继业务帧均为 AES-256-GCM 密文） |
| Does your app provide a way for users to request that their data is deleted?（是否提供删除方式） | **不需要账号删除入口**（App 无账号创建功能）。若问卷询问非账号数据删除机制，可填 **Yes** 并指向 `https://fuyu.tix.xin/privacy#deletion`（App 内支持取消配对并即时作废推送凭据，卸载/清除存储即删全部本地数据） | `src/mobile/src/core/pairStore.ts`（`device.unpair`）；`packages/mobile-relay/src/pushGateway.mjs`（`/v1/push/revoke`） |

### 2. 数据类型明细（启用官方推送网关 / 官方中继口径）

| Google Play 数据类别 | 收集（Collected） | 分享（Shared） | 临时处理（Processed ephemerally） | 是否必选（Required / Optional） | 用途（Purpose） | 代码依据 |
|---|---|---|---|---|---|---|
| **Device or other IDs**（FCM 推送令牌、随机设备 ID） | **是** | **否** | **是**（原始令牌仅单次请求驻留内存；按令牌 SHA-256 哈希的每日限流桶仅存内存最多 48 小时；磁盘作废文件仅存 12 字节随机凭据编号与到期时间，不含令牌或 IP） | **可选（Users can choose）**（2026-12-17 起新装的 App、以及从没存过提醒设置的老用户，提醒默认开（用户定，原来默认关）；但 App 只有在你点了说明卡里的「打开提醒」或设置里的提醒开关之后才去取推送令牌并登记（iOS 和安卓 13 起此时才弹系统框；安卓 12 及以下系统本来就允许通知、没有系统弹窗，所以只靠这一点），而且令牌只有在配对的电脑配置了官方托管推送网关时才会发出，拒绝通知、在设置里关掉提醒、或仅使用局域网直连 / 自托管中继时不向官方发送；现在官方托管推送网关还没有启用） | **App functionality**（应用功能）、**Fraud prevention, security, and compliance**（按 IP/设备限流防滥用） | `packages/mobile-relay/src/pushGateway.mjs`、`revokedStore.mjs`、`rateLimit.mjs`、`src/mobile/app/notifications.tsx` |
| **Messages / Photos & videos / Files & docs / Audio** | **否** | **否** | — | — | — | 全部在用户手机与自己电脑之间端到端加密直传或盲转发，官方不可读也不保存；在线语音识别需用户明确同意后由系统语音服务处理（`VoiceConsentModal.tsx`） |
| **App activity / App info & performance / Personal info / Financial / Location / Contacts** | **否** | **否** | — | — | — | `src/mobile/package.json` 无统计、广告、崩溃上报或定位 SDK |

> **Android 前台服务说明（Play Console 审核表单补充）**：`src/mobile/modules/fuyu-push/android/src/main/AndroidManifest.xml` 声明了 `FOREGROUND_SERVICE` 与 `FOREGROUND_SERVICE_CONNECTED_DEVICE`（`FuyuKeepAliveService`）。在 Google Play 提交时，前台服务权限申报中如实填写用途：**「保持连接」模式（2026-12-17 起新装默认开，用户定，原来默认关；只在安卓上有，配对至少一台电脑且 App 在前台时才启动，会在通知栏常驻一条通知，设置里可随时关；已经存过设置的老用户不变；从没存过提醒设置的老用户也算新装，同样是开）供无谷歌推送服务或需要实时审批提醒的用户维持与自己配对电脑的端到端加密连接**，并附操作录屏。提交时前台服务申报、数据安全表和商店说明按新默认如实填写，不再写「默认关闭」。

---

## 四、加密出口合规（Export Compliance）事实与选项

> **重要提醒**：加密出口合规申报（美国 EAR 条例与法国加密进口申报等）属于法律合规声明，**只能由维护者本人判断并在 App Store Connect 确认勾选**，以下仅客观列出代码事实与两种常见选项，不构成法律意见。

### 1. 代码中的加密事实（逐项核实）

| 加密用途 | 算法与标准 | 实现位置 | 说明 |
|---|---|---|---|
| 手机 ↔ 电脑会话握手与业务通道 | ECDH（NIST P-256）+ HKDF-SHA256 + AES-256-GCM | `packages/mobile-client/src/crypto.mjs`、`handshake.mjs`、`channel.mjs` | 标准公开算法，通过 `react-native-quick-crypto` / WebCrypto 实现，**无任何自研或私有加密算法** |
| 锁屏推送密文信封 | ECDH（P-256）+ HKDF-SHA256 + AES-256-GCM（手机端 iOS 用 Apple `CryptoKit`，Android 用 JDK `javax.crypto`） | `packages/mobile-client/src/push.mjs`、`src/mobile/targets/notify/PushCipher.swift`、`src/mobile/modules/fuyu-push/` | 仅用于保护用户自己电脑发往自己手机的通知正文 |
| 推送唤醒请求签名 | HKDF-SHA256 + HMAC-SHA256 | `packages/mobile-client/src/pushWake.mjs`、`packages/mobile-relay/src/pushGrant.mjs` | 请求身份认证与完整性校验 |
| 本地存储加密 | iOS Keychain / Android Keystore（经 `expo-secure-store`） | `src/mobile/src/core/storage.ts`、`keychain.ts` | 调用操作系统内置安全存储 |
| 传输层加密 | 标准 TLS（HTTPS / WSS） | 系统网络栈 | 访问官网链接、中继 `wss://`、推送网关 `https://` |
| 源代码公开状态 | **完全公开开源（AGPL-3.0）** | `https://github.com/TixXin/fuyu` | 全部加密源码公开可查 |
| 当前 `Info.plist` 配置 | `src/mobile/app.config.ts` 目前**未设置** `ITSAppUsesNonExemptEncryption` | `src/mobile/app.config.ts:45-51` | 每次上传 TestFlight / App Store 构建时，App Store Connect 会弹出加密合规问答 |

### 2. App Store Connect 中的两种申报选项（待用户本人判断）

App Store Connect 提问顺序通常为：

1. **Does your app use encryption?** → 本应用确实使用加密（TLS 及应用层 AES-256-GCM / ECDH P-256），客观事实为 **Yes**。
2. **Does your app qualify for any of the exemptions provided in Category 5, Part 2 of the U.S. Export Administration Regulations?** → 以下为两种可选路径的对比：

| 选项 | 对应 `ITSAppUsesNonExemptEncryption` | 适用前提与依据 | 维护者需额外做的事 |
|---|---|---|---|
| **选项 A：符合豁免（Exempt）** | `false`（确认后可写入 `app.config.ts` 的 `ios.infoPlist` 免每次重问） | 依据美国 EAR 对「仅使用标准公开加密算法且源代码公开可用的开源加密软件」（15 CFR § 742.15(b) / § 740.13(e) 公开可得开源豁免）或仅限于操作系统内置加密 / 认证豁免的适用条件。 | 1. 核实是否需要向美国商务部工业与安全局（BIS）与 NSA ENC Encryption Request Coordinator 发送一次性「公开开源加密代码通知邮件」（含 GitHub 仓库地址）。<br>2. 确认法国区（France App Store）是否需另行申报或首版先排除法国区。 |
| **选项 B：按非豁免大众市场加密（Non-Exempt）申报** | `true`（或保持不写、在 App Store Connect 逐次按文档上传） | 若维护者认为应用层端到端加密（超出单纯 HTTPS 调用）不宜直接按苹果界面里的简化豁免勾选，而是按 ECCN 5D992.c 大众市场加密软件走常规自归类路径。 | 1. 准备加密合规文件并在 BIS SNAP-R 提交年度自归类报告（Self-Classification Report）或申请 CCATS。<br>2. 若上架法国区，按苹果提示提交法国 ANSSI 加密声明文件（或先不在法国区上架）。 |

### 3. 中国大陆区额外合规提醒（同样需用户本人判断）

- 如 [mobile-app-accounts-and-costs.md](../../research/platform/mobile-app-accounts-and-costs.md) 已记录：中国大陆区 App Store Connect 新增了「ICP 备案号」与「端到端加密即时通讯 / AI 生成内容」合规声明核验。
- 按用户 2026-12-10 已定路线，在 App 备案完成前**先上架中国大陆以外地区**；未来准备上架中国大陆区时，由维护者本人结合备案进展判断是否需要申报「端到端加密即时通讯」及如何填报。
