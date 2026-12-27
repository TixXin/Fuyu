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
- Node 先在项目里装好开发依赖。当前脚手架包的默认导出和桌面宿主不匹配，即使检查通过也不能直接运行。见[入门页](README.md)的模拟预览和底层样例。`check` 会[检查类型、默认导出并试打包](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/cli/src/bundle.mjs#L35-L59)。`plugin.mjs` 最多 5 MiB，外部导入只留 Node 内置模块。见[打包限制](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/cli/src/bundle.mjs#L94-L120)。
- `check` 可加 `--json` 读 `errors` 和 `warnings`。[检查产物目录](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/cli/src/check/mod.rs#L132-L162)不会重查编进去的文案，也不会替你启动入口。Node 目录检查跳过 Wasm 计量。
- 换成自己的作者名和插件名。`@fuyu/` [留给官方插件](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/kernel/src/source.rs#L58-L70)。写清中英文标题和简介、分类、许可、源码地址。图标放 `assets/`。别把模板里的占位简介一起发出去。

## 做一个能安装的文件

1. 打开 `--out` 指向的目录。第一层有 `plugin.toml`、`assets/` 和入口。Rust 插件用 `plugin.wasm`，Node 插件用 `plugin.mjs`。两种入口不能混装。见[入口检查](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/kernel/src/package.rs#L111-L142)。
2. 附上使用说明、版本变化和许可。Node 构建会写入 [`THIRD_PARTY_NOTICES`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/cli/src/node.rs#L316-L332)。其他依赖的声明由作者核对补齐。
3. 选中目录里的全部内容，压成普通 ZIP。压缩包放在别处。[格式限制](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/market/src/package/entries.rs#L80-L89)如下。只用存储或 Deflate，不加密、不分卷、不用 ZIP64。把 `.zip` 改成 `.fuyu`。打开包先看到 `plugin.toml`，多套了一层目录就要重压。
4. 用新版主程序打开文件，确认 id、版本和来源，点「装上」。同一 id 会要求确认替换。另找一份没装过插件的环境检查首次启动，也用上个版本的数据试一次更新。Node 当前调试环境见[入门页](README.md)。

| 容易被拒的地方 | 限制 |
|---|---|
| [包体积](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/market/src/package/mod.rs#L20-L22) | 文件最多 20 MiB，解压合计最多 100 MiB，最多 5000 项 |
| [压缩方式](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/market/src/package/entries.rs#L171-L201) | 用普通文件和目录，别放符号链接。非 ASCII 文件名要标成 UTF-8 |
| [内容和路径](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/market/src/package/rules.rs#L7-L71) | 不带原生程序、动态库、`.node` 扩展或 `node_modules`。避开系统保留名、重复路径和只差大小写的名字 |

## 市场和审核会看什么

目前没有可照着提交的第 4 版上架命令。能从代码确认的是市场客户端的验收条件。

| 项目 | 准备什么 |
|---|---|
| 作者和源码 | 第三方仓库使用 GitHub HTTPS 地址。仓库所有者要与 `@作者` 对得上。记录完整 40 位提交号和包的 SHA-256。见[版本条目](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/market/src/market/index.rs#L144-L170) |
| 版本和签名 | 使用语义版本号，别重复。客户端[核对第三方作者签名](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/market/src/market/index.rs#L199-L214)。投稿时怎么登记和签名还没开放 |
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
