# 任务认领和两台机器

[开发与合入流程](../workflow.md) 的细则：认领任务时怎么区分会话和机器，Mac 和 Windows 两份本地 `main` 怎么配合，以及不报错的平台差异。任务的字段和流程在 [docs/tasks/README.md](../../tasks/README.md)。

## 任务认领

- `pnpm task:claim <编号> --as <会话名> --scope <目录/,文件>`：先 `git fetch origin main`，本地或 `origin/main` 上已经有人认领就拒绝；默认只改任务文件、不单独提交，随第一个功能提交一起带上（加 `--commit` 保留只含任务文件的单独提交）。
- 认领记 `owner`（会话名）和 `host`（机器名，和 land 分支名里的一样）。会话名和机器名都对上才算「你的」，所以两台机器上同名的会话不会把对方的任务当成自己的（#153）。旧任务文件里的 `lane` 字段照样能读，但不算任何人的。
- 机器名只在 `scripts/mq/machine-name.mjs` 里算，第一次用到时记进本地 git 配置 `fuyu.machine`，以后照用，不跟着网络或改电脑名变（F47：Mac 没设固定 HostName 时，`os.hostname()` 会随网络换名字）。第一次的取值：Mac 上是 `scutil --get LocalHostName`，其他系统是 `os.hostname()`，取第一段、转小写、最多 24 个字符。看当前的值用 `git config fuyu.machine`，要换名字就改它。
- 这台机器用过的旧名字记成别名：`git config --local --add fuyu.machineAlias <旧名字>`，可以有多个。任务的 `host` 等于本机名或任一别名都算本机；`pnpm mq:wait` 不写 PR 号时，在本机名和别名的 land 分支里取最新的那个 PR。别名只在本机有用，不进仓库；换了机器名（包括重新 clone 后名字和以前不一样）就把旧名字加成别名。
- 另一台还没提交的认领和新编号存在 `.git/fuyu-peer-claims.json`：任务被对方认领了就拒绝，`--scope` 重叠会提醒，`pnpm tasks id` 不会挑到对方占着的号。Mac 上 `task:claim`、`tasks id`、`tasks add` 前后各和对方交换一次；Windows 连不到 Mac，看到的最多晚一轮（约 10 分钟），所以仍可能撞上，撞了会报出来。对方不在线时照样放行，会说一句没核对。
- 认领后 24 小时任务文件没有新的交接或提交，就算失效（`pnpm tasks stale`），别人可以先发消息再 `--takeover` 接手。做得久的任务停下时 `pnpm tasks note` 留交接，也就续上了。
- `pnpm tasks done <编号> --commit "<提交标题>"`：本地 `main` 上有别的会话的提交，所以要明确写这次功能提交的标题（或已有的提交号）。
- 查 GitHub issue：`pnpm issue <编号…>` 打印正文、全部回复和对应的任务；不带编号是列表 `pnpm issue [--untracked] [--all|--closed] [--limit N]`，每行带对应任务和状态，`--untracked` 只列还没建任务的。都能加 `--json`。脚本在 `scripts/issues/`，走 `gh`（没有 `--help`）。

## 两台机器

Mac 和 Windows 各有一份本地 `main`，**默认各自独立推 PR，通过 GitHub `origin/main` 汇合**（用户定）：哪台机器的会话做的提交，就留在本机 `main`，由本机推手或本机 `pnpm mq:autoland` 从各自的 `land/<用户名>/<机器名>-main` 分支推 PR，合入后各自 `pnpm mq:sync` 跟上 `origin/main`，不再默认跨机搬运提交。

- **各推各的，每台一个推手**：Mac 和 Windows 各自维护自己的 land 分支与验证锁，互不顶掉 PR；Windows 上跑 `pnpm mq:land` / `pnpm mq:autoland` 需要在已登录 `gh` 的交互式桌面会话或 `LogonType Interactive` 计划任务中执行（非交互式 SSH 无法解锁 Windows 凭据管理器里的 `gh` 令牌）。
- **两台协同靠任务认领与 `origin/main`**：新建任务编号用 `pnpm tasks id`（会查 `origin/main`、`origin/land/*`、`origin/try/*` 与 GitHub issue），认领写清 `--scope`，避免两台同时改同一批文件；要换机器接手时，先把当前进度推合入或通过 `pnpm tasks note` 写进任务文件并提交。
- **两边共用的代码**：在一台上改，land 前在本机做另一个平台的交叉检查（见 [rust-build.md](rust-build.md) 的交叉 clippy），CI 在两个系统上各跑一遍；另一台 `pnpm mq:sync` 后做真机验证。
- **交接不靠消息**：写进任务文件并提交，合入或同步后由另一台读。
- **可选的直连配对（`pnpm mq:peer`，F91）**：仅在明确把两台配对（Mac 主工作区写了 `git config fuyu.peer`）时生效，默认不配对。配对后 Mac 的 `mq:autoland`、`mq:sync`、`mq:wait` 会每轮同步并统一推 PR，另一台默认拒绝 `mq:land` / `mq:autoland`（Mac 长时间不在线才加 `--peer-offline`），且两台共有的 `refs/remotes/peer/*` 提交不可 amend/rebase/reset（被 `reference-transaction` / `pre-rebase` 钩子拦下，仅用户要求改写时走 `pnpm mq:peer-rewrite`）。

