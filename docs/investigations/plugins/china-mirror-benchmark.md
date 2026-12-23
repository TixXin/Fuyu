---
status: active
last_reviewed: 2026-12-23
---

# Node 与插件市场国内镜像实测与加固报告

2026-12-20，会话 `agy-e125-13`，任务 [E125.13](/docs/tasks/0-archive/E/E125.13.md)（#2224）。依据 [micro-shell-plan.md](../../architecture/micro-shell-plan.md) 阶段 2.4 与 [micro-shell-and-foundation-plugins.md](../../research/plugin/micro-shell-and-foundation-plugins.md) 5.1 节。

## 国内直连复测（2026-12-23）

任务 [E125.23](/docs/tasks/E/E125.23.md)（#2398）第 1 步。这一节是绕开代理后的数字，和下面 2026-12-20 的数字对不上时以这一节为准。

### 结论

1. **Node 的默认顺序不用改**。三个源都能直连，5 次整包下载全部通过 SHA-256。`cdn.npmmirror.com` 最稳；腾讯云一样快，但有一次只有 2.1 MB/s；`nodejs.org` 直连也有 5–9 MB/s，当最后一个备用够用。
2. **GitHub 直连时通时不通**。5 次测试里 2 次全部成功，3 次全部超时，前后只隔几分钟。它现在排在插件市场的第一位，没测过速的用户碰上不通的时候，要先等满 15 秒超时才换到镜像。
3. **镜像里 `hk.gh-proxy.org` 最快最稳**，15 轮全部成功，索引和插件包的首字节都约 0.1 秒。`gh-proxy.com` 和 `gh-proxy.org` 也全部成功，但慢一些。
4. **`ghproxy.net` 只能算勉强可用**：索引 10/15、插件包 11/15 成功，中位要 8–10 秒。
5. **`ghfast.top` 已经不能用**：域名查不到地址，注册局把它标成了停用（`server hold`），换网络也没用。12-20 测到的「TLS 握手断开」是代理的假 IP 把这件事盖住了。

### 建议（这次没改代码）

- 镜像顺序改成 `hk.gh-proxy.org` → `gh-proxy.com` → `gh-proxy.org` → `ghproxy.net`，前后端两处一起改。
- 去掉 `ghfast.top`。除了镜像列表，它还在发布说明的「国内镜像」下载链接（`scripts/release/notes-draft.mjs`）、更新端点（`tauri.conf.json`）和社群列表的备用地址里。发布说明里的链接用户点开就是打不开，应该最先换。
- GitHub 直连是否还排第一，要另外定：放后面能省掉 15 秒等待，但会改变能直连用户的默认行为。

### 怎么测的

- 机器：macOS arm64，中国电信宽带，有线 4 次、Wi-Fi 1 次，每次 3 轮，都在北京时间 12:00–12:12 之间。没测晚高峰，也没测别的运营商。
- 代理软件照常开着，没有改它，也没有改系统网络设置。脚本把连接绑到物理网卡上，并用这块网卡从路由器拿到的 DNS 查地址，所以不经过 TUN。
- 确认绕开的办法：同一个地址，平常路径的出口在新加坡，绑定网卡后的出口在中国。脚本每次开跑前都会查，出口不在中国就直接停下。查到的域名地址里也没有代理的假 IP。

```bash
node scripts/plugins-v3/bench-china-mirrors.mjs --bind en4 --rounds 3
node scripts/plugins-v3/bench-china-mirrors.mjs --bind en4 --rounds 3 --node-platform windows-x64
```

`en4` 换成自己的网卡名（`networksetup -listallhardwareports` 能查到）。`--bind` 只在 Mac 上能用。

### 数据

数字是中位数，括号里是最小和最大。

#### Node.js（macOS 包 3 次，Windows 包 2 次）

| 源 | 探测成功 | 首字节 | 整包 + SHA-256 | 每次速度（MB/s） |
| --- | --- | --- | --- | --- |
| `cdn.npmmirror.com` | 15/15 | 33 ms（12–234） | 5/5 | 27.0、22.4、31.2、45.7、45.1 |
| `mirrors.cloud.tencent.com` | 15/15 | 26 ms（17–289） | 5/5 | 2.1、27.4、38.1、44.6、43.9 |
| `nodejs.org` | 15/15 | 192 ms（181–577） | 5/5 | 5.4、9.2、6.7、7.1、8.1 |

