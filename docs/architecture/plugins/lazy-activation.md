# 插件宿主按需加载与空闲卸载（方案）

> 2026-12-11 起草，同日用户定：六步一次做完。来源：[内存审查](../../research/platform/memory-and-performance.md)「2026-12-11 追加」第 5 项。前身是 [kernel-plan.md](kernel-plan.md)「E88.3.2 按需加载」，那一步已经把清单字段和宿主的休眠机制做完了，这份讲为什么还没省下内存、接下来改什么。

## 一句话

清单里的 `fuyu.activation` 和宿主的「休眠」2026-12-03 就做好了，但 **26 个官方插件一个都没写，内置插件的格式也不支持**，有界面的插件还因为「界面要等宿主激活才交给窗口」没法写。插件宿主随插件数涨的内存里，**12-11 量到最大的一块是第一次联网时 Node 自带的 `fetch`（undici）一次性多出的约 20 MB，12-12 复测没复现，见「做完后复测」**。所以顺序是：先换掉宿主的 `fetch`，再让界面不等宿主，再给官方和内置插件写上激活条件；空闲卸载收益小、风险大，只做成插件自愿开启的选项，放最后。

## 实测（Mac，2026-12-11，Node 26.12.0）

量法：按 Rust 的启动参数（`--max-semi-space-size=2 --max-old-space-size=192 --permission-audit`）单独拉起 `target/release/plugins-v3/host/main.mjs`（12-10 的正式版构建产物），不连 Rust（Rust 调用一律回错误，所以内置插件不会真去读系统状态），空闲 15 秒后读 3 次 `phys_footprint` 取中位数。脚本在会话草稿目录，落地时并进 `packages/plugin-base/bench/scale.mjs`。

| 情况 | 宿主内存 |
|---|---|
| 只有内核，没有任何插件 | 30 MB |
| 加 29 个内置插件（正式版打包后，宿主代码合计约 0.6 MB） | 34–37 MB |
| 再加已装的 4 个官方插件（天气、世界时钟、正在播放、系统监控） | 60–62 MB（三轮） |
| 同样 4 个，但都写成按需启动、保持休眠 | 38 MB（三轮） |
| 内置 + 只装天气 | 58 MB |
| 内置 + 只装世界时钟 / 正在播放 / 系统监控 | 39 / 39 / 40 MB |

天气一个就占了 21 MB，另外三个各 2–3 MB。拆开看（空的 Node 进程里只做一件事，前后对比）：

| 只做这一件事 | 前 → 后 |
|---|---|
| 全局 `fetch` 请求一次 `https://` | 16 → 40 MB |
| 全局 `fetch` 请求一次 `http://`（没有 TLS） | 16 → 37 MB |
| `node:https` 请求一次，结果包成 `Response` 再读 JSON | 15 → 23 MB |
| `node:https` 请求一次 | 16 → 19 MB |

多出来的是 undici（Node 内置 `fetch` 的实现）第一次连接时编译的 WebAssembly HTTP 解析器，记在 `Malloc Small` 里，**和 TLS、证书库无关，也不随插件数涨，一次性付、之后不还**。浮屿的宿主把全局 `fetch` 换成了代理版（`host/proxy.mjs`），没设代理时直接调原来的 undici；设了代理时走的是 `node:http(s)` 自己发请求的那条路，没有这笔开销。

所以「每个插件 3–4 MB」的粗算要改成：**每个常驻插件 2–3 MB，加上只要有一个插件联网（天气、股票、GitHub、汇率……）就一次性多出约 17–20 MB**。Windows 上 6 个插件 48 MB、Mac 16 个 96 MB 两个数字都和这个对得上，落地时在 Windows 上复测。

## 做完后复测（2026-12-12）

**结论先说：按需加载有效，`fetch` 换实现（第 1 步）复测量不出收益，已撤回（12-12 用户定）：宿主照旧用 Node 自带的 `fetch`。**

量法同上，但空闲改成 30–60 秒、每种跑三轮，宿主是本仓库 `packages/plugin-base/src/host/main.mjs`，内置插件是本次重新打包的（file-shelf 已按需）。

| 情况（Mac，phys_footprint） | 改前 | 改后 |
|---|---|---|
| 内置 29 个，不装官方插件 | 36 MB | 36–37 MB |
| 内置 + 4 个官方插件，都照常启动（旧 undici 对新直连） | 47–49 MB | 47–50 MB |
| 内置 + 同样 4 个，照常启动（空闲 30 秒） | 58–61 MB | — |
| 内置 + 同样 4 个，写成按需、保持休眠（空闲 30 秒） | — | 50–51 MB |
| 只装天气，空闲 60 秒（undici 对直连） | 56 / 58 / 60 MB | 58 / 55 / 57 MB |

