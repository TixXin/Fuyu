---
name: fuyu-land
description: ALWAYS invoke BEFORE pushing a batch of local Fuyu main commits to GitHub as the machine's lander (pnpm mq:land, or pnpm mq:verify before a land), including a one-commit push, retrying a failed land, or cutting a stuck PR with --upto. Do NOT run pnpm mq:land without loading this skill first. Do NOT invoke for a working session that only commits and reports its commit id, for publishing a version (fuyu-release), or for merging someone else's PR (docs/architecture/workflow/external-pr.md). 触发：推、推一下、推 PR、推上去、合入、land、整批推、把这批推了、推手、PR 挂了、CI 挂了重推、先合前面的。
---

# 推 PR（推手）

做完的标准：PR 合入、本地 `main` 跟上 `origin/main`、这一批任务的 issue 都关了、做完的干活会话都归档了、`docs/architecture/workflow/land-log.md` 记了一行。**最容易漏的是记日志**：每推一次都记，挂了、白跑的也记，靠它才看得出推 PR 卡在哪。

规则本体在 `docs/architecture/workflow/land.md`「谁来推：每台一个推手」和 `docs/architecture/workflow/verify.md`，这里只写顺序和坑。

推手（置顶的 `[推手] 推 PR 与发版`）也负责**发版**：用户或总管说「发版」时加载 `fuyu-release` 照它做（用户定）。

## 平时是 `pnpm mq:autoland` 在推

每台机器由本机定时任务每 10 分钟跑一次 `pnpm mq:autoland`（Mac 用 launchd，Windows 用计划任务 `FuyuAutoland`），到了门槛就按下面的顺序自己推，推手会话不用盯着、也不用等别的会话报号（会话闲着醒不过来，等别人报号会一直卡住）。推手只在四种时候动手：

- **被报警叫醒**（消息来自 `[autoland]`，`~/.fuyu-dispatch/land-alert.json` 存在）：读报警里的 `kind`、`failed`、`log`，按「挂了怎么查」处理；处理完**删掉 `land-alert.json`**，不删的话 autoland 一直跳过、谁都推不了（报警里那批已经进了 `origin/main` 的，autoland 会自己清掉）。**手动推完每一批，顺手 `ls ~/.fuyu-dispatch/land-alert.json`**：手动推不经过 autoland，报警留着它就一直停。
- **受保护路径待审**（报警写「等推手审 diff」）：读 `git diff origin/main..<提交> -- <列出的路径>`，没问题就照下面的顺序手动 `mq:land`（它已经验过的话不用重验），再删报警文件。
- **两台机器同步不上**（消息来自 `[peer]`，`~/.fuyu-dispatch/peer-trouble.json` 存在）：照 `docs/architecture/workflow/troubleshooting.md`「两台机器同步不上」处理，只在 Mac 上解决一次；它不挡推 PR，文件不用手动删。
- **用户说「推」**：照下面的顺序手动推。

`pnpm mq:autoland --dry-run` 看它这一轮会做什么；`--uninstall` / `--install` 卸载和重装定时任务。Mac 上先看 `~/Library/LaunchAgents/com.tixxin.fuyu.autoland.plist` 还在不在：文件丢了任务仍在内存里跑，重启电脑后就停，重装一次即可。有开着的 `land/*/release-*` 发版 PR（或列不出 PR）时它这一轮什么都不做，发版期间不用卸；手动推也一样，发版 PR 开着时别推，推了会让它的预构建作废。

## 顺序

各台机器推本机自己做的提交：Mac 和 Windows 各自用本机的 `land/<用户名>/<机器名>-main` 分支推 PR，不跨机搬运（只有显式配了 `git config fuyu.peer` 互相同步时，才由配了地址的那台统一推；若在 Windows 上被 `mq:land` 提示由另一台推，说明仍残留旧配对，按 `docs/architecture/workflow/tasks-and-machines.md`「解除配对」清掉即可）。两台并行改代码时靠任务认领 `--scope` 和合入 `origin/main` 协调。

