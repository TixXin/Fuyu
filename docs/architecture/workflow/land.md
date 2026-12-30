# 合入：`pnpm mq:land`

[开发与合入流程](../workflow.md) 的细则：谁来推、推 PR 和等合入、先合前面的提交、紧急修复、提前看 CI、PR 正文怎么写、改写已推送的提交。推之前的验证见 [verify.md](verify.md)。

`main` 只通过在 GitHub 上合入 PR 移动。`scripts/githooks/pre-push` 拒绝直接推送 `main`；GitHub 的规则集也拒绝（管理员只能在 PR 上绕过），紧急时用 `gh pr merge --admin` 合 PR。`CLAUDE_CODE_MERGE_QUEUE_EMERGENCY_PUSH=1` 只放行本机钩子。

land 从 git 的 pre-push 钩子里跑检查，环境里带着 `GIT_DIR` 等变量。凡是在临时仓库里跑 git 的测试，开头都要去掉 `GIT_*` 变量，并确认 git 指向临时仓库（2026-11-12 一个测试因此把真实仓库改成了 `core.bare=true`）。

## 谁来推：每台一个推手

Mac 和 Windows 各自推本机做的 PR（用户定）：哪台机器上的会话做的提交，就在那台机器上由本机推手或本机 `pnpm mq:autoland` 用各自的 `land/<GitHub 用户名>/<机器名>-main` 分支推 PR，不再跨机搬运；合入后各自通过 `pnpm mq:sync` 跟上 `origin/main`。只有两台显式配了 `fuyu.peer` 互相同步时，才只由配了地址的那台统一推（另一台的 `mq:land`、`mq:autoland` 默认拒绝，例外加 `--peer-offline`，见 [tasks-and-machines.md](tasks-and-machines.md)「两台机器」）。

用户定：干活的会话只在本地 `main` 上提交（提交前不跑测试），报提交号就停下；每台机器只有一个推手整批推。推手由总管指定（写在总管手册 `~/.fuyu-dispatch/coordinator-handbook.md`），没指定时总管自己推。原因：一台机器只有一条 land 分支（F84）和一把验证锁，几个会话各自 land 会互相顶掉 PR、排队等验证，会话都卡在「等合入」上。

推手每攒到几个提交、或者有会话报了提交号就推一次：

1. `pnpm mq:sync`，再 `pnpm mq:pending` 看这一批有哪些提交。
2. 常规改动直接 `pnpm mq:land --yes --unverified --upto <这一批最后一个提交> --body <文件>`，靠 PR 的 CI 把关。这一批改了旧版（`src/desktop/tauri/`）的 Rust、Tauri 命令、窗口、托盘、注册表或受保护路径（`.github`、`scripts/mq|heavy|release|gate|githooks`、capabilities）时，先 `pnpm mq:verify <提交>`，过了再 land（不加 `--unverified`）；受保护路径的 PR 等总管读过 diff 再开自动合并。 两台机器都有新提交、中间有合并时，按时间最后的提交可能只在一边的线上：`--upto` 写 `HEAD`（autoland 自己会判断）。
3. `pnpm mq:wait` 在前台等合入（不放后台后结束回合）。CI 挂了：能当场修的修好提交后再推；修不了的按下一节 `--upto` 先把挂点之前的合进去，挂点找提交的作者会话修。
4. 合入后对每个任务的 issue：作者会话已经写过完成回复的，核对后 `gh issue close`；没写的补一条再关。最后跑 `pnpm progress`，「任务已完成、issue 还开着」里应该没有这一批的编号。

### 脚本自动推：`pnpm mq:autoland`

用户定（2026-12-10）：上面的固定步骤交给 `pnpm mq:autoland`，由本机定时任务每 10 分钟跑一次（12-10 从 30 分钟改短，受保护批次少等一轮），只有挂了或要审 diff 才叫人。推手会话（「[推手] 推 PR 与发版」）只处理报警和审受保护路径的 diff。每一轮：

要总管审的批次（定义在 `scripts/mq/autolandPlan.mjs` 的 `GATED`，外加 `src/desktop/tauri/` 里含 `#[host_service]` 的改动文件：手机远控和插件权限闸门）：autoland 先挂 `kind: manual` 的报警，照常验证但不推。推手把提交号发给总管，拿到上限后手动推，再删报警。

