# 常驻调度守护进程（`scripts/orchestrator/`）

按 F72 调研方案（`docs/research/agent/autonomous-dev-pipeline.md`，issue #1624）第四节 4.1 与第五节 P1-1、P1-2 实现的第一版确定性调度控制面。业务需求真相保持在 GitHub Issues 与 `docs/tasks/`，运行状态统一落在本地 SQLite（WAL 模式，使用 Node 22+ 原生 `node:sqlite`，零外部依赖）。

## 模块结构

| 文件 | 职责 |
|---|---|
| `scripts/orchestrator/db.mjs` | 打开 WAL 模式 SQLite，初始化 `tasks`、`leases`、`runs`、`telemetry_events` 四张表，提供 `BEGIN IMMEDIATE` 事务与基础读写 |
| `scripts/orchestrator/lease.mjs` | 原子租约抢占（`UNIQUE(task_id)` + 事务防双抢）、`scope` 路径前缀互斥检查、心跳续租、过期租约与崩溃 PID 回收、3 次连续失败熔断与 429 冷却不计失败 |
| `scripts/orchestrator/runner.mjs` | 解析 `agy usage --json` 双池（`gemini` / `3p`）额度并做 20% 水位路由、封装 `agy -p --output-format stream-json --print-timeout <分钟>` 无头执行器、NDJSON 事件流心跳、分级静默超时与进程树回收 |
| `scripts/orchestrator/claims.mjs` | 只读扫描 `origin/main` 与未合入的 `origin/land/*` 分支上的 `status: 进行中` 任务，防止跨机重复派发尚在 PR 中认领的任务 |
| `scripts/orchestrator/scheduler.mjs` | 复用 `scripts/tasks/` 从 `docs/tasks/` 同步任务、自动推断平台与任务类型（含外部账号/额外软件 `needs_user` 过滤）、跳过父任务 / `needs: user` / 本地与远程 PR 已认领 / 未完依赖 / 真机任务、驱动单轮 `--dry-run` 或执行循环 |
| `scripts/orchestrator/cli.mjs` | 命令行入口：`sync`、`usage`、`status`、`reap`、`run [--dry-run] [--once] [--hours N]` |

## 状态机与安全约束

1. **防双抢与防撞文件**：`acquireLease` 在 SQLite `BEGIN IMMEDIATE` 事务内校验任务状态、冷却时间、熔断阈值、槽位占用以及 `scope` 路径前缀冲突后才插入 `leases` 行；并发调用严格只有一个成功。
2. **故障恢复与熔断**：
   - 每轮调度先执行 `reapStaleLeases`：租约到期按 `timeout` 回收并按 `2m → 10m → 30m` 退避重入队；`worker_pid` 已退出按 `crash` 立即回收重入队。
   - 同一任务连续失败 3 次进入 `blocked`（触发 `circuit_breaker_tripped` 事件），不再自动派发。
   - `quota_exhausted`（429 / 额度耗尽）只设置冷却时间，**不增加**任务失败次数；`permission_denied` / `WAITING` 转 `needs_human`，不盲目重试。
3. **默认干跑防误触**：`cli.mjs run` 默认处于 `--dry-run`（仅选任务、读额度、写 SQLite 与 NDJSON 日志，不拉起 `agy`、不改 git），需显式传 `--execute` 才进入真实无头执行。第一版仅做干跑验证，不注册开机服务、不改 Orca 自动化。

## 常用命令

```bash
node scripts/orchestrator/cli.mjs sync
node scripts/orchestrator/cli.mjs usage
node scripts/orchestrator/cli.mjs status
node scripts/orchestrator/cli.mjs run --dry-run --once
node scripts/orchestrator/cli.mjs run --dry-run --hours 1 --interval-sec 60 --log src/desktop/tauri/target/orchestrator/dry-run.ndjson --stop-file src/desktop/tauri/target/orchestrator/dry-run.stop
```
