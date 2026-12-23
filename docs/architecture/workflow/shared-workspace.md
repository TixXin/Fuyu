# 共用工作区：没提交的文件和部分提交

[开发与合入流程](../workflow.md) 的细则：热点文件和没提交的文件怎么收拾，同一个文件里混着别人的改动时怎么只提交自己的，什么样的改动放到独立克隆里做。

## 没提交的文件

大家共用一个工作区，没提交的改动别人都看得到，也都会被它影响：本地 `main` 合不进 `origin/main` 上改了同一个文件的提交，会话和用户的 `pnpm tauri dev` 一直停在旧代码上；别人的检查跑的是混在一起的工作区，会因为你没提交的代码失败。2026-11-15 一天里工作区一度积了 129 个没提交的文件，本地 `main` 落后 `origin/main` 55 个提交（F41，issue #490）。所以：

- **热点文件改完就提交**：`AGENTS.md`、`package.json`、`pnpm-lock.yaml`、`docs/architecture/` 下的 `platforms.md` / `contracts.md` / `data-storage.md` / `overview.md` / `workflow.md` 和 `contracts/` 下的分册、`src/desktop/tauri/Cargo.toml` / `Cargo.lock` / `src/lib.rs` / `capabilities/`、`crates/fuyu-kernel/` 的 `Cargo.toml` 和 `src/lib.rs`、`src/desktop/ui/windows/settings/searchIndex.json`、`src/desktop/ui/i18n/types.ts`、两份行数和颜色白名单。这些几乎每个功能都会碰，挂着不提交最容易挡住本地 `main` 跟上。改完、能独立成立就单独提交（文档、登记一行命令、注册一个模块都算），不等整个功能做完；列表在 `scripts/tasks/taskDirty.mjs` 的 `HOT_FILES`。
- **停下就收拾**：做完的提交；做不完的 `pnpm tasks note` 留交接，写清哪些没提交的文件是自己的。不要让改动挂在工作区里没有主人。
- **暂存区是共用的**：只用 `git commit -- <文件>` 提交自己的文件，文件里混着别人的改动时用 `pnpm mq:commit-part`（它提交后会把共用索引对齐）；`git add` 了别人的文件、或别人暂存的文件被自己带进提交时，马上撤回（`git reset -q -- <文件>` 只动索引，不动工作区）。
- **清点**：`pnpm tasks dirty` 把没提交的文件按进行中任务的 `--scope` 归组，单独列出热点文件、不在任何人认领范围里的、超过 3 小时没动的（`--quiet-hours <N>` 改）和已经暂存的；`--json` 给脚本用。总会话合入一批之后、或者本地 `main` 跟不上时跑一次，没有主人的去找对应的会话，找不到的问用户。

## 同一个文件里只提交自己的改动：`pnpm mq:commit-part`

`package.json`、`workflow.md` 这类热点文件里常常同时有两个会话的改动，`git commit -- <文件>` 会把别人的也带上（F44）。

```
pnpm mq:commit-part --list <文件…>
pnpm mq:commit-part -m "<标题>" [-F <说明文件>]
    --take <文件>:<编号,编号…>     只带这几处
    --match <文件>:<正则>          只带新增或删除的行匹配正则的那几处
    --as <文件>=<准备好的文件>      两个人的改动挨在一起、分不开时，直接给出要提交的内容
    --file <整个文件>              把这个文件整个带上（可重复；文件名以 `-` 开头时可用）
    [--] <整个文件…>               这些文件整个带上；新增、删除直接写，改名把新旧两个路径都写上
    [--dry-run]                    只显示会提交什么
```

