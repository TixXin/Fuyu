# 手机远控：推送的密文格式（E113.19）

手机 App 在后台或被杀掉时，靠系统推送（APNs / FCM）叫醒。服务器和苹果、谷歌只看得到固定文案，具体内容用配对时就有的两把身份密钥加密，由手机解开后再显示。电脑端（E113.19.3）和手机端（E113.19.1、E113.19.7）都按本文做；代码在 `packages/mobile-client/src/push.mjs`，测试向量在 `packages/mobile-client/test/push-vector.json`。

## 密钥

```text
K = HKDF-SHA256(
  ikm  = ECDH(P-256, 自己的身份私钥, 对方的身份公钥) 的 X 坐标（32 字节）,
  salt = 空,
  info = "fuyu-mobile/v1 push",
  长度 = 32 字节
)
```

两端各用自己的身份私钥和配对时记下的对方公钥，算出同一把 `K`。不用另外交换，取消配对后电脑删掉设备记录就不会再发。

- 电脑：`derivePushKey(identity.keys.privateKey, device.publicKey)`
- 手机：`derivePushKey(identity.keys.privateKey, desktop.publicKey)`

## 信封

```json
{ "v": 1, "d": "<电脑 id>", "n": "<nonce>", "c": "<密文>" }
```

| 字段 | 说明 |
|---|---|
| `v` | 版本号，现在是 `1`。格式不兼容地改时加一；手机遇到不认识的版本只显示固定文案 |
| `d` | 电脑 id（配对码里的 `id`）。手机用它找到对应电脑的公钥 |
| `n` | 12 字节随机数，base64url 不带 `=`。每条推送重新生成，不许用计数器或复用 |
| `c` | AES-256-GCM 的输出（密文后接 16 字节认证标签），base64url |

附加认证数据（AAD）是 UTF-8 的 `fuyu-push/1|<电脑 id>|<手机 id>`，手机 id 是配对时的 `deviceId`。发错手机或改了 `d` 都解不开。

## 明文

UTF-8 的 JSON，整段不超过 2400 字节（APNs 和 FCM 的整个消息上限都是 4 KB）。

| 字段 | 类型 | 必填 | 说明 |
|---|---|---|---|
| `id` | string，8–64 个 `A-Za-z0-9_-` | 是 | 这条通知的编号，手机用它去重。同一件事重发要用同一个 `id` |
| `ts` | number（毫秒） | 是 | 加密时的时间 |
| `kind` | string | 是 | `approval`（等你批准）、`attention`（等你回话）、`done`（这一轮结束）、`error`（会话出错）、`closed`（见「已经处理掉的通知」）。手机遇到不认识的值照常显示 |
| `title` | string，1–80 个字 | 是 | 通知标题 |
| `body` | string，1–240 个字 | 是 | 通知正文 |
| `open` | object | 否 | 点开去哪：`screen` 是 `approval`、`session` 或 `home`，另带 `provider`、`sessionId`、`approvalId` 里用得上的几个 |
| `badge` | number | 否 | App 图标角标 |
| `closes` | string | 否 | 只在 `kind` 为 `closed` 时带：要收回的那条通知的 `id`，见「已经处理掉的通知」 |

不认识的字段忽略。要不要发某一类通知由电脑按手机的设置决定，服务器看不到类型，没法替它过滤。

## 推送消息长什么样

固定文案不带任何具体内容。iOS 用本地化键，手机按系统语言显示 `浮屿` / `电脑上有事等你处理`。

APNs（`apns-topic: com.tixxin.fuyu.mobile`、`apns-push-type: alert`、`apns-priority: 10`、`apns-expiration` 审批设为一小时后；同一件事的更新可带随机的 `apns-collapse-id`，里面不能有会话名或路径）：

```json
{
  "aps": {
    "alert": { "title-loc-key": "fuyu.push.title", "loc-key": "fuyu.push.body" },
    "mutable-content": 1,
    "sound": "default"
  },
  "fuyu": { "v": 1, "d": "…", "n": "…", "c": "…" }
}
```

