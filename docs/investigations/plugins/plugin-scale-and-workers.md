# 20 个和 100 个插件的内存与冷启动，以及每个插件一个 worker 的代价（E119.23）

[E119.23](../../tasks/0-archive/E/E119.23.md)（#1927）的测量和建议。背景是差距分析 S13（[plugin-developer-gap-analysis.md](../../research/plugin/plugin-developer-gap-analysis.md) 5.4）：主宿主里所有插件共用一个 Node 进程和 192 MB 堆，`host/perf.mjs`、`host/memory.mjs` 只计量、不限制；用户定先量再定做不做「每个插件一个 worker 加配额」。

**做不做由用户定**，这里只给数字和建议，没有改宿主代码。

## 结论

1. **现在的共用宿主很省**：100 个轻插件，宿主 41.5 MB（Windows，私有工作集）/ 46 MB（Mac，`phys_footprint`），比 0 个插件多 15 MB 左右，到 `ready` 0.43 s / 0.88 s。和 12-03（E88.3.2）的数差不多，平台这两周加的东西没有让每个插件变贵。
2. **每个插件一个 worker 很贵**：每个 worker 自己一份 V8 堆和模块图，什么都不干也要约 **9 MB**；加载宿主内核那一套模块（更接近真正跨 worker 跑 Cordis 上下文时的样子）约 **18 MB**。100 个插件就是 **0.9–1.8 GB**，是共用宿主的 20–40 倍；到全部就绪 CPU 时间 3.3–17.8 s。20 个也要 0.2–0.4 GB。
3. **配额本身管用**：worker 设 `resourceLimits`（这次 32 MB 堆）后，一个插件吃满内存时只有它被 V8 停掉（`ERR_WORKER_OUT_OF_MEMORY`，0.2–0.4 s），其余 100 个照常应答，宿主主线程最长只卡 16–17 ms；一个插件死循环时，看门狗 0.75 s 发现并停掉它，其余照常。共用宿主里同样的事会拖垮整个宿主（堆满到 192 MB 宿主崩溃重启，死循环要等 Rust 的心跳约 2 s 后重启），所有插件一起重来。
4. **服务调用多一跳**：跨 worker 调一次 27–68 µs，进程内 0.1–0.2 µs。窗口到宿主那一跳本来就是毫秒级，这点开销用户感觉不到，代价主要在内存和改造量。

**建议**：不把「每个插件一个 worker」当默认。分三步，先做最便宜的：

- **第一步（建议现在做，P2）**：在共用宿主里加「软配额」。`memory.mjs` 已经能按插件归账堆内存，`perf.mjs` 已经能抓慢回调和卡顿的嫌疑插件；超过阈值（例如单个插件 64 MB，或一分钟内多次被判为卡顿元凶）就停用那一个插件，插件页写明原因，用户可以再打开。不加内存，改动只在 `packages/plugin-base/src/host/`。缺点：死循环仍然要等心跳重启整个宿主一次，重启后才把元凶停掉。
- **第二步（有真实需要再做）**：清单里加 `isolation: "worker"`，只给声明了重活或审核认为需要的插件开独立 worker，带 `resourceLimits` 和看门狗。代价按每个 9–18 MB 算，10 个以内可以接受。要先把 `ctx` 的服务、命令、窗口、定时器、配置、存储跨 worker 转一层（见下面的「改造量」）。
- **不建议**：所有插件都进 worker，或每个插件一个进程（一个空 Node 进程约 28–32 MB，见 [measurements.md](../../architecture/plugins/v3-progress/measurements.md)「受限宿主」）。
- 折中方案「几个插件共用一个 worker 池」：内存按 worker 数算（4 个 worker 约多 36–72 MB），但一个插件出事仍然连累同一个 worker 里的其他插件，隔离只做到一半，不如第一步加第二步清楚。

## 环境

