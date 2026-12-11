# Mac 上本地不编译、不测试

> 日期：2026-12-04。问题：开发流程在 Mac M4（10 核：4 性能核 + 6 能效核，24 GB）上一直把 CPU 占到 100%，能不能本地不编译、不测试；其他开源项目怎么做。范围：Firefox、Chromium、Rust、Wasmtime、Ray、LLVM、Zed 的官方文档，rust-analyzer 资料，macOS Spotlight 和 QoS 的资料，git 钩子分层的文章；同时在本机实测了 30 秒内是哪些进程在占 CPU。相关任务：未建。

> 2026-12-04 已按建议改了 1～5：本机 `.vscode/settings.json`（不进仓库）关了 rust-analyzer 保存即检查；heavy 远程失败默认不退回本机（[rust-build.md](../../architecture/workflow/rust-build.md)）；`test:changed` 整条转远程（[verify.md](../../architecture/workflow/verify.md)）；新增 `pnpm dev:app`（[dev-and-release.md](../../architecture/workflow/dev-and-release.md)）；Spotlight 隐私列表加了 `~/Desktop/projects`（`mds_stores` 从约 70% 降到 0.3%）。
>
> 改完验证时找到了一直在 Mac 上编译的直接原因：从 2026-12-03 04:09 起，推到 `winrel` 的代码全部失败（`pack has 400 unresolved deltas`）。远程仓库里 40 个任务引用有 18 个指向的对象丢了，推送以它们为基准打薄包，那边解不开，于是每次都悄悄退回 Mac 上跑。处理：删掉这 18 个坏引用（用完就扔的临时引用，分支和标签完好），远程仓库关掉自动 gc（`gc.auto 0`、`receive.autogc false`、`maintenance.auto false`）。之后 `pnpm test:changed` 整条在远程跑完用了 51 秒，本机 CPU 占用 4%。

## 结论

**能做到，而且已经做了一半。** F64 已经把经过 `pnpm heavy` 的命令（`cargo …`、回归页、`build:exe`、`verify`）都转到 Windows 远程机 `winrel` 上跑，本机的 `~/.config/fuyu-heavy/remote.json` 也配好了，ssh 连得上。剩下的 CPU **大多不是我们的脚本在用，是脚本管不到的东西**：

| 本机实测（2026-12-04 04:47，过去 15 分钟负载约 109） | 是什么 | 归不归 heavy 管 |
|---|---|---|
| `rust-analyzer` 一直在跑 `cargo check --workspace`，两个 `rustc` 各占 85% | VS Code 的 Rust 插件每次保存就检查整个工作区；十几个代理会话一直在改文件，所以它几乎一直在编 | 不管 |
| 本机起了无头 Chrome（回归页） | 有可能是远程连不上时**悄悄退回本机跑**，也有可能是某个会话设了 `FUYU_HEAVY_REMOTE=off` | 管，但会退回本机 |
| `mds_stores`、`mdworker_shared` 合计约 70% | Spotlight 在给 `src/desktop/tauri/target`（几十 GB、一直在变）和 `node_modules` 建索引 | 不管 |
| `test:changed` 里的 ESLint、`node --test` | 直接在本机跑，没经过 heavy | 不管 |
| 用户的 `pnpm tauri dev`（这次采样时没开） | 盯着 `src/desktop/tauri/`，任何会话改一个 `.rs` 就在本机重编 debug | 不管 |
| Antigravity、Claude、WindowServer | 编辑器和代理本身 | 和编译无关 |

**建议：把 Mac 变成「只写代码、只看结果」的机器**，按省得多到省得少排：

