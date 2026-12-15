# 记忆、规则和文档体检（2026-12-14）

用户要求检查记忆、项目规则和文档，列出过时、落后、要完善或整改的地方。下面的清单是改之前的样子，行号和路径以当时为准；用户当天同意「全都处理」，结果见下一节。上一次文档体检见 [docs-cleanup-audit-2026-12.md](docs-cleanup-audit-2026-12.md)，它已处理的不重复列。

## 处理结果（2026-12-14）

| 批 | 做了什么 | 提交 |
|---|---|---|
| 1 发版和签名 | 更新说明模板、10 份 README、安装教程改成已公证；自签名证书脚本在仓库有公证密钥时拒绝上传；写了「补 Mac 包」八步 | b408040db、a4366b9d8 |
| 2 规则和技能 | 三份 `AGENTS.md`、11 个技能、流程文档；新命令 `pnpm mq:bring` 把独立克隆的提交搬回主工作区；`mq:land`、`mq:verify` 要先加载 `fuyu-land` | c9725a37f |
| 3 记忆 | 50 份减到 23 份，重复的四个坑移进仓库文档；`fuyu-autopilot` 两台都停用。旧文件在 `~/.fuyu-dispatch/retired/` | 不进仓库 |
| 4 失效路径 | 约 50 处改到 `fuyu-kernel`、`fuyu-platform` | b397de16e |
| 5 插件作者文档 | 联网限制、高风险权限、隔离、扩展接口的声明、两个诊断码 | 9c6c28cf7 |
| 6 功能说明和归档 | 新增[关掉灵动岛](../../features/island-off.md)和「本会话都允许」；5 份方案移进 `history/`；E36、E122 结束；删 4 个预览页 | 5ad75a15d、d2ceb2b38、ea57e6e90、f0c8e3f8c |
| 7 自动检查 | `pnpm check:doc-paths` 查路径、节名和方案状态；`test:changed` 碰到文档时自动跑四项文档检查 | 6d9ba028f |

和清单不一样的地方：

- `kernel-plan.md` 没移，现行文档还把它当接口说明引用，只标了已完成。
- 没有新建派活技能，内容写进了 `sidebar-sessions-plan.md`「派活」。
- Developer ID 的六项密钥实际在仓库级，Environment `release` 里是空的；文档按实际写。想挪进 Environment 要用户本人重新填。
- 官网的 Mac 教程没改：官网默认给的还是 0.3.17 正式版，它确实没公证，现在改反而会误导。等 0.3.18 正式版发出时再改。

还没做的：拆分 `contracts.md`（人人在改，要单独排时间）；补 Mac 包和官网追加文件的正式命令；6 个旧 worktree 等用户看过再清。

## 结论

1. 规则主干是对的。根 `AGENTS.md` 16.8 KB，离 24 KiB 上限还有约 7.8 KB；`pnpm check:doc-links`、`check:doc-index`、`tasks check` 都通过；文档里写的 `pnpm` 命令绝大多数还在。
2. 最危险的是发版这一块：一份文档让人跑的命令会把 Mac 正式签名证书换成自签名的；下一版更新说明会自动写回「未公证」的旧话；「先发 Windows 后补 Mac」没有写下来的步骤。
3. 12-13 的大搬迁（E123.4）之后，仍被照着用的文档和技能里有约 50 处路径指到已经没有的位置。现有检查不看反引号里的路径，所以全绿。
4. 技能有 8 个要改，多数是流程换过之后漏改的半句，例如「干活的会话 land 前先跑 `mq:try`」。
5. 记忆 50 份，其中 4 份说的是已停用或已反过来的做法，还有约 10 份和规则、技能重复。建议减到 28 份左右。
6. 昨天定型的做法（独立克隆里干活再搬回、优先派 agy、克隆里可以 rebase）只在本机的派活目录和记忆里，仓库规则没写。agy 读不到 Claude 的记忆。
7. 关掉灵动岛、审批「本会话都允许」已经发给用户，`docs/features/` 里没有说明。

### 建议先改的 10 条

