# 检查、打包和发布

**本地能从文件安装。第 4 版面向作者的市场投稿、审核和申诉流程还没开放。** 这里写的是当前工具和市场客户端会检查什么。第 3 版的投稿命令、审核时限和签名流程别直接套用。

## 先查源码，再查打好的目录

从[入门页](README.md)的开发目录开始。只做其中一个插件就只执行对应的三行。

```sh
fuyu plugin check rust-count
fuyu plugin build rust-count --out out/rust-count
fuyu plugin check out/rust-count
```

```sh
fuyu plugin check node-count
fuyu plugin build node-count --out out/node-count
fuyu plugin check out/node-count
```

- Rust 源码检查读清单、文案和已有产物。要确认能编译，还要执行 `build`。`plugin.wasm` 超过 600 KiB 警告，超过 1 MiB 报错。见[体积检查](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/cli/src/check/mod.rs#L43-L68)。
- Node 先在项目里装好开发依赖。`check` 会[检查类型、默认导出并试打包](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/cli/src/bundle.mjs#L35-L59)。`plugin.mjs` 最多 5 MiB，外部导入只留 Node 内置模块。见[打包限制](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/cli/src/bundle.mjs#L94-L120)。
- `check` 可加 `--json` 读 `errors` 和 `warnings`。[检查产物目录](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/cli/src/check/mod.rs#L132-L162)不会重查编进去的文案，也不会替你启动入口。Node 目录检查跳过 Wasm 计量。
- 换成自己的作者名和插件名。`@fuyu/` [留给官方插件](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/kernel/src/source.rs#L58-L70)。写清中英文标题和简介、分类、许可、源码地址。图标放 `assets/`。别把模板里的占位简介一起发出去。

## 打出本地未审核包

把上一步 `build --out` 生成的目录交给 `pack`。按插件类型选一行。路径里有空格时加引号。

```sh
fuyu plugin pack out/rust-count --out out/rust-count.fuyu
fuyu plugin pack out/node-count --out "out/计数 Node.fuyu"
```

`pack` 离线检查目录，生成一个可以从文件安装的 `.fuyu`。它不编译、不运行插件，也不签名或上传。成功后会显示插件 id、版本、类型、文件路径和字节数。**这是本地未审核包，尚未上架。**

构建目录第一层放这些内容。

- `plugin.toml` 和一个入口。Rust 插件用 `plugin.wasm`，`runtime` 可省略或写 `"rust"`。Node 插件写 `runtime = "node"`，用 `plugin.mjs`。见[入口检查](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/kernel/src/package.rs#L111-L142)。
- `assets/` 存图标和资源。清单里的图标路径要和文件名一致，包含大小写。
- 可附上 `README.md`、`CHANGELOG.md`、`LICENSE` 和 `THIRD_PARTY_NOTICES`。Node 构建会写入[第三方声明](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/cli/src/node.rs#L316-L332)。其他依赖的声明由作者核对补齐。

用新版主程序打开 `.fuyu`，确认插件类型、id、版本和[未审核提示](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/fuyu/src/offer/preview.rs#L106-L119)，再点「装上」。同一 id 会要求确认替换。另找一份没装过插件的环境检查首次启动，也用上个版本的数据试一次更新。Node 的调试环境见 [Node 开发指南](../../../src/fuyu/sdk/node/GUIDE.md#4-测试和打包--test-and-bundle)。

### 打包失败怎么办

| 提示 | 怎么改 |
|---|---|
| 缺清单、入口不对或有两个入口 | 传入构建好的目录。按 `runtime` 只留对应的根入口。Rust 最多 1 MiB，Node 最多 5 MiB。早期 `dist/` 要用新版 Node 工具重新构建出 `plugin.mjs` |
| 官方前缀或纯资源包 | 第三方使用自己的 `@作者/名字`。`pack` 目前只收带代码的第三方插件。纯资源包沿用原安装方式 |
| 目录有多余项 | 把报错项移出构建目录。别放签名、源码目录、`node_modules`、安装脚本、原生程序、动态库或链接。源码目录要先用 `build` 构建 |
| [文件名不合法或重名](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/market/src/package/rules.rs#L36-L108) | 包内相对路径最多 200 个 UTF-8 字节。避开 Windows 保留名、末尾的点和空格。只差大小写或 Unicode 组合方式的文件和目录要改名 |
| [超过大小或数量限制](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/market/src/package/mod.rs#L20-L22) | 删减或压缩资源。目录和文件合计最多 5000 项，展开合计最多 100 MiB，成包最多 20 MiB |
| 输出位置不对、文件已存在或被占用 | 先建好输出目录。`--out` 只写一次，指向构建目录外的新 `.fuyu` 文件。关闭占用文件的程序，或换个文件名。已有文件不会被覆盖 |

## 作者钥匙和签名

投稿还没开放。钥匙和签名现在就能做。

```sh
fuyu plugin keygen
fuyu plugin sign rust-count
```

- `keygen` 只做一次。钥匙默认在用户目录的 `.fuyu-plugin/signing.key`，和第 3 版是同一个文件，做过的接着用。Windows 上用系统账户加密，Mac 上只有自己能读。丢了或换了钥匙，用户更新时要逐个确认。
- `sign` 签的是一个提交（默认 `HEAD`，`--commit` 改），读的是提交里的清单，没提交的改动不算。仓库要在 GitHub，插件 id 要写成 `@仓库主人/名字`。输出是投稿文件要填的内容。先把这个提交推上去。

## 市场和审核会看什么

目前没有可照着提交的第 4 版上架命令。能从代码确认的是市场客户端的验收条件。

| 项目 | 准备什么 |
|---|---|
| 作者和源码 | 第三方仓库使用 GitHub HTTPS 地址。仓库所有者要与 `@作者` 对得上。记录完整 40 位提交号和包的 SHA-256。见[版本条目](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/market/src/market/index.rs#L144-L170) |
| 版本和签名 | 使用语义版本号，别重复。客户端[核对第三方作者签名](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/market/src/market/index.rs#L199-L214)。钥匙和签名能先用[下面两条命令](#作者钥匙和签名)做好，投稿还没开放 |
| 插件类型 | 清单和市场每个版本的 `runtime` 都填 `"rust"` 或 `"node"`。省略按 Rust 读。下载后[核对 id、版本、类型](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/market/src/market/putting.rs#L162-L183) |
| 兼容性 | 留下支持的系统、最低浮屿版本、依赖的服务、中英文更新说明，注明是否改动数据。见[目录字段](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/market/src/market/index.rs#L41-L79) |

人工审核细则还没开放。建议先写清用户点什么才会读文件、连接哪些服务、会上传和保留哪些数据、停用后如何清理。把依赖版本和复现步骤一起留好，方便他人检查。

## 怎么更新

沿用 id，提高 `version`，更新说明，重新检查和打包。文件安装的用户需要拿到新包并确认替换。[自动更新只处理官方或市场来源](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/market/src/market/putting.rs#L51-L72)。

市场客户端先筛系统、主程序版本、服务、预发布偏好和撤销状态。普通自动更新要等发布满 3 天，并且只选同一种 `runtime`。官方预发布版，以及标为紧急且不改数据的版本，可以跳过等待。手动更新允许换类型。具体见[选版本](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/market/src/market/choose.rs#L25-L74)。从 Rust 换成 Node 或反过来时，提前说明运行条件和旧数据如何迁移。

## 被撤下怎么办

先确认是目录不再列出，还是收到了撤销记录。记下插件 id、版本和原因，暂停分发受影响的包。

- [撤销记录](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/market/src/market/revoked.rs#L147-L157)能针对一版或全部版本。`warn` 会让市场跳过该版本。`disable` 还会[停用命中的已装插件](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/market/src/market/keeping.rs#L172-L195)。开发目录不走这段处理。
- 修复原因，准备新版本、对应提交和复现步骤，说明旧数据是否需要恢复。全版本撤销时，单纯加版本号解决不了。
- 复审、申诉和恢复上架的入口还没开放。不要用改名重发的办法绕过撤销。
