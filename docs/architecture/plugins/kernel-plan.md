# 插件内核这条线（E88.3）：分步计划

> 2026-12-03 起草。父任务 E88.3（#1387），方向和分工见 [路线图](roadmap.md)「E88.3 内核」。按五项拆成 E88.3.1–E88.3.5，前一项的公共定义提交之后再做下一项；每一步做完勾在各子任务的「验收」里，这份只在定下做法或做法变了时改。

## 核实过的现状

| 事 | 现在怎样 | 在哪 |
|---|---|---|
| 服务调用 | 第三方插件之间、窗口到宿主的服务调用都经 `Services.invoke`，那里知道调用方是哪个插件 | `packages/plugin-base/src/host/services.mjs` |
| 网络 | 只有 `ctx.http.fetch` 经内核：没声明的域名被拒，域名记在 `undeclaredOf`，插件页显示。插件直接用全局 `fetch`、`node:http`、`node:net` 时内核看不见 | `host/http.mjs`、`host/main.mjs`（全局 `fetch` 换成了代理版，但不分插件） |
| 文件、子进程 | 内核完全看不见，只有审核 CI 的静态扫描（`plugin-review` 的「敏感调用」） | `packages/plugin-review/src/scan.mjs` |
| `apply` 耗时 | 每个插件已经计时（`Usage.applyMs`），插件页能看；没有阈值 | `host/usage.mjs` |
| 按需加载 | 没有：插件一挂上就 `apply`，靠「`apply` 只做注册」的约定 | 方案「启动和性能」 |
| 插件之间的依赖 | 清单有 `requires`（插件名到版本范围），市场安装时一起装；宿主不看它，也不管加载顺序 | `plugin-manifest`、`src/features/updater/host/marketStore.mjs` |
| 第三方提供服务 | `ctx.services.provide` 对第三方开放（除了内置的必需服务），但消费方拿不到对方的服务定义，没有命名规则，也没有版本检查 | `host/services.mjs` |
| 独立窗口插槽 | `plugin-window.view/v1` 标着 `experimental`，要声明 `windows/v1`；两个系统的真岛验收还没做 | `src/protocol.mjs`、[platforms.md](../platforms.md) |
| 托盘菜单、右键菜单 | 托盘菜单是 `tray-menu` 窗口里写死的卡片列表，没有插槽 | `src/windows/tray-menu/builtinEntries.ts` |
| Cordis | `vendor/cordis` 是 `4.0.0-rc.13`，npm 上 `latest` 已是 `rc.14` | `vendor/README.md` |

**Node 的权限模型能「只记不拦」**（本机 Node 26.12 实测）：用 `--permission-audit` 启动，越界的文件读写、子进程、worker、联网照常执行，同时同步发到 `diagnostics_channel` 的 `node:permission-model:fs|child|worker|net|…`（内容是 `{ permission, resource }`，例如 `FileSystemRead` 和完整路径、`ChildProcess` 和命令名、`Net` 和域名再加 IP）。发布是同步的，`AsyncLocalStorage` 在订阅回调里能拿到当时是哪个插件。`--permission` 是真拦（抛 `ERR_ACCESS_DENIED`），同样会发到这些通道。两个同时写时，Node 文档说以 `--permission` 为准，Node 26 实测却是只记不拦，所以只记时只写 `--permission-audit`。

## E88.3.1 访问记录

目标：内核按插件记下它调过的服务、连过的域名、碰过的数据目录以外的路径、运行过的程序；插件详情里给用户看；审核 CI 列出新版本相对上一版的变化。只记不拦，插件不用改写法。