| 序 | 改什么 | 不改会怎样 |
|---|---|---|
| 1 | `release-ci.md` 删掉「用 `self-signed-cert.mjs --upload` 写进 Environment」，脚本加一道拦截 | 照做会盖掉 Developer ID 证书，之后的 Mac 包不再公证 |
| 2 | `scripts/release/notes-draft.mjs` 的 Mac 安装说明改成已公证 | 下一版说明又告诉用户去点「仍要打开」 |
| 3 | 写出「补 Mac 包」的步骤或做成命令 | 下次只能再靠人手拼，官网那步这次就不是标准做法 |
| 4 | 删掉记忆 `task-sessions-never-land` | 正文的「怎么用」让干活的会话自己 land，和现行规则相反 |
| 5 | `fuyu-task`、`fuyu-testing` 去掉「land 前跑 `mq:try`」 | 干活的会话多跑一轮 CI，还和「提交就停」打架 |
| 6 | 根 `AGENTS.md` 的调研路径、第 3 版状态、窗口清单 | 新调研放错目录；每个会话开工都以为还要验收 |
| 7 | `headless-kernel-plan.md`、`harnesses.md`、`harness-protocol.md` 的路径 | 加后台设置、接新代理时改到只剩转发的空壳文件 |
| 8 | 插件作者文档里「联网照常」「没有权限清单」 | 作者和 AI 照着写出来的插件连不上网 |
| 9 | 把独立克隆的做法写进仓库规则 | agy 和 Claude 会话各按各的理解做 |
| 10 | `test:changed` 碰到 `docs/` 时自动跑任务和链接检查 | 同样的问题 12 月已多次挡住推送 |

### 怎么查的

- 用脚本把文档、规则、技能、记忆里反引号中的仓库路径提出来核对，共 966 处对不上。其中调研、排查和历史归档占 669 处，多是当时的记录或别人仓库的路径，不用改；其余逐条看过。
- 用脚本核对「某文件「某节」」这类引用 296 处，12 处找不到那一节。
- 另由四个只读子代理分头读文档，后果重的几条我重新核对过。**标 † 的只有子代理核实，我没有复核**；标「没核实」的是没有查实的。
- 行号以 2026-12-14 上午为准，别的会话还在提交，可能差一两行。

## 一、记忆

位置都在本机的项目记忆目录，不进仓库。索引 `MEMORY.md` 和 50 个文件一一对得上，没有漏的。