- 单独一个 Node 进程只发三次 HTTPS 请求、等 20 秒：Mac 上 undici 多 5–6 MB，直连多 3–4 MB；Windows（winrel，私有工作集）上 undici 多 1.8–2.8 MB，直连多 1.3–1.8 MB。**12-11 量到的「undici 一次多 20 MB」今天复现不出来**，那天连续几轮都是 +21–24 MB，原因没查清（可能和当时系统内存压力或分配器回收时机有关）。所以第 1 步目前只能算「少 1–2 MB、波动内」。
- 按需加载这一块是实打实的：4 个官方插件写成按需后休眠，比照常启动少约 8–10 MB；按插件数算，大约每个休眠插件省 2–3 MB，天气这种联网的省得更多。
- file-shelf 一个内置插件按需，量不出差别（它本来就小，留它是为了验证内置插件的格式）。
- 真正的收益要等官方插件都写上 `activation`：已经写了的只有 window-snap、bookmarks；selection-ask、teleprompter（`command:`）和 launcher、file-search、calculator、ecdict、image-host（`extends:`）要等下个浮屿版本发出（见「分步」第 7 项）。

## 现状

| 事 | 现在 | 在哪 |
|---|---|---|
| 清单 `fuyu.activation` | 有，八种条件：`startup`、`service:`、`command:`、`window:`、`schedule:`、`event:`、`uri:`、`cron:`；不写就是启动时加载 | `@fuyu/plugin-manifest`、[v3-package.md](v3-package.md) |
| 宿主的休眠 | 有：条目留在 Cordis 树里但不 `import`，状态 `dormant`；服务调用、命令、窗口调插件方法时唤醒并等它跑起来（最多 30 秒）；激活后这次宿主运行期间不再休眠 | `packages/plugin-base/src/host/activation.mjs` |
| 谁在用 | **没有**：26 个官方插件都没写；内置插件的 `builtins.json` 没有这个字段，`builtinEntries` 也不传 | `plugins/v3/official/*/package.json`、`src/desktop/ui/features/builtins.json`、`host/builtins.mjs` |
| 有界面的插件 | 界面部分只在宿主部分跑起来后才交给窗口（`Clients.declaredFiles` 只列 `active` 的），所以写了按需启动就得再写 `window:island`，而岛屿启动就连上，等于没省 | `host/clients.mjs` |
| 空闲卸载 | 没有 | |

## 要改的四件事（按收益排）

### 1. 宿主的 `fetch` 不再用 undici（已撤回）

> 12-11 做了（865159bdc），12-12 复测只省 0–3 MB、在波动内，自写的请求实现要长期跟 fetch 规范和 Node 升级，不划算，撤回。以后重新量到 undici 确实占得多再从 865159bdc 找回。

- 全局 `fetch` 和 `ctx.http.fetch` 没设代理时也走 `node:http(s)`：把 `proxy.mjs` 里的 `sendOnce` 拆出不带隧道的直连分支，响应体改成流（`Readable.toWeb(res)` 包进 `Response`），不再整段缓冲；`redirect`、`signal`、`Headers`、`Request` 入参照现有代理分支的处理。
- `Response`、`Headers`、`Request` 这些类照用（它们不触发 WebAssembly 编译，实测只多几 MB）。
- 留一个逃生口：环境变量 `FUYU_HOST_UNDICI=1` 退回原来的 `fetch`，出兼容问题时用户能自救，下个版本没人报问题再删。
- 风险：插件依赖 undici 才有的行为（`duplex: "half"` 的流式上传、`dispatcher` 选项、HTTP/1.1 连接复用）。上传体照现在代理分支先读完再发；`dispatcher` 忽略；连接复用用 `http.Agent({ keepAlive: true })`。官方插件里没有用到前两样的（落地时 `rg` 一遍确认）。
- 预期：装了任何联网插件的用户，宿主少 17–20 MB，两个系统都有。

### 2. 休眠插件的界面照样交给窗口（改宿主到窗口的行为，清单不变）

- `Clients.declaredFiles` 改成列「启用了的」而不是「已运行的」：休眠插件的界面部分照常交给窗口、往插槽里注册，界面第一次调它自己的宿主部分（`ctx.host.call`）时经已有的 `client` 条件唤醒，调用等到宿主跑起来再返回。
- 界面订阅宿主的话题（`ctx.host.on`）**不唤醒**：订阅只是「有就收」，不然界面一挂载就会把宿主叫醒，等于没省。插件要「一显示就有数据」，就在挂载时调一次方法拿当前值，这会唤醒，是诚实的。
- 对已经写了按需启动的第三方插件是放宽：它们的界面会比以前早出现，不会消失。`window:<窗口>` 条件保留，意思变成「这个窗口连上时就启动宿主部分」，作者文档里改一句。
- 岛插槽、设置分节、命令视图都是界面部分在窗口里注册的，和宿主是否休眠无关；插件页的状态行继续显示「还没用到，没有加载」。

