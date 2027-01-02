# 打包和发布

> **市场还没开放投稿。** 下面的步骤已经能照着做，只是现在提的 PR 不会合入。Fuyu（正式版）的投稿流程不适用于这里。

发布有两条路：打一个 `.fuyu` 文件自己发，或者投稿到市场。投稿不用自己打包：你交一个提交号，市场从你的源码编，用户装的就是市场编的那一份。

## 发出去之前

- 换成自己的作者名和插件名。`@fuyu/` 开头的只留给官方插件。
- 写清中英文的名字和一句话简介，别留模板里的占位文字。
- 填分类、许可和源码地址，图标放 `assets/`。
- 说清会读哪些文件、连哪些网站、上传什么、停用后留下什么。

## 打出安装包

```bash
fuyu plugin check water
```

```bash
fuyu plugin build water --out out/water
```

```bash
fuyu plugin pack out/water --out out/water.fuyu
```

构建目录里只能有这些：

<!-- only:rust -->
**Rust**

- `plugin.toml` 和 `plugin.wasm`（最多 1 MB）。
<!-- /only -->

<!-- only:node -->
**Node**

- `plugin.toml` 和 `plugin.mjs`（最多 5 MB）。第三方依赖已经打在里面，它们的声明在 `THIRD_PARTY_NOTICES`。
<!-- /only -->
- `assets/`：图标和资源。
- 可选的 `README.md`、`CHANGELOG.md`、`LICENSE`、`THIRD_PARTY_NOTICES`。

发给别人时说清要用 Fuyu Next 打开：对方两个版本都装着的话，双击会交给正式版 Fuyu。

发出去之前，找一台没装过这个插件的电脑装一次，再拿上一版的数据试一次更新。

## 打包失败怎么办

| 提示 | 怎么改 |
|---|---|
| 缺清单、入口不对或有两个入口 | `pack` 要的是 `build` 生成的目录，不是源码文件夹 |
| 官方前缀 | 把 id 换成自己的 `@作者/名字` |
| 纯资源包 | `pack` 只收带代码的插件 |
| 目录有多余的东西 | 移走签名、源码、`node_modules`、脚本、可执行程序、动态库和链接 |
| 文件名不合法或重名 | 路径最多 200 字节，避开 Windows 保留名，不能只差大小写 |
| 超过大小或数量限制 | 最多 5000 项，展开合计 100 MB，成包 20 MB |
| 输出位置不对或文件已存在 | `--out` 指向构建目录外的新文件，上级目录要先建好 |

## 投稿到市场

### 投稿之前

- 源码在**公开的 GitHub 仓库**里，你是仓库主人，或者是拥有它的组织的公开成员。
- 插件 id 是 `@仓库主人/名字`，全小写。仓库在 `github.com/SomeOne/water`，id 就是 `@someone/water`。
- 清单里写上仓库地址和许可。新建的插件没有 `repository`，要自己加：

<!-- only:rust -->
**Rust**，`Cargo.toml` 的 `[package]` 里：

```toml
repository = "https://github.com/me/water"
```

- 提交 `Cargo.lock`。`fuyu-plugin` 照 `fuyu plugin new` 写的引用就行，市场编的时候换成它固定的那一份。
<!-- /only -->

<!-- only:node -->
**Node**，`package.json` 里：

```json
"repository": "https://github.com/me/water"
```

- 提交 `package-lock.json`，依赖只能来自 npm 官方源。别的锁文件、本地文件夹和 Git 依赖都不收。安装脚本不会跑。
- `typescript` 和 `esbuild` 要留在 `devDependencies` 里。
<!-- /only -->

- 想让人装之前看到样子，在 `assets/market/` 放最多 3 张 PNG、JPEG 或 WebP，每张不超过 1.5 MB。

### 1. 生成钥匙

```bash
fuyu plugin keygen
```

只做一次。钥匙在用户目录的 `.fuyu-plugin/signing.key`，写过 Fuyu 插件的接着用同一把。备份好：丢了或换了，用户更新时要逐个确认。别放进仓库。

### 2. 推送，然后签名