FCM v1 只发数据消息，不带 `notification` 块（带了系统会自己弹，App 拿不到）。`data` 的值只能是字符串，所以信封先 `JSON.stringify`：

```json
{ "message": { "token": "…", "android": { "priority": "HIGH", "ttl": "3600s" }, "data": { "fuyu": "{\"v\":1,\"d\":\"…\",\"n\":\"…\",\"c\":\"…\"}" } } }
```

## 手机收到以后

按顺序：

1. `v` 不是 1、`d` 不是已配对的电脑、解密或认证失败、明文缺必填字段：**显示固定文案**。
2. `ts` 比现在早 24 小时以上，或晚 10 分钟以上：过期，显示固定文案。
3. `id` 在 24 小时内见过的编号里：重放（每个编号连同收到的时间一起记，过了 24 小时就清掉，最多记 512 个；旧版只记编号的列表读进来按刚收到算）。安卓直接丢掉；iOS 的通知扩展没法取消一条推送，显示固定文案。
4. 否则记下 `id`，换成明文里的标题和正文。

防重放靠第 2、3 步加 AAD 里的两个 id：旧推送再发一遍会过期或撞编号，发给别的手机解不开。

点开通知时，App 拿到的是 `{ "desktopId": "<d>", ...open }`：iOS 扩展放进 `userInfo.body`（`expo-notifications` 的 `content.data`），安卓打开 `fuyu:///push?desktopId=…&screen=…`。跳到哪一屏由 E113.19.7 决定。

## 已经处理掉的通知

审批在电脑上（或另一台手机上）处理掉以后，锁屏上那条不能还写着等你批准：

- 电脑给每件事生成一个随机的 `apns-collapse-id`，和它的 `id` 一起记着。事情结束时用同一个 `apns-collapse-id` 再发一条：`kind` 是 `closed`，用新的 `id`，`closes` 写原来的 `id`，标题和正文写结果（例如「已在电脑上处理」），不带 `sound`，`apns-priority` 用 5。
- iOS：系统按 `apns-collapse-id` 把锁屏上的旧通知换成新的，扩展照常解密，不用认识 `closed`。没法从服务器删掉一条通知，只能换；App 打开后自己清掉已结束的。
- 安卓：收到 `closed` 时按 `closes` 取消那条通知，不弹新的。
- 没发出过原来那条的，不发 `closed`。

服务器因此能看出「这一条是前一条的更新、不用响铃」，看不出是什么事。它还能看到电脑 id（`d`）、推送令牌、时间和大小，这些写进隐私政策。

## 谁解密

| 平台 | 解密的地方 | 密钥从哪来 |
|---|---|---|
| iOS | 通知扩展 `com.tixxin.fuyu.mobile.notify`（CryptoKit） | App 启动和配对列表变化时算好每台电脑的 `K`，写进和主 App 共享的钥匙串访问组（service `fuyu.push`、account `keys`，格式和安卓一样是 `{deviceId, desktops:[{id,key}], hideBody}`）。扩展读不到身份私钥、设备记录和已配对列表（2026-12-21 起，E113.19.72） |
| 安卓 | `modules/fuyu-push` 的 FCM 服务（`javax.crypto`） | App 启动和配对列表变化时算好每台电脑的 `K`，交给原生模块用 AndroidKeyStore 加密存下 |

## 手机端的原生底座

这些已经装进原生工程，后面的任务只写 JS：