#### 市场索引和签名（共 890 KB）

| 源 | 成功并验签 | 首字节 | 总耗时 |
| --- | --- | --- | --- |
| `hk.gh-proxy.org` | 15/15 | 100 ms（87–555） | 248 ms（214–1,156） |
| `gh-proxy.com` | 15/15 | 244 ms（91–838） | 674 ms（230–5,645） |
| `gh-proxy.org` | 15/15 | 236 ms（220–905） | 1,146 ms（533–3,086） |
| `ghproxy.net` | 10/15 | 950 ms（226–9,337） | 10,494 ms（2,264–16,316） |
| GitHub 直连 | 6/15 | 82 ms（76–437） | 2,417 ms（206–5,977） |
| `ghfast.top` | 0/15 | - | 域名查不到 |

#### 插件包（`@fuyu/weather@1.10.2`，150 KB）

| 源 | 成功并通过 SHA-256 | 首字节 | 总耗时 |
| --- | --- | --- | --- |
| `hk.gh-proxy.org` | 15/15 | 100 ms（88–664） | 106 ms（94–850） |
| `gh-proxy.com` | 15/15 | 222 ms（93–734） | 405 ms（100–1,049） |
| `gh-proxy.org` | 15/15 | 508 ms（223–726） | 509 ms（238–727） |
| `ghproxy.net` | 11/15 | 6,929 ms（5,791–14,265） | 7,673 ms（6,229–14,743） |
| GitHub 直连 | 6/15 | 206 ms（188–1,291） | 552 ms（328–1,508） |
| `ghfast.top` | 0/15 | - | 域名查不到 |

耗时只算成功的那几轮。

## 2026-12-20 的结论与默认顺序

1. **Node.js 3 个官方/镜像源**（`v26.13.1`，实测 macOS arm64 `.tar.xz` 30.6 MB 与 Windows x64 `.zip` 41.2 MB）：
   - `cdn.npmmirror.com` 与 `mirrors.cloud.tencent.com` 连通率与 SHA-256 校验通过率均为 **100%**，首字节延迟 23–38 ms，整包下载速率 **7.9–10.1 MB/s**（3–5 秒下完），约为 `nodejs.org`（91 ms，2.9–3.0 MB/s，10–13 秒）的 **3 倍以上**。
   - **调整后默认顺序**（`src/desktop/tauri/crates/plugin-base/src/runtime.rs` 的 `NODE_SOURCES`）：
     1. `https://cdn.npmmirror.com/binaries/node`
     2. `https://mirrors.cloud.tencent.com/nodejs-release`
     3. `https://nodejs.org/dist`
   - **安全模型不变**：无论从哪个源下载，均由主体硬编码的 SHA-256 校验，不匹配即丢弃并自动切下一源。
2. **插件市场 5 个 GitHub 镜像源 + GitHub 直连**（`index.v3.json` + `.sig` 共 657 KB，`@fuyu/weather@1.9.1.fuyu` 共 143.5 KB）：
   - **第一梯队（100% 连通、100% 验签/SHA-256 通过、TTFB ~80–117 ms、包速 ~1.0–1.1 MB/s）**：`gh-proxy.org`、`gh-proxy.com`、`hk.gh-proxy.org`。
   - **降级慢速后备**：`ghproxy.net`（索引 TTFB 330–574 ms，但插件包 TTFB 高达 5.87–7.43 s、速率仅 17.6–21.1 KB/s，且 curl 15 秒实测曾超时）。
   - **当前故障（0% 可用）**：`ghfast.top`（6/6 轮全部在 TLS 握手阶段断开，`SSL_ERROR_SYSCALL` / `fetch failed`）。
   - **调整后镜像池顺序**（`src/desktop/ui/features/updater/host/marketSources.mjs` 与 `crates/fuyu-kernel/src/system/download_mirrors/config.rs` 的 `MIRROR_PREFIXES`）：
     1. `https://gh-proxy.org/`
     2. `https://gh-proxy.com/`
     3. `https://hk.gh-proxy.org/`（原第 5 位，提升至第 3 位，避开前序坏源）
     4. `https://ghproxy.net/`（原第 3 位，降至第 4 位）
     5. `https://ghfast.top/`（原第 4 位，保留在末尾兼容历史配置与更新端点）
   - 保持 `GitHub`（直连）位于默认列表首位以维持既有策略与 404 直连契约，同时加固空闲读超时（`stallTimeoutMs`）、`Content-Length` 截断检测与失败快速切源；一旦首源失败自动切入 `gh-proxy.org` 并在 `PREFERRED_FOR_MS`（10 分钟）内复用已验证可用源。