先在本机 `check`、`build` 都通过，提交并推到 GitHub，再签：

```bash
fuyu plugin sign water
```

签的是一个 Git 提交，默认是 `HEAD`，没提交的改动不算。它打印一段 JSON，就是投稿文件的内容。

### 3. 开 PR

1. 在浏览器里打开 [fuyu-plugins 的新建文件页](https://github.com/TixXin/fuyu-plugins/new/main)。没有写权限时，GitHub 会替你建一份 fork。
2. 文件名写 `plugins/v4/<作者>/<插件名>.json`，例如 `plugins/v4/me/water.json`，都用小写。
3. 把上一步打印的 JSON 整段贴进去。插件不在仓库根上时，在 `name` 下面加一行 `"path": "插件所在的文件夹"`。
4. 提交，开 PR。说一句它做什么；要读文件、运行程序、连网站的，写清为什么。

一个 PR 只改这一个文件。用命令行写文件也行，但 Windows PowerShell 的 `>` 存出来的编码市场读不了，改用 `| Out-File -Encoding ascii <文件>`。

### 4. 等检查和审核

第一次投稿，检查要等维护者点一下才开始跑。跑完在 PR 里贴一份报告，没过就照它改：推新的提交，重新签，把 PR 里的 JSON 换掉。编译的日志在 PR 底部那项检查的 Details 里。

通过后由维护者读源码、合入。合入后十几分钟进市场目录，各人的浮屿最晚 6 小时内看到。

## 审核看什么

浮屿不给插件设权限，装上的插件能做的事很多，所以**每个版本都由人审过才上架**。第一次投稿读全部源码，以后看和上一版的差别。

| 看什么 | 怎么处理 |
|---|---|
| 签名、仓库主人、id、版本对不上，或编不过 | 检查直接不过 |
| 源码里有可执行程序、原生库，或像密钥的字符串 | 检查直接不过 |
| 混淆或压缩过的源码，从网上下载代码来运行，自己更新自己 | 不收 |
| 新增或换了版本的依赖、新出现的网址、新用到的服务 | 报告列出来，维护者看是否说得通 |
| Node 里运行程序、碰用户主目录、运行时拼代码 | 同上，请在 PR 里先说明用途 |
| 编译时会跑的 `build.rs` | 同上 |
| 名字、简介和实际做的事不符，冒充别人 | 不收 |

**要多久**：没有固定时限，维护者逐个读。7 天没有回音，在 PR 里留言提醒。

## 发新版本

1. id 不变，提高版本号，提交并推送，再 `fuyu plugin sign`。
2. 在投稿文件的 `versions` 里**加**上新打印的那一项，开 PR。已有的几项不能改：上架过的版本号不能换内容。

从文件安装的用户要拿到新包，确认替换。

市场上的插件会自动更新：普通版本发布满 3 天才推给用户，而且只在同一种语言之间更新。从 Rust 换成 Node（或反过来）时用户要手动更新，提前说明旧数据怎么办。安全修复等不了 3 天的，在 PR 里说明，由维护者标成急修。

换钥匙、换仓库，按第一次投稿重新审，用户也要重新确认。

## 下架、撤下和申诉

| 情况 | 怎么办 |
|---|---|
| 你不想维护了，想下架 | 在 [fuyu-plugins 开 issue](https://github.com/TixXin/fuyu-plugins/issues/new/choose)。插件从市场消失，已经装了的照常用 |
| 发现自己某一版会丢数据、泄露信息 | 同样开 issue，写明版本，维护者撤下那一版。同时尽快发修好的版本 |
| 发现别人的插件有问题 | 开 issue 选「报告插件问题」。安全漏洞别公开写细节，用[私密报告](https://github.com/TixXin/fuyu-plugins/security/advisories/new) |
| 你的投稿被拒，或版本被撤下，你不同意 | 开 issue 写明理由，维护者复核。确认是误撤的会放回来 |

- 撤下可以只针对一版，也可以针对全部版本，理由会公开。严重的会同时停用用户已经装上的。
- 被撤下后修好原因，发新版本，写清怎么复现、旧数据要不要恢复。
- 别用改名重发的办法绕过去。