0. 先和另一台机器同步一轮（`mq:peer`，没配对就跳过），报警在不在都做；最多 2 分钟，做不完就先推；这一轮推的时候每 10 分钟再同步一次。冲突另写 `~/.fuyu-dispatch/peer-trouble.json` 并叫推手，不挡推 PR。
1. `~/.fuyu-dispatch/land-alert.json` 还在就什么都不推（报警没处理完不重复验证、不重复推）；例外：报警里的 `batch` 已经是 `origin/main` 的祖先（推手手动推了、或别的路径带进去了），报警过期，autoland 自己删掉它接着跑，不用等人（原因：推手手动推时漏删，曾让自动推停了一整晚）；本机已有 `mq:verify`、`mq:land` 或另一个 autoland 在跑（看 `.git` 里的锁文件）也退出。
   - **要按住自动推送，用 `pnpm mq:autoland --hold "<原因>" --hours <1–12>`**（不写 `--hours` 是 2 小时），不手写报警文件；可以推了用 `--resume`。挂着的是失败报警时两个命令都不动它。
   - 到期不会自动推（按住多半是在等复审），而是叫醒推手决定续期还是恢复，之后每 4 小时再提醒一次。手写的 `manual` 报警没有 `until`、也没有 `batch` 的，按写下后 4 小时到期算。
   - 同一个报警每小时只记一行日志，换了报警马上记。
