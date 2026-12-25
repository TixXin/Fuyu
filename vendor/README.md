# vendor

拷进仓库的第三方代码。这里的文件不受仓库的行数上限和「不写注释」的约束，`pnpm check:size`、ESLint 都不扫这里。改这里的代码要在本文件的「本地改动」里记一行。

## cordis

插件平台第 3 版的内核（方案 [v3-everything-plugin.md](../docs/architecture/plugins/v3-everything-plugin.md) 决定 3）。拷的是 npm 上发布的构建产物（`lib/` 下的 JS 和类型声明），不是源码，所以这里不需要构建。插件不直接用这些包，经 `packages/plugin-base` 包一层（方案「核心概念」）。

| 目录 | npm 包 | 版本 | npm 的 integrity |
|---|---|---|---|
| `cordis/core` | `cordis` | 4.0.0-rc.14 | `sha512-h1b8/ry9ItAYygTPMTew4GLsV1JYEbrUGG5KUL7YGQJfa3MqGCnbMY3kMFx4yx4Waj3PWRDhGLD4ei84w0KfGg==` |
| `cordis/loader` | `@cordisjs/loader` | 1.0.0-rc.11 | `sha512-KBbMfjQ/7e+x0uBHcrKQxAOWps6XbD/WQ9KOzcle/F940c6LpVDjp6x7Jgvur8yL3+WVtcK7N0lbo53krS3p1g==` |
| `cordis/hmr` | `@cordisjs/hmr` | 2.0.0-rc.1 | `sha512-//Jx/fnE3VRPnEbeAp96cNRoaI8tLTj2PVoM2NEzStTh5sH9B7NDdgVTPCyYFqAKw0w1X/pYFugUSKCx8MsuOA==` |
| `cordis/include` | `@cordisjs/include` | 2.0.0-rc.1 | `sha512-tJTA/dHhSqcRMcTkkQGhlVpTzdPHe7I7wn1unWzdEnZz6mhqyRsAlcbdcx8jEd8LpdFFzKu+/gzpsqwVyYPPXQ==` |
| `cordis/fs` | `@cordisjs/fs` | 2.0.0-rc.1 | `sha512-X2sS6A+kUrFbPZoJkmcBcNy5EoaAj5pgNwDkDR1Fa2214y2a0WFjB67MfneVhcQSlSFaT+EnfoAC594Q0MbkPg==` |
| `cordis/fs-node` | `@cordisjs/fs-node` | 1.0.0-rc.0 | `sha512-ttlBzL9tFsduLsIXb5FWfn7HbrFXEOlHjqKhu8RnV0/XWfkaDfxbN7jEPoP4cywRIDrOuNJtQ182mnDj+r3k0Q==` |

