---
status: implemented
last_reviewed: 2026-12-09
---

# Mac + Windows 混合资源调度与测试并行化方案

> 2026-12-09 已按用户拍板落地 Phase 1–4（`scripts/heavy/resources.mjs`、`remote.mjs`、`remote-job.ps1`、`remote-lock.ps1`、`queue.mjs`、`browsers.mjs`、`heavy.mjs`、`scripts/mq/verifyScope.mjs`、`verify.mjs`、`verifyLock.mjs`、`scripts/regression/test-changed.mjs` 与本机 `~/.config/fuyu-heavy/remote.json`）。

> 日期：2026-12-09。问题：多会话并行开发时，为什么测试与 `mq:verify` 总是串行排队、一直等；怎样结合本机 Mac 与远程 Windows（`winrel`）的真实 CPU / 内存 / 磁盘能力，设计资源感知的智能调度逻辑，既不把 Mac 卡死，又能把双机吞吐拉满。范围：本机与 `winrel` 实测数据、仓库 `scripts/heavy/` 与 `scripts/mq/verify.mjs` 源码审计、全网调研（Bazel Dynamic Execution / ResourceManager、Buildkite Test Engine / Playwright Sharding、Chromium Siso、sccache、Apple Silicon `taskpolicy` 与 `kern.memorystatus_vm_pressure_level`）。相关文档：[mac-zero-local-build.md](../macos/mac-zero-local-build.md)、[rust-build.md](../../architecture/workflow/rust-build.md)、[verify.md](../../architecture/workflow/verify.md)。

## 结论与核心建议

**「一直排队干等」不是 `winrel` 算力不够，而是调度层有 4 处人为瓶颈把两台机器的资源锁死了。**

2026-12-09 00:05 现场实测两台机器的硬件与实时余量：

| 机器 | CPU | 内存（实时余量） | 磁盘可用 | 当前利用率问题 |
|---|---|---|---|---|
| **Mac**（`tixxindemacbook-air`） | Apple M4：10 核（4 性能核 + 6 能效核） | 24 GB（多会话时实时 `memorystatus_vm_pressure_level = 2` 警告，1m 负载 `5.16`） | ~30 GB | **一刀切 0% 参与测试**：哪怕 2 秒的 `eslint` / 单测也要打快照、走 SSH 推 `winrel` 排队；但内存压力常在 Warning，不能盲目塞重任务或 Chrome |
| **Windows**（`winrel` / `TIXXIN-COMPUTER`） | Intel i5-14600KF：14 核 **20 线程**（6P + 8E） | **64 GB**（跑着整套 `mq:verify` 时仍剩 **36.3 GB 空闲**） | **1.4 TB 可用** | **被配死在 3 个 worktree + 4 个扁平槽位**：一次 `mq:verify` 并发 3 路直接占满全部 `wt/1..3`，后面所有会话的轻量 `test:changed` 全部干等，36 GB 内存和约一半 CPU 闲着 |

**推荐五项联动优化（按投入产出比排序）：**

1. **给 `winrel` 拆成「Rust 重池 + JS/浏览器轻池」+ 权重预算调度（最高收益，零 Mac 负担）**：`wt/1..3` 留给 Rust（复用 `target` 缓存），新增 `wt-light/1..4`（无 `src/desktop/tauri/target`，共约 1 GB / 1.4 TB 可用）专跑 `node --test` / `eslint` / `tsc` / 回归页；用 **CPU + 内存加权预算**取代现在的扁平 `slots = 4`，`winrel` 可稳定同时跑 **1 个 `mq:verify` + 3~4 个并发 `test:changed`**，彻底消灭轻量测试被堵死。
2. **`mq:verify` 接入增量范围复用（复用 `scripts/ci/scope.mjs`）+ 动态提升回归页并发**：对比上次已验祖先提交的 diff，未碰 `src/desktop/tauri/` 时自动沿用 `exe`，未碰 UI/前端时自动沿用 `regression`；需要跑全量回归页时在 20 线程 `winrel` 上把 `--jobs` 从写死的 `3` 提到 `6`（受 `browserCap = 10` 保护），全量耗时直接砍半；同一次 `mq:verify` 只向 `winrel` 推一次提交（而非推 3 次）。
3. **Mac 启用「健康门控的能效核快车道」（混合模式 `mode: "hybrid"`）**：只有当 Mac 实时健康（`kern.memorystatus_vm_pressure_level == 1` 且 `1m load < 5.0` 且本机轻槽位空闲）**且**任务为纯轻量 JS/TS（如 `eslint`、≤ 20 个 `node --test`、`tsc -p tests/tsconfig.json`、不含 Rust/回归页的 `test:changed`）时，用 `taskpolicy -b` 压到 6 个能效核本地跑（2~8 秒出结果）；一旦 Mac 内存压力升到 `2`（如刚才实测）或负载升高，**自动无缝切回 `winrel` 轻池**。Rust 与大回归页永不落 Mac。
4. **`mq:verify` 锁队列支持「自动搭车」**：排队中的旧提交看到正在跑的是自己的后代提交（`isAncestor(mySha, holder.sha)`）时，不再傻等重跑，直接附着等它结束并复用结果。
5. **顺手修两个现存调度损耗**：清掉 `remote-job.ps1` / `remote-lock.ps1` 拼接时的 UTF-8 BOM 报错；解耦「占 worktree 锁」与「排 heavy 槽位」的双重阻塞。