2. 本地 `main` 领先 `origin/main` 的非合并提交里，最早的等了 60 分钟以上、或者攒到 10 个以上才动（`--max-age <分钟>`、`--max-commits <个数>` 可改），不到就安静退出。这一批碰了受保护路径或改了 `src/desktop/tauri`（要先验的批次）不等这两个门槛，下一轮就开始验：验证本身要 20–40 分钟，再攒只会更慢。
3. `v3-progress.md`「当前状态」的加粗行里有「等…修完」：不推，写一行 `selfcheck.log` 并发一个系统通知（同一批只通知一次）。
4. 常规改动：`mq:land --yes --unverified --upto <最新提交>`，正文按提交自动生成，再前台 `mq:wait`。改了 `src/desktop/tauri`：先 `mq:verify <提交>`，过了再推。碰了受保护路径（`.github`、`scripts/mq|heavy|release|gate|githooks`、capabilities）：开始验证时就走第 7 步的叫醒链路给推手发「请审 diff」（受保护文件清单、`git diff` 命令、开始时间、日志路径；不写报警文件），让人审和验证并行；验过也不推，再写 `kind: "review"` 报警，带 `startedAt`、`waitMinutes`、`verifyMinutes`，推手推完照抄进 land-log（「等待」写 `waitMinutes`，「用时」从 `startedAt` 算到合入）。
5. 合入后：`mq:wait` 列出的还开着的 issue，gh 当前账号写过完成回复的（含「已完成」「修好」或提交号）就 `gh issue close`，没写的只通知；往 [land-log.md](land-log.md) 表头下插一行，autoland 自己用 `git commit -- docs/architecture/workflow/land-log.md` 单独提交（只带这个文件），跟下一批一起推；只改 `land-log.md` 的提交不算「攒批」，不会自己触发下一批，否则每推一批都会再引出一批。手动推的人自己补这一行并提交。
6. 挂了或卡住（验证没过、推不上去、CI 挂、冲突、某一步超过时限）：不修、不重试，写 `~/.fuyu-dispatch/land-alert.json`（`at`、`kind`、`summary`、`pr`、`failed`、`batch`、`commits`、`log`、`file`）、`selfcheck.log` 一行和 land-log 一行故障（写明这一批到哪个提交），发系统通知，并叫醒推手会话。CI 挂了先不自动 `--upto` 截一刀，日志攒够了再定。
7. 叫醒推手（`scripts/mq/autolandWake.mjs`）先按会话 ID、再按名字各试一次，前一步成了就停；都没成就记下来下一轮再试，不马上推手机。`selfcheck.log` 写明走的哪一步、前面为什么没成（带 `claude` 输出里说明原因的那一句，邮箱和密钥去掉，最长 160 字）：
   1. **按会话 ID**：读 `~/.fuyu-dispatch/pusher.json` 的推手 `local_` ID。无头 `claude -p` 的 SendMessage 不认 `local_` ID，也找不到已释放进程的桌面会话（12-10 实测），所以先查 `~/.claude/sessions/*.json` 里 `hostSessionId` 等于这个 ID、进程还活着的那一项；没有就 `open claude://claude.ai/epitaxy/<ID>` 让 Claude 桌面 App 打开它（实测 5 秒内拉起进程，**会把 App 窗口切到推手会话**），最多等 45 秒，再让 `claude -p --model haiku --allowedTools SendMessage` 按注册表里的确切名字发报警全文。只在 Mac 上拉起。
   2. **按名字**：`claude -p --model haiku --allowedTools ListAgents,SendMessage` 找名字以 `[推手]` 开头的会话（`FUYU_AUTOLAND_PUSHER` 可改）发全文，只对有进程的会话有效。
   3. **没送到的下一轮重试**：消息记在 `~/.fuyu-dispatch/wake-state.json`（`scripts/mq/autolandPending.mjs`，坏了或读不出按没有处理），autoland 每一轮开头先重试，报警还在、这一轮提前返回时也试。报警处理了就不再发：报警文件删了、被换成别的报警（推手自己写的 `manual` 也算），或者这一批已经在 `origin/main`。推手自己按住的报警没有待发消息，不叫醒、不推手机。

   手机什么时候收到 Bark（`scripts/release/notify.mjs`，配置在 `~/.tauri/fuyu/bark.json`，`FUYU_BARK=0` 关掉）：

   | 情况 | Bark |
   |---|---|
   | `claude` 命令行登录失效（和桌面 App 不是同一份登录，App 里会话正常也可能失效） | 马上推一次「Claude 登录失效」，写明在这台机器的终端跑 `claude auth login`；不再按名字试。同一次失效后面再有几个报警都不推，`claude` 又能用了才清掉记录，待发的消息自动补发 |
   | 别的原因（额度用完、推手会话没开、超时） | 先不推；同一批连续至少 3 次、约 30 分钟都没送到，推一次「叫不醒推手」，正文是「打开「<pusher.json 的 title>」处理：<摘要>」和原因。同一批不重复推，后台接着重试 |
   | 重试送到了，或报警已处理 | 不推 |

   登录失效期间，以及推过「叫不醒推手」之后，重试不再打开 Claude 窗口，免得每 10 分钟抢一次焦点。请审 diff 的消息和贡献者每日任务的报警（`scripts/build/contributorsGuard.mjs`）走同一套。

   `FUYU_AUTOLAND_NO_WAKE=1` 跳过前两步，每个报警直接推一次 Bark。推手处理完删掉 `land-alert.json`，下一轮自动恢复。

**`pusher.json`**（不进仓库）：`{ "sessionId": "local_…", "title": "[推手] 推 PR 与发版", "updatedAt": "<ISO 时间>" }`，`sessionId` 是侧栏会话的 `local_` ID（`get_session self` 的 `sessionId`）。谁换新推手谁更新：新推手开张第一件事用自己的 ID 改写它（旧推手写交接时在交接文件里提醒），总管指定别的会话当推手时也一样。没有这个文件或 ID 不对，第 1 步失败，退到按名字，再不行就按上面的规则重试和推 Bark。

每一轮各步的输出在 `~/.fuyu-dispatch/autoland-logs/`。`--dry-run` 只打印这一轮会做什么（有锁或报警时照样往下判断）。`--install` 装定时任务：Mac 写 `~/Library/LaunchAgents/com.tixxin.fuyu.autoland.plist`（launchd 用户代理，输出到 `~/.fuyu-dispatch/autoland.out.log`），Windows 建计划任务 `FuyuAutoland`；`--uninstall` 去掉。定时任务里没有交互登录的环境：`gh` 要已登录，转 winrel 的 ssh 密钥不能要口令。

