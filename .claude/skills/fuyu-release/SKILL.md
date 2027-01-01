---
name: fuyu-release
description: >
  ALWAYS invoke BEFORE publishing a new version of Fuyu (Tauri desktop) or Fuyu Next (pure Rust)
  in the Fuyu repo — including 发版, 发布, 发 fuyu, 发浮屿, 发旧版, 发 beta, 发测试版, 发正式版,
  发 next, 发 fuyu next, 发 rust 版, 发新版, 出个版本, release, release:next, ship a version.
  Covers routing between Fuyu and Fuyu Next, picking the version number, writing release notes,
  landing the bump and running `pnpm release` or `pnpm release:next`. Not for plugins or npm packages.
---

# 浮屿发版（Fuyu & Fuyu Next）

**先分清发哪条线，绝不发混**（用户定）：

| 产品线 | 触发说法 | 版本与说明位置 | Tag / 通道 | 发布命令 |
|---|---|---|---|---|
| **Fuyu（Tauri 桌面版）** | 「发 fuyu」「发浮屿」「发旧版」「发 fuyu beta/正式版」（未提 next 且无歧义时默认） | `package.json` 四处（`pnpm release:version`）与 `docs/releases/v<版本>.md` | `v<版本>`；`beta` / 正式通道 | `release:version` → `release:share` → `release:open` → `pnpm release` |
| **Fuyu Next（纯 Rust 新版）** | 「发 next」「发 fuyu next」「发 rust 版」「发新版」 | `src/fuyu/app/Cargo.toml`（`[workspace.package].version`）与 `docs/releases/next/v<版本>.md` | `next-v<版本>`；`next-beta-channel` / `next-channel`（均不抢 GitHub Latest） | 改版本与说明合入 `origin/main` → `pnpm release:next --plan` → `pnpm release:next` |

- 用户明说产品线（如「发 fuyu beta」「发 next 0.1.1」「发 next beta」）或上下文明确时，直接按对应线路执行，不停下确认；只有用户只说「发版」且两条线都有大量待发改动、难以判断时，简短确认一次再动。
- 版本类型不明时默认测试版（`-beta.N`），正式版要用户明说。

**发版由置顶的 `[推手] 推 PR 与发版` 会话做**（用户定）：总管不再发版，有置顶推手会话在线时用 `list_sessions` 转过去并停下，别两个会话同时发（会各改一次版本号、互相顶掉发版 PR）；用户直接在当前会话指定由你发且无其他并发发版会话时直接执行。

步骤和命令以仓库为准，这里只排顺序、列判断。开始前读：

- `docs/features/updater.md` 的「发布一个可自动更新的版本」和「撤回有问题的版本」；
- `docs/releases/README.md`：版本号怎么定、发布说明怎么写。

只在配了 updater 签名私钥的机器上发版：`~/.tauri/fuyu/release.json`（Windows 是 `%USERPROFILE%\.tauri\fuyu\release.json`）存在，私钥能用。持有私钥的是仓库管理员 TixXin 的两台机器和协作者 ShengLin1001，哪台都能发；没配的机器上被要求发版时告诉用户换机器，不要另生成密钥，换密钥后已装的客户端都会拒绝更新。

发版前在发版 shell 里 `echo $FUYU_BOT_INBOX`：没设时 `pnpm release` 不会把分享图推给微信 / QQ 机器人（用户要收），先按 `src/bot/README.md`「astrbot_plugin_fuyu_release」设好再发。

**每一步推 Bark 到用户手机**（用户定的）：`pnpm release` 自己推它的每一步；在它之前的步骤（PR 合入时；`pnpm release:open` 自己推「发版 PR 开了」和本机验证没过）由你在那一刻跑 `node scripts/release/notify.mjs "Fuyu v<版本号> · <步骤>" "<一句话>"`。它读 `~/.tauri/fuyu/bark.json`，缺了会报错：先配好再发（格式见 `docs/features/updater.md`「发布一个可自动更新的版本」），用户不在电脑前时靠它知道进度。