| 内容 | 位置 |
|---|---|
| iOS 通知扩展 | `src/mobile/targets/notify/`，由 `@bacons/apple-targets` 在 `expo prebuild` 时生成 target |
| 共享钥匙串组 | `$(AppIdentifierPrefix)com.tixxin.fuyu.mobile.shared`，只放每台电脑的推送密钥、「通知不显示正文」开关和见过的推送编号。身份私钥、设备 id 和已配对列表放主 App 自己的组；旧版本放在共享组的，第一次读取时挪回来，挪不成就留在原处、下次再试。更新后第一次打开 App 之前，扩展还没有新的密钥，推送和实时活动只显示通用文案 |
| 安卓 FCM 入口 | `src/mobile/modules/fuyu-push` 的 `FuyuMessagingService`，`data.fuyu` 之外的消息照旧交给 `expo-notifications` |
| 安卓通知渠道 | `fuyu.approval`（高）、`fuyu.activity`（默认）、`fuyu.link`（低，常驻连接用） |
| 安卓常驻连接 | 前台服务（`connectedDevice` 类型）。JS 先用 `AppRegistry.registerHeadlessTask("FuyuKeepAlive", …)` 注册一个不结束的任务，再调 `fuyuPush.startKeepAlive()`；`dataSync` 类型在 Android 15 上每天只能跑 6 小时，所以不用 |
| 读钥匙串组名、写推送密钥（两个平台） | `src/mobile/src/core/pushNative.ts`、`pushKeys.ts` |

本机测试：iOS 通知扩展的解密和 JS 端用同一组向量核对（`node scripts/mobile/push-swift-check.mjs`，要 Mac）；安卓调试包里有一个只有 `adb` 能调的广播接收器 `expo.modules.fuyupush.TestPushReceiver`，参数 `fuyu`（信封）和 `keys`（`{"deviceId":…,"desktops":[{"id":…,"key":…}]}`）都是 base64，走和 FCM 一样的解密与弹通知路径。

`xcrun simctl push` 在模拟器上**不会调起通知扩展**，只能看到固定文案，别拿它判断解密好坏。要在模拟器上验扩展本身，把 `targets/notify/` 的三个 `.swift` 和一个调 `didReceive` 的 `main.swift` 编成模拟器命令行程序，用 `-sectcreate __TEXT` 带上 `__info_plist`（`FuyuKeychainGroup`）和 `__entitlements`（共享钥匙串组），`xcrun simctl spawn` 运行，它读到的就是 App 写进共享组的推送密钥。锁屏上看到解密内容要走真的 APNs。另外 App 在前台时通知交给 JS 处理，没设 `setNotificationHandler` 就不显示。

iOS 的「通知不显示正文」（`PushPrefs.hideBody`，默认关）打开后，通知扩展照常解密、去重、记点击目标，但标题和正文保留网关给的通用文案，锁屏和横幅都一样。扩展分不出手机锁没锁，所以做不到只在锁屏上隐藏；安卓的锁屏本来就用公开版本（`VISIBILITY_PRIVATE`），不需要这个开关。连点开关时按顺序一次写一个，以最后一次为准；没存成就让开关回到共享组里真实的值。要隐藏却写不进去时，改为清掉共享组里的推送密钥（扩展只能显示通用文案，下次同步再写回），清也清不掉才报没存成。启动时没读出已配对列表的，先重读，读不到就不写，不会用空列表盖掉已有的密钥。

## 电脑端怎么发

```js
import { derivePushKey, sealPush } from "@fuyu/mobile-client";

const key = await derivePushKey(identity.keys.privateKey, device.publicKey);
const envelope = await sealPush({ key, desktopId: identity.id, deviceId: device.id, payload: { id, ts: Date.now(), kind: "approval", title, body, open } });
```

手机怎样把推送令牌登记给电脑、电脑怎样经网关发出去，见下文「服务端：登记、唤醒与网关」。令牌只交给自己配对的电脑和推送网关；推送密钥（`.p8`、FCM 服务账号）只从服务器环境变量读。

## 手机端怎么接（E113.19.7）

代码在 `src/mobile/src/push/`，页面是 `app/notifications.tsx`（设置）和 `app/push.tsx`（点通知落地），说明卡是 `src/ui/notifications/PermissionPrompt.tsx`。网页版没有原生模块，整套不启动、设置里也不显示入口。

