# 第 3 版插件市场安装量与精选（#1800 / E111，#1908 / E119.4）

客户端只读 `plugins[].stats.installs` 和 `plugins[].curation`（#1789，`E110`），不打点。这两个字段由 `TixXin/fuyu-plugins` 组装 `index.v3.json` 时写进去，随索引一起签名。

## 现在的做法（E119.4）

`fuyu-plugins` 的 `Publish v3` 每次合入和每天定时都会**从头重建** `index.v3.json`（`scripts/v3/lib/market-index.mjs` 的 `assembleIndex`），手写进索引的字段下一次就没了；签名密钥只在它的 `release` 环境里，另起工作流改索引再签名也走不通。所以两样都放进组装这一步：

- **安装量**：`release` 作业用 `gh api repos/TixXin/fuyu-plugins/releases --paginate` 读每个发布附件的 `download_count`，按插件把已上架各版本 `.fuyu` 的次数相加，每个版本扣 3 次（新版本发布几小时内都是 3：发布作业核对公开地址等自动下载），只增不减；读不到 GitHub 时沿用上一版索引的数并在运行摘要里警告（`scripts/v3/lib/install-stats.mjs`）。
  - 下载地址仍是 GitHub，岛上的镜像兜底（`marketSources.mjs` 只给 GitHub 地址套 gh-proxy 等前缀）照常工作；走镜像的下载由镜像回源 GitHub，也会计数。
  - 口径是「下载次数」：更新一次算一次，同一人重装也算。用作同档位排序和展示足够；要按人去重再考虑下面的 Worker。
- **精选**：维护者维护 `market/v3/curation.json`（`{ "plugins": { "<name>": { tier, reviewedBy?, reviewedAt?, note? } } }`），组装时按钉住的 `@fuyu/plugin-market` 校验后并入；有问题的条目或没上架的插件被剔除并记为本次运行的失败，索引照常生成。改这个文件的 PR 只认维护者（`scripts/v3/plan.mjs`），报告里列出精选了哪些（`scripts/v3/lib/curation.mjs`）。
- 官方插件不用写进精选：客户端把 `@fuyu/*` 一律当 `official`（`pluginMarketModel.ts` 的 `pluginCurationTier`），精选只对第三方有意义。
- 客户端排序（`pluginMarketModel.ts`）：先按档位 official → recommended → verified → community，同档位再按安装量。

第一批精选（E119.4 提议，以合入的 `curation.json` 为准）：`@shenglin1001/battery` 推荐、`@pdone/fuyu-freecontrol` 已核查。

## 备选：下载跳转计数 Worker（未部署）

下面的 Worker 能按「IP + 日」去重，但它要求把索引里的下载地址改成 Worker 域名：那样地址不再是 GitHub，岛上的镜像兜底会失效（国内访问 `workers.dev` 和 GitHub 都不稳），部署还要 Cloudflare 账号、KV 和域名。E119.4 没部署它；以后要用，得先让客户端对 Worker 地址也能退回 GitHub 镜像。

### Worker 的设计

1. **下载跳转计数 Worker**（[scripts/plugins-v3/stats-worker/core.mjs](../../../scripts/plugins-v3/stats-worker/core.mjs)、[worker.mjs](../../../scripts/plugins-v3/stats-worker/worker.mjs)）
   - `GET /download/@<scope>/<name>/<version>`：
     - 从 `INDEX_URL`（默认 `TixXin/fuyu-plugins` 的 `index.v3.json`，内存缓存 5 分钟）查找对应版本的真实 `.fuyu` 下载地址；
     - 严格校验目标 URL 协议为 `https:` 且域名位于白名单（默认 `github.com`、`objects.githubusercontent.com`、`release-assets.githubusercontent.com`），杜绝开放重定向；
     - 返回 `302 Found` 跳转到 `.fuyu` 包，无论是否计入统计都不阻塞正常下载。
   - `GET /stats.json`：
     - 输出聚合 JSON：`{ "format": 1, "generatedAt": "...", "installs": { "@fuyu/weather": 512 } }`；
     - 配置可选 `STATS_READ_TOKEN` Secret 时要求 `Authorization: Bearer <token>`。
   - `GET /health`：返回 `{ "ok": true }`。
2. **隐私与防刷策略**
   - **零客户端打点、零明文 IP 持久化**：不采集机器码或用户标识；仅用 `SHA-256(HASH_SALT | UTC日期 | IP | pluginName)` 作为 24 小时 TTL 的去重键；
   - **避免重复计数**：自动忽略 `HEAD` 请求与断点续传请求（`Range: bytes=N-` 且 `N > 0`）；
   - **三级防刷保护**：
     1. 同 IP 同插件按 UTC 自然日去重（`dedup:<day>:<hash>`，TTL 24h）；
     2. 单 IP 每分钟突发上限（`RATE_LIMIT_PER_MINUTE`，默认 `30`），超限仍放行 `302` 下载但不加数；
     3. 单插件每小时异常突增上限（`HOURLY_SPIKE_CAP`，默认 `500`），超限仍放行 `302` 下载但不加数。
3. **索引回写工具**（[scripts/plugins-v3/apply-install-stats.mjs](../../../scripts/plugins-v3/apply-install-stats.mjs)）
   - 将 `/stats.json` 中的非负整数合并到 `index.v3.json` 的 `plugins[].stats.installs`；
   - 默认开启**防回退保护**（若上游异常返回比当前索引更小的数字则跳过并告警，需显式 `--allow-decrease` 才允许下调）；
   - 可选 `--rewrite-download-base <https://stats.example.com>` 将各版本 `url` 统一切到跳转 Worker。

### 部署 Worker

在 `scripts/plugins-v3/stats-worker/` 目录下执行：

```bash
wrangler kv namespace create STATS_KV
```

把返回的 KV `id` 填入 `wrangler.toml` 的 `[[kv_namespaces]]`，然后设置盐值（及可选读取口令）并部署：

```bash
wrangler secret put HASH_SALT
# 可选：若不希望公开暴露 /stats.json，设置只读拉取口令
wrangler secret put STATS_READ_TOKEN
wrangler deploy
```

部署后建议绑定自定义域名（例如 `https://stats.fuyu.app`），验证：

```bash
curl -fsS https://stats.fuyu.app/health
curl -I https://stats.fuyu.app/download/@fuyu/alarm/1.2.1
```

### 接入 Worker 时的回写

不要另起工作流改 `index.v3.json` 再签名：签名密钥只在 `fuyu-plugins` 的 `release` 环境里，索引每天也会被 `Publish v3` 重建。要用 Worker 的数，就在 `scripts/v3/lib/install-stats.mjs` 里把来源从发布附件下载数换成 `/stats.json`（`apply-install-stats.mjs` 的合并和防回退逻辑可以照搬），仍在 `release` 作业里算。