1. 先 `--list` 看编号。「一处」是 `git diff -U0` 的一个最小块，两个人的改动隔开一行以上就能分开。编号按这一处增删的内容算，不按行号：列出之后别人在上面加了几行，编号不变；这一处本身变了或没了，命令拒绝并重新列出。
2. 一次提交里可以混着带：几个整文件加几个文件的一部分，例如 `pnpm tasks done` 挪动的任务文件加热点文件里自己的一处。整文件可以直接写成位置参数、用 `--file <文件>`，或在 POSIX shell / cmd 下写在 `--` 后面（PowerShell 7 会吞掉裸 `--`，直接写文件、用 `--file` 或写 `--` 都会正常识别；以 `-` 开头的文件名请用 `--file` 或放在 POSIX/cmd 的 `--` 后面）。参数写在 `--` 前面，`--` 后面的都当成文件（`--dry-run` 除外）。
3. 一条总的保险：这次提交相对 `HEAD` 增删的每一行，都必须是工作区相对 `HEAD` 增删的行里已有的。`--as` 给的内容如果是照旧版本准备的，会删掉 `HEAD` 里有、工作区里也还在的行，这时拒绝；照 `git show HEAD:<文件>` 重新准备。
4. 提交在仓库内部完成，工作区不动：私有的临时索引里搭树，`commit-tree` 生成提交，带旧值核对的 `update-ref` 推进分支。搭的过程中 `HEAD` 被别的会话推进了，就照新的 `HEAD` 重来，最多 3 次；自己那几处已经在别人的提交里了就照实说，不重复提交。
5. 提交后对涉及的路径做 `git reset -q -- <路径>`，共用索引和新的 `HEAD` 一致：整文件是干净的，只带了一部分的文件里别人的改动照旧显示成没暂存的修改。索引被别的 git 进程锁着时重试几次，还不行就打印这条命令让你稍后自己跑，提交本身已经成功。
6. `commit-tree` 不触发 git 钩子。提交说明先用 `git hook run commit-msg` 过一遍，带 Claude 署名行的照样被拒绝；`pre-commit` 只查「写没写文件名」，这个命令每次都点名了路径。

**不手写 `GIT_INDEX_FILE`**。手写的做法有两个坑：临时索引是照 `read-tree` 那一刻的 `HEAD` 搭的，之后别的会话提交了，用它直接 `git commit` 会把那个提交的改动整个冲回去，没有任何提示；提交后共用索引还停在旧内容，`git status` 显示成一处已暂存的反向改动，`git merge` 也会被它挡住。`pre-commit` 看到自定义的 `GIT_INDEX_FILE` 会打印一句提醒，不拦。

二进制文件、符号链接只能整个带。合并、cherry-pick、rebase 的过程中不能用。

## 在独立克隆里做大改

用户的开发版就跑在主工作区，改到一半的代码马上会让它编不过或起不来，也会挡住别的会话的测试。搬模块、换 `vendor/` 或依赖的大版本、几路同时改 Rust，这类改动在独立克隆里做，验过再一次搬回；普通改动照旧直接在主工作区改。

1. 建克隆：`git clone --local <主工作区> ~/.fuyu-dispatch/clones/<名字>`，在里面 `pnpm install`。`origin` 就是主工作区，不要改。克隆不是 worktree，不占主工作区的分支，也不动它的索引。
2. 读、改、提交、`pnpm heavy`、`pnpm test:changed` 都在克隆里跑；任务认领和 `pnpm tasks done` 的文件也在克隆里改，随提交搬回。开工和每次搬回前先 `git pull --rebase origin main`：克隆里可以 rebase 自己没搬回的提交，主工作区里不行。
3. 一个模块做完、验过就搬回，不攒：在克隆里跑 `pnpm mq:bring`。它在主工作区只做快进，提交号不变，别人没提交的文件不会被碰；`--dry-run` 只列会搬哪些提交。
   - 退出码 3：主工作区有新提交，先 `git pull --rebase origin main`，解决冲突、重新验证再搬。克隆里有合并提交时换成 `git pull --no-rebase origin main`：变基会拆掉合并、换掉并进来的提交号。
   - 退出码 4：要改的文件在主工作区有别人没提交的改动，等它提交。
   - 退出码 75：别的克隆正在搬，过一分钟再试。
4. 不从克隆里 `git push`：推 PR 仍由推手在主工作区推。
5. 改了只在 Mac 上编译的代码时，搬回后看一眼用户的开发版还编不编得过；Windows 上验过的不算。
6. 做完、提交都搬回后删掉克隆。
