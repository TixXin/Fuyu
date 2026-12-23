# 插件内核这条线（E88.3）：分步计划

> 状态：**已完成**（E88.3 已归档），留着当各项做法的说明。2026-12-03 起草。父任务 E88.3（#1387），方向和分工见 [路线图](roadmap.md)「E88.3 内核」。原来五项拆成 E88.3.1–E88.3.5，用户后来加的三项是 E88.3.6–E88.3.8（先后见「新加的三项插件接口」）；前一项的公共定义提交之后再做下一项；每一步做完勾在各子任务的「验收」里，这份只在定下做法或做法变了时改。

## 核实过的现状

| 事 | 现在怎样 | 在哪 |
|---|---|---|
| 服务调用 | 第三方插件之间、窗口到宿主的服务调用都经 `Services.invoke`，那里知道调用方是哪个插件 | `packages/plugin-base/src/host/services.mjs` |
| 网络 | 只有 `ctx.http.fetch` 经内核：没声明的域名被拒，域名记在 `undeclaredOf`，插件页显示。插件直接用全局 `fetch`、`node:http`、`node:net` 时内核看不见 | `host/http.mjs`、`host/main.mjs`（全局 `fetch` 换成了代理版，但不分插件） |
| 文件、子进程 | 内核完全看不见，只有审核 CI 的静态扫描（`plugin-review` 的「敏感调用」） | `packages/plugin-review/src/scan.mjs` |
| `apply` 耗时 | 每个插件已经计时（`Usage.applyMs`），插件页能看；没有阈值 | `host/usage.mjs` |
| 按需加载 | 没有：插件一挂上就 `apply`，靠「`apply` 只做注册」的约定 | 方案「启动和性能」 |
| 插件之间的依赖 | 清单有 `requires`（插件名到版本范围），市场安装时一起装；宿主不看它，也不管加载顺序 | `plugin-manifest`、`src/desktop/ui/features/updater/host/marketStore.mjs` |
| 第三方提供服务 | `ctx.services.provide` 对第三方开放（除了内置的必需服务），但消费方拿不到对方的服务定义，没有命名规则，也没有版本检查 | `host/services.mjs` |
| 独立窗口插槽 | `plugin-window.view/v1` 标着 `experimental`，要声明 `windows/v1`；两个系统的真岛验收还没做（2026-12-04 已转正，见「E88.3.4」第 1 项） | `src/protocol.mjs`、[platforms.md](../platforms.md) |
| 托盘菜单、右键菜单 | 托盘菜单是 `tray-menu` 窗口里写死的卡片列表，没有插槽 | `src/desktop/ui/windows/tray-menu/builtinEntries.ts` |
| Cordis | `vendor/cordis` 2026-12-03 从 `4.0.0-rc.13` 升到 `rc.14`（E88.3.5），`tauri-cordis` 还没跟着发版 | `vendor/README.md` |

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

### 市场插件试跑（2026-12-03，fuyu-plugins#59 合不合的依据）

用户要求 #59 先试跑：拿 `index.v3.json` 里 21 个插件的最新版（16 个 `@fuyu/*`、`@shenglin1001` 的 battery / mcp-keeper / squeue / timesync、`@pdone/fuyu-freecontrol`），下载发布的 `.fuyu`、核对 SHA-256、解开，在 Mac（Node 26.12.0）上各跑一次试运行（3 秒），按阈值归档。

- **没有会变红的**：全部是和浮屿一起启动的插件，`apply` 0.35–6 ms；只有 `@fuyu/github-issues` 在 26–34 ms 之间来回（五次 25.7–27.6，两次 31.8、33.9），贴着 30 ms 的黄线，离 100 ms 的红线很远。CI 机器更慢时它更新时会是黄档。
- **没有连没声明地址的**：联网的 github-issues、stock、weather 连的都在 `fuyu.network` 里。
- **会出现在访问记录里的**（只在新版本比上一版新出现时才标黄，同样的访问不会每次都黄）：launcher 读应用文件夹（`/Applications` 等）、freecontrol 读自家应用的配置、mcp-keeper 读 `~/.claude.json`；system-monitor 跑 `vm_stat` / `ioreg` / `netstat`，squeue 跑 `reg.exe`、timesync 跑 PowerShell（在 Mac 上是被拦下的尝试）。这些都是它们的本职，审核时一眼能认。
- **试运行自己的缺口，已修**：钉的工具（`6198133c`）下 ecdict、image-host 一直「等待」（它们 `inject` 内置插件提供的扩展点 `translator.engines`、`screenshot.actions`，试运行没替身），pomodoro 因为替身服务回 `null` 在 `apply` 里出错。这三个每次更新都会白白多一条「试运行时插件没有跑起来」的黄档。修法：替身服务回一个怎么用都不出错的空值，`inject` 等不到的名字也给替身（连同内置插件那种驼峰的访问器）；修完 21 个全部跑起来。这个修复要等它合进 `main` 再把 #59 的工具钉到新提交。

## E88.3.2 按需加载

1. **先量**：生成 20 个和 100 个合成插件（各提供一个服务、一个岛上页面、一个设置分节，`apply` 只做注册，另一组在 `apply` 里做 50 ms 的同步活），两个系统量宿主冷启动（启动到 `ready`）和闲置内存（私有工作集），口径和 [measurements.md](v3-progress/measurements.md) 一致；Windows 那台经会话 `plugin-closeout` 约时间。数字写进 measurements.md，再定阈值。
2. **清单声明激活条件**（公共定义，ced858bfa 单独先提交）：`fuyu.activation` 是一组条件，没写或含 `startup` 就是和浮屿一起启动，老插件不受影响。校验规则见 [v3-package.md](v3-package.md) 那张表：
   - `startup`：启动时（现在的行为）
   - `service:<服务名>`：有人调它提供的服务（宿主里的插件、窗口都算），或别的插件 `inject` 它；服务名必须在它的 `provides` / `replaces` 里
   - `command:<命令 id>`：执行它在清单里声明的命令（快捷键、命令面板、`commands/v1`）
   - `window:<窗口名>`：这个窗口连上宿主时（岛屿窗口在启动后就连上，所以 `window:island` 等于「岛屿能用之后再起」）
   - `schedule:<n>m` / `<n>h`：宿主启动后过这么久（最多 24 小时），给不急着在启动时干活的插件