| 项 | Windows | macOS |
|---|---|---|
| 机器 | tixxin-computer（winrel 远程机，经 `pnpm heavy` 用 SSH 跑，没有界面） | tixxindeair：MacBook Air，Apple M4，10 核，24 GB |
| Node | 26.12.0 | 26.12.0 |
| 代码 | 本地 `main` 在 f9f1ef752 之后的工作区（含没提交的改动） | 同左 |
| 干扰 | 远程机同时跑着别的会话的测试和构建，墙上时间偏大、只看趋势；内存不受影响 | 本机负载 7.3–8.5（几个会话在构建、跑回归页），墙上时间同样只看趋势 |
| 日期 | 2026-12-11 | 2026-12-11 |

内存口径和 [measurements.md](../../architecture/plugins/v3-progress/measurements.md) 一样：Windows 是私有工作集（任务管理器「内存」一栏），Mac 是 `phys_footprint`（活动监视器「内存」一栏），两边各比各的。

## 共用宿主：0、20、100 个插件

用 `node packages/plugin-base/bench/scale.mjs --rounds 5`，口径同 measurements.md「插件数量」：按 Rust 的参数拉起 `main.mjs`（不带内置插件、不连 Rust），合成插件每个提供一个服务、一个监听、一个 60 秒的受管定时器；空闲 20 秒后读 5 次内存取中位数，5 轮取中位数。

| 情况 | Windows 就绪 | Windows CPU | Windows 内存 | Mac 就绪 | Mac CPU | Mac 内存 |
|---|---|---|---|---|---|---|
| 0 个插件 | 208 ms | 219 ms | 26.5 MB | 401 ms | 420 ms | 30 MB |
| 20 个 | 283 ms | 328 ms | 32.8 MB | 472 ms | 520 ms | 36 MB |
| 100 个 | 431 ms | 484 ms | 41.5 MB | 879 ms | 950 ms | 46 MB |
| 20 个，每个 `apply` 忙 50 ms | 1281 ms | 1266 ms | 32.9 MB | 1504 ms | 1530 ms | 36 MB |

和 12-03 比：Windows 100 个插件 37.2 → 41.5 MB、就绪 354 → 431 ms（这次远程机有别的任务在跑）；20 个 34.6 → 32.8 MB。Mac 100 个 38–42 → 46 MB。每多一个轻插件约 0.15 MB、2–5 ms CPU；拖慢启动的仍然是 `apply` 里干重活（20 × 50 ms 原样加到就绪时间上），和插件个数关系不大。

## 每个插件一个 worker

用新加的 `node packages/plugin-base/bench/workers.mjs`：一个 Node 进程（参数同宿主：`--max-old-space-size=192`、`--max-semi-space-size=2`，Windows 线程池 2）里给每个插件开一个 `worker_threads`，`resourceLimits` 是 `maxOldGenerationSizeMb: 32`、`maxYoungGenerationSizeMb: 4`、`stackSizeMb: 1`。worker 里的合成插件和上面一样：定义一个服务、应答 `ping`、一个 60 秒定时器。两种加载：

- `--load plugin`：worker 只加载 `@fuyu/plugin-base/services` 和插件自己，是下限。
- `--load kernel`：worker 另外加载宿主内核的模块图（`host/kernel.mjs`），接近真要在每个 worker 里跑一份 Cordis 上下文时的样子，是上限。

内存、CPU 的读法同上（进程里所有线程合计）。plugin 5 轮、kernel 3 轮，取中位数。

| 情况 | Windows 全部就绪 | Windows CPU | Windows 内存 | Mac 全部就绪 | Mac CPU | Mac 内存 |
|---|---|---|---|---|---|---|
| 0 个 worker（只有进程） | — | 31 ms | 12.5 MB | — | 240 ms | 15 MB |
| 20 个，plugin | 55 ms | 688 ms | 195.1 MB | 184 ms | 900 ms | 199 MB |
| 100 个，plugin | 221 ms | 3297 ms | 900.8 MB | 1322 ms | 4230 ms | 905 MB |
| 20 个，kernel | 238 ms | 3375 ms | 372.9 MB | 869 ms | 3340 ms | 401 MB |
| 100 个，kernel | 1074 ms | 16531 ms | 1782.5 MB | 4834 ms | 17760 ms | 1892 MB |

