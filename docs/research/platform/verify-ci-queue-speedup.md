---
status: implemented
last_reviewed: 2026-12-09
---

# 多会话验证与 CI 合入队列极速优化方案

> 2026-12-09 已按用户拍板落地 P0-1（`.github/workflows/ci.yml` + `scripts/ci/scope.mjs`）、P0-2（`scripts/mq/github.mjs` + `verifyCi.mjs` + `land.mjs` Draft PR 复用绿勾）、P0-3（`scripts/mq/verifyLock.mjs` + `verifyScope.mjs` + `verify.mjs` 合批优先与失败二分提示）及 P1（`ci.yml` `frontend` 迁 `ubuntu-latest` 实测 6m04s → 3m24s 全绿、`regression` 保留 `windows-latest` 避免缺中文字体并加 `--jobs 2` 并发提速、`rust` / `rust-macos` 接入 `cargo-nextest`、`scripts/regression/run-regression.mjs` 补齐 Linux Chrome 发现）。

> 日期：2026-12-09。问题：多 AI 会话并行开发时，`pnpm mq:verify` + GitHub Actions CI 串行排队极慢（5 个会话同时收尾可堵 30–60 分钟）；双机智能调度（Mac + `winrel`）已上线，如何彻底打通上层验证锁、云端 CI 冗余与合并队列，把端到端合入速度拉到极限。范围：本仓库 2026-12-09 现场实测（最近 25 次 CI 事件分布与单 job 耗时、`scripts/mq/`、`scripts/ci/scope.mjs`、`.github/workflows/ci.yml`、`main protection` ruleset）、全网调研（GitHub Actions Concurrency & Merge Queue 官方文档、Bors-NG、Mergify Two-Step CI & Batching、Graphite Stack-Aware Queue、Uber SubmitQueue、Trunk Merge Queue、Rust `cargo-nextest` / `lld` / `sccache`）。相关文档：[hybrid-mac-win-task-scheduling.md](hybrid-mac-win-task-scheduling.md)、[verify.md](../../architecture/workflow/verify.md)、[rust-build.md](../../architecture/workflow/rust-build.md)。

## 结论与核心建议

**现在「排队太慢」的根因不是本地机器算力不够——恰恰相反，`winrel`（20 线程 / 64 GB，7 个并发副本）和 Mac 能效核在堵车时基本是空着的。真正把吞吐锁死的是上层验证与 CI 链路里的 4 重人为放大：**

1. **无裁剪的 FULL CI 泛滥（最大浪费源）**：[scope.mjs](/scripts/ci/scope.mjs) 对所有 `push` 事件（含 `try/**` 和 `main`）直接返回 `fullCiScope()`。最近 25 次 CI 里有 **17 次是不分青红皂白的全量 CI**（9 次 `try/*` + 8 次 `push: main`，连合并 README 贡献者头像 PR #1856 都在 `main` 上跑了一整遍 `rust-macos` + 3 组浏览器回归！），直接吃光 GitHub Free 账户仅有 **5 个并发槽位**的 `macos-latest` runner，把整个团队卡在 `queued`。
2. **同一批代码跑 3–4 遍完整检查**：本地 `winrel` 跑一遍全套 `verify + regression + exe`（~6.5 分钟）→ 强推 `try/` 跑一遍云端全量 Try CI（10–18 分钟）→ `mq:land` 开 PR **从头再跑一遍 PR CI**（6–10 分钟）→ 合入 `main` 后 `push: main` **再跑一遍无裁剪 FULL CI**（~7.5 分钟）。
3. **单锁串行且旧→新不合批**：5 个会话依次提交 `C1 → C2 → C3 → C4 → C5` 并分别执行 `mq:verify <自己sha>` 时，锁只允许「新包旧搭车」，不允许「队列里堆了 `C2..C5` 时下一棒直接跳到 `C5` 合批验一次」，导致串行重跑 5 轮。
4. **持锁空等云端**：`winrel` 6 分多钟就跑完了，但 `mq:verify` 仍攥着 `.git/fuyu-verify.lock` 死等 GitHub `rust-macos` 排队十几分钟，后续所有会话连 `winrel` 都用不上。

### 推荐提速组合拳（按投入产出比排序）

