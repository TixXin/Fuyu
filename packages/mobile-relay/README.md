# `@fuyu/mobile-relay` — 浮屿手机远控无状态 E2EE 盲中继 / Stateless E2EE Blind Relay

用于浮屿（Fuyu）手机端与桌面端（`@fuyu/mobile-bridge`）跨网段通信的**零依赖、纯内存、无状态密文盲中继**，提供开源 Docker Compose 一键自托管部署包（永久免费），并按需预留官方托管节点的会员鉴权、分层限流与 APNs/FCM 密文唤醒钩子（自托管模式默认全部关闭）。

A zero-dependency, pure in-memory, stateless WebSocket blind relay for Fuyu mobile remote control. Free forever to self-host with one Docker Compose command, with optional webhook hooks reserved for hosted membership auth, tiered rate limits, and opaque APNs/FCM wake pushes (all disabled by default in self-hosting).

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

默认仅监听 `127.0.0.1:8787`，将已有反代的 `/ws`、`/healthz`（及可选 `/v1/wake`）反代至 `http://127.0.0.1:8787` 即可。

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
| `FUYU_RELAY_PUSH_WEBHOOK` | 空（关闭） | APNs/FCM 密文唤醒通道 Webhook；未配置时 `POST /v1/wake` 返回 `404` |
| `FUYU_RELAY_PUSH_SECRET` | 空 | 调用唤醒 Webhook 时携带的 `Authorization: Bearer` 密钥 |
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

### 3. 可选密文唤醒通道（`POST /v1/wake`）

仅在配置 `FUYU_RELAY_PUSH_WEBHOOK` 时启用。请求头携带 `X-Fuyu-Access-Code` / `Authorization: Bearer <token>`（若启用鉴权），请求体仅接受不透明字段：

```json
{
  "wakeToken": "<opaque push token>",
  "platform": "apns | fcm | webpush",
  "ciphertext": "<opaque base64 ciphertext, 16-4096 chars>",
  "ttlSeconds": 300
}
```

中继不解析通知标题或正文，原样转发至推送网关并返回 `202 Accepted`。

## 测试 / Running Tests

```bash
pnpm heavy -- node --test packages/mobile-relay/test/*.test.mjs
```
