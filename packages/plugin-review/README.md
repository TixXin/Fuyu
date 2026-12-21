# @fuyu/plugin-review

插件平台第 3 版的逐版审核分析器（任务 E36.5.3）。比较一个插件的两个版本，给出绿 / 黄 / 红三档和每条理由，输出 JSON 和能直接贴进 PR 评论的 Markdown。市场 CI 在每个版本的 PR 上跑它，作者提交前也能在本地跑。分档规则见 [docs/plugins/review.md](../../docs/plugins/review.md)。

```bash
node packages/plugin-review/src/cli.mjs <旧版本源码目录 | -> <新版本源码目录> [--old-built <目录>] [--new-built <目录>] [--json <文件>] [--markdown <文件>] [--format json|markdown]
```

- `-` 表示没有旧版本（首次上架），一律至少黄档。
- 退出码：0 绿档或黄档，1 红档，2 参数或读取出错。
- `--old-dry-run <文件>`、`--new-dry-run <文件>` 读两个版本试运行的结果（见下面「试运行」），报告多一节「试运行」。
- 代码里用 `review({ oldDir, newDir, oldBuilt, newBuilt })` 拿报告，`renderMarkdown(report)` 出 Markdown。

## 查什么

| 检查 | 怎么看 | 档 |
|---|---|---|
| Node 内置模块 | `import` / `require` / `import()` 的字面量，`node:` 前缀和裸名都算；和旧版比新增的；和清单的 `fuyu.nodeApis` 对照 | 新增的黄 |
| 联网域名 | 字符串里的网址和域名，相邻的字符串拼接（`"a" + "b"`、`["a", "b"].join(".")`）合起来看；网址里的主机按运行时会连的那个报（账号密码后面的主机、国际化域名的 `xn--` 形式、方括号里的 IPv6、整数或百分号编码写法还原后的主机）；和清单的 `fuyu.network` 对照（支持 `*.example.com`） | 新的或没声明的黄 |
| 依赖 | `package.json` 的依赖字段、锁文件（`package-lock.json` v1–v3、`pnpm-lock.yaml` v5–v9）里新增、删除、换版本的包，同一版本内容哈希变了的，新带安装脚本的；有依赖却没有锁文件；安装钩子 | 任何变化都黄 |
| 敏感调用 | `child_process`、`vm`、`eval` / `new Function` / 字符串的 `setTimeout`、`process.binding`、非字面量的 `import()` / `require()`、主目录和系统环境变量里的路径、绝对路径、带 `..` 的路径、浮屿或别的插件的数据目录、运行时拼出来的网址 | 同一文件里比旧版多了就黄 |
| 混淆迹象 | `_0x…` 变量名、`fromCharCode` 拼字符串、密集的 `\x` / `\u` 转义 | 红 |
| | 超长行、大块 base64 / 十六进制、高熵长字符串 | 比旧版多了就黄 |
| 文件 | `.node`、可执行程序和编译过的代码：按扩展名（和 `@fuyu/plugin-manifest` 拒收的一样，含 `.wasm`、`.jar`、`.class`）和文件头（MZ、ELF、Mach-O、WebAssembly、Java class，含 `META-INF/MANIFEST.MF` 或 `.class` 条目的 zip 算 jar） | 红 |
| | 新的或改过的脚本、未知二进制文件，符号链接 | 黄 |
| 清单 | `fuyu.experimental` 不为空 | 红 |
| | `provides` / `replaces` / `network` 变化 | 黄 |
| 改动量 | 文本文件逐行比较（不含锁文件） | 超过 300 行黄 |

只用正则加轻量的词法扫描（去掉注释，识别字符串、模板字符串和正则字面量），不依赖解析器，所以会有漏报和误报：分档只是给维护者的提示，每个版本都要人看过差异后点批准。签名、名字、`engines.fuyu` 这类检查不在这里，归 `@fuyu/plugin-manifest` 和市场 CI。

## 试运行（E88.3.1）

上面的检查只看源码。试运行把插件真的跑一遍，看它运行时做了什么：

```bash
node packages/plugin-review/src/dry-run/cli.mjs <插件目录> [--seconds 3] [--json <文件>]
```

- 插件目录要有 `package.json` 和构建好的宿主文件（`fuyu.host`），一般是解开的 `.fuyu` 包。
- 在带 `--permission` 的 Node 子进程里起一个没有界面的宿主，按 `source: dev` 装上这个插件，`@fuyu/plugin-services` 里的服务都换成什么都不做、回 `null` 的空实现；跑完 `apply` 再等几秒，输出 `fuyu-plugin-dry-run/1`：状态、`apply` 耗时、访问记录（格式同宿主的 `access`，见 `docs/architecture/plugins/kernel-plan.md`）。
- 文件只能读插件目录和工具自己所在的仓库，只能写一个临时目录；联网、子进程、worker 都被拦下，拦下的照样记进访问记录。插件在 `apply` 里同步开子进程会因此失败，报告里会写「试运行时插件没有跑起来」。
- 要 Node 24.20 / 25.8 以上才记得到文件和程序（权限模型的诊断通道）；更旧时报告里有一条提示。
- 和主分析器不同，试运行要装依赖（`@fuyu/plugin-base`、`@fuyu/plugin-services`）；`src/` 下除 `dry-run/` 以外的代码仍只用 Node 内置模块，`test/boundary.test.mjs` 查。
- 比较规则：新版本试运行时第一次出现的地址、自己目录以外的文件、程序各算一条黄档，没在 `fuyu.network` 里声明的地址写明；插件没跑起来算黄档；调过的服务只进摘要。`apply` 耗时（用户 2026-12-03 定）：和浮屿一起启动的插件（没写 `fuyu.activation` 或写了 `startup`）超过 30 ms 黄、超过 100 ms 红（不上架）；按需启动的插件试运行时先唤醒再计时，超过 500 ms 黄，不判红。阈值在 `src/dry-run-diff.mjs` 的 `APPLY_LIMITS`。

`test/fixtures/` 是一组模拟的版本：干净的 1.0.0、只改文案的 1.0.1（绿）、靠更新下毒的 1.1.0（加子进程、拼接字符串藏起来的没声明域名）、靠依赖升级下毒的 1.2.0（锁文件里一个依赖换了版本）。