3. **宿主**（`host/activation.mjs`）：没激活的插件条目照样在 Cordis 树里，经 `Gate` 的 `entry._blocked` 拦住，不 `import` 它的宿主代码，状态是 `dormant`（`blocked: { by: "activation", conditions }`）。条件满足时宿主启用条目、等它跑起来（最多 30 秒，导入失败或 `apply` 出错立即返回）再转发那次调用：服务调用在 `Services.invoke` 里没有提供者时等，命令在 `Commands.run` 里等，窗口调插件方法（`plugin.call`）在 `Clients.call` 里等，插件自己的界面调宿主部分也算一个条件（`activatedBy: "client"`）。激活后状态多了 `activatedBy`、`activatedAt`，这次宿主运行期间不再回到休眠；宿主重启（含崩溃、被杀）后重新休眠，再按条件唤醒。插件的客户端部分原先只在宿主部分跑起来之后才交给窗口；2026-12-11 起休眠的插件也交（`Clients.declaredFiles` 列「运行中或休眠」的，[lazy-activation.md](lazy-activation.md) 第 2 项），界面调宿主时经 `client` 条件唤醒，`window:<窗口>` 不再是有界面插件的必写项。插件页的行标签是「还没用到，没有加载」。
   - **实测（Mac，2026-12-03）**：见 [measurements.md](v3-progress/measurements.md)「插件数量」。轻插件每个约 4 ms CPU、60 KB；100 个休眠的插件只多约 0.2 秒 CPU、3 MB；`apply` 里的重活原样加到就绪时间上。Windows（空闲机器）：0 / 20 / 100 个插件就绪 186 / 245 / 354 ms、私有工作集 27.7 / 34.6 / 37.2 MB，100 个休眠 241 ms、31.7 MB，20 个各忙 50 ms 就绪 1244 ms；`--permission-audit` 在 100 个插件时多约 100 ms。
4. **审核 CI**：试运行里 `apply` 超过阈值判红。2026-12-03 用户定：和浮屿一起启动的插件超过 30 ms 黄、超过 100 ms 红（不上架）；按需启动的插件试运行时先唤醒再计时，超过 500 ms 黄、不判红。阈值在 `packages/plugin-review/src/dry-run-diff.mjs` 的 `APPLY_LIMITS`。
5. **测试**：每种条件激活一次；激活前的服务调用等到激活后得到结果；激活失败时调用方拿到明确的错误；杀掉宿主后，已激活的按条件重新激活、没激活的保持休眠；保证清单（`packages/plugin-base/test/guarantees*.test.mjs`）不变。

## E88.3.3 分级宿主

2026-12-03 用户定了做法 A：手动安装（`source: "manual"`）的插件放进第二个宿主进程，用 Node 的 `--permission` 真拦；插件页可以对单个插件「信任它」（二次确认）放回主宿主。官方、市场装的、开发文件夹的插件留在主宿主。

**谁去哪**：`plugins.yml` 里 `source: manual` 且没有 `trusted: true` 的条目归受限宿主，其余归主宿主。两个宿主读同一份 `plugins.yml`，各用 `--tier main|restricted` 过滤（`withSources` 那一层）。主宿主里受限插件的条目照样在，经 `Gate` 拦住不加载，状态由受限宿主报上来再合进主宿主的 `status`（`tier: "restricted"`），窗口只连主宿主，不用改。

**受限宿主能做什么**（第一版）：

| 能力 | 受限宿主里 |
|---|---|
| 文件 | 只能读自己的包目录和数据目录、宿主自己的代码；只能写自己的数据目录 |
| 子进程、worker、原生模块、WASI | 拦下，记进访问记录（`node:permission-model:*` 在拦的时候也发），插件页写「想做 X，被拦下了」 |
| 联网 | 放开（`--allow-net` 分不到域名），照样记访问记录 |
| 调服务 | 经「宿主连线」转给主宿主，主宿主按这个插件的身份调（和窗口里的插件用令牌一样），所以能用全部公开服务 |
| 提供服务、替换内置功能 | 第一版不行，清单写了 `provides` / `replaces` 的照样能装，状态里说明这两项在受限宿主里不生效 |
| 窗口调它（`plugin.call`）、命令、快捷键 | 主宿主收到后经连线转给受限宿主 |
| 界面（客户端部分） | 不给（2026-12-21 起，D265；第一版是照常）：信任之前主宿主不把它的客户端文件列给窗口，状态里用 `heldClients` 说明 |
| `ctx.secrets`、`ctx.windows`、MCP 工具、活动 | 第一版不给，调用时报明确的错：「手动安装的插件不能用 X，从市场安装或在插件页信任它」 |

**宿主连线**：受限宿主启动时带 `--peer <端口>` 和一次性的 `--peer-token`（Rust 先向主宿主要：新 RPC `peer.issue`，主宿主记下这个令牌只给受限宿主用、只能代表受限插件），用现有的本机 WebSocket 连主宿主，`hello` 里写 `peer: true`。连线上只有几种消息：受限宿主发 `service.call` / `service.on` / `service.off`（带 `plugin`，主宿主核对它是受限插件）、推 `plugins`（受限插件的状态）和 `clients`；主宿主发 `plugin.call`、`command.run` 给受限宿主。主宿主对一个没在名单里的 `plugin` 一律回 `forbidden`。

**Rust**：

- 第二个 `Supervisor`，只在 `plugins.yml` 里有启用的受限插件时启动，名单变成空时停掉；主宿主重启后重新发令牌、重新连。
- 参数：`--permission`、`--allow-fs-read` 列出受限插件的包目录、数据目录和宿主代码所在的目录，`--allow-fs-write` 只列数据目录，`--allow-net`；不给 `--allow-child-process`、`--allow-worker`、`--allow-addons`、`--allow-wasi`。名单变了（装、卸、信任）就重启受限宿主，让允许的目录跟着变。
- 新命令 `set_plugin_trusted`（`id`、`trusted`）：写 `plugins.yml` 那一条的 `trusted`，只认 `source: manual` 的条目和团队源未审核的条目。开启信任时由 Rust 弹系统确认框（2026-12-21 起，D265），取消信任不问；返回现在是否受信任。
- 安全模式、二分排查照样管受限插件（它们本来就是第三方）。

**设置窗口**：插件行和详情里给受限插件加「受限运行」标记和一句说明（能做什么、不能做什么）；详情的访问记录里被拦下的操作单独标出；「信任它」按钮二次确认，文案照方案「每项保护管什么、不管什么」写：信任以后它和浮屿同权，没有审核。

**验收线**：没有手动安装的插件时不多任何进程；有的时候受限宿主闲置私有内存不超过 40 MB（两个系统实测，口径同 measurements.md）；杀掉受限宿主后 Rust 重启它、连线恢复、插件状态回来，有测试；杀掉主宿主后受限宿主重新连上。

**分几步提交**：

