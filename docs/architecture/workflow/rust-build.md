# Rust 构建

[开发与合入流程](../workflow.md) 的细则：构建目录怎么分、重任务排队（`pnpm heavy`）、转到 Windows 远程机器跑、拦编译命令的钩子、会话数。

都在主工作区的 `src-tauri/target` 下（`scripts/build-dirs.mjs`）：

| 目录 | 谁用 |
|---|---|
| `debug` | 用户的 `pnpm tauri dev`。代理不要用，否则互相等锁、互相触发重编译 |
| `release` | `pnpm build:exe`；Mac 上的 `.app` 在 `bundle/macos/Fuyu.app` |
| `agents` | 所有代理共用的 `cargo test` / clippy（`pnpm heavy -- cargo …` 和 `pnpm verify` 默认设成 `src-tauri/target/agents`，不用手写 `CARGO_TARGET_DIR`）。不另开 `agents-<名字>` 之类的目录 |
| `publish` | `pnpm release` |

- `pnpm build:exe` 会把正在运行的 exe 改名挪开再写新的，不用让用户关岛屿。
- `pnpm prune:target` 清 `src-tauri/target` 里的增量缓存和本应用自己的 crate（`fuyu`、`fuyu_lib` 和工作区成员，含 `lib` 前缀的 `.rlib` / `.rmeta`）的旧编译结果，以及 lane 时期留下的 `lane-<N>`、`lane-build`；往下找三层，`agents/x86_64-pc-windows-gnu/debug` 这类交叉编译目录里自己的旧编译结果也清，第三方依赖不动。每个 crate 留最新 3 份，其余满 3 天的删；一天内堆起来的也只留最新 8 份；磁盘剩不到 40 GB 时只留最新 3 份。1 小时内动过的一律不删，别的会话可能正在编。`pnpm heavy` 每跑完一个任务、`verify` 跑完 `cargo test` 后都会自动清一次，没删东西时不出声；`--dry-run` 只看能省多少。为什么这样定见 [rust-target-dir-growth.md](../../research/rust-target-dir-growth.md)。
- **全机器排队**（2026-11-15 起，F40）：同一台机器上同时最多跑 `FUYU_HEAVY_SLOTS` 个重任务（默认逻辑 CPU ÷ 5，10 核的 Mac 是 2 个），其余的排队，每 30 秒打印正在跑的是谁、自己排第几。`pnpm build:exe`、`pnpm verify`、`pnpm test:regression` 自动排队；别的重命令写成 `pnpm heavy [--label <名字>] -- <命令…>`，例如 `pnpm heavy -- cargo test --manifest-path src-tauri/Cargo.toml`。队列在 `~/.cache/fuyu-heavy/`，进程退出（包括被杀）后它占的位置会自动清掉。起因是 20 多个会话同时编译，负载到了 200 多（issue #448）。
- **回归页单独一条队**（2026-11-22 起，D120.1）：跑 `run-regression.mjs` 的命令（`pnpm test:regression`）不占上面的重任务名额，按浏览器个数另排一条队：全机器同时最多开 `FUYU_HEAVY_BROWSERS` 个回归页浏览器（默认逻辑 CPU ÷ 2，至少 2 个，10 核的 Mac 是 5 个）。一次要 n 个（`--jobs n`，没写时看 `REGRESSION_JOBS`，再没有是 1）时，排到了就拿空着的（至少 1 个），把 `--jobs` 改成实际拿到的个数并打印「回归页开 x 个浏览器（要 n 个…）」。浏览器都占满时同样每 30 秒打印谁在用、自己排第几。原来回归页和 `cargo`、`build:exe` 抢那 2 个名额，一次 `test:changed` 光排队就 4.5 分钟。
- **同一个构建目录一条道**（2026-11-15 起）：cargo 给每个构建目录加锁，两个任务编同一个目录时后一个只能干等，还白占一个名额。所以 heavy 按构建目录分道：同一道同时只跑一个，排在它后面的同道任务不挡别的道。`build:exe` 是 `target:release`，`verify` 是 `target:agents`；`pnpm heavy -- cargo …` 没写 `--target-dir` 和 `CARGO_TARGET_DIR` 时默认补成 `src-tauri/target/agents`（并按 `--release` 自动认道，例如默认的 `cargo test` 是 `target:agents`），别的命令要分道时写 `--lane <名字>`。
- **转到 Windows 远程机器跑**（2026-11-26 起，F64）：Mac 上配了 `~/.config/fuyu-heavy/remote.json`（`{ "host": "winrel", "root": "C:/fuyu-runner", "worktrees": 3 }`，`host` 是 `~/.ssh/config` 里的名字）后，所有经过 `pnpm heavy` 的命令（`cargo …`、`pnpm test:regression`、`pnpm build:exe`、`pnpm verify`，以及 `pnpm test:changed`、`pnpm gen:rust-types` 里的这几样）都不在 Mac 上跑。`scripts/heavy/remote.mjs` 用临时暂存区把工作区（含没提交和没跟踪的文件，不含被忽略的）打成一个提交，`git push` 到远程 `<root>/repo` 的 `refs/fuyu-jobs/<id>`，再经 ssh 执行 `scripts/heavy/remote-job.ps1`：在 `<root>/wt/<n>` 里挑一份空闲的副本检出这个提交（锁在 `<root>/locks/`，都忙就等），`pnpm-lock.yaml` 变了才 `pnpm install`，`src-tauri/target` 用目录联接指向 `<root>/repo/src-tauri/target`，几份副本共用编译缓存；然后在副本里照原样执行同一条 `heavy` 命令，所以 Windows 那边照样按它的核数排队、分道。任务经 WMI 在 Windows 后台启动，不挂在 ssh 连接上：输出写进 `<root>/out/<id>.log`，Mac 经 ssh 跟读并实时显示，ssh、scp、推送每 15 秒发一次心跳。连接中途断了，任务在 Windows 那边接着跑，Mac 退避重连后从断点接着输出（断开那一刻的几行可能缺，完整日志在那个文件里），连不上超过 30 分钟才放弃；本机 Ctrl-C 会把远程的进程树一起结束。退出码原样返回；命令在远程改了的文件（`--update-snapshots` 的快照、`gen:rust-types` 的生成文件）打成补丁拉回来 `git apply` 到本机工作区，和本机对不上时补丁留在临时目录并打印路径。远程连不上、推送失败时退回本机排队并说明原因。`FUYU_HEAVY_REMOTE=off` 让这一次在本机跑（例如要在 Mac 上出 `Fuyu.app`），`FUYU_HEAVY_REMOTE=<主机>` 临时换机器，配置里写 `"enabled": false` 整体关掉。只带 `FUYU_` 开头的环境变量过去（`FUYU_HEAVY*` 除外）。远程任务的 PATH 取 ssh 会话的，找不到 `sh` 时补上 Git 自带的 `usr\bin`（和 Windows CI 一样有 Git Bash，`release-share-push` 这类测试要用）。要求：远程是 Windows，OpenSSH 默认 shell 是 PowerShell 7，装好 git、node、pnpm、Rust（版本同 `rust-toolchain.toml`）和 Chrome 或 Edge；第一次运行自动从 `origin` 克隆。回归页运行器本来就固定 Windows 的 UA，快照在两台机器上一样。Mac 专属的 Rust 代码（`cfg(target_os = "macos")`）在远程编不到，靠推 PR 时 CI 的 `rust-macos`。已知限制：参数里带空格的命令在 Windows 上会被 `shell: true` 拆开（`heavy` 本来就这样）；`pnpm heavy` 总在仓库根目录执行，路径按根目录写。
- **钩子**：`scripts/heavy/gate.mjs` 登记在 `.claude/settings.json`，拦下三种命令：没经过排队的 `cargo build/test/check/clippy/run` 和 `tauri build`；把 `CARGO_TARGET_DIR` 设成 `agents`、`debug`、`release` 以外的目录；`cd` 进临时目录里的仓库副本再编译（副本没有 `rust-toolchain.toml`，也用不上缓存，每份都从零编译）。别的会话没提交的改动让检查报错时，在主工作区照样跑，交接里写明哪些失败不是自己造成的。确实要绕过时，用户可以在会话环境里设 `FUYU_HEAVY_GATE=off`。
- **整批 land 一次只跑一个**：`pnpm mq:land` 在 `.git/fuyu-land.lock` 里记下自己。已经有一个整批 land 在跑时，后来的直接退出（退出码 0），提示它开始前的提交会一起带上去；`--only` 不受影响。
- **会话数**：每个主 agent 同时最多跑 2 个要编译的子会话；全机器同时改代码的会话控制在 6 个左右，超过就让后面的排队（调研、写文档、只读代码的不算）。编译名额只有 2 个，写代码的会话再多也只是在排队，没提交的文件反而越积越多（F41）。
- `land-check`、`pnpm verify`、`pnpm build:exe` 以「低于正常」优先级运行，cargo 并行数默认是逻辑 CPU 的一半（`scripts/build-load.mjs`；Mac 上默认等于能效核个数）。环境里已设 `CARGO_BUILD_JOBS` 时以它为准。
- Mac 上验证 Rust 改动：`cargo clippy --all-targets -- -D warnings` 和 `cargo test`，再交叉检查 Windows：`cargo clippy --all-targets --target x86_64-pc-windows-gnu -- -D warnings`。
- Rust 版本固定在 `rust-toolchain.toml`，CI 的 `ci.yml` 写同一个版本，改时一起改。