协作者发版前要先告诉 TixXin，免得两人各改一次版本号、各写一份说明；他平时在自己的分支上开发，版本号提交可以走分支 PR，合入后在和 `origin/main` 一致的 `main` 上跑 `pnpm release`。

**发版无需停下确认，直接发**（用户定的）：写好说明、生成分享图后直接提交版本号、开 PR、验证合入并跑 `pnpm release`，把版本号、更新要点、分享图路径和 `Manual check:` 项随进度告知用户即可。版本类型不明时默认测试版，正式版要用户明说。

## Fuyu（Tauri 桌面版）发版顺序

1. **在发版目录里做，不在主工作区**：`../Fuyu-release`（主仓库的一个 detached worktree，只用来发版，不在里面开发；没有就 `git worktree add --detach ../Fuyu-release origin/main`，第一次 `pnpm install`）。先 `git fetch origin`。这样主工作区里别的会话没提交的文件、本地 `main` 上没推的提交都不挡发版，也不会混进来。
   - **定这一版带什么**：在主工作区跑 `pnpm mq:pending`（没推的提交）和 `pnpm tasks dirty`（没提交的文件，看是谁的）。本地 `main` 上已提交的改动默认一并带上，工作区干净时直接往下走，不停下问；工作区里别的会话还有未提交文件时，发版目录本身不会带进它们，除非用户明说要等某项未提交改动，否则直接按当前已提交的发。原因：开了发版 PR 再加东西，这一轮验证、PR 的 CI 和预构建全部作废，要重来一轮。
   - 要带上的这批**不先单独验证、不 `mq:land`**：发版目录 `git checkout --detach <本地 main 上要带到的提交>`（本地 `main` 上的提交在发版目录里也看得到；不带这批就用 `origin/main`），直接做第 2–5 步。验证由第 6 步的 `pnpm release:open` 在版本号提交上跑，和 PR 的 CI、预构建同时进行。原因：先验再开 PR，CI 要跑两轮（try 分支一轮、PR 一轮，各 10–15 分钟），预构建也要等到开 PR 才开始。
   - 对一下 `git log --oneline --no-merges <上一个 tag>..HEAD`：草稿里没有的提交补进说明。