1. **关掉 rust-analyzer 保存即检查**（工作区 `.vscode/settings.json` 写 `"rust-analyzer.checkOnSave": false`，并给它独立的目标目录，不和 `debug` 抢锁）。跳转、补全、悬停照样能用，只是红线要手动跑一下或看远程结果。这是现在本机编译最大的来源。Zed 文档也把「保存即检查 + 默认设置」列为大项目资源占用的头号原因。
2. **远程失败时不再悄悄退回本机**：`remote.json` 加一项（例如 `"fallback": "fail"`），远程连不上就报错并说明原因，而不是在 Mac 上开编。宁可等，不要卡死。Chromium 的 Siso 也是默认退回本机，但提供 `--strict_remote=true` 只走远程。
3. **`test:changed` 整条转到远程**：它本身就是「挑出要跑的再跑」，ESLint、`node --test`、`tsc` 也一起放进 heavy，Mac 上只剩算 diff。这样提交前的要求不用改，只是换了地方跑。
4. **Spotlight 排除仓库**：系统设置 → Spotlight → 隐私里加 `~/Desktop/projects`（或至少 `src/desktop/tauri/target` 和 `node_modules`）。`.metadata_never_index` 这个老办法在新版 macOS 上已经不管用了。
5. **`tauri dev` 加 `--no-watch`**，或者平时不开 dev、用发布版（`/Applications/Fuyu.app`），只在自己要调界面时开。要不然别的会话每改一个 Rust 文件，你的 Mac 就重编一次。
6. **还在本机跑的东西压到能效核**：用 `taskpolicy -b` 启动（只用能效核、降 IO 优先级），编得慢但不卡界面。heavy 现在在 Mac 上已经把 cargo 并行数设成能效核个数，可以再加这一层。
7. **Mac 专属代码靠 CI**：`cfg(target_os = "macos")` 的代码 Windows 远程编不到，现在由推 PR 时 CI 的 `rust-macos` 兜底；要在 Mac 上真机试，可以学 Firefox 的「artifact build」，从 CI 下载编好的 `.app`，而不是在本机 `build:exe`（要加一个上传 macOS 产物的 job）。

做完 1～5，Mac 上就基本没有编译和测试了，测试照样一个不少，只是全部在 Windows 远程机和 GitHub CI 上跑。代价：反馈慢一点（打包推送到远程有几十秒的固定开销），以及 Mac 专属的问题要到 CI 才发现（现在其实也是）。

## 别的项目怎么做

主流做法可以归成三种，大项目往往三种都用：

**一、提交时只做便宜的检查，全量交给 CI 或合并队列。**
- Rust 编译器：PR 上的 CI 只跑一部分，进了 bors 合并队列才在合并提交上跑全量，因为「每个 PR 每个提交都跑全量太耗资源」。
- Wasmtime：PR 只跑全量的一个样本，全量在合并队列里跑；想提前跑全量在提交信息里写 `prtest:full`。
- Ray：每个提交只跑一小部分，全量要过了才能合，外部贡献者由维护者触发。
- LLVM 讨论过同样的方向：上传 PR 时只跑一小部分，评审完按按钮让合并队列跑全量。
- 钩子分层的通行说法：`pre-commit` 只对暂存文件做 lint（lint-staged），`pre-push` 最多做几十秒的类型检查，测试放 CI，CI 才是真正的关卡（钩子能被 `--no-verify` 绕过）。Thoughtworks 的团队就因为同一套检查在提交和推送时各跑一遍、每次 2.5 分钟而改掉。

浮屿现在的 `mq:verify` + `mq:land` + CI 已经是这种结构；多出来的是每次提交前的 `test:changed`，这在别的项目里一般不强制，或者只跑几秒的 lint。

**二、把编译搬到别的机器上（远程执行 / 远程缓存）。**
- Chromium：构建工具 Siso 原生支持远程执行，编译动作发到 RBE 集群跑，本机只做调度。
- Firefox：`./mach try` 把改动推到 Try 服务器编译和测试；本地开发前端代码时用「artifact build」，直接下载 CI 编好的 C++ 部分，本机不编。
- sccache：把编译结果存到 S3 等远程存储，CI 和开发机共用，编过一次的谁都不用再编。
- 浮屿的 `pnpm heavy` 转 Windows 远程机（F64）就是这一类；`mq:verify` 里的 `ci` 项推 `try/` 分支，相当于 Firefox 的 try。

**三、整个开发环境放远程，本机只留界面。**
- Zed 的远程开发：本机只跑编辑器界面，源码、语言服务器（rust-analyzer）、终端、任务都在远程机上。VS Code 的 Remote-SSH 同理。
- 这一步最彻底，但浮屿要在 Mac 上真机测 macOS 功能，远程又是 Windows，不太合适；做到第二类就够了。

## 详细

### 本机为什么一直满

