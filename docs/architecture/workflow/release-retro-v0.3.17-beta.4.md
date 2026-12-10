# v0.3.17-beta.4 发版复盘

只读复盘：时间都取自 GitHub Actions 任务时间戳、PR 事件、发版目录 reflog 和两次 `pnpm release` 的日志（`Time per stage`）。时间为 UTC（北京时间 +8）。基准取 `docs/architecture/release-ci.md` 里 0.3.8 的实测：版本号 PR 4 分钟，Windows CI 6.6 分钟，Mac CI 5.8 分钟（两边同时跑），下载签名上传 1.2 分钟，冒烟 49 秒，合计约 15 分钟。

相关对象：版本号提交 `d289f84e4`；发版 PR #1887（合并提交 `3a4d61b57`）；插件上架 TixXin/fuyu-plugins#69；发版后修补的 PR #1890（`2ae66d053`、`9589bffcb`、`59a0147a5`、`4a04c35b3`、`fa57972ad`）。

## 1. 端到端时间轴与耗时拆解

| 段 | 起止（UTC） | 实际 | 基准 | 差距 | 说明 |
|---|---|---|---|---|---|
| 封版准备（版本号、说明、分享图、快照、提交） | 15:47:53 → 15:49:30 | 1.6 分 | — | — | 说明在等 PR #1886 合入时已写好，没进关键路径 |
| 开 PR（`release:open`，含 504 重跑） | 15:49:30 → 15:51:03 | 1.5 分 | 含在 4 分内 | 约 +1 | GitHub 建 PR 时返回 504，PR 实际已建，重跑一次 |
| PR 检查到合入 | 15:51 → 16:20:20 | **29 分** | 4 分 | **+25** | 16:00:40 自动任务合了 #1888，`update-behind-prs` 把 main 合进发版 PR（`6c5072eaf`），第一轮 CI 作废、16:01:10 重跑；`rust-macos` 排队 5 分钟、跑 13 分钟，是合入前的最后一项 |
| 预构建 | 15:50:39 → 16:36:41 | 0 收益 | 省 4–5 分 | 失效 | Windows 预构建 16:06 编好、冒烟也过了，但合并提交的代码树已变，没法用；Mac 预构建 3 次都排不到机器 |
| 第一次 `pnpm release` | 16:20:31 → 17:09:46 | **49 分，全部浪费** | — | +49 | Windows 12 分钟编好并签名；Mac 连续 3 次 15 分钟排不到机器被取消，脚本放弃，什么都没发 |
| 诊断、误触 `--help` | 17:09:46 → 17:12:55 | 3 分 | — | +3 | `release.mjs --help` 被当成真发版，触发 2 个构建，当场取消 |
| 第二次 `pnpm release`：Windows 构建 | 17:13:10 → 17:27:00 | 14 分 | 6.6 分 | +7（不在关键路径） | Rust 缓存命中，单 Build 步骤 11.6 分钟；本周各次都在 10–15 分钟，基准已过时 |
| 第二次：Mac 排队 | 17:13:09 → 17:28:16 | **15 分** | 0 | +15 | 差 7 秒就到 15 分钟上限 |
| 第二次：Mac 构建 | 17:28:16 → 17:45:57 | **17.7 分** | 5.8 分 | **+12** | `rust-cache` 报 `No cache found`：当天把 Tauri 目录搬到 `src/desktop/tauri`，缓存键变了，全量编译 |
| 下载与本机签名 | Win 0:35，Mac 0:21 | 1 分 | 1.2 分 | 持平 | |
| 上传、冒烟、公开 | +33:29 → +35:22 | 1.9 分 | 约 1.5 分 | +0.4 | 冒烟 1:22（基准 0:49），不用预构建时冒烟要等 Mac 编完 |
| 发版后收尾（通道、issue、分享图、官网） | +35:22 → +36:07 | 0.8 分 | — | — | 正常 |
| 官方插件上架 | 17:49:46 → 18:11:38 | **22 分** | 约 5 分 | +17 | 实验插件被市场拒，手动删掉；自动合并没触发，手动合 |

**端到端**：开始封版 15:47:53 → 正式公开并完成全部收尾 17:49:04，共 **2 小时 01 分**（基准约 15 分钟）；算上插件上架到 18:11:38，共 2 小时 24 分。

**最拖慢的三段**：

