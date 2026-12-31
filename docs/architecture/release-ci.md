---
status: active
last_reviewed: 2026-12-10
---

# 发版：构建在 GitHub，签名在本地（F35）

2026-11-14 用户定方向（issue 223，方案 A）。

## 做法

| 步骤 | 在哪 | 用到的密钥 |
|---|---|---|
| Windows 构建（EXE、MSI、`fuyu.exe`） | `release-windows.yml`，windows runner | 无。公钥本来就写在 `tauri.conf.json` 里 |
| Mac 构建（`.app`、dmg） | `release-macos.yml`，macOS runner | Developer ID Application 证书和 App Store Connect API key（公证用），共 6 项仓库级 Secrets |
| updater 签名（`.sig`） | 跑 `pnpm release` 的、持有私钥的电脑 | updater 私钥，**不上 GitHub** |
| 上传草稿、冒烟测试、公开、刷新通道 | 本机脚本 + `release-smoke.yml` | `gh` 的登录 |

`pnpm release` 先确认当前提交已在 GitHub 上，同时触发两个构建，等它们跑完，把产物下载到 `src/desktop/tauri/target/publish/release`（Windows 的布局和本机构建一样：`bundle/nsis`、`bundle/msi`、`fuyu.exe`），本地签名后照旧生成 `latest.json`、上传、冒烟测试、公开。`--local` 保留在本机编 Windows 版的旧做法，GitHub Actions 不可用时兜底。

代码：`scripts/release/ci-build.mjs`（触发、等待、下载、签名）、`windows-build.mjs`（Windows 产物和 CI 里的配置）、`mac-build.mjs`。

## 为什么这样分

- **updater 私钥**：拿到它就能给所有已装用户推一个"更新"，用户不用点任何东西。GitHub Secrets 对有 Write 权限的人、对 workflow 里用到的第三方 action 都不是绝对隔离的，所以它只留在持有它的人的电脑上（仓库管理员和协作者 ShengLin1001，见 updater.md「签名密钥」）。签名只是对几个文件跑 `tauri signer sign`，不需要构建环境。
- **构建**：不需要任何秘密，放 CI 后发版不再依赖某一台电脑的工作区，别的会话没提交的文件也不再挡住发版（以前要开临时 worktree）。
- **Mac 证书**（2026-12-11 起是 Developer ID Application，之前是自签名）：浮屿在 Mac 上按这张证书认应用，用它签的程序会继承用户给浮屿的辅助功能和屏幕录制授权，自签名时期因此放在 Environment `release`（只允许 `main` 上的 workflow 读）。换成 Developer ID 后的 6 项（`MACOS_*` 三项、`APPLE_API_*` 三项）现在是仓库级的，Environment `release` 里没有 Secrets（2026-12-14 用 `gh secret list` 核对）；建议用户哪天重新填进 Environment，别的分支上改 workflow 就读不到。

Environment `release` 只允许 `main`（2026-11-14 建）。Environment 里的同名 Secret 会盖住仓库级的，**不要对它跑 `node scripts/macos/self-signed-cert.mjs --upload`**：那会让下一版 Mac 包用自签名证书、不再公证。脚本看到仓库里有 `APPLE_API_*` 就拒绝上传。换证书由用户本人操作。

同一天用 `pnpm release --no-upload` 走了一遍 Windows：CI 构建（run 43555842665，没有缓存约 11 分钟），下载到 `target/publish/release`，本机签出 EXE、MSI 的 `.sig`，`latest.json` 有三个 Windows 条目。第一次真正用这套流程发版时，再看测试版通道能不能从 CI 构建的包更新上来。

## 签名前核对（D258，2026-12-21）

私钥留在本机挡住了「偷私钥」，挡不住「借私钥签」：本机会给 runner 编出的东西签名。所以签名前先确认产物来自这次发版派出的那次运行：

