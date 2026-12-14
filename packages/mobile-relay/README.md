# `@fuyu/mobile-relay` — 浮屿手机远控无状态 E2EE 盲中继 / Stateless E2EE Blind Relay

用于浮屿（Fuyu）手机端与桌面端（`@fuyu/mobile-bridge`）跨网段通信的**零依赖、纯内存、无状态密文盲中继**，提供开源 Docker Compose 一键自托管部署包（永久免费），并按需提供官方托管节点的会员鉴权、分层限流，以及可单独开关的 APNs / FCM 推送网关（自托管模式默认全部关闭）。

A zero-dependency, pure in-memory, stateless WebSocket blind relay for Fuyu mobile remote control. Free forever to self-host with one Docker Compose command, with optional hosted membership auth, tiered rate limits, and a separately switchable APNs / FCM push gateway (all off by default when self-hosting).

## 设计原则 / Design Guarantees

1. **零明文接触（Zero-Knowledge Blind Forwarding）**：
   - 中继只转发不透明的二进制帧或严格白名单校验的 `cipher` JSON 信封（`iv`/`tag`/`data`/`aad`/`seq`/`alg`），拒绝任意非密文业务消息类型或未知字段。
   - 严禁把 `roomId`、`accessCode`、`authToken` 放入 WebSocket URL 查询串（带此类查询参数的升级请求会被直接 `400` 拒绝），防止反代访问日志泄露凭据或房间号。
2. **零落盘、纯内存（Stateless & Read-Only Container）**：
   - 房间映射仅存内存，最后一个端点断线或心跳超时后立即清空房间与限流桶。
   - Docker 容器默认开启 `read_only: true`、`cap_drop: [ALL]` 与 `no-new-privileges:true`，不写任何磁盘文件。
   - `/healthz` 仅输出聚合统计（`rooms`、`connections`、`uptimeSec`），运行日志不打印任何房间号、设备号、令牌或载荷。
3. **零外部运行时依赖（Zero Runtime Dependencies）**：
   - 仅使用 Node.js 20+ 内置模块（`node:http`、`node:crypto`、`node:events`）实现 RFC 6455 WebSocket 与 HTTP 服务，镜像构建无需 `npm install`。

## 自托管一键部署 / One-Command Self-Hosting (Docker Compose)

### 方式一：内置 Caddy 自动申请 HTTPS / WSS 证书（推荐独立 VPS）

```bash
cd packages/mobile-relay
cp .env.example .env
# 编辑 .env，设置 FUYU_RELAY_DOMAIN=relay.your-domain.com
# 如需私人独享，可设置 FUYU_RELAY_ACCESS_CODE=<随机高熵口令>
docker compose --profile tls up -d --build
```

部署完成后：
- WebSocket 盲中继地址：`wss://relay.your-domain.com/ws`
- 健康检查：`https://relay.your-domain.com/healthz`
- 如需同时托管手机 App 的网页版，先在仓库根目录导出（要先装手机端依赖），再让 Caddy 指向导出目录，即可经 `https://relay.your-domain.com/remote/` 访问：

  ```bash
  pnpm --dir src/mobile install
  pnpm --dir src/mobile export:web
  cd packages/mobile-relay
  FUYU_WEB_DIST=../../src/mobile/dist/web docker compose --profile tls up -d --build
  ```

  也可以把 `src/mobile/dist/web/` 里的文件复制进 `./web-dist/`，不设 `FUYU_WEB_DIST`。网页版只能走这台中继的 `wss://`：浏览器不让 HTTPS 页面连局域网和 Tailscale 的 `ws://` 地址，App 会直接跳过它们。网页版第一次打开时，在首页点「粘贴配对码」，贴上电脑浮屿「手机远控」里复制的配对码即可配对。

### 方式二：挂在已有反代后（Nginx / Cloudflare Tunnel / Traefik）

```bash
cd packages/mobile-relay
cp .env.example .env
docker compose up -d --build
```

默认仅监听 `127.0.0.1:8787`，将已有反代的 `/ws`、`/healthz`（及开启推送时的 `/v1/wake`、`/v1/push/grant`、`/v1/push/revoke`，建议限制请求体 `16KB`）反代至 `http://127.0.0.1:8787` 即可。

### 方式三：裸机 Node.js 启动

```bash
node packages/mobile-relay/src/cli.mjs
```

## 环境变量说明 / Environment Variables

完整列表见 [`.env.example`](.env.example)。自托管模式**零配置即可启动**；以下钩子默认全部关闭：