| 记忆 | 现在怎么写 | 实际情况 | 类型 | 建议 | 严重程度 |
|---|---|---|---|---|---|
| `task-sessions-never-land` | 标题说「都不 land」，正文却是「派活简报写『提交后自己 land』」 | 12-10 起只有推手推（提交 539c80be2），正文是被推翻的那版 | 冲突 | 删除 | 做错事 |
| `hourly-beta-automation`、`autonomous-dispatch-setup`、`restart-two-machine-autopilot` | 大段写怎么跑自动化，末尾一行「12-10 已退役」 | 三套都停了 | 过时 | 三份都删；在 `sidebar-session-plan` 留一句「12-07 的两台全自动已退役，要重开加载 `fuyu-autopilot`」 | 误导 |
| `verify-and-land-only-on-push` | 叠了 11-20、12-04、12-07、12-10 四个版本 | 只有 12-10 那版有效，规则本体在 `AGENTS.md` 和 `land.md` | 太长 | 只留 12-10 一段，并入 `mac-lander-session` | 误导 |
| `mac-lander-session`、`sidebar-session-plan` | 推手会话写的是旧的会话 ID | 推手已换人，以 `~/.fuyu-dispatch/pusher.json` 为准 | 过时 | 不写 ID，改成「当前推手看 `pusher.json`」 | 误导 |
| `flat-sessions` | 「不开总控、组长，不常驻置顶一堆会话」 | 12-10 起每台 3 个置顶入口，大事开 `[任务]` 统筹会话 | 冲突 | 和 `sidebar-session-plan`、`coordinator-opens-top-level-sessions`、`sessions-start-in-auto` 合成一份「会话怎么开」 | 误导 |
| `plugin-sessions-xhigh` | 文件名是 xhigh，内容是「统筹下面的会话用 Sonnet + high」 | 12-13 又改成优先派 agy | 冲突 | 并入 `prefer-agy-for-dispatch`，写清先后：先 agy，要开 Claude 会话时用 Sonnet high | 误导 |
| `archive-finished-sessions` | 前面说提交进了 `origin/main` 才归档，末尾说进了本地 `main` 就算 | 12-13 用户的话是后一种；`fuyu-land` 第 7 步还是前一种 | 冲突 | 以用户最后一次的话为准重写一段，`fuyu-land` 跟着改（见「要用户定的」） | 误导 |
| `windows-remote-test-access` | 「Windows 上没有 `agy` CLI」 | `windows-high-spec-more-sessions` 写 12-07 已装。今天连不上那台，没核实 | 冲突 | 连上后核实，删掉错的那句 | 误导 |
| `windows-high-spec-more-sessions` | 4.5 KB，多半是 12-07 用 Orca 起会话的参数细节 | 那套已停用 | 太长 | 留「Windows 配置高，活多往那边放」和仍有效的坑，其余删 | 不整齐 |
| `orca-cross-machine-mailbox` | 写死两个信箱终端句柄 | 自动化停用后没有人在等信；句柄重启就失效 | 过时 | 留配对方式和命令，删句柄 | 不整齐 |
| `island-loads-core-copy-only` | `src/i18n/locales/core-zh-CN.ts` | 现在是 `src/desktop/ui/i18n/locales/core-zh-CN.ts` | 过时 | 这是坑，移进 `src/desktop/ui/AGENTS.md`「多语言」，记忆删除 | 误导 |
| `heredoc-trips-heavy-gate` | 命令文本里出现 `cargo test` 字样就被拦 | 拦截脚本已改成按真正执行的命令判断。今天实测：heredoc 正文和提交说明里带这几个字都放行，真跑才拦 | 过时 | 删掉这一半，留下 zsh 的两个坑，文件改名 | 误导 |
| `mobile-app-individual-accounts` | 「先办苹果开发者账号」 | 已办好（提交 b4297540f） | 过时 | 改成「苹果已办好，其余仍用个人身份」 | 不整齐 |
| `real-island-test-build` | 本机 `build:exe` 的包是临时签名 | 没错，但没说发布包已改 Developer ID，授权不通用 | 缺失 | 补一句 | 不整齐 |
| `close-pr-delete-branch` | 「已请流程总控让脚本自动做」 | `mq:land` 关旧 PR 时已带 `--delete-branch`，`mq:try --wait` 会删分支 | 重复 | 删除 | 不整齐 |
| `check-v3-holds-before-land` | 推之前先看 v3 进度的加粗行 | `fuyu-land` 第 3 步写了，`mq:autoland` 也会自己查 | 重复 | 删除 | 不整齐 |
| `check-size-and-test-types-before-commit`、`normalize-crlf-in-tests`、`chinese-wrap-up` | 各写一条规矩 | 分别已由 `test:changed`、`fuyu-testing`「跨平台」、`AGENTS.md`「和用户说话用中文」管住 | 重复 | 删除 | 不整齐 |
| `feature-commit-body` | 提交要写正文：行为、契约、默认值 | `AGENTS.md` 只提了 `Release note` 行，没写这条 | 缺失 | 在 `AGENTS.md` 加半句，记忆删除 | 不整齐 |
| `pin-machine-values-in-snapshots`、`plugin-manifest-expectation-tests`、`heavy-syncs-writes-back`、`no-second-fuyu-home-on-hooked-machine` | 四个真踩过的坑 | 只在这台 Mac 的 Claude 记忆里，agy 和另一台机器看不到 | 缺失 | 分别移进 `fuyu-testing`、`fuyu-official-plugin`、`rust-build.md`、`dev-and-release.md`，再删记忆 | 误导 |
| `tasks-check-before-archive`、`doc-links-after-tasks-done` | 靠人记得提交前多跑两条命令 | `test:changed` 的脚本里没有这两项 | 缺失 | 让脚本自动跑（见「可以自动守住的」），之后删记忆 | 误导 |
| `upgrade-deps-in-scratch-clone`、`commit-in-main-workspace-even-from-worktree` | 一份说在独立克隆里做，一份说必须回主工作区改 | 12-13 起的做法是克隆里改、脚本搬回主工作区 | 冲突 | 规则写进仓库后合成一句 | 误导 |
| 4 份记忆里的 `[[coordinator-lands-batches]]`，1 份里的 `[[fuxi-feedback]]` | 链接到别的记忆 | 前者已不存在，后者是技能不是记忆 | 过时 | 去掉链接 | 不整齐 |

没有列出的看过，没发现问题，建议保留。

## 二、规则与技能

### 根和子目录的 `AGENTS.md`