- 两个构建工作流的 `run-name` 是 `<工作流名> <版本号> at <提交>`，由 GitHub 在运行开始前按输入算出。`pnpm release`、`release:prebuild` 按这个标题认领运行，不再只认「这之后最新的一次」，两人同一分钟触发也不会认错。
- 下载前用 `gh api` 读运行（`scripts/release/ci-artifact.mjs`）：工作流文件是 `.github/workflows/release-windows.yml` / `release-macos.yml`、`workflow_dispatch`、`main`、标题对得上版本号和提交、触发人是本机 `gh` 登录的账号、运行成功，`head_sha` 在 `main` 里。不要求 `head_sha` 等于要发的提交：工作流从 `main` 派发，`head_sha` 是派发时 `main` 的最新提交（工作流文件取自那里），要编的提交走 `revision` 输入，预构建时它还在 `land/…` 分支上。复用的运行按当初派发它的提交核对（`prebuild.json` 的 `revisions`）。
- 产物不再用 `gh run download`，改为按 artifact 下载 zip，SHA-256 和 GitHub 记录的 `digest` 一致才解压，文件名带 `..` 或绝对路径的拒绝。
- 发布相关四个工作流的 actions 都钉到 40 位提交 SHA，注释写对应的版本；升级时一起改 SHA 和注释。
- updater 签名带版本号：`tauri signer sign --app-version <版本号>`，受信注释里多一个 `version:` 字段；签完读回 `.sig` 核对，`make-latest-json.mjs` 写清单前再核对每个平台的签名版本号等于清单的 `version`。D254 起客户端升级时要求这个字段且与清单一致；之前的客户端只在字段存在时比对，版本号一致就照常放行，同一份签名两边都能用。
- Homebrew tap：写之前核对 Release 已公开、不是测试版、标签和版本号一致，cask 的 SHA-256 和本机 dmg 一致（手动重跑时下载发布页上的 dmg 来比）；写之后核对这次提交只改了 `Casks/fuyu.rb`。

这些只证明「产物来自本仓库 `main` 上的这个工作流、编的是这个提交」，runner 上某个 action 被投毒时照样会被签。还要靠仓库设置：Mac 证书和公证密钥移进 Environment `release` 并加审批人、打开不可变发布、给 `v*` 和 `beta-channel` 加标签规则、给 `TixXin/homebrew-fuyu` 的 `main` 加保护、打开「必须钉 SHA」。

## 谁能做什么

| 谁 | 能做的 |
|---|---|
| 外部贡献者（fork 的 PR） | GitHub 不把任何 Secrets 给 fork 的 PR；碰不到密钥 |
| 协作者（Write） | 能手动触发两个构建 workflow，拿到的是没签 updater 的安装包；发不了版，因为没有 updater 私钥 |
| 仓库管理员 | 在持有 updater 私钥的电脑上跑 `pnpm release` |

## 提速（F37，2026-11-14）

0.3.8 的实际用时：版本号 PR 4 分钟，Windows CI 6.6 分钟，Mac CI 5.8 分钟（两边同时），下载、签名、上传约 1.2 分钟，冒烟测试 49 秒；写正式版说明另外约 15 分钟。

**这个基准已过时（2026-12-10 更新）**：2026-12 第二周的发版构建，Windows 每次 10–15 分钟（Rust 缓存命中时单 Build 步骤约 11.6 分钟），Mac 有缓存时约 11–12 分钟。v0.3.17-beta.4 的 Mac 没有 Rust 缓存（当天 Tauri 目录搬到 `src/desktop/tauri`，缓存键变了），全量编译 17.7 分钟；下一版应已恢复。关键路径上更大的变数是 GitHub 的 macOS arm64 机器排队：那一版 7 次 Mac 任务里 6 次排 15 分钟没排到被取消，端到端用了约 2 小时。时间轴、问题和整改见 [workflow/release-retro-v0.3.17-beta.4.md](workflow/release-retro-v0.3.17-beta.4.md)。