1. 宿主（`host/peer.mjs`，已做）：`--tier` 过滤、主宿主里受限条目的拦法和状态合并、连线协议，服务转发、`plugin.call` / 命令 / 访问记录反向转发；受限宿主里不给的能力报错误码 `restricted`。受限宿主连不上主宿主或连线断了就退出，由 Rust 重启（主宿主重启后令牌和端口都变，重连没有意义）；测试是两个真的宿主进程（`packages/plugin-base/test/peer.test.mjs`）。
2. Rust（`plugin_kernel/restricted.rs`，已做）：主宿主带 `--tier main` 启动；主宿主 `ready` 和通知 `restricted` 报名单，Rust 在另一线程里停掉旧的受限宿主、先建好每个插件的数据目录、向主宿主要 `peer.issue`、再起第二个 `Supervisor`（令牌放环境变量 `FUYU_PLUGIN_PEER_TOKEN`，堆上限 96 MB）；主宿主停下或换代时一起停。允许读的除了宿主代码、`plugins.yml`、插件的包和数据目录，还有数据目录各级上级的 `package.json`（Cordis 加载器会往上找它，不给就整个加载失败）。`--allow-net` 只在 Node 25 起才有、才给；更早的 Node 的权限模型本来就不管联网。参数和名单解析有单元测试。
3. 设置窗口（已做）：行和详情的「受限运行」标记、详情概览里的说明和「信任它」（先确认）/「取消信任」（从文件装的和团队源的都有）、访问记录里注明文件和程序都被拦下了；中英文、回归页 `plugin-detail-settings`。
4. 两个系统量内存（已做，见 [measurements.md](v3-progress/measurements.md)「受限宿主」：Mac 32 / 33 MB，Windows 29.5 / 33.1 MB，1 / 10 个插件，都在 40 MB 以内）；真岛验收清单记在 E88.3.3 的任务里。

## E88.3.4 能力补缺

每一小项一个提交，插槽和服务的定义先单独提交，再告诉会话 `plugin-authors`：

1. **`plugin-window.view/v1` 转正**：去掉 `experimental` 和对 `windows/v1` 的要求，声明了的照旧接受；市场允许用它。转正前要有两个系统的真岛验收，和会话 `plugin-closeout` 对一下它的验收清单里有没有这一项。**2026-12-04 已转正**：用户定跳过两台机器的真岛验收（Mac 开发版上 2026-12-03 看过开窗、置顶、点击穿透、关窗和每个插件 8 个的上限，记在 `v3-progress/manual-checks.md`）；插槽去掉 `experimental`，宿主的 `ctx.windows` 不再查 `fuyu.experimental`，`plugin-cli check` 不再要求声明，写了 `windows/v1` 的提示删掉。
2. **托盘菜单插槽**：`tray-menu.card/v1`，在 `tray-menu` 窗口的卡片列表里加插件的卡片，排序和开关跟内置卡片走同一套偏好。
3. **右键菜单插槽**：先查岛上和各页面现有的右键菜单有哪些、哪一个值得开放，再定插槽名；可能只开放岛屿本身的右键菜单。
4. **第三方插件互相提供服务**：服务名加作用域前缀（例如 `@作者/插件` 提供 `作者.名字/v1`），不能用内置服务的名字；消费方在 `requires` 里声明提供方和版本范围，宿主按 `requires` 判断缺依赖（插件页显示「缺 @a/b ^1.2」），提供方版本不在范围里时不启动消费方；服务定义是纯数据，消费方自己用 `defineService` 写一份同名的，宿主比对方法和事件，对不上时报错；提供方停用时消费方转成「等待」。
6. **可注入名单（已做）**：`@fuyu/plugin-base/protocol` 导出 `CTX_MEMBERS`（宿主加到 `ctx` 上的 10 个成员）、`EXTENSION_POINTS`（内置插件提供的 8 个扩展点）和两者合起来的 `INJECTABLE`；`packages/plugin-base/test/protocol.test.mjs` 对着宿主源码查 `CTX_MEMBERS`，`tests/unit/plugin/plugin-extension-points.test.mjs` 查每个扩展点有内置插件在宿主代码里用、在 services-and-slots.md 的扩展点表里有。`plugin-cli check` 改成引用 `INJECTABLE` 由作者侧做。
**第 4 项的做法（2026-12-03 定，按推荐先做，可改）**：查过 21 个上架插件，没有一个提供或依赖服务，新规则不会弄坏谁。

- **名字**：第三方插件（含开发插件）提供的服务名必须以自己包名的 scope 开头：`@ann/weather` 只能提供 `ann.<名字>/v<N>`（`ann.weather/v1`、`ann.weather.alerts/v1`）。替换内置服务照旧只能经 `replaces`。清单的 `fuyu.provides` 和运行时的 `ctx.services.provide` 都查，错误码 `service-scope`；包名不带 scope 的不能提供服务。
- **依赖**：清单的 `fuyu.requires`（`{ "@ann/weather": "^1.2" }`）原来只在市场安装时用，宿主加载时也查：提供方没装、关着、被拒或版本不在范围里，消费方不启动，状态 `waiting`，`blocked: { by: "requires", missing: [{ id, range, found }] }`（`found` 是装着的版本或 `null`），插件页那一行写「缺 @ann/weather ^1.2」；提供方装上、打开后消费方自己启动。
- **定义比对**：服务定义是纯数据，消费方用 `defineService` 写一份同名的。调用和订阅时宿主按提供方的定义查，消费方用到而提供方没有的方法、事件回 `no-method` / `no-event` 并点名（只要求消费方是提供方的子集，提供方多加方法不算不兼容）。原打算另加一次性的比对警告，做的时候没加：调用时的错误已经点名，`host/services.mjs` 也贴着 400 行。
- **提供方停用**：消费方的调用照旧回 `not-ready`，状态按上面的依赖转 `waiting`。
- **做法（已做）**：定义 992bacf24（`@fuyu/plugin-manifest` 的 `service-scope`、`serviceScope` / `ownsService`，内置插件的 `package.json` 传 `builtin: true` 跳过）。运行时：内核给服务中心挂 `mayProvide`，带清单的非内置插件 `provide` 不在自己 scope 下、也不在清单 `replaces` 里的名字时抛 `service-scope`（清单信息里多了 `declared.replaces` 和 `requires`）；gate 的判定在二分之后、按需加载之前查 `requires`，缺的写进 `blocked: { by: "requires", missing }`；条目初始化、每次 `update` 之后和 `partial-dispose` 时排一次重查（只在有插件写了 `requires` 时才排，churn 不多留 Immediate），缺依赖的在跑就停，依赖齐了就 `update` 起来。插件页的 `waiting` 那行在 `blocked.by` 是 `requires` 时显示「缺 @ann/give ^1.2.0（装的是 1.0.0）」，归「要处理」。