| 位置 | 现在怎么写 | 实际情况 | 类型 | 建议改成 | 严重程度 |
|---|---|---|---|---|---|
| `AGENTS.md:125` | 调研写 `docs/research/<主题>.md` | 调研已按领域分子文件夹，`docs/research/README.md` 要求 `<领域>/<主题>.md` | 冲突 | 「写 `docs/research/<领域>/<主题>.md`（领域见 `docs/research/README.md`）」 | 做错事 |
| `AGENTS.md:8` | 第 3 版「代码已完成，待真岛验收；开工先读…」 | 六个阶段都完成并默认开启；剩下的验收 2026-12-04 用户定跳过（`manual-checks.md` 开头） | 过时 | 「插件平台第 3 版已完成并默认开启；改插件平台前先读 `v3-progress.md`」，后面两句并短 | 误导 |
| `AGENTS.md:119` | `include_str!` 的文件举例在 `crates/fuyu-kernel/src/qq_notifications/` | 那个 `.ps1` 仍在 `src/desktop/tauri/src/qq_notifications/` | 过时 | 改路径。`src/desktop/tauri/AGENTS.md:102` 同样写错 | 误导 |
| `AGENTS.md:74` | 窗口 label 清单 | 少了 `desktop-widgets` 和 `desktop-widgets-<n>`，`contracts.md` 有 | 缺失 | 不再抄清单：「窗口 label 与 `?window=` 值（清单见 `contracts.md`）」 | 误导 |
| `AGENTS.md:25` | 不开 worktree、不切分支 | 没提独立克隆。12-13 起几路搬迁都在 `~/.fuyu-dispatch/clones/` 的克隆里做，再用 `bring.sh` 搬回 | 缺失 | 加一条：「会弄停开发版的大改（搬模块、换依赖、几路同时改 Rust）在独立克隆里做，验过再搬回本地 `main`；克隆不算 worktree，做法见 `shared-workspace.md`」 | 误导 |
| `AGENTS.md:28` | 禁止 `git rebase` | 克隆里的做法第一步就是 `git pull --rebase` | 冲突 | 「主工作区禁止 `git rebase`；独立克隆里可以对自己没搬回的提交用」 | 误导 |
| `AGENTS.md:29` | 推手整批推，没提自动推 | 平时是 `pnpm mq:autoland` 每 10 分钟自动推，推手只处理报警和审查 | 缺失 | 加半句「平时由 `mq:autoland` 自动推」 | 不整齐 |
| `AGENTS.md` 没有 | 没写派活优先用谁 | 记忆里定了优先 agy | 缺失 | 放进 `sidebar-sessions-plan.md`，根规则不加 | 不整齐 |
| `AGENTS.md:102` | 概览里的窗口介绍 | 没提桌面组件，也没提灵动岛可以关掉、后台继续跑 | 缺失 | 补半句 | 不整齐 |
| `src/desktop/tauri/AGENTS.md:26` | `fuyu-kernel`「当前以待办全套逻辑…打样」 | 已有四十多个领域模块 | 过时 | 「共享内核：命令表、设置、提醒出口、同步和各领域的后台逻辑；新的后台逻辑默认写在这里，外壳只留 Tauri 命令薄层和窗口」 | 做错事 |
| `src/desktop/tauri/AGENTS.md` 没有 | 没写搬迁踩的坑 | 12-13 因只在 Mac 编译的代码漏改，两次弄停用户的开发版；派活说明里已总结成规矩 | 缺失 | 在「平台」加两条：跨包测试用 `feature = "test-support"`；搬模块时逐行核对 `cfg(target_os = "macos")` 的引用和依赖 | 误导 |

### 技能

| 位置 | 现在怎么写 | 实际情况 | 类型 | 建议改成 | 严重程度 |
|---|---|---|---|---|---|
| `fuyu-task` 第 6 步 | 「这一批改了 Rust 的，land 前先后台跑 `pnpm mq:try --wait`」，还有「会话完成、准备 land 前」跑全量 | 同一个技能开头就写干活的会话不验证、不 land | 冲突 | 删掉这两段，改成「Windows 专属的风险写进汇报，由推手先验」 | 做错事 |
| `fuyu-testing`「跨平台」 | 「报验前后台跑 `pnpm mq:try --wait`」 | 同上，而且规则要求在前台等 | 冲突 | 「在汇报里写明碰了哪类平台差异，推手决定要不要先验」 | 误导 |
| `fuyu-land`「平时是 autoland 在推」 | 每 30 分钟一次 | 12-10 起 10 分钟，`launchctl` 查到的也是 600 秒 | 过时 | 改成 10 分钟 | 不整齐 |
| `fuyu-agent-harness` 表格 | 要改 `plugin_host/builtin.rs`、`effort_labels.rs`、`push/pushText.ts`、`appearance/types.ts`、`normalizeAgentSettings.ts` | 桌面端源码里都没有这些文件了（`pushText.ts` 只剩手机远控插件里那份）；表里其余 Rust 文件多数搬进了 `crates/fuyu-kernel` | 过时 | 按现状重列这张表；描述里的 `src/desktop/tauri/src/agent_status` 补上内核那份 | 做错事 |
| `fuyu-memory` 第 37、44、45 行 | `win32/job.rs`、`adapter_macos.rs`、`page_buffer.rs`、`icon.rs` 在外壳 | 分别在 `crates/fuyu-platform` 和 `crates/fuyu-kernel` | 过时 | 改路径 | 误导 |
| `fuyu-official-plugin` 第 5 步 | 合入 `main` 后「直接运行」上架命令 | 干活的会话提交后就停，等不到合入；`fuyu-release` 第 9 步也做这件事 | 冲突 | 「上架由推手在发版后统一做，干活的会话只在汇报里写明哪个插件升了版本」 | 误导 |
| `fuyu-official-plugin` 验证命令 | 在仓库根直接 `node --test …` | 实测会被排队钩子拦下 | 过时 | 写成 `pnpm heavy -- node --test …`，或交给 `pnpm test:changed <文件>` | 不整齐 |
| `fuyu-progress-report` | 层级按总控、组长、任务会话；`Fuyu-[总控]` 自动归类 | 现在是 `[总管]`、`[推手]`、`[问答]`、`[任务]`，`scripts/progress/html/model.mjs` 认不出 | 过时 | 技能和脚本一起改成新的四类 | 误导 |
| `fuyu-release` | 没提只发 Windows、再补 Mac；也没提公证要多久 | 0.3.18-beta.1 就是这样发的，苹果每次公证约 30 分钟，一版两次 | 缺失 | 「出问题」加一条，指向 `updater.md` 的新小节 | 做错事 |
| `fuyu-skill-writing` 第 14 行 | 三份 `AGENTS.md`（根、`src/`、`src/desktop/tauri/`） | 第二份在 `src/desktop/ui/` | 过时 | 改路径 | 不整齐 |
| `fuyu-video` 第 35、47、48 行 | `scripts/sheet.ps1`、`scripts/readback.py` | 在 `.claude/skills/fuyu-video/scripts/` | 过时 | 写从仓库根起的完整路径 | 不整齐 |
| 用户目录的 `fuyu-autopilot` | 整份教怎么启动两台全自动，`description` 里有「总管巡检」「派活」 | 12-10 已退役，句柄和会话号都失效。现在说「派活」仍会触发它 | 过时 | 删掉，或去掉「派活」「总管巡检」等触发词并在开头写明已停用 | 做错事 |
| 没有「派活」技能 | 怎么派 agy、建克隆、搬回、验收，全在 `~/.fuyu-dispatch/agy/` 的脚本和交接文件里 | 没进版本管理，换总管靠读几十 KB 流水 | 缺失 | 新建 `fuyu-dispatch` 技能，把 `bring.sh` 等收进 `scripts/`（见「要用户定的」） | 误导 |

