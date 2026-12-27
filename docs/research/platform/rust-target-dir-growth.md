# Rust 构建目录越来越大怎么办

> 日期：2026-11-16。问题：`src/desktop/tauri/target` 涨到 172 GB，Mac 磁盘只剩 8.7 GB；别人怎么处理 Rust 项目构建缓存越积越多，我们能不能加脚本自动删旧的。范围：Rust 官方博客与 Cargo 文档、rust-lang/cargo 的 GC 相关 issue 和 PR、cargo-sweep / cargo-clean-all / kondo / cargo-mark-sweep / cargogc 等第三方工具、users.rust-lang.org 与 r/rust 的讨论；关键词 cargo target directory size、cargo-sweep、cargo gc target、line-tables-only、embed-metadata。

## 2026-12-27 更新：新版又把硬盘写满了

> 问题：新版（`src/fuyu/`，纯 Rust + GPUI）开发时，460 GB 的 Mac 又只剩 1 GB，编译器写出 3 KB 的残缺程序仍报成功，开发版起不来。别人怎么做，我们怎么改。范围：Zed、uv、Next.js、rust-analyzer、Bevy、Tauri、Lapce、Deno、Servo 的主分支配置，Cargo 更新日志，sccache、kache、cargo-hakari 的文档，Nix 的磁盘水位，多代理共享缓存的博客。外部资料由 agy 里的 Claude Sonnet 5.5 查，关键出处和本机数字另外核对过。

### 为什么又满

`src/fuyu/app/target/agents` 一天从空涨到 34 GB。原因有三个，都是我们自己的：

1. **清理脚本从不清第三方库的旧份**，这是最大的一块。本机量过（2026-12-27，第三方库共 13.5 GB、2098 份）：

   | 留多少 | 第三方库 | 自己的 crate |
   |---|---|---|
   | 现在 | 13.5 GB | 8.1 GB |
   | 每个库、每种参数和功能组合只留最新一份 | 5.9 GB | 4.0 GB |
   | 参数再统一成一种 | 3.4 GB | 0.7 GB |

   这是上限：参数和功能都相同的几份里，可能有还在用的（依赖的版本组合不同）。旧调研说第三方库「涨得慢」，在新版上不成立：`objc2-app-kit` 一个就有 20 份、4.1 GB。
2. **同一个目录里混着两种编法。** `pnpm dev:next` 用环境变量关掉调试信息，会话直接 `cargo build` 用默认的完整调试信息。旧版的 `Cargo.toml` 写过 `debug = "line-tables-only"`，新版的 `src/fuyu/app/Cargo.toml` 漏了。
3. **只清理，不设下限。** `pnpm heavy` 每次任务后会清，但清不动时照样开编，直到写满。

另外，`~/.fuyu-dispatch/clones` 里 139 个克隆占 31.6 GB，做完没人删。

### 方案

**先做（改动小，见效最大）**

| | 改什么 | 预计 | 代价和风险 |
|---|---|---|---|
| 1 | `scripts/build/prune-build-cache.mjs` 也清第三方库：按「库、种类、参数、功能组合」分组，每组留最新 2 份，1 小时内动过的不删 | 只留 1 份时最多省 7.6 GB，留 2 份会少一些 | 删到还要用的，会重编那一个库。目录布局不是 Cargo 的稳定接口，升级 Rust 时要复查 |
| 2 | `src/fuyu/app/Cargo.toml` 和 `src/fuyu/Cargo.toml` 写明 `[profile.dev] debug = "line-tables-only"`、`[profile.dev.package."*"] debug = false`，去掉 `scripts/next/dev.mjs` 里改调试信息的环境变量 | 第三方库再省最多 2.5 GB，单份约小一半 | 改完第一次全部重编。断点里看不到局部变量，要调试时另设一个完整调试信息的 profile |
| 3 | `pnpm heavy` 开编前看硬盘剩余：低于 40 GB 先清；清完仍低于 10 GB 就不开编，写明谁占得最多 | 不省空间，但不会再编出残缺程序 | 数字是起步值，用几天再调 |

第 3 项的 40 GB 沿用清理脚本现有的下限（`LOW_FREE_BYTES`）。

**做完的结果（2026-12-27）**