| 优先级 | 方案 | 解决的痛点 | 预期提速效果 | 改动成本 |
|---|---|---|---|---|
| **P0-1** | **给 `try/**` 和 `push: main` 补路径裁剪（或停掉 PR 合并后的重复 `push: main` 全量 CI）** | 改前端/文档/README 也去抢稀缺的 `macos-latest` runner | 砍掉 **60%–80%** 的 `rust-macos` 抢占与排队；纯前端/文档 CI 降到 **2–6 分钟** | 极低（改 `ci.yml` + `scope.mjs`） |
| **P0-2** | **消除「Try CI + PR CI」双重等待：Draft PR 替代 `try/`（或跳过 Try CI 直接开 PR 验唯一一次）** | 同一批提交先等 10–18m Try CI，开 PR 再等 7–10m PR CI | **单批合入总耗时直接砍半**（20–30m → **7–11m**），且零二次推送 | 低（改 `mq:verify` / `mq:land`） |
| **P0-3** | **`mq:verify` 排队自动合批（Coalescing）+ 失败二分（Bisection）** | 5 个会话按旧→新串行跑 5 轮 | 5 个并发会话从 **5 轮变 1 轮**（吞吐 **3×–5×**），队列越忙省得越多 | 中（改 `verifyLock.mjs` / `verify.mjs`） |
| **P1-1** | **CI `frontend` 与 `regression` 评估迁到 `ubuntu-latest`** | `windows-latest` NTFS 小文件与进程启动慢 2×–3×，且 `winrel` 已在真 Windows 验过 | 云端单轮 `frontend` / `regression` 从 **6m → 2–2.5m** | 低–中（需先实测快照 0 差异） |
| **P1-2** | **Rust CI 三件套：`cargo-nextest` + `lld-link` + `winrel` 本机 `sccache`** | 仓库无 `.cargo/config.toml`，默认 `link.exe` + 串行 `cargo test`；`winrel` 3 个 `wt` 不共享缓存 | Rust 编译与测试耗时再降 **30%–50%** | 低（配 `.cargo/config.toml` + `ci.yml`） |
| **P2** | **拆开本地验证锁与云端 CI 等待（双阶段流水线）** | `winrel` 跑完后仍攥锁空等云端 | 配合 Draft PR 独立分支，彻底消除本地算力空转 | 中 |

### 端到端速度对比（5 个会话同时收尾场景）

| 场景 | 现状 | 落地 **P0 全套** 后 | 落地 **P0 + P1** 后 |
|---|---|---|---|
| **单个前端/UI 会话收尾合入** | 18–28 分钟（`winrel` 6.5m + Try FULL CI 10–18m + PR CI 6.5m） | **6–8 分钟**（`winrel` 增量 + Draft PR 裁剪 CI 并行，秒 ready 合并） | **2.5–4 分钟** |
| **单个含 Rust/macOS 会话收尾合入** | 22–32 分钟 | **8–12 分钟**（只跑 1 次 PR CI，`macos-latest` 不再被无关提交堵车） | **4–7 分钟** |
| **5 个会话同时收尾合入** | **40–65 分钟**（旧→新串行 5 轮 + 云端互堵） | **8–13 分钟**（合批 1 轮验证 + 1 轮 Draft PR CI，全员放行） | **4–8 分钟** |

---

## 一、现状实测账本：时间到底去哪了

### 1.1 2026-12-09 现场 CI 数据（真实采样）

统计 `TixXin/Fuyu` 最近 25 次 `CI` workflow run（2026-12-09 07:10 采样）：

| 触发来源 | 次数（近 25 次） | 是否走 `scope.mjs` 裁剪 | 问题 |
|---|---:|---|---|
| `push (try/*)` | **9** | **否（强制 FULL CI）** | 每次 `mq:verify` 无论改什么都强跑 7 个 job 含 `rust-macos` |
| `push (main)` | **8** | **否（强制 FULL CI）** | 每个 PR 合入后又重跑一遍 FULL CI；连 README 头像 PR #1856 都在抢 `rust-macos` |
| `pull_request (land/*)` | **6** | 是 | 与刚跑完的 `try/*` 完全重复，无法复用检查结果 |
| `pull_request (automation/readme-contributors)` | 2 | 是（44 秒完） | PR 只要 44 秒，但合入 `main` 后立刻触发 447 秒的 FULL CI！ |

最近 10 次成功 CI 中各 job 的排队时间与执行时间实测：

