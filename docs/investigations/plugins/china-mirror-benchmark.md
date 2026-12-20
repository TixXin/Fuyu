---
status: active
last_reviewed: 2026-12-20
---

# Node 与插件市场国内镜像实测与加固报告

2026-12-20，会话 `agy-e125-13`，任务 [E125.13](/docs/tasks/0-archive/E/E125.13.md)（#2224）。依据 [micro-shell-plan.md](../../architecture/micro-shell-plan.md) 阶段 2.4 与 [micro-shell-and-foundation-plugins.md](../../research/plugin/micro-shell-and-foundation-plugins.md) 5.1 节。

## 结论与建议默认顺序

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
