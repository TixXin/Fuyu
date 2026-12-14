---
status: active
last_reviewed: 2026-12-10
---

# 开发与合入流程

代理会话怎样在本地开发、攒提交、合入 `main`。必须遵守的几条在 [AGENTS.md](../../AGENTS.md)「Git 与协作」。这份只留主线和索引，细则按主题分在 [workflow/](workflow/) 下，用到哪份读哪份，不用都读。

## 现在怎么做

1. **所有会话都在主工作区、本地 `main` 上工作。** 用户的 `pnpm tauri dev` 也在这里，改动马上就能看到。不开 worktree，不切分支（切分支会冲掉别的会话正在改的文件）。会让开发版编不过的大改在独立克隆里做再搬回（[workflow/shared-workspace.md](workflow/shared-workspace.md)「在独立克隆里做大改」）。worktree 的例外只有两个 detached worktree：发版目录 `../Fuyu-release`，停在 `origin/main` 上，只用来改版本号和跑 `pnpm release`，这样本地 `main` 上没推的提交和别人没提交的文件都不挡发版、也不会混进去（2026-11-15 起，用户定）；验证目录 `../Fuyu-verify`，推 PR 前在本地 `main` 的某个固定提交上跑验证（见 [workflow/verify.md](workflow/verify.md)，2026-11-20 起，用户定）。
2. **只提交自己的文件**：`git add <具体文件>` 或 `git commit -- <文件>`，不用 `git add -A` / `git add .`，别的会话还没提交的改动不要带上。`scripts/githooks/pre-commit` 把关：在 `main` 上不带文件名的 `git commit`（含 `-a`）会被拒绝，合并、cherry-pick、rebase 过程中的提交除外；确实要提交整个暂存区时设 `FUYU_COMMIT_WHOLE_INDEX=1`。同一个文件里还有别的会话的改动时用 `pnpm mq:commit-part` 只带自己的那几处（见 [workflow/shared-workspace.md](workflow/shared-workspace.md)「同一个文件里只提交自己的改动」），不手写 `GIT_INDEX_FILE`。两个会话不要同时改同一个文件：认领任务时写 `--scope`，`pnpm tasks conflicts` 能查出和别人声明的范围重叠的文件。
3. **只有推手推 PR**（用户定）。开发过程中每次提交前只跑 `pnpm test:changed`（改到的文件连同行数、`tsc`、Rust 的 clippy 一起查，见 [workflow/verify.md](workflow/verify.md)），不跑全量检查和构建（根 `AGENTS.md`「验证」）。干活的会话提交后报提交号就停下，不验证、不 land；每台一个推手整批推，平时由定时任务 `pnpm mq:autoland` 代劳，常规改动 `--unverified` 靠 PR 的 CI 把关，改了 Rust 或受保护路径才先 `pnpm mq:verify`（[workflow/land.md](workflow/land.md)「谁来推：每台一个推手」）。用户明确说先不推的除外。

   本地 `main` 是一条线，一个提交在 CI 上卡住，后面的全进不去；合入的 PR 卡住超过半小时，照 [workflow/land.md](workflow/land.md)「先合入前面的提交」截一刀。
4. land 之后在前台 `pnpm mq:wait`，等到出结果再结束回合：CI 的 `check` 通过、GitHub 合入后，它把本地 `main` 跟上 `origin/main`。PR 合入才算完成，CI 没过、冲突都不算。

## 细则在哪

| 要做的事 | 读哪份 | 里面的节 |
|---|---|---|
| 谁来推、推 PR、等合入、先合前面的提交、紧急修复、提前看 CI、写 PR 正文 | [workflow/land.md](workflow/land.md) | 「谁来推：每台一个推手」「`pnpm mq:land` 做了什么」「先合入前面的提交」「紧急修复」「提前看 CI」「PR 的标题和正文」「改写已推送的提交」 |
| 每次推 PR 的用时、故障和改进记录（推手每推一次记一行） | [workflow/land-log.md](workflow/land-log.md) | 全文 |
| 推前验证、提交前的定向测试、回归页和快照 | [workflow/verify.md](workflow/verify.md) | 「验证」 |
| 热点文件、没提交的文件、同一个文件里只提交自己的改动、在独立克隆里做大改 | [workflow/shared-workspace.md](workflow/shared-workspace.md) | 「没提交的文件」「同一个文件里只提交自己的改动」「在独立克隆里做大改」 |
| 侧栏置顶哪几个会话、活派给谁、什么时候归档 | [workflow/sidebar-sessions-plan.md](workflow/sidebar-sessions-plan.md) | 「置顶入口」「派活」「归档」 |
| 认领任务、机器名、两台机器怎么配合、平台差异 | [workflow/tasks-and-machines.md](workflow/tasks-and-machines.md) | 「任务认领」「两台机器」 |
| 合别人的 PR、借鉴上游的 PR | [workflow/external-pr.md](workflow/external-pr.md) | 「外部 PR」「上游的 PR」 |
| Rust 构建目录、重任务排队、转到 Windows 跑、会话数 | [workflow/rust-build.md](workflow/rust-build.md) | 「Rust 构建」 |
| 门禁钩子怎么拦、怎么加一行、怎么关 | [workflow/gate.md](workflow/gate.md) | 「门禁钩子」 |
| 开发版和正式版同时开、Mac 开发版签名、谁让谁 | [workflow/dev-and-release.md](workflow/dev-and-release.md) | 「开发版和正式版同时开」 |
| 开发版启动、land、同步、CI 出问题 | [workflow/troubleshooting.md](workflow/troubleshooting.md) | 「排障」 |
| v0.3.17-beta.4 发版为什么用了 2 小时：时间轴、暴露的问题、已修和待修的整改、提速方案 | [workflow/release-retro-v0.3.17-beta.4.md](workflow/release-retro-v0.3.17-beta.4.md) | 「端到端时间轴与耗时拆解」「本次暴露的问题」「整改措施」「提速与流程优化」 |
| 常驻调度守护进程（`scripts/orchestrator/`）怎么抢租约、回收崩溃 | [workflow/orchestrator.md](workflow/orchestrator.md) | 全文 |
| 为什么不用 lane、旧机器怎么迁（历史，平时不用读） | [history/lanes.md](history/lanes.md) | 「为什么不再用 lane」「从 lane 迁过来」 |

别处写的「workflow.md 某节」，节名都没变，按上表找文件。新内容加进对应的那一份；哪份都不合适时在 `workflow/` 下新建一份，并在这张表里加一行。