### 3. 给官方插件和内置插件写上激活条件

**官方插件**（各自的 `package.json`，按 `fuyu-official-plugin` 流程改，版本号加一，自动上架）。看宿主部分在 `apply` 里有没有定时器、事件监听或联网：

| 可以按需 | 条件 | 理由 |
|---|---|---|
| window-snap（0.1.1）、bookmarks（0.1.1） | `command:<它的各个命令>` | 宿主只在快捷键、命令面板触发时干活。清单里写的命令连同快捷键在插件休眠时也照样列出、照样生效，按下才唤醒 |
| settings-spotlight | 不用改 | 没有宿主部分 |
| selection-ask、teleprompter | 等下一个浮屿版本发出后再写 `command:` | 它们有岛上页面。0.3.17 已认 `activation`，但休眠插件的界面要到第 2 项才交给窗口，在 0.3.17 上页面会一直藏到命令触发；`engines.fuyu` 也不能先提到还没发的版本（`plugin-cli check` 拦）。等 0.3.18 发出、`plugin-cli` 认得它，再写条件并把 `engines.fuyu` 提到 0.3.18。selection-ask 已在 E122.15 写好条件，`engines.fuyu` 是 `>=0.3.18-beta.1`，它还用了 `ctx.lifecycle`，在 0.3.17 上启动会失败 |

| 暂时不能按需 | 缺什么 |
|---|---|
| launcher、file-search、calculator（往 `search.sources` 注册）、ecdict（`translator.engines`）、image-host（`screenshot.actions`） | 它们往别的插件提供的扩展点里注册，得先跑起来才会被搜索、翻译、截图用到，`service:` 只认自己提供的服务，叫不醒它们。第 6 项加了 `extends:<服务>`（`extends:search/v1`、`extends:translator/v1`、`extends:screenshot.actions/v1`），机制已在宿主里；但 0.3.17 认不出这个条件、会拒收清单，`engines.fuyu` 又不能先提到没发的版本，所以和 selection-ask、teleprompter 一起等下个版本发出后再改。E122.15 已给这五个写上 `extends:`，`engines.fuyu` 是 `>=0.3.18-beta.1`：0.3.18-beta.1 发出前 `check` 会报 `engines`，**新版本要等它发出后再上架** |

| 留在启动时 | 理由 |
|---|---|
| weather、world-clock、stock、system-monitor、now-playing、countdown、off-work-countdown、todo-ring | 岛上卡片一显示就要数据；天气还有到点的雨、预警提醒 |
| alarm、pomodoro、health-reminders、todo-digest、github-issues | 到点提醒、定时拉取，不能等人去点 |
| antigravity-approval、mobile-bridge、external-storage | 监听外部事件或常驻连接 |

**内置插件**（`builtins.json` 每项加可选的 `activation`，格式号不变，`readBuiltins` 照第三方清单的规则校验，`builtinEntries` 传进 `SOURCE`）。29 个打包后合计只占约 4–7 MB，这一步省得不多，主要省启动时的 CPU。先只动宿主部分没有后台活、只提供服务的：

| 内置插件 | 条件 |
|---|---|
| `file-shelf` | `service:file-shelf/v1`：宿主只转发 Rust 调用 |

落地时逐个看过：`actions`（定时动作、用户配的快捷键）、`search`、`ask`、`text-actions`（`apply` 里注册带快捷键的打开命令；`search` 还提供 `search.sources` 扩展点）休眠时快捷键会失灵，留在启动时。`device-use` 的 `apply` 是空的，不用改。

`updater`（必需）、`device-events`、`agents`、`messages`、`clipboard`、`media` 这些有监听、轮询或不可替换服务的，一律留在启动时。`theme-market` 启动时要把主题推给窗口，也留着。

### 4. 空闲卸载（新的清单字段，插件自愿开）

先说清楚能省什么：**Node 卸不掉已经 `import` 的模块**，代码记录永远留在模块缓存里；V8 本来就会把很久没跑的函数的字节码回收掉（bytecode flushing，默认开）。所以卸载一个插件，省下的只是它自己在堆上的状态（缓存、索引、连接），一般插件不到 1 MB，launcher、file-search 这类建索引的可能多些。代价是状态要重建、下次调用要等重新 `apply`。VS Code 也只做按需激活，不卸载扩展。

所以只做成**插件自愿开启**的选项，默认谁都不卸：

