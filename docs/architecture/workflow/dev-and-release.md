# 开发版和正式版同时开

[开发与合入流程](../workflow.md) 的细则：开发版的独立身份、数据和凭据的副本、Mac 上开发版的签名、Agent 状态怎么读、两个岛抢快捷键和端口时谁让谁。

Mac 上平时用 `pnpm dev:app`（`tauri dev --no-watch`）起开发版：前端照样热更新，Rust 改了不自动重编，要看 Rust 改动时自己停了再起。主工作区里十几个会话一直在改 `src/desktop/tauri/`，开着文件监视时每改一个 `.rs` 文件就在本机重编一次（2026-12-04 起，见 [mac-zero-local-build.md](../../research/macos/mac-zero-local-build.md)）。

新版（`src/fuyu`）用 `pnpm dev:next`：编主程序和 `bundled.json` 里的插件，再把开发版开起来，Ctrl+C 退出。默认盯着源码：设置布局和插件就地刷新，主程序编过了自动重启，`--no-watch` 关掉。2026-12-26 起 `bundled.json` 是空的（用户定：先做底座和基本功能，官方插件全停），所以全新的数据目录开起来一个插件都没有。开发版里装了并且开着的官方插件，监听时自动用本地源码，保存后就地换上；在设置里关掉的不编也不打开（名单从数据目录的 `engine/roster.json` 读，`scripts/next/installed.mjs`）。要试没装或关着的用 `--plugin <文件夹名>`，不往名单里加。默认在本机编；Mac 上加 `--win` 才转到远程 Windows 编，编出来的是 Windows 版，留在那边，不启动。只重编内容变了的插件；`sdk/` 变了会全部重编（14 个约一分半），主程序先开、插件后换。主程序里画界面的库（GPUI、排版、图标，名单在 `scripts/next/dev.mjs` 的 `DRAWS_THE_SCREEN`）按优化编，画一帧快 3 到 4 倍，动画不容易掉帧；只有 `dev:next` 这样，测试、拍图和 CI 照旧，所以升级 GPUI 后第一次要多编几分钟。成品放在 `src/fuyu/app/target/dev/`，和共用的编译目录分开，开着时不挡别的会话编译。数据在 `com.tixxin.fuyu-next.dev`，和装着的浮屿分开。`--no-plugins` 只编主程序，`--build-only` 只编不开。没编过时开上次编好的那份。人自己跑时可以改自己的配置（例如点「接管」）；代理跑、或设了 `FUYU_NEXT_HOME`、`FUYU_USER_HOME` 时照旧只许改测试目录。

`pnpm tauri dev` 起的开发版和安装的正式版可以同时开着（F38、F39）。调试构建默认用独立身份 `com.tixxin.fuyu.lane-1`（`src/desktop/tauri/src/dev_lane.rs`），单实例锁、数据目录、WebView2 的数据目录和进程组、凭据都和正式版分开：

- 启动前只停本仓库 `src/desktop/tauri/target/debug/` 里的 `fuyu.exe`（`scripts/build/stop-running-island.mjs` 按可执行文件路径判断），安装的正式版和别处的岛屿不动。
- 岛默认放在中间；只有正式版在跑、并且开发版放中间会和正式版的岛撞上时，才让到屏幕左侧四分之一处（F39.6，`src/desktop/tauri/src/dev_lane/beside.rs`）。正式版在不在跑看它的单实例锁：Windows 查命名 mutex `com.tixxin.fuyu-sim`；Mac 的锁是 `/tmp/com_tixxin_fuyu_si.sock`，连上去会让正式版把岛弹出来，所以只看这个文件在不在，再加上正式数据目录的 `fuyu.lock` 是本机、心跳没过期。正式版的岛在哪：用 `fuyu.lock` 里的 pid 找它宽 820 的舞台窗口。正式版在跑但找不到窗口（例如收进了托盘）时照旧让开。开发版每 3 秒看一次，结果变了就滑到新位置。设 `FUYU_DEV_LANE_CENTER=1` 则始终放中间。
- 想再开一个互不相干的开发版，设 `FUYU_DEV_LANE=<2–999>`（改名前的 `FOCUSD_DEV_LANE*` 也认，见 [contracts.md](../contracts.md)「改名兼容（D17）」）。
- 要用正式身份和正式数据跑调试版（调数据迁移、开机自启这类只有正式身份才做的事），设 `FUYU_DEV_SHARED_IDENTITY=1` 再 `pnpm tauri dev`。这时和 F38 之前一样：启动前停掉所有岛屿，不能和正式版同时开。两个变量 `stop-running-island.mjs`、`pnpm lab` 和 Rust 读的是同一套规则。
- `cargo test`、release 构建和通知验证（`FUYU_VERIFY_NOTIFICATIONS`）不受影响；`tauri build --debug` 出的调试版也是独立身份。