- **打开**：提醒总开关和保持连接 2026-12-17 起新装默认开（用户定，原来默认关）。`fuyu.push.v1` 多了可选字段 `version`（现为 `2`）：没有它的老数据按老读法读（缺字段和显式关都是关），首次读到时补上 `version` 并写回一次，之后不再变；新装和「从没存过 `fuyu.push.v1`」的老用户（没碰过提醒开关、没关过说明卡、也没看到过待批审批）都按新默认读，安卓上配对后 App 在前台就会按保持连接默认开启常驻通知的前台服务。读存储抛错（读不出）时把总开关和保持连接都按关处理；存的值不是对象时当作没存过，按新默认读。新增可选字段 `asked`（总开关意愿是否已经过用户确认）：新装为 `false`，老数据读到时按 `true`，用户点说明卡「打开提醒」或设置里的开关时写成 `true`；只有 `enabled`、`asked` 和系统权限都满足才取令牌、登记、报在场，所以安卓 12 及以下（系统直接给通知权限、没有系统框）也要等用户点过才登记。系统通知权限仍只能由系统框问，默认开只是把开关的意愿存成开：没点过说明卡或权限没问过时不登记、设置页的总开关显示为关，说明卡照旧出现，点了才弹系统框；系统里拒绝了就显示关并给「去系统设置」。不在启动时弹系统框。配好第一台电脑、App 里第一次看到待批审批后，在首页、审批、待办页底部出一张说明卡；点「打开提醒」才请求系统权限，点「以后再说」后不再自动弹（设置页里随时能开）。系统权限被拒绝过的，设置页给「去系统设置打开」。
- **登记**（`registrar.ts`）：拿到系统令牌后对每台在线的电脑调 `push.register`，开发包（`__DEV__`）填 `environment: "sandbox"`。令牌变了、每次重新连上、某一类开关改了、距过期不到 7 天时重新登记；失败的按 30 秒、2 分钟、10 分钟重试，一台失败不影响别的。`NO_GATEWAY`、`UNKNOWN_METHOD`（老电脑）、`GATEWAY_REJECTED` 在设置里分别说明原因和怎么办。关掉提醒时对在线的电脑调 `push.unregister`；取消配对走现有的 `device.unpair`，电脑在那里作废这台手机的登记；关提醒时不在线的电脑记在 `pendingUnregister`，下次连上先退登记。
- **前后台**：App 回到前台报 `push.presence {foreground: true}`，进入 `background`（不是 `inactive`）时立即对每台在线电脑报 `false`，不等响应。电脑收到 `false` 或连接断开时，会补发审批到达那一刻因为 App 在前台而没发的提醒（电脑端 `pushNotifier.backfill`）。
- **收到**：App 在前台时 `setNotificationHandler` 不弹系统通知。点通知打开 `fuyu:///push?desktopId=…&screen=…&…`（iOS 经 `useLastNotificationResponse` 拿到 `userInfo.body`，安卓是原生写进去的链接），`/push` 只做导航：参数逐项校验（电脑 id、`screen` 只认 `approval` / `session` / `home`、审批号只认数字、会话和来源有字符集和长度限制），不认识的回首页；审批要等电脑连上（最多 8 秒）再问一次 `approvals.list`，还在就去审批页，不在了就去审批页并说「已经处理过了」，连不上就说连不上。链接**不会**批准、拒绝或发送任何东西。
- **清理**：App 回到前台、审批列表变化后，按各电脑最新的待批列表，把锁屏上已经处理掉的审批通知和「已处理」的替换通知清掉，角标设成真实待批数（没有就清零）。安卓列不出别家发的通知，只有所有电脑都在线且没有待批时才清空全部。
- **保持连接**（只在带原生服务的安卓上出现；2026-12-17 起新装默认开，用户定，原来默认关；老数据里已存的值不变，设置页里可随时关）：开关打开且至少配对了一台电脑时，在 App 前台启动 `FuyuKeepAliveService`（`connectedDevice` 前台服务），JS 里 `FuyuKeepAlive` 无头任务永不结束以保住定时器，连接照常重连；App 不在前台时有新审批就用本机通知提醒。关开关或取消配对最后一台电脑时停服务。
- **去重**：见上文「手机收到以后」第 3 步，按时间记 24 小时、最多 512 条。