---

## 一、现状瓶颈逐层拆解（源码与实测）

当前架构（`scripts/heavy/` + `scripts/mq/verify.mjs`）经过 F64、D120、F69 迭代后，已解决了 Mac 100% 卡死问题，但暴露出 5 个串行化瓶颈：

```mermaid
flowchart TD
    S1["会话 A: mq:verify"] --> L1["Mac 唯一锁 .git/fuyu-verify.lock<br/>串行！会话 B 的 mq:verify 干等 10 分钟"]
    L1 --> P1["本地 pnpm install + 3 次独立 git push"]
    P1 --> W1["winrel wt/1 (verify)"]
    P1 --> W2["winrel wt/2 (regression --jobs 3)"]
    P1 --> W3["winrel wt/3 (build:exe)"]
    S2["会话 B/C/D: test:changed<br/>(仅 2 秒的 JS 单测)"] --> Q["阻塞: all 3 remote checkouts are busy"]
    Q -. "等 3~8 分钟" .-> W1
```

| # | 瓶颈位置 | 现状代码行为 | 造成的浪费 |
|---|---|---|---|
| 1 | `~/.config/fuyu-heavy/remote.json` + `scripts/heavy/remote-lock.ps1` | 只有单一池 `worktrees: 3`（`wt/1..3`），所有任务（含 2 秒 `node --test`）都抢这 3 个带 15 GB Rust `target` 的目录 | 1 个 `mq:verify` 占满 3/3，其余所有会话的 `test:changed` 全部阻塞，而 `winrel` 此时还空着 **36.3 GB 内存**和大量 CPU |
| 2 | `scripts/heavy/queue.mjs` | `slotCount = Math.floor(cpus / 5)` → 20 线程 `winrel` 仅 4 个扁平槽位，不区分「10 核 release 编译」和「1 核 eslint」，且不检查 `os.freemem()` | 小任务和重编译平权争槽；若并发两个重任务又缺乏内存水位保护 |
| 3 | `scripts/mq/verify.mjs` | 无条件并发跑 `verify` + `regression --jobs 3` + `exe` + `ci`；既不看 `previous.sha..sha` 是否碰了 Rust/UI，又在 20 核 `winrel`（`browserCap = 10`）上硬编码 `--jobs 3` | 仅改文档/脚本也白跑 5 分钟 `build:exe` + 6 分钟 135 页回归；回归页只用 3/10 浏览器配额 |
| 4 | `scripts/heavy/remote.mjs` + `scripts/heavy/gate.mjs` | Mac 一刀切禁止所有测试走本地（除非用户手加 `FUYU_HEAVY_LOCAL_TESTS=1`），哪怕 Mac 空闲且只需 3 秒单测 | 固定付出 15~30 秒的快照 + SSH + 推送 + PowerShell 启动开销，排队时放大到 2~4 分钟 |
| 5 | `scripts/mq/verify.mjs` + `scripts/heavy/remote-job.ps1` | ① 单 `../Fuyu-verify` 串行锁，后来的老提交不会搭车；② 远程 `remote-job.ps1` 先占住 `wt` 锁再等 `heavy` 队列（双重占锁）；③ PS1 拼接带 BOM 每次报两条无效错误 | 队列互相拖慢、日志脏污 |

---

## 二、全网调研：业界如何做本地/远程混合与资源感知调度