数据是正式数据的一份副本（F39.3）：开发版第一次启动时把正式数据目录（`FUYU_HOME` → `home.json` 指针 → `~/.fuyu`）复制到 `%APPDATA%\com.tixxin.fuyu.lane-<n>`，之后各改各的，不同步。

- 不带过来的：锁文件和数据目录指针、两个迁移状态文件（带着 `home-migration.json` 会把 Agent 钩子改指向开发版目录）、审批 / 本地接口 / 实验台的端口配置、`agent-` 开头的文件和文件夹（钩子脚本的产物、远程主机配置）、钩子脚本、SSH 隧道配置、微信的状态、缓存，以及剪贴板历史和图片、截图（用户 2026-11-15 定）。清单在 `src/desktop/tauri/crates/fuyu-kernel/src/dev_lane/data_copy.rs` 的 `carried`。
- 复制过来的 `settings.json` 里关掉了 QQ、微信、邮件提醒和手机推送，免得同一件事两个岛各提醒一次；要在开发版里调这些功能，到设置里再打开。
- 目录里原来就有数据（例如 lane 时期留下的）时，旧目录和旧的 WebView2 数据目录改名成 `….before-copy-<毫秒时间>` 留着，不删；确认不要了自己删。
- 做没做过记在开发版数据目录的 `dev-copy.json`（`{ credentials, data, from, at }`）。想重新复制一份：关掉开发版，删掉 `dev-copy.json` 再启动（现在的开发版数据会被改名留着）。

凭据是分开的（F39.2）：开发版的邮箱、日历、翻译、套餐用量、Bark 和插件凭据存在带 `lane-<n>` 的服务名下，第一次启动时从正式版复制一份，之后在开发版里删改不影响正式版；正式版后来新加的账号不会自动过来（把 `dev-copy.json` 里的 `credentials` 改成 `false` 再启动会补上没有的）。Mac 上不复制，要重新输入。

Mac 上开发版的签名（G1.34）：钥匙串条目的「始终允许」认的是读它的程序的签名。链接器给 `target/debug/fuyu` 的是 ad-hoc 签名，每次重编都变，日历、Bark、套餐用量、Claude Code 凭据这些钥匙串条目就每次重编后都弹授权框。光换成固定的指定要求还不够：条目的分区列表（partition_id）在签名带 Team ID 时记 `teamid:<团队>`，没有 Team ID 时记的是 `cdhash`，自签名证书没有 Team ID，重编后照样对不上。所以开发版要用一张带 Team ID 的 Apple Development 证书签，免费的就行。

做法：`tauri.macos.conf.json` 的 `build.runner` 指向 `scripts/macos/dev-cargo.sh`，tauri 调它代替 cargo（`tauri dev` 传 `run …`，`tauri build` 传 `build …`）。debug 的 `run` 先编译、重签 `target/debug/fuyu`（标识 `com.tixxin.fuyu.dev`），再交给 `cargo run`；debug 的 `build` 编译后重签；release 原样交给 cargo，不重签，`pnpm build:exe` 和发布的签名照旧。