2. **定版本号**：看 `gh release list --repo TixXin/Fuyu --limit 5` 和 `package.json`，按 `docs/releases/README.md`。
3. `pnpm release:version <版本号>`：改四处版本号，只更新 `searchIndex.json` / `whatsNewIndex.json` 中的 `since`（把 `"next"` 盖成当前版本号并清理索引中过期的旧 `since`，不改 `.tsx` 等源码文件，避免撞 `release:open` 禁止版本号提交改代码文件的规则），写草稿 `docs/releases/v<版本号>.md`。若 `src/desktop/ui/` 源码里有显式 `since="next"`，它会直接报错退出不改文件（不戳成版本号会让正式版行内「新」角标不亮、后续 `settings:index` 又把它写回 `next`）：发版人在**发版目录 `../Fuyu-release`**、提交 `chore(release): <版本号>` 之前，先跑 `pnpm settings:prune-since <版本号>`（必须显式传新版本号），把改动的源码文件单独提交为 `chore(settings): stamp since="<版本号>"`，再重跑 `pnpm release:version <版本号>`。源码里只剩过期旧版本 `since` 时不拦发版，日后在普通提交里传版本号清理即可。
4. **写说明**：草稿的「更新内容」和 What's New 里已经放了提交自带的 `Release note:` 行，合并、重排，再读没写这一行的提交的正文（不只标题），按 `docs/releases/README.md` 补成中英文，删掉草稿标记。正式版的草稿已经把这一轮各测试版的说明拼好（新的测试版在前，修复合成一组），只要去重、按重要程度重排，再补上草稿里列出的、最后一个测试版之后的提交。说明同时给 Windows 和 Mac 用户看：按其中「平台」一节，只属于一个系统的条目标「（Windows）」/「（Mac）」，快捷键两边不同时都写。在 Windows 上写也要这样，别照 Windows 的习惯写。
5. **生成分享图并直接推进**：在发版目录跑 `pnpm release:share <版本号> --no-open`（不加 `--push`，发版完成后由 `pnpm release` 推给机器人）；向用户简报版本号、说明里的更新要点、分享图路径及草稿注释里的 `Manual check:` 项（标明哪台机器），不等回复直接进入第 6 步。
6. 在发版目录跑 `pnpm test:regression version-history --update-snapshots`（这个回归页把 `docs/releases` 里的说明打包进页面，不更新快照，PR 的 CI 会挂），再 `git add` 四处版本号、说明、`searchIndex.json`、`whatsNewIndex.json` 和这份快照，提交 `chore(release): <版本号>`（第 3 步若有 `chore(settings): stamp since="<版本号>"` 已在其前单独提交，不混进版本号提交；`release:open` 只检查 `HEAD` 这一笔，不冲突）。写一份中文 PR 正文（`## 改了什么` 写版本号、这版的要点和带上的这批改动，`## 关联` 写发布说明文件），然后后台 `pnpm release:open --body <文件>`，日志写到 scratchpad：它合上最新的 `origin/main`，推到 `land/TixXin/release-<版本号>` 开 PR（PR 的 CI 马上开始），开始预构建，再在验证目录用 `pnpm mq:verify <提交> --no-ci` 验这个提交（检查、回归页、`build:exe`），本机验证过了才开自动合并。这批只有版本号和文档时不验证；用户同意不验时加 `--unverified`。在 Mac 上开的 PR、以及只改了版本号和文档的发版 PR（版本文件和 `main` 只差版本号）带 `mac-verified` 标签，CI 跳过 `rust-macos`：Rust 测试已经在 Mac 或 `main` 上跑过，那一项只会再去排本来就紧缺的 GitHub Mac 机器。GitHub 建 PR 报错（如 504）但 PR 其实建好了时，它会按分支查到这个 PR 接着往下走；报出 GitHub 原错误退出才是真没建。
   - 本机验证挂了：PR 开着，但不开自动合并。在主工作区修好、提交；发版目录里把说明拷到 scratchpad，`git reset --hard HEAD^` 丢掉版本号提交（发版目录只用来发版，丢掉是安全的），checkout 新的提交，`pnpm release:version <版本号>`，拷回说明，重做第 6 步；`pnpm release:open` 会把同一个 PR 更新到新的提交。
   - 开了自动合并后，在主工作区后台 `pnpm mq:wait <PR 号>` 等合入（合入后本地 `main` 自动跟上）。没合入就不要往下走。
   - **陷阱**：合入前别的 PR 先合入，这个 PR 会被更新到新的 `main` 上，那批提交就进了这一版，PR 的 CI 重跑；改了进安装包的文件（`docs/`、`tests/`、`.claude/` 以外，`docs/releases/`、`docs/assets/logo/` 也算进安装包）时预构建也作废、`pnpm release` 要重编。所以 `pnpm release:open` 前，用 `gh pr list --repo TixXin/Fuyu --state open --json number,author,autoMergeRequest` 列出**所有**开着自动合并的 PR（协作者的也算，不只总控提的），逐个 `gh pr merge <号> --disable-auto`，告诉开它的会话或人；发版 PR 合入后逐个重新打开。
   - `pnpm mq:autoland` 不用卸：它每轮先看有没有开着的 `land/*/release-*` PR，有就这一轮什么都不做，发版 PR 合入或关掉后自己恢复。
   - 浮汐每晚北京时间 0 点换群二维码，会不看发版 PR 直接把提交合进 `main`：只改 `docs/assets/community/`，预构建还能用，但 PR 的 CI 要重跑一轮。浮汐正在改成等发版 PR 合入后再合；改好之前，0 点前后半小时能不开发版 PR 就不开。
   - GitHub 的 Mac 机器不够时，任务排 15 分钟没排到会被取消（注释写 `not acquired by Runner`），不是代码问题。`pnpm mq:wait` 认得出，自动重跑没过的任务（最多 2 次）；它没在跑时，手动 `gh run rerun <运行号> --failed`，别等。`pnpm release` 的处理见第 7 步。