`doc-preview`、`fuyu-doc-share`、`fuyu-motion`、`fuyu-view-controls`、`fuyu-mobile-sim` 没发现要改的。

### 流程细则 `docs/architecture/workflow/`

| 位置 | 现在怎么写 | 实际情况 | 类型 | 建议改成 | 严重程度 |
|---|---|---|---|---|---|
| `workflow.md`「现在怎么做」第 4 条、`land.md:49`、`scripts/mq/land.mjs:248` 的提示 | 在后台 `pnpm mq:wait` | `AGENTS.md:37` 和 `land.md` 前半都要求前台等 | 冲突 | 三处都改成前台 | 做错事 |
| `gate.md` | 「只对 Claude Code 生效」；表里 9 行 | `.agents/hooks.json` 让 agy 也走同一套钩子；`rules.mjs` 还有 `fuyu-view-controls` | 过时 | 改成「对 Claude Code 和 agy 生效」，补一行 | 误导 |
| `sidebar-sessions-plan.md:3` | 「方案待用户拍板，落地前不改规则文件」 | 12-10 已落地（提交 a0f9d8b6b），`AGENTS.md` 也指向它 | 过时 | 改成「已落地」，删掉对比旧方案的前半，留现行做法；`workflow.md` 索引补一行 | 误导 |
| `tasks-and-machines.md:45` | 引用 `market-ops.md`「插件签名私钥」 | 那一节不存在 | 过时 | 改成现在的节名 | 不整齐 |
| `docs/LESSONS.md` | 「提交或推分支前必跑 `pnpm check`」「先 rebase」 | 和 `AGENTS.md` 的「开发中不跑 `pnpm check`」「禁止 rebase」相反。它是给浮汐自动修复写的，开头却说所有 AI 先速览 | 冲突 | 开头写明只管自动修复；2 条「Seen 3×」按它自己的规则移进 `AGENTS.md` 或脚本 | 做错事 |
| `docs/README.md:21` | 「浮汐每晚复盘时更新」这两份 | 最后一次复盘是 12-08 | 过时 | 先查为什么停了，再决定改这句还是恢复 | 不整齐 |
| `docs/IMPOSSIBLE.md` | GH-1473 列在待解决 | 备注自己写着已由 PR #1478 修好 | 过时 | 移到「已攻克」 | 不整齐 |

## 三、文档

### 发版、签名和安装