### 一轮 `mq:peer` 做什么

1. 看对方的 `main`；两边一样就只交换认领，安静退出。连不上也只打一行，下一轮再试。提交冲突或传不过去时也先交换认领。两台认领了同一个任务会叫醒推手，让两边商量由谁做。
2. 取到 `refs/remotes/peer/main`，在仓库内部和本机的合并；普通推送（不强推）放进对方的 `refs/remotes/peer/main`，顺带把较新的 `origin/main` 也给它，所以一批合入后 Windows 不用登录 GitHub 就显示领先 0、落后 0。
3. 两边各自让本地 `main` 跟上，做法和 `mq:sync` 一样：绕开没提交的文件，挡住了就只有那一边不动，下一轮再跟。中途有新提交就从头再来，最多三次。
4. 两边的提交冲突时两边都不动，打印冲突的文件、两边的提交和认领的任务，叫醒推手。处理见 [troubleshooting.md](troubleshooting.md)「两台机器同步不上」。

对方来的提交和本机的一样：照走受保护路径的审查、批次上限和 `mq:verify`。`land-alert.json` 在时照样同步，只是不推。

**配对**：在 Mac 的主工作区写 `git config fuyu.peer <ssh 主机>:<仓库目录>`（目录用正斜杠，写成网址、指向 GitHub 这类公开托管或和 `origin` 相同的都会被拒绝）；没写就什么都不做。第一次那边的脚本还没有这个功能时，按提示在那台跑一次 `git merge --ff-only peer/main`。只想暂停，在 Mac 上 `git config --unset fuyu.peer`，Mac 照常推 PR，恢复时再写回去。

### 解除配对

以后不再互相同步时，两台都做，不然 Windows 一直当自己是跟随的一方、不让推 PR，对方的旧认领也会继续挡人：

1. Mac 上 `git config --unset fuyu.peer`。
2. 两台各跑 `git for-each-ref --format="delete %(refname)" refs/remotes/peer | git update-ref --stdin`。
3. 两台各删 `.git/fuyu-peer-claims.json`。

**给另一台机器的提示词**：要做的事、实测清单先写进任务文件或 issue 并提交（合入 `origin/main` 后另一台直接 `pnpm mq:sync` 获取），提示词只写三样，不重复任务里的内容：

```text
先 pnpm mq:sync 确认本地 main 已包含 <提交号>（配过对时也可等或请 Mac 跑 pnpm mq:peer）。
加载 fuyu-task，pnpm tasks show <编号> 读全文和交接（带 issue 的再 pnpm issue <N>）。
这次要做：<一两句>。做完提交到本机 main（由本机推手或 mq:autoland 推 PR），结果写回 <任务文件的备注 / issue #N 的回复>。
```

**不报错的平台差异**，在一台上正常、到另一台或 CI 上才出问题：

- 测试按 `\n` 匹配仓库文件的内容时，先把 `\r\n` 换成 `\n`：Windows CI 检出来是 CRLF（388adf2b）。
- 测试在临时仓库里提交（包括被测代码自己跑的 `rebase`、`merge`），要在临时仓库里设 `user.name`、`user.email`：Mac 的 git 能从主机名猜出身份，Windows CI 猜不出来（24d98155）。
- 会话里或 `!` 跑的命令没有终端，`gh secret set` 读不到输入，静默存成空值；要请用户在真终端里粘贴。
- 有几个测试文件带 `skip: process.platform !== "win32"`，Mac 上 `pnpm test` 全绿不代表它们跑过，要提前看用 `mq:try`（[land.md](land.md)「提前看 CI」）。
- Mac 上 Claude Code 会话里的 `grep` 是包了一层的 ugrep，复杂正则报 `exceeds complexity limits`；改用 `rg` 或 `/usr/bin/grep`。

**每台机器各有一份、不进 git 的东西**：

| 东西 | 在哪 | 说明 |
|---|---|---|
| updater 签名私钥 | `~/.tauri/fuyu/`，两台都有 | [updater.md](../../features/updater.md)「签名密钥」 |
| 第 2 版市场的签名私钥 | 只在 Windows | [market-ops.md](../plugins/market-ops.md)「旧私钥位置」 |
| 机器名和别名 | 本地 git 配置 `fuyu.machine`、`fuyu.machineAlias` | 上一节 |
| 另一台机器的地址 | 本地 git 配置 `fuyu.peer`，只有发起同步的 Mac 有 | 上面「配对」 |
| `gh` 登录 | 每台各 `gh auth login` 一次 | land、`pnpm issue` 都靠它 |
| Claude 的项目记忆、`~/.claude/rules`、用户目录下的 skill | `~/.claude/` | 只在本机生效；属于项目的规则写进 `AGENTS.md` 或 `.claude/skills/` |
| 预览面板的启动配置 | `.claude/launch.json`（`.gitignore` 排除） | |
| 开发版数据目录 | 每台各一份正式数据的副本 | [dev-and-release.md](dev-and-release.md) |
| 重任务队列 | `~/.cache/fuyu-heavy/` | [rust-build.md](rust-build.md) |