1. **认出是哪个插件**：宿主加一个 `AsyncLocalStorage`。`Usage.time` 包着的地方（`apply`、经内核登记的监听器、受管定时器、Rust 事件）进入那个插件的上下文；`Services.invoke` 调提供方的方法时切到提供方，这样「A 调 B 的服务，B 去联网」记在 B 名下。插件自己开的定时器和 Promise 继承上下文，不用另外包。不在任何插件里的（宿主自己的代码）不记。
2. **记什么、从哪来**：
   - 服务：`Services.invoke` 记 `服务名` 和方法。
   - 网络：有权限模型时用 `node:permission-model:net`；没有时用 `undici:request:create`（全局 `fetch`）、`http.client.request.start`、`net.client.socket`。只记域名（直连 IP 的记 IP），清单 `network` 没声明的标出来。
   - 文件和程序：Rust 启动宿主时只加 `--permission-audit`，不给 `--allow-*`，所以每次文件读写、子进程、worker 都发到 `node:permission-model:fs|child|worker|…`；宿主按插件过滤掉它自己的目录（包的目录或模块所在目录）、它自己的数据目录、宿主和内置插件所在的程序目录，以及指向这些目录上级的软链接（macOS 的 `/var` 这类，解析模块时会读到），剩下的记下。路径记到文件，`~` 开头写用户目录；同一目录下超过 20 个文件时并成目录。别的插件的数据目录、`plugins.yml` 照样记。
   - `--permission-audit` 是 Node 24.20（24 那一支）和 25.8 加的，22 没有。更旧时不加这个参数，文件和程序不记，插件页如实写「需要 Node 24.20 或 25.8 以上」；网络改用 `undici:request:create`、`http.client.request.start`、`net.client.socket`（看 `lookup` 和 `connect`）。宿主走代理时，代理连接不记在插件名下，记目标域名。
3. **存**：每个插件按版本存一份去重的汇总（类别、名字、读还是写、首次和最近一次的时间、次数），每类最多 200 条，超出的只计数。留当前版本和上一个版本，用来标「这个版本新出现的」。宿主有变化时最多每 30 秒写一次盘，退出时写一次；文件放在插件目录的数据区，名字写进 [contracts.md](../contracts.md)。
4. **看**：插件详情加一栏「访问记录」，分服务、网络、文件、程序四组，没声明的域名、新版本新出现的条目各有标记；内置插件也记、也显示。文案照方案「每项保护管什么、不管什么」：写清这是「运行时看到的」，不是「它只会做这些」。
5. **审核 CI**：`plugin-review` 加「试运行」：在没有界面的宿主里先后装旧版、新版，各跑 `apply` 和之后几秒，服务用按定义自动生成的空实现，联网、子进程用 `--permission` 拦下（拦下的也会被记），把两次的访问记录相减，新出现的域名、路径、程序算黄档。第 2 项的 `apply` 耗时判定也用这个试运行。`fuyu-plugins` 的 CI 要不要接上它，是对外动作，做完 `plugin-review` 再问。
6. **测试**：两个插件互调服务时归属对；全局 `fetch`、`node:http`、`node:net` 三种联网都记到；有权限模型和没有时各一组；写盘、读回、只留两个版本；杀掉宿主后重启，记录还在（最多丢最后 30 秒）；Rust 的启动参数测试。

公共定义：插件状态里加 `access`（宿主到窗口的协议），内核内部用，不改清单、服务和插槽，所以不用先告诉作者侧；`plugin-review` 的报告格式加一节，`docs/plugins/review.md` 归作者侧，改之前和 `plugin-authors` 说一声。

## E88.3.2 按需加载

