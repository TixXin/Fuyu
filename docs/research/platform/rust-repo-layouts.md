# 别人的大型 Rust 程序怎么摆目录

> 日期：2026-12-23。问题：浮屿要用纯 Rust 重写，仓库里会有主程序、七十多个插件和对外的开发包，目录怎么摆、包拆多大，别人怎么做的，后悔过什么。范围：22 个公开仓库，15 个细看，7 个只用来对数；另读了约一百份 `Cargo.toml`、构建脚本、PR 和文章。用在[新版的目录结构](../../architecture/rust-rewrite/layout.md)。

**数字怎么来的**：用 GitHub API 取当天的完整目录树，钉住提交号，从那份快照里数。没克隆，没编译。星数会变，都是当天的。

**行数是折算的**：GitHub 只给字节数。挑 8 个仓库各抽 12 个 `.rs` 文件，量出每行 33–46 字节，再折算，含测试，可能差一两成。标【推】的是推断。

Zed、Zellij 这些程序的插件怎么跑、怎么隔离、怎么兼容旧版，在[《纯 Rust 的「万物皆插件」》](../plugin/rust-everything-plugin-systems.md)，这里只讲目录和拆包。

几个词：**包**是 Rust 的代码包（crate）；**工作区**是共用一份锁文件的一组包；**开发包**是给写插件的人用的包（SDK）；**xtask** 是把构建脚本写成仓库里的一个 Rust 小程序。

## 结论

1. **平铺。** 逐个数过 13 个多包仓库，业务包都是「一层大类，里面平放」。嵌套的几乎都是宏、模糊测试、样例、测试夹具这类附件，例外是 COSMIC 的一个配置包。
2. **两个工作区**：主程序一个，插件和开发包一个。moon、proto、Mandara 的 wasm 插件都不和主程序放一起。放一起的 Zellij、Zed 都得另想办法，让平时的编译跳过插件。
3. **不建 xtask。** 插件的编译和打包做进 `fuyu` 命令行，仓库自己的检查接着用现有脚本。多家真正一致的不是 xtask，是「编插件只有一个入口」。
4. **一个包 1 千到 1 万行**，过 2 万行要说理由；一个插件就是一个包。
5. **当心大泥球。** 对过数的 13 家里，8 家最大的那个包超过全部代码的两成。浮屿旧版是 63%。
6. **看名字就知道是哪一类**，要发布的从第一天就带 `fuyu-`。
7. **开发包必须薄，这关系到内存。** Zellij 的开发包连着主程序的公共包，自带插件编出来每个 1.7–3.3 MB，只有 521 行的 `context-menu` 也有 1.7 MB。[我们的小样](../../investigations/plugins/rust-plugin-kernel-spike.md)是 0.2 MB。
8. **没有硬规矩，官方插件就会走后门。** Zellij 的 13 个插件里 3 个绕过开发包，直接引用主程序的公共包；moon 的 41 个里 11 个引用了别的插件。要靠脚本拦，不能靠自觉。

## 对我们的影响

**已经采纳**，写在[目录结构](../../architecture/rust-rewrite/layout.md)里：