## 服务端：登记、唤醒与网关（E113.19.3）

电脑端在手机桥（`plugins/v3/official/mobile-bridge/src/push*.ts`）和 `packages/mobile-client/src/pushWake.mjs`，网关在 `packages/mobile-relay/src/push*.mjs`、`apns.mjs`、`fcm.mjs`，自托管怎么配见 [中继 README](../../../packages/mobile-relay/README.md)「推送网关」。

### 手机要调的方法

都走现有的加密连接。`desktop.about` 返回的 `methods` 里有 `push.register` 就是支持；老电脑没有这些方法，调了会回 `UNKNOWN_METHOD`，手机就当电脑不支持推送。

| 方法 | 参数 | 返回 | 说明 |
|---|---|---|---|
| `push.register` | `{ platform: "apns" \| "fcm", token, environment?: "production" \| "sandbox", language?, kinds? }` | `{ registered: true, kinds, expiresAt }` 或 `{ registered: false, reason: "NO_GATEWAY" }` | 每次连上电脑都调一次（令牌和开关可能变了）。`environment` 默认 `production`，开发包填 `sandbox`。`language` 以 `zh` 开头算中文，其余算英文，决定通知明文用哪种语言。`kinds` 是 `approval`、`done`、`error` 的子集，不给算三样都要。网关不通时报 `GATEWAY_UNAVAILABLE`（下次连上再试），网关拒绝时报 `GATEWAY_REJECTED` |
| `push.unregister` | `{}` | `{ registered: false }` | 手机上关掉这台电脑的推送时调 |
| `push.status` | `{}` | `{ gateway, registered, kinds?, expiresAt? }` | `gateway: false` 表示电脑没配推送网关，手机可以提示「去电脑上填推送网关」 |
| `push.presence` | `{ foreground: boolean }` | `{ foreground }` | App 切到前台报 `true`；要切后台、断开连接之前报 `false` |

电脑只在「这台手机没有实时连接」或「连着但最后报的是 `foreground: false`」时发推送；连着却从没报过的老手机按「连着就不发」处理。取消配对时登记随设备记录一起删掉，电脑同时通知网关作废凭据。

通知的 `kind` 和开关的对应：`approval` 开关管 `approval`；`done` 开关管 `done`（这一轮做完）和 `attention`（停下等你回话）；`error` 开关管 `error`（会话出错）。`closed` 不受开关管，只发给收到过原来那条的手机，而且这台手机这时不在前台。同一条审批每台手机只发一次。

### 两把密钥，按用途分开

| 密钥 | 怎么来 | 谁有 | 用途 |
|---|---|---|---|
| 内容密钥 `K` | 见上文「密钥」，`info = "fuyu-mobile/v1 push"` | 电脑、手机 | 加密通知明文 |
| 唤醒密钥 `W` | `HKDF-SHA256(ikm = 同一个 ECDH 的 X 坐标, salt = 每次登记新取的 16 字节随机数, info = "fuyu-mobile/v1 push-wake", 32 字节)` | 电脑现场算、网关（封在凭据里） | 证明唤醒请求出自配对过的这台电脑 |

`W` 和 `K` 来自同一个 ECDH，但 `info` 不同、`W` 另加随机盐，拿到 `W` 推不出 `K`。电脑的设备记录里只存盐和凭据，`W` 每次用身份私钥（在系统钥匙串里）现场派生，所以单是设备记录文件泄露，凑不出能用的唤醒请求。

### 网关的三个入口

关着（没设 `FUYU_PUSH_ENABLED=true`）时都回 `404`。中继配了接入码或会员鉴权时，这三个入口一样要过（`X-Fuyu-Access-Code` 或 `Authorization: Bearer`）；电脑只在网关和中继是同一台主机时才带中继接入码。