| Job | Runner | 平均排队 | 最长排队 | 平均执行 | 最长执行 | 关键观察 |
|---|---|---:|---:|---:|---:|---|
| `rust-macos` | `macos-latest` | **92s** | **376s**（现场已达 **>600s**） | **351s** | **468s** | **最大木桶短板**：排队 + 执行单 job 可超 **15–18 分钟** |
| `regression (1/3)` | `windows-latest` | 4s | 16s | **374s** | 409s | 纯浏览器回归单分片超 6 分钟 |
| `frontend` | `windows-latest` | 4s | 10s | **364s** | 423s | `pnpm check` 294s + `pnpm build` 35s |
| `rust` | `windows-latest` | 5s | 20s | **344s** | 385s | `rust-cache` 61s + `cargo test` 221s + `clippy` 46s |
| `regression (2/3)` / `(3/3)` | `windows-latest` | 5–9s | 45s | 323–343s | 369s | 同样受 Windows Runner I/O 拖累 |
| `docs` | `ubuntu-latest` | 4s | 4s | **16s** | 18s | Linux Runner 极快 |

### 1.2 现状堵车链路图

```mermaid
flowchart TD
    subgraph W["当前 5 会话串行 + 4 重重复 CI（总耗时 40–65 分钟）"]
        C1["会话 1: mq:verify C1"] --> L["单锁 .git/fuyu-verify.lock"]
        C2["会话 2..5: mq:verify C2..C5<br/>（旧→新不能搭车，全部干等！）"] -. "排队 15–50m" .-> L
        L --> WR["winrel 双池跑 6.5m ✓<br/>（跑完后机器空转！）"]
        L --> TRY["推唯一 try/ 分支 → GitHub FULL CI<br/>（不做 scope 裁剪，卡 rust-macos 15m）"]
        TRY --> LAND["mq:land 开 land/ PR"]
        LAND --> PRCI["GitHub PR CI 从头重跑（6–10m）"]
        PRCI --> MERGE["合入 main"]
        MERGE --> MAINCI["push: main 再跑一遍 FULL CI（7.5m）<br/>反过来把下一批的 macos-latest 堵死！"]
    end
```

### 1.3 仓库硬约束核查（Ruleset）

实查 `TixXin/Fuyu`（**公开仓库 `isPrivate: false`**）的 `main protection` ruleset（ID `26831958`）：
- 要求通过 PR 合入（0 approving review，允许 merge / squash / rebase）；
- 要求 status check `check` 通过，且开启 **`strict_required_status_checks_policy: true`**（合入前分支必须包含最新 `main`）。

这意味着：**只要 PR 上有绿色的 `check` 且包含最新 `main`，即可秒合**——规则并不要求先跑 `try/`，也不要求 `push: main` 必须再跑一遍全量 CI。

---

## 二、全网调研：业界如何把合并队列与 CI 吞吐拉满

AI 编程代理（多会话并发提代码）让提交密度提升数倍后，业界（GitHub、Mergify、Graphite、Uber、Trunk、Bors-NG）已经形成非常成熟的工程共识：

