# Orca 手机端连 Mac 慢：链路、原因和解决办法

> 日期：2026-12-05。问题：用户在中国大陆，Orca 手机客户端连 Mac 上的 Orca 很慢，查原因、给解决办法。范围：拆了本机 Orca 1.4.288 的安装包（桌面主进程代码和手机端网页包），按 Orca 自己的区域测速算法在本机实测；联网看了 `stablyai/orca` 的文档、源码、issue 和 PR，Tailscale 文档，V2EX 等社区讨论。相关任务：无（Orca 是用户日常用的工具，不是浮屿的功能）。

## 结论

**慢的主要原因是走了美国中继，请求要过两次太平洋。** 手机和 Mac 不在一条直连路径上时，Orca 走中继 `*.relay.onorca.dev`。中继只有两个区域，`us-central1`（美国）和 `asia-east2`（香港），默认美国，由桌面端测速自动选，设置里不能挑。本机的流量经代理 TUN 从美国出口出去，测出来美国反而更快（约 265 ms，对香港约 370 ms），所以分到美国：手机 → 美国中继 → 再经美国出口回到 Mac。本机偏好文件里 `region` 是 `null`，说明上次测速没测出结果，由服务端自己分配。

**另外几个拖慢的地方：**
- 每次 Orca 升级后，手机第一次连上要经中继下载约 6.4 MB 的手机端网页包。
- 手机从后台切回前台要等 4–8 秒，探测超时设成了 4 秒×2 次，见 [#55468](https://github.com/stablyai/orca/issues/55468)，还没修。
- 断线重连时先试局域网再走中继的改动 [#57336](https://github.com/stablyai/orca/pull/57336) 12-05 才合入，还没进发布版。

**推荐做法，按效果排：**

| # | 场景 | 做法 | 代价 |
|---|---|---|---|
| 1 | 在家，同一个 Wi‑Fi | 手机上的代理或 VPN 软件放行局域网（打开「绕过局域网 / 私有地址」，或让 `192.168.0.0/16` 直连）。Orca 会改走局域网直连（Mac 的 6768 端口），延迟降到毫秒级 | 几乎没有 |
| 2 | 在外面 | 手机常开 Tailscale。Orca 配对时 Tailscale 地址排在局域网前面，手机每 15 秒试一次能否直连，能连上就切过去。用 `tailscale ping <手机>` 确认是点对点（`via <IP>`），不是 `via DERP` | 耗电；iOS 同时只能开一个 VPN，要翻墙的话得换支持 Tailscale 出站的代理软件（Stash 新版、mihomo 内核的客户端，未逐个核实） |
| 3 | 2 打洞失败、走了 DERP | 在国内或香港的服务器上搭 Tailscale Peer Relay 或自建 DERP（[KB 1118](https://tailscale.com/kb/1118/custom-derp-servers)），不再绕洛杉矶 | 要一台服务器，维护一个服务 |
| 4 | 只能走 Orca 中继时 | Mac 和手机的代理都让 `*.onorca.dev` 走香港节点，测速就会选香港；或者启动 Orca 前设环境变量 `ORCA_RELAY_REGION_OVERRIDE=asia-east2`，强制香港区域。这个变量是调试用开关，设置里没有 | 要重启 Orca；香港是不是更快要切过去对比 |
| 5 | 想彻底不用中继 | 把手机重新配对成 `local-only`，只走局域网和 Tailscale | 不在同一网络又没开 Tailscale 时连不上 |

**不要做的：**
- 不要在 Orca「网络 → HTTP 代理」里填一个慢的本地代理端口。本机实测，经代理的 HTTP 端口每条新连接要多花约 5.6 秒。
- 不用打开 `http1-compatibility`。它只用于公司代理让更新下载报 HTTP/2 错误的情况，和手机连接无关。

**以后关注：** [#57336](https://github.com/stablyai/orca/pull/57336) 进发布版，[#46935](https://github.com/stablyai/orca/pull/46935)（直连顺序改成局域网 → Tailscale → 中继）和 [#46239](https://github.com/stablyai/orca/pull/46239)（设置里填自建中继）合入，[#55468](https://github.com/stablyai/orca/issues/55468) 修复。[#10577](https://github.com/stablyai/orca/issues/10577) 下有多位中国用户反馈同样的问题，可以跟进。

## 详细

### 链路

- **直连**：Mac 上的 Orca 在 6768 端口监听 WebSocket。配对时给手机的地址最多 64 个，会排除代理 TUN 的 198.18 段（[#10404](https://github.com/stablyai/orca/issues/10404) 修过），Tailscale 地址（100.64/10）排在局域网地址前面。
- **中继**：WebSocket over TLS，不是 WebRTC 或 QUIC，握手超时 15 秒。Mac 先找 director `relay.onorca.dev` 要区域，再和区域中继保持一条长连接；手机连同一个中继。
- **选路**：手机端网页包里的路径顺序是 `lan`、`tailscale`、`relay`，当前路径默认 `relay`，另有一个待切换的路径。手机走中继时每 15 秒试一次直连，成功就切过去（[mobile-direct-return-probe.ts](https://github.com/stablyai/orca/blob/main/mobile/src/transport/relay/mobile-direct-return-probe.ts)，[#39165](https://github.com/stablyai/orca/pull/39165) 改成连回 Wi‑Fi 后很快切回）。竞速和超时的细节在原生 App 里，桌面包里看不到。
- **两种连接模式**：`automatic` 可以走中继，`local-only` 只走局域网和 Tailscale。桌面端没登录时强制 `local-only`。

### 中继区域怎么选

- 测速点来自 `/v1/regions`，是 `us.probe.relay.onorca.dev` 和 `asia.probe.relay.onorca.dev`。
- 测速：先预热一次，再测 3 轮，每次超时 1.5 秒，取最快的。三次相差超过 max(150 ms, 中位数) 时，这个区域判为不可用。
- 两个区域都测成功才写入区域，有效期 24 小时；否则写 `region: null`，有效期 1 小时，不给 director 区域提示。
- 切换门槛：新区域要快 25 ms 以上，且不超过原区域延迟的 80%（[方案文档](https://github.com/stablyai/orca/blob/main/docs/relay-region-correction/RELAY-REGION-CORRECTION-PLAN.md)）。分到的中继延迟超过最优的 3 倍时，会删掉缓存重测。
- 固定区域只能用环境变量 `ORCA_RELAY_REGION_OVERRIDE`。官方不支持自建中继（[#2471](https://github.com/stablyai/orca/issues/2471)、[#10577](https://github.com/stablyai/orca/issues/10577) 没关）。

### 本机实测（2026-12-05，每项 3 次）

| 路径 | 结果 |
|---|---|
| 经代理 TUN（Orca 现在走的） | director 的 TLS 握手约 0.58 秒，整次请求约 0.8 秒。按 Orca 的算法测：美国约 265 ms，香港约 370 ms，会选美国 |
| 不走代理、直接走网卡 | TCP 往返 190–300 ms，TLS 0.39–0.77 秒，Cloudflare 落在阿姆斯特丹；香港有一次 1.27 秒，按规则会判为不可用 |
| 代理的 HTTP 端口 | 每条新连接多约 5.6 秒 |

### 大陆相关的已知问题

- [#10405](https://github.com/stablyai/orca/issues/10405)（没修）：大陆手机流量下中继配对失败。中继域名解析到谷歌云 IP，在大陆基本连不上；部分公共 DNS 对中继节点有污染。2026-12-05 本机查到的是正常的谷歌云 IP，但本机开着代理，这个结果只能参考。
- 已修：[#10401](https://github.com/stablyai/orca/issues/10401)（电脑时钟差几秒就握手失败）、[#18212](https://github.com/stablyai/orca/issues/18212)（测速算错，把好的区域判成不可用）。
- Tailscale 相关：[#18689](https://github.com/stablyai/orca/issues/18689)（没修，iOS 经 Tailscale 连接时，代理一开始大量输出就掉线）；[#33066](https://github.com/stablyai/orca/issues/33066)（安卓频繁掉线，没查出根因就关了）。

### 同类产品

Happy Coder 有官方的自建服务端，App 里可以改服务器地址（[文档](https://happy.engineering/docs/guides/self-hosting)，未核实）。大陆用户一般把服务端放在国内或香港。

## 来源

- 本机：`/Applications/Orca.app` 1.4.288 的 `app.asar`（区域逻辑在主进程 `main-startup-*.js`，中继在 `main-lazy-misc-*.js`）和手机端网页包；`~/Library/Application Support/orca/` 下的 `orca-relay-region-preference.json`、`orca-devices.json`、`http1-compatibility.json`。拆出来的文件和测速脚本放在会话草稿目录，不进仓库。
- Orca：<https://github.com/stablyai/orca>，[mobile.mdx](https://github.com/stablyai/orca/blob/main/docs/site/content/docs/mobile.mdx)，[relay-regions.ts](https://github.com/stablyai/orca/blob/main/cloud/packages/relay-contract/src/relay-regions.ts)，[mobile-pairing-connection-mode.ts](https://github.com/stablyai/orca/blob/main/src/shared/remote-runtime/pairing/mobile-pairing-connection-mode.ts)，以及上文链接的 issue 和 PR。
- Tailscale：<https://tailscale.com/kb/1118/custom-derp-servers>
- 社区：<https://www.v2ex.com/t/1212152>，mihomo [#3535](https://github.com/MetaCubeX/mihomo/pull/3535)