| 实践方向 | 代表项目 / 机制 | 核心做法 | 对浮屿的直接启发 |
|---|---|---|---|
| **CPU + 内存加权令牌桶（而非扁平槽位）** | **Bazel `ResourceManager`**（`--local_cpu_resources`、`--local_ram_resources=HOST_RAM*.70`） | `--jobs` 只控并发数、不防 OOM；真正准入由每个 Action 声明的 `(cpu, ram)` 成本从宿主机配额池扣减，留出 25–30% 给 OS/IDE | `scripts/heavy/queue.mjs` 从「固定 `slots = 4`」升级为 `(cpuTokens, ramGB)` 双维配额 + 实时 `os.freemem()` 硬底线 |
| **Rust 并发与链接内存封顶** | **Cargo `CARGO_BUILD_JOBS` + `sccache`** | `rustc` + 链接器按并行单元线性吃内存，必须按分配到的 CPU 核数动态设 `CARGO_BUILD_JOBS`；跨 worktree 共享编译缓存靠 `sccache` 而非共用 `target/` 目录 | `winrel` 的 `wt/1..3` 保留各自独立 `target/`（已由 F69 证明安全），可进一步按资源配额动态调 `CARGO_BUILD_JOBS`（独享 10、共享 6）；后续可评估本机 `sccache` 跨 3 个 worktree 共享 crate 缓存 |
| **Apple Silicon 异构核与内核内存压力门控** | **macOS `taskpolicy` + `sysctl kern.memorystatus_vm_pressure_level`** | `taskpolicy -b` / `-c background` 将进程严格锁在 E-cores（能效核）并限 I/O，不动 P-cores；`kern.memorystatus_vm_pressure_level` 返回 `1`（正常）/ `2`（警告）/ `4`（严重），Chromium 等大型应用靠此信号决定是否收缩后台任务 | Mac 侧本地快车道**绝不静态放行**，每次派发前实时读 `sysctl kern.memorystatus_vm_pressure_level`（仅 `== 1` 放行）+ `os.loadavg()[0]`，并用 `taskpolicy -b` 启动，彻底杜绝 Mac 卡顿或触发 Jetsam |
| **按变更范围裁剪 + 耗时均衡分片** | **Buildkite Test Engine / Playwright `--shard` / 浮屿已有 `scripts/ci/scope.mjs`** | 不对未改动的子系统重跑全量；回归/E2E 测试按历史耗时均分并行 worker，让单次验证落在稳定 SLA 内 | 浮屿已有 `scripts/ci/scope.mjs` 和 `tests/regression/timings.json`，直接复用到 `mq:verify` 做增量沿用，并把 20 核 `winrel` 的回归页并发从 `3` 提到 `6` |
| **本地/远程混合路由（Hybrid Offloading）** | **Bazel Dynamic Execution / Chromium Siso** | 小而快的动作本地直跑省网络往返，重动作走远程大算力池；本地负载高时自动退让给远程 | 浮屿不需要竞速双跑（浪费算力），只需**按任务分级 + 实时水位单向路由**：轻量 JS 在 Mac 健康时走本地 E-cores，Mac 忙或重任务直接走 `winrel` 对应池 |

---

## 三、目标架构：双机资源感知智能调度

```mermaid
flowchart TD
    CMD["pnpm heavy / test:changed / mq:verify"] --> CLS["1. 任务分级器 classifyJob()"]
    CLS -->|"Tier 1: rust-heavy<br/>(cargo / build:exe / 含 Rust 的 verify)"| W_RUST["winrel Rust 重池 wt/1..3<br/>(保留独立 src/desktop/tauri/target)"]
    CLS -->|"Tier 2: regression-heavy<br/>(全量回归 / >6 页)"| W_LIGHT["winrel 轻池 wt-light/1..4<br/>(无 target，~250MB/份)"]
    CLS -->|"Tier 3: js-light<br/>(eslint / ≤20 个 node --test / 单包 tsc)"| GATE{"Mac 实时健康门控<br/>pressure==1 && load1m<5.0<br/>&& 本地轻槽 < 2 ?"}
    GATE -->|"健康（空闲）"| MAC_E["Mac 本地能效核执行<br/>taskpolicy -b (6 E-cores)<br/>2~8 秒出结果"]
    GATE -->|"繁忙 / 内存压力≥2"| W_LIGHT
    CLS -->|"Tier 4: small-regression (1~6 页)"| W_LIGHT

    W_RUST --> SCHED["winrel 加权资源调度器<br/>预算: 18 CPU / 48 GB RAM<br/>实时 os.freemem() ≥ 8 GB 底线"]
    W_LIGHT --> SCHED
```

### 3.1 任务资源画像与配额（双机统一模型）