1. **GitHub Mac 机器排队**（runner 排队）：15:50–17:28 的 7 次 Mac 任务里，6 次 15 分钟没排到机器被取消，最后一次排了 15 分钟。第一次发版 49 分钟整段作废，第二次又排了 15 分钟，**关键路径上约 64 分钟**。GitHub 的注释原文是 macOS arm64 runner "capacity constraints"。前一天 beta.3 也有两次发版运行各挂 3 次（48338761755、48342431460），已经是连续两版。
2. **PR 检查 29 分钟**（PR 检查 + 中途被打断）：#1888 让第一轮 CI 作废（约 10.5 分钟），`rust-macos` 又挤在本来就紧缺的 Mac 机器上（排队 5 分钟 + 跑 13 分钟，比 Windows 的 `rust` 晚 8 分钟完成）。
3. **Mac 构建没有 Rust 缓存**（编译）：17.7 分钟，本周有缓存时约 11–12 分钟，多了约 6 分钟。这是目录搬家后的一次性代价，下一版应该自动恢复。

插件上架的 22 分钟发生在公开之后，不影响用户拿到更新，但要人盯着。

## 2. 本次暴露的问题

| # | 现象 | 根因 | 当场怎么处理 | 浪费 |
|---|---|---|---|---|
| 1 | Mac 构建 6 次被取消，第一次 `pnpm release` 失败 | GitHub 托管 macOS arm64 runner 容量不足（外部）；`ci-build.mjs` 最多重跑 2 次就放弃，已经编好签好的 Windows 也一起丢掉 | 等了一会儿重跑整个 `pnpm release` | 约 64 分 |
| 2 | 发版 PR 开着时 main 前进，预构建作废，PR 的 CI 重跑 | 浮汐桥每晚北京时间 0 点换群二维码（`Fuxi/bridge/fuxi_bridge/groupqr.py`），开 PR 后 5 秒内直接用 API 合并 #1888，不看有没有发版 PR；`update-behind-prs` 随即把 main 合进发版 PR。发版 skill 只要求开 PR 前关掉**已有**的自动合并，管不到之后才出现的自动任务 | 没处理，按新树重编 | CI 约 10.5 分，Windows 预构建约 16 分机器时间 |
| 3 | 只改了文档的提交也让预构建失效 | `matchingPrebuild` 要求代码树完全一致；#1888 改的 `docs/assets/community/*` 是岛屿运行时从 GitHub raw 下载的，不打进安装包 | 没处理 | 同上（Windows 少编一次约 14 分） |
| 4 | 发版 PR 的 `rust-macos` 是合入前最后一项 | 只有版本号和文档的批次不跑本机验证，于是没有 `mac-verified` 标签，CI 又在紧缺的 Mac 机器上跑了一遍 Rust 测试（main 上这些代码已经测过） | 等它跑完 | 约 8 分 |
| 5 | Mac 构建 17.7 分钟 | 目录搬到 `src/desktop/tauri` 后 `rust-cache` 键变了，`No cache found` | 没处理；这次成功后缓存应已重建 | 约 6 分 |
| 6 | `release:open` 报 504 退出 | GitHub GraphQL 建 PR 时超时，但 PR 已经建好；脚本没有回查 | 查到 #1887 已建，重跑 `release:open` 接着用 | 约 1 分 |
| 7 | 重跑 `pnpm release` 时 Windows 又编了一遍 | 没有断点续跑：同一提交上已经成功的 Windows 构建 48591561988 不会被复用 | 没处理（这次 Mac 在排队，Windows 不在关键路径上） | 14 分机器时间，0 分墙钟 |
| 8 | `release.mjs --help` 触发了真发版 | 脚本不认参数白名单，未知参数直接忽略（加上我操作失误） | 当场停进程、取消 2 个构建 | 约 3 分 |
| 9 | autoland 可能在发版期间推 PR，让预构建作废 | autoland 不认发版 PR | 发版前手动卸掉定时任务，发完再装回 | 人工 2 次 |
| 10 | fuyu-plugins#69 构建失败 | `plugin:publish-official` 把实验插件 settings-spotlight 也放进上架 PR；市场只收能在正式环境加载的插件 | 手动从 PR 分支删掉（`b0d40ba`） | 约 10 分 |
| 11 | fuyu-plugins#69 检查全绿、状态 CLEAN 却不自动合并 | 原因没查；上一次的 #68 也是这样 | 手动 `gh pr merge 69 --merge` | 约 10 分 |
| 12 | `Update behind PRs` 在 15:51 出现一次 `startup_failure`（pull_request_target） | 没查 | 无影响（16:00 那次 push 触发的正常跑完） | 0 |