7. 合入后在发版目录 `git fetch origin && git checkout --detach <合并提交>`，后台运行 `pnpm release`（本机已有一份在跑时它直接退出：同一段对话可能有两个副本在发，见到这个报错就去盯那一份的日志，不要重启），日志写到 scratchpad。它会：代码树和预构建一样、或 `main` 只多了不进安装包的文件时直接用预构建（日志里有 `Using the prebuild`），否则在 GitHub Actions 上编 Windows 和 Mac 版（各约 10–15 分钟，Mac 常要先排队；正式版顺带打出未签名 `.msix` 放到主工作区 `src/desktop/tauri/target/msix/`，不上传 GitHub Release，测试版不打）；下载回来用本机私钥签名，上传草稿并核对 SHA-256，等 `release-smoke.yml` 冒烟测试（用了预构建时 Windows 一编完就开始测，否则测草稿，约 1 分钟），通过才公开（测试版不等 Mac 冒烟，公开后它自己跑，用户定；正式版两边都要过）；然后换主工作区的本机程序、刷新 beta 通道、读回两个通道、把这一版导入官网 fuyu.tix.xin 并读回、在 issue 下留言，关联任务都完成且未标 `keep-open` 的 issue 顺手关掉。拿不准参数就跑 `pnpm release --help`：它和不认识的参数都只打印用法后退出，不会开始发版。
   - **Mac 排不到机器**：`pnpm release` 一直重跑到 90 分钟才放弃，已经编好签好的 Windows 包留着。发版机是 Apple 芯片 Mac 且证书配好了（`node scripts/release/mac-local.mjs check` 打 `✓`）时，GitHub 第一次因为没机器取消 Mac 构建，它就改在本机编，签名和 CI 一样；没配好只提示一次、继续在 GitHub 上重跑。配证书要用户在钥匙串里操作一次，步骤见 `docs/features/updater.md`「在本机编 Mac 版」，不要替用户动钥匙串。已经知道 GitHub 排不上时，直接 `pnpm release --mac-local`。
   - **用户说「本地」**（「发版 本地」「发 beta 本地」「本地发」，用户定的）：第 7 步改跑 `pnpm release --local`，其余步骤照旧。在 Mac 上它把 Windows 版交给 winrel 编、拉回签名，Mac 版在本机编，不用 GitHub 构建也不用预构建；在 Windows 上它本机编 Windows 版，Mac 版仍在 GitHub 上编。要求整个工作区干净；winrel 连不上或编挂了什么都不发布，告诉用户，用户同意再去掉 `--local` 重跑。没说「本地」就照常用 GitHub：正常发版时构建已经藏在预构建里，本地编不更快。细节见 `docs/features/updater.md`「Mac 上的 `--local`」。
   - **重跑 `pnpm release`**（失败后或被打断）：同一版本、同一代码树上已经编成功的 Windows / Mac 构建直接复用（日志 `Reusing the … build that already succeeded`），只补编缺的那边，所以失败后直接重跑，不要加 `--no-prebuild`。