1. **先量**：生成 20 个和 100 个合成插件（各提供一个服务、一个岛上页面、一个设置分节，`apply` 只做注册，另一组在 `apply` 里做 50 ms 的同步活），两个系统量宿主冷启动（启动到 `ready`）和闲置内存（私有工作集），口径和 [measurements.md](v3-progress/measurements.md) 一致；Windows 那台经会话 `plugin-closeout` 约时间。数字写进 measurements.md，再定阈值。
2. **清单声明激活条件**（公共定义，ced858bfa 单独先提交）：`fuyu.activation` 是一组条件，没写或含 `startup` 就是和浮屿一起启动，老插件不受影响。校验规则见 [v3-package.md](v3-package.md) 那张表：
   - `startup`：启动时（现在的行为）
   - `service:<服务名>`：有人调它提供的服务（宿主里的插件、窗口都算），或别的插件 `inject` 它；服务名必须在它的 `provides` / `replaces` 里
   - `command:<命令 id>`：执行它在清单里声明的命令（快捷键、命令面板、`commands/v1`）
   - `window:<窗口名>`：这个窗口连上宿主时（岛屿窗口在启动后就连上，所以 `window:island` 等于「岛屿能用之后再起」）
   - `schedule:<n>m` / `<n>h`：宿主启动后过这么久（最多 24 小时），给不急着在启动时干活的插件
3. **宿主**（`host/activation.mjs`）：没激活的插件条目照样在 Cordis 树里，经 `Gate` 的 `entry._blocked` 拦住，不 `import` 它的宿主代码，状态是 `dormant`（`blocked: { by: "activation", conditions }`）。条件满足时宿主启用条目、等它跑起来（最多 30 秒，导入失败或 `apply` 出错立即返回）再转发那次调用：服务调用在 `Services.invoke` 里没有提供者时等，命令在 `Commands.run` 里等，窗口调插件方法（`plugin.call`）在 `Clients.call` 里等，插件自己的界面调宿主部分也算一个条件（`activatedBy: "client"`）。激活后状态多了 `activatedBy`、`activatedAt`，这次宿主运行期间不再回到休眠；宿主重启（含崩溃、被杀）后重新休眠，再按条件唤醒。**插件的客户端部分只在宿主部分跑起来之后才交给窗口**（现有的 `declaredFiles` 只列 `active` 的），所以有界面的插件要写 `window:<窗口>`，否则界面要等别的条件唤醒后才出现。插件页的行标签是「还没用到，没有加载」。
   - **实测（Mac，2026-12-03）**：见 [measurements.md](v3-progress/measurements.md)「插件数量」。轻插件每个约 4 ms CPU、60 KB；100 个休眠的插件只多约 0.2 秒 CPU、3 MB；`apply` 里的重活原样加到就绪时间上。Windows 还没量。
4. **审核 CI**：试运行里 `apply` 超过阈值判红。2026-12-03 用户定：和浮屿一起启动的插件超过 30 ms 黄、超过 100 ms 红（不上架）；按需启动的插件试运行时先唤醒再计时，超过 500 ms 黄、不判红。阈值在 `packages/plugin-review/src/dry-run-diff.mjs` 的 `APPLY_LIMITS`。
5. **测试**：每种条件激活一次；激活前的服务调用等到激活后得到结果；激活失败时调用方拿到明确的错误；杀掉宿主后，已激活的按条件重新激活、没激活的保持休眠；保证清单（`packages/plugin-base/test/guarantees*.test.mjs`）不变。

## E88.3.3 分级宿主

官方和经市场审核的插件留在主宿主；手动安装（`source: "manual"`）的放进第二个宿主进程，用 `--permission` 真拦：

- 文件只能读写自己的插件目录和数据目录（另加 Node 和宿主自己的目录）；不能开子进程、worker、原生模块；联网放开（Node 的 `--allow-net` 只能全开或全关，分不到域名）。被拦下的操作照第 1 项记下，插件页写「这个插件想读 X，被拦下了」。
- 只在有启用的手动安装插件时才启动这个进程；闲置时私有内存不超过 40 MB（和主宿主第 1 阶段的验收线一样），两个系统实测。
- 它和主宿主之间走现有的窗口协议：第二个宿主像一个窗口一样连到主宿主，每个插件用自己的令牌调服务，所以手动安装的插件能用服务、能有岛上页面和设置分节；第一版不能提供服务、不能替换内置功能。
- 崩溃、卡死、杀掉后由 Rust 重启，有恢复测试；安全模式和二分排查照样管它。