| 位置 | 现在怎么写 | 实际情况 | 类型 | 建议改成 | 严重程度 |
|---|---|---|---|---|---|
| `release-ci.md:29` | 用 `self-signed-cert.mjs --upload` 把证书写进 Environment `release` | 脚本会写 `MACOS_CERTIFICATE` 等三项，正是现在放 Developer ID 的位置 | 过时 | 删掉这句，写明「现在放的是 Developer ID 证书，换证书由用户操作，不要对这个环境跑 `--upload`」 | 做错事 |
| `scripts/release/notes-draft.mjs:83-84` | 每版说明开头都写「Mac 版第一次打开要点『仍要打开』」 | 0.3.18-beta.1 起已公证，那一版是手改的 | 过时 | 「Mac 版已通过苹果公证，第一次打开点『打开』即可」，中英文都改 | 做错事 |
| `updater.md:229`、`docs/releases/README.md` | 「加 `--no-mac`，之后要补发」，没写怎么补 | `pnpm release` 见到同名版本就拒绝，也没有只补 Mac 的参数 | 缺失 | 加「补 Mac 包」一节：编包、签名、传到同一个版本、更新通道、更新官网、改回说明。更好的是做成命令 | 做错事 |
| 根 `README.md:162` 和 9 份外语版 | 第一次打开要在「隐私与安全性」放行 | 对 0.3.17 及更早仍成立，对新版不成立 | 过时 | 「0.3.18 起直接点『打开』；更早的版本要在『隐私与安全性』放行」 | 误导 |
| 官网 fuyu.ing 的 Mac 教程 | 「Mac 版还没有做苹果的付费认证」 | 同上。官网在另一个仓库 | 过时 | 在那个仓库改；`src/website/src/components/DownloadFooterSection.tsx:186` 是沙箱里的同一句 | 误导 |
| `macos-install.md:5、76、92` | 没写从哪一版起认证；说授权都保留；说用浮屿自己的证书 | 从 0.3.18-beta.1 起；从旧版升上来要重新勾一次三项授权；证书是 Developer ID | 过时 | 三处照改 | 误导 |
| `release-ci.md:49` 附近 | Mac 本机编要「信任自签名证书」 | `mac-local.mjs` 要求 Developer ID 和公证密钥 | 过时 | 改掉，并写明公证一次约 30 分钟、任务上限 150 分钟 | 误导 |
| `platforms.md:76` †、`roadmap-plan.md:20` †、`macos-port-plan.md:91` † | 公证「待验证」「要用户准备账号」「未完成」 | 已发出，只剩真机确认和 Homebrew | 过时 | 改状态 | 不整齐 |
| `CODE_SIGNING_POLICY.md:27、99` † | Mac 一行没说签名方式 | 已是 Developer ID 加公证 | 缺失 | 中英文各补一句 | 不整齐 |

### 架构

| 位置 | 现在怎么写 | 实际情况 | 类型 | 建议改成 | 严重程度 |
|---|---|---|---|---|---|
| `headless-kernel-plan.md`「底座怎么用」 | 代码在 `src/desktop/tauri/src/kernel/`，加字段改 `background.rs`、`settings.rs` | 这两个文件各剩 9 行转发，本体在 `crates/fuyu-kernel/src/` | 过时 | 改路径，写明 `src/kernel/` 只是外壳 | 做错事 |
| `agent/harnesses.md:5、88、157`，`agent/harness-protocol.md:5、271` | 描述文件和 `harness.rs` 在外壳 | 在 `crates/fuyu-kernel/`，读它们的 `build.rs` 也在那里 | 过时 | 改路径 | 做错事 |
| `contracts.md` 第 310、348、545、619–627 行 | 白名单、提醒出口、下载镜像、改名兼容代码都写在外壳 | 都在 `crates/fuyu-kernel/src/`，下载镜像已拆成目录 | 过时 | 改路径。改名兼容到期要照这张表删代码，必须准 | 误导 |
| `contracts.md:350` | 关岛「还没有给用户的开关」 | 下一条就是这个开关 | 冲突 | 删掉这半句 | 误导 |
| `contracts.md` 整份 | 449 KB 一个文件 | 没有会话能整份读，又是人人要改的热点 | 太长 | 按「存储键、命令、事件、窗口、插件、改名兼容」拆成分册，原文件留索引 | 误导 |
| `contracts.md:411` †、`platforms.md:148` † | 受信插件留在主宿主 | 12-13 起第三方插件进 worker，用到内置接口的才留主宿主 | 过时 | 改成一句话加链接，指向 `v3-boundary.md` | 误导 |
| `dir-split-plan.md` † | 按外壳 `agent_status/` 126 个文件定的拆法 | 大部分已搬到内核 | 过时 | 重新数文件再定，或作废 | 误导 |
| `overview.md` 架构图 † | 没有内核、平台、底座三个包 | 已分层，岛窗口可以没有 | 过时 | 图里加一层 | 不整齐 |
| `src-tauri-map.md:94` † | 外壳有 `integration_health/` | 只在内核里有 | 过时 | 改成内核路径 | 不整齐 |
| `calendar-graph-plan.md`、`session-title.md`、`profile.md`、`todos-lifecycle.md`、`desktop-widgets-plan.md`、`clipboard-preview-plan.md`、`dev-and-release.md:17`、`collapsed-bar-customization-plan.md` | 共约 40 处旧路径，有的还是 `src-tauri/` | 已搬两次家 | 过时 | 用脚本批量换，人工看一遍 | 不整齐 |

### 插件