8. **看日志，不只看退出码**（管道到 `tail` 时退出码总是 0）。要看到 `✓ Published`、`✓ Channels read back` 和 `Uploaded to the QQ bot inbox`；最后一行缺了就是没推分享图，按日志末尾的提示补推。
9. **检查官方插件自动上架（用户定）**：发版完成后跑 `pnpm plugin:publish-official --dry-run`，有未上架或版本落后的官方插件直接跑 `pnpm plugin:publish-official --yes` 发起 `TixXin/fuyu-plugins` 上架 PR，防止随主程序合入的新官方插件漏上架。`package.json` 里 `fuyu.experimental` 非空的官方插件会被跳过（日志打 `[skip]`）：市场审核不收这类插件，放进上架 PR 只会让它挂，别手动加回去；去掉实验项后下一次运行自动补上。正式版还要确认日志末尾给出 `Microsoft Store package ready: …`，提醒用户将该 `.msix` 上传到 Partner Center 提交商店更新（见 `docs/features/microsoft-store.md`「已上架与后续发版更新」）。

## Fuyu Next（纯 Rust 新版）发版顺序（`pnpm release:next`）

脚本在 `scripts/release/next/publish.mjs`（规划逻辑 `plan.mjs`），工作流在 `.github/workflows/release-next.yml`；**只允许发布已经是 `origin/main` 祖先的提交**，所以版本号和发布说明必须先合入 `origin/main`。

1. **定版本号**：跑 `gh release list --repo TixXin/fuyu --limit 10` 看最新的 `next-v*` 与 `src/fuyu/app/Cargo.toml` 的 `[workspace.package].version`；测试版用 `X.Y.Z-beta.N`（推 `next-beta-channel`），正式版用 `X.Y.Z`（推 `next-channel`，且高于现有 beta 时同步刷新 `next-beta-channel`）。所有 `next-*` Release 都带 `--prerelease --latest=false`，不会把 GitHub 仓库的 Latest 盖成 Next。
2. **改版本并写说明（在 `../Fuyu-release` 或干净提交）**：
   - 更新 `src/fuyu/app/Cargo.toml` `[workspace.package]` 下的 `version = "<版本号>"`（不碰根 `package.json` 和旧版 Tauri 版本文件）。
   - 新建 `docs/releases/next/v<版本号>.md`（参照 `docs/releases/next/v0.1.0.md`：中英文双份，首行直链指向 `next-v<版本号>` 下的 `Fuyu_<版本>_x64-setup.exe`、`Fuyu_<版本>_x64-portable.zip`、`Fuyu_<版本>_aarch64.dmg`；只写用户可感知变化，不写内部文件名/任务号）。
   - 提交为 `chore(release-next): <版本号>`，走 PR 合入 `origin/main`（只改 `src/fuyu/app/` 与 `docs/releases/next/` 时走 `--unverified`，靠 PR CI 把关；合入后推进本地 `main`）。