- 用哪张证书：`security find-identity -v -p codesigning` 里第一个名字以 `Apple Development:` 开头的有效身份（不写死），在登录钥匙串里，签出来是 `identifier "com.tixxin.fuyu.dev" and anchor apple generic and certificate leaf[subject.CN] = "Apple Development: …"`，`codesign -dv` 能看到 `TeamIdentifier`。没有这样的证书时退回自签名开发证书，并打一行 `[dev-signing] no Apple Development certificate …` 警告：这时钥匙串仍会在每次重编后要求授权。
- 建一张免费的 Apple Development 证书：Xcode → Settings → Apple Accounts，用自己的 Apple 账号登录（不用付费的开发者计划），选中个人团队（Personal Team）→ Manage Certificates → 左下角 + → Apple Development。建好后跑 `security find-identity -v -p codesigning`，应该列出 `Apple Development: <账号> (<编号>)`。
- 列不出来、或 `codesign` 报 `unable to build chain to self-signed root`：缺 Apple 的中间证书 WWDR G3。到 https://www.apple.com/certificateauthority/ 下载 `AppleWWDRCAG3.cer`，双击装进登录钥匙串（或 `security import AppleWWDRCAG3.cer -k ~/Library/Keychains/login.keychain-db`），再查一次。
- 自签名开发证书第一次需要时自动生成，和它专用的钥匙串文件、两个随机密码一起放在 `~/.tauri/fuyu/macos-dev/`，和以前发布用的自签名证书（`~/.tauri/fuyu/macos/`，已停用）分开；不导入登录钥匙串，不改钥匙串搜索列表。
- 源码一变 `tauri dev` 就重启，它只强杀 runner 那个 `sh`，`run` 前那次编译由 `dev-cargo.mjs` 起的 cargo 不会跟着停。所以 `dev-cargo.mjs` 每 250 毫秒看一次父进程，父进程没了就把 cargo 和它下面的 rustc 一起结束。以前别的会话 `mq:sync` 一次改几十个文件，开发版接连重启，旧编译成了孤儿，几份编译抢 `target` 的锁，终端里一直是 `Blocking waiting for file lock on build directory`。
- 签的是 cargo 的原件 `target/debug/deps/fuyu-<hash>`，再复制成 `target/debug/fuyu`（先写旁边的临时文件再改名：系统按文件缓存签名，原地改写上次跑过的文件，下次启动会被杀掉）。cargo 每次编译或 `cargo run` 都会从 deps 重新复制一份盖过它，只签外面那份会被冲掉。
- 先编译那一步要带 `--bin fuyu`（tauri 没传 `--bin` 时由脚本补上）：workspace 的 `default-members` 里还有 `fuyu-cli` 等别的包，不带它就编整个 workspace，fuyu 的 `deps/fuyu-<hash>` 和 `cargo run` 只编 fuyu 时的哈希不同，签好的那份被 `cargo run` 自己那份 ad-hoc 签名的盖掉，钥匙串又每次重编都弹（C190.3 加进 `fuyu-cli` 后出现过）。
- 已经是「现在会用的那张证书」签的（cargo 没重新链接）就跳过；后来才建好 Apple Development 证书时，下次启动会换签。任何一步失败只打一行 `[dev-signing]` 警告，保留 ad-hoc 签名照常启动。
- 换到 Apple Development 签名后，每个钥匙串条目第一次被读时还会弹一次（ACL 和分区列表记的还是旧签名），点「始终允许」，之后重编不再弹。
- `cargo test`、Windows 上的 `tauri dev` / `tauri build` 都不经过它。

Agent 状态从正式数据目录只读地读（F39.3）：钩子脚本把状态写在自己所在的目录，也就是正式数据目录；开发版读那里的 `agent-status.json`、运行标记、通知和会话记录，所以看得到「运行中」「等你确认」，但不在那里建目录、不删文件。开发版里「清除状态」、改开机自启、搬数据目录都会拒绝。「安装/修复」可以点（B65，2026-11-16 起，用户要求）：装的是正式版的钩子，脚本写进正式数据目录，Claude Code 审批钩子用正式版 `agent-approval.json` 的端口和 token，和正式版自己点的结果一字不差，开发版关掉后钩子照样能用。开发版也不注册 `fuyu://` 链接，启动时不自动升级 `~/.claude` 里已装的回复标记规则（在设置里手动开关回复标记仍然会改那份文件）。开发版自己记的东西（见过的会话、定位日志、远程主机）在它自己的目录。

怎么认出开发版（F39.1）：收起的岛左上角、展开面板顶部中间、设置窗口顶部各有一个灰色的「DEV」，托盘提示是「Fuyu 开发版」。贴边收成细条时没有地方放字，看托盘。开发版不检查也不安装更新（装的会是正式版的安装包），开机自启的开关是禁用的。