- 清单加 `fuyu.idleUnload`：`"<n>m"`，5–1440 分钟。只对写了按需启动（`activation` 里没有 `startup`）的插件生效，没写或含 `startup` 时 `plugin-cli check` 告警、宿主忽略。
- **什么算「被调用」**：它提供的服务被调用、它的命令被执行、窗口调它的方法、它订阅的事件被派发进来。宿主在这几处已有的入口记最后一次时间（`Services.invoke`、`Commands.run`、`Clients.call`、`Activation.forEvent`）。
- **什么时候不卸**：有正在运行的插件 `inject` 它提供的服务；有窗口订阅着它的话题；它有还没结束的服务调用或命令；它自己的受管定时器还在跑（有定时器说明它在干活，不该写 `idleUnload`，插件页标出来）。
- **卸载做什么**：停用 Cordis 条目（`entry.update` 关掉），内核登记过的副作用（服务、监听、定时器、客户端方法、插槽项）全部按现有的停用路径撤掉，状态回到 `dormant`，加 `unloadedAt`；`activatedBy` 清掉。之后的唤醒和第一次一样。重新加载用同一个地址，不会在模块缓存里多一份代码（只有更新插件才换地址）。
- **状态**：存储里的不受影响。模块不会被卸掉，模块顶层变量里的东西卸载后还在（实测，`idle-unload.test.mjs`），所以能省的只有 `apply` 里建的缓存和索引；作者文档写明「要随卸载释放的东西建在 `apply` 里」。
- 界面部分不卸：窗口里的插槽项照常显示，下次调用时宿主再唤醒。
- 第一批没有现成能开的官方插件：最该开的 launcher、file-search 要等上面的扩展点唤醒条件。这一步先做机制和测试，等有插件用上再量；量出来单个省不到 1 MB 就不推荐作者开。

## 契约变化

| 变化 | 性质 | 怎么提交 |
|---|---|---|
| 宿主 `fetch` 换实现 | 内部，插件看到的 `fetch` 接口不变 | 单独一个提交 |
| 休眠插件的界面也交给窗口 | 宿主到窗口的行为；对写了 `activation` 的插件是放宽 | 单独一个提交，同时改 [v3-package.md](v3-package.md) 和 `docs/plugins/` 里 `activation` 的说明，告诉会话 `plugin-authors` |
| `builtins.json` 的 `activation` | 内部格式，可选字段，格式号不变 | 和内置插件的改动一起 |
| 清单 `fuyu.idleUnload` | 公共定义 | 照 [kernel-plan.md](kernel-plan.md)「和别的线的接口」：定义（`plugin-manifest` 校验、`v3-package.md` 表）单独先提交，提交号发给 `plugin-authors`，再做宿主 |

旧插件一律不变：没写 `activation` 的照旧启动时加载，没写 `idleUnload` 的永不卸载。Rust 一侧（`src/desktop/tauri/src/plugin_kernel`）不用改：激活和卸载都在宿主里，Rust 只看宿主进程整体。

## 怎么验

- 测试：`fetch` 直连分支的重定向、中止、流式响应体、`HEAD` / 204 无体、和代理分支同一组用例；休眠插件的界面在 `declared` 里、界面调用唤醒、订阅不唤醒；`builtins.json` 的 `activation` 校验和休眠；`idleUnload` 到时卸载、有人 `inject` / 有订阅 / 有定时器时不卸、卸载后再调用能唤醒、保证清单（`guarantees*.test.mjs`）不变。
- 量：同上面的脚本，每一项做完量一次「内置 + 4 个官方插件」和「内置 + 13 个官方插件」，再用正式构建在两台真机上各量一次收起闲置时的宿主内存，数字写进 [measurements.md](v3-progress/measurements.md)。目标：Mac 4 个官方插件从 60 MB 降到 40 MB 左右。

## 分步

1. `fetch` 换实现 + 测试 + 量（做了又撤回，见上）。
2. 休眠插件的界面也交给窗口 + 文档 + 告诉 `plugin-authors`。
3. 内置插件的 `activation` + 量。
4. 官方插件写 `activation`（按 `fuyu-official-plugin` 流程，版本号加一）。
5. `idleUnload`：定义先提交，再做宿主。
6. 扩展点唤醒条件 `extends:<服务>`：定义先提交，再做宿主。
7. 下个浮屿版本发出后（另起任务）：selection-ask、teleprompter 写 `command:`，launcher、file-search、calculator、ecdict、image-host 写 `extends:`，`engines.fuyu` 提到那个版本；launcher、file-search 再试开 `idleUnload` 并量。

六步都在这个会话里做，各自一个提交；5、6 是公共定义，定义先单独提交。

## 要你定的

- 先做 1–3 看数字再说 4–6，还是一次排满？（我建议先 1–3：1 一项就占了大头）
- 空闲卸载做成插件自愿开（本方案）还是你想要宿主对所有按需插件默认卸？后者省得多一点，但第三方插件把状态放模块顶层的会出 bug。