贡献者数据另有每日 04:30 的本机定时任务 `pnpm contributors:schedule`（Mac 为 `~/Library/LaunchAgents/com.tixxin.fuyu.contributors.plist`，Windows 为计划任务 `FuyuContributors`，输出写到 `~/.fuyu-dispatch/contributors.out.log`），有变化时提交到本地 `main`，由 autoland 随下一批推入，详见 [贡献者页](../../features/contributors.md)。

## `pnpm mq:land` 做了什么

land 会推送、开 PR 并开启自动合并，所以要写 `--yes` 才执行（2026-11-14 起，用户定）：不带参数或带 `--help` / `-h` 只显示用法；带了别的参数却没写 `--yes`，或写了不认识的参数，报错并显示用法，什么都不推。`node scripts/mq/mq.mjs` 不带命令、任何命令带 `--help` 也只显示用法。

1. `git fetch origin main`；本地还没包含 `origin/main` 时，在仓库内部把它合进来（`git merge-tree` 加 `git commit-tree`），把这个合并提交推上去；工作区、索引和本地 `main` 都不动，本地 `main` 等 PR 合入后由 `mq:wait` / `mq:sync` 跟上（F34、F58）。**用 merge，不用 rebase**：rebase 要求工作区干净，而且会改写别的会话已经看到的提交。**共用工作区里不跑普通的 `git merge`**（F58）：工作区有没提交的改动时，它先 `stash create` 存一份，合并失败就 `reset --hard` 再 `stash apply`；这一步撞上别的会话占着的 `index.lock`，改动就放不回来（2026-11-16 冲掉过 49 个文件，#688）。两边的提交真的冲突时什么都不动、停下，列出冲突的文件。
2. 把 `HEAD`（或 `--upto` 指定的提交）用 `--force-with-lease=refs/heads/<分支>:<期望旧提交>` 推到本机固定分支 `land/<GitHub 用户名>/<机器名>-<分支名>`（在 `main` 上就是 `…-main`，F84）；推送前先校验分支名必须是 `land/` 前缀且属于本账号本机，绝不强推 `main` 或他机分支。pre-push 钩子跑 `scripts/mq/land-check.mjs --light`：Claude 署名行、已完成任务的提交记录、只改文档或版本号时的轻量检查。工作区里没提交的文件不会被推上去，land 会提一句有几个。
3. 没有开着的 PR 就开一个，有就沿用并按本次 `--title` / `--body` 更新标题和正文（上一批还没合入时，新提交或 `--upto` 推到同一个分支和同一个 PR，触发 `ci.yml` 的 `concurrency` 自动取消该 PR 上排队/运行中的旧 CI，不再堆积被取代的 Mac runner 运行）；推完后重新确认开启自动合并（`--merge`，提交号不变），避免强推导致自动合并被 GitHub 关掉。新归档或标完成的任务会自动在 PR 正文末尾追加 `Closes #N`；要保留某个 issue 开着（例如等真机验证）时，在任务头部写 `keep-open: true`（或原因）或在 land 时传 `--keep-open <N,…>`（复用已有 PR 时也会移除正文里对应的 `Closes #N` 行）。
4. 看别的开着的 land PR（F59）：分支是本机的（历史遗留的 `-upto-`、别名主机或 `-only-` 分支；按整名比，不按前缀）、而且旧 PR 的提交都已经在新 head 里（旧 head 是新 head 的祖先，或者多出来的只有合并提交：`origin/main` 前进过时 land 推的是在仓库内部现做的合并，它不会进本地 `main`）的，`gh pr close --delete-branch` 关掉，新 PR 正文末尾写「取代 #N」。旧 PR 有新 PR 没有的提交、别的机器的、别的账号的都不动，只打印一行。
5. `--wait` 时在前台等合入，否则提示接着在前台跑 `pnpm mq:wait`。

合入用 merge commit，所以合完以后本地 `main` 一般能直接快进；land 之后又有了新提交时，`mq:wait` / `pnpm mq:sync` 先在仓库内部把 `origin/main` 合成一个提交（不改写本地提交），再快进到它。会改到的文件（rename 的两边都算）都没有没提交的改动时，用 `git merge --ff-only`：先写文件，最后才动 `main`；否则走下面的做法。动索引前先等别的进程放开 `index.lock`（最多约 30 秒，等不到就什么都不动、停下）。写文件出错时把已经写出的放回去，`main` 不动，退出码 1；放不回去或读不出来的文件会列出来。