| 位置 | 现在怎么写 | 实际情况 | 类型 | 建议改成 | 严重程度 |
|---|---|---|---|---|---|
| `docs/plugins/package.md:327` | 手动安装的插件「联网照常」 | 同一份第 100 行写的是只放行声明过的域名，提交 11aace862 起如此 | 冲突 | 「只能访问 `fuyu.network` 里声明的域名，其余拒绝」 | 做错事 |
| `packages/create-plugin/template/AGENTS.md:31` | 「There is no permission list」 | 已有要声明并由用户授权的高风险权限，联网也受限 | 过时 | 改成列出这两类限制和 `package.md` 的位置 | 做错事 |
| `docs/plugins/README.md:7`、`market-rules.md:5`、`migrate-from-v2.md:20` † | 没有权限表；拦不住插件联网 | 同上；读写文件和运行程序仍然拦不住 | 过时 | 把「联网」和「高风险能力」从这句里分出来 | 误导 |
| 模板 `AGENTS.md` 的扩展接口一段 | 要在 `inject` 里写，`search.sources` 又说放进 `ctx.inject([...])` | 没写进清单的会先进 worker 再被搬走重启，检查工具会提醒 `undeclared-seam` | 冲突 | 统一成「必须写进 `fuyu.inject`，不要同时写 `isolation: "process"`」 | 误导 |
| `docs/plugins/debugging.md` 诊断码表 | 没有 `service-restricted`、`service-out-of-reach` | 2f70b14a0 新增，文档里搜不到 | 缺失 | 补两行 | 误导 |
| `docs/plugins/changelog.md` †、`services-and-slots.md` † | 没写 `fuyu.isolation`、`undeclared-seam`、用接口时在哪个宿主跑 | 12-13 新行为 | 缺失 | 各补两三行 | 误导 |
| `v3-progress.md`「当前状态」、`v3-everything-plugin.md`、`v3-workflow.md` | 待真岛验收 | 用户已定跳过，任务 E36 还停在「待用户确认」 | 过时 | 改状态，E36 请用户点头关掉 | 误导 |
| `everything-plugin-plan.md:3` | 15/18，剩三项 | 三项都已归档，父任务 E122 还是「待做」 | 过时 | 改成 18/18，核对后关 E122 | 误导 |
| `v3-package.md` 字段表 † | 缺 `isolation`、`permissions` 等字段 | 完整的在 `docs/plugins/package.md` | 重复 | 删表，留链接 | 误导 |
| `v3-secrets.md:96`、`kernel-plan.md:244` | 指向已删或已搬的文件 | 前者两个文件都没了 | 过时 | 改路径或删句 | 不整齐 |

### 功能说明、设计和调研

| 位置 | 现在怎么写 | 实际情况 | 类型 | 建议改成 | 严重程度 |
|---|---|---|---|---|---|
| `docs/features/` 没有 | 关掉灵动岛 | 已发给用户。关掉后提醒走系统通知、审批交回终端、从托盘叫回来 | 缺失 | 新建一份说明；计时、休息提醒、日历三份各加一句指过去 | 误导 |
| `docs/features/` 没有 | 审批「本会话都允许」 | 已做，默认关。规则只在内部设计 `approvals.md` 第十节 | 缺失 | 写进 `agent-status-hooks.md` 或单独一份 | 误导 |
| `features/sync.md:35`、`music-players.md:8`、`ask.md:33`、`file-shelf.md:49`、`agent-status-hooks.md:181` | 指向外壳里的文件 | 已搬进内核或平台包 | 过时 | 改路径 | 误导 |
| `THIRD_PARTY_NOTICES.md:50、51` | 许可声明指向 `src/recording/gif.rs` | 在 `crates/fuyu-kernel/src/recording/gif.rs` | 过时 | 改路径 | 误导 |
| `docs/design/agent.md:59` | 代理通知「还没实现」 | C137 已完成 † | 过时 | 改成「已实现」 | 做错事 |
| `docs/design/` 5 份共 20 处 | 写着预览页的文件路径 | 12-08 已删（提交 5fb249ce7） | 过时 | `docs/design/README.md` 开头加一句「预览页已删，用 git 历史取回」，不逐条改 | 误导 |
| `docs/design/settings.md:12` † | 旧的侧栏分组 | 被同一份第 14 行取代，没划掉 | 冲突 | 划掉 | 误导 |
| `research/features/liquid-glass.md` †、`file-search.md` †、`island-view-switcher-spec.md` † | 写成草案或待做 | 都已落地，默认值也变了 | 过时 | 开头各加一行「已落地，以某某为准」 | 误导 |
| `research/platform/memory-and-performance.md:5` † | 收着约 330 MB | 同一份后面写约 540 MB | 冲突 | 指向最新一节 | 误导 |