| 任务级别 | 典型命令 | 声明成本 `(cpu, ramGB)` | 默认目标机 | 并发与隔离策略 |
|---|---|---|---|---|
| **`rust-release`** | `pnpm build:exe`、`tauri build` | `(8, 6)` | 仅 `winrel` 重池 `wt/1..3` | 按可用预算动态设 `CARGO_BUILD_JOBS`（6~10），进程优先级 `BelowNormal` |
| **`rust-dev`** | `cargo test/check/clippy`、含 Rust 的 `pnpm verify` | `(6, 4)` | 仅 `winrel` 重池 `wt/1..3` | 同一 `wt` 内按 lane 互斥，不同 `wt` 可并发；受内存底线保护 |
| **`regression`** | `pnpm test:regression` | `(1.5 × jobs, 0.8 × jobs)` | `winrel` 轻池 `wt-light/1..4` | `want` 按机器核数自适应（`winrel` 全量用 `6`，`test:changed` 按页数上限 `4`），根据空闲预算动态伸缩授予 `jobs` |
| **`js-light`** | `eslint`、≤ 20 文件 `node --test`、`tsc -p tests/tsconfig.json`、纯 JS 的 `test:changed` | `(2, 1.5)` | **优先 Mac E-cores（健康时）**；Mac 忙/内存警告时走 `winrel` 轻池 | Mac 侧最多 2 并发且强制 `taskpolicy -b`；`winrel` 轻池可与 `mq:verify` 同时跑 3~4 个 |

### 3.2 `winrel`（20 线程 / 64 GB / 1.4 TB）并发算账

在 `winrel` 保留 **2 线程 + 16 GB 内存**给 Windows 系统与用户日常软件后，可分配预算为 **`18 CPU` + `48 GB RAM`**（加硬底线：`os.freemem() < 8 GB` 时暂停放行新重任务）：

- **场景 A（平时多会话提交前 `test:changed`）**：4 个会话同时跑 JS 单测 + ESLint = `4 × 2 = 8 CPU`、`6 GB RAM`，4 个同时进 `wt-light/1..4` **零排队**，30 秒内全完。
- **场景 B（正在跑完整 `mq:verify` 时，另有 3 个会话跑 `test:changed`）**：
  - `verify`（6 CPU, 4 GB）→ `wt/1`
  - `regression --jobs 4`（6 CPU, 3.2 GB）→ `wt-light/1`
  - 若需 `exe` 则先等 `verify` 完或按剩余预算占 6 CPU → `wt/2`
  - 同时 `wt-light/2..4` 仍可直接接纳 **2~3 个轻量 `test:changed`**（各 2 CPU, 1.5 GB），不再出现「所有会话干等 10 分钟」！
- **场景 C（仅改文档/脚本/纯前端的 `mq:verify`）**：
  - `previous.sha..sha` 未改 Rust → **跳过 `build:exe`**（省 4~6 分钟 + 1 个重池）
  - 未改 UI/回归 → **跳过 `regression`**（省 5~8 分钟 + 1 个轻池）
  - `mq:verify` 总耗时从 ~10 分钟降到 **~1~2 分钟**！

### 3.3 Mac（M4 10 核 / 24 GB）安全护栏

吸取 2026-12-04 负载冲到 109 的教训，Mac 本地快车道设 **四道硬护栏**，任一不满足立即转 `winrel`：

1. **命令白名单**：只放行 `js-light`（`eslint`、`node --test` 文件数 ≤ 20、单包 `tsc`、`check:*`、以及 0 Rust + 0 回归页的 `test:changed`）。Rust 编译、全量 `pnpm check`、回归页浏览器**永不自动落 Mac**。
2. **内核内存压力门控**：调用 `sysctl -n kern.memorystatus_vm_pressure_level`，**仅等于 `1`（Normal）时放行**；一旦为 `2`（Warning）或 `4`（Critical），直接路由到 `winrel`。
3. **CPU 负载门控**：`os.loadavg()[0] < 5.0`（M4 10 核留足性能核余量）。
4. **能效核隔离与并发封顶**：所有 Mac 本地放行任务强制经 `/usr/sbin/taskpolicy -b` 启动（锁死在 6 个 E-cores + 低 I/O 优先级），且本机轻任务槽位最多 **2 个**，超过直接溢出到 `winrel` 轻池。

---

## 四、分阶段实施计划

每阶段独立提交、独立配 `tests/scripts/mq/` 与 `tests/scripts/heavy/` 单测，随时可经 `remote.json` 配置开关回退。