`mq:sync`（`mq:wait` 合入后也调它）被工作区里别的会话没提交的文件挡住时，不再整个放弃（F51）：先在仓库内部合并，对挡路的每个文件拿「它没提交的内容、本地 `main` 的版本、合并后的版本」做三方合并（`git merge-file`）。全都合得上，就让本地 `main` 前进，没挡路的文件直接检出，挡路的文件写回「合并后的版本加上它没提交的改动」，`git diff` 里仍只看得到那个会话自己的改动。有一个合不上（和 `origin/main` 改了同一处、暂存区里有它、一边新增或删除了它）就什么都不动，列出文件和原因，`pnpm tasks dirty` 看归谁。写回时先写临时文件，再核对一次内容、改名替换；这期间又被改了、或被别的程序占着写不进去的，留着那个会话写的内容，别的文件照样合完。这时 `main` 已经前移，退出码 1，会列出没合上的文件和取回两个版本的 `git cat-file` 命令：先别提交它们，再跑一次 `pnpm mq:sync` 会接着合。

不在 `main` 上、在自己分支上的协作者也可以用 `pnpm mq:land`，做法一样。

## 先合入前面的提交：`pnpm mq:land --yes --upto <提交号>`

一批里后面的提交还没验完（或者在另一个平台上没过），想先把前面已经做完的合入时用（F51）。

**合入的 PR 卡住超过半小时**（CI 没过、等修复），负责合入的会话不等修好：`--upto` 到卡点之前最后一个验过的提交，先把前面的合进去，卡点和它之后的提交等修复后跟下一批走（2026-11-16 起，用户定）。卡着不动，后面报验的提交会一直往同一个 PR 里堆。

1. 提交号写本地 `main` 上的一个提交，带上到它为止、`origin/main` 上还没有的全部提交，**提交号不变**。前面别的会话的提交也会一起带上：本地 `main` 上的提交按规矩都是验过的。
2. 在仓库内部把这个提交和 `origin/main` 合起来（`git merge-tree`），与整批 land 共用锁并直接 `--force-with-lease` 推到本机固定分支 `land/<GitHub 用户名>/<机器名>-<分支名>`（F84）：已有开着的 PR 就更新同一个 PR 的标题和正文并重新确认开启自动合并（让 `ci.yml` 的 `concurrency` 自动取消旧 CI），没有就开一个。工作区和本地 `main` 都不动。等结果直接 `pnpm mq:wait`（也可以带 `<PR 号>`）。
3. 合入后这些提交就是 `origin/main` 历史的一部分，本地 `main` 合 `origin/main` 时没有重复的提交，不会冲突。

## 紧急修复：`pnpm mq:land --yes --only <提交号…> --urgent`

`--only` 把挑出的提交在 `origin/main` 上重新做一份（F36），提交号变了。本地原提交和 `origin/main` 上的副本 git 认不出是同一个，本地后来又改同一批文件时，合 `origin/main` 就 add/add 冲突；2026-11-15 这样分叉到领先 110、落后 105（#525）。所以从 F51 起 `--only` 要加 `--urgent` 才执行，只留给等不了前面提交的紧急修复；平时用 `--upto`。

叠不上时拒绝、不开 PR，列出冲突的文件和本地没带上、也改过这些文件的提交。合入后 `pnpm mq:pending` 和整批 PR 的正文不再列它（按改动内容比对）。

## 提前看 CI：`pnpm mq:try [--wait]`

大家都在 Mac 上验证，Windows 才有的问题（路径短名、计时秒数）要到 PR 的 CI 才暴露。`mq:try` 把本地 `main`（在仓库内部合上 `origin/main`）推到 `try/<GitHub 用户名>/<机器名>-<分支名>`，CI 在 `try/**` 的推送上照样跑全套检查，不开 PR，不会合入；同一台机器再推一次会取消上一轮。`--wait` 在前台等结果，拿到结果后删掉这个 try 分支（run 的记录还在，`gh run list --branch` 照样查得到）。不带 `--wait` 推的，跑完后 `pnpm mq:try --clean` 删：只删本机名或别名下、这次推送的 CI 已经跑完的 `try/` 分支，还在跑的、找不到 CI 记录的、别的机器的、手推的 `try/<名字>` 只列出来（F59）。会话完成准备 land 之前跑一次（F51），开发过程中不跑。