| 机制 / 来源 | 核心做法 | 对浮屿的直接落地映射 |
|---|---|---|
| **合批 + 失败二分（Batching & Bisection）**<br/>Bors-NG / Mergify / Trunk | 把队列里积压的 $N$ 个提交合成 1 批只跑 1 轮 CI；全过一起合入；失败时二分定位坏提交（$\mathcal{O}(E \log N)$），剔除坏提交放行好提交 | 浮屿多会话全在**同一条线性 `main` 上连续提交**，天然比多分支 PR 更容易合批：锁释放时直接选 waiters 里最新的公共后代 `C_max` 跑 1 轮，前面 `C1..C_{max-1}` 全员搭车；失败再二分 |
| **两步 CI（Two-Step CI）与去重**<br/>Mergify / GitHub Docs | Step 1（开发期）只跑轻量快检；Step 2（合入前）只跑**唯一一次**重型 CI；明确禁止同一批改动在 `push` 和 `pull_request` 上跑两遍 | 浮屿已有 Step 1（`pnpm test:changed` 走双机混合调度）；Step 2 把「`try/` CI + `land/` PR CI」合并为**唯一一次 Draft PR CI**，通过后 `gh pr ready` 复用绿勾直接合入 |
| **栈感知合并队列（Stack-Aware Queue）**<br/>Graphite | 对连续依赖的提交栈，不在中间节点重复触发完整 CI，而是针对栈顶原子验证并一次快进合入 | 浮屿本机 `main` 上多个未推提交本质就是一条 commit stack；合批验过栈顶后，一次 `mq:land --upto <栈顶>` 整批合入，免去 5 个 PR 反复触发 `Update behind PRs` 导致 PR CI 重跑 |
| **GitHub Actions 并发上限与路径裁剪**<br/>GitHub Docs | Free 计划全账户总并发 **20**，其中 **macOS 并发上限仅 5**（跨所有仓库与 workflow 共享），高峰期排队严重；必须用路径过滤避免无关改动消耗稀缺 runner | 立刻给 `try/**` 和 `push: main` 补上 `scope.mjs` diff 裁剪，并大幅削减 `push: main` 的无谓重跑，把 5 个 macOS 并发位留给真正改了 macOS Rust 的提交 |
| **Rust CI 提速生态**<br/>`cargo-nextest` / `lld` / `sccache` / `rust-cache` | `cargo-nextest` 按单测函数级并发 + 失败自动重试；Windows 用 `lld-link` 取代 `link.exe`；多 worktree 间用本地 `sccache` 共享 crate 编译产物（避免共用 `target/` 引发锁与 mtime 冲突） | `ci.yml` 接入 `cargo-nextest`；新增 `.cargo/config.toml` 为 Windows 启用 `lld-link`；`winrel` 本机配 `sccache` 让 `wt/1..3` 共享编译缓存 |
| **公开仓自托管 Runner 安全红线**<br/>GitHub Self-Hosted Runner Security Docs | GitHub 官方明确警示：**不要把持久化 Self-Hosted Runner 挂到 Public Repo**，否则任意外部 Fork PR 可在你的宿主机执行任意代码、窃取凭据与内网横向渗透 | **绝不把家里 Mac 或 `winrel` 直接注册成 `TixXin/Fuyu` 的 GitHub Runner**；继续保持私有 SSH `pnpm heavy` 通道只跑本机可信代码，外部 PR 留在 GitHub-hosted runner |

> **为什么不迁到 GitHub Native Merge Queue？**
> GitHub 官方文档明确指出：`Merge limits` **不会**把多个 PR 合并成一次 `merge_group` CI 构建，每个 PR 仍各自跑自己的 `merge_group` CI。而浮屿本地多会话共享 `main` 的线性栈，在自研 `scripts/mq/` 做「本地合批 + Draft PR 唯一 CI」既省掉 `merge_group` 二次排队，又真正把 $N$ 次 CI 压成 1 次。

---

## 三、目标架构与分层实施方案

```mermaid
flowchart TD
    subgraph NEW["优化后：合批 + Draft PR 零重复 CI（5 会话总耗时 4–13 分钟）"]
        A["会话 1..5 连续提交 C1..C5<br/>各自调用 mq:verify"] --> Q["Coalescing 合批锁<br/>自动折叠为最新后代 C5（1 轮！）"]
        Q -->|"并行启动"| W["winrel 增量验证<br/>（未改 Rust/UI 自动跳过 exe/regression）<br/>+ sccache 共享缓存 · 1–5m"]
        Q -->|"并行启动"| DPR["直推 land/ 开 Draft PR<br/>（走 scope.mjs 裁剪，前端不跑 rust-macos）<br/>· 2.5–6m"]
        W --> OK{"全部通过？"}
        DPR --> OK
        OK -->|"通过"| READY["gh pr ready + auto-merge<br/>（复用原绿勾，0 二次 CI，秒合！）"]
        OK -->|"失败且含多提交"| BISECT["自动二分定位坏提交<br/>放行好提交，仅退回坏提交"]
        READY --> POST["合入 main<br/>（不再触发无裁剪 FULL CI 抢占 macos runner）"]
    end
```

### P0-1：修掉 `push` 无裁剪 FULL CI（立竿见影，当天可上）