人工环节：用户在睡觉，都由总管兜底——让推手停手、卸装 autoland、判断 Mac 失败是不是代码问题并重跑、修插件 PR 并手动合入。等待命令时，前台工具的 10 分钟上限也让总管多次续等。

## 3. 整改措施

### 发版中或发版后已修的（PR #1890）

| 问题 | 提交 | 测试 | 文档同步 |
|---|---|---|---|
| #8 `--help` 和未知参数 | `fa57972ad` | `tests/scripts/release/release-args.test.mjs` | 不需要 |
| #9 发版期间 autoland 不推 | `59a0147a5` | `tests/scripts/mq/mq-autoland.test.mjs` | **缺**：`fuyu-release` skill 第 6 步和 `fuyu-land` skill 都没写「autoland 发现发版 PR 会自己停」 |
| #10 跳过实验插件 | `4a04c35b3` | `tests/scripts/plugin/publish-official.test.mjs` | **缺**：`fuyu-release` 第 9 步、`fuyu-official-plugin` 没提实验插件不上市场 |
| 推手提出的：CI 被取消时 `mq:verify` 自动重跑 | `2ae66d053` | `mq-verify.test.mjs` | 可选：`fuyu-land` 的排障节 |
| 推手提出的：pwsh 崩了测试不再干等 30 分钟 | `9589bffcb` | 自身就是测试 | 不需要 |

### 还没修、下次发版还会踩的

#1 Mac 排队、#2 自动任务插队、#3 预构建匹配太严、#4 `rust-macos`、#6 504、#7 断点续跑、#11 插件自动合并；#5 要在下一版确认缓存已恢复。

### 应该提前拦截的（在进 CI、上传草稿之前）

- **`release:open` 开 PR 前**：查有没有会在发版窗口里改 main 的自动任务。现在已知的就是浮汐 0 点换二维码；更稳的做法是让自动任务自己检查「有没有开着的 `land/*/release-*` PR」再决定合不合（同 autoland 的做法）。
- **`release:open` 建 PR 报错时**：先用 `gh pr list --head <分支>` 回查，PR 已在就接着往下走，不退出。
- **`release:open` 开 PR 后**：批次只有版本号和文档时直接打上跳过 `rust-macos` 的标签。
- **`dry-run-check.mjs` / 发版前**：跑一次 `plugin:publish-official --dry-run`，有实验插件或会被市场拒的条目当场报出（脚本已跳过实验插件，可以再加一项市场清单校验）。
- **Mac 预构建失败时**：预构建的 Mac 任务因为排不到机器被取消，本身就是「这次 Mac 会难排」的信号。这时应该当场提示，或者自动改走下文的本机 Mac 兜底，不要等到合入后的 `pnpm release` 才发现。

## 4. 提速与流程优化

### P0（成本低、收益高，下次发版前做）

| 方案 | 预计节省 | 涉及文件 |
|---|---|---|
| 浮汐换二维码前检查有没有开着的发版 PR，有就推迟到合入以后（再泛化成「所有自动合并 main 的任务都看这个」） | 撞上时省 CI 约 10 分 + 一次 Windows 预构建（约 14 分） | `Fuxi/bridge/fuxi_bridge/groupqr.py`（浮汐仓库） |
| 发版 PR 只改版本号和文档时跳过 `rust-macos`（`open-pr.mjs` 打标签，或 `ci.yml` 的 scope 判断「Rust 只改了版本号」） | 每次发版 PR 约 8–13 分，并且不再占紧缺的 Mac 机器 | `scripts/release/open-pr.mjs`、`.github/workflows/ci.yml` |
| Mac 排不到机器时不放弃：`ci-build.mjs` 去掉 2 次重跑上限（改成总时长上限，比如 90 分钟），已编好签好的 Windows 不丢 | 省掉整次重跑的约 3 分和 Windows 重编 14 分机器时间 | `scripts/release/ci-build.mjs`、`scripts/release/release.mjs` |
| `release:open` 遇到建 PR 报错先回查 | 1–2 分，少一次人工判断 | `scripts/release/open-pr.mjs` |
| 文档同步：`fuyu-release` 第 6 步写清 autoland 会自动停、浮汐 0 点任务、Mac 排队怎么处理；`release-ci.md` 更新基准（Windows 现在 12–14 分钟） | 0 分，少踩坑 | `.claude/skills/fuyu-release/SKILL.md`、`docs/architecture/release-ci.md` |

### P1（中期，脚本或流水线改造）