## 测试环境与诚实披露

- **测量工具**：仓库可复跑脚本 [bench-china-mirrors.mjs](/scripts/plugins-v3/bench-china-mirrors.mjs)（与 Fuyu 宿主同栈的 Node.js `fetch`/undici，清除 `http_proxy`/`https_proxy`/`all_proxy` 环境变量，并辅以 `curl --noproxy '*'` 交叉核验）。
- **测试机器**：macOS arm64（Apple Silicon），Node v26.12.0，2026-12-20。
- **宽带出口**：中国贵州电信（`myip.ipip.net` 实测国内出口 IP）。
- **重要环境说明（Fake-IP TUN）**：脚本通过 DNS 探测检测到本机存在系统级 TUN 虚拟网卡分流（`198.18.0.0/15` Fake-IP），所有被测域名均由系统 DNS 返回 `198.18.x.x`。国内镜像走本机电信直连，但 `nodejs.org` 与 `GitHub` 直连受系统 TUN 规则分流影响（**因此表中 `GitHub` 与 `nodejs.org` 的低延迟仅代表本机 TUN 环境，在纯无代理的国内直连网络下通常会显著更慢或不可达**）。本报告保留纯国内无代理环境复测项于任务实测清单，用户可在关闭代理/TUN 的 Windows 与 macOS 真机上执行下列命令复跑对比：

```bash
node scripts/plugins-v3/bench-china-mirrors.mjs --rounds 3 --timeout 12000 --download-timeout 60000
node scripts/plugins-v3/bench-china-mirrors.mjs --rounds 3 --node-platform windows-x64
```

## 实测数据

### Node.js 3 个下载源

#### macOS arm64（`node-v26.13.1-darwin-arm64.tar.xz`，30,638,176 bytes）

| 源 | Range 探测连通率 | 探测中位 TTFB | 整包下载 + SHA-256 | 整包耗时 | 平均速率 |
| --- | --- | --- | --- | --- | --- |
| `cdn.npmmirror.com` | 3/3 (100%) | 23 ms | 1/1 (100%) | 3,511 ms | 8,521.8 KB/s |
| `mirrors.cloud.tencent.com` | 3/3 (100%) | 33 ms | 1/1 (100%) | 3,042 ms | 9,835.7 KB/s |
| `nodejs.org` | 3/3 (100%) | 91 ms | 1/1 (100%) | 10,368 ms | 2,885.8 KB/s |

#### Windows x64（`node-v26.13.1-win-x64.zip`，41,173,654 bytes）

| 源 | Range 探测连通率 | 探测中位 TTFB | 整包下载 + SHA-256 | 整包耗时 | 平均速率 |
| --- | --- | --- | --- | --- | --- |
| `cdn.npmmirror.com` | 3/3 (100%) | 26 ms | 1/1 (100%) | 5,117 ms | 7,856.4 KB/s |
| `mirrors.cloud.tencent.com` | 3/3 (100%) | 38 ms | 1/1 (100%) | 3,961 ms | 10,149.3 KB/s |
| `nodejs.org` | 3/3 (100%) | 91 ms | 1/1 (100%) | 13,222 ms | 3,040.5 KB/s |

### 插件市场 5 个 GitHub 镜像源 + GitHub 直连

以下为两轮各 3 次（合计 6 次/源）测量区间；索引为 `index.v3.json` + `index.v3.json.sig`（共 657,079 bytes，使用 `openIndex` + `DEFAULT_TRUST` 验证 Ed25519 签名），示例包为官方插件 `@fuyu/weather@1.9.1`（143,500 bytes，校验 SHA-256）。