1. **`try/**` 走 `scope.mjs` 裁剪**：
   - 在 [.github/workflows/ci.yml](/.github/workflows/ci.yml) 的 `scope` job 中，当 `EVENT == push` 且 `GITHUB_REF` 为 `refs/heads/try/*` 时，用 `gh api "repos/$GITHUB_REPOSITORY/compare/main...$GITHUB_SHA" --jq '.files[] | .filename, (.previous_filename // empty)'`（或 `git diff --name-only origin/main...HEAD`）拿到真实改动文件，传给 [scripts/ci/scope.mjs](/scripts/ci/scope.mjs)。
   - `scope.mjs` 放行 `event === "push"` 时使用传入的 `files`（仅当 `files` 为空或超限时才退回 `fullCiScope()`）。
   - **效果**：改 UI / 脚本 / 文档时，`try/` 再也不触发 `rust` 和 `rust-macos`！
2. **治理 `push: main` 的无谓 FULL CI**：
   - 选项 A（保守）：`push: main` 按 `compare/${{ github.event.before }}...${{ github.sha }}` 走 `scope.mjs` 裁剪——至少合并 README 头像（PR #1856）或前端改动时不再抢 `rust-macos`。
   - 选项 B（推荐，极致释放配额）：既然 `main` 受 ruleset 强制要求「基于最新 `main` 跑过 `check` 才能合入 PR」，`push: main` 只在**非 PR 合并（如管理员强推）或每日定时 schedule** 跑全量；常规 PR 合入后不再重跑一整套 CI。单这一步立减 **32%** 的 GitHub Actions 负载和一半以上的 `rust-macos` 冲突！

### P0-2：Draft PR 替代 `try/` 分支，彻底消灭「Try CI + PR CI」双重等待

- **现状痛点**：`mq:verify` 推 `try/<host>-main` 跑完 10 分钟 CI → `mq:land` 推 `land/<host>-main` 开 PR 又跑 10 分钟一模一样的 CI。
- **核心改动**：
  - `mq:verify` 直接把要验证的提交推到本机 `land/` 分支，自动创建（或更新）一个 **Draft PR**（`gh pr create --draft`），由这个 Draft PR 触发带 `scope` 裁剪的唯一一次 `pull_request` CI，同时与 `winrel` 远程验证并行执行。
  - 两者都绿后，用户或会话执行 `mq:land --yes --upto <sha> --body <文件>` 时，只需更新 PR 标题/正文 → `gh pr ready` → 开启 `auto-merge`。
  - **关键机制验证**：GitHub 上把 Draft PR 转为 Ready for review（`ready_for_review`）**不会重新触发 `pull_request` 默认 types（`opened`/`synchronize`/`reopened`）的 CI**，已经通过的 `check` 状态直接生效，满足 ruleset 立即秒合！
  - （如果本地又提交了新 commit、需要多带一段，再推一次更新分支即可，仍然只跑一次 CI。）
- **备选轻量版（如果暂时想保留 `try/`）**：在 `mq:verify` 里把 `ci` 改为默认不跑（或仅在改了 `isMacosRustInput` 时才跑 `ci`），因为 Windows 全套验证已经在 `winrel` 100% 覆盖；`mq:land` 开 PR 后直接等那唯一一次 PR CI 自动合入。省事程度最高，改动不到 30 行。

### P0-3：`mq:verify` 合批队列（Coalescing）+ 失败二分（Bisection）

改造 [scripts/mq/verifyLock.mjs](/scripts/mq/verifyLock.mjs) 与 [scripts/mq/verify.mjs](/scripts/mq/verify.mjs)：

1. **登记等待者**：每个排队等锁的 `mq:verify` 在 `.git/fuyu-verify-waiters/<pid>.json` 写入 `{ pid, sha, since }`（退出时清理，读时过滤死进程）。
2. **最新后代优先（Coalesce to Tip）**：当旧持锁者释放锁时，队列中所有活着的等待者不再随机或按先来后到验旧提交，而是检查是否存在某个等待者的 `sha_tip` 是自己 `sha` 的后代（`isAncestor(mySha, sha_tip)`）：
   - 只有处于**最前沿的 `sha_tip`** 去抢锁开跑；
   - 其余所有祖先提交自动保持等待，并在 `sha_tip` 拿到锁后自动进入**搭车模式（piggyback）**——`sha_tip` 一次通过，前面所有会话同时收到成功返回，直接由最新会话一笔 `mq:land --upto <sha_tip>` 整批带走！