1. **开工就记时间**（`date`），日志要算从开始验证到合入的用时。
2. `pnpm mq:pending` 看这一批。`git diff --stat origin/main..<提交> -- .github scripts/mq scripts/heavy scripts/release scripts/gate scripts/githooks src/desktop/tauri '**/capabilities/**'` 判断要不要先验：这些路径有改动，或者要发版，就先 `pnpm mq:verify <提交>`，否则直接 `--unverified`。只改了 `src/fuyu/`（纯 Rust 新版）的也直接 `--unverified`：`mq:verify` 的几步都是旧版的。受保护路径先读 diff 再推（用户定）。
3. land 前看 `docs/architecture/plugins/v3-progress.md`「当前状态」那行加粗字，有「等某某修完」先问总管。
4. `mq:verify` 要 15–40 分钟：放后台跑并把输出写进文件，前台用 `until grep -q "EXIT " <日志>; do sleep 20; done` 等，Bash 单次上限是 10 分钟，到点再接着等，不结束回合（每结束一个回合都会叫醒派活的会话）。
5. 挂了按下一节查；修好后只重跑挂项（`--only <项,项>`，**逗号分隔**，写成空格会被当成第二个提交号而报错）。挂点修不了、PR 卡超过半小时，`--upto` 到挂点之前先合（land.md「先合入前面的提交」）。
6. `pnpm mq:land --yes [--unverified] --upto <提交> --body <scratchpad 里的正文文件>`，再在前台 `pnpm mq:wait`。正文写法见 land.md「PR 的标题和正文」；推手自己补的提交和跳过的检查写进「注意」。
7. 合入后：核对每个任务的 issue，作者写过完成回复的直接 `gh issue close`，没写的补一条再关；`mq:wait` 打的 `[labels]` 行就是这一批涉及的 issue。再用 `list_sessions` 找这一批提交的作者会话，做完的直接 `archive_session` 归档，不用问（用户定），条件见 `docs/architecture/workflow/sidebar-sessions-plan.md`「归档」。
   这一批里升了版本号的官方插件，跑 `pnpm plugin:publish-official --dry-run` 看要不要上架，做法见 `fuyu-release` 第 9 步。
8. 在 `docs/architecture/workflow/land-log.md` 表头下插一行（格式见那份文件），跟下一批一起提交。

## 挂了怎么查

- **本地过、CI 挂，先怀疑环境差异，别当偶发直接重跑。** winrel 的工作目录留着 `node_modules/.vite` 等缓存，CI 每次都是全新检出；CI 上同一页连挂两次就是真问题。回归页报 `0 checks` 或超时、一批里有搬目录或改构建配置的提交，先查 Vite 依赖扫描。
- **别用 `pnpm heavy -- …` 重跑来判断能不能推**：heavy 会把主工作区里别的会话没提交的改动一起带过去（输出写「含没提交的改动」），结果不算数。要在干净的提交上重跑，用 `mq:verify <提交> --only regression --pages <词…>`。
- 测试断言没跟上本批改动（权限枚举、`ci.yml` 的 job 列表这类）：推手直接补一个 `test:` 提交，正文写明补的是哪个提交，再用 SendMessage 告诉作者会话（land.md 规定）。
- `[heavy:remote] 超过 600 秒无输出` 是远程卡住，不是代码挂了，重跑那一项。
- `mq:verify` 的 ci 一步遇到 CI 被取消，会自己 `gh run rerun --failed` 一次接着等（日志「CI 被取消了…已重跑一次」），不用手动重跑；再被取消或混着真失败才报挂。再推一次同一个提交不会起新的 CI，只会接着用被取消的那次。
- 报 `PowerShell is broken on this machine, failing fast instead of waiting` 的是那台 Windows（远程或 CI runner）的 pwsh 起不来，不是代码挂了：日志里记成故障，那台恢复后重跑那一项。
- 本地 `cargo test` 里单个测试偶发失败、CI（nextest，每个测试单独一个进程）却过的，多半是测试之间共用全局状态：在日志里记下，交给作者修，不拦这一批。
- `mq:land` 的推前整合检查自己崩了（报 Node 的错，不是检查结果）：同一个提交的 CI 已经全绿时加 `--skip-postmerge`，正文「注意」里写明，日志里记成故障。

## 批次别太大

autoland 的门槛是最早的提交等了 1 小时或攒了 10 个；手动推也守这条线，不等别人催。一批里有搬目录、改构建配置这类大改动时，单独 `--upto` 先推它，再推后面的功能提交，挂了容易定位。