**可以移进 `docs/architecture/history/` 的方案**（任务都已完成）：`src-layout-plan.md`、`desktop-widgets-plan.md`、`collapsed-bar-customization-plan.md`、`plugins/long-term-capabilities.md`、`plugins/kernel-plan.md`、`plugins/everything-plugin-plan.md`。`headless-kernel-plan.md` 等 E113.11.15 做完再移，移之前把「底座怎么用」留在现行文档里。

## 四、要用户定的

1. **记忆**：删 4 份失效的、合并和移走约 18 份，同意吗？移走的先进仓库再删。
2. **`fuyu-autopilot` 技能**：删掉，还是留着但去掉「派活」这类触发词？建议删，交接内容已经过时。
3. **独立克隆写进规则**：把「主工作区禁止 rebase」和「大改在克隆里做」写进 `AGENTS.md`，搬回脚本收进仓库的 `scripts/`。这会改你定过的 Git 规矩的写法。
4. **归档会话的标准**：提交进本地 `main` 就归档，还是要等合入 GitHub？两处规则现在不一样。
5. **全局 `CLAUDE.md`**（只提建议）：`agy` 一节写「优先只读分析」，你 12-13 又要求实现也多派 agy。建议加一句「浮屿仓库按项目规则派活，实现也可以交给 agy」。其余没发现问题。
6. **E36 和 E122** 两个父任务能不能关。
7. **4 个没人引用的设计预览页**（刘海标签、新手引导、插件设置页、股票界面）删不删，上次体检就在等你定。
8. **旧 worktree**：规则只允许两个，实际另有 6 个。4 个没有独有的提交；`settings-trial-layouts` 有 2 个、`busy-hawking` 有 1 个没进主线，清之前要你看一眼。

## 五、可以自动守住的

| 检查 | 做法 | 能拦住这次的哪些 |
|---|---|---|
| 反引号里的仓库路径存在 | 扩 `check-doc-links.mjs`，只查规则、技能、现行架构和功能文档，例外进名单 | 约 50 处旧路径 |
| 「某文件「某节」」里的节存在 | 同一个脚本 | 12 处 |
| 改到 `docs/` 时自动跑 `check:tasks`、`check:doc-links`、`check:doc-index` | 加进 `test:changed`，三条都是秒级 | 归档任务后的断链和节名不合规 |
| 任务已归档、方案还写着进行中 | 方案开头写 `task: <编号>`，`check:doc-age` 对照任务状态 | 可归档的那几份 |
| 推送前必须加载 `fuyu-land` | `scripts/gate/rules.mjs` 加一行 `pnpm mq:land` | 现在只靠技能描述提醒 |
| `gate.md` 的表和 `rules.mjs` 一致 | 加一条单测 | 漏掉的那一行 |
| 自签名证书不覆盖正式证书 | `self-signed-cert.mjs --upload` 发现环境里已有公证密钥就拒绝 | 最危险的那条 |
| 窗口清单只留一份 | 规则里不再抄，测试核对 `contracts.md` 和能力文件 | 漏掉的桌面组件窗口 |

## 六、改完大概几批

| 批 | 内容 | 碰哪些文件 | 备注 |
|---|---|---|---|
| 1 | 发版和签名 | `release-ci.md`、`updater.md`、`macos-install.md`、`notes-draft.mjs`、`self-signed-cert.mjs`、10 份 README、`fuyu-release` | 有受保护路径，推手要先审 |
| 2 | 规则和技能 | 三份 `AGENTS.md`、8 个技能、`workflow.md`、`land.md`、`gate.md`、`sidebar-sessions-plan.md`、`LESSONS.md` | 等第四节 2–4 定了再动 |
| 3 | 记忆 | 记忆目录，不进仓库 | 跟在第 2 批后面 |
| 4 | 路径批量替换 | 约 20 份架构和功能文档 | 脚本换，人工过一遍 |
| 5 | 插件作者文档 | `docs/plugins/` 6 份、插件模板 | 会显示在官网 |
| 6 | 功能说明补缺、方案归档 | 2 份新说明、6 份方案移进 `history/` | |
| 7 | 自动检查 | `scripts/check/`、`scripts/gate/`、`test:changed` 和对应测试 | 放最后，前面改干净了才不会一上来就挂 |

## 顺带发现，不属于文档

- 自动推送当时停着，定时任务文件也不见了。推手已删掉暂停标记，定时任务 2026-12-14 重装好。文件为什么会丢没有查，`fuyu-land` 技能里加了一句先看它在不在。

## 没查到的

- `contracts.md`、`data-storage.md` 只核对了路径和几条新行为，没有逐条对默认值。
- 调研约 100 份、排查约 45 份只看了开头和状态。
- `docs/plugins/` 里教程类的几份（第一个插件、测试、截图、发布）没有逐步照做。
- Windows 那台今天连不上（连接被重置），相关的记忆当时没有实地核对，处理时已补上。