**第 2、3 项的做法（2026-12-03 定，按推荐先做，可改）**：查过现有的右键菜单。岛折叠条的菜单（`useCollapsedContextMenu`，由托盘窗口的 `IslandMenuCard` 画）最常用，已经列着插件的折叠条项；剪贴板行、截图、代理会话的菜单各有扩展点（`clipboard.actions`、`screenshot.actions`、`agents.sources`），不另开。托盘菜单是一张卡片三种布局，状态布局按块排（媒体、会议、代理），不是能排序开关的卡片列表；托盘窗口也不连插件宿主，做成「窗口里跑插件组件」的插槽要接整套窗口令牌和构建目标，弹窗每次打开都要加载。所以两处都不做组件插槽，改成插件命令声明出现在哪个菜单：清单的 `fuyu.commands[].menus`（`island`、`tray`），岛按 `commands/v1` 列出的命令把它们排在菜单的「整理」上面，点了经 `island_menu_action` 的 `command` 动作回到岛上执行。托盘那一半（`menus: ["tray"]`，2026-12-03 做了）：岛窗口一直开着（折叠、展开、贴边收起、收进托盘都在），由 `IslandRunners` 里的 `useTrayMenuCommands` 按 `commands/v1` 列出这些命令，按岛的语言取好名字后经 `tray_menu_set_commands` 交给 Rust（宿主断开时交空列表，托盘里就不挂点了也跑不了的命令）；Rust 存着、放进托盘卡片的状态，三种布局都画成一行一条（入口型、状态型在开关下面单独一组，精简型排在菜单最上面，最多 8 条，长名字收成省略号）；点了经 `tray_menu_action` 的 `command` 动作回到岛上执行。卡片打不开时弹的原生精简菜单也把它们排在最上面。托盘图标被隐藏时托盘卡片打不开，这些命令只在岛的右键菜单（声明了 `island` 时）和快捷键里。

5. **[v3-services.md](v3-services.md)「还没做的」两项**（2026-12-03 核对：窗口来的流式 `progress`、Rust 调服务都还没做；上面的菜单走命令，不需要 Rust 调服务，等有用的地方再做）：窗口来的流式 `progress`、Rust 调服务。先查它们后来有没有被别的任务做掉，做了的更新文档，没做的托盘菜单要用就做。

## E88.3.5 Cordis 升级

1. 对比 npm 上 `cordis@4.0.0-rc.14` 和配套的 `@cordisjs/*` 与现在 `vendor/cordis` 的差异，看变更记录。
2. 按 [vendor/README.md](../../../vendor/README.md)「升级」替换、核对 integrity、重新打本地改动，更新那张表。
3. `packages/plugin-base` 的测试全跑，保证清单就是用来发现 Cordis 行为变化的。
4. `tauri-cordis` 要不要跟着发版先问用户。

## 新加的三项插件接口（E88.3.6–E88.3.8）

2026-12-03 用户定加（roadmap.md「E88.3 内核」第 6 项，decisions.md）。三项都先挂成实验接口：插件要在清单的 `experimental` 里写上名字才能用，市场照旧不收带实验接口的版本；至少一个真插件用上、两台机器真岛验过之后再转正（去掉实验标记、进市场）。服务和插槽的定义照旧单独先提交，再告诉会话 `plugin-authors`（它补作者文档、脚手架和 `plugin-cli check`）。

**先后**：E88.3.6 情境事件 → E88.3.4 能力补缺 → E88.3.8 界面组件包 → E88.3.7 账号登录助手 → E88.3.5 Cordis 升级。情境事件改动面小、Rust 有现成底子，先做；能力补缺里有转正和服务互调，和后两项的接口有关，接着做；组件包只在窗口一侧，风险低；登录助手要碰密钥和外部回调，放在接口都定型之后；Cordis 升级改动大（`@cordisjs/fs` 一千多行差异），最后单独做，不和新接口搅在一起。

### E88.3.6 系统情境事件

- 新服务（暂名 `system-context/v1`，实验名同名）：方法 `snapshot()` 拿当前值；事件 `app`（前台应用切换：应用名和应用标识，不带窗口标题）、`idle`（空闲开始 / 结束和空闲秒数）、`lock`（锁屏 / 解锁）、`sleep`（睡眠 / 唤醒）、`power`（接没接电源、电量、省电模式）、`network`（有没有网、类型、按流量计费）、`displays`（显示器数量和主屏变化）。
- Rust 一侧复用 `device_events` 和 `agent_status` 的窗口焦点，两个平台各一份读法；只在有插件订阅某个事件时才开始监听（订阅数经宿主告诉 Rust），没人订阅时不多花 CPU。
- 提供方是内置插件（`device-events` 那一套），走 `#[host_service]` 和 Rust 事件。
- 隐私：前台应用切换等于知道你在用什么，安装确认和访问记录照实列出「读前台应用」；不给窗口标题。
- 验收：每个事件两个系统各有一次真机触发；没订阅时 CPU 不变；有一个官方插件用上。
- **做法（已做）**：定义 7d64a3e60；实验服务的名单在 `@fuyu/plugin-base/protocol` 的 `EXPERIMENTAL_SERVICES`，内核在 `ctx.services.get` 和窗口里的插件调用、订阅时查清单的 `experimental`，没写报 `experimental-required`。服务提供方的句柄多了 `onInterest`，内置插件 `device-events` 据此调 Rust 的 `systemContext.watch`，Rust（`plugin_kernel/system_context.rs`）只在名单不空时起一个 2 秒一次的线程，变了才经 `systemContext.changed` 推给宿主；第一次看到的值只记不发。网络在线和连接类型是新加的 `platform::network_status`（Windows 用 WinRT 的 `GetInternetConnectionProfile`，Mac 用 `nw_path_monitor`）。v1 的缺口：睡前那一次没有（只靠时间跳变认出醒来；醒来的事件带 `since`，是睡前最后一次看到电脑醒着的时间，2026-12-03 按番茄钟的反馈加的），省电模式没读，内置插件 `device-events` 关掉时这个服务也没了。Windows 的连接类型按网卡的 IANA 类型分（6 是有线，别的是 `other`）。Mac 上 `reads_the_real_system`（`#[ignore]`）读到的一次：前台 `Claude.app`、空闲 131 秒、没锁屏、接着电 100%、Wi-Fi 在线不计费（显示器在测试里没有 `AppHandle`，是 0）。
- **转正（2026-12-04）**：番茄钟 1.3.0 用上了（锁屏、睡眠时暂停，49dbc8563），用户定跳过两台机器的真机触发和 CPU 实测，`EXPERIMENTAL_SERVICES` 清空，`system-context/v1` 进 `SERVICES`，谁用都不用写 `fuyu.experimental`，市场照收。访问记录已经按服务记了（E88.3.1 起 `access.service`）。**没做**：安装确认还不写「能看到前台是哪个应用（只有程序名）」：确认页只列 `nodeApis`、`network`、`replaces`，市场索引的清单里没有 `inject`，要补得先改索引格式（`packages/plugin-market/src/index-format.mjs` 的 `MANIFEST_LISTS`）和市场仓库的生成，另开任务。

### E88.3.7 账号登录助手