| 方案 | 预计节省 | 涉及文件 |
|---|---|---|
| 断点续跑：同一提交和版本上已成功的 Windows / Mac 构建都记进 `prebuild.json`，重跑 `pnpm release` 直接下载 | 重试时省 14–18 分 | `scripts/release/prebuild.mjs`、`release.mjs`、`ci-build.mjs` |
| 预构建按「影响安装包的文件」匹配：两次提交之间只差 `docs/**`（`docs/releases/` 除外，版本历史页会打包它）等不进安装包的路径时，仍用预构建 | main 被文档提交推进时省 14–18 分 | `scripts/release/prebuild.mjs` |
| 本机 Mac 兜底：发版机是 Mac 时，CI 的 Mac 任务第一次因为排不到机器被取消，就在本机编 Mac 版（要先在本机配好自签证书，需要用户操作一次） | 排队时省 15–60 分 | `scripts/release/mac-build.mjs`、`release.mjs` |
| 不用预构建时，Windows 一编完就开始冒烟测试，和 Mac 构建同时跑 | 约 1.3 分 | `scripts/release/release.mjs`、`smoke-test.mjs` |
| 查清 fuyu-plugins 自动合并为什么不触发（规则集或必需检查的名字对不上） | 每次上架约 10 分，少一次人工合 | TixXin/fuyu-plugins 的规则集和工作流 |

### P2（大改动或要权衡成本）

| 方案 | 预计节省 | 代价 |
|---|---|---|
| 发版的 Mac 构建改用 GitHub 付费大 runner（`macos-latest-xlarge` 等，另一个机器池） | 排队基本消失，构建也更快，每次约 15–60 分 | 按分钟计费 |
| 仓库级「发版中」开关（仓库变量或标签）：autoland、`update-behind-prs`、浮汐和以后的自动任务都看它，或者改用 merge queue | 系统性杜绝插队 | 要改几处自动化，merge queue 会改变现有 land 流程 |
| 把 `src/desktop/tauri` 拆成几个 crate 并行编译 | Windows 和 Mac 各省几分钟 | 大重构（`release-ci.md` 原来的判断是不值得） |

## 可派单的待办（等确认）

| 标题 | `--scope` | 验收标准 |
|---|---|---|
| 浮汐换二维码在发版 PR 开着时推迟 | 浮汐仓库 `bridge/fuxi_bridge/groupqr.py`（及其测试） | 有开着的 `land/*/release-*` PR 时不开 PR、不合并，下一次检查再试；测试覆盖 |
| 发版 PR 只改版本号和文档时跳过 `rust-macos` | `scripts/release/open-pr.mjs`、`.github/workflows/ci.yml` | 只改版本号和 `docs/` 的发版 PR 上 `rust-macos` 显示 skipped；改了 Rust 代码的照跑；测试覆盖判断逻辑 |
| 发版时 Mac 排不到机器不放弃，Windows 结果保留 | `scripts/release/ci-build.mjs`、`scripts/release/release.mjs` | 用模拟的连续取消测试：一直重跑到总时长上限才失败；失败前已签好的 Windows 产物会记下来，供下次复用 |
| 重跑 `pnpm release` 复用同一提交已成功的构建 | `scripts/release/prebuild.mjs`、`release.mjs` | 第二次运行日志出现复用提示，不再触发同一平台的构建；测试覆盖 |
| 预构建只在影响安装包的文件变了时失效 | `scripts/release/prebuild.mjs` | 只差 `docs/assets/**` 时仍命中；差 `docs/releases/**` 或源码时不命中；测试覆盖 |
| `release:open` 建 PR 超时后回查 | `scripts/release/open-pr.mjs` | 模拟 504 后 PR 已存在：继续预构建和自动合并，退出码 0 |
| 查清 fuyu-plugins 自动合并不触发 | TixXin/fuyu-plugins `.github/`、规则集（只读排查，修改另议） | 写清原因和修法 |
| 本机 Mac 兜底构建（需用户先配证书） | `scripts/release/mac-build.mjs`、`release.mjs`、`docs/features/updater.md` | `--mac-local` 或自动兜底能在 Mac 发版机上产出签名一致的 app 和 dmg，冒烟通过 |
| 发版文档同步 | `.claude/skills/fuyu-release/SKILL.md`、`.claude/skills/fuyu-land/SKILL.md`、`docs/architecture/release-ci.md` | 写进 autoland 自动停、浮汐 0 点任务、实验插件不上市场、新基准时长 |