| 阶段 | 改动文件 | 收益 | 风险 |
|---|---|---|---|
| **Phase 1：`winrel` 双池扩容 + BOM 修复** | `scripts/heavy/remote.mjs`、`remote-job.ps1`、`remote-lock.ps1`、`remote.json` | 新增 `wt-light/1..4` 轻池与 `wt/1..3` 重池分离，7 路并发、零额外 Rust target 磁盘开销；修 BOM 报错 | 极低（可配回 `lightWorktrees: 0` 退回旧单池） |
| **Phase 2：加权 CPU + 内存资源调度器** | `scripts/heavy/queue.mjs`、`heavy.mjs`、`browsers.mjs`、`build-load.mjs` | 取代扁平 `slots = 4`，按 `(cpu, ramGB)` + 实时 `os.freemem()` 准入，动态调 `CARGO_BUILD_JOBS` 和回归页 `--jobs`（`winrel` 全量提至 6） | 低（保留 `FUYU_HEAVY_SLOTS` 环境变量覆盖） |
| **Phase 3：`mq:verify` 增量沿用 + 推一次 + 搭车** | `scripts/mq/verify.mjs`、`verifyLock.mjs`（复用 `scripts/ci/scope.mjs`） | 非 Rust/非 UI 改动自动沿用已验祖先的 `exe`/`regression`，总耗时 10 分钟 → 1~2 分钟；单次 `mq:verify` 只推一次 `sha`；排队旧提交自动搭车 | 低（加 `--full` 可强制全跑） |
| **Phase 4：Mac 能效核混合快车道（`mode: "hybrid"`）** | `scripts/heavy/mac-health.mjs`（新）、`scripts/heavy/heavy.mjs`、`scripts/heavy/gate.mjs`、`scripts/regression/test-changed.mjs` | Mac 空闲且内存压力为 1 时，轻量 JS/TS 测试 2~8 秒本地出结果；Mac 忙或压力 ≥ 2 时无缝转 `winrel` 轻池 | 低（`remote.json` 可随时切 `"mode": "remote-only"` 退回现行纯远程） |

---

## 五、需要你拍板的 3 个点

1. **是否启用 Phase 4（Mac 能效核混合快车道）？**
   - **选项 A（推荐）**：开启 `mode: "hybrid"`，仅在 `memorystatus_vm_pressure_level == 1` 且 `load1m < 5.0` 时把 ≤ 20 文件的轻量 JS 单测 / ESLint 用 `taskpolicy -b` 放 Mac 能效核跑（2~8 秒）；压力 ≥ 2 时自动转 `winrel`。
   - **选项 B**：保持 Mac 纯远程（`remote-only`），只做 Phase 1–3（`winrel` 双池 + 加权调度 + `mq:verify` 增量沿用与并发提速），光这三项就能解决 80% 以上的排队与耗时。
2. **`winrel` 池规模与内存底线**：重池 `3` 个（现有 `wt/1..3` 不动）+ 轻池 `4` 个（`wt-light/1..4`，占 ~1 GB / 1.4 TB），`winrel` 留 16 GB 安全内存（可用预算 48 GB / 18 线程），回归页全量并发从 `3` 提到 `6`。是否合适？
3. **`mq:verify` 增量沿用策略**：当 `previous.sha..sha` 按 `scripts/ci/scope.mjs` 判断未碰 Rust 时自动沿用上次已过的 `exe`，未碰 UI/前端时自动沿用 `regression`（并保留 `--full` 强制全跑、PR 合并前仍过 GitHub CI）。是否同意？

---

## 来源

- Bazel ResourceManager & Local Resources：[Bazel Command-Line Reference (`--local_cpu_resources` / `--local_ram_resources`)](https://bazel.build/reference/command-line-reference)、[Bazel Dynamic Execution](https://bazel.build/remote/dynamic)
- Cargo 并发与编译缓存：[Cargo Book — `CARGO_BUILD_JOBS`](https://doc.rust-lang.org/cargo/reference/config.html#buildjobs)、[mozilla/sccache](https://github.com/mozilla/sccache)
- Apple Silicon QoS 与内存压力：[Eclectic Light — `taskpolicy` & Apple Silicon QoS](https://eclecticlight.co/2025/09/10/command-tools-threads-and-qos/)、[macOS `taskpolicy(8)`](https://keith.github.io/xcode-man-pages/taskpolicy.8.html)、[Chromium macOS `memory_pressure` (`kern.memorystatus_vm_pressure_level`)](https://source.chromium.org/chromium/chromium/src/+/main:base/memory/memory_pressure_monitor_mac.cc)
- 测试分片与均衡：[Playwright Sharding](https://playwright.dev/docs/test-sharding)、[Buildkite Test Engine](https://buildkite.com/platform/test-engine/)
- 仓内前置调研：[mac-zero-local-build.md](../macos/mac-zero-local-build.md)（2026-12-04）
