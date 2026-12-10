# 第 3 版插件市场匿名安装量统计（#1800 / E111）

承接 #1789（`E110`，客户端只读展示 `plugins[].stats.installs` 与同档位辅助排序），本文档说明如何通过独立的 Cloudflare Worker 下载跳转计数 + `TixXin/fuyu-plugins` 定时回写，在不向客户端引入任何第三方打点的前提下统计真实插件安装量。

## 架构概览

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

## 部署 Cloudflare Worker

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

## 在 `TixXin/fuyu-plugins` 接入定时回写

在 `TixXin/fuyu-plugins` 新增定时工作流（如 `.github/workflows/update-install-stats.yml`），每天拉取 `/stats.json`、合并到 `index.v3.json` 并复用现有 `scripts/v3/sign-index.mjs` 重签发布：

```yaml
name: Update Plugin Install Stats

on:
  schedule:
    - cron: "15 2 * * *"
  workflow_dispatch:

permissions:
  contents: write

jobs:
  update-stats:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - uses: actions/setup-node@v4
        with:
          node-version: 22
      - name: Fetch and merge install stats
        env:
          STATS_READ_TOKEN: ${{ secrets.FUYU_STATS_READ_TOKEN }}
        run: |
          node scripts/v3/apply-install-stats.mjs \
            --index index.v3.json \
            --stats-url https://stats.fuyu.app/stats.json \
            --token-env STATS_READ_TOKEN
      - name: Re-sign index.v3.json if changed
        env:
          INDEX_SIGNING_KEY: ${{ secrets.INDEX_SIGNING_KEY }}
        run: |
          if ! git diff --quiet -- index.v3.json; then
            node scripts/v3/sign-index.mjs index.v3.json
            git config user.name "github-actions[bot]"
            git config user.email "41898282+github-actions[bot]@users.noreply.github.com"
            git commit -m "chore(index): refresh plugin install stats" -- index.v3.json index.v3.json.sig
            git push
          fi
```

> 客户端（`src/desktop/ui/features/updater/host/marketListing.mjs` 与设置页插件市场）已在 #1789 就绪只读展示与同档位排序，索引签名更新后即自动生效，无需再次发版。