- 负载：采样时 1 分钟负载 27、5 分钟 101、15 分钟 109，10 核机器。
- rust-analyzer（PID 由 VS Code 拉起）先跑了一次 `cargo check --quiet --workspace … --keep-going`（构建脚本和过程宏），紧接着又跑 `cargo check --workspace`，两个 `fuyu_lib` 的 `rustc` 并行。它的产物写在 `src/desktop/tauri/target/debug` 和 `target/flycheck0`，`debug` 正是用户 `tauri dev` 用的目录，两边会互相等锁、互相触发重编。
- heavy 的远程转发在这些情况下会改回本机跑并只打一行日志：ssh 连不上、打包改动失败、推不上去、远程启动不了（`scripts/heavy/remote.mjs`）。多个会话同时退回本机时，就是十几个编译一起在 Mac 上跑。
- `scripts/regression/test-changed.mjs` 里 ESLint（第 202 行）和 `node --test`（第 205 行）直接 `spawnSync`，回归页和 `cargo test` 才经过 heavy。

### rust-analyzer 的几个开关

- `rust-analyzer.checkOnSave: false`：只关保存后的 `cargo check`，跳转、补全、类型提示不受影响；需要时手动跑检查。
- 独立目标目录：`rust-analyzer.cargo.targetDir: true`（放到 `target/rust-analyzer`），不再和 `debug` 抢锁。
- 不想全关时可缩小范围：`check.workspace: false`、`cargo.allTargets: false`。

### Spotlight

- 新版 macOS 上在文件夹里放 `.metadata_never_index` 已经不起作用；可靠的办法是把文件夹加进 Spotlight 的「隐私」列表。

### taskpolicy

- `taskpolicy -b <命令>` 把进程降到后台 QoS：只在能效核上跑，并限制磁盘和网络 IO；对已经在跑的进程用 `taskpolicy -b -p <PID>`。性能核留给前台应用，代价是编译更慢。

## 来源

- Firefox：[Pushing to Try](https://firefox-source-docs.mozilla.org/tools/try)、[Understanding Artifact Builds](https://firefox-source-docs.mozilla.org/contributing/build/artifact_builds.html)
- Chromium：[Siso 源码目录](https://chromium.googlesource.com/build/+/refs/heads/main/siso/)、[EngFlow：从 reclient 迁到 Siso](https://docs.engflow.com/re/chromium/migrating-from-reclient-to-siso.html)、[Siso 切换公告](https://groups.google.com/a/chromium.org/g/build/c/J5UBTvrj9oo)
- 合并队列：[rustc-dev-guide：CI](https://rustc-dev-guide.rust-lang.org/tests/ci.html)、[Wasmtime CI](https://docs.wasmtime.dev/contributing-ci.html)、[Ray CI](https://docs.ray.io/en/master/ray-contribute/ci.html)、[LLVM presubmit 圆桌纪要](https://discourse.llvm.org/t/notes-from-the-presubmit-testing-roundtable-11-october-2023/74247)
- 钩子分层：[Thoughtworks：pre-commit don't git hooked](https://www.thoughtworks.com/en-au/insights/blog/pre-commit-don-t-git-hooked)、[pre-commit, pre-push or pre-merge](https://dev.to/camillehdl/pre-commit-pre-push-or-pre-merge-8i9)、[lint-staged](https://www.npmjs.com/package/lint-staged)
- 远程缓存：[sccache README](https://docs.rs/crate/sccache/0.17.0/source/README.md)
- 远程开发：[Zed Remote Development](https://zed.dev/docs/remote-development)
- rust-analyzer：[Zed 文档的 Rust 一节](https://zed.dev/docs/languages/rust.html)、[独立目标目录的做法](https://gist.github.com/sam0x17/29ab441615464e7033739f81c639e3a4)、[Rust 论坛：cargo check 锁住构建目录](https://users.rust-lang.org/t/neovim-vs-blocking-waiting-for-file-lock-on-build-directory/72188)
- Spotlight：[Eclectic Light：扩展属性会挡住 Spotlight](https://eclecticlight.co/2025/06/16/spotlight-search-can-be-blocked-by-extended-attributes/)、[Alfred：排除 node_modules](https://www.alfredapp.com/help/kb/node-modules)
- QoS：[Eclectic Light：命令行工具、线程和 QoS](https://eclecticlight.co/2025/09/10/command-tools-threads-and-qos/)、[Making the most of Apple silicon power: user control](https://eclecticlight.co/2022/10/20/making-the-most-of-apple-silicon-power-5-user-control/)