| 采纳了什么 | 依据 |
|---|---|
| `app`、`sdk`、`plugins` 三个文件夹，插件平放 | 13 个仓库都平铺；[Kova](https://github.com/mbogusiak/kova) 也是这样三分 |
| 两个工作区，`sdk` 和 `plugins` 放一起 | moon、proto、Mandara 分开；和插件放一起，改一个契约，一条命令就查完所有插件 |
| 开发包用 MIT，主程序用 AGPL | Zed 的主程序是 GPL，给扩展作者的包是 Apache-2.0 |
| 插件互不引用，共用的库放 `sdk/libs`，都由脚本拦 | Zellij、moon 都没拦住 |
| 两个测试插件放 `sdk/fixtures`：`fixture-all` 把每个接口用一次；`fixture-raw` 不用开发包，专发坏消息，正好验[插件方案「要保证的事」](../../architecture/plugins/v4-rust-plugins.md#要保证的事)第 20 条 | 前一个有 7 家这么做，后一个学 Nushell。不放 `plugins/`，免得当成官方插件发出去 |
| 命令行的包叫 `fuyu-command` | 旧版已经有 `fuyu-cli`，会话照着名字编，容易编错 |
| 插件的 `.wasm` 有上限：小的 300 KB，大的 1 MB | 见下面的算法 |
| 一个包平常不到 1 万行，过 2 万行写理由，用脚本查 | 见「一个包多大」 |
| 主程序工作区的调试配置里给 wasmi 开最高优化 | Zellij 的 `Cargo.toml` 就这么写。不开，调试版里插件会很慢 |
| 开发版的插件路径运行时再找 | Zellij 在编译时写死，设了 `CARGO_TARGET_DIR` [就会坏](https://github.com/zellij-org/zellij/blob/main/CONTRIBUTING.md)。我们的构建目录会变 |

内存、CPU、启动时间写成一条命令，超了红线就算失败，这一条学 Mandara，写在 [PRD 的「目标」](../../architecture/rust-rewrite/prd.md)里。

**插件体积怎么换算成内存**：小样里 30 个插件共用一份 204 KB 的代码占 9.4 MB，各带一份占 22.1 MB。(22.1 − 9.4) ÷ 29 ÷ 0.204，每多 1 MB 代码约多占 2 MB 内存。30 个插件要是都像 Zellij 那样平均 2.3 MB，光代码就约 150 MB【推，只有一个数据点】。M1 要实测。

**没采纳**：把 `app/system/<组>`、`app/shell/<层>` 改成 `app/system-net`、`app/shell-ui` 这样平放。平放的好处是同一层里全是包，不会有的是包、有的是大类。没改，是因为先看得清一层大类更要紧：系统能力有十组，再加外壳四层，全摊在 `app/` 下面，反而找不到入口。

## 一个包多大

| 仓库 | 包 | 中位行数 | 四分之三的包不到 | 最大的包占全部 |
|---|---|---|---|---|
| moon | 74 | 900 | 2,500 | `action-graph` 9% |
| Zed | 241 | 1,400 | 4,800 | `editor` 11%（入口包 `zed` 只占 2%） |
| rust-analyzer | 37 | 3,300 | 21,800 | `ide-assists` 14% |
| Bevy | 67 | 5,200 | 9,700 | `bevy_ecs` 18% |
| COSMIC 小程序 | 18 | 900 | 1,900 | `cosmic-app-list` 18% |
| Codex | 174 | 1,700 | 7,800 | `tui` 25%，`core` 22% |
| Mandara | 20 | 8,300 | 20,000 | `mandara-ui` 33% |
| Nushell | 45 | 3,400 | 7,500 | `nu-command` 35% |
| Helix | 13 | 2,400 | 9,500 | `helix-term` 35% |
| Zellij | 21 | 只算自带插件 3,600 | 只算自带插件 6,700 | `zellij-server` 39% |
| Kova | 12 | 19,300 | 42,400 | `kova_ui` 39% |
| Warp | 83 | 1,500 | 5,400 | `app` 68% |
| Lapce | 4 | — | — | `lapce-app` 80% |
| **浮屿旧版** | 8 | — | — | `fuyu-kernel` 63%（22.7 万行，全部 36.0 万） |

只数大类下面那一层的包，宏、模糊测试这类附件不算。Codex、Warp、moon、Kova 没抽样，按每行 35 字节折算。浮屿的行数是直接数的：`src/desktop/tauri` 里进了 git 的 `.rs`，不算 `examples/`。

- **包多不等于拆开了。** Warp 有 83 个包，三分之二的代码还在一个里。守得住的几家，入口包只管拼装，功能都在别的包。
- **平常 1 千到 1 万行。** 45 个包以上的 6 个项目（moon、Zed、Bevy、Codex、Nushell、Warp），四分之三的包都不到 1 万行，过 2 万行的只占 0–14%。
- **太小也别单独成包**，除非为了挡住一个重依赖，或者要单独发布。Zed 有三成的包不到 600 行。
- **主程序里最容易长胖的是界面那块**：上表超过两成的 8 家，多数最大的包就是界面或应用本身。两成这条线没写成检查，只当提醒。
- **一个插件一个包。** 照[功能拆分表](../../architecture/rust-rewrite/features.md)的旧代码行数算，中位约 3,800 行，和 Zellij 自带插件的 3,600 差不多。`agents`、`todos`、`clipboard`、`messages` 过了 2 万，先在包里分文件夹；Zellij 最大的插件 `configuration` 有 2.7 万行，也没拆包。

## 几个问题

**工作区一个还是两个？** 两个。

- 放一起的好处本来是「一条命令全编」，但稳定版 Cargo 做不到：[给某个包写死编译目标还没转正](https://doc.rust-lang.org/cargo/reference/unstable.html#per-package-target)。Zellij 放一起，也得分两次编。
- 分开以后，插件的锁文件里没有 GPUI，升级 GPUI 不会动到插件【推】。编译配置也能各写各的，moon 的 `wasm/` 就单独写了一份。
- 跨工作区按路径引用没问题，moon 就这样引。它的开发包放在主程序那边，我们放插件这边。
- 代价：改了契约，主程序那边要另编一遍，靠 CI 兜底。退路是合成一个，学 Zellij、Zed 用 `default-members` 只编主程序，插件靠脚本另编。

**xtask 还是脚本？** 脚本。

- 用 xtask 的 5 家（Zed、Zellij、rust-analyzer、Helix、Mandara）主体都是 Rust 仓库，Bevy 的 `tools/ci` 是同一个意思。Nushell、COSMIC、Lapce、moon 没用。
- 我们的排队、合并、CI 都是现成的 Node 脚本，手机和官网也离不开 Node。
- 给插件用的命令（新建、编、调试、打包）写进 `fuyu` 命令行，第三方同样能用。产品里不带 Node。

**怎么命名？**

- 量过的 11 个仓库里，8 个的文件夹名等于包名。例外是 moon 的两个仓库（文件夹统一去掉前缀）和单独发布的 GPUI；其余各家也有零星例外，都是要单独发布的包、改过的第三方库和最外层那个包。
- 要发布的从第一天就带前缀。GPUI 单独发布时，`sum_tree` 这样的 5 个包只好改叫 [`gpui_sum_tree`](https://github.com/zed-industries/gpui/blob/main/crates/sum_tree/Cargo.toml)，文件夹没跟着改。
- 看名字能分出是哪一类：Nushell 的 `nu-*` 是库、`nu_plugin_*` 是插件，COSMIC 的小程序叫 `cosmic-applet-*`。

**插件放主仓库还是分开？** 先放主仓库。Zellij 是从分开合回来的；Zed 先在主仓库里写，2024 年 10 月起才一个个搬出去。

## 多家一致的做法

| 做法 | 谁这么做 | 我们 |
|---|---|---|
| 一层大类，里面平放；成员写通配 | 13 个仓库都平铺；通配是 rust-analyzer、moon 在用，[Cargo 文档](https://doc.rust-lang.org/cargo/reference/workspaces.html)也这么建议 | `plugins/*`，加插件不改名单 |
| 契约是单独的薄包，两头都引用它 | Nushell 拆成四个包，embedded_gpui 的 `schema`，Zed 的 `extension_api` | `sdk/api`、`sdk/system`、`sdk/contracts` |
| 数据类型的包不碰界面库 | [Zed #46845](https://github.com/zed-industries/zed/pull/46845) | `sdk/view` 只有类型，画的在 `app/render` |
| 编插件只有一个入口 | Zellij、Mandara 的 xtask，Zed 的共用打包代码，moon 的 CI 动作 | `fuyu plugin build`，主程序、CI、第三方都走它 |
| 有专门给测试用的插件 | Zellij、Zed、Mandara、moon、proto、Nushell、embedded_gpui | `fixture-all` |
| 给作者一套假的主程序 | Nushell、moon、proto 的测试包 | 进 `sdk/plugin`，官方插件也用它测 |
| 用发布版的开发包编插件，或者在工作区外试编 | Zed 的 3 个官方扩展；Bevy 在工作区外试编 | CI 跑 `cargo publish --dry-run`，它会解出来单独编一遍 |
| 整机测试只假系统边缘 | Zellij | `app/tests`，不用一上来就开真机 |
| 每个插件自带版本、更新说明、图标、文案、样本 | moon、COSMIC、Mandara 的样例，各有其中几样 | 插件文件夹里全放齐 |
| 共用的东西先做好，再写官方插件 | Zellij 没这么做，回头补花了 142 个文件 | 界面组件和 `sdk/libs` 先做 |
| 接口只加不改 | Zed 留着 10 份旧接口，要破坏的攒一批再发 | 同一个主版本只加不改 |

## 不照搬的

| 做法 | 谁 | 为什么不 |
|---|---|---|
| 官方功能编进主程序的一个大包 | Mandara、Zed | 我们定了功能都是插件。`mandara-ui` 不到两个月就长到约 25 万行 |
| 每个组件或插件一个仓库 | COSMIC、Lapce、现在的 Zed | 改一个契约要动几十个仓库 |
| 编好的 `.wasm` 进 git | Zellij | 34 MB，每改一次都再存一份。只留一两个给兼容测试用的旧样本 |
| 手写成员名单 | Zed 列了 248 个；Zellij 在 `Cargo.toml` 和 xtask 里各抄一份 | 几个会话同时加插件会撞 |
| 开发包的版本跟主程序走 | Zellij、Nushell | 每发一版主程序，作者都要跟。Zed、moon 都是分开的 |
| 插件引用别的插件 | moon 41 个里 11 个 | 就不能单独换、单独更新了。要共用就进 `sdk/libs` 或契约 |
| 建 `common`、`utils` 这种包 | `zellij-utils` | 什么都往里放，最后开发包也拖着它 |
| `xxx` 加 `xxx_ui`，一个功能两个包 | Zed 有 14 个 `_ui` 包 | 我们插件的界面只是数据，同一个包里分文件夹就够 |
| 统一依赖特性的辅助包 | Zed 试过又撤 | Cargo 自己的同类功能还没做完，先不管 |

## 逐个看

### Zed（约 9.7 万星，[`0608a2c2d`](https://github.com/zed-industries/zed/tree/0608a2c2d00fdc5b049faad7978c93bb22b8d0af)）

- **顶层**：`crates/` 主程序，`extensions/` 官方扩展，`tooling/` 工具，`script/` 99 项脚本。`crates/` 下 241 个包，全部平铺。
- **扩展和主程序同一个工作区**，只有 4 个，`default-members` 只编主程序。检查脚本里写明[扩展不该用工作区的共用依赖](https://github.com/zed-industries/zed/blob/main/tooling/xtask/src/tasks/package_conformity.rs)。3 个官方扩展引用 crates.io 上发布过的开发包，`glsl` 还停在 0.1.0；只有测试用的那个引用本地源码。
- **开发包** `crates/extension_api` 里留着 10 份 `wit/since_v*`。要破坏兼容的改动先记进 [`PENDING_CHANGES.md`](https://github.com/zed-industries/zed/blob/main/crates/extension_api/PENDING_CHANGES.md)，攒一批再发。
- **官方扩展多数搬走了**：[Ruby](https://github.com/zed-industries/zed/pull/19098) 2024-10 先走，多数在 2025 年 2–9 月搬去 [zed-extensions](https://github.com/zed-extensions)（55 个公开仓库），[搬一个要走一长串步骤](https://github.com/zed-industries/zed/blob/main/extensions/EXTRACTION.md)。[市场](https://github.com/zed-industries/extensions)又是一个仓库，1,614 个子模块。
- **编扩展的代码只有一份**（`extension_builder.rs`），主程序装开发中的扩展、命令行打包都用它。
- **他们的教训**：
  - 设置的数据类型单独拆包，主要就为了改 GPUI 时不用重编它（[#46845](https://github.com/zed-industries/zed/pull/46845)）。
  - 用 cargo-hakari 统一依赖特性，[2025-04 加上](https://github.com/zed-industries/zed/pull/27277)，[半年后撤了](https://github.com/zed-industries/zed/pull/40216)：自动升级依赖时要多跑一步，还怀疑它引起多余的重编。
  - 自己写了几条 [GPUI 检查](https://github.com/zed-industries/zed/tree/main/tooling/lints)，拦在界面线程读文件、在画的时候改状态。

### Zellij（约 3.7 万星，[`f9f665b2f`](https://github.com/zellij-org/zellij/tree/f9f665b2fd9246c91a6071ac755ba2aca4de28fe)），和我们最像

- **顶层**：21 个包，一个工作区。`zellij-server`、`zellij-client`、`zellij-terminal`、`zellij-utils`、开发包 `zellij-tile`、整机测试、`xtask` 直接摆在根上，`default-plugins/` 下 13 个插件，其中 1 个只给测试用。自带功能就是 wasm 插件，也用 wasmi。
- **怎么编**：普通 `cargo build` 只编主程序。`cargo xtask build` 先用一条命令编完所有插件，共用的包只编一次，再编主程序；[源码没变就跳过](https://github.com/zellij-org/zellij/blob/main/xtask/src/build.rs)。
- **编好的 `.wasm` 提交进 git**：15 个文件 34 MB，114 个提交动过。
- **测试**：`fixture-plugin-for-tests` 专门给测试用。整机测试[每条起一个进程跑整个程序](https://github.com/zellij-org/zellij/pull/5269)，只把终端、文件这些系统边缘换成假的，替掉了大部分 docker 测试。
- **他们的教训**：
  - 开发包直接依赖 `zellij-utils`（约 17 万行，带命令行解析、配置解析）。插件作者的仓库因此[被报了命令行库带进来的漏洞](https://github.com/zellij-org/zellij/issues/3588)，2024-09 报的，还开着。
  - 自带插件早年各画各的界面，2026-12 才统一到开发包的组件上，为此[补了 12 个接口、改了 142 个文件](https://github.com/zellij-org/zellij/pull/6063)。
  - 从 cargo-make 换成 xtask，一个主要原因是原来[一次构建把插件编了约 10 遍](https://github.com/zellij-org/zellij/pull/2012)。
  - 开发包和 `status-bar`、`strider` 两个插件原来各是一个仓库，2021-02-09 一天里[合进主仓库](https://github.com/zellij-org/zellij/commit/7bab33e5d)。

### Lapce（约 3.9 万星，[`fb9151b07`](https://github.com/lapce/lapce/tree/fb9151b0729002c3ec500fa86bf8b7bdcb2f3d77)）

- **顶层**：4 个包摆在根上，`lapce-app` 一个占 80%。构建用 Makefile。
- **插件全在别处**：开发包 [`psp-types`](https://github.com/lapce/psp-types) 是另一个仓库，主程序按提交号引用。它和给作者用的 [`lapce-plugin-rust`](https://github.com/lapce/lapce-plugin-rust) 都停在 2024-08-19。

### COSMIC（[总仓库](https://github.com/pop-os/cosmic-epoch)约 7,100 星；[小程序](https://github.com/pop-os/cosmic-applets/tree/a01d2a8d077ddfa193536ca9f5ea2cbd909ad22d)）

- **总仓库只有 30 个子模块**，每个组件一个仓库。小程序那个仓库里 19 个包，一个工作区，基本平铺。
- **每个小程序的文件夹自带一切**：`data/` 图标、`i18n/` 文案、`src/`。中位约 900 行，最大 3,700 行。
- **开发包** [`libcosmic`](https://github.com/pop-os/libcosmic) 和[模板](https://github.com/pop-os/cosmic-applet-template)各是一个仓库。小程序的清单里留着一段注释掉的本地路径，两边一起改时手动打开。构建用 `just`。
- **他们的教训**：
  - 12 个小程序原来各编一个 10–24 MB 的程序，[合成一个后共 40 MB](https://github.com/pop-os/cosmic-applets/pull/282)，编译和启动也快了。
  - 有人想让所有组件用同一套编译器和依赖，[得改 13 个仓库、开 13 个 PR](https://github.com/pop-os/cosmic-epoch/issues/2478)。维护者的理由也成立：分开才能一个个测、一个个发。

### Helix（约 4.7 万星，[`ffcec2ede`](https://github.com/helix-editor/helix/tree/ffcec2edeb996a0169ca50e5d3e707cf1a1fb4b4)）

- **顶层**：13 个 `helix-*` 包平铺在根上，加 `xtask`（生成文档，查主题和语法）、`runtime/`、`book/`。没有插件。
- **他们的教训**：[架构文档](https://github.com/helix-editor/helix/blob/master/docs/architecture.md)自己承认，`helix-view` 本想做成不认识界面的一层，结果还是和终端绑在一起。只有一种前端时，「以后能换」的那层守不住【推】。

### rust-analyzer（约 1.7 万星，[`f7b00e728`](https://github.com/rust-lang/rust-analyzer/tree/f7b00e7289dc3bf8fb2674932b902f5429c2246d)），讲得最成体系

- **顶层**：`crates/` 37 个，`lib/` 7 个能单独发布的库，`xtask/`、`editors/`、`docs/`。成员写通配 `crates/*`，根上没有包，内部包版本一律 `0.0.0`。没有插件。
- **公开说过的**（原作者 matklad 的文章，加仓库里的[规矩](https://github.com/rust-lang/rust-analyzer/blob/master/docs/book/src/contributing/style.md)）：
  - [1 万到 100 万行都该平铺](https://matklad.github.io/2021/08/22/large-rust-workspaces.html)：包名本来就没有层级；`ls` 一眼看全；新包不用想塞哪层。
  - [包的依赖图要宽，不要长](https://matklad.github.io/2021/09/04/fast-rust-builds.html)：一个公共词汇包，许多互不相干的功能包，最后一个包拼起来。一个包最要紧的是它**不依赖**谁。
  - [每个包只留一个集成测试程序](https://matklad.github.io/2021/02/27/delete-cargo-integration-tests.html)：Cargo 自己这么改，编测试快了 3 倍。
  - [加一个东西不该多改一行构建配置](https://matklad.github.io/2023/12/31/O%281%29-build-file.html)。
  - 改动分三类：改内部，能用、有测试、不崩就行；加公开接口，细看；**加一条包和包之间的依赖，要很少**。
  - [核心严，功能松](https://matklad.github.io/2026/05/12/software-architecture.html)：每个功能出错都拦在自己里面，所以敢让很多人写。我们的插件是同一个道理。

### Bevy（约 5.1 万星，[`83c7de065`](https://github.com/bevyengine/bevy/tree/83c7de065a30d15dda51580fd612bd0f498b825a)）

- **顶层**：`crates/` 67 个、`tools/` 8 个、`examples/` 475 个源文件、`benches/`、`tests/`。一个工作区。第三方插件都在自己的仓库。
- **构建**：`tools/ci` 是 Rust 写的检查入口，本地就能跑 CI 的检查。
- **`tests-integration/` 故意放在工作区外面**，[专查外人引用时宏还能不能用](https://github.com/bevyengine/bevy/pull/17330)。给插件作者的[建议](https://bevy.org/learn/quick-start/plugin-development/)：包要小，只开用得到的特性，写明兼容哪个版本。

### Nushell（约 4.1 万星，[`ff2047e43`](https://github.com/nushell/nushell/tree/ff2047e43603436616af8641882eae30038ef2bc)）

- **顶层**：`crates/` 45 个，加 `toolkit/`（用自己的语言写的工具）。主程序、开发包、官方插件同一个工作区。8 个 Rust 插件里 5 个真用，1 个样例，2 个只给测试用。
- **插件相关的包[拆成四个](https://github.com/nushell/nushell/pull/12563)**：只有类型的协议、两头共用的、主程序这头、作者那头。理由是两头能并行编，谁也不拖谁。
- **测试**：`nu-plugin-test-support` 给作者用。`nu_plugin_stress_internals` 故意不用开发包，直接发原始消息，好核对消息格式有没有变。主程序的集成测试只编成一个程序，不是一个文件一个。
- **他们的教训**：开发包还连着引擎，小插件 `nu_plugin_inc` 也要编 209 个包，[清了一次剩 150](https://github.com/nushell/nushell/pull/19665)。

### Mandara（约 250 星，GPUI 加 wasm，2026-10-27 才建，[`52aa4889d`](https://github.com/theHamdiz/mandara/tree/52aa4889d40213dc008c76a501e0fb826fbf160f)）

- **顶层**：`crates/` 20 个、`plugins/examples/`、`vendor/`（带着改过的 GPUI）、`xtask/`。
- **101 个自带插件全编在 `mandara-ui` 一个包里**，走的不是第三方那条路。加一个，除了自己的代码和图，还要改 6 个集中登记的文件（按它的 [`AGENTS.md`](https://github.com/theHamdiz/mandara/blob/main/AGENTS.md) 数的）。
- **第三方样例在工作区外面**，自己的锁文件 33 个包，主程序那份 953 个。没有 Rust 开发包，作者把接口文件拷过去生成代码。
- **内存预算是一条命令**：`cargo xtask resource-check` 起一个干净环境，等 180 秒，常驻内存过 64 MB、匿名内存过 28 MB、线程过 32 个、CPU 过 0.5%，任何一样都算失败。

### 顺带看的

- **[moon](https://github.com/moonrepo/moon)**（约 4,200 星）：`crates/` 74 个是一个工作区，[`wasm/`](https://github.com/moonrepo/moon/tree/master/wasm) 12 个测试插件是另一个，锁文件 1,040 对 222 个包。姊妹项目 proto 也这么分，因为放一起时 [Windows 上发布和测试老出问题](https://github.com/moonrepo/proto/pull/144)。
- **[moon 的官方插件](https://github.com/moonrepo/plugins)**：41 个 wasm 插件一个仓库，按类分四个文件夹，共用代码另放 9 个包。每个插件有自己的版本、`CHANGELOG.md`、`tests/` 和 git 标签，一个个发。
- **[Kova](https://github.com/mbogusiak/kova)**（GPUI 加 wasm，2026-11-27 才建，0 星）：`crates/`、`sdk/`、`plugins/` 三分。
- **[Tauri 官方插件](https://github.com/tauri-apps/plugins-workspace)**：30 个插件一个仓库。每个改动附一个小文件，写哪个包升哪一级，发版时再合并，很多人同时改也不撞。

只用来对数或查一两处的 7 个：[Codex](https://github.com/openai/codex)、[Warp](https://github.com/warpdotdev/warp)、[GPUI](https://github.com/zed-industries/gpui)、[embedded_gpui](https://github.com/zed-industries/embedded_gpui)、[gpui-kit](https://github.com/longbridge/gpui-kit)、[Zed 的市场](https://github.com/zed-industries/extensions)、[COSMIC 的启动器](https://github.com/pop-os/launcher)。

## 没核实的

- 行数是折算的，不是数出来的。
- 「1 MB 代码约 2 MB 内存」只有一个数据点，而且小样里 wasmi 是用到哪段才翻译哪段。
- Zed 为什么把官方扩展搬出去，没找到他们写的理由。
- Lapce 开发包停更的原因没查到，也没找到他们自己写的总结。
- 两个工作区在 Windows 上的编译时间和磁盘占用没量。

定稿时又打开原文核对了一遍：正文引用的 PR 和 issue，matklad 的五篇，Cargo 的两处文档，Zed、Zellij、Helix 的脚本和说明文件。没碰到限流。目录树和 `Cargo.toml` 里数出来的，是拿当天的快照重算的。`libcosmic`、COSMIC 的模板、gpui-kit 和启动器只看了目录或清单，没再打开。