- 上游：[cordiverse/cordis](https://github.com/cordiverse/cordis)，6 个包都是从提交 `54cbf0f930507a4fef8b2ad4fe4d4d573fa08292`（2026-11-25，`chore: bump versions (#387)`）发布的（npm 上的 `gitHead`）。2026-12-03 从 rc.13 那一批升上来（E88.3.5），接口变化见下面「rc.14 的接口变化」。
- 许可证：MIT，`LICENSE` 是上游这个提交的原文（npm 包里没带，从仓库取的），每个包的目录里各放了一份。
- 它们依赖的 `cosmokit`、`yaml`、`schemastery`、`chokidar` 等照常从 npm 装，版本由 `pnpm-lock.yaml` 固定。

### 本地改动

| 文件 | 改了什么 | 为什么 |
|---|---|---|
| `cordis/loader/lib/index.js` | 求值配置表达式用的 `new Function` 从模块顶层改成第一次用到时才建（6 行） | 宿主带 `--disallow-code-generation-from-strings` 启动时，原来的写法让整个加载器 `import` 就失败。改了之后配置里不能写表达式（浮屿不用），其余照常。第 0 阶段两个系统都实测过（[报告](../docs/investigations/plugins/v3-feasibility.md)第 1 项） |
| `cordis/core/lib/index.js` | `emit` 逐个调用监听器时各自 `try/catch`：一个监听器抛错，记到它所属插件的日志里，同一事件后面的监听器照常执行，错误不抛给发事件的一方。`internal/` 开头的内核事件照旧抛出 | 通知类事件不该因为一个插件出错就让别的插件收不到（第 1 阶段的保证清单，`packages/plugin-base/test/guarantees-errors.test.mjs`）。`parallel`、`serial`、`bail`、`waterfall` 没改：它们的调用方要拿结果，出错该让调用方知道 |
| `cordis/core/lib/index.js` | `Fiber._refresh` 算 epoch 时，`inject` 里写了 `{ required: false }` 的服务没人提供就跳过，不让插件停在等待；有人提供时照旧算进 epoch，所以这个服务出现、消失时插件会重启一次（3 行） | 上游 rc.13、rc.14 和 main 都把 `inject` 里的每一项当成必需，`required` 没人读；浮屿的内核（`host/status.mjs` 的等待列表、`host/activation.mjs` 的按需唤醒）和插件文档一直按「可选」处理，番茄钟可选注入 `system-context/v1` 时 `device-events` 一关它就起不来（E88.3.10）。保证在 `packages/plugin-base/test/guarantees.test.mjs` |
| `cordis/core/package.json`、`cordis/core/bin.js` | 删掉 `bin` 和它指向的 `bin.js` | 那是 Cordis 自己的命令行入口，浮屿不用，留着会让 pnpm 装一个 `cordis` 命令 |
| `cordis/loader/lib/index.js` | 重新发出 `loader/entry-init`（`Entry` 构造完）和 `loader/partial-dispose`（`EntryGroup.remove`、`_reject` 删掉条目时，`Entry.update` 改了选项、调 `_patchContext` 之前），参数和 rc.13 一样（4 行） | rc.14 的 loader 把隔离逻辑改成直接调用，这两个事件不发了；浮屿的内核靠它们给条目包上门禁（`host/gate.mjs` 的 `_blocked`、按 `requires` 重查）、记状态（`host/status.mjs`）、清命令和网络记录（`host/commands.mjs`、`host/http.mjs`），按需加载也经门禁 |
| 6 个包的 `package.json` | 去掉 `devDependencies` | rc.14 这一批发布时带上了，其中 `@cordisjs/fs-conformance` 没发布到 npm，pnpm 装不上 |
| `cordis/loader/package.json`、`cordis/hmr/package.json` | 对等依赖去掉 `node-addon-require-builtin` | 那是读 Node 内部的原生插件，pnpm 会把可选对等依赖自动装上；浮屿的开发版宿主本来就带 `--expose-internals`，hmr 不需要它 |

### rc.14 的接口变化

浮屿这边跟着改了的（2026-12-03，E88.3.5）：

- `@cordisjs/fs` 的服务名从 `fs` 换成 `std:fs`，用 `ctx.std.fs` 取；`baseUrl` 要在 `ctx.use(Fs, { baseUrl })` 时给，loader 从这个服务读，不认 `ctx.baseUrl`（`host/kernel.mjs`、`host/reload.mjs`）。
- `@cordisjs/hmr` 的服务名从 `hmr` 换成 `std:hmr`（`ctx.std.hmr.reconcile`），它监视的目录就是 `ctx.std.fs.baseUrl`。
- loader 不再给插件的 fiber 挂 `fiber.entry`，条目在 `ctx[Symbol.for("cordis.entry")]`；内核用 `host/owner.mjs` 的 `fiberEntry(fiber)`（跳过 loader 自己的外层 fiber，和 rc.13 的 `fiber.entry` 一样）。
- `@cordisjs/fs-node` 读文件改成 `FileHandle` 读流，读完的流被配置文件的条目留着，关闭请求要等宿主停了、对象回收后的下一轮事件循环才从 `process.getActiveResourcesInfo()` 里消失（`guarantees-churn.test.mjs` 数句柄前先让一轮事件循环过去）。

### 升级

从 npm 下载新版本的包（`npm pack <包>@<版本>`），核对 integrity，整个目录替换掉，再把上面的本地改动重新打一遍，更新这张表。升级前后都跑 `pnpm test`：`packages/plugin-base/test/` 里的保证清单就是用来发现 Cordis 的行为变化的。

## wasmi_core

纯 Rust 新版跑插件用的 wasmi 的一个底层包（`src/fuyu/app/sandbox`），拷的是 crates.io 上发布的 2.0.6，只为改「插件的内存怎么涨」。`src/fuyu/app/Cargo.toml` 的 `[patch.crates-io]` 指到这里，其余 wasmi 的包照常从 crates.io 来。

- 上游：[wasmi-labs/wasmi](https://github.com/wasmi-labs/wasmi) 的 `crates/core`，提交 `73043945031ca07ab283bcad9d0d45c0c01cb4c7`，crates.io 的校验值 `330754f7444461731da70bfb6f675be079745f1489effa33050907dda71a0a4e`。
- 许可证：MIT 或 Apache-2.0，两份原文从上游这个提交取来（crates.io 的包里没带）。
- 没拷 `Cargo.lock`、`Cargo.toml.orig` 和两个 `.cargo` 开头的记录文件，用不上。

### wasmi_core 的本地改动

| 文件 | 改了什么 | 为什么 |
|---|---|---|
| `wasmi_core/src/memory/buffer.rs` | `ByteBuffer::grow_vec` 里要内存的那一行：原来是 `vec.try_reserve(additional)`，现在是装不下时才要，要 `additional + new_size / 8` | 原来每次不够就翻一倍，插件最多有一半内存占着不用；一点不多要，又会每涨 64 KB 就把整块搬一遍，1 MB 涨到 32 MB 要 1.5 秒。多要 1/8 是 0.05 秒，空占最多 1/8 左右（[数字](../docs/investigations/rust-rewrite/m0-06.md)）。插件能用多少内存由 `app-sandbox` 限，和这里无关 |

### 升级 wasmi 时

1. `src/fuyu/app/Cargo.toml` 里 `wasmi` 写死版本；改它时，从 crates.io 取同版本的 `wasmi_core`，整个目录替换掉，把上面那一行重新改一遍，更新提交号和校验值。
2. 上游的 `grow_vec` 如果不再翻倍，就删掉这个目录和 `[patch.crates-io]` 里那一行。
3. 版本对不上时 cargo 只警告「patch 没用上」，不报错。`app-sandbox` 的测试 `the_patched_memory_growth_is_the_one_in_use` 会拦住。
