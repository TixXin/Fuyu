# 命令行

所有命令都以 `fuyu plugin` 开头。装法见上手那一篇。运行 `fuyu plugin --help` 看完整用法。

| 命令 | 做什么 |
|---|---|
| `new <文件夹>` | 新建插件 |
| `check [文件夹]` | 只检查，不编译 |
| `build [文件夹]` | 编译，生成一个构建目录 |
| `pack <构建目录> --out <文件.fuyu>` | 把构建目录打成安装包 |
| `dev [文件夹]` | 盯着文件，保存就重编 |
| `docs [名字]` | 在终端查服务和接入点的用法 |
| `keygen` | 生成作者钥匙，只做一次 |
| `sign [文件夹]` | 给要投稿的提交签名 |

## new

<!-- only:rust -->
**Rust**

```bash
fuyu plugin new water --author me --template command
```

- `--template` 选起点：`page`（默认，计数页）、`basic`、`settings`、`service`、`command`、`agent`（接入一家 AI 代理）。
<!-- /only -->

<!-- only:node -->
**Node**

```bash
fuyu plugin new water --author me --runtime node
```

- 一定要写 `--runtime node`，不写就建成 Rust 插件。Node 只有一个模板，不能带 `--template`。
<!-- /only -->
- 文件夹名就是插件名：小写字母开头，只含小写字母、数字和连字符。
- `--sdk <目录>` 改用本地的开发包，只有要改开发包本身时才需要。

## check

```bash
fuyu plugin check water
```

查清单、图标、两份文案的键、服务名和接入点。加 `--json` 得到一个对象，`errors` 和 `warnings` 里每项有 `file`、`line`、`message`、`fix`。有错误时退出码是 1。

<!-- only:rust -->
**Rust**

它不编译 Rust 代码，能不能编过要跑 `build`。写了 `native_page` 时会真编一遍页面。`plugin.wasm` 超过 600 KB 提醒，超过 1 MB 报错。
<!-- /only -->

<!-- only:node -->
**Node**

它还会检查类型，并在内存里试打一次包。写了 `native_page` 时页面也编一遍。先在项目里跑过 `npm install`。
<!-- /only -->

也能检查打好的构建目录：`fuyu plugin check out/water`。

## build 和 pack

```bash
fuyu plugin build water --out out/water
```

```bash
fuyu plugin pack out/water --out out/water.fuyu
```

- `--out` 要放在插件文件夹外面。不写时，`build` 会打印包放在哪。
- `pack` 不编译、不签名、不上传，也不覆盖已有文件。报错怎么改见[打包和发布](publish.md#打包失败怎么办)。

## dev

```bash
fuyu plugin dev water --app <主程序的路径>
```

保存就重编，再把新包交给主程序换上。编译失败时终端里有原因，岛上仍是上一次编好的。按 Ctrl+C 停止。

- 路径也能放进环境变量 `FUYU_APP`。不给路径时只重编。
- 装好的 Fuyu Next 要先在「设置 → 更多 → 开发者」打开「开发者模式」，那一页有带好路径的命令。从源码编的调试版不用开。
- 安全模式下不收。

## docs

```bash
fuyu plugin docs timer/v1
```

不带名字列出全部服务和接入点，带名字看签名、参数和例子。例如 `fuyu plugin docs island.page/v2`、`fuyu plugin docs commands`。