- 新服务（暂名 `accounts/v1`）：`signIn({ provider })` 打开系统浏览器走 OAuth 2.0 授权码流程，带 PKCE（S256）和 `state`；`status()`、`signOut()`；令牌到期前自动续期，续不了时发事件 `expired`。
- **回调走本机回环端口**（`http://127.0.0.1:<随机端口>/callback`，RFC 8252 对桌面应用的建议）：不靠系统注册的 `fuyu://`（开发版不注册、Windows 和 Mac 注册方式不同、别的程序也能抢这个协议），端口只在等回调的几分钟里开着，只收一次。
- 令牌不回到 JS（方案「密钥不回到 JS」）：换令牌、续期、存凭据管理器都在 Rust；插件经 `secrets/v1` 现有的「带上某个密钥发请求」那条路用它，不读明文。授权页和换令牌的域名必须写在清单的 `network` 里。
- 先接一两家（Google、GitHub 这类），供应商配置由插件在清单或调用里给出，不在浮屿里写死。
- 验收：断网后续期失败有提示、退出登录后凭据删掉。原先还要一个真插件拿真账号在两个系统上登录，用户 2026-12-03 定不做（[决定](v3-progress/decisions.md)），作者文档写明还没在真实服务上验证过、欢迎反馈。
- **做法（已做，按推荐先做、可改）**：定义 61667929c，实现提交时改成了现在的样子（`accounts/v1` 在 `@fuyu/plugin-base/services`，实验）：`signIn` / `status` / `request` / `signOut`。令牌不回到 JS：`secrets/v1` 没有「带着某个密钥发请求」那条路，所以加了 `request({ url, method?, headers?, body? })`，由 Rust 带上授权发出去、只把状态码、内容类型和响应正文交回来；地址必须是 https、主机在清单的 `network` 里（宿主查），离到期两分钟内先续期，续不了回 `expired`，没登录回 `signed-out`。不发事件：服务事件会广播给所有订阅的插件，别的插件会知道谁登了哪里。宿主（`host/accounts.mjs`）只认插件宿主部分的调用，把调用方插件的 id 交给 Rust，登录前核对授权页和换令牌地址（`exchangeUrl`）的主机都在 `network` 里（内置插件不查）。Rust（`plugin_kernel/accounts.rs`）：`127.0.0.1` 随机端口只在等回调的 5 分钟里开着、只收带对 `state` 的一次，打开系统浏览器，PKCE S256，换令牌和续期用 `reqwest`（错误去掉网址），存凭据管理器的条目是 `<插件的凭据服务名>.accounts`（`secrets/v1` 读不到，序列化字段登记在 `scripts/check/secret-fields-allowlist.json`）；同时只允许一个登录在等浏览器。和原则「密钥不跟着调用方给的地址走」的关系：换令牌地址来自插件，但续期只发回登录时那同一个地址，请求只发往插件自己声明的主机，带的也只是这个插件自己的登录，不会带上浮屿或别的插件的密钥。供应商由插件在调用时给出，浮屿里不写死任何一家。2026-12-03 转正：`accounts/v1` 移出 `EXPERIMENTAL_SERVICES`、进了 `SERVICES`，市场收用它的插件；没拿真账号验证过（用户定不做），作者文档写明「还没在真实服务上验证过，欢迎反馈」。续期失败和退出登录有 Rust 测试（`accounts_tests.rs`，不联网，换令牌请求和凭据库由测试传入）。

### E88.3.8 界面组件包

- 从 `@fuyu/plugin-base/client` 导出（暂定 `@fuyu/plugin-base/client/ui`，插件也能用 `fuyu-plugin/ui`）：按钮、列表行、开关、输入框、空状态、加载中，样式只用插槽的主题变量（`--fuyu-plugin-*`），深色、浅色岛都对，按钮有 `:focus-visible`，动效照 `docs/design/motion.md`。
- 窗口共享同一份组件（和 React 一样经共享模块给插件），插件不用自己打包。
- 实验名 `ui/v1`；`plugin-cli check` 查到没声明就用了组件包时报错（E88.2 跟着补）。2026-12-04 已转正，见下面「做法」末尾。
- 验收：回归页覆盖每个组件的深浅色和键盘操作；一个官方插件改用它。
- **做法（已做）**：组件在 `packages/plugin-base/src/client/ui.mjs`（`Button`、`ListRow`、`Switch`、`TextInput`、`Select`、`SegmentedControl`、`EmptyState`、`Spinner`，不用 JSX，用 `createElement`），样式 `ui.css`（类名前缀 `fuyu-ui-`，颜色只用 `--fuyu-plugin-*`，曲线和时长用动效档位，转圈用 `linear`，减少动画时停住），类型 `ui.d.mts`。共享模块表 `SHARED_MODULES` 多了 `"fuyu-plugin/ui": "__shared/ui.js"`，垫片 `client/shims/ui.js` 从 `__FUYU_SHARED__.ui` 取，Rust 的 `plugin_kernel/protocol.rs` 像 React 一样提供 `__shared/ui.js`；岛这边 `src/desktop/ui/features/plugin-kernel/runtime.ts` 启动插件运行时时挂上组件、引入样式，独立插件窗口也走这里。实验名记在 `@fuyu/plugin-base/protocol` 的 `EXPERIMENTAL_MODULES`（`{ "fuyu-plugin/ui": "ui/v1" }`），窗口一侧不拦，由 `plugin-cli check` 查清单的 `experimental`（作者侧）。回归页 `tests/regression/plugin/plugin-ui.html`：深浅两套各摆一遍，查颜色跟主题、长文字不撑破、开关和输入框的行为、Tab 能走到。转正前还要一个官方插件用上，两台机器真岛看过。2026-12-03 按天气、番茄钟试用的反馈补了几处（不加新组件）：`Button` 的 `ariaLabel`、`pressed`（只有图标的按钮、切换按钮），`TextInput` 的 `ariaLabel`、`onChange` 的第二个参数 `{ composing }` 和 `onCompositionStart` / `onCompositionEnd`（输入法拼字时不急着搜），`Switch` 的长文字折行不截断。同一天加了两个新组件：`Select` 是原生 `<select>` 套上组件包的外框（系统画弹出列表，小插槽截不掉，跟着插槽的深浅画，键盘和读屏照系统的来），`SegmentedControl` 是 `role="radiogroup"`，方向键、Home、End 换选中的那段并跳过停用的，只有选中的那段在 Tab 顺序里，长文字收成省略号；两个都只过渡底色和字色（`--motion-fast`、`--motion-ease`），文字不动。回归页加了天气数据源、刷新间隔、温度单位三处，查深浅、标题和读屏标签、停用项、键盘和点击。2026-12-04 回归页补齐：八个组件深浅两套逐个量对比度，键盘改成运行器经 CDP 真按（`tests/regression/plugin/realKeys.ts`）；同一天转正：天气 1.6.0 用上了全部八个组件，两台机器的真岛验收用户定跳过；`EXPERIMENTAL_MODULES` 清空，用组件包不再要求 `fuyu.experimental`，写了 `ui/v1` 的 `check` 提示删掉，市场照收。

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

## E122.16 分级故障域与资源隔离（2026-12-13）

落实 [演进总计划](../history/everything-plugin-plan.md) 拍板决策 4（审查报告 A4）与 [E119.23 规模实测](../../investigations/plugins/plugin-scale-and-workers.md) 结论，解决两处隔离缺口：