1. `POST /v1/push/grant`，`{ platform, token, environment, language, wakeKey, room }`：`wakeKey` 是 `W`（base64url），`room` 是 `base64url(SHA-256("fuyu-push-room/1|" + 房间号) 的前 16 字节)`，网关看不到房间号本身。返回 `{ grant, expiresAt }`。凭据是 `g1.` 加 AES-256-GCM 密文，钥匙由 `FUYU_PUSH_GRANT_SECRET` 经 HKDF 派生，只有网关解得开；里面是令牌、平台、环境、语言、`W`、房间标签、随机凭据 id 和过期时间（默认 30 天）。电脑只存凭据，不存令牌。
2. `POST /v1/wake`，`{ grant, ts, nonce, kind: "alert" | "update", envelope, collapseId?, ttlSeconds, mac }`：`envelope` 就是上文的 `{ v, d, n, c }`，`mac = base64url(HMAC-SHA256(W, 下面这串的 UTF-8))`：

   ```text
   fuyu-push-wake/1\n<grant>\n<ts>\n<nonce>\n<kind>\n<v>\n<d>\n<n>\n<c>\n<collapseId 或空>\n<ttlSeconds>
   ```

   网关依次检查：每个 IP 的次数 → 鉴权 → 字段白名单（多一个字段就 `400`）→ 解凭据（解不开 `401 GRANT_INVALID`，过期 `401 GRANT_EXPIRED`，作废 `410 GRANT_REVOKED`）→ 校验码（`401 BAD_SIGNATURE`）→ `ts` 在 ±5 分钟内（`401 STALE`）→ 同一凭据的 `nonce` 没用过（`409 REPLAY`）→ 每台手机（按令牌的哈希）和每台电脑（按房间标签）的次数（`429`，带 `retryAfter`）→ 发给苹果或谷歌。成功 `202`；苹果或谷歌说令牌没了回 `410 TOKEN_GONE` 并作废这张凭据；上游临时失败 `503`（`retryable: true`）。`alert` 对应上文的普通推送，`update` 对应 `closed`：APNs 用 `apns-priority: 5`、不带 `sound`，FCM 用 `NORMAL` 优先级。
3. `POST /v1/push/revoke`，`{ grant, ts, nonce, mac }`，`mac` 算法同上，串是 `fuyu-push-revoke/1\n<grant>\n<ts>\n<nonce>`。作废名单在内存里，留到凭据本来过期为止。

电脑端收到 `410`，或 `401` 且原因是 `GRANT_*`、`BAD_SIGNATURE` 时删掉这台手机的登记，手机下次连上会重新登记。其他失败最多再试两次（2 秒、10 秒后；`429` 按 `retryAfter`，最多等 60 秒），超过 5 分钟的不再发；排队重试的最多 32 条，满了丢最早的。

### 怎么证明「发推送的是配对过的电脑」

网关不认识谁和谁配对过，它认的是凭据里的 `W`：唤醒请求要带对 `W` 算的校验码。`W` 只有两处能得到：电脑用身份私钥和手机公钥现场派生，或网关解开凭据。凭据只在电脑和网关之间传，电脑只存在设备记录里；`W` 还加了每次登记新取的盐。所以：

- 只知道中继地址的人，什么推送都发不出去（没有凭据，也算不出校验码）。
- 偷到凭据但没有电脑身份私钥的人，校验码算不对。
- 抓到一条完整的唤醒请求再发一遍，会撞随机数或超出 5 分钟。
- 校验码覆盖网关会用到的每个字段，改了信封、类型、合并 id 或有效期都对不上。

令牌或凭据泄露后怎么失效：