- **第 1 项**：`src/fuyu/app/target` 从 29 GB 降到 27 GB，删了 103 份旧库、2.9 GB。删完按 `pnpm dev:next` 的参数再编一次，500 个单元全部沿用，没有重编。
  - 只按「每组留 2 份」删能省 4.7 GB，但其中 1.9 GB 还被留着的编译结果用着，删了会连上层一起重编。所以加了一条：还被用着的不删。
  - 另加一条：没人用、满 3 天的全删，不留 2 份。否则参数一改，旧参数那几组永远各留 2 份，第 2 项省不下来。
  - 分组多了「版本」：同一个库的不同版本放在同一个目录里，不分开会互相挤掉。
  - 按现在的内容推算（不算新编的）：磁盘低于 40 GB 时一次能清 5.8 GB，三天后能清 14.3 GB，两个数都含自己的 crate 和增量缓存。
- **第 2 项**：同一批 202 个第三方库，带完整调试信息是 851 MB，不带是 439 MB，约省一半。
  - 用 `cargo build --unit-graph` 核对过：`"*"` 和单包设置会合并，`wasmi`、`app-shell-native` 仍是 `opt-level = 3`；构建脚本用的库没有多编，单元数前后一样（主程序 647，`sdk` 命令行 113）。
  - 在 Mac 上改完第一次编，第三方库一份没重编（沿用 `dev:next` 原来那份），只重编自己的 23 个 crate，43 秒。原来只编过完整调试信息的机器和 clippy、测试，会重编第三方库一次。
  - 没完全统一：`dev:next` 把 21 个画界面的库按优化编（3c3763f54），会话直接编的不优化，这些库和用到它们的 crate 仍有两份。
- **第 3 项**：`pnpm heavy` 开编前看硬盘，规则见 [rust-build.md](../../architecture/workflow/rust-build.md)「开编前看硬盘剩余」。拒绝编译时量各目录大小不到 1 秒。提交后在 Mac 上真编了一次：当时剩不到 40 GB，开编前自动清掉 5.3 GB（增量缓存 63 份、自己的 crate 49 份、旧库 15 份），接着 500 个单元全部沿用，编完剩 45 GB。
- **Windows 远程机器**：以前清理脚本在那边只清旧版的和主检出 `repo` 的，`wt/<n>` 里新版的两个 `target` 没人清。改成当前检出的也清。12-27 在那边只看不删量过：`wt/1` 能清 53.3 GB，`wt/2` 能清 21.7 GB，大头是增量缓存；另外几份还没有东西可清。每份副本下次跑到带这个改动的任务时，自己清掉。

**这周做**

4. **克隆做完就清。** 写一个只列清单、确认后才删的脚本。删之前查四件事：所有分支都进了 `main`、没有没提交的改动、没有别的克隆借它的对象库、流水线脚本没在用。12-27 实查，139 个里只有 38 个四条都满足，约 7 GB；`next-mac` 被 34 个克隆借用，删了会一起坏。
5. **查功能组合为什么有好几种。** 用 `cargo tree -e features -i objc2-app-kit` 对比各个 `-p`，能靠固定几条编译命令收敛就不加工具。

**以后再说**

