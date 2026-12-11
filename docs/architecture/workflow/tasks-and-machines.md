# 任务认领和两台机器

[开发与合入流程](../workflow.md) 的细则：认领任务时怎么区分会话和机器，Mac 和 Windows 两份本地 `main` 怎么配合，以及不报错的平台差异。任务的字段和流程在 [docs/tasks/README.md](../../tasks/README.md)。

## 任务认领

- `pnpm task:claim <编号> --as <会话名> --scope <目录/,文件>`：先 `git fetch origin main`，本地或 `origin/main` 上已经有人认领就拒绝；默认只改任务文件、不单独提交，随第一个功能提交一起带上（加 `--commit` 保留只含任务文件的单独提交）。
- 认领记 `owner`（会话名）和 `host`（机器名，和 land 分支名里的一样）。会话名和机器名都对上才算「你的」，所以两台机器上同名的会话不会把对方的任务当成自己的（#153）。旧任务文件里的 `lane` 字段照样能读，但不算任何人的。
- 机器名只在 `scripts/mq/machine-name.mjs` 里算，第一次用到时记进本地 git 配置 `fuyu.machine`，以后照用，不跟着网络或改电脑名变（F47：Mac 没设固定 HostName 时，`os.hostname()` 会随网络换名字）。第一次的取值：Mac 上是 `scutil --get LocalHostName`，其他系统是 `os.hostname()`，取第一段、转小写、最多 24 个字符。看当前的值用 `git config fuyu.machine`，要换名字就改它。
- 这台机器用过的旧名字记成别名：`git config --local --add fuyu.machineAlias <旧名字>`，可以有多个。任务的 `host` 等于本机名或任一别名都算本机；`pnpm mq:wait` 不写 PR 号时，在本机名和别名的 land 分支里取最新的那个 PR。别名只在本机有用，不进仓库；换了机器名（包括重新 clone 后名字和以前不一样）就把旧名字加成别名。
- 认领后 24 小时任务文件没有新的交接或提交，就算失效（`pnpm tasks stale`），别人可以先发消息再 `--takeover` 接手。做得久的任务停下时 `pnpm tasks note` 留交接，也就续上了。
- `pnpm tasks done <编号> --commit "<提交标题>"`：本地 `main` 上有别的会话的提交，所以要明确写这次功能提交的标题（或已有的提交号）。
- 查 GitHub issue：`pnpm issue <编号…>` 打印正文、全部回复和对应的任务；不带编号是列表 `pnpm issue [--untracked] [--all|--closed] [--limit N]`，每行带对应任务和状态，`--untracked` 只列还没建任务的。都能加 `--json`。脚本在 `scripts/issues/`，走 `gh`（没有 `--help`）。

## 两台机器

Mac 和 Windows 各有一份本地 `main`，只通过 `origin/main` 看到对方：没提交的文件、本地没推的提交，另一台都看不到（F31）。

- **开工和合入**：每台机器开工前、land 前各 `pnpm mq:sync` 一次。一批合入之后，另一台同步了才看得到。
- **同一个任务不两台同时做**：要换机器，先在这台 `pnpm tasks note` 留交接并 land，合入后另一台同步了再接手（认领怎么区分机器见上一节）。
- **两边共用的代码**：在一台上改，land 前在本机做另一个平台的交叉检查（见 [rust-build.md](rust-build.md) 的交叉 clippy），CI 在两个系统上各跑一遍；另一台同步后做真机验证。
- **交接不靠消息**：写进任务文件，随提交合入，另一台同步后读。

**给另一台机器的提示词**：要做的事、实测清单先写进任务文件或 issue 并合入，提示词只写三样，不重复任务里的内容：

```text
先 pnpm mq:sync，确认本地 main 已经跟上 origin/main。
加载 fuyu-task，pnpm tasks show <编号> 读全文和交接（带 issue 的再 pnpm issue <N>）。
这次要做：<一两句>。结果写回 <任务文件的备注 / issue #N 的回复>。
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
| 第 2 版市场的签名私钥 | 只在 Windows | [market-ops.md](../plugins/market-ops.md)「插件签名私钥」 |
| 机器名和别名 | 本地 git 配置 `fuyu.machine`、`fuyu.machineAlias` | 上一节 |
| `gh` 登录 | 每台各 `gh auth login` 一次 | land、`pnpm issue` 都靠它 |
| Claude 的项目记忆、`~/.claude/rules`、用户目录下的 skill | `~/.claude/` | 只在本机生效；属于项目的规则写进 `AGENTS.md` 或 `.claude/skills/` |
| 预览面板的启动配置 | `.claude/launch.json`（`.gitignore` 排除） | |
| 开发版数据目录 | 每台各一份正式数据的副本 | [dev-and-release.md](dev-and-release.md) |
| 重任务队列 | `~/.cache/fuyu-heavy/` | [rust-build.md](rust-build.md) |