2026-12-03 用户定了做法 A：插件页可以对单个手动安装的插件「信任它」（二次确认），放回主宿主。

## E88.3.4 能力补缺

每一小项一个提交，插槽和服务的定义先单独提交，再告诉会话 `plugin-authors`：

1. **`plugin-window.view/v1` 转正**：去掉 `experimental` 和对 `windows/v1` 的要求，声明了的照旧接受；市场允许用它。转正前要有两个系统的真岛验收，和会话 `plugin-closeout` 对一下它的验收清单里有没有这一项。
2. **托盘菜单插槽**：`tray-menu.card/v1`，在 `tray-menu` 窗口的卡片列表里加插件的卡片，排序和开关跟内置卡片走同一套偏好。
3. **右键菜单插槽**：先查岛上和各页面现有的右键菜单有哪些、哪一个值得开放，再定插槽名；可能只开放岛屿本身的右键菜单。
4. **第三方插件互相提供服务**：服务名加作用域前缀（例如 `@作者/插件` 提供 `作者.名字/v1`），不能用内置服务的名字；消费方在 `requires` 里声明提供方和版本范围，宿主按 `requires` 判断缺依赖（插件页显示「缺 @a/b ^1.2」），提供方版本不在范围里时不启动消费方；服务定义是纯数据，消费方自己用 `defineService` 写一份同名的，宿主比对方法和事件，对不上时报错；提供方停用时消费方转成「等待」。
5. **[v3-services.md](v3-services.md)「还没做的」两项**：窗口来的流式 `progress`、Rust 调服务。先查它们后来有没有被别的任务做掉，做了的更新文档，没做的托盘菜单要用就做。

## E88.3.5 Cordis 升级

1. 对比 npm 上 `cordis@4.0.0-rc.14` 和配套的 `@cordisjs/*` 与现在 `vendor/cordis` 的差异，看变更记录。
2. 按 [vendor/README.md](../../../vendor/README.md)「升级」替换、核对 integrity、重新打本地改动，更新那张表。
3. `packages/plugin-base` 的测试全跑，保证清单就是用来发现 Cordis 行为变化的。
4. `tauri-cordis` 要不要跟着发版先问用户。

## 要用户定的事

| # | 事 | 做法 | 推荐 |
|---|---|---|---|
| 1 | 分级宿主怎么分 | A：手动安装的进受限宿主，插件页可以对单个插件「信任它」（二次确认）放回主宿主；B：同 A 但不能放回，要完整能力就走市场；C：不做分级宿主，只靠访问记录和安装确认 | **2026-12-03 用户定 A** |
| 2 | `fuyu-plugins` 的 CI 接上试运行 | 做完 `plugin-review` 的试运行再开 PR | **2026-12-03 用户同意开 PR**：TixXin/fuyu-plugins#59，新出现的地址、文件、程序标黄交人工看，不挡上架；合入前再问用户；浮屿的提交合入 `main` 后改 `market/v3/tools.json` 的提交号才生效 |
| 3 | `apply` 超时判红的阈值 | 量完 20 个和 100 个插件后给出数字 | **2026-12-03 用户定**：和浮屿一起启动的插件超过 30 ms 黄、超过 100 ms 红；按需启动的超过 500 ms 黄、不判红（试运行先唤醒再计时） |
| 4 | `tauri-cordis` 跟着 Cordis 升级发版 | 升级做完后 | 到时候问 |

## 和别的线的接口

- 清单的 `activation`（E88.3.2）、插槽 `tray-menu.card/v1` 和右键菜单（E88.3.4）、第三方服务命名（E88.3.4）是公共定义：定义的提交单独先提交，提交号发给会话 `plugin-authors`，它跟着补 `plugin-cli check` 和作者文档。
- `docs/plugins/services-and-slots.md`、`docs/plugins/review.md` 改之前先和 `plugin-authors` 说。
- 会话 `plugin-closeout` 转来的内核问题记在 E88.3 的任务文件里；要用 Windows 那台测量时先和它约。