- 手机取消配对或关掉推送：电脑删掉登记并调 `/v1/push/revoke`，网关立刻不再接受这张凭据。
- 手机每次连上都重新登记，拿新凭据、新盐，旧凭据被电脑作废。
- 凭据最多活 `FUYU_PUSH_GRANT_TTL_DAYS` 天（默认 30）。
- 苹果或谷歌说令牌失效时网关当场作废凭据。
- 运营方怀疑凭据批量泄露时换 `FUYU_PUSH_GRANT_SECRET`，所有凭据一起失效，手机下次连上自动重新登记。
- 作废名单只在内存里，网关重启会丢；重启后靠凭据过期和手机重新登记兜底。

### 威胁模型

| 谁 | 能做到 | 做不到 |
|---|---|---|
| 攻破了网关服务器的人 | 看到内存里的推送令牌、凭据内容、`W`、推送密钥（`.p8`、服务账号），能给已登记的手机推固定文案的通知；能看到电脑 id（信封里的 `d`）、房间标签、时间和密文大小 | 解不开通知内容（`K` 不经过网关）；冒充电脑往手机上发能解开的通知；接触到中继里的会话内容 |
| 推送令牌泄露的人（从手机或某次传输里拿到原始令牌） | 自己申请一张凭据，给这台手机推固定文案的通知，受每台手机的次数限制；直接拿令牌找苹果或谷歌需要那边的推送密钥，没有就发不了 | 让通知显示具体内容（手机解不开就只显示固定文案）；冒充那台电脑 |
| 凭据或设备记录文件泄露的人 | 没有电脑身份私钥时什么也做不了 | 算出 `W`、发出能过校验的唤醒 |
| 恶意的已配对手机 | 用别人的令牌登记，让电脑把自己的通知发到那台手机上（那边解不开，只看到固定文案，受限流）；让自己收到电脑的通知；频繁重新登记 | 读到别的手机的通知内容（AAD 绑了手机 id）；让网关替它给任意令牌发推送而不经限流；拿到电脑的身份私钥 |
| 拿到中继地址的陌生人 | 打 `/v1/push/grant` 拿凭据（没有原始令牌就没用），撞每个 IP 的次数上限 | 给任何手机发推送；放大流量（一次请求最多一条推送，请求体最多 8 KB，失败的尝试不占别人的配额） |

### 对上文格式的审查

格式本身没有发现随机数重用或密钥没按用途派生的问题：每条推送新取 12 字节随机数，`K` 有独立的 `info`，AAD 绑了电脑 id 和手机 id。有一处防重放的缺口，已在手机端 E113.19.7 修掉：原来「见过」只记最近 64 个编号，一条推送被截下后，等它后面又来了 64 条再发一遍就会被当成新的。现在手机把编号连同收到的时间记满整个 24 小时窗口，按时间清理，上限 512 条（`packages/mobile-client/src/push.mjs`、iOS 扩展 `PushStore.swift`、安卓 `PushStore.kt` 三处一致）。网关这边本来就挡住了重复的唤醒请求（随机数 + 5 分钟），所以这条缺口只对攻破网关或苹果、谷歌链路的人有用。

## 官方托管的补充（E113.19.9）

官方网关和自托管是同一份代码，`FUYU_RELAY_MODE=official` 只换默认限额，细节、依据和压测数字见 [packages/mobile-relay/OFFICIAL.md](../../../packages/mobile-relay/OFFICIAL.md)。和威胁模型有关的三处变化：

- 作废名单可以落盘（`FUYU_PUSH_REVOKED_FILE`），只存凭据随机编号和过期时间，不含令牌、房间或内容，所以重启后「已取消配对 / 令牌失效」的凭据仍然无效。防重放的随机数表仍只在内存里，重启后 5 分钟内重放旧唤醒最多让手机多收一条固定文案提醒。
- `FUYU_PUSH_GRANT_SECRET` 可以带上一把或两把旧口令（`FUYU_PUSH_GRANT_SECRET_PREVIOUS`），新登记用新口令封，旧凭据继续能开，直到过期，轮换时手机不会同时掉登记。
- 官方模式多一道「每台手机每天」的推送上限（默认 300），防止拿到一张凭据的人刷屏。