| 环境变量 | 默认值 | 说明 |
|---|---|---|
| `FUYU_RELAY_PORT` | `8787` | 监听端口 |
| `FUYU_RELAY_HOST` | `0.0.0.0` | 监听地址 |
| `FUYU_RELAY_TRUST_PROXY` | `false`（Compose 为 `true`） | 是否信任反代写入的 `X-Forwarded-For` 做按 IP 限流 |
| `FUYU_RELAY_ACCESS_CODE` | 空（关闭） | 自托管私有接入码（`timingSafeEqual` 恒定时间比对） |
| `FUYU_RELAY_AUTH_WEBHOOK` | 空（关闭） | 官方/托管节点的会员令牌鉴权 Webhook（`POST`，请求体 `{ role, scope, token }`，响应 `{ allowed, tier?, limits? }`；失败默认 fail-closed） |
| `FUYU_RELAY_AUTH_SECRET` | 空 | 调用鉴权 Webhook 时携带的 `Authorization: Bearer` 密钥 |
| `FUYU_PUSH_ENABLED` | `false` | 打开推送网关（`/v1/push/grant`、`/v1/wake`、`/v1/push/revoke`），关着时这三个入口回 `404`。见下文「推送网关」 |
| `FUYU_RELAY_PUSH_WEBHOOK` | 空（关闭） | 可选：把验过的唤醒转给你自己的发送服务，代替内置的 APNs / FCM |
| `FUYU_RELAY_PUSH_SECRET` | 空 | 调用上面那个 Webhook 时带的 `Authorization: Bearer` 密钥 |
| `FUYU_RELAY_MAX_FRAME_BYTES` | `262144`（256 KiB） | 单帧/分片重组上限，超出回 `1009` 断开 |
| `FUYU_RELAY_MAX_ROOMS` / `FUYU_RELAY_MAX_PEERS_PER_ROOM` | `1000` / `8` | 房间总数与单房间端点数上限（每房间最多 1 个活跃 `desktop`） |
| `FUYU_RELAY_MAX_FRAMES_PER_WINDOW` / `FUYU_RELAY_MAX_BYTES_PER_WINDOW` | `600` / `4 MiB` | 滑动窗口内单端帧数与流量上限（可被鉴权 Webhook 按会员档位覆盖） |

## 线协议摘要 / Wire Protocol Summary

### 1. 房间加入握手（WebSocket `GET /ws`）

升级成功后，客户端须在 `FUYU_RELAY_HELLO_TIMEOUT_MS`（默认 10 秒）内发送首帧 JSON：

```json
{
  "type": "join",
  "roomId": "<8-128 url-safe chars>",
  "deviceId": "<8-128 url-safe chars>",
  "role": "desktop | mobile",
  "accessCode": "<optional>",
  "authToken": "<optional>"
}
```

服务端校验通过后返回 `joined`（含当前同房其他成员 `peers` 与生效限额 `limits`），并向同房其余成员广播 `peer-joined`；断线时广播 `peer-left`。

### 2. 密文转发

- **JSON 密文信封**：客户端发送 `{ "type": "cipher", "to"?: "<deviceId>", "iv": "<b64>", "tag"?: "<b64>", "data": "<b64>", "aad"?: "<b64>", "seq"?: 1, "alg"?: "aes-256-gcm" }`，中继仅附加 `from: "<senderDeviceId>"` 后定向发给 `to` 或广播给同房其他成员。
- **二进制密文帧**：WebSocket 二进制帧（`opcode 0x2`）原样盲广播给同房其他成员。
- **应用层保活**：支持 `{ "type": "ping" }` ↔ `{ "type": "pong" }` 及 RFC 6455 控制帧心跳。

### 3. 推送网关（`/v1/push/*`、`/v1/wake`）

协议和威胁模型见 [mobile-push.md](../../docs/architecture/plugins/mobile-push.md)「服务端：登记、唤醒与网关」。要点：电脑拿手机的推送令牌换一张网关封好的「唤醒凭据」，之后每次唤醒都用只有这台电脑算得出的密钥签名；网关验过签名、时间戳、随机数和限流才发，通知只带固定文案和密文信封。

## 推送网关 / Push Gateway (APNs / FCM)

App 被系统杀掉时，电脑上来了审批，靠它让手机锁屏上有提醒。默认关闭，和中继其他部分互不影响；零运行时依赖（APNs 用 `node:http2` 加 `.p8` 签的 ES256 JWT，FCM 用 HTTP v1 加服务账号换的 OAuth 令牌）。

When the app has been killed and an approval comes up on the computer, this is what puts a reminder on the phone's lock screen. It is off by default and independent of the rest of the relay, with no runtime dependencies (APNs over `node:http2` with an ES256 JWT signed by the `.p8` key, FCM over HTTP v1 with an OAuth token from a service account).

### 自托管怎么配