1. **受限宿主（E88.3.3 第一版）缺口**：原先所有受限插件共用同一个受限宿主进程与同一组 `--allow-fs-read` / `--allow-fs-write` 参数，且在 Node 25+ 上直接传布尔标志 `--allow-net`（Node 原生 `--allow-net` 不支持按域名过滤），导致受限插件 A 可直接读写受限插件 B 的 `data/<B>` 目录，且绕过 `ctx.http.fetch` 调 `globalThis.fetch` / `node:http` / `node:net` 时不受 `fuyu.network` 约束；同时 Node `--permission` 原生路径前缀匹配不会拦截允许目录内既有软链接（含悬空软链接）向目录外穿透写入。
2. **主宿主单进程共享故障域**：主宿主原先将全部内置插件与市场/开发/已信任第三方插件跑在同一个 192 MB Node 进程和同一条事件循环上，任一第三方插件同步死循环（`while (true) {}`）或堆内存溢出（OOM）都会卡死或击穿整个主宿主，连带打断所有内置核心功能。

### 安全总原则：默认拒绝（Fail-Closed）

所有安全与隔离边界一律采取**默认拒绝**：

- **路径边界无法判定即拒绝**：根目录不存在或无法 `realpath`、`lstat` 非 `ENOENT` I/O 失败、软链接嵌套超上限（16 跳）或成环、含 `\0` 字节、Windows 设备命名空间（`\\.\`、`\??\`）、未展开的 Windows 8.3 短名段（`~N`）或尾随点/空格、插件调用方身份缺失时，一律抛 `ERR_ACCESS_DENIED` 拒绝。
- **代理网关或网络规则异常即拒绝**：本地受控代理网关未启动、绑定失败、不可达、超时、插件代理令牌缺失或失效，或清单 `fuyu.network` 不是合法数组、任一条域名规则解析失败时，一律拒绝请求，**绝不回退直连**。
- **信任根优先于隔离模式声明**：`restrictedEntry` 判定永远先于清单 `fuyu.isolation`。未信任的手动 `.fuyu` 包与未审团队源包即便声明 `isolation: "process"`，仍强制路由至 `--permission` 受限宿主，不得借此脱离操作系统/Node 权限沙箱。

### 分步设计与边界契约（四步均可独立合入）

#### ① 受限宿主按插件隔离文件写（与包目录隔离）

1. **按插件独立受限进程与单插件对等令牌**：
   - `src/desktop/tauri/src/plugin_kernel/restricted.rs` 按活跃受限插件 `id` 分别维护独立 `Supervisor`（命令行传 `--tier restricted --plugin <id>`，单进程老生代上限 64 MB）。
   - 每个受限进程的 Node `--permission` 参数仅授予宿主代码目录只读、该插件自身 `packages/<id>` 只读与自身 `data/<id>` 读写（同时覆盖原路径与规范化路径），不向该进程传入其他受限插件的任何目录，且严禁传入 `--allow-worker`、`--allow-child-process`、`--allow-addons`、`--allow-wasi`、`--allow-ffi`、`--allow-inspector`、`--permission-audit`。
   - Rust 启动受限进程前先校验 `canonicalize(data/<id>)` 严格落在 `canonicalize(dir/data)` 内、`canonicalize(packages/<id>)`（若存在）严格落在 `canonicalize(dir/packages)` 内；一旦发现目录本身是越界软链接/目录联接或无法规范化，直接拒绝拉起并经 `peer.down` 上报该插件失败。
   - 主宿主 `peer.issue({ plugin: id })` 签发绑定单个 `plugin` 身份的对等令牌（`sockets.mjs` 与 `PeerHub` 按连接绑定的允许插件集合校验），受限进程越权替其他插件发 `service.call` / `service.on` / `peer.state` 一律回 `forbidden`。
2. **运行时规范化路径守卫（`packages/plugin-base/src/host/fs-guard.mjs`）**：
   - 弥补 Node 原生 `--allow-fs-write` 对目录内既有软链接/悬空软链接穿透及多插件同测场景的缺口，在受限宿主内对 `node:fs`、`node:fs/promises` 的读写/链接/重命名/流入口统一做规范化路径校验：
     - 从目标路径逐级向上 `lstatSync`：遇到软链接（含目标尚不存在的悬空软链接）立即 `readlinkSync` 相对父目录拼出目标并递归规范化（上限 16 跳）；遇到现存非软链接祖先则调 `realpathSync.native`（在 Windows 与 macOS 上自动展开 8.3 短路径如 `TIXXIN~1` 并归一磁盘真实大小写）。
     - 校验剩余新建尾部路径段不含 `.`、`..`、空段、Windows 尾随点/空格或未展开的 `~N` 短名段。
     - 按平台大小写语义在**路径分段边界**（相等或以 `root + sep` 开头，防止 `data/@ann/hand` 误放行兄弟目录 `data/@ann/hand-evil`）核对写操作必须落在调用方插件自己的 `data/<id>` 内，读操作必须落在该插件允许的只读根集合内；`symlink` / `link` 同时校验链接位置与指向目标均不得越界。

#### ② 本地受控代理网关与域名级网络拦截

1. **彻底移除受限宿主宽泛 `--allow-net`**：
   - `restricted.rs` 不再传 `--allow-net`（Node 25+ 由 C++ 权限层直接阻断一切原始 `net` / `tls` / `dgram` / `dns` / Unix Socket 连接）。
   - 受限进程与主宿主之间改走经由 Rust `Supervisor` 标准输入输出管道转发的受控 RPC 通道（`--peer-rpc`：对等消息走 `peer.rpc`，出网 HTTP/HTTPS 走 `peer.net` 接入主宿主网关；同时保留 `--peer-port` / `--proxy-port` 本地回环模式供无 Rust 包装的独立宿主测试复用同一套网关校验）。
   - 在 Node < 25 或本地回环模式下，`host/net-guard.mjs` 同步封堵插件上下文对 `node:net`、`node:tls`、`node:dgram`、`node:dns` 的直连调用，并将 `globalThis.fetch`、`ctx.http.fetch`、`node:http.request/get`、`node:https.request/get` 强制收口到网关客户端。
2. **主宿主本地受控代理网关（`packages/plugin-base/src/host/net-gateway.mjs`）**：
   - 监听 `127.0.0.1:0`（支持标准 HTTP 代理请求与 RPC 网关请求，按每插件独立 Bearer 令牌鉴权），对每一跳执行严格策略：
     - **规则解析**：仅认合法小写主机名、单级前导通配符 `*.sub.example.com`（不匹配根域 `sub.example.com` 且禁止 `*.com` 顶级域通配）和 `"localhost"`；规则格式非法即整表默认拒绝。
     - **大小写、尾随点与 URL 伪装**：主机名统一转小写匹配；拒绝带尾随点的 FQDN（如 `api.example.com.`）及含 `username` / `password` userinfo（如 `https://allowed.com@evil.com/`）的地址。
     - **协议与端口**：外部域名仅放行 `https:` 且端口必须为默认 `443`（拒绝 `:8443`、`:80`、`:22` 等非标端口及 `http:` / `ws:` / `ftp:`）；仅当清单显式声明 `"localhost"` 时，放行 `localhost` 与 `127.0.0.1` 上的 `http:` / `https:` 合法端口，但**永久拉黑浮屿自身内部端口**（主宿主窗口 WebSocket 端口与代理网关自身端口）。
     - **IP 直连与 DNS 重绑定防护**：除显式声明 `"localhost"` 时的 `127.0.0.1` 外，拒绝一切 IPv4 字面量（含 WHATWG URL 归一后的十进制/八进制/十六进制写法）与 IPv6 字面量（含 `[::1]`、`[::ffff:127.0.0.1]`、`169.254.169.254`）；外部域名实际发请求时通过自定义 `lookup` 核查 DNS 解析出的全部地址，凡命中回环（`127.0.0.0/8`、`::1`）、未指定（`0.0.0.0/8`、`::`）、链路本地（`169.254.0.0/16`、`fe80::/10`）或 IPv4 映射回环地址一律拒绝，阻断 DNS Rebinding 攻击本机服务。
     - **代理的 fake-IP 地址**（C328，2026-12-22）：代理软件开 TUN 或增强模式时，会给每个域名先返回一个 `198.18.0.0/15` 里的占位地址，再由它按域名转发；mihomo（默认 `198.18.0.1/16`）、sing-box 文档示例和 Surge 都用这一段。所以已声明的域名解析到这一段时放行，只在 `resolveVerifiedAddresses` 里放，`isPublicUnicastIp` 不变；直接写成这一段的 IP、未声明的域名、`http:`、非 443 端口、同时解析出其他内网 IPv4 的，照旧拒绝，每一跳重定向也重新核查。直连时连的仍是核查过的那个地址，并按声明的域名验证书（见下一条），所以这一段里真有内网服务时也冒充不了目标站点。IPv6 占位段各家不同（sing-box `fc00::/18`、Surge `fd00:6152::`、mihomo 默认不开），都在内网专用的 `fc00::/7` 里，不放行：和 IPv4 占位地址一起出现时跳过它、只连 IPv4，单独出现时拒绝。fake-IP 下宿主看不到真实地址，代理那一侧能到哪里由用户的代理决定，和上游代理一样。
     - **证书一定验**（C328、C334，2026-12-22）：外部 https 请求不管直连、经上游代理（HTTP 隧道、SOCKS），还是域名在绕过名单里，都明写 `rejectUnauthorized: true`，不受 `NODE_TLS_REJECT_UNAUTHORIZED` 影响；绕过名单里的域名走直连那条路，连的是核查过的地址。证书名不符时报错里不带证书上的名字。公司网关、杀毒软件会用自己的根证书替换网站证书，这些根证书装在系统里，所以自带的根证书认不出签发者时，`trusted-roots.mjs` 用 `tls.getCACertificates("system")`（Node 22.15 起）读一次系统信任的根证书，合起来再试一次；握手没成功时请求内容还没发出去，重试不会重复提交。只有这种失败才读，读成功后缓存到宿主退出。读放在单独的子进程里（`system-roots.mjs`，要在 `scripts/plugins-v3/bundle-host.mjs` 的 `ENTRIES` 里），因为受管理的 Mac 上有读十秒到一百多秒的公开报告：从开始读算起，所有请求合起来最多等 15 秒，过后直接报原来的错，读完后的请求再用上；2 分钟没读完就强制结束，宿主退出时也一起结束。读失败只用自带的，30 分钟后允许再读。Windows 上「不受信任的证书」里列着的不收：Node 不看那个存储，这里按注册表里的指纹剔掉；`reg.exe` 用不了（例如公司策略禁用）时剔不了，照收；微软自动更新的不受信任名单不在注册表的这几处，也没覆盖。宿主崩溃或被强杀时，Mac 上正在读的子进程会留到自己读完。Node 自带的根证书不受系统里「不信任」设置影响，这是旧有的限制。浮屿自己的请求（不经网关）和用户的代理服务器自己的 https 证书不强制，照旧。
     - **上游代理打开时，解析核查只作参考**（D271 写明）：核查过的地址只在直连时用来建连接。用户设了上游代理时，请求带着域名交给代理，由代理自己解析，宿主看不到它连到哪个地址，也不改成按本机解析的地址去连（本机解析不可用、只能靠代理解析的网络会因此断网）。这时仍然有效的是域名规则、协议、端口和逐跳重定向核查；代理那一侧能访问哪些内网地址，由用户的代理决定。
     - **逐跳重定向重验**：底层请求固定 `redirect: "manual"`，由网关自行处理 `301/302/303/307/308`（最多 10 跳）；每一跳解析 `Location` 后重新执行上述全部域名/协议/端口/IP 校验（拦截 `https → http` 降级、跳往未声明域名或内网 IP），跨源重定向自动剥离 `Authorization`、`Proxy-Authorization` 与 `Cookie`。被拒域名统一记入该插件 `undeclared.network` 供设置页诊断展示。
