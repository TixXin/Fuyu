---
status: accepted
last_reviewed: 2027-01-01
---

# 新版插件市场：怎么上架，要用户做什么

> 1. **市场 2026-12-28 上线，2027-01-01 上了第一批 14 个官方插件**：AI 会话、它的 12 个子插件、终端和编辑器。新版读 `fuyu-plugins` 仓库里的 `index.v4.json` 和 `revoked.v4.json`。
> 2. **[要用户做的](#要用户做的) 5 步里，签撤下名单、放目录、每天重签都做完了**，留着当以后的操作说明。正式的两把钥匙只有用户能碰，写代码的会话不生成、不读、不用。
> 3. **目录 7 天过期，要每天重签一次**，和旧目录一样。过期后不能新装和自动更新，已经装的照常用。撤下名单 90 天过期，要用户每季度重签一次，过期了后果一样；快过期时工作流会报红提醒。

为什么另起一份、规则和旧版一样在哪，见[市场索引为什么另起一份](features/platform.md#市场索引为什么另起一份)。

## 目录里有什么

| 文件 | 写什么 | 谁签 |
|---|---|---|
| `index.v4.json` 和 `.sig` | 每个插件的每个版本：插件类型、网址、大小、校验和、要主程序的哪些能力、提供哪些契约、哪些系统、是不是急修、改没改数据、标题、简介、图标、改了什么 | 目录钥匙 |
| `revoked.v4.json` 和 `.sig` | 撤下的版本和理由；主程序低于哪一版就先停别人做的插件 | 撤下钥匙，平时离线保管 |
| `插件名-版本-序号.png`（或 `.jpg`、`.webp`） | 插件的预览图，和包放在一起。校验和写在目录里 | 跟着目录 |
| `插件名-版本.fuyu` | 插件的包，里面带一份市场的签名。双击它就能装：要有没过期的撤下名单，被撤下的、比已装的旧的不装，名单过期了先联网 | 目录钥匙 |

### 预览图

装之前在市场里把鼠标停在插件上（键盘聚焦也行），能看到它的预览图。

- 做法：插件文件夹里建 `assets/market/`，放最多 3 张 PNG、JPEG 或 WebP，每张不超过 1.5 MB，按文件名顺序排。`build` 把它们放到 `packages/`、写进版本的 `pictures`，**不进 `.fuyu` 包**。超了数量、大小或认不出格式，`build` 直接报错。
- 目录里每张写 `url`、`sha256`、`size`、`width`、`height`。整个字段可以没有；某一张写坏只跳过那一张。老客户端不认这个字段，不受影响。
- 主程序只在用户悬停时才下载，走和包一样的镜像和校验，对不上就丢。缓存在 `<数据目录>/market/pictures/`，最多 24 MB，超了删最久没看的。
- 只换图不换版本号，`build` 不会更新：出一个新版本。

### `needs`：要主程序的哪些能力

浮屿只显示 `needs` 每一项都有人提供的版本。所以 `build` 只往里写主程序自己提供的名字：清单的 `uses` 里在 `src/fuyu/app/packaging/offers.json` 上的那些，加 `points` 的全部接入点。别的插件提供的契约（比如 `search.source/v1`、`ai/v1`）不写，没装提供方插件照样能装能开。

- 名单分 `everywhere`、`windows`、`macos`。`app-fuyu` 的测试 `the_market_knows_every_name_the_main_program_offers` 真的起一次引擎，拿登记出来的名字和名单对，漏了、多了都会挂。用了主程序新能力的插件，在旧主程序上仍然不显示。
- `uses` 或接入点里有名单上没有、`sdk/contracts`、`sdk/system` 里也找不到的名字，`build` 打一行提示，不报错。
- 装之前市场里那张「它能做什么」的清单是照 `needs` 写的，所以只由插件提供的能力（AI、记录等）不在上面。
- 已经放进目录的版本不会改写 `needs`，要改就出新版本号。

### `partOf`、`parts`、`requires`、`betterWith`：插件之间的关系

都从清单原样抄进目录，市场据此写明关系、决定一起装哪些。写法见 `src/fuyu/sdk/GUIDE.md`「要别的插件配合」。

| 字段 | 市场怎么用 |
|---|---|
| `partOf` | 卡片标「「AI 会话」的子插件」。单独装它时先装主插件 |
| `parts` | 主插件装好后一起装，同时最多 3 个。没写这个字段的旧版本带上同一个作者的全部子插件 |
| `requires` | 服务名。还没有人提供时，先装一个提供它的：官方的优先，再是同一个作者的。市场里也没有就提示装了用不了 |
| `betterWith` | 服务名加一句好处，列在「配合使用」下面，给一键安装 |

- 连带要装的里面有别人做的插件时，安装按钮先问一次。
- 主插件或必需的插件没装上就停下，说明是哪一个、为什么。子插件有没装上的，主插件照常可用，详情里列出还缺哪些，点「装齐」重试。
- 用户卸过的子插件不再自动带上。自动更新后新增的子插件会补装。
- 0.1.5 和更早的客户端只认 `partOf` 和包里的 `parts`，别的字段不受影响。

### `webWindow`：有网页窗口

清单里有普通窗口写了 `page`，`build` 就给这个版本加上 `webWindow`，市场和插件详情据此标「有网页窗口，开着时会多占内存」。

- 实测的内存由审核的人写进上架信息的 `webWindow`：`{ "windowsMb": 160, "macMb": 45 }`，两个系统可以只写一个。没写就是空的 `{}`，页面上显示一个大概范围。
- 量法：打开窗口、等页面静下来，把这扇窗的网页进程加起来。不用作者自己报的数。
- 老客户端不认这个字段，不受影响。

### `nativePage`：有原生页面

清单里有普通窗口写了 `native_page`，`build` 就给这个版本加上 `nativePage`，写法和 `webWindow` 一样：`{ "windowsMb": 69, "macMb": 27 }`，由审核的人实测后写进上架信息。市场和插件详情标「有原生页面，开着时大约多占 27 MB 内存」，没写数字就说「几十 MB」。

- 量法：打开窗口、等 15 秒，量这扇窗的 `fuyu-page` 进程。Mac 用 `footprint <进程号>`，Windows 看任务管理器「详细信息」里的提交大小。
- **还在试用，只给官方插件标。** 别人的插件写了也照旧画 `view`，标了反而不对。

### 插件类型和签名

- `plugins[].versions[].runtime` 来自包里 `plugin.toml` 的顶层 `runtime`。`"rust"` 表示 Rust 插件，`"node"` 表示 Node 插件。旧包和旧目录没写时按 `"rust"` 读。新版本上架时会写明类型，重签旧目录时保留原来的写法。
- 写错类型会让打包脚本报错。主程序读目录时会跳过写错的版本，记下原因。安装时再核对包和目录的插件名、版本和类型。有一项对不上就不装。
- 目录签名覆盖整份文件。包签名覆盖文件摘要，其中包括 `plugin.toml`。改了类型就要重新签名，已经上架的包还要换版本号。
- 第三方作者给写了 `runtime` 的版本签名时，依次写六行，分别是 `fuyu-plugin-commit/2`、插件 id、版本、仓库地址、提交号和 `runtime` 的值。用 UTF-8 编码，行间用 `\n`，末尾不加换行。只有没写 `runtime` 的旧条目才按 `fuyu-plugin-commit/1` 的五行格式验签。
- 这一版允许手动装 Node 插件，暂时不能运行。自动更新会跳过 Node 版本。

### 目录的兼容规则

- 一个插件写错了只跳过它自己，别的照样能装。
- 每次重签序号加一。浮屿见过第 9 版，就不再认第 8 版。
- 撤下名单只加不删：要放回来，加一条「放回」。
- 同一个版本号的内容不能换，要改就出新版本号。脚本会拦。
- 数据存在本机 `<数据目录>/market/`：上次的目录和名单、下到一半的包、`state.json`（见过的序号、自动更新开没开、哪些插件要测试版、每个插件认的签名）。

## 做目录的命令

`node scripts/next/market.mjs` 不带参数会列出全部用法。编好的插件文件夹用 `pnpm dev:next --build-only` 出在 `src/fuyu/app/target/dev/bundled`。

在本机试（用测试钥匙，不碰正式的）：

```powershell
node scripts/next/market.mjs keys --out <试验目录>/keys --url http://127.0.0.1:47999
node scripts/next/market.mjs build --plugins src/fuyu/app/target/dev/bundled --out <试验目录>/site --packages-url http://127.0.0.1:47999/packages --index-key <试验目录>/keys/index-test.pem --revocation-key <试验目录>/keys/revocation-test.pem
node scripts/next/market.mjs serve --out <试验目录>/site --port 47999
```

开发版启动前把环境变量 `FUYU_NEXT_MARKET` 设成 `<试验目录>/keys/market.json`，读的就是这个假市场。正式包不认这个变量。

## 要用户做的

1. **定包放哪。** 建议放 `fuyu-plugins` 的一个 Release（比如标签 `next`），不进仓库，免得仓库越来越大。网址是 `https://github.com/TixXin/fuyu-plugins/releases/download/next`。
2. **签撤下名单，第一份市场里一个插件都没有**（用户定，12-28）。只要撤下钥匙（公钥编号 `63fd60abfbf525be`，位置见[第 3 版市场 CI](../plugins/v3-market-ci.md)「密钥和 secret」）。在仓库根跑下面这条，钥匙文件换成自己的。出来的 `revoked.v4.json` 和 `.sig` 90 天有效。目录钥匙只在 CI 里（公钥编号 `d5a27e09caa2594b`），空目录由第 4 版发布工作流在看到撤下名单后签。

```bash
node scripts/next/market.mjs revoke --out <市场目录> --revocation-key <撤下钥匙文件>
```

3. **放上去。** 四个 `.json`、`.sig` 文件进 `fuyu-plugins` 的 `main` 根目录，和旧的 `index.v3.json` 并排；`packages/` 里的 `.fuyu` 和预览图传到第 1 步的 Release。先传包，再放目录。
4. **让 CI 每天重签。** 在 `fuyu-plugins` 每天重签旧目录的那个工作流里，多跑一次 `build`，只给目录钥匙。撤下钥匙不进 CI。旧目录照常每天重签，不能停，旧版用户还在用。
5. **让 CI 提醒撤下名单快过期。** 在同一个工作流的最后加下面这一步，排在重签和推送之后，报红也不耽误目录重签。离过期不到 14 天，或者文件读不到，这一步就失败，日志里写着要跑哪条命令。GitHub 默认会发邮件说工作流失败，收不收得到看账号的通知设置。

```yaml
- name: 撤下名单快过期了吗
  run: |
    node -e '
      const { expires } = JSON.parse(require("node:fs").readFileSync("revoked.v4.json", "utf8"));
      const days = Math.floor((Date.parse(expires) - Date.now()) / 86400000);
      if (days >= 14) {
        console.log(`撤下名单还有 ${days} 天过期`);
      } else {
        console.log(`::error::撤下名单 ${expires} 过期。在有撤下钥匙的机器上跑：node scripts/next/market.mjs revoke --out <市场目录> --revocation-key <撤下钥匙文件>，再把 revoked.v4.json 和 .sig 放上去，然后重跑这个工作流。`);
        process.exitCode = 1;
      }
    '
```

## 官方插件怎么上架

不在自己电脑上打包，走 `fuyu-plugins` 的流水线：它从浮屿受保护的 `main` 取源码，在断网的容器里编，再用目录钥匙签。不用作者签名，凭据是提交在 `main` 里，投稿检查和发布时各查一次。

1. 改插件 `Cargo.toml` 的 `version`，合进浮屿的 `main`。同一个版本号不能换内容。
2. 在 `fuyu-plugins` 里写投稿文件，更新说明放进一个 JSON（`"*"` 是通用的，`"@fuyu/名字"` 单独写，都要 `zh-CN` 和 `en`）：

```bash
node scripts/v4/official.mjs --fuyu <浮屿仓库> --commit <main 上的提交> --notes <说明.json> agents agent-claude
```

3. 开 PR。检查会把每个插件真编一遍，再用一次性钥匙排一遍目录。全绿后由维护者合入，合入就自动签名、发包、更新目录。
4. 主程序的清单或打包脚本有新写法时，先把 `market/v4/tools.json` 的提交换新。

改了数据格式的版本要写 `changesData`，这条路还没接上，用到时先补。主插件要连同清单里 `parts` 的子插件一起上架，不然带装时缺。


要撤下一个版本：在有撤下钥匙的机器上跑 `revoke`，把 `revoked.v4.json` 和 `.sig` 放上去，再让 CI 重签一次目录。用户那边最晚 6 小时停掉它。

没有要撤的，也要在 90 天内重签一次撤下名单：同一条 `revoke` 命令，不带 `--entry`。剩不到 14 天时，第 5 步会每天报红。

## 还没有的

- 动作、推荐套装、主题还没进新目录。
- 其余 49 个官方插件还没上架，分批计划见[其余官方插件怎么上架](market-official-plugins.md)。首次启动时挑插件、从市场下的流程已经写好（`src/fuyu/app/fuyu/src/app/first.rs`，名单在 `packaging/first.json`），没上架的下不到。
- 别人做的插件走另一条流水线（投稿检查、从源码编、审核），12-28 已合进 `fuyu-plugins`，还没开放投稿，开放前差什么见[别人做的插件怎么上架](market-third-party.md#开放前后要做的)。本页的 `build` 只在本机试的时候用。
- 撤下插件时列出「它动过什么、建议换哪几把密码」没做，现在只写撤下的理由。