抢同一个系统资源时谁让谁（F39.4）：开发版设置窗口顶部、「DEV」旁边有一个两档切换，默认「正式版优先」，选择存在开发版数据目录的 `dev-priority.json`。

- 开发版每 0.1 秒探测一次正式版在不在：正式版（包括已安装的 0.3.8）运行时持有单实例插件的互斥量 `com.tixxin.fuyu-sim`，能打开它就是在跑，不需要正式版配合（`src/desktop/tauri/src/coexist/`）。
- 「正式版优先」且正式版在跑时，开发版让出：五处全局快捷键（翻译、剪贴板、截图、审批、插件）都不注册，Win+V、PrintScreen、小键盘截图键不接管，QQ、微信、邮件有新消息时不弹横幅（列表照常更新）。正式版一退，开发版在零点几秒内全部拿回；正式版再开，又让出。切换旁边的文字显示当前是哪种情况。
- 「开发版优先」时反过来，正式版让（F39.5，正式版要是带这段代码的版本，0.3.8 没有）：开发版持有互斥量 `com.tixxin.fuyu.dev-first`；正式版每 0.5 秒探测一次，在就放掉五处快捷键、系统键和提醒横幅，停掉审批端口上的监听，然后持有 `com.tixxin.fuyu.release-yielded` 表示已经放手。开发版看到后重新注册快捷键。正式版停了审批监听，钩子连不上它，就去找开发版报的地址，所以 Agent 的审批请求到开发版。开发版拨回、退出或崩溃时互斥量消失，正式版在 0.5 秒内拿回快捷键并重新绑定原来的审批端口（先重试 5 秒，实在绑不上才换端口）。正式版太旧不会让时，切换旁边会写明，两边照旧互相抢。
- 正式版里的监视线程只在本机 `%APPDATA%` 下有 `com.tixxin.fuyu.lane-*` 目录时才启动，没有开发版数据的机器上没有这个线程。
- 平时端口不用让：开发版的审批端口和本地接口端口固定是「首选端口 + 编号」（lane-1 是 47831、39272），不碰正式版的 47830、39271，所以谁先启动都不影响正式版的端口。审批不交接端口：开发版在正式数据目录写 `agent-approval.lane-<编号>.json`（端口、token、pid），停下或退出时删掉；钩子脚本和 opencode / DSH / pi 插件每次先试 `agent-approval.json` 里正式版的端口，连不上或回的不是 200 再依次试 lane 文件，都不通就交回 Agent 自己的审批。所以只开 `pnpm tauri dev` 审批也能到岛上，正式版在跑时（没让出）由正式版接，开发版退出或崩溃也不会把正式版的地址弄坏。本地接口不交接，一直在正式版。`pnpm lab` 用开发版自己的端口。
- 快捷键谁让谁只在 Windows 上有；Mac 上没有这个切换，开发版不让出。审批靠上面的 lane 文件，两个平台一样。

先开开发版、再开正式版：正式版启动那一刻开发版还没来得及放手（最多 0.1 秒）。带 F39.5 的正式版在启动后 1 秒、3 秒各重新注册一次快捷键（恢复时也一样），不用管；已安装的 0.3.8 不会重试，翻译和剪贴板的快捷键可能失效，到它的设置里把对应功能关了再开即可。

还没解决的：

- **本地接口不交接**：「开发版优先」时 39271 仍是正式版在答，外部脚本和插件连到的是正式版。
- **微信提醒发给插件的事件**：让出时横幅不弹，但 `messages.received` 仍会发给开发版里的插件。
- **插件各跑一份**：复制过来的插件在两个岛里各起一个进程。

2026-11-15 在 Windows 上实测：安装的正式版 0.3.8 开着时启动开发版，旧的 `lane-1` 数据和 WebView2 数据被改名保留，正式数据复制过来，排除的文件不在，`settings.json` 里四个提醒开关是关的；`~/.claude/settings.json` 和 `~/.codex/config.toml` 的钩子没有指向开发版目录，正式数据目录原样。Mac 上没有实测（Mac 上不改名 WebView 数据、不复制凭据）。
