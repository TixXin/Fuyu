# 排障

[开发与合入流程](../workflow.md) 的细则：开发版启动、land、同步、CI 出问题时怎么办。

- 开发版一启动就 panic，报 WebView2 `0x800700AA`「请求的资源在使用中」或 `拒绝访问 (os error 5)`：沙箱给工作区加的 Low 完整性标记让 `target\debug\fuyu.exe` 以低完整性运行，写不了 `%APPDATA%`。`pnpm tauri dev` 启动前会自动把 `target\debug` 改回 Medium（`scripts/build/dev-integrity.mjs`）；原因、确认方法和手动修法见 [dev-island-issues.md](../../investigations/meta/dev-island-issues.md) 第 5 节。
- 手动关 land PR（被新 PR 取代了、不要了）用 `gh pr close <n> --delete-branch`，不然分支一直留在远程；land 只自动关本机的、提交都已经在新 PR 里的那些（F59）。
- PR 落后于 `main`：工作流 `.github/workflows/update-behind-prs.yml`（`scripts/mq/updateBehind.mjs`）按开启自动合并的先后，只更新排在最前、能合入的那个 PR；它出问题时 `pnpm mq:wait --update` 自己更新。它用仓库 secret `PR_UPDATER_TOKEN`，过期时 PR 会停在落后状态。
- `mq:wait` 读 PR 状态遇到网络错误（`Post "https://api.github.com/graphql": EOF`、连接被重置、HTTP 502/503/504 这类）时每 15 秒重试，连续 5 次才退出；别的 `gh` 错误照旧直接退出（D119）。
- `mq:wait` 报 CI 挂了、挂的是回归页时，它读失败日志里的 `✗ <页面>` 行，再查最近 30 次 CI 里 main 和 land 分支上挂过的运行（含重跑前的那次，不含这个 PR 自己的运行）：同一页挂过的标「疑似时好时坏」，提示开任务；挂的全是这类页时给出 `gh run rerun <运行号> --failed`。没挂过的照常当真失败查（D119）。
- `mq:wait` 报告合入了，但本地 `main` 没跟上：`mq:sync` 会列出挡路的文件和原因（没提交的改动和 `origin/main` 改了同一处这类），等那些文件提交后再 `pnpm mq:sync`。land 说「改在仓库内部合并」之后也是这种情况。
- land 说「本地的提交和 origin/main 冲突，什么都没动」：两边的提交真的有内容冲突，land 列出冲突的文件。`git status` 里没有别人没提交的已跟踪文件时，才能自己 `git merge origin/main` 解决、提交，再 land；有的话不要 `git merge`（F58），先找改那些文件的会话或全局总控。
- `mq:sync`、`mq:peer`、`mq:bring`、`mq:autoland` 说「做到一半，不能同步」或「HEAD 是游离的」：主工作区停在没做完的 rebase、merge、cherry-pick 上，或被切离了 `main`。这时都什么也不动、退出码不为 0，两台同步的半小时没好就叫人。先找是哪个会话开始的，由它做完或撤销；`--abort` 会重置已跟踪的文件，可能冲掉别的会话没提交的改动，先存好再做，拿不准就问用户。
- **两台机器同步不上**（`mq:peer`，只在 Mac 上处理）：状态在 `~/.fuyu-dispatch/peer-trouble.json`，同步成功后自己清掉，不用手动删。
  - 想先停下来：在 Mac 主工作区跑 `git config --unset fuyu.peer`，下一轮起不再同步，Mac 照常推 PR；正在跑的那一轮不会停。查好以后把地址写回去就恢复（[tasks-and-machines.md](tasks-and-machines.md)「配对」）。只暂停时，Windows 要推 PR 仍得加 `--peer-offline`，已经共有的提交仍不能 amend；有写到一半的，在那台跑 `pnpm mq:sync` 补完。以后都不同步了按同一份的「解除配对」做。
  - 两边的提交冲突：在独立克隆里 `git pull --rebase origin main`，再 `git fetch origin refs/remotes/peer/main`、`git merge FETCH_HEAD`，解决后提交、跑 `pnpm test:changed`、`pnpm mq:bring`，最后在主工作区 `pnpm mq:peer` 传过去。合并以后 `mq:bring` 退出码 3 时用 `git pull --no-rebase origin main`，不用 `--rebase`：变基会拆掉合并、换掉对方的提交号，冲突又回来。只解决这一次，Windows 上不再解决一遍。锁文件和生成的文件不手合：取任一边的版本，再跑报警里给的命令重新生成。
  - 没提交的改动挡着：哪边的文件就等哪边的会话提交，下一轮自己跟上；超过 2 小时会叫人。
  - 说「写文件写到一半停了，还补不完」：上一轮移动 `main` 之后被杀，`git status` 里那些「已暂存」的是还没写出来的新内容，提交它们会撤掉对方的改动，`pre-commit` 和 `mq:commit-part` 会拦住。按列出的文件处理挡路的改动，再跑一次 `pnpm mq:peer`（那台自己跑 `pnpm mq:sync` 也行）；记录在 `.git/fuyu-sync-journal.json`，补完自己删，不手动删。已知限制：补完之前把刚写进来的文件删掉、清空或只砍掉末尾，会被当成没写完而还原；内容都在提交里，等同步补完再删一次就行。
  - 说「已经前移，但这些没提交的文件还没合上」：文件被别的程序占着，或同步时又被改了，内容没丢。先别提交列出的文件，关掉占着它的程序，再跑一次就接着合。
  - `peer-undone-here.json` / `peer-undone-there.json`（「可能撤掉了另一台的改动」，here 是 Mac，there 是 Windows）：没补完时有人绕过钩子提交了旧内容。逐个 `git show <新来的提交> -- <文件>`，看那些改动现在还在不在，不在就新开一个提交补回来。只叫一次，一周后自己清掉。
  - 说 `main.lock` 或 `HEAD.lock` 一直在：断电或强杀留下的，这台上谁也提交不了。写着「像是上一轮同步被强杀留下的」时，后面跟着没清的原因：不到 5 分钟、写它的进程还在、有更早开始的 git 没退出，或查不到进程列表；原因消失后，下一轮同步会自己清掉（Claude Code 会话常驻的 `git fsmonitor--daemon run` 不算，它不碰这个锁）。原因一直在时手动处理：看报错里那几个 pid 是什么，确认没有 git 在写这个仓库，再把 `main.lock` 和 `HEAD.lock` 一起删掉。没有这句话的不是同步留下的，不会自动删：确认没有 git 在跑，再删那个文件。
  - 问不到对方（目录不对、密钥失效、主机指纹变了、仓库归属不对）：半小时没好就叫人，按报警里的原因修。连不上（关机、没联网）不算故障，超过一天才提醒一次，记在 `~/.fuyu-dispatch/peer-away.json`。
  - 对方没有 `peer-follow`：那边的脚本太旧，在那台跑一次 `git merge --ff-only peer/main`。
  - 两台认领了同一个任务（`peer-claims.json`）：让两边的会话商量由谁做，另一个跑 `pnpm tasks release`，趁还没提交，不然任务文件会冲突。
  - 说「改写两台共有的提交做到一半」：先跑 `pnpm mq:peer-rewrite --continue`，做完之前不同步。
  - 传不过去、报 non-fast-forward：已经给过对方的提交被改写了（绕过了钩子）。先找出是谁改写的、两边差哪些提交，不强推。
  - 提示对方的依赖变了：在那台的桌面终端里跑 `pnpm install`，ssh 会话里装不了。
- 一批里别人的提交让 PR 的 CI 没过（常见的是 Windows 上写的 Rust 在 `rust-macos` 上编译不过，本机查不出来）：先用 SendMessage 把失败的 job 和报错发给提交它的会话，并订阅它空闲。它空闲后那些文件仍没有改动、也没有回复时，被挡住的会话可以自己做最小的修复（只让检查通过，不改逻辑），单独提交、标题写清补的是哪个提交，再发消息告知对方；动手前先看那些文件有没有没提交的改动，有就不动。
- `tests/scripts/mq/mq.test.mjs` 在临时仓库里真的 land 一次（合并 main、不改写本地提交、不带走没提交的文件、只开一个 PR、没提交的文件挡住合并时照样推出去、冲突时撤回并列出文件；`--only` 只带选中的提交、缺依赖时拒绝、合入后不再列出），用假的 `gh` 代替 GitHub；`tests/scripts/mq/mq-cleanup.test.mjs` 同样在临时仓库加本地 bare remote 里测关被取代的 land PR 和删 try 分支。