3. **预检计划**：在 `origin/main` 包含该提交后跑 `pnpm release:next --plan`（可加 `--revision <提交>`），核对输出的 `version`、`release: next-v<版本号>`、`channels` 无误且目标 tag 尚未存在。
4. **构建、签名与发布**：先跑 `node scripts/release/notify.mjs "Fuyu Next v<版本号> · 开始发版" "启动 release-next.yml 构建 Win/Mac 包"`，再运行 `pnpm release:next`（日志写到 scratchpad，前台等到出结果）。它会自动触发 `release-next.yml` 编 Windows（setup + portable）与 macOS（dmg + app.tar.gz）、下载回来用本机签名私钥签 `.sig`、生成 `latest.json` 与 `SHA256SUMS.txt`、建草稿并校验每个资产 SHA-256、公开 Release、更新 `next-beta-channel` / `next-channel` 并回读验证。
   - 只验证构建与签名不公开时加 `--no-publish`；复用已跑好的 workflow run 加 `--run <run_id>`。
   - **GitHub 排不到 Mac 机器**：包在自己的机器上编，再用 `pnpm release:next --revision <提交> --from <文件夹>` 发。在主工作区分别经 `pnpm heavy` 跑 `src/fuyu/app/packaging/windows/build.mjs`（转到 winrel）和 `src/fuyu/app/packaging/mac/build.mjs`（`FUYU_HEAVY_REMOTE=off`，加 `--sign`、`--notarize`、`--dmg`），都带 `--identity next --commit <提交>`；再照 `release-next.yml` 的「Collect and check」改名、打 `.app.tar.gz`、验签名和公证。脚本核对不了包是从哪个提交编的，两边必须写同一个完整提交号。
   - 公开后它自动画更新图推到群里（用户定，和旧版一样），日志要看到 `Posted to the WeChat group`；没推成按日志给的命令补。说明里有实测数字的改进单独成一节、数字写进加粗短语：图上每条只画加粗短语。
   - **别删 `next-channel`、`next-beta-channel` 两个 Release**：它们只有一个 `latest.json`，看着像空版本，却是所有已装用户检查更新的地址，删了就报 404。刚更新完读回旧版本是 GitHub 的缓存，等几分钟再读。
   - 发布完成看到 `Published next-v<版本号>` 后再推一条 Bark 告知用户 Release 链接与通道回读结果。
   - **正式版公开后改下载链接**：README 里的安装包是写死版本的直链，不会自己跟上。`git grep -l 'next-v<上一版>' -- README.md docs/readme docs/plugins/next` 列出文件，把标签和 `Fuyu_<版本>_` 文件名一起换成新版本，单独提交。公开前别改，链接会 404。
   - **正式版公开后让官网跟上**：`cd ../fuyu-desktop && pnpm next:import <版本>`，它核对校验和后把安装包放到官网服务器，下载按钮 5 分钟内换成新版，不用部署。不跑的话官网一直给旧版。别用 `releases:import`：那份清单也管 Fuyu 的自动更新，会把老用户升成 Fuyu Next。测试版不导入。

## 出问题

- **Mac 包赶不上，先发 Windows**：苹果一次公证约 30 分钟，一版要两次，`release-macos.yml` 上限 150 分钟。用户同意先发时用 `pnpm release --no-mac`，说明开头的下载行只留 Windows，删掉 Mac 安装那句；之后照 `docs/features/updater.md`「补 Mac 包」补进同一个版本，不另发版本号。
- **Intel 包没跟上**：日志里 `its Intel Mac version is not complete`，或发布页上没有 `_x64.dmg`：跑 `pnpm release:intel <版本号>` 补进同一版（可重复跑）。是编译错误就先修好，随下一版发。
- CI 构建失败：什么都不会发布。看日志里的运行地址；GitHub Actions 整体不可用又急着发时，`pnpm release --local`（见第 7 步「用户说『本地』」）。
- 发版目录被删了或坏了：`git worktree prune`，再按第 1 步重建。
- 冒烟测试没过：Release 停在草稿，不会公开。看日志里的运行地址；修好后发下一个版本号，草稿用 `gh release delete <tag> --repo TixXin/Fuyu` 删掉（只删草稿，已公开的不删）。
- 已公开但通道核对不对，或版本本身有问题：按 updater.md「撤回有问题的版本」，先告诉用户再动。
- 最后报「the official site is behind」：GitHub 已发好，官网没导入。客户端先读官网、读到就不看 GitHub，不补的话用户收不到这一版。按日志给的命令在 `fuyu-desktop` 跑 `pnpm releases:import <tag>`（要它的 `.env.deploy`），再看 `https://fuyu.tix.xin/api/update/beta/latest.json`。
- 版本号已存在：脚本会拒绝；换更高的版本号，不要覆盖。

## 回报

中文，简短：Release 地址；构建、冒烟测试、通道核对的结果；本机主工作区的 release 程序已换成新版本（不用再 `build:exe`；桌面快捷方式不动）；正式版附上 `src/desktop/tauri/target/msix/` 里的 `.msix` 路径提醒上传 Partner Center；留言了哪些 issue；说明里写了哪几项（一句话）；分享图推给机器人了没有；版本号提交的提交号。没跑或失败的步骤照实说。