3. **可选防抖窗口（10–15 秒）**：多个会话经常在同一分钟内扎堆收尾；释放锁后等 10 秒看有没有新 commit 进 waiters 再发车，进一步提高合批率。
4. **失败二分回退（Bisection）**：当一批包含 $k > 1$ 个未验提交的 `sha_tip` 验证失败时，`mq:verify` 打印/自动切到中点提交 $C_{\lfloor k/2 \rfloor}$ 验证，最多 $\lceil \log_2 k \rceil$ 轮定位坏提交，不让一个坏提交拖垮整批好提交。

### P1-1：云端 CI `frontend` & `regression` 迁移至 `ubuntu-latest`（单轮砍半）

- **依据**：`windows-latest` 跑 `frontend` 需 6 分钟、`regression` 每片 5.5–6.2 分钟；Linux Runner 文件 I/O 和进程派生快 2×–3×，且消耗配额倍率低一半。同时所有提交在推前已经过 `winrel`（真实 Windows）全套 `verify` + `regression` + `build:exe`。
- **实施前必做核对**：
  1. 在 `ubuntu-latest` 试跑一次 `pnpm check` 和 `pnpm test:regression`（开临时分支验证）；
  2. 核对两件事：① 是否有单测依赖 Windows 路径/PowerShell（若有，仅把那几个脚本测试留在 20 秒的 `win-scripts` job，其余全部上 Linux）；② 浏览器回归页 DOM 快照与文字对比度检查在 Linux Chrome 下是否 100% 与 Windows 一致（`verify.md` 注明回归页比对 DOM 结构且固定 Windows UA，大概率一致，但需实测确认）。

### P1-2：Rust 编译与测试加速（`cargo-nextest` + `lld-link` + `winrel` 本机 `sccache`）

1. **新增 `.cargo/config.toml`（Windows 用 `lld-link`）**：
   - 当前仓库没有 `.cargo/config.toml`，Windows 链接阶段默认走较慢的 MSVC `link.exe`。启用 `lld-link`（或 `rust-lld`）可显著缩短 `cargo test` / `build:exe` 的链接时间。
2. **CI 的 `rust` 与 `rust-macos` 接入 `cargo-nextest`**：
   - 通过 `taiki-e/install-action@nextest` 几秒装好预编译二进制，用 `cargo nextest run --workspace --retries 2` 替代 `cargo test`（doc tests 单独跑 `cargo test --doc`），并发度大幅提升且自带偶发失败重试。
   - **顺手查一次为什么 `rust-macos` 要跑 228 秒**：`ci.yml` 中 `rust-macos` 既跑 `cargo test` 又跑 `cargo clippy --all-targets`，两次编译目标略有差异会触发额外编译；配合 `Swatinem/rust-cache` + `nextest` 可明显压缩。
3. **`winrel` 本机启用 `sccache`**：
   - `winrel` 上 `wt/1..3` 为了隔离 `.cargo-lock` 各自维护独立 `src/desktop/tauri/target`，互不共享编译缓存。在 `winrel` 安装 `sccache` 并指向本机 NVMe 磁盘目录（如 `C:/fuyu-runner/sccache-cache`，上限 30 GB），3 个 worktree 切换分支时编译 crate 直接命中缓存，不再各自重复编。

### P2：双阶段锁分离与高并发演进边界

- **本地锁与云端等待解耦**：当 `mq:verify` 用 Draft PR 替代单一 `try/` 分支后，本地验证锁只需锁住本地准备阶段（或直接交由 `winrel` 的 `heavy` 双池调度器管资源，不再需要全局排他锁阻塞不同提交），云端 CI 等待完全不占任何本地锁。
- **不建议做的事（避坑清单）**：
  - ❌ **不要把家用 Mac / `winrel` 直接注册为公开仓 `TixXin/Fuyu` 的 GitHub Self-Hosted Runner**（严重 Fork PR 任意代码执行风险）。
  - ❌ **不要引入 GitHub Native Merge Queue 来替代本地合批**（它不会合并 `merge_group` CI 构建，反而比本地栈合批多一轮云端排队）。

---

## 四、建议的分阶段落地顺序