- **等 Cargo 官方的目录清理。** PR [#17524](https://github.com/rust-lang/cargo/pull/17524) 已在 2026-12-25 合并，但它清的是整个长期不用的构建目录。我们的目录天天在用，涨的是里面的旧份，所以它替代不了第 1 项。总的 issue [#13136](https://github.com/rust-lang/cargo/issues/13136) 还开着。
- **等 Cargo 统一功能组合**（`resolver.feature-unification`）。现在只有 nightly 能用。
- **试 [kache](https://github.com/kunobi-ninja/kache)。** 它让多份构建目录共享同一份产物，正对我们的情况，但只找到厂商自己的文档，要试也只在一个克隆里试。

### 别人怎么做

| 项目 | 开发版的调试信息 | 清理 |
|---|---|---|
| [Zed](https://github.com/zed-industries/zed/blob/main/Cargo.toml)（也用 GPUI） | `limited`；构建脚本用的库写同样的参数，注释说不写会把约 400 个库编两遍 | [CI 脚本](https://github.com/zed-industries/zed/blob/main/script/clear-target-dir-if-larger-than)分两档：超过 200 GB 只清自己的包，超过 350 GB 整个删 |
| [uv](https://github.com/astral-sh/uv/blob/main/Cargo.toml) | `line-tables-only` | 没查 |
| [Next.js](https://github.com/vercel/next.js/blob/canary/Cargo.toml) | `line-tables-only` | 没查 |
| [rust-analyzer](https://github.com/rust-lang/rust-analyzer/blob/master/Cargo.toml) | `1`（同 `limited`） | 没查 |

- Cargo 自己也在往这边改：[更新日志](https://doc.rust-lang.org/nightly/cargo/CHANGELOG.html)写明 nightly 的开发版已默认 `line-tables-only`，稳定版还没有。
- 看剩余空间来清的现成例子是 [Nix](https://nix.dev/manual/nix/stable/command-ref/conf-file.html)：构建中每 5 秒看一次，低于 `min-free` 就清，清到 `max-free` 为止。
- 没找到「空间不够就拒绝编译」的 Rust 项目，第 3 项的后半要自己写。

### 不建议

- **sccache**：省的是编译时间，不省构建目录；缓存还另占一份。[一篇多代理共享缓存的实测](https://blog.howardjohn.info/posts/shared-rust-build/)也认为它在多份代码之间太脆弱。
- **那篇文章里的硬链接脚本**：它把第三方产物硬链接到各份代码，几乎不占空间，但按旧的目录布局写，我们用的 1.100 布局变了，不能照搬。
- **cargo-hakari**：能让每个库只有一种功能组合，但每次改依赖都要重新生成一个文件。我们一天约 600 个提交，冲突会很多。先做第 5 项。
- **定时整个删 `target/agents`**：十几个会话共用它，会打断正在编的。

### 没核实的

Deno、Servo 的开发版参数；Zed 为什么不再用 workspace-hack。

## 2026-11-16 的结论（旧版）

> 2026-11-16 已按下面的建议改了 `scripts/build/prune-build-cache.mjs` 和 `pnpm heavy`（规则见 `docs/architecture/workflow.md`「Rust 构建」）：上限按磁盘剩余空间算，没有按目录大小算，量目录大小要遍历十几万个文件，每个任务后都量太慢。

- **Cargo 自己还不会清 `target/`**。它从 1.88 起会自动清 `~/.cargo` 里的下载缓存，但构建目录的清理还在讨论：issue [#13136](https://github.com/rust-lang/cargo/issues/13136) 开着；PR [#17524](https://github.com/rust-lang/cargo/pull/17524) 要加 `cargo clean gc --max-target-age`，按整个构建目录多久没用来删，2026-11-16 查时还没合入。就算合入也帮不了我们：我们的目录天天在用，涨的是里面的旧版本。
- **别人的做法分三类**：
  1. 整个删：`cargo clean`、cargo-clean-all、kondo，按项目找 `target/` 一把删，适合一堆不常碰的项目，不适合天天编的这一个。
  2. 按时间或用量删旧文件：cargo-sweep 的 `--time`、`--maxsize`、「先打时间戳、编译、再删时间戳之前没碰过的」。它的 README 已经写明**没人维护**，作者自己也说按时间删太激进。
  3. 按「现在的构建还用不用得到」删：cargo-mark-sweep、cargogc。思路最对，但都是个人小项目（1 星、0 星），不敢直接用在共用目录上。
- **配置上能省的我们已经省了**：dev 已经是 `debug = "line-tables-only"`，依赖 `debug = false`，这是 Cargo 官方指南推荐的。nightly 的 `-Zembed-metadata=no` 只省 5–30%，而且没打算稳定，我们用的是 stable，不考虑。
- **我们涨得这么快，是因为十几个代理会话共用 `target/agents`**：每个会话的代码状态不同，`fuyu_lib` 一改就多一份编译结果（清理前 `agents/debug/deps` 里有 116 份 `fuyu_lib`），增量缓存也一份份叠上去。现有的 `pnpm prune:target` 管得到这些，但只删「3 天前」的；会话天天在编，几乎没有东西满 3 天，所以它一直报「没有可删的」。第三方依赖的旧版本（如 `window_vibrancy` 有 16 份）它也不管。
- **建议：改我们自己的 `scripts/build/prune-build-cache.mjs`，不引入第三方工具**：
  1. 加一个**按大小触发**的模式：`target/agents` 超过一个上限（比如 40 GB）或磁盘可用空间低于一个下限时，增量缓存和本项目自己的 crate（`fuyu`、`fuyu_lib`、`plugin_base` 等工作区成员）每个只留最新的几份，不再要求满 3 天。
  2. **最近 1 小时内动过的不删**：清理时可能正有会话在编译。这次手动删 `target/agents` 就撞上了一个刚开跑的 `cargo test`，只能删一部分、它那次编译也可能被打断；按单元删、跳过刚动过的，就不会出这种事。
  3. **在 `pnpm heavy` 每跑完一个任务后顺手清一次**，不用人记着跑；现在只有 `pnpm verify` 结束时才跑。
  4. 第三方依赖的旧版本、交叉编译目录（`x86_64-pc-windows-gnu` 等）先不自动删：它们涨得慢，误删的代价是要整个重编依赖。
  5. 等 Cargo 的 #13136 落地后再看能不能换成官方的。
- 不建议给代理关掉增量编译（`CARGO_INCREMENTAL=0`）：能少写一大块，但每次改完代码重编 `fuyu_lib` 会明显变慢，按大小清理已经能把它控制住。

## 详细

### 这次的数据（2026-11-16，Mac）

| 位置 | 清理前 | 说明 |
|---|---|---|
| `src/desktop/tauri/target/agents` | 91 GB | 代理会话共用；`debug/deps` 38 GB、`debug/incremental` 34 GB、交叉编译 Windows 8.8 GB |
| `src/desktop/tauri/target/debug` | 71 GB | 用户的 `pnpm tauri dev`；`deps` 40 GB、`incremental` 29 GB |
| `src/desktop/tauri/target/release` | 7.2 GB | `build:exe` |

删掉两个 `incremental` 和整个 `agents` 后，磁盘可用空间从 8.7 GB 回到 126 GB。

### Cargo 官方

- 下载缓存（`~/.cargo/registry`、git 检出）的自动清理：1.78 开始记录使用时间，1.88 起默认清理长期没用的（[tracking issue #12633](https://github.com/rust-lang/cargo/issues/12633)、[2023 年的介绍](https://blog.rust-lang.org/2023/12/11/cargo-cache-cleaning/)）。
- 构建目录：设计稿把它列为后一阶段（[Cargo GC 设计稿](https://hackmd.io/@rust-cargo-team/SJT-p_rL2)），issue [#13136](https://github.com/rust-lang/cargo/issues/13136) 和 PR [#17524](https://github.com/rust-lang/cargo/pull/17524) 都还开着（2026-11-16 查）。#17524 只按整个目录的最后使用时间删，不清目录里的旧版本。
- 省空间的配置：[Cargo 构建性能指南](https://doc.rust-lang.org/cargo/guide/build-performance.html)推荐 dev 用 `debug = "line-tables-only"`、依赖不带调试信息；Next.js 的 Turbopack 这样改后 dev 构建目录从 14 GB 降到 7.9 GB（[提交](https://app.semanticdiff.com/gh/vercel/next.js/commit/75c51c65410bc0d4a852b28bab42943dbf765135)）。`split-debuginfo` 只是把调试信息挪到别的文件，总量不变（[讨论](https://users.rust-lang.org/t/split-debug-info-sizes-doesnt-make-sense/104785)）。
- nightly 的 `-Zembed-metadata=no`：不在 `.rlib` 里重复存元数据，省 5–33%，增量缓存和调试信息占大头时省得最少；目前不打算稳定（[Inside Rust 博客](https://blog.rust-lang.org/inside-rust/2026/08/18/reducing-target-dir-size-on-nightly/)、[Kobzol 的文章](https://kobzol.github.io/rust/rustc/2025/06/02/reduce-cargo-target-dir-size-with-z-no-embed-metadata.html)）。

### 第三方工具

| 工具 | 怎么判断该删 | 状态（2026-11-16） | 适不适合我们 |
|---|---|---|---|
| [cargo-sweep](https://github.com/holmgr/cargo-sweep) | 按天数、按总大小、按工具链、按时间戳前后 | README 写明没人维护 | 思路可借，不装 |
| [cargo-clean-all](https://github.com/dnlmlr/cargo-clean-all) | 找出目录下所有项目，整个删 `target/` | 有维护 | 不适合天天编的项目 |
| [kondo](https://docsearch.algolia.com/mcp/docs/repo/tbillington/kondo) | 多种语言的构建目录整个删 | 有维护 | 同上 |
| [cargo-mark-sweep](https://github.com/JoshKneale/cargo-mark-sweep) | 按配置的 cargo 命令现在会用到哪些产物，删其余的 | 1 星，2026-08 后没更新 | 思路最准，太小不敢用 |
| [cargogc](https://github.com/LosEcher/cargogc) | 按构建记录而不是时间判断 | 0 星 | 同上 |

另有把多个项目指到同一个 `CARGO_TARGET_DIR` 来共享依赖的做法（[DEV 文章](https://dev.to/nixeton/cargo-target-directories-why-rust-projects-eat-10gb-each-26kd)、[thisdavej](https://thisdavej.com/freeing-up-gigabytes-reclaiming-disk-space-from-rust-cargo-builds/)），我们的 `target/agents` 已经是这样，它解决的是「每个项目一份依赖」，解决不了同一项目的旧版本越积越多。

## 来源

见上文各处链接。