#### 市场索引与签名

| 源 | 连通率 | 验签通过率 | 中位 TTFB | 中位总耗时 | 备注 |
| --- | --- | --- | --- | --- | --- |
| `gh-proxy.org` | 6/6 (100%) | 6/6 (100%) | 81–89 ms | 182–203 ms | 稳定且最快 |
| `gh-proxy.com` | 6/6 (100%) | 6/6 (100%) | 82–85 ms | 184–197 ms | 稳定且最快 |
| `hk.gh-proxy.org` | 6/6 (100%) | 6/6 (100%) | 80–117 ms | 206–243 ms | 稳定 |
| `GitHub`（直连） | 6/6 (100%) | 6/6 (100%) | 104–107 ms | 233–241 ms | 本机受 TUN 分流影响 |
| `ghproxy.net` | 6/6 (100%) | 6/6 (100%) | 330–574 ms | 664–1,157 ms | 延迟偏高，curl 曾超时 |
| `ghfast.top` | 0/6 (0%) | 0/6 (0%) | - | - | TLS 握手直接断开 |

#### 官方插件包（`@fuyu/weather@1.9.1.fuyu`，143.5 KB）

| 源 | 连通率 | SHA-256 通过率 | 中位 TTFB | 中位总耗时 | 平均速率 |
| --- | --- | --- | --- | --- | --- |
| `gh-proxy.org` | 6/6 (100%) | 6/6 (100%) | 90–95 ms | 127–128 ms | 1,095–1,103 KB/s |
| `gh-proxy.com` | 6/6 (100%) | 6/6 (100%) | 90–93 ms | 127–132 ms | 1,062–1,103 KB/s |
| `hk.gh-proxy.org` | 6/6 (100%) | 6/6 (100%) | 94–111 ms | 129–145 ms | 967–1,086 KB/s |
| `GitHub`（直连） | 6/6 (100%) | 6/6 (100%) | 142–152 ms | 185–190 ms | 738–758 KB/s |
| `ghproxy.net` | 6/6 (100%) | 6/6 (100%) | 5,870–7,434 ms | 6,640–7,949 ms | 17.6–21.1 KB/s |
| `ghfast.top` | 0/6 (0%) | 0/6 (0%) | - | - | TLS 握手直接断开 |

## 同步落地的下载与回退加固

1. **Node 运行环境下载（`crates/plugin-base/src/download.rs`、`runtime.rs`）**：
   - 将 `reqwest::blocking::ClientBuilder` 的整包 `.timeout()` 改为空闲读超时 `.read_timeout()`（`connect_timeout = 10s`，`read_timeout = 20s`），防止国内慢网下载 30–40 MB 压缩包在中途被总超时误杀，同时保持对卡死源的快速切换。
   - 新增中途断流 HTTP `Range: bytes=<downloaded>-` 单源断点续传（最多 1 次，严格核对 `206 Partial Content` 与 `Content-Range` 起始偏移，继续流式校验同一 SHA-256）；服务端不支持续传或仍失败时立即清理临时文件并切下一镜像源。
   - 补齐 `DownloadError::stage()`（区分 `node-download` / `node-unpack` / `node-disk` / `node-unsupported`）。
2. **市场索引与插件包下载（`features/updater/host/marketSources.mjs`、`marketIndex.mjs`、`marketInstall.mjs`）**：
   - 同步调整 `MIRROR_PREFIXES` 顺位为 `gh-proxy.org` → `gh-proxy.com` → `hk.gh-proxy.org` → `ghproxy.net` → `ghfast.top`（Rust 侧 `download_mirrors/config.rs` 保持一致）。
   - 增加 `stallTimeoutMs` 空闲断流超时（首字节或流式读取超过阈值无新数据即中止并切源）、无压缩响应的 `Content-Length` 截断检测，以及单源/直连场景下的瞬时 5xx/断流自动重试。
   - 错误对象统一附带 `stage` 与 `data.stage`（区分 `market-index`、`market-package`、`market-revocations`、`market-action`、`market-media`），便于首启引导与设置页区分「Node 下载失败」「市场索引拉取失败」「插件包下载失败」。
