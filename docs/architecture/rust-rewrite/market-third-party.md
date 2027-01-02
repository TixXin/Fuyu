---
status: proposed
last_reviewed: 2027-01-02
---

# 新版市场：别人做的插件怎么上架

**建议沿用旧版第 3 版那条流水线，只换掉「从源码编」和「看什么」两步。** 旧版市场已经在收别人的插件（`fuyu-plugins` 的 `plugins/v3/` 下除 `fuyu` 外有 3 位作者），投稿、验签、报告、批准、撤下都跑着。

## 现在有什么，缺什么

| 环节 | 现状 |
|---|---|
| 新版市场本身 | 12-28 上线，有了第一批官方插件，见[上架说明](market-publishing.md) |
| 客户端验收 | 有。仓库主人要和 `@作者` 一致、完整提交号、作者签名（带插件类型）、撤下名单 |
| 本地打包 | 有。`fuyu plugin pack` 出未审核的 `.fuyu` |
| 作者生成钥匙、签名 | 有。`fuyu plugin keygen` / `sign`，钥匙文件和第 3 版通用 |
| 投稿、检查、审核、发布 | 12-28 合进了 `fuyu-plugins`，目录每天重签在跑，官方插件用它上架过三批。别人的插件 2027-01-02 预演到了「能上架」，没开放。见[做到哪了](#做到哪了) |
| 申诉和恢复上架 | 走 `fuyu-plugins` 的 issue，写进了[作者文档](../../plugins/next/publish.md#下架撤下和申诉) |

## 建议的流程

```text
作者                         投稿检查（不带任何密钥）          维护者        合入后
推源码 → fuyu plugin sign →  验签、核仓库主人                  看报告        重新编 → 发 Release
开 PR 到 fuyu-plugins        按提交号从源码编 Rust / Node      批准、合入    目录钥匙签 index.v4.json
                             和上一版对比，贴报告
```

- 投稿文件放 `plugins/v4/<作者>/<名字>.json`，字段照第 3 版（`name`、`path`、`authorKeys`、`versions`）。见[第 3 版市场 CI](../plugins/v3-market-ci.md)。
- 作者在第 3 版登记过的钥匙继续用，不用重做。
- 包发到 `fuyu-plugins` 的 Release，不进仓库。
- 每天重签目录时要带上第三方条目。

## 从源码编

编的时候会跑作者的代码（Rust 的 `build.rs` 和过程宏也算），所以这一步只给只读令牌，不给任何密钥。

| | Rust 插件 | Node 插件 |
|---|---|---|
| 依赖 | 要 `Cargo.lock`。浮屿的 SDK 换成市场固定的那一份 | 要 `package-lock.json`，只收 npm 官方源，`npm ci --ignore-scripts`。SDK 同左 |
| 工具 | 固定 Rust 版本和 `fuyu` 命令行的提交号 | 固定 Node 版本和 `fuyu` 命令行的提交号 |
| 检查 | `fuyu plugin check` 加大小上限 | 同左，加类型检查 |

## 审核看什么

新版不设权限，装进来的插件什么都能调，所以**挡住坏插件主要靠审核**。报告至少列出和上一版的差别：

- 新增或换版本的依赖。
- 新增的服务调用（`uses`）、提供的服务、接入点、监听项。
- 新出现的网址；Node 插件另查起子进程、读用户主目录、运行时拼代码。
- 原生程序、混淆代码、源码里像密钥的字符串：直接不收。

`uses` 是作者自己写的清单。12-28 起主程序会拒绝没写进清单的调用，回错误码 `undeclared`（`src/fuyu/app/kernel/src/unit/heard.rs`），所以报告里的「新增服务调用」绕不过去。

## 要你定的

| 问题 | 建议 |
|---|---|
| 谁批准 | 首次上架和有风险项的更新由你或指定的协作者批准；同一仓库、同一钥匙、没新风险的更新自动通过（第 3 版现在就是这样） |
| 什么时候开放 | 官方目录先上线，再用一个 Rust 和一个 Node 测试插件走通全程，然后开放 |
| 申诉走哪里 | `fuyu-plugins` 的 issue，不另做系统 |

## 分几步做

1. 官方的 `index.v4.json` 上线（做完）。
2. 命令行加生成钥匙和签名（做完）。
3. `fuyu-plugins` 加第 4 版的检查、报告和发布工作流（做完，12-28 合入）。批准就是维护者合入 PR。
4. 两个测试插件预演（做完，走到能上架为止，没有合入）。
5. 作者文档（写完，[打包和发布](../../plugins/next/publish.md)），开放投稿（等下一版 Fuyu Next 发布）。

## 做到哪了

`check-v4.yml` 查投稿，`comment-v4-report.yml` 贴报告，`publish-v4.yml` 编、签、发布，并每天重签目录。编插件在容器里：下依赖时联网，编译时断网，拿不到任何密钥和运行器令牌。不像第 3 版那样自动通过更新，每次上架都要维护者合入。

2027-01-02 用一个 Rust、一个 Node 测试插件，照作者的步骤新建、编、签名，再开投稿 PR（[fuyu-plugins#113](https://github.com/TixXin/fuyu-plugins/pull/113)，没合入就关了）：查投稿、在 GitHub 的 x64 机器上编、贴报告、用一次性钥匙试排目录，都通过，约 2 分半。冒充仓库主人的投稿、编不过的第二版，在本机试过，都被挡住。**没走过的**：从别人账号的 fork 开 PR、合入后给别人的插件真签名上架、在 Fuyu Next 里装上它。第一个真投稿要盯着走完这三步。

预演查出、已经合进 `fuyu-plugins` 的（[fuyu-plugins#112](https://github.com/TixXin/fuyu-plugins/pull/112)）：

| 问题 | 改法 |
|---|---|
| 市场要换掉的 Node 开发包名还写着 `@fuyu/plugin`，实际是 `@fuyu-app/plugin`，所以用的一直是作者锁的那一份 | 改名 |
| 报告没列依赖、网址和敏感调用，[审核看什么](#审核看什么)里要求的没做 | 补上；作者源码里有程序文件或像密钥的字符串，检查直接不过 |
| 删掉投稿文件，插件仍留在目录里，只能动用撤下钥匙 | 删了就离开目录，装了的照常用 |

## 开放前后要做的

**什么时候开放**（用户定，2027-01-02）：**0.1.5 的下一版 Fuyu Next 发布以后就开**，不再等「至少 20 台机器各开满 5 天」。等这一版，是因为它和 0.1.5 有一处接口不兼容（打开、更新窗口时窗口名改成必填），**开放以后契约只加不改**（`src/fuyu/AGENTS.md`「改契约」）。

那一版公开后按顺序做：

1. `fuyu-plugins` 的 `market/v4/tools.json` 换成新标签的提交，开 PR、合入。
2. 从同一个标签打好 `@fuyu-app/plugin` 0.1.2，用户登录后发，见[开发包从哪个提交发](#开发包从哪个提交发)。
3. 改下表这几处，先给用户看，再一起上线。

**开放那天改这几处，一起上**

| 在哪 | 现在 | 改成 |
|---|---|---|
| `docs/plugins/next/publish.md` 开头的引用 | 市场还没开放投稿…… | 市场已开放投稿。Fuyu（正式版）的投稿流程不适用于这里。 |
| `docs/plugins/next/README.md`「现在能做到哪一步」 | 市场还没开放投稿，签名的命令已经能用，见打包和发布。 | `市场已开放投稿，步骤见[打包和发布](publish.md)。` |
| `docs/plugins/next/README.en.md` 最后一句 | The market does not take submissions yet. | `The market takes submissions: see [packaging and publishing](publish.md).` |
| 官网 `fuyu-desktop` 的 `classic/src/i18n-pages.ts`，Fuyu Next 的「上架」 | 投稿还没开放，先从文件安装 | 官方市场已开放投稿 |
| 同一个文件，英文的 Publishing | Submissions are not open yet; install from a file | The official market takes submissions |
| `fuyu-plugins` 的 `plugins/v4/README.md` 第一段 | 投稿还没开放。…… | 删掉中英文「还没开放」那两句 |
| `fuyu-plugins` 的 `CONTRIBUTING.md` 和 PR 模板 | 只讲第 3 版 | 加一句：Fuyu Next 的插件看 `plugins/v4/README.md` |

改完 `fuyu-desktop` 跑 `pnpm docs:import --update` 和 `pnpm site:deploy`，文档和那句话才会上官网。

**平时审投稿**：第一次投稿的人，要在 PR 里点「Approve and run」检查才开始跑。读完报告和源码，先点 Approve 再合入：第一次上架、换钥匙、换仓库时，发布前会再核一次是谁放行的，只合入、不批准，作者又删了 fork 的话会被扣住。

## Rust 开发包怎么给作者

**开放投稿不用等 crates.io。** `fuyu plugin new` 写的是 `fuyu-plugin = { git = "https://github.com/TixXin/fuyu" }`，作者现在就能编：预演里第一次约 1 分钟，要下 431 MB。市场编的时候两种写法都换成固定的那一份。

发到 crates.io 的好处是下载小、有 docs.rs 文档，也免得 `fuyu-plugin` 这个名字被别人占走。

- **要发 28 个包**，都是 0.1.0，2027-01-02 `cargo publish --dry-run` 全部通过：`fuyu-view`、`fuyu-api`、`fuyu-plugin`，`fuyu-system-*` 12 个，`fuyu-contracts-*` 11 个，`fuyu-libs-edits`、`fuyu-libs-agents`。
- 不发的标了 `publish = false`：命令行 `fuyu-command`（编译时要读旁边的源码，继续用 `cargo install --git`）、`fuyu-relay`、`fuyu-wasm-opt`，还有三个空包 `fuyu-contracts-info`、`fuyu-libs-lunar`、`fuyu-libs-sessions`。
- **crates.io 限制新包一次最多 5 个，之后每 10 分钟 1 个**（[它的说明](https://crates.io/docs/rate-limits)），全部发完约 4 小时。写信给 help@crates.io 可以申请放宽。
- 发出去的版本不能改也不能删，以后每改一次 `sdk/` 要发新版本号。

第一次要用户本人来：在 crates.io 用 GitHub 登录、验证邮箱、建一个能发新包的令牌，然后在 Fuyu Next 最新发布标签的一份干净检出里跑。试发跑的是 `main`，换到标签后先加 `--dry-run` 再跑一次。先登录，令牌贴在它的提示里：

```bash
cargo login
```

第一批 5 个，占住名字，也够写大多数插件：

```bash
cargo publish --manifest-path src/fuyu/Cargo.toml -p fuyu-view -p fuyu-api -p fuyu-plugin -p fuyu-system-base -p fuyu-libs-edits
```

剩下 23 个按依赖先后，每 10 分钟发一个，中途断了删掉已经发过的再跑：

```bash
for name in system-capture system-legacy system-sound contracts-agents contracts-clipboard contracts-island contracts-media contracts-messages contracts-planner contracts-plugins system-data system-desktop system-image system-integration system-machine system-net system-relay contracts-ai contracts-capture contracts-search contracts-sync system-input libs-agents; do
  sleep 610
  cargo publish --manifest-path src/fuyu/Cargo.toml -p "fuyu-$name" || break
done
```

全部发完后，把 `fuyu plugin new` 默认写的引用从 Git 换成版本号（`src/fuyu/sdk/cli/src/plugin.rs` 的 `Sdk::Repository`）。

## 开发包从哪个提交发

**从市场固定的那个提交发（`fuyu-plugins` 的 `market/v4/tools.json`），不从 `main` 发。** 它要等于 Fuyu Next 最新发布版的标签。`main` 上有还没发布的能力，作者用了，市场编不过，用户的浮屿也没有。每发一版 Fuyu Next，按这个顺序跟一次：把 `tools.json` 换成新标签的提交，再从同一个标签发 npm 和 crates.io。

- **npm**：2027-01-02 从 `next-v0.1.5` 发了 0.1.1。做法是从标签里取出 `src/fuyu/sdk/node`，改版本号，`npm pack`，先用打好的包新建、编、点一个插件，再由用户登录后 `npm publish <包>`。发布后要过几分钟才下载得到。
- 能下载以后才改 `main` 里 `src/fuyu/sdk/node/package.json` 的版本号：`fuyu plugin new` 照它写依赖，先改会让新建的 Node 插件装不上。
- **还有一处没对齐**：`fuyu plugin new` 给 Rust 插件写的是仓库的 `main`，可能比发布版新。发到 crates.io 并换成版本号后就没这个问题。

沿用第 3 版的 `release`、`ci-push` 两个环境和目录钥匙。