| 阶段 | 包含内容 | 改动范围 | 预计工时 | 收益 |
|---|---|---|---|---|
| **阶段 1（立即见效）** | **P0-1**（`try/**` 与 `push: main` 走 scope 裁剪 / 去重）+ **P0-3**（`mq:verify` 合批队列 Coalescing） | `.github/workflows/ci.yml`、`scripts/ci/scope.mjs`、`scripts/mq/verifyLock.mjs`、`scripts/mq/verify.mjs` + 单测 | 半天内 | 堵车现象立消，5 会话总耗时从 40–65m 压到 ~12–15m |
| **阶段 2（砍半单批延迟）** | **P0-2**（Draft PR 替代 `try/` 或默认去掉冗余 Try CI） | `scripts/mq/verify.mjs`、`verifyCi.mjs`、`land.mjs` + 单测 | 半天 | 消灭「Try CI + PR CI」重复等两遍，单批耗时再砍半 |
| **阶段 3（榨干单轮速度）** | **P1-1**（Linux CI 试跑迁移）+ **P1-2**（`nextest` + `lld-link` + `winrel` `sccache`） | `.github/workflows/ci.yml`、`.cargo/config.toml`、`winrel` 配置 | 半天–1 天 | 单轮 CI 压到 2.5–5 分钟，双机本地编译进一步加速 |

---

## 五、需要你拍板的 4 个决策点

1. **P0-1 对 `push: main` 的处理**：
   - **选项 A（推荐）**：常规 PR 合入 `main` 后**不再重跑全量 CI**（PR 合入前已通过 `strict_required_status_checks_policy` 的 `check`），仅保留每日定时全量回归 + 手动触发；`try/**` 则走 `scope.mjs` 精确裁剪。
   - **选项 B（保守）**：保留 `push: main` CI，但改为按本次合入的 diff 走 `scope.mjs` 裁剪（至少 README/前端不再抢 `rust-macos`）。
2. **P0-2 怎么消灭「Try CI + PR CI」双重等待**：
   - **选项 A（最丝滑，推荐）**：`mq:verify` 直接推 `land/` 分支开 **Draft PR**，与 `winrel` 并行跑完唯一一次 CI；`mq:land` 直接 `gh pr ready` + `auto-merge` 复用绿勾秒合。
   - **选项 B（最简单）**：`mq:verify` 默认只跑 `winrel` 本地验证（不跑 Try CI，仅在改了 macOS Rust 时可选提醒或本地 Mac 跑 `cargo check`），全过后直接 `mq:land` 开 PR 跑那唯一一次 PR CI 并自动合入。
3. **P0-3 合批后如果失败，要不要自动二分？**
   - **选项 A（推荐）**：第一版先做「队列自动折叠到最新后代 + 搭车复用」，失败时先提示可疑提交区间与建议二分命令（低复杂度、0 误操作风险）；后续再决定是否自动跑二分。
   - **选项 B**：一步到位在 `mq:verify` 里内置自动二分回退。
4. **P1-1 是否愿意试跑把 CI 的 `frontend` / `regression` 迁到 `ubuntu-latest`？**（我会先在独立分支实测验证 Windows 专属单测拆分与回归页快照 0 差异，确认无误再切。）

---

## 来源

- GitHub Docs — [Usage limits, billing, and administration (Actions concurrency limits)](https://docs.github.com/en/actions/reference/limits)（查询日期：2026-12-09：Free 计划总并发 20、macOS 并发上限 5）
- GitHub Docs — [Self-hosted runners security (Public repositories warning)](https://docs.github.com/en/actions/concepts/runners/self-hosted-runners)（查询日期：2026-12-09）
- GitHub Docs — [Managing a merge queue](https://docs.github.com/en/repositories/configuring-branches-and-merges-in-your-repository/configuring-pull-request-merges/managing-a-merge-queue)（查询日期：2026-12-09：说明 Merge limits 不合并 `merge_group` CI 构建）
- Bors-NG — [The Not Rocket Science Rule / Batching & Bisection](https://bors.tech/essay/2017/02/02/pitch/)
- Mergify Docs — [Two-Step CI](https://docs.mergify.com/merge-queue/two-step/)、[Batches & Speculative Checks](https://docs.mergify.com/merge-queue/batches/)
- Rust CI 生态 — [cargo-nextest](https://nexte.st/)、[mozilla/sccache](https://github.com/mozilla/sccache)、[Swatinem/rust-cache](https://github.com/Swatinem/rust-cache)
- 仓内前置调研与流程文档 — [hybrid-mac-win-task-scheduling.md](hybrid-mac-win-task-scheduling.md)、[verify.md](../../architecture/workflow/verify.md)、[rust-build.md](../../architecture/workflow/rust-build.md)