1. 生成凭据加密口令（至少 32 个字符），只放在服务器上：`openssl rand -base64 48`。换掉它会让所有手机的登记作废，手机下次连上电脑会自动重新登记。
2. iOS：在苹果开发者网站建一把推送密钥（`.p8`），记下 Key ID 和 Team ID。把 `.p8` 放到服务器上只有中继进程能读的位置，用 `FUYU_APNS_KEY_PATH` 指过去（或把内容放进 `FUYU_APNS_KEY`）。`FUYU_APNS_TOPIC` 填 App 的 Bundle ID。沙盒和正式环境由手机登记时自己说明，网关分别发到苹果的两个地址，不用另配。
3. 安卓（可选）：在 Firebase 控制台给项目建一个服务账号密钥（JSON），用 `FUYU_FCM_SERVICE_ACCOUNT_PATH` 指过去（或把内容放进 `FUYU_FCM_SERVICE_ACCOUNT`）；项目 id 默认取 JSON 里的 `project_id`，也可以用 `FUYU_FCM_PROJECT_ID` 指定。
4. 在环境变量文件里设 `FUYU_PUSH_ENABLED=true` 和上面几项，重启容器。用 Docker 时把密钥文件以只读卷挂进容器，路径写容器里的路径。
5. 电脑上打开浮屿「手机远控」设置，「推送网关」填这台中继的 `https://` 地址（和中继同一台机器时，中继的接入码会一起带上）。手机下次连上电脑就会登记推送。

密钥和密钥路径只从环境变量读，网关不打印、不写盘、不回显；`/healthz` 只说开没开、开了哪几个通道。仓库里没有任何默认密钥或样例密钥。

### How to self-host it

1. Make a grant secret of at least 32 characters and keep it only on the server: `openssl rand -base64 48`. Changing it voids every phone's registration; phones register again the next time they connect to the computer.
2. iOS: create an APNs auth key (`.p8`) on the Apple Developer site and note its Key ID and Team ID. Put the `.p8` where only the relay process can read it and point `FUYU_APNS_KEY_PATH` at it (or put its contents in `FUYU_APNS_KEY`). Set `FUYU_APNS_TOPIC` to the app's bundle id. Each phone says whether its token is sandbox or production when it registers, and the gateway picks Apple's matching host.
3. Android (optional): create a service account key (JSON) for the Firebase project and point `FUYU_FCM_SERVICE_ACCOUNT_PATH` at it (or put its contents in `FUYU_FCM_SERVICE_ACCOUNT`). The project id comes from `project_id` in the JSON unless `FUYU_FCM_PROJECT_ID` is set.
4. Set `FUYU_PUSH_ENABLED=true` and the values above in the environment file and restart. With Docker, mount the key files read-only and use the paths inside the container.
5. On the computer, open Fuyu's Phone remote settings and enter this relay's `https://` address under Push gateway (when it is the same host as the relay, the relay access code goes along). Phones register for pushes the next time they connect.

Keys and key paths are read only from environment variables; the gateway never prints, stores or echoes them, and `/healthz` only says whether push is on and which senders are set up. The repository ships no default or sample keys.

| 环境变量 / Variable | 说明 / Meaning |
|---|---|
| `FUYU_PUSH_ENABLED` | `true` 打开网关 / turns the gateway on |
| `FUYU_PUSH_GRANT_SECRET` | 凭据加密口令，≥ 32 字符，打开网关时必填 / grant sealing secret, required, 32+ characters |
| `FUYU_PUSH_GRANT_TTL_DAYS` | 凭据有效天数，默认 30 / days a grant stays valid, default 30 |
| `FUYU_APNS_KEY_PATH` 或 / or `FUYU_APNS_KEY` | `.p8` 文件路径或内容 / path to or contents of the `.p8` |
| `FUYU_APNS_KEY_ID`、`FUYU_APNS_TEAM_ID`、`FUYU_APNS_TOPIC` | Key ID、Team ID、Bundle ID |
| `FUYU_FCM_SERVICE_ACCOUNT_PATH` 或 / or `FUYU_FCM_SERVICE_ACCOUNT` | 服务账号 JSON 路径或内容 / service account JSON path or contents |
| `FUYU_FCM_PROJECT_ID` | 可选，覆盖 JSON 里的项目 id / optional project id override |
| `FUYU_PUSH_MAX_PER_DEVICE`、`FUYU_PUSH_MAX_PER_ROOM` | 每个窗口内每台手机、每台电脑最多发几条，默认 30、120 / pushes per window per phone and per computer, default 30 and 120 |
| `FUYU_PUSH_MAX_GRANTS_PER_WINDOW`、`FUYU_RELAY_MAX_WAKE_PER_WINDOW` | 每个 IP 每个窗口最多登记、唤醒几次，默认 30、30 / grants and wakes per IP per window, default 30 and 30 |

## 官方托管 / Official hosting

官方托管中继的运行方式、默认限额、监控、部署和压测数字见 [OFFICIAL.md](OFFICIAL.md)。自托管不受影响。

How the official hosted relay is run (limits, monitoring, deployment, load-test numbers) is in [OFFICIAL.md](OFFICIAL.md). Self-hosting is unaffected.

## 测试 / Running Tests

```bash
pnpm heavy -- node --test packages/mobile-relay/test/*.test.mjs
```