**这一批里有旧版（`src/desktop/tauri/`）的 Rust 改动时，land 前先在这里把 Windows 的 `rust` 跑过**，PR 正文附上这次 run 的链接（2026-11-16 起，用户定）；新加 `host_service`、Tauri 命令、窗口的尤其要做。Mac 本地的 Rust 测试和 Windows 交叉 clippy 都查不出 Windows 链接期、运行期的问题：11-16 两次 Rust 测试程序一启动就报 0xc0000139，是 `host_service` 的方法体碰了 `AppHandle`（见 [v3-services.md](../plugins/v3-services.md)），都到整批 PR 的 CI 才暴露，把整批卡住。`mq:try` 推的是整个本地 `main`，失败的不一定是自己的提交，看清失败的测试属于谁再报。run 的链接用 `gh run list --branch <try 分支> --limit 1 --json url -q '.[0].url'` 拿。

## PR 的标题和正文

标题用英文，默认取这一批里第一个提交的标题；一批里有几样东西时用 `--title "<英文总标题>"`。正文用中文，由会话写进 scratchpad 里的一个文件，用 `--body <文件>` 交给 land；land 在末尾加一条分隔线和「由 `pnpm mq:land` 从 `main` 开出」。PR 已经开着时，给了 `--body` 或 `--title` 就换成新的，没给就不动。

一批里有几样东西时，「改了什么」按功能分小节写，CI 没过时好找是哪一处。每段不手动折行。

```markdown
## 改了什么
- 用户或开发者能感知到的变化，一条一行

## 为什么
一两句：起因、bug 的现象、任务编号

## 验证
- `pnpm check` 通过（666 条）
- 实测：怎么做的、看到了什么

## 注意
契约变更、要手动做的事、没验证到的（没有就删掉这一节）

## 关联
任务 D31 · issue #12
```

没给 `--body` 时，land 自动生成中文骨架：提示、提交标题列表、按目录归类的改动范围、关联任务，英文提交说明收进折叠块（`scripts/mq/prBody.mjs`）。

## 改写已推送的提交

已经合入 `main` 的提交不改写。唯一的例外是用户明确要求去掉已推送提交里的 Claude 署名行，做之前要用户同意：

1. 先通知两台上的其他会话停下提交，在 Mac 上 `pnpm mq:peer` 同步到两边一样。
2. 在独立克隆里用 `git filter-branch --msg-filter` 按字节过滤（例如 Python 读 `sys.stdin.buffer`，否则 Windows 会把所有提交说明的换行改成 CRLF）。改写后核对每个提交的 tree 不变，再在主工作区 `git fetch <克隆> <分支>` 取回来，先不切换。
3. GitHub 的 `main` 用 `--force-with-lease=main:<原提交>` 强推一次，要设 `CLAUDE_CODE_MERGE_QUEUE_EMERGENCY_PUSH=1`。规则集不允许强推，所以先把 `main protection` 里管理员的绕过方式临时改回 `always`，推完立刻改回 `pull_request`。推完 `git fetch origin`。
4. 本地 `main` 用 `pnpm mq:peer-rewrite <改好的提交>` 切换：先列出会去掉哪些提交、文件变没变，看清楚再加 `--yes`。它暂停同步，把两台的 `main` 和 `refs/remotes/peer/*` 换到同一个提交，没提交的改动留着，再恢复；不强推，也不碰 GitHub。只改一台的话，下一轮同步会把旧提交合回来。没配对时用 `git update-ref`。
   - 中途停下会说停在第几步、为什么，处理完 `--continue` 接着做；两台都还没换过去时可以 `--abort`。
   - 从旧历史分出去的克隆不要直接搬回，先 `git rebase --onto <新的提交> <原来的提交>`，不然旧提交又会带回来。

去掉的内容如果是密钥，换掉密钥才算解决：旧提交在 GitHub 和各个克隆里还取得到。