3. **主宿主与 Worker 里拦谁**（`net-guard.mjs` 的 `netRestricted` / `officialPlugin`）：内置和官方插件不拦，官方指市场装或验过签且标了 `official`、或开发目录里的 `@fuyu/` 包（手机远控要开端口、做局域网发现、连用户自己填的中继，写不进 `fuyu.network`）。其余插件照拦，只是 `dns.lookup` 对 IP 字面量和 `localhost` 放行，让 `server.listen` 能用，外连仍在 `connect` 处拦下。受限宿主和独立进程的严格模式不变。

#### ③ 主宿主第三方轻量 `worker_threads` 故障池

1. **主宿主三域架构（`--tier main` 默认开启）**：
   - **内置核心域（Core Domain）**：`essential` 与 `builtin` 插件及无 `fuyu.host` 的纯声明式/纯客户端插件留在主宿主主线程，享有零跨线程开销。
   - **第三方轻量 Worker 池（Worker Pool Domain）**：未进受限宿主且未声明 `isolation: "process"` 的第三方宿主插件（默认 `isolation: "worker"`）运行在 `host/worker-pool.mjs` 管理的 `worker_threads` 池中。池采用**惰性按需拉起、紧凑填满（Bin-Packing）与空闲回收**：默认上限 `maxWorkers = 4`、单 Worker 默认容量 `maxPluginsPerWorker = 8`；优先复用已有且未饱和的健康 Worker，仅当已有健康 Worker 插件数达上限或实时负载饱和（老生代堆占用达配额 60%、CPU 占用比 ≥ 50% 或事件循环心跳滞后 ≥ 150 ms）时才按需拉起下一个 Worker；处于 `dormant`（`fuyu.activation` 未触发）或 `disabled` 的第三方插件不启动任何 Worker（100 个休眠插件额外 Worker 数为 0）；当某个 Worker 上的插件全部经 `IdleUnload` 休眠或停用后，该 Worker 立即销毁释放 V8 堆。Worker 子线程由主宿主直接下发已解析的插件条目并通过主宿主网关代理 `ctx.http.fetch`，不重复加载 `ws`、`chokidar`、`yaml`、`node:inspector`、受控网关服务器与开发诊断模块。
   - **重型独立进程域（Process Domain）**：声明 `fuyu.isolation: "process"` 的第三方插件见第 ④ 步。
   - **退回开关**：`packages/plugin-base/src/host/main.mjs` 读取环境变量 `FUYU_PLUGIN_WORKER_POOL=0` 时向 `startHost` 传入 `enableWorkerPool: false`，关闭第三方 Worker 池，使默认 `"worker"` 档的已信任/官方/市场第三方插件退回主宿主主线程直接运行（`restricted` 受限子进程与 `fuyu.isolation: "process"` 独立进程仍保持各自进程隔离不变）。
