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
| `kind` | string | 是 | `approval`（等你批准）、`attention`（等你回话）、`done`（这一轮结束）。手机遇到不认识的值照常显示 |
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
3. `id` 在最近 64 个见过的编号里：重放。安卓直接丢掉；iOS 的通知扩展没法取消一条推送，显示固定文案。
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
| iOS | 通知扩展 `com.tixxin.fuyu.mobile.notify`（CryptoKit） | 和主 App 共享的钥匙串访问组里读身份私钥和已配对列表，现场派生 |
| 安卓 | `modules/fuyu-push` 的 FCM 服务（`javax.crypto`） | App 启动和配对列表变化时算好每台电脑的 `K`，交给原生模块用 AndroidKeyStore 加密存下 |

## 电脑端怎么发

```js
import { derivePushKey, sealPush } from "@fuyu/mobile-client";

const key = await derivePushKey(identity.keys.privateKey, device.publicKey);
const envelope = await sealPush({ key, desktopId: identity.id, deviceId: device.id, payload: { id, ts: Date.now(), kind: "approval", title, body, open } });
```

手机怎样把推送令牌登记给电脑、电脑怎样经网关发出去，由 E113.19.3 定，定好后补在本文。令牌只交给自己配对的电脑和推送网关；推送密钥（`.p8`、FCM 服务账号）只从服务器环境变量读。