- 每个 worker：plugin 约 **9 MB**、kernel 约 **18 MB**，两个系统几乎一样，配额设多大不影响这个起步价（配额只管上限）。
- 「全部就绪」是并行开 worker 的墙上时间，CPU 时间才是总账：100 个要 3.3–17.8 s CPU，笔记本上会明显发热、耗电。
- 一次服务调用（往返，2000 次取中位数）：worker 27.5 µs（20 个）/ 45.6 µs（100 个，Windows），35.9 / 68.2 µs（Mac）；进程内 0.13–0.2 µs。

## 配额和看门狗

`workers.mjs` 在 100 个 worker 的那组里另开一个「坏插件」，看其余 100 个还能不能应答：

| 场景 | 怎么停下的 | 多久 | 其余插件 | 宿主主线程最长卡顿 |
|---|---|---|---|---|
| 吃内存（每 5 ms 多占约 40 MB，直到超配额） | V8 按 `resourceLimits` 停掉这个 worker，报 `ERR_WORKER_OUT_OF_MEMORY` | Windows 171 ms，Mac 364 ms | 100/100 应答 | 17 ms / 16 ms |
| 死循环 | 主线程每 250 ms 发心跳，500 ms 没回就 `terminate()` | Windows 765 ms，Mac 756 ms | 100/100 应答 | 22 ms / 35 ms |

对照：共用宿主里，一个插件吃满 192 MB 堆时整个宿主进程崩溃，Rust 重启宿主（约 0.16 s，见 [v3-kernel-measurements.md](v3-kernel-measurements.md)），所有插件一起重新 `apply`；死循环时整个宿主不应答，要等 Rust 的心跳判卡死（约 2 s，见 [v3-everything-plugin.md](../../architecture/plugins/v3-everything-plugin.md)「卡死和崩溃」）再重启。重启后安全模式和二分排查能找出元凶，但这期间所有插件都停着。这两项没有在这次重新量。

## 改造量（做第二步要动的地方）

- **`ctx` 跨 worker**：插件拿到的 `ctx` 是 Cordis 上下文，服务、命令、窗口、受管定时器、`config`、`storage`、`effect` 都挂在主宿主的同一个上下文树上。worker 里要有一份代理：调用和事件经 `postMessage` 转到主宿主，主宿主按调用方插件做权限检查（今天靠 `currentPlugin()` 的异步上下文，跨 worker 要改成显式带插件 id）。受限宿主已经有一套跨进程的连线（`host/peer.mjs`，287 行），可以照它的协议做，但它是按「整个宿主」转的，不是按插件。
- **生命周期**：停用、热重载、安全模式、二分排查今天都是在同一个上下文里 `dispose`；改成 worker 后变成 `terminate()` 加清理主宿主那一侧的注册。
- **计量**：`perf.mjs` 的慢回调归账和 `memory.mjs` 的堆采样今天是在一个线程里看所有插件；worker 里各自一份，要汇总回来。
- **受限宿主**：今天带 `--permission` 不允许开 worker；要在受限宿主里用，得加 `--allow-worker`，Node 文档说明 worker 继承同样的权限。
- 估计：只做按清单开关的 `isolation: "worker"`（第二步），宿主侧 400–600 行加测试，1–2 周；所有插件默认进 worker 还要处理内置插件之间的同步调用，更大。

## 怎么重测

```bash
node packages/plugin-base/bench/scale.mjs --rounds 5
node packages/plugin-base/bench/workers.mjs --rounds 5
node packages/plugin-base/bench/workers.mjs --rounds 3 --load kernel --scenarios ""
```

`workers.mjs` 的参数：`--counts 0,20,100`、`--quota 32`（每个 worker 的堆上限，MB）、`--load plugin|kernel`、`--scenarios hog,spin`（只在最大那组的第一轮跑）、`--idle 20`、`--json <文件>`。Windows 经 `pnpm heavy -- <命令>` 在远程机上跑；`--json` 写进仓库的文件会被同步回本机，记得删。