- **预构建**：`pnpm release:prebuild`（`scripts/release/prebuild.mjs`）在版本号提交推上 `land/…` 分支之后马上触发两边的构建（`pnpm release:open` 开完 PR 自动跑它，D121.6），把版本号、提交、代码树和两次运行的编号记在 `src/desktop/tauri/target/publish/prebuild.json`。PR 合入后 `pnpm release` 比较合并提交的代码树：一样就下载这两次运行的产物（签名仍在本机），不一样（合入时 `main` 又进了别的提交）就照常重新构建；`--no-prebuild` 强制重新构建。两次提交之间只差不进安装包的文件时也算一样（`db93fc481`）：`docs/`（`docs/releases/`、`docs/assets/logo/` 除外，前者被版本历史页打包、后者被关于页引用）、`tests/`、`.claude/`；读不出差异也按变了算。构建和 PR 的 CI 重叠，一次发版约省 4–5 分钟。发布成功后删掉记录。 Intel Mac 版也在这时开始编，但不记进 `prebuild.json`：`pnpm release` 按运行标题认领（`mac-build.mjs` 的 `findIntelRun`）。
- **断点续跑（`ea502a1fb`、`aede27690`）**：`pnpm release` 里 Windows 或 Mac 构建一在 GitHub 上成功，就把运行编号写进 `prebuild.json`，下载签名后的文件连同 SHA-256 清单放进 `target/publish/prebuilt/`。同一版本、同一代码树上再跑 `pnpm release`，有记录的那边直接复用（日志 `Reusing the … build that already succeeded`），只编缺的那边；没成功过就失败的运行从记录里删掉，下次重新编。
- **Mac 排不到机器（`ea502a1fb`、`07d45558e`）**：GitHub 因为没有 macOS arm64 机器取消 Mac 构建（`not acquired by Runner`）时，`pnpm release` 不再只重跑 2 次，而是重跑到 90 分钟（`FUYU_RELEASE_GIVE_UP_AT` 让并行的下载共用一个截止时间）。发版机是 Apple 芯片 Mac，钥匙串里有 Developer ID 证书、也设好了公证用的 `APPLE_API_*` 环境变量时，第一次被取消就改在本机编：配置、`tauri build --bundles app,dmg`、签名身份和公证都和 `release-macos.yml` 一样，缺一样就拒绝发。`--mac-local` 从一开始就在本机编。证书和环境变量怎么准备见 [updater.md「在本机编 Mac 版」](../features/updater.md)，`node scripts/release/mac-local.mjs check` 看配好没有。`pnpm mq:wait` 仍是最多重跑 2 次。
- **Mac 公证要等**：苹果一次公证约 30 分钟（2026-12-14），一版要公证 `.app` 和 dmg 两次，所以 `release-macos.yml` 的任务上限是 150 分钟，dmg 提交后每分钟查一次结果，断网不算失败。等不及时先用 `--no-mac` 发 Windows，再按 [updater.md「补 Mac 包」](../features/updater.md) 补上。
- **发版 PR 跳过 `rust-macos`（`b34d83c5e`）**：除了在 Mac 上本机验证过的，`release:open` 还给只改了 `docs/**`、两个设置索引、版本历史快照和四处版本文件（且这些文件和 `main` 只差版本号）的发版 PR 打 `mac-verified`；批次不再符合时把标签摘掉。
- **建 PR 报错时回查（`a248f964d`）**：`gh pr create` 报错（如 504）后，`release:open` 按分支查开着的 PR，最多 4 次、间隔 5 秒；查到就补上标题、正文和标签，照常预构建、验证、开自动合并，查不到才带着 GitHub 的原错误退出。
- **提前下载（D119，2026-11-22）**：`pnpm release:prebuild` 记下两次运行后，默认起一个后台进程（`scripts/release/prefetch.mjs`），等两个构建跑完就把 Windows、Mac 两份产物**同时**下载、用本机私钥签名到 `src/desktop/tauri/target/publish/prebuilt/<Windows 运行编号>/`，每份写一个清单记下每个文件的 SHA-256 和各段用时，日志在同目录的 `download.log`；`--no-download` 关掉。`pnpm release` 用预构建时：后台还在下就等它下完；没下或下失败的那份当场两份并行再下一次；清单的运行编号、版本对得上、拷进发布目录后哈希也对得上才用（日志里有 `downloaded and signed ahead`），否则照旧下载。发布成功后连同 `prebuild.json` 一起删掉。
- **一个 PR（D121.6）**：要带上的这批提交不再先 `mq:land`，版本号提交接在验过的那批后面，`pnpm release:open`（`scripts/release/open-pr.mjs`）一起推、开 PR、开始预构建。这批代码和版本号只走一轮 CI，预构建在开 PR 时就开始，0.3.13-beta.1 那样先合代码再开发版 PR 要多等约 6 分钟。
- **冒烟测试提前（D121.7）**：后台下载在 Windows 构建一跑完就用这次运行的安装包（`build_run`）开始 `release-smoke.yml`，运行编号记在下载目录的 `smoke.json`；`pnpm release` 等这一次的结果，不再上传草稿后另起一次。发布时只是给安装包加 `.sig`，测的和发的是同一个文件。
- **官网导入并行（D121.8）**：公开后官网导入在后台开始，和刷新通道、读回、issue 留言、分享图同时跑，最后才等它。
- **计时**：`pnpm release` 的 `✓` 行带 `[+分:秒]`（相对开始），下载 CI 产物拆成「等构建跑完」「下载（大小、速度）」「签名」三段，退出时（含失败）打一张 `Time per stage` 表（`scripts/release/timing.mjs`）。2026-11-22 在 Mac 上单独测过下载：Windows 产物 52.5 MB 用 39 秒，Mac 37.6 MB 用 42 秒（约 1.3 MB/s），两份合计不到 1.5 分钟；v0.3.12-beta.4 那次下载加签名的约 6 分钟里其余时间花在哪，下次发版看这张表。
- **正式版说明**：`pnpm release:version` 出正式版时读 `docs/releases/v<版本>-beta.*.md`，把各测试版的「更新内容」/ What's New 按新到旧拼进草稿，修复合成一组；提交列表只列最后一个测试版之后的提交（`scripts/release/beta-notes.mjs`）。
- **issue 留言**：同时最多 6 个（`after-release.mjs` 的 `tellIssues`），0.3.8 那样 21 个 issue 从一个个发变成几批。
- **等 CI 时 GitHub 报错**：`gh run watch` 中途退出时先用 `gh run view` 查真实状态，还在跑就接着等（PR #248）。

**Windows 编译为什么还要 4 分钟**：0.3.8 那次 Rust 依赖全部从缓存恢复，`Compiling` 只有 `fuyu` 这一个 crate，编了 3 分 55 秒；打包 NSIS 和 MSI 约 35 秒。瓶颈是一个大 crate 在 4 核的免费 runner 上做 release 优化。没改编译选项：release 默认已经是 `codegen-units = 16`、不开 LTO，开 LTO 只会更慢；降优化等级会让用户拿到的程序变慢。真要再快只有两条路：换 GitHub 的大核 runner（按分钟收费），或者把 `src/desktop/tauri` 拆成几个 crate 让它们并行编译（大重构）。现在都不值得。

## 没做的

- 插件签名搬到 `TixXin/fuyu-plugins` 的 CI（另一个仓库，单独的任务）。
- Windows 的 Authenticode 签名（SmartScreen）。以后用 Azure Trusted Signing 时可以在 CI 里用 OIDC 签，不用存私钥。
- Environment 的 Required reviewers：现在只限分支，不要求每次审批，发版不会卡在等人点按钮上。协作者多了之后可以加。