2. **V8 `resourceLimits` 堆配额与单插件事件循环心跳**：
   - 每个池 Worker 启动时设置 `resourceLimits`（默认 `maxOldGenerationSizeMb: 48`、`maxYoungGenerationSizeMb: 4`、`stackSizeMb: 1`，远低于主宿主 192 MB 上限）并分配一块 64 字节 `SharedArrayBuffer`（`Int32Array`）：
     - `slot[0]`：Worker 事件循环心跳序号（Worker 内定时器每 500 ms `Atomics.add` 递增）；
     - `slot[1]`：当前正在同步执行 JS 的插件槽号（Worker 内插件 `apply`、服务处理函数、命令、受管定时器与事件回调进出同步栈时 `Atomics.store` 写入/清零）。两个 Worker 域都用 `async_hooks` 跟到 `await` 之后。它让异步密集的代码约慢 10–30%，但不能只在官方域关掉（D267 试过又撤回）：关掉后 `await` 之后的卡死认不出是谁，只能靠反复重启来拆分，健康的插件要陪着停好几轮，隔很久才卡一次的永远拆不出来；
     - `slot[2]`：Worker 最近一次心跳检测到的事件循环滞后毫秒数（供主宿主按实时负载判断是否向下一个 Worker 分流）。
   - **死循环精准摘除**：主线程看门狗定期读取 `slot[0]`；若某个含活跃插件的 Worker 连续超过心跳阈值（默认 4500 ms，测试可调短）未推进心跳、且这段时间确实在用 CPU（没用 CPU 的不当死循环，见 [v3-boundary.md](v3-boundary.md)「反复出错与故障域自动停用」），主线程即便在 `postMessage` 完全卡死的情况下也能经 `Atomics.load(slot, 1)` 读出正在死循环的元凶插件 ID，立即 `worker.terminate()`，仅将元凶插件标为 `auto-disabled`（`blocked: { by: "hang", timeoutMs }`）；若该 Worker 上还有同住的无辜第三方插件，池自动在健康新 Worker 上将其恢复挂载，不丢服务与命令。
   - **OOM 精准摘除**：某插件撑爆配额触发 Worker `ERR_WORKER_OUT_OF_MEMORY` 时，主宿主主线程毫发无损；若该 Worker 仅承载 1 个插件或 `slot[1]` 指向明确分配元凶，立即将该插件标为 `auto-disabled`（`blocked: { by: "oom", limitMb }`）；若多个插件同住一个 Worker 且在异步间隙（`slot[1] === 0`）触发 OOM，池先将同住插件拆分为各自独占 Worker 重新拉起，使真正持续泄漏的插件在独立配额内再次触发 OOM 时被 100% 精准停用而不误伤旁人。
   - **用户提示（遵循 `E113.11` 提醒出口规范）**：第三方插件因死循环（`hang`）或内存超限（`oom`）被自动停用时，主宿主除更新插件状态与诊断码（设置页立即可见红点与原因）外，统一经内核提醒通道（岛开着时弹岛内通知，岛关着时经 `reminders.push` 走系统通知）向用户发出一次双语提示，不重复轰炸。
3. **跨 Worker 全能力透明桥接**：
   - Worker 子线程运行 `host/worker-child.mjs`，通过 `MessagePort` 与主宿主双向桥接 `ctx.services`（含第三方 `provide` / `replaces` 让出与故障后自动归还内置提供方、事件订阅与 `onProgress` 流式）、`ctx.commands`（含 `CommandViews`）、`ctx.clients`、`ctx.config`、`ctx.storage`、`ctx.lifecycle`（`onSuspend` / `onResume` 快照交主宿主暂存）、`ctx.upgrade`、`ctx.http`、`ctx.locale`、`ctx.extensions`、9 个内置扩展接缝（`search.sources`、`translator.engines`、`screenshot.actions` 等）及 `windows` / `island` / `settings` / `activities` / `mcp` / `tray` / `uri` / `process` / `secrets` / `accounts`，保证现有全部 26 个官方插件零改动兼容。

#### ④ `isolation: "process"` 重型插件独立进程

1. **清单公共定义**：
   - `@fuyu/plugin-manifest` 与 `package.schema.json` 新增可选字段 `fuyu.isolation?: "worker" | "process"`（默认 `"worker"`；取值不在枚举内或无 `fuyu.host` 却声明 `"process"` 时清单校验报错）。
2. **按需独立进程看管（`src/desktop/tauri/crates/fuyu-kernel/src/plugin_kernel/isolated.rs`）**：
   - 主宿主对非受限且声明 `isolation: "process"` 的第三方插件，仅在其处于需运行态（非 `disabled`、非 `dormant`、非 `auto-disabled`、非 `safe-mode`/`bisect`）时将其列入 `isolated` 名单（随 `ready.isolated` 与 `isolated` 通知报给 Rust）；休眠插件在 `Activation` 唤醒时才加入名单触发 Rust 拉起进程，经 `IdleUnload` 休眠或停用后移出名单由 Rust 立即关停子进程，平时零常驻进程开销。
   - Rust 为名单内每个插件拉起独立 `Supervisor`（`--tier process --plugin <id> --peer-port <port>`，环境变量传单插件绑定令牌，挂载 `containment::shared()` 作业对象确保随浮屿退出，老生代上限 192 MB）。
   - 独立进程复用主宿主多对等 `DomainHub` / `PeerHub` 全能力桥接（因属于主宿主信任域，保留主宿主第三方插件应有的服务提供、`replaces`、`ctx.process`、`ctx.windows` 等能力，但令牌严格锁死只能代表该插件自身 ID）。
   - 该独立进程发生死循环（Rust `Supervisor` 心跳超时）或 OOM / 异常崩溃退出时，Rust 经 `isolated.down({ plugin, reason, kind })` 通知主宿主；主宿主将该插件标为 `auto-disabled`（移出 `isolated` 名单阻止无限重启风暴）并提示用户，内置核心域、Worker 池与其他独立进程插件均不受任何影响。
