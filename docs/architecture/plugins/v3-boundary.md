# 插件平台第 3 版：跨进程的边界规则和协议

方案「从 rutis 借鉴的」里的「跨进程的边界规则」（[方案](v3-everything-plugin.md)）。第 3 版有三个进程边界：Rust 和宿主、宿主和各窗口、窗口和 Rust。这一页是它们共同遵守的规则，以及 Rust 和宿主、宿主和窗口之间的协议。

## 规则

| # | 规则 | 为什么 |
|---|---|---|
| 1 | **过边界的只能是能序列化成 JSON 的值**。函数、类实例、React 元素、`Error` 对象都不过边界；错误转成 `{ code, message, data }` | 两边是不同的进程，没有共享的堆 |
| 2 | **每条消息都能单独看懂**：带上下文需要的全部信息，不依赖「对方应该记得」 | 任何一边都可能重启，重启后对方的记忆就没了 |
| 3 | **对方一走，等它的调用立刻带着原因失败**，错误码 `peer-gone`，不等超时 | 等超时会把一次崩溃变成一串几秒的卡顿；第 0 阶段的 rutis 小样就是这样做的 |
| 4 | **每个调用都有超时**，超时报 `timeout` 并写明方法名和等了多久 | 卡死的对方不会自己说话 |
| 5 | **同步等待不能跨进程成环**：A 等 B 的回答时，B 不能反过来同步等 A | 两边都在等，就是死锁；Rust 的心跳会把宿主当成卡死重启 |
| 6 | **做不到的事明确报错，不悄悄降级**：方法不存在（`-32601`）、参数不对、对方没就绪，都要返回错误 | 静默失败是第 0 阶段最难查的问题（插件不加载也不报错） |
| 7 | **状态不能只放在宿主的内存里**：宿主随时可能被重启，需要留下来的东西写到 Rust 一侧或文件里 | 宿主崩溃或卡死后会被换掉，内存里的东西全丢 |
| 8 | **宿主的标准输出只给协议用**：插件和内核打印的东西一律到标准错误 | 一行不是 JSON 的输出就会让对方读错 |
| 9 | **协议有版本号**：宿主在 `ready` 里报 `protocol`，不兼容的改动升版本，两边都认识的才继续 | 宿主和 Rust 以后会分开更新（决定 16 之后 Node 是用户电脑上的） |

## Rust 和宿主之间（协议 2）

标准输入输出上的 JSON-RPC 2.0，一行一条消息（UTF-8，`\n` 结尾）。Rust 写宿主的标准输入、读它的标准输出；宿主的标准错误由 Rust 逐行转发到日志。实现：Rust 一侧在 `src/desktop/tauri/crates/plugin-base`（`rpc.rs`、`serve.rs`、`registry.rs`、`supervisor.rs`），宿主一侧在 `packages/plugin-base/src/host`（`rpc.mjs`、`rust.mjs`、`main.mjs`）。

协议 2（2026-11-15 起，E36.3.3）在协议 1 上加了：宿主调 Rust 的方法、Rust 推事件给宿主、流式片段和取消。Rust 只认 2：`ready` 里的 `protocol` 不是 2 或没写，这次启动算失败，原因写明双方的版本（「the plugin host speaks protocol X, but Fuyu only speaks protocol 2」），照常按退避重启。

### 宿主发给 Rust 的通知

| 方法 | 参数 | 什么时候 |
|---|---|---|
| `ready` | `{ protocol, pid, node, plugins, safe, windows: { port, token } }`，`protocol` 是 `2`，`plugins` 是每个插件的状态，`safe` 是安全模式（`null`、`third-party`、`foundation` 或 `minimal`），`windows` 是给窗口连的本机 WebSocket（见下一节） | 内核和配置里的插件都加载完（成功或失败都算）。共用官方 Worker 里的插件不等（D267）：`plugins` 里可能还是 `loading`，启动好后照常推 `plugins`、`clients` 和服务变化；这段时间调它的命令回 `not-ready` |
| `starting` | `{ step }`，`step` 是阶段名（`loader`、`plugins`、`kernel`、`applied`） | `ready` 之前每过一个启动阶段发一次，到了新的阶段才算有进展，同一阶段重复发不算；Rust 只拿它判断启动进展（见下面「启动」），不转给别处；`ready` 之后发的丢掉。2026-12-22 起，D262、D275 |
| `log` | `{ at, type, name, text }`，只有 `error` 和 `warn` | 内核记了错误或警告，例如插件启动失败 |
| `fatal` | `{ message }` | 内核本身起不来；发完宿主以退出码 1 退出 |
| `clients` | `{ paths, roots }`：`paths` 是去重后的界面文件路径（和窗口拿到的 `clients` 列表里的 `path` 相同）；`roots` 是 `[{ prefix, dir }]`，`paths` 里用到的每个 `dev/<id>` 前缀对应的开发文件夹（宿主解析好的绝对路径，2026-11-19 起，E63.9） | `ready` 之前一次，之后界面登记每变一次就发一次，每次整份换掉。Rust 的 `fuyu-plugin` 协议按它决定窗口能读哪些文件（见下面的「窗口能读的文件」）。宿主重启、退出时 Rust 清空。2026-11-15 起，E36.3.22 |
| `cancel` | `{ id }` | 宿主不再等它发出的第 `id` 个调用（插件停用、宿主这边超时）。还没开始的不跑；正在跑的处理函数用 `call.cancelled()` 能看到，结果丢掉、不回答 |

### Rust 发给宿主的请求

| 方法 | 参数 | 回答 |
|---|---|---|
| `ping` | 任意 | `{ at, echo }`。Rust 定时发，什么时候算卡死见下面「宿主的生命周期」 |
| `status` | 无 | 每个插件的状态，格式见下面「插件状态」 |
| `stop` | 无 | `true`，然后停掉所有插件（每个清理都执行）再退出 |
| `bisect` | `{ off: [插件 id…] }` | `{ off, unknown }`：整份换掉二分排查的停用名单（见下面「二分排查」），`unknown` 是名单里现在没有对应插件的 id。名单里有不是第三方的插件时报 `not-third-party`（`data` 是 `{ refused: [{ id, kind }] }`，`kind` 是 `essential`、`builtin` 或 `internal`），什么都不改；`off` 不是非空字符串的数组时报 `bad-params`；宿主还没加载完插件时报 `not-ready`。2026-11-15 起，E36.3.10 |
| `peer.issue` | `{ plugin?: string, transport?: "ws" \| "rpc" }` 或无 | `{ port, proxyPort, token, plugin? }`：给受限宿主用的一次性令牌、主宿主窗口端口和本机受控网络网关端口（2026-12-03 起，E88.3.3；2026-12-13 起 E122.16 支持按单个受限插件 `plugin` 签发独立绑定令牌，且受限进程完全移除 `--allow-net`，改经 `--peer-rpc` 标准输入输出由 Rust 转发 `peer.rpc` / `peer.net` / `peer.push`，所有外发网络请求统一由主宿主的 `ControlledNetGateway` 按 `fuyu.network` 做域名级默认拒绝拦截；不传 `plugin` 时兼容测试全受限作用域）。带 `--tier main` 的主宿主在 `ready` 里多报 `restricted` 和 `proxyPort`，名单变了发通知 `restricted`：`{ plugins: [插件 id…] }`，Rust 据此按插件启停受限进程。只有带 `--tier main` 启动的主宿主回答，否则报 `forbidden`；对同一作用域再要一次会作废该作用域的上一个令牌并断开对应连接 |
| `peer.rpc` / `peer.net` | `{ token, ... }` | Rust 代零 `--allow-net` 受限子进程向主宿主转发的受限调用（`peer.state`、`peer.result`、`service.call`、`service.on`、`service.off`）与受控出站 HTTP/HTTPS 请求；主宿主核验 `token` 绑定的受限插件身份并在 `ControlledNetGateway` 中逐跳校验 `fuyu.network` 规则 |
| `peer.down` | `{ plugin?: string, reason: string }` | `true`：Rust 向主宿主报告某个受限进程（或整组受限宿主）启动/运行失败原因，主宿主在下次重连就绪前仅将对应受限插件标为 `failed` |
| `window.issue` | `{ plugin: string, windowId: string }` 或 `{ window: "desktop", windowId: string }` | `{ port, token }`：给一个插件窗口、或一个桌面组件窗口的绑定令牌（D265）。Rust 按窗口 label 从自己的窗口表查出插件和窗口 id 再来要；同一个窗口重连拿到同一个令牌，窗口断开满 60 秒后作废。参数不对报 `bad-params`；插件窗口的插件不在 `running` 或 `loading`（停用、卸载、失败、还没启动、收回信任后）报 `not-ready` |
| `isolated.issue` | `{ plugin: string }` | `{ port, proxyPort, token, plugin }`：给声明了 `fuyu.isolation: "process"` 的第三方插件签发单插件绑定令牌（2026-12-13 起，E122.16）。主宿主在 `ready` 里多报 `isolated`，运行中按需唤醒或卸载变化时发通知 `isolated`：`{ plugins: [插件 id…] }`，Rust 的 `plugin_kernel/isolated.rs` 据此按需启停 `--tier process --plugin <id> --peer-rpc --max-old-space-size=192` 独立子进程 |
| `isolated.rpc` / `isolated.net` | `{ token, ... }` | Rust 代 `isolation: "process"` 独立子进程向主宿主转发服务/状态/命令调用（`isolated.hello`、`isolated.state`、`isolated.result`、`isolated.provide`、`service.call`、`rpc.call` 等）与经 `ControlledNetGateway` 校验 `fuyu.network` 的出站网络请求 |
| `isolated.down` | `{ plugin: string, kind: "hang" \| "oom" \| "crash" \| "overloaded", reason: string }` | `true`：Rust 监测到某个 `isolation: "process"` 子进程心跳卡死、堆超限或异常退出后通知主宿主，主宿主仅将该插件标为 `auto-disabled`（`paused-hang` / `paused-oom`）并向用户推送一次隔离停用提示，不重启主宿主 |

宿主回答的错误码：JSON-RPC 自己的是数字（`-32601` 没有这个方法，`-32000` 其余），宿主自己抛的 `RpcError` 原样带字符串码（上面的 `not-third-party` 这些）。

### Rust 发给宿主的通知

| 方法 | 参数 | 说明 |
|---|---|---|
| `event` | `{ name, data }` | Rust 推给宿主的事件（`Supervisor::emit`）。插件用 `ctx.rust.on(名字, 监听器)` 收；监听器记在宿主的 Rust 桥（`rust.mjs` 的 `RustBridge`）自己的表里，只交给经 `ctx.rust.on` 登记的监听器，不发到公共事件总线，`ctx.on("rust:…")` 收不到。登记是插件 ctx 上的一个 `ctx.effect`，插件停用时自动撤掉；监听器的耗时、出错和个数照常算进这个插件的 `cpuMs`、`errors`、`listeners`。宿主没在跑时 `emit` 返回 `peer-gone` |
| `progress` | `{ id, data }` | 宿主发出的第 `id` 个调用的流式片段（见下面「流式」） |

现在 Rust 推的事件（Rust 侧经 `plugin_kernel::emit_to_host`，宿主没就绪时直接丢掉）：

| 事件名 | `data` | 谁收 |
|---|---|---|
| `media.changed` | `{ kind: "track" \| "playback", at, sessionId }`，和窗口事件 `media-session-changed` 同一份 | 内置插件 `music`：合并、去重后读一次 `media.nowPlaying`，经 `media/v1` 的 `changed` 转给插件（E72） |
| `agents.changed` | `{}` | 内置插件 `agents`：有人订阅 `agents/v1` 的 `changed` 时经 `agents.watch`（`{ watching, seq }`，`seq` 在宿主进程里只增不减，Rust 丢掉同一连接上不比已处理的大的请求，所以先发后到的「开」盖不过后发先到的「关」）开启按需监听，合并、去重后读一次 `agents.sessions`，经 `agents/v1` 的 `changed` 转给插件（#1579） |

### 宿主发给 Rust 的请求

宿主里的插件用 `ctx.rust.call(方法, 参数, { timeoutMs?, onProgress? })`（`Context` 上的 `rust`，类型 `RustApi`）。方法名是点分的小驼峰（`app.version`），参数是一个 JSON 值，没有就是 `null`。

**只有 `kind: "essential"` 的内核模块能用 `ctx.rust`**（E36.3.18 初版限 `source === "builtin"`；2026-12-20 起 E125.7 收口）：`call` 和 `on` 先沿插件上下文找到宿主加载项，查宿主在 `loader/entry-init` 时记下的身份快照（`{ id, kind, source }`），再核对当前调用栈的插件身份（`currentPlugin()`），仅放行 `source === "builtin"` 且 `kind === "essential"` 的内核模块（阶段 3 尚未拆完的存量内置模块由 `rust.mjs` 的 `LEGACY_BUILTIN_RUST_CALLERS` 与 `scripts/check/ctx-rust-allowlist.json` 做只减不增过渡白名单，`pnpm check:ctx-rust` 禁止新增调用文件、使用 `.rust` 别名或 `Reflect.get(..., "rust")`、或在白名单文件内新增调用）。未在过渡白名单内的内置插件、官方市场插件（`@fuyu/*`、`@fuyu/base-*`）、第三方市场/手动安装/开发文件夹插件、`plugins.yml` 直接写模块的插件，以及不属于任何加载项的代码，一律回 `forbidden`（`data` 是 `{ plugin, source }`），统一经版本化服务使用底层能力。Rust 的事件也只交给 `ctx.rust.on` 的监听器（见上表 `event`），普通插件用 `ctx.on("rust:…")` 听不到：系统事件经服务、按权限分发；内置功能要收内核的变动通知，走内部服务 `kernel.notices/v1`；存量内置功能要新调一个 Rust 方法，也由 `plugin-kernel` 提供一个窄的内部服务转达，例如计时插件的 `kernel.countdowns/v1`（[v3-services.md](v3-services.md)）。

**主宿主里的这些闸门是防误用，不是安全边界**（2026-12-20 起 E125.7 第三轮；2026-12-20 E125.19 将验签官方包与接缝插件移出主宿主）。默认情况下，所有非内置插件（含验签官方包 `@fuyu/*`、`@fuyu/base-*`，以及清单 `fuyu.inject` 或运行时注入内置接缝的第三方与官方包）均在 Worker 线程或子进程域运行，不再留在主宿主；仅当 `FUYU_PLUGIN_WORKER_POOL=0`（开发排障开关，启用时主宿主显式向日志发出 `warn` 告警）或随安装包固化的同堆白名单 `MAIN_HOST_OFFICIAL_PACKAGES`（当前为空 `[]`）显式放行时，才会有非内置插件与内核共享同一个 V8 堆、全局对象和模块缓存。主宿主保留以下几层纵深防误用闸门：

- 上下文是白名单代理（`plugin-context.mjs`）：只给插件文档公开的成员（`CTX_MEMBERS`、接缝名和接缝访问器、`dataDir`、`services`、`lifecycle`、`rust`、计时器，以及 `on`、`once`、`emit`、`parallel`、`serial`、`bail`、`effect`、`provide`、`inject`、`plugin`、`use`、`get`、`logger`、`reflect.provide`），加上别的非内置插件用 `ctx.provide` 给出的名字，和插件自己 `inject` 里写了的宿主扩展成员（应用扩展用 `installInjectableAccessor` 加的、审核试跑补的接缝桩；内核名单上的名字和带 `/` 的服务名写进 `inject` 也不给）；函数成员包成固定 `this` 的代理再给；`loader`、`registry`、`events`、`fiber`、`runtime`、`set`、`accessor`、`mixin`、`extend`、`isolate`、`intercept` 和所有 symbol 键（`Context.isolate` 等）一律读到 `undefined`，`ctx.get(名字)` 走同一张表。事件名和服务名先要求是原始字符串（事件名也可以是 symbol），`new String(…)`、数组直接回 `forbidden`；`internal/*`、`loader/*`、`plugin-base/*` 事件回 `forbidden`；插件给 `emit` 传的 `this` 对象被丢掉，监听器收到的上下文参数换成同样的代理。
- 身份表、代理缓存和名单查表用模块加载时缓存的原生方法（`primordials.mjs`：`WeakMap`、`WeakSet`、`Map`、`Set`、`String`、`Function.prototype.bind`、`Reflect`、`AsyncLocalStorage` 的方法），插件事后改这些原型不影响判定。
- 模块解析钩子（`import-guard.mjs`，`module.registerHooks`）拦插件包里的代码 `import` / `require` 宿主自己的文件（开发版的 `src/host/`，发布版的宿主打包目录，三个公开入口 `@fuyu/plugin-base`、`fuyu-plugin`、`@fuyu/plugin-base/services` 除外）和 `data:`、`blob:`、`http(s):` 模块，回 `forbidden`。它按「发起导入的文件在不在某个插件包目录里」判断，所以拦不住：插件把文件写到包外再导入、用 `createRequire` 伪造父路径、自己再注册一层模块钩子、`node:vm` 之类。
- 拦不住的还有：改 `Object.prototype` / `Promise.prototype` 等全局原型影响宿主代码、`Context.prototype` 等 cordis 共享类、读写宿主进程能碰的文件和环境，也没有堆配额和死循环看门狗。

因此，同堆白名单代理仅作防误用与开发开关下的纵深防御；对正式运行的官方包与第三方包，隔离分层如下：
- **Worker 双域线程（防误用 + 故障隔离，不是完整安全边界）**：官方域与第三方域分线程不混堆、各自有独立的 V8 Isolate 与老生代堆配额，线程边界只放 `verifyRpcOwnership` 白名单 RPC。`worker-child` 在加载任何插件之前先跑 `worker-lockdown.mjs`（2026-12-21 E125.19 第三轮补全）：
  - `node:inspector` / `inspector/promises`、`node:worker_threads` 和 `internal/*`：静态和动态 `import`、`require`、`createRequire`、`process.getBuiltinModule`、`Module._load` 一律回 `forbidden`；模块对象上的 `Session.prototype.connectToMainThread`、`Worker`、`BroadcastChannel`、`postMessageToThread` 和全局 `BroadcastChannel` 换成抛错，`parentPort` / `workerData` 读到 `null`。插件不能再开嵌套 Worker，也就没有一个不受封锁的新线程去连主线程。
  - `process.binding`、`process._linkedBinding`、`process.dlopen` 抛 `forbidden`（Worker 里不加载原生扩展）。
  - 模块钩子：宿主自己的钩子经 `module-hooks.mjs` 预先取到的原函数注册，装完后 `module.registerHooks` / `module.register` 封死，插件不能再挂一层先于守卫执行的钩子。
  - 宿主内部文件（`src/host/` 下除公开入口外的文件，发布版为宿主打包目录里的块文件）：`import-guard.mjs` 在加载插件前就锁定，只放行「以 `import` 方式、且发起文件本身是宿主代码」的解析；`require` / `createRequire` 解析宿主内部文件一律拒绝，不看传入的父路径。会让 V8 把别的文件名当成发起方的入口也封了：`node:vm` 各入口不收 `USE_MAIN_CONTEXT_DEFAULT_LOADER`、不收宿主文件名，`Module.prototype._compile` 不能以宿主文件名编译别的内容，`Module.prototype.load` / `Module._extensions` 不能直接载入宿主内部文件。
  - 和主宿主的通道（`parentPort`）、共享归因内存只存在 `worker-child` 的私有闭包里，`lockdownWorkerChild()` 只在第一次调用时交出，再调回 `null`。
  - Worker 的启动开关从主进程里只继承 `--(no-)experimental-strip-types`、`--(no-)experimental-transform-types`、`--enable-source-maps`、`--disable-sigusr1`（`worker-slot.mjs` 的 `workerExecArgv`），丢掉 `--expose-internals`、`--inspect*` 等；V8 开关（`--disallow-code-generation-from-strings`、堆大小）本来就对整个进程生效。Rust 侧拉起主宿主、受限子进程和 `isolation: "process"` 独立子进程时均传入 `--disable-sigusr1`（Node 22.14+ / 23.7+），在 macOS/Linux 上阻断 `SIGUSR1` 触发调试端口，在 Windows 上跳过调试信号线程使 `process._debugProcess(pid)` 直接失败；主宿主与独立子进程在 Node 26.9+ 同时带 `--permission-audit`（正式态不给 `--allow-inspector`），从 C++ 层禁用进程内 `V8::Inspector`（仅开发态带鉴权的 `DevConsole` 在启用 `--allow-inspector` 时仍可显式调用 `inspector.open()`）。

  这些都是 JS 层的封堵：同一线程里的插件代码和宿主代码权限相同，Worker 又和主宿主在同一个操作系统进程里（共享文件系统、子进程和网络能力，没有 `--permission`），所以 Worker 域挡的是误用、意外和已知的逃逸写法，加上单插件故障不扩散，**不是对抗恶意代码的完整安全边界**。已知在 JS 层封不死的残余面：
  - `child_process` 仍可用（插件合法需要运行程序，审核标黄人工看）：`SIGUSR1`（macOS / Linux）与 `process._debugProcess(pid)`（Windows）已在 Rust 启动参数经 `--disable-sigusr1` 封死（双端实测无法开启调试端口），但子进程仍可起任意外部程序绕开网络闸门并复用宿主进程权限。
  - 文件：Worker 里的插件和宿主同权限，能读写宿主进程能碰的文件（别的插件的 `data/`、宿主代码目录、用户目录）。
  - 「默认关」这类用户选择也一样挡不住恶意代码：第三方插件给 AI 代理的工具默认关（`local-api` 的 `toolsOn`，只有设置窗口能写），但 Worker 里的插件能直接改 `plugins.yml`，要到不受信任的代码都进子进程才算真的挡住（C327）。
  - 同一个 Worker 槽里的插件共享一个 V8 堆和全局对象：能改内置原型、拿到别的插件交给它的回调；卡死、超内存的归因依赖同线程写入的活动插件编号，恶意代码仍可能设法在别人的作用域里跑代码，把一次故障记到同槽别人头上。
  - 以后 Node 新增的「以任意文件名编译代码」的入口、公开 SDK 入口里若出现按调用方给的说明符做 `import()` 的函数，都会绕过「发起文件是不是宿主代码」的判定，新增时要同步封。
  - 拼接出来的模块名（`import("node:" + 变量)`）市场审核只能标黄「非字面量的动态 import()」，靠运行时封堵兜底。
- **受限子进程（完整进程级安全边界）**：不受信任的代码一律走这里：手动安装且没验签（`source: "manual"` 且没有 `verified: true`）、团队源未审（`unreviewed: true`）的包（`official-option.mjs` 的 `restrictedEntry`），只有用户在插件页显式「信任」（`trusted: true`）后才离开受限进程进第三方 Worker 域。每个受限插件一个子进程，启用 Node `--permission`，只放行本插件包目录只读与本插件 `data/<id>` 读写，零 `--allow-net`、不给 `--allow-worker` / `--allow-child-process` / `--allow-addons` / `--allow-inspector`，构成操作系统进程级的安全边界。开发文件夹（`source: "dev"`）是开发者自己的代码，进第三方 Worker 域。
- **市场静态审核与访问记录**：针对进入 Worker 域的市场包，市场审核（`packages/plugin-review`）将篡改内置原型、导入宿主内部路径或 `data:` / `blob:` / `http(s):` 模块、访问 `node:inspector` / `connectToMainThread`、使用 `node:worker_threads` / `new Worker` / `postMessageToThread`、调用 `process.binding` / `_linkedBinding` / `dlopen`、`module.registerHooks` / `module.register` / `Module._load` / `new Module().load` / `Module.prototype._compile`、`createRequire` 伪造父路径与 `node:vm` 一律标红拦截，运行时配合访问记录（`access`）审计。

Rust 的方法是标了 `#[plugin_base::host_service("<方法>")]` 的领域函数，`Serve::registered()` 读出全部（宏的写法见 [v3-services.md](v3-services.md)「Rust 那条路」，E36.3.4）。现在有：

| 方法 | 参数 | 回答 |
|---|---|---|
| `app.version` | 无 | `{ version, platform }` |
| `app.echo` | `{ value }` | `{ echo: value }` |
| `app.platformSupport` | 无 | `{ os, unsupported, devBuild }`，和 Tauri 命令 `get_platform_support` 同一个函数 |

上表只列宿主自带的 `app.*`，全部方法以 `@fuyu/plugin-services` 的 `RUST_METHODS` 为准；方法和它们参数、回答的 TypeScript 类型由 Rust 生成在同一个包的 `RustMethods`。

Rust 怎么跑：
- 每个请求交给登记的处理函数，在工作线程里跑（默认 4 个线程，排队的最多 256 个，加上正在跑的一共 260 个，再多立刻回 `busy`）。宿主的读线程不跑处理函数，所以心跳不受影响。
- 每个方法有自己的超时（默认 30 秒），从 Rust 收到请求算起，排队的时间也算。超时回 `timeout`，`data` 是 `{ method, timeoutMs }`；之后处理函数的结果丢掉。
- 处理函数 panic 只让这一个调用失败，回 `panic`，`message` 写明方法名和 panic 的内容；工作线程照常接下一个。
- 宿主退出或卡死被换掉时：这一代宿主的调用全部标成取消，排队的不再跑，正在跑的结果丢掉；工作线程跑完手上的就退出，不卡 supervisor。
- 写宿主的标准输入在单独的写线程里排队，宿主卡死、管道写满时只卡这个线程，不拿着锁卡住心跳。
- 边界规则 5：处理函数里不能同步等宿主，在工作线程里调 `Rpc::call` 直接返回 `WouldWait` 错误。

错误一律是 `{ code, message, data? }`，`code` 是字符串，和 [v3-services.md](v3-services.md)「错误」一致（内置插件把 Rust 的方法包成服务时原样传出）：

| `code` | 什么时候 |
|---|---|
| `no-method` | Rust 没有登记这个方法 |
| `bad-params` | 参数不对：不是 JSON 对象，或某个字段的类型不对（`data` 是 `{ method, field }`） |
| `bad-result` | 处理函数的返回值编不成 JSON |
| `timeout` | Rust 一侧超时（见上）；宿主一侧也有超时（默认 120 秒，`timeoutMs` 只能改短），`message` 是「<方法> got no answer in <毫秒> ms」 |
| `busy` | 正在跑和排队的已经满了（见上） |
| `panic` | 处理函数 panic |
| `failed` | 处理函数要的状态 Rust 没给（例如没有 `AppHandle`），或工作线程起不来 |
| `peer-gone` | 宿主一侧：Rust 那头的管道断了，或宿主不是 Rust 拉起的（没有通道） |
| `inactive` | 宿主一侧：发起调用的插件停用了，调用立刻失败，同时给 Rust 发 `cancel` |
| `forbidden` | 宿主一侧：调用的插件不是内置插件（见上），不发给 Rust；`ctx.rust.on` 同样抛这个码 |
| 处理函数自己的码 | 如翻译的 `no-secret`，原样传出 |

### 流式

会分几次给结果的方法，处理函数调 `call.progress(片段)`，Rust 发通知 `progress { id, data }`，最后照常回答。宿主把片段交给 `onProgress`。调用已经取消或回答后不再发 `progress`。形状和 [v3-services.md](v3-services.md)「流式」一致：一个 id、多条片段、最后一个结果。

### 插件状态

`status` 的回答、`ready` 的 `plugins`、给窗口的快照和 `plugins` 事件里，每个插件都是同一个格式（协议 1 里加的字段都是可选的，旧的读法不受影响）：

```
{ id, name, state, kind, source, waitingFor?, error?, reason?, blocked?, undeclared?, unreachableClients?, heldClients?, lastError?, usage }
```

| 字段 | 意思 |
|---|---|
| `state` | `running`、`waiting`（`waitingFor` 列出在等的服务）、`failed`（`error` 是原因）、`disabled`（`plugins.yml` 里关了）、`auto-disabled`（反复出错被宿主停了，`reason` 写明）、`safe-mode`（被安全模式拦下，`reason` 写明）、`bisect`（二分排查这一步把它停了，`blocked` 是 `{ by: "bisect" }`，`reason` 写明）、`dormant`（2026-12-03 起，E88.3.2：清单的 `fuyu.activation` 说要用到时才启动，还没用到；`blocked` 是 `{ by: "activation", conditions: [条件…] }`）、`loading`、`stopped`、`unloading` 之一。按条件启动过的插件多了 `activatedBy`（哪个条件，或 `client`：它自己的界面调了宿主部分）和 `activatedAt` |
| `kind` | `essential`、`builtin`、`third-party`。只由内置插件清单给（2026-11-15 起，E36.3.6，见 [v3-builtins.md](v3-builtins.md)）：清单里的插件取清单写的值，其余插件一律是 `third-party`，`plugins.yml` 条目里写的 `kind` 不算数 |
| `source` | 插件从哪来（2026-11-15 起，E36.3.9）：`builtin`（内置插件清单）、`market`、`manual`（已安装的包）、`dev`（开发文件夹）、`file`（直接写模块的条目），见 [v3-sources.md](v3-sources.md) |
| `blocked` | 清单没通过、包没装这类原因拒绝加载时才有：`{ by, errors }`，`state` 是 `failed`（E36.3.9，见 [v3-sources.md](v3-sources.md)「拒绝加载」） |
| `undeclared` | 插件实际做了、清单里没写的事，键名就是该补的清单字段（`provides`、`client`、`slots`）；都对得上时没有这个字段，只标记不拦（E36.3.9，见 [v3-sources.md](v3-sources.md)「声明和实际」） |
| `unreachableClients` | 清单里写了、但文件不在任何窗口能读的文件夹里的界面（窗口名的数组，例如装好的包被链接到了数据目录外）。这些界面不会登记、窗口也加载不到，设置的插件页显示原因；都能读时没有这个字段（2026-11-19 起，E63.9） |
| `heldClients` | 受限插件（手动安装未验签、团队源未审核，且没被信任）被扣下的界面（窗口名的数组）。这些界面不下发给任何窗口，用户信任后才登记；主宿主算，受限子宿主报上来的状态不覆盖它；没有扣下的时候没有这个字段（D265） |
| `lastError` | `{ at, text }`，这个插件最近一次出错（只在出过错时有） |
| `usage` | `{ cpuMs, calls, applyMs, starts, timers, listeners, services, clients, errors }`，见下 |

`usage` 的每一项：

| 项 | 怎么来的 | 准不准 |
|---|---|---|
| `cpuMs`、`calls` | 经内核登记的回调（`ctx.on` 的监听器、`ctx.setTimeout` / `ctx.setInterval` 的回调、`apply`）每次执行的同步部分计时，累加；嵌套时（一个插件的监听器里发事件、触发另一个插件的监听器）只算各自的那段 | **近似**：用的是墙上时间，不是线程 CPU 时间；`await` 之后的部分、插件自己建的定时器（`setTimeout` 而不是 `ctx.setTimeout`）、`ctx.effect` 里的代码都不算；死循环量不出来（宿主会被 Rust 的心跳判定卡死重启） |
| `applyMs` | 最近一次 `apply` 的耗时；异步的 `apply` 算到它返回的 Promise 落定。还没跑过是 `null` | 准 |
| `starts` | 这次宿主运行以来 `apply` 开始过几次。主宿主靠它认出受限插件在两次上报之间重启过，把上一次运行留下的命令视图清掉 | 准 |
| `timers` | 还活着的受管定时器数 | 准 |
| `listeners` | 它登记的事件监听器数，含 `ctx.rust.on` 的（不含内核的 `internal/` 事件） | 准 |
| `services` | 它提供的服务数 | 准，只数条目本身的 fiber，插件里再用 `ctx.plugin` 建的子插件提供的服务不算 |
| `clients` | 它登记的界面文件数 | 准 |
| `errors` | 这次宿主运行以来记到它名下的错误数：监听器、受管定时器、`apply` 里抛出的，以及按调用栈归到它的未捕获异常和没人接的 Promise 拒绝 | 归不到插件的不算 |

### 反复出错与故障域自动停用

主宿主（`--tier main`）按四域隔离执行插件宿主代码（2026-12-13 起 E122.16；2026-12-20 起 E125.7 明确官方插件分域；2026-12-20 E125.19 将验签官方包与接缝插件迁出主宿主）：主宿主仅运行随安装包分发的内置模块（以及随安装包固化的 `MAIN_HOST_OFFICIAL_PACKAGES` 名单内的验签官方包，当前名单为空 `[]`）；经官方市场已审或手动公钥验签的官方插件（`@fuyu/*`、`@fuyu/base-*`，不含 `source: "dev"`、未审团队源或未验签手动包，除非显式声明 `fuyu.isolation: "process"`）默认合并进入**共用官方 Worker 域**（`WorkerPoolHub` 的 `official` 域，默认单线程共用、上限 64 个官方插件、老生代 `64 MB` / 新生代 `4 MB` 配额与心跳看门狗，无活跃官方宿主插件时占 `0` 个线程，避免拆成多个 Worker 带来约 100 MB 内存开销，同时与第三方插件分线程不混堆）；常规第三方市场插件、开发插件与已信任手动插件（在 `plugins.yml` 或清单里写 `isolation: "main"` 或声明 `fuyu.inject` 内置接缝均留在 Worker，不再进入主宿主）跑在独立的**第三方 `worker_threads` 故障池**（`third-party` 域，默认上限 4 个线程、单线程老生代 `48 MB` / 新生代 `4 MB` 配额、`SharedArrayBuffer` 活跃插件索引归因与事件循环心跳看门狗；纯界面或休眠插件占 `0` 个线程）；声明 `fuyu.isolation: "process"` 的重型插件按需跑在独立子进程；手动安装且未信任（或团队源 `unreviewed`）的插件跑在按插件独立 `--permission`（仅开放本插件包只读与本插件 `data/<id>` 读写，零 `--allow-net`）的受限子进程。服务提供作用域检查（`mayProvide` 与 `provideProxy`）统一读取清单 `fuyu.replaces` 与 `plugins.yml` 中的 `replaces`，不可替换核心服务（`NON_REPLACEABLE_SERVICES`）不受 `replaces` 放行，仅内置模块或 `ESSENTIAL_SERVICE_OWNERS` 中登记的精确验签官方包（即使跑在官方 Worker 域）可提供。退出浮屿时，两个 Worker 域都先收到 `stop`、让插件收尾（例如把没存的写进文件），最多等 1 秒再强行结束；只在整个宿主停止时这样做，崩溃和卡死的 Worker 仍直接结束。

- **内置接缝跨线程桥接与迁移期**（2026-12-13 初版留主宿主；2026-12-20 起 E125.19 改为跨线程桥接）：`search.sources`、`translator.engines`、`screenshot.actions` 等 9 个内置接缝（名单在 `packages/plugin-base/src/app/interfaces.mjs` 里 `kind` 是 `seam` 的条目）在主宿主均基于 `ctx.extensions.define("<接缝>/v1", …)` 实现。
  - Worker 子宿主（`official` 与 `third-party` 域）按主宿主当前活跃的内置扩展点同步挂载接缝桥接器（`remote-seams.mjs`），将旧写法 `ctx.inject(["search.sources"], …)` / `ctx.searchSources.register(…)` 自动转为 `ctx.extensions.contribute("search.sources/v1", …)` 过线程边界；声明或运行时调用内置接缝的插件全部留在各自的 Worker 域内，不再进主宿主，主宿主也忽略任何 `worker.seams` 回迁请求。
  - 旧的 `fuyu.inject` 接缝写法进入迁移期（兼容至 `0.5.0`，开发模式下记 `warn` 提示迁移到 `ctx.extensions.contribute("<接缝>/v1", …)`）。受跨线程纯 JSON 边界约束，兼容桥存在以下已知限制：`clipboard.actions` 不接受同步 `match()` 函数和动态函数型 `label`（需用静态 `{ zh, en }` 与 `surfaces` / `kinds`，传 `match` 会报 `bad-params`）；`translator.engines` 的 `rewrite` 进度回调在桥接层退化为空函数（一次性返回结果）；`screenshot.actions` 的 `disabled()` 仅在注册时求值一次；`search.sources` 的 `sources()` 在子宿主侧返回空数组（`changed(id)` 经限频的修订号 `rev` 联动主宿主刷新缓存）；跨线程调用不透传 `AbortSignal`。
  - 受限子进程（`restricted`）与 `isolation: "process"` 独立进程不挂载旧接缝桥，声明或使用旧接缝时仍留在各自进程，受限宿主状态带 `waitingFor: [接缝名]`、诊断报 `seam-out-of-reach`。
- **换宿主时同一插件只跑一份**（`tier-moves.mjs`）：升级前后该在的宿主不同时，新的一份等旧的一份停完（清理函数跑完，或它的 Worker 已结束）才启动，等的时候 `state` 是 `loading`、`blocked` 是 `{ by: "tier", tier: "main" }`。Worker 里等清理最多 5 秒，槽位排空回收前也先执行槽内插件的清理函数，选槽异步启动线程后二次复核插件当前所属域。`plugins.yml` 里装上、升级或停用一个 Worker 里的插件，池会马上跟着变，不用等别的事件。从独立进程换出来时主宿主只切断它的令牌，进程由 Rust 随后结束，这一段不等。
- **同步死循环、堆内存超限与无主崩溃回收**：插件在 Worker 域或 `isolation: "process"` 子进程中阻塞事件循环超时（`blocked.by: "hang"`，诊断码 `paused-hang`）或超出 V8 堆配额（`blocked.by: "oom"`，诊断码 `paused-oom`；多插件同槽首次撞上堆上限时先将当时活动插件隔离到独立槽复核，确认独占超限后再停用，避免误停同槽无辜插件）时，仅终止该故障线程/子进程并将归因插件标为 `auto-disabled`（归因按宿主实际调度的插件执行上下文栈与跨插件 `ctx.provide` 提供者身份记录，不接受插件自报），自动归还其通过 `fuyu.replaces` 接管的内置服务，将同线程无辜插件自动迁移到新 Worker 恢复运行，并经 `reminders.push` / 岛通知向用户提示一次（同一运行周期去重），主宿主与内置功能全程不断联、不重启。官方域发生无归因崩溃（活动插件索引为 0）时先在单个新槽整组重启；60 秒内再崩就开始拆：可疑的一半单独放一个槽，其余官方插件都在另一个槽（官方域始终不超过 2 个线程），哪个槽崩就把可疑范围缩到它里面的那部分，只剩一个时让它独占一个槽，再崩才停用它，没崩过的插件不会被误停。两个域都有上限：无归因崩溃接连发生（间隔都不到 60 秒）满 12 次还没定位到，就停用当时还可疑的插件，不再无限重启（D267）。拆分期间如果有官方插件被单独认出撞上堆上限，拆分就地结束，只隔离它一个；拆分中途新开的插件和其余插件同时到期。故障消除或稳定满隔离期（默认 15 秒）后自动回收临时槽位、合并回单线程共用官方槽。Worker 线程起不来时宿主不退出，记一条错误日志，隔 1 秒起、每次加倍、最多 60 秒重试。
- **卡住时先分清是谁的问题**（`worker-stall.mjs`）：Worker 连续 4.5 秒没有心跳，并且这段时间它的线程用掉了 2.7 秒以上 CPU，才算死循环，当场停用。没用 CPU 的（在等同步调用，或者机器忙、没排上）等到 18 秒，只重启 Worker、把那个插件放进单独的 Worker，不停用也不提示；10 分钟内第 3 次才按 `hang` 停用。看门狗自己没按时跑的时间不算进去；电源策略报用户闲置（`active: false`）时心跳从 250 毫秒放慢到 1 秒，这几个时限同样放宽 4 倍（D266）。`isolation: "process"` 的插件因为机器太忙被重启时（`isolated.down` 的 `kind: "overloaded"`）不停用，30 秒后再拉起。
- **反复异常停用**：同一个插件 **60 秒内出错 5 次**（`src/host/gate.mjs` 的 `FAULT_LIMIT`），宿主就停用它：撤掉它的全部副作用，状态变成 `auto-disabled`，`reason` 写明次数和最后一个错误。

- **只在这次运行里有效**：不写回 `plugins.yml`（用的是加载器条目上的内存里的拦截，不是条目的 `disabled`），配置文件被改了重读也不会把它放出来；宿主重启（包括 Rust 因崩溃重启它）后照常加载。
- 依赖它提供的服务的插件跟着回到 `waiting`。
- 这是稳定性功能，不是安全措施：恶意插件可以不报错。

### 安全模式

宿主带 `--safe <档>` 启动时，按插件分层 `layerOf`（`essential`、`foundation`、`official`、`third-party`，不依赖 `source === "builtin"`，2026-12-20 起 E125.7）拦下插件，被拦下的状态是 `safe-mode`、`reason` 写明是哪一档：

| 档 | 留下 |
|---|---|
| `third-party` | `essential`、`foundation` 和 `official`（停用全部第三方插件，保留内核、基础插件与官方功能插件） |
| `foundation` | `essential` 和 `foundation`（在停用第三方基础上进一步停用官方业务功能插件，仅保留内核与内置 `layer: "foundation"` / 官方 `@fuyu/base-*` 基础插件） |
| `minimal` | 只有 `essential` |

Rust 每次拉起宿主（包括自动重启）都重新决定带不带 `--safe`、带哪一档（2026-11-15 起 E36.2.11；2026-12-20 起 E125.7 增加 `foundation` 档），依次看：

| 入口 | 档 | 什么时候退出 |
|---|---|---|
| 环境变量 `FUYU_PLUGINS_V3_SAFE`（开发版，值是上面三档之一） | 变量的值 | 去掉变量后重启浮屿。插件页不给「退出安全模式」按钮 |
| 连续 4 次启动失败 | `minimal` | 同下 |
| 连续 3 次启动失败 | `foundation` | 同下 |
| 插件内核启动时按着 Shift | `third-party` | 只管这一次运行；或点插件页的「退出安全模式」 |
| 连续 2 次启动失败 | `third-party` | 宿主在安全模式下连续跑满 60 秒，计数清零，下一次启动照常；或点「退出安全模式」（清零并按正常模式重启宿主） |

- **启动失败**：宿主一次启动没能连续跑满 60 秒（退出、心跳卡死、开始加载插件后连续 60 秒没进展也没发 `ready` 都算；连续 3 次启动都停在同一阶段、最后至少 60 秒只剩 CPU 在动的，从第 3 次起也算，D275；`isolation: "process"` 的插件每次重试都换新进程管理器，这个次数按插件和版本另记，启动成功或换了版本才清零，到第 3 次按出错停用）。不算的：浮屿退出时停掉宿主、浮屿进程自己被杀或崩溃（开发时 `tauri dev` 重编会直接杀进程，插件也不在 Rust 进程里跑）、要求的重启（例如插件页的「退出安全模式」）、找 Node 和下载 Node 的时间（那时还没拉起宿主）；心跳超时时墙上时间比单调时钟多走了 5 秒以上（电脑睡过），也不算；机器太忙、宿主没拿到 CPU（原因里有 `the machine was too busy`）也不算，和插件无关。
- **计数**存在数据目录的 `plugins-v3/safe-mode.json`（`{ failures, updatedAt }`，`updatedAt` 是 Unix 毫秒），下次开岛接着用；跑满 60 秒写回 0。按 Shift 不写文件。
- 环境变量的值不认识时当作没设，宿主照常加载全部插件。
- 窗口用 Tauri 命令 `get_plugin_host_connection` 的 `safeMode`（`{ mode, cause, failures }`，`cause` 是 `variable`、`shift` 或 `failures`；不在安全模式时是 `null`）知道是怎么进入的，`exit_plugin_safe_mode` 退出（返回 `false` 表示是环境变量打开的，没有退出）。

### 二分排查

帮用户找出是哪个第三方插件造成的问题：每一步停掉一部分第三方插件，看问题还在不在（2026-11-15 起，E36.3.10 做地基；挑哪一半、界面和 Tauri 命令是 E36.5.9）。

- **名单在 Rust 一侧**：数据目录的 `plugins-v3/bisect.json`（`src/desktop/tauri/src/plugin_kernel/bisect.rs`），格式 `{ version, startedAt, updatedAt, step, suspects, off }`：`version` 现在是 `1`，两个时间是 Unix 毫秒，`step` 是走到第几步，`suspects` 是还有嫌疑的第三方插件，`off` 是这一步停掉的。文件坏了、`version` 不认识或有空 id，当作没在排查。
- **宿主不记**（边界规则 7）：Rust 每次拉起宿主（包括崩溃后重启）都按文件把 `off` 作为启动参数带上（每个 id 一个 `--bisect=<id>`），名单里的插件从一开始就不加载；宿主就绪后 Rust 再用 `bisect` 请求发一次，补上启动期间文件变了的情况。不写回 `plugins.yml`。
- **换一步**：Rust 先发 `bisect`，宿主收下了才写文件；宿主拒绝（`not-third-party`）时文件不动；宿主没在跑时只写文件，下次启动生效。宿主收到新名单后，新进名单的插件停下（撤掉全部副作用，依赖它的服务的插件回到 `waiting`），离开名单的重新启动。名单清空、文件删掉，排查就结束了。
- **只停第三方插件**：`kind` 是 `third-party` 的才停（内置插件清单之外的都是，见上面「插件状态」）。`bisect` 请求里有内置插件就整个拒绝；启动参数里带了内置插件的 id 不报错，也不生效。
- **和别的拦法叠在一起**时，状态按这个顺序取第一个：`plugins.yml` 的 `disabled` > 清单没通过（`failed`）> `auto-disabled` > `safe-mode` > `bisect`。插件离开二分排查的名单不会放出被别的原因拦下的插件。安全模式两档都停掉全部第三方插件，所以安全模式下名单照收、看不出效果，退出安全模式后按名单生效。

### 开发模式

宿主带 `--dev` 启动时（Node 还要带 `--expose-internals`），在插件目录上挂 Cordis 的热重载：改了插件的源码就换成新代码，同时监听 `plugins.yml`（等于 `--watch`）。正式版两样都不带。

### 宿主的生命周期

| 情况 | 怎么处理 |
|---|---|
| 启动 | Rust 找到 Node（决定 16），带 `--disallow-code-generation-from-strings` 与 `--disable-sigusr1`（Node 22.14+ / 23.7+；Node 26.9+ 正式态另带 `--permission-audit` 且不传 `--allow-inspector`）拉起宿主（宿主自己的参数里有安全模式的 `--safe` 和二分排查的 `--bisect=<id>`，每次拉起都重新决定），放进作业对象（Windows）或自己的进程组（macOS）。等 `ready` 时看宿主有没有进展（D262、D275）：每 6 秒一查，这段时间宿主进程用掉的 CPU 不少于墙上时间的 1%、读过盘、或者到了新的 `starting` 阶段，就算有进展；发过第一个 `starting` 之后**连续 60 秒没进展**才当卡死（计入安全模式）；第一个 `starting`（`loader`）之前没有插件代码跑过，再慢也等满 5 分钟，不计入，宿主自己用掉 60 秒 CPU 还没就绪也当卡死（死循环）。一直有进展、到 5 分钟还没就绪的按机器太忙处理（原因写明 `the machine was too busy`，不计入安全模式）。原因末尾带 `[host CPU … ms in … s, N reads（Mac 上是 N bytes read）, last step …, no progress for … s, not loading for … s]`。启动阶段不跑判忙探针。界面：设置里的插件页、插件设置和插件市场在第一次连上宿主之前只显示正在读取，满 30 秒改成「插件正在启动，比平时慢」，不报断线 |
| 心跳 | 就绪后每 2 秒一次 `ping`，单次 3 秒没回答记一次超时，连续 3 次当卡死；中间收到宿主的任何消息（包括迟到的回答）就清零，它只是慢。每次超时量一下同优先级的线程被抢走多少 CPU（`patience.rs` 的 `slowdown`，空转最长 250 毫秒），机器忙时这次只按比例记；宿主没回答期间自己用掉 9 秒 CPU 也当卡死（真死循环），一直没拿到 CPU 的最多等 5 分钟，原因写明 `the machine was too busy`。等待或 `ping` 期间单调时钟或墙上时间比预期多走 5 秒以上（电脑睡过）不计数，并再宽限一次（D198） |
| 退出或卡死 | 杀掉整个进程组，按退避重启：第一次立刻，之后 0.25、0.5、1 秒……最长 30 秒；连续正常运行满 60 秒后重新从「立刻」算。没就绪和心跳超时另记一份：第一次立刻，之后 5、10、20、40、80、160 秒，最长 5 分钟（D262 前是 60 秒），连续运行满 10 分钟才重新算，免得重新加载插件把忙的机器压得更忙 |
| 浮屿退出 | Rust 发 `stop`，最多等 2 秒再杀。宿主读到标准输入关闭时也会自己停掉插件退出，作业对象 / 进程组兜底宿主卡死的情况 |

## 宿主和窗口之间（协议 1）

宿主在 `127.0.0.1` 上开一个系统分配端口的 WebSocket，只给浮屿自己的窗口连。实现：宿主一侧 `packages/plugin-base/src/host/sockets.mjs`，窗口一侧 `packages/plugin-base/src/client/connection.mjs`，常量在 `src/protocol.mjs`。

### 谁能连

| 关卡 | 做法 |
|---|---|
| 地址 | 只监听回环地址 |
| 令牌 | 宿主每次启动用 `crypto.randomBytes(32)` 生成，只经它和 Rust 之间的私有管道（`ready` 通知）交出去，不写文件、不进命令行参数和环境变量、不进日志。窗口用 Tauri 命令 `get_plugin_host_connection` 向 Rust 要（宿主就绪前返回空，窗口过一会儿再要） |
| 插件窗口 | label 为 `plugin-window-*` 的窗口调 `get_plugin_host_connection` 拿不到主令牌：`token` 是 `window.issue` 给的绑定令牌，`safeMode`、`node` 恒为 `null`；查不到窗口属于谁或宿主没答应时 `token` 是 `null`，窗口过一会儿再要。宿主按令牌认定它是「哪个插件的插件窗口」，`hello` 里的 `window` 不是 `plugin-window` 就以 `4401` 关掉。它的 `snapshot` 只有自己和往自己的插槽里放东西的插件（`plugins` 只带 `id`、`state`、`displayName`、`icon`，`host` 是 `null`），每个界面条目的 `token` 也绑定这个窗口；相关界面变了，或者这些插件的状态、名字、图标变了，宿主主动推一份新的 `snapshot`（只有占用数字变了不推）。`window.issue` 只答应 `running`、`loading` 而且受信任的插件，别的回 `not-ready`。插件被关掉、自动停用、因安全模式或二分排查没开、被删掉或不再受信任时，已经连着的插件窗口收到最后一份 `snapshot` 后以 `4401` 断开，令牌作废；正在重来（`loading`、`waiting`、`unloading`、`stopped`）、失败和闲置卸载（`dormant`）的不在这里断，窗口关不关由下面两节的规则定。两种判断都在 `plugin-window-calls.mjs` 的 `windowAccess`。能调的只有 `plugin.call`（自己的）、服务、`island.*` / `settings.setup`、`client.wake` 和 `devlog.write`（只对快照里的插件），服务看到的调用方带 `plugin`，所以只认浮屿窗口的方法都回 `forbidden`（D265） |
| 桌面组件窗口 | label 为 `desktop-widgets`、`desktop-widgets-*` 的窗口也拿不到主令牌：`token` 绑定 `desktop` 窗口和这个 label，`safeMode`、`node` 恒为 `null`，`hello` 里的 `window` 不是 `desktop` 就以 `4401` 关掉。`snapshot` 只有能往桌面放组件的插件，条目的 `token` 绑定这个窗口。外壳自己能调的只有内置组件用到的服务方法（名单在 `packages/plugin-base/src/app/desktopShell.mjs` 的 `WIDGET_SERVICES`，内置组件新用到一个方法时要加进去，回归页 `tests/regression/timer/desktop-widgets-services.tsx` 把全部内置组件摆上桌面点一遍，用到名单外的方法就挂）、`plugin.call` 的 `desktop-widgets` / `syncSlotOwners`，以及对快照里的插件调 `client.wake`、`devlog.write`、`settings.setup`、`island.open` / `openBuiltin` / `collapse`；别的回 `forbidden`。服务看到的 `caller` 是 `{ window: "desktop", limited: true }`，不算用户发起：从桌面点一个高风险动作，每次都在岛上确认 |
| 拿主令牌的窗口 | 名单在 `src/desktop/tauri/src/plugin_kernel/window_ipc.rs` 的 `takes_main_token`：`main`、`side-left`、`side-right`、`settings`、`onboarding`、`clipboard`、`translation`、`screenshot-<数字>`。名单外的 label 一律 `token: null`；新窗口要连宿主时先想清楚能不能用绑定令牌，再决定加不加 |
| 来源 | 握手时核对 `Origin` 头，不在名单里的直接回 HTTP 403，不升级成 WebSocket。名单由 Rust 用 `--origin` 传给宿主：`tauri://localhost`（macOS）、`http://tauri.localhost`、`https://tauri.localhost`（Windows），开发版再加 `devUrl` 的来源（`http://localhost:1420`）。不传时宿主用前三个 |
| 打招呼 | 连上后 2 秒内要发 `hello`，带令牌和协议版本；令牌用定长比较 |

关闭码：`4401` 令牌不对、`4403` 来源不对（实际在握手时就被 403 拒了）、`4408` 没打招呼或第一条不是 `hello`、`4426` 协议版本不对（窗口收到后不再重连）、`4000` 宿主在停止。

### 消息

全部是 JSON 文本帧，单条最大 16 MB；二进制帧会被关掉连接。

| 方向 | 消息 | 说明 |
|---|---|---|
| 窗口 → 宿主 | `{ type: "hello", token, protocol, window }` | 第一条。`window` 是窗口的 label |
| 宿主 → 窗口 | `{ type: "welcome", protocol, seq, snapshot }` | 回答 `hello`。`snapshot` 是当前的全部状态（现在是 `{ plugins, clients, services, host }`，`services` 是当前在提供的服务 `{ name, plugin, methods, events }[]`，`host` 是 `{ pid, node, startedAt, safe, dev, rssBytes, heapUsedBytes, cpuMs }`，宿主进程自己的内存和累计 CPU），`seq` 是最后一个事件的序号 |
| 宿主 → 窗口 | `{ type: "event", seq, name, data }` | 增量。`seq` 每个事件加 1，所有窗口共用一个序列。现在有 `plugins`（插件状态变了，带完整的列表）、`clients`（插件登记的界面文件变了，带完整的列表：`{ id, plugin, window, path, version }`）、`plugin`（插件的宿主部分推给它窗口部分的消息：`{ plugin, topic, data }`）、`services`（在提供的服务变了，带完整的列表）和 `service`（服务的事件：`{ service, event, data }`，见下面「服务」）；`island.request`（`{ id, action: "open" \| "collapse", plugin, page? }`，要岛打开或收起这个插件的页面，只有岛窗口接，做完用 `island.result` 回答，E60.16；2026-11-19 起（E76）还有 `{ id, action: "notify", plugin, notice }`，把宿主里 `messages/v1` 的通知交给岛显示，回答 `true` / `false`，即插件拿到的 `shown`） |
| 窗口 → 宿主 | `{ type: "snapshot" }` | 窗口发现序号跳了（中间丢了事件），要一份新的快照，不带着缺口往下走 |
| 宿主 → 窗口 | `{ type: "snapshot", seq, snapshot }` | 回答上一条 |
| 窗口 → 宿主 | `{ type: "call", id, method, params }` | 调用。现在有 `status`，和 `plugin.call`（`params` 是 `{ plugin, method, params }`，转给那个插件用 `ctx.clients.handle` 登记的方法，回答它的返回值；没登记的回 `no-method`），以及服务的 `service.call`、`service.on`、`service.off`（见下面「服务」）。2026-11-19 起（E60.16）还有 `island.open`（`{ plugin, page? }`）和 `island.collapse`（`{ plugin }`）：岛以外的窗口里的插件代码调 `ctx.island` 时经它们转给岛窗口，宿主发 `island.request` 后等岛回答，10 秒没回答回 `timeout`，岛窗口没连上回 `not-ready`；`island.result`（`{ id, value }` 或 `{ id, error: { code, message } }`）只有岛窗口能调，回答 `island.request`；`island.noticeAction`（`{ pluginId, action }`，E76）也只有岛窗口能调，用户点了宿主转来的通知上的按钮时发，宿主的 `messages/v1` 提供方据此发 `action` 事件；2026-12-03 起（E88.3.1）还有 `access`（`{ plugin }`，带插件令牌的连接不能调），回答这个插件的访问记录 `{ plugin, version, since, previousVersion, recording, kinds, dropped }`，格式见 [kernel-plan.md](kernel-plan.md)「E88.3.1 访问记录」，设置窗口的插件详情用它；2026-12-04 起（E92.3）还有 `diag`（`{ plugin? }`，带插件令牌的连接不能调），回答这个插件的诊断 `{ id, state, problems, uses, usedBy }`（不给 `plugin` 时回答全部插件），`problems` 每条 `{ code, level, …参数 }`，编号表在 `@fuyu/plugin-base/diagnosis`，设置窗口插件详情的「诊断」页用它；2026-12-03 起（E88.3.3）受限宿主用 `peer.issue` 拿到的令牌、`Origin: fuyu-plugin-host://restricted`、`window: "peer"` 连进来，只能调 `peer.state`（`{ plugins }`，报受限插件的状态）、`peer.result`（`{ id, value }` 或 `{ id, error }`，回答主宿主发来的事件 `peer.request`：`{ id, kind: "plugin.call" | "command.run" | "access", plugin, … }`，只发给这条连接）和代受限插件调的 `service.call` / `service.on` / `service.off`（都带 `plugin`；`service.call`、`service.on` 的 `plugin` 必须是受限插件，否则 `forbidden`，还要过和主宿主插件一样的 `fuyu.experimental` 检查；订阅按「peer + 插件」分开记，受限宿主里某个插件对某个事件的最后一个监听撤掉时发 `service.off`，受限宿主断开时它的订阅一起撤掉），收不到只给特权窗口的事件 |
| 宿主 → 窗口 | `{ type: "result", id, result }` 或 `{ type: "result", id, error: { code, message, data? } }` | 回答调用 |

### 宿主重启时的插件窗口

`plugin-window-<n>` 不随宿主重启关掉（D267）。规则在 `crates/fuyu-kernel/src/plugin_kernel/plugin_windows/carry.rs`：

1. 宿主一断（崩溃、卡死、被换掉），所有插件窗口变成「没有主人」：窗口还在屏幕上，但 `get_plugin_host_connection` 给它的 `token` 是 `null`。
2. 新宿主就绪后，插件重新开同一个 id 的窗口，或者宿主在插件跑起来后用 `pluginKernel.windowClaim` 领回，窗口才重新有主人。领回要求插件 id 和 `revision`（来源、版本、是否官方、权限、界面文件的大小和修改时间）都和开窗时一样，不一样就销毁。
3. 这些情况销毁：插件不在新宿主的名单里，或者被停用、失败、在安全模式里；插件还没启动（`dormant`，不为留下的窗口叫醒它）；插件不再受信任（`tier` 是 `restricted`，或带 `heldClients`；合并后的 `state` 仍是 `loading` 或 `running`，不能只看它）；新宿主就绪后 20 秒没人领，而且插件已经不在启动；宿主等得比看管器最慢的一次重启还久；宿主不再启动（用户关掉、浮屿退出）。
   等多久跟着看管器算：上限是 `Timing::longest_outage()`（最长退避 + 忙着启动的耐心 + 就绪检查 + 停止宽限，现在约 10 分钟），看管器改时限它跟着变。宿主就绪过又断开，重新计时。就绪后插件还是 `loading`（或在等另一个 `loading` 的插件）时每 20 秒问一次，不关窗；问不到状态也按还在启动算。
4. 领回来的窗口插件不一定认识（每次启动用新 id 开窗的插件）。`windows-carry.mjs` 按插件自己开的为准：领回时插件已经自己开过窗，其余的关掉；没开过的全部留下，之后 20 秒内插件又开新 id，就关掉它还没用 `update`、`show`、`hide`、`focus` 碰过的。满 8 个时，过了 20 秒没碰过的也让出最早一个。这样关掉的窗口不给插件发 `closed`。
5. 等的时候用户看得出来，也关得掉：外壳等了 1.5 秒还没连上宿主，或插件不是 `running`，就在窗口底部显示「正在等插件恢复…」和关闭按钮（`PluginWindowWaiting.tsx`），插件的浮层和平台对话框盖不住它，也不受窗口自己的透明度影响（Mac 上透明度作用于整个窗口，等的时候临时设为不透明，恢复后还原）。外壳用 `set_plugin_window_waiting` 报这条提示的位置，点击穿透或只有一块能点的窗口在这期间也能点到它；看不见的窗口（自己隐藏，或桌面层总开关关着）不登记，不轮询鼠标。插件状态一变，宿主就给外壳重发快照。
6. 领回一个窗口后，插件的 `ctx.windows.onEvent` 收到 `{ windowId, type: "restored" }`，这时它已经在 `list()` 里。插件启动时窗口还没领回，按「有没有窗口开着」显示的内容要在这时再读一次。窗口当前的 `focused`（和 Mac 上的 `pointer`）也各补发一次，插件不用猜重启前的状态。

旧一代的令牌和新一代的权限不会串：令牌由每个宿主进程随机生成、只存在它的内存里，旧进程先被结束才启动新的；窗口有了主人之后才能要到令牌，而且是新宿主按它现在认定的插件身份签发的，窗口自己报的插件名不算数；Rust 拿到令牌后再核对一次宿主还是同一代、窗口还归同一个插件，对不上就丢掉。

### 插件停下时的插件窗口

插件停用、卸载、收回信任、被暂停或空闲卸载时，它的窗口由主宿主关：Worker 或独立进程里的插件这时已经不在名单里，它自己发的关窗请求会被拒绝。`worker-sync.mjs` 把插件移出 Worker、`isolated-hub.mjs` 撤掉独立进程的令牌时，主宿主对这个插件调一次 `pluginKernel.windowControl`（`action: "closeAll"`）；插件停下时还在开的窗口，开好后再关一次。整个宿主停止时不关，按上一节处理。

只有插件自己重来、宿主没重启时（Worker 崩溃、满隔离期后并回共用 Worker、独立进程过载后重开），窗口按宿主重启那一套留着：主宿主对它调 `pluginKernel.windowControl`（`action: "release"`），Rust 把它的窗口变成「没有主人」，新实例跑起来后照常用 `windowClaim` 领回，20 秒没人领而且插件已经不在启动就关。插件确定不再启动（被暂停、这期间被停用）时改发 `closeAll`。并回共用 Worker 时，旧 Worker 卸载插件发出的 `windowControl` 一律不转给 Rust（`slot.leaving`），否则窗口会先被它关掉。

直接跑在主宿主里的插件，整个宿主停止时也不发关窗请求；只停它自己时照常关。

已经开着的窗口也认 `revision`：插件再开同一个 id，或启动后领回窗口时，`revision` 和开窗时不同就关掉旧窗口，不让新版本接着用旧版本的页面。

### 断开和重连

- 连接断了（宿主重启、崩溃、被换掉），窗口里等着的调用立刻以 `peer-gone` 失败。
- 窗口每次重连前都重新向 Rust 要端口和令牌：宿主重启后两样都会变。重连的间隔是 0、0.1、0.25、0.5、1、2 秒，之后一直 2 秒；连上并拿到快照后重新从 0 算。
- 重连后拿到的是一份新的快照（`welcome`），窗口用它替换手里的全部状态，不和旧的合并。
- 例外：重连后新宿主还没把某个插件启动好时，它的界面先留着不拆（`src/desktop/ui/features/plugin-kernel/clientHold.ts`，连同它声明的插槽），等快照或 `clients` 里有了它再换成新的；它的状态是停用、失败、安全模式等不会再跑的，或者满 20 秒还没等到，就拆掉。留着的界面手里只有旧连接的令牌，新宿主不认，调用都会失败。
- 交 `welcome` 的快照时连接已经算打开（`connection.state` 是 `open`），`onSnapshot` 里可以直接发调用，补订阅服务事件的 `resubscribe` 就在这里调；`onState("open")` 在 `onSnapshot` 返回之后才通知（E80 之前这时发的调用会被当成没连上而拒绝）。

### 插件的界面文件

插件的宿主部分用 `ctx.clients.add(<窗口名>, <文件的 URL>)` 登记它在某个窗口里的界面代码（插件停用时自动撤掉）。宿主把文件换成插件目录下的相对路径，路径解析成真实路径后不在插件目录里的拒绝（插件启动失败），版本是文件的大小加修改时间。窗口按 `fuyu-plugin://localhost/<路径>?v=<版本>` 加载：先用 `HEAD` 确认文件在、类型是 JavaScript，再 `import()`；版本变了就换地址重新加载，旧的先撤掉。插件的界面代码默认导出一个插件（函数，或带 `apply` 的对象），用 `ctx.slots.add(<插槽名>, { id, order, component, ...元数据 })` 往插槽里放组件（插槽和规则见下面「插槽」），插件停用时这些也自动撤掉。插件的两部分之间：宿主部分用 `ctx.clients.handle(<方法>, fn)` 登记给自己窗口调的方法、`ctx.clients.publish(<主题>, data)` 推消息；窗口部分用 `ctx.host.call(<方法>, params)` 调、`ctx.host.on(<主题>, fn)` 收。窗口部分只能调到、收到它自己那个插件的（按 `plugins.yml` 里的 id 对应），这些登记都跟着插件撤掉。示例在 `packages/plugin-base/examples/hello/`。插件代码里对 `react`、`react/jsx-runtime` 的引用要改写成 `../__shared/react.js` 这样的相对路径（第 0 阶段两个系统都验证过），由程序自带的转接模块提供同一份 React。

**窗口能读的文件**（2026-11-15 起，E36.3.22）：`fuyu-plugin://localhost/` 是白名单，不是整个数据目录。窗口只能读到：程序自带的 `__shared/` 转接模块；`packages/` 下已安装的包；宿主经 `clients` 通知登记过的界面文件所在的顶层目录（例如演示插件登记 `hello/island.js`，整个 `hello/` 都能读），登记的是数据目录根上的单个文件时只放行那一个。`data/`（每个插件的 `ctx.dataDir`）、`plugins.yml` 和它的备份、`safe-mode.json`、`bisect.json`，以及没登记的路径一律 404，就算宿主登记了也不给；界面被扣下的受限插件（`heldClients`），宿主把它的包目录放进 `clients` 通知的 `held`，里面的脚本和样式（`.js`、`.mjs`、`.css`）也一律 404，直接写出地址也拿不到，图标和图片照给，设置页要显示；`dev/<id>/<相对路径>` 从宿主经 `roots` 报来的开发文件夹取（2026-11-19 起，E63.9），规则和数据目录一样：只放行登记过的界面文件所在的那一层（登记 `dev/clock/dist/island.js` 就放行开发文件夹里整个 `dist/`，`package.json`、`src/`、`node_modules/` 不给），路径不能带 `..`、`\`、`:`、空段，按符号链接解析后必须仍在开发文件夹里，落进数据目录的也拒绝；没报 `roots` 的前缀一律 404。`builtin/` 的映射不做，也是 404（内置插件的界面打包在程序里，见 [v3-builtins.md](v3-builtins.md)「界面文件的地址」）。路径按符号链接解析后再查一遍，链到 `data/` 或数据目录外面都拒绝。插件的界面部分要读自己的数据，用 `ctx.host.call` 让自己的宿主部分读，不直接读文件。回应头照旧是 `Access-Control-Allow-Origin: *`（评估见 [E36.3.22](../../tasks/0-archive/E/E36.3.22.md) 的备注）。

### 服务

宿主里的插件用 `ctx.services.provide(定义, 实现)` 提供带版本的服务（`timers/v1`），别的插件用 `ctx.services.get(定义)` 调，窗口经这条 WebSocket 按名字调。名字、声明、错误码和替换的规则在 [v3-services.md](v3-services.md)，这里只列窗口协议里的部分。2026-11-15 起（E36.3.2），只加不改，`WINDOW_PROTOCOL` 仍是 1；三个方法名在 `@fuyu/plugin-base/protocol` 的 `SERVICE_CALLS`，名字的规则是 `SERVICE_NAME`（正则只有一份，在 `@fuyu/plugin-manifest/names`，`protocol` 转出），默认超时 `SERVICE_TIMEOUT_MS`（30 秒）。声明服务用 `@fuyu/plugin-base/services` 的 `defineService`（不引 Cordis，窗口代码也能用；E36.3.17）。

| 调用 | `params` | 回答 |
|---|---|---|
| `service.call` | `{ service, method, params }` | 方法的返回值（`undefined` 回成 `null`）。只认当前提供者的定义里声明过的方法，别的回 `no-method`；没有提供者回 `not-ready`；超时回 `timeout`（按方法声明的，默认 30 秒）；调用中提供者停了回 `peer-gone`；返回值不是 JSON 回 `bad-result`；提供者抛的错误带字符串 `code` 时原样传出，否则是 `failed` |
| `service.on` | `{ service, event }` | `true`。这个窗口要这个事件；当前提供者没声明这个事件回 `no-event`，还没有提供者时照样记下 |
| `service.off` | `{ service, event }` | `true` |

- **事件照旧广播**：所有窗口共用一个 `seq`，按窗口挑着发会让序号出缺口，所以 `service` 事件和别的事件一样发给每个窗口。`service.on` 决定的是「有没有人要」：一个事件没有任何**已连接**的订阅者要，宿主就不往 WebSocket 发。订阅者按连接的身份记：特权窗口按窗口 label，带插件令牌的连接按「label + 插件」，受限宿主按「peer + 插件」；某个身份的最后一条连接断开时宿主撤掉它的订阅，发的时候也顺手去掉已经不在连接里的订阅者。窗口重连后要把它的订阅重新发一遍。
- **任何窗口都能调任何服务**：同权模型下没有按窗口的权限。
- **窗口一侧**：`@fuyu/plugin-base/client` 的 `createServiceProxy(call)`。`get(定义)` 返回和宿主里一样形状的客户端（方法都返回 Promise，`on(事件, 监听器)` 返回撤销函数，同一个事件只发一次 `service.on`，最后一个监听器撤掉时发 `service.off`）；窗口把 `service` 事件交给 `deliver`，把快照和增量里的 `services` 交给 `update`，每次拿到新快照后调 `resubscribe`。客户端的超时是方法声明的超时加 1 秒，让宿主的 `timeout` 先到。
- **流式到窗口**（2026-12-11 起，E119.22）：声明了 `progress` 的方法，窗口带 `onProgress` 调时，宿主只给调用它的那一个连接发 `{ type: "progress", id, data }`（v3-services.md「流式」）；没声明的方法带 `onProgress` 调以 `unsupported` 失败。

### 插槽

（2026-11-15 起，E36.2.3）岛和设置窗口里能放界面的位置。内置功能和第三方插件走同一套规则。

- **名单和规则**是纯数据，在 `@fuyu/plugin-base/protocol` 的 `SLOTS`（第 5 阶段 `fuyu-plugin build` / `check` 离线检查用）。注册表在 `@fuyu/plugin-base/client/slots`（`createSlots`），不 import Cordis，窗口首屏不用加载内核。
- **每个窗口一个注册表**，模块加载时同步建好（`src/desktop/ui/features/plugin-kernel/slots.ts` 的 `windowSlots("island")`、`windowSlots("settings")`）。内置功能在 `src/desktop/ui/features/<领域>/plugin/` 里注册：岛的界面在 `island.tsx`、不画界面的接线在 `runners.tsx`、收起条行在 `line.tsx`、竖排侧边岛行在 `side.tsx`、浮层在 `overlay.tsx`、小组件卡片在 `widget.tsx`，设置窗口的在 `settings.tsx`。主岛经 `windows/island/slots/builtins.ts` 与 `pluginFiles.ts` 同步加载全部内置插槽模块（不登记占位）；E125.1 起侧边翼、桌面画布、设置三个次级窗口改为按窗口范围与功能开关懒加载：页面和组件元数据（`plugin/page.ts`、`plugin/widgets.ts`）以及 `windows/island/slots/runnerManifest.ts`、`windows/settings/slots/settingsManifest.ts` 中的占位表在启动时按目录字母序同步登记（由 `tests/unit/plugin/builtin-slot-manifest.test.mjs` 对账；`defineSlot().add()` 从机制上保证懒加载占位绝不替换已登记的同 id 真项），真实组件与 runner 经 `builtinSlotLoader.ts` 按各次级窗口入口（`desktopBuiltins.ts`、`sideDockBuiltins.ts`、`featureSettings.ts`）与内置插件开关状态动态加载，关闭的功能在这三个窗口不请求对应 chunk，真实模块替换同拥有者占位时在 `SlotRegistry` 中保留原序位，加载失败可自动和重挂重试；顺序仍靠各项的 `order` 与同步占位时的目录字母序。功能那边用 `defineSlot` 拿自己要的那几个字段的类型，不 import 窗口；宿主启用并连上之后，加载器只往这个已有的注册表里加第三方项。宿主没启用时代码路径不变，只多一次同步建表。
- **岛这边的类型**：`defineSlot<Props, Meta>(<插槽名>)` 给一个插槽绑上组件 props 和元数据的类型，元数据的类型在 `slots.ts`（`IslandPageMeta` 等）；渲染用 `SlotView`，要项的列表用 `useSlotEntries`。

| 插槽 | 位置 | 种类 | 每插件上限 | 最多显示 | 元数据 |
|---|---|---|---|---|---|
| `island.page/v1` | 展开页 | list | 2 | 不限，页头圆点另有上限 | `title`（插件页面的标题，见 `docs/plugins/services-and-slots.md`「插件的岛页面」）、`icon`、`shortcutOrder`（Alt+数字的顺序）、`headerDot`（在页头出圆点；插件的页面默认出，写 `false` 不出）、`enabled(features)`、`fallback(features)`（这页关掉时回退到哪页）、`fold`（`{ into, when(features), label(t) }`：条件成立时这页不单独出现，作为 `into` 那页里的一个子视图，组件多拿一个 `embedded: true`；现在只有截图历史折进剪贴板） |
| `island.widget/v1` | 展开的面板（自定义面板）里的组件，用户在「调整布局」里自己加 | list | 8 | 由用户的面板布局决定 | `sizes`、`label`、`group`、`icon`（见 `docs/plugins/services-and-slots.md`「面板里的组件」） |
| `island.header/v1` | 页头右侧的按钮 | list | 1 | 不限 | `enabled(features)` |
| `island.collapsed/v1` | 收起条 | list | 2 | 不限，用户的「收起条布局」照旧覆盖 | `group`（`gauges`：相邻的合进一个量表框，侧栏也显示）、`width`（收起条要加的宽度）、`hideable`（用户在布局里藏起来后整项撤掉，也不算宽度）、`shown(context)`（现在出不出现，不写就一直出现）；组件拿到 `visible`（收起条看不看得见） |
| `island.collapsed-center/v1` | 收起条的中心图案 | single | 1 | 1 | `width`、`shown(context)` |
| `island.alert/v1` | 刘海提醒 | list | 1 | 窗口只显示排在最前、`active(sources)` 为真的一项 | `active(sources)`、`trailing`（右半边的组件） |
| `island.notice/v1` | 岛上的提示（录屏、计时响铃、截图卡片、复制卡片、提醒、语音输入、第一次提示这类，占收起条的位置，带一排操作按钮） | list | 1 | 窗口只显示排在最前、`active(sources)` 为真的一项 | `active(sources)`、`actions`（操作按钮的组件，和 `component` 拿同一包 props） |
| `island.line/v1` | 收起条主行和它右边的尾巴（会议、Agent 会话、歌词、待办、翻译速览、截图识字、消息预览的前后几块） | list | 2 | 显示哪一项看 `line` / `trail` / `summary` 贡献 | 无 |
| `island.side/v1` | 侧边岛的行 | list | 2 | 显示哪几行、多高看 `side` 贡献 | 无 |
| `island.overlay/v1` | 舞台上不归岛体管的浮层（消息横幅） | list | 1 | 不限 | 无 |
| `island.runner/v1` | 岛上不画界面的组件：挂着就运行（接线 hook：提醒的计时、翻译的快捷键、开发版的实验台动作这类），卸下就停 | list | 1 | 不限 | 无 |
| `island.dev/v1` | 第 1 阶段的开发插槽 | list | 1 | 3 | 无 |
| `side-dock.action/v1` | 侧边翼快捷条上页面后面的按钮（登记在岛窗口的注册表里，侧边翼窗口显示，主岛不显示） | list | 2 | 6 | `label`、`run({ edge })`；`component` 是图标 |
| `settings.category/v1` | 设置窗口的分类 | list | 2 | 不限 | `group`（侧栏分组）、`icon`、`tabs`（子页）、`available(...)`（平台是否支持）、`feature`（所属功能开关）、`aliases`（合并进来的旧分类名） |
| `settings.section/v1` | 设置页里的分节 | list，按 `category` 分组 | 每个分类 4 | 不限 | `category` |
| `settings.runner/v1` | 设置窗口里不画界面的组件：挂着就运行（接线 hook、给窗口报快捷键这类），卸下就停 | list | 1 | 不限 | 无 |

| 规则 | 做法 |
|---|---|
| 名字 | `<窗口>.<位置>/v<N>`：第一段是窗口名，一个窗口只认自己的插槽（例外：`side-dock.*` 归岛窗口的注册表，因为侧边翼窗口跑的是插件的岛侧代码）；不带版本的定义报 `bad-name`。名字只加不改，规则做不兼容的修改时出 `/v2` |
| 没声明的不生效 | 往没有的插槽（包括别的窗口的）注册报 `no-slot`：插件启动失败，窗口照常 |
| 顺序 | `order` 从小到大，相同的按注册先后 |
| 数量 | `list` 显示前 `max` 个（没写就是不限）；`single` 只显示排在最后的一个 |
| 分组 | `groupBy` 的插槽（`settings.section/v1` 按 `category`）每项必须带这个字段，否则报 `bad-item`；每组分别排序、计数，窗口按组取 |
| 每插件上限 | 只管第三方项：同一个插件在一个插槽里（分组的插槽是在一组里）最多 `perPlugin` 项，超了报 `too-many`。内置项不计 |
| 替换 | 注册一个已有的 `id` 会盖住原来那项，`replaces` 按从下到上列出被盖住的拥有者；撤掉哪一项都只撤它自己，露出下面那项。没写 `order` 时沿用被替换项的位置。同一个拥有者再注册同一个 `id` 是换掉自己那项 |
| 拥有者 | `owner` 默认 `builtin`；经宿主加载的插件按 `plugins.yml` 的 id，而且一律算第三方（`external`），项里自己写的 `owner`、`external`、`seq`、`replaces` 都不算数。第 3 阶段内置功能变成插件后改传插件的 id，关掉插件就撤掉它的界面 |
| 元数据 | 项里除了 `id`、`order`、`component`，其余字段原样带给窗口，窗口据此排版（名单见上表） |
| 渲染 | 内置项平铺，不加包裹层（`>` 选择器、`:first-child`、`gap` 都不受影响）；第三方项包 `.plugin-slot` 拿主题变量（见下一节）；每项一个错误边界加一个 `Suspense` |
| 出错隔离 | 一项渲染出错只撤这一项，其他照常（内置项以前会让整个岛白屏）；`console.error` 和 `onError` 带插槽名、`id`、`owner`、是不是第三方 |

**组件拿到的 props 在第 2 阶段是实验接口**：窗口把现有组件要的那包 props 整体传进去，只给内置项用，第三方插件在第 5 阶段之前不承诺；`island.dev/v1` 不传 props。

### 岛的贡献表

（2026-11-16 起，E36.3.51）功能怎么影响岛的形状：功能在自己的 `island.runner/v1` 项里跑 hook，用 `useIslandContributions(<拥有者>, <id>, <列表>)` 往贡献表里写一张清单，外壳（`src/desktop/ui/windows/island/`）只读汇总后的结果（`useIslandContributed()`），不 import 功能。表和汇总在 `src/desktop/ui/features/plugin-kernel/islandContributions.ts`，React 的接口在 `useIslandContributions.ts`。**第 5 阶段之前这些形状还会改**，现在只给内置功能用，不对第三方承诺。

- **拥有者**是内置插件的 id（`features/<领域>/plugin/owner.ts`）。插件关掉后它写的不再计入汇总；表里原样留着，`builtins-off` 回归页拿它查「关掉的插件还在写」。外壳自己的状态用 `shell`。
- **同一张清单再写一遍不通知**（按 JSON 比较），runner 每次渲染都可以写。
- **功能的状态**放在功能自己的 store（`createRunnerStore`，`runnerStore.ts`）：runner `useProvide`，自己的插槽项 `use()`。外壳不订阅这些 store。
- **点了之后做什么**用 action：功能 `useIslandAction(<id>, <函数>)` 登记，外壳和别的项 `runIslandAction(<id>, <参数>)` 调用。
- **`settled`**：外壳第一次渲染完才置上，页面回退之类要等功能交齐的判断看它。

| `kind` | 字段 | 外壳拿它做什么 |
|---|---|---|
| `line` | `item`（`island.line/v1` 项的 id）、`priority`（`LINE_PRIORITY`，大的先）、`measure`（量宽用的文字）、`extra`（额外宽度）、`page`、`lead`（悬停时领头切到 `page`）、`handle`（侧边把手点了去 `page`）、`action`（点它调的 action）、`label`（读屏文字）、`center`（中心图案嵌在这一行）、`shareable`（上面的行可以和它轮流）、`drop`（速览，盖住别的行，点了调 `action`）、`always`（收起条不显示文字时也显示）、`bare`（不套外壳的文字容器）、`reserve`（占着宽度先不显示）、`interjection`（Agent 插话：一轮跑完、出错或等你回答时临时提前的那条，熄屏变暗和刘海屏「有变化时出现」认它；先后由「文字的先后」换算成 `priority`，见 `textRanks.ts`）、`sticky`（刘海屏「有变化时出现」落下后一直停着，直到这条不再 `sticky`、被点开或换掉；几条一起落下时排队，停着的那条让后来的先弹完再回来，见 `notchText.ts`） | 收起条主行取 `priority` 最高的一条；收起宽度、点击和悬停的去向跟着它 |
| `trail` | `item` | 主行右边的尾巴（会议的加入按钮），没有提示和预览时显示 |
| `summary` | `item`、`grow`（可选，`{ width, height }`：要多加的宽度和要长到的收起高度，未缩放的 px） | 消息预览那一行由哪个 `island.line/v1` 项来画，外壳只管过渡的外层；`grow` 只在普通收起条上生效（刘海、侧边岛、贴边、展开时不管），宽度加在收起宽度上、不超过上限，高度随 `set_island_interaction` 的 `collapsedHeight` 交给原生算点击区域 |
| `preview` | `item`、`key`、`label`、`hot`（侧边岛标热哪一行）、`action`（点它）、`open`（点侧边气泡） | 收起条上的消息预览，盖在主行上 |
| `alert` / `notice` | `item`（`island.alert/v1` / `island.notice/v1` 项的 id）、`measure` | 提醒和提示：按插槽的 `order` 取第一个有贡献的项 |
| `reveal` | `reveal`（`always` / `allowed`）、`pauseIdle`、`pauseHover` | 贴边时探出来、暂停闲置收起和悬停展开 |
| `hold` | `reason`（只给诊断看） | 贴边收起时保持露出 |
| `side` | `item`（`island.side/v1` 项的 id）、`height` | 侧边岛的行：按插槽 `order` 排，按 `height` 算放得下几行 |
| `status` | `state`、`label` | 状态灯 |
| `popup` | `page`、`height`、`saving`、`open`、`label`、`icon`（`music` / `bell`）、`iconUrl` | 弹出态和展开高度；`label` 有值时刘海下的标题带写它（配 `iconUrl` 的图或 `icon` 的线条图标），没有就写页面自己的标题（E66.12） |
| `style` | `vars`、`className`、`tint` | 合进舞台的 CSS 变量、class 和玻璃取色 |
| `busy` | 无 | 收起条被占着，第一次提示让路 |
| `hint` | `key` | 一个开关量，外壳和别的插槽项的 `shown` / `enabled` 读它（`agents.busy`、`update.reminder`、`shelf.count`、`timer.chip` 这类） |
| `page` | `page`、`enabled` | 这一页现在开不开（消息按 QQ、微信开关） |
| `badge` | `target`（现在只有 `settings`）、`label`、`action` | 外壳自己的按钮上挂圆点、换读屏文字，点了调 `action`（更新提示挂在设置按钮上） |
| `glow` | `color`（`#hex`）、`priority`（`GLOW_PRIORITY`，大的先）、`reason`、`pulse`（闪） | 刘海模式下的边框和摄像头一圈按它变色（C166、C167）：摄像头 / 麦克风开着、新消息、Agent 等你和刚完成时各自写一条，取 `priority` 最高的 |
| `playback` | `startedAt`（从头播放的时刻，毫秒）、`durationMs` | 正在播放的进度，摄像头一圈的「进度」样式用 CSS 动画按它走，不每秒刷新外壳；暂停时不写 |

外壳只能 import `plugin-kernel`（第 2 版的 `plugins`、`plugin-views` 目录已于 E36.6.5 删除），由 `tests/unit/settings/feature-boundaries.test.mjs` 检查。

### 插槽的主题变量

插件的组件放进插槽后，颜色、字体、圆角用插槽给的 CSS 变量，不写死颜色，也不用岛内部的变量名（`--text-1` 这些以后会改）。第三方的每一项外面包一层 `<div class="plugin-slot" data-slot="<插槽名>">`（`display: contents`，不占布局；内置项不包，2026-11-15 起，E36.2.3），在这一层按当前的岛主题（深色、浅色）给出下面这些变量。名单在 `@fuyu/plugin-base/protocol` 的 `SLOT_THEME`，岛这边的取值在 `src/desktop/ui/features/plugin-kernel/PluginSlot.css`，单元测试 `tests/unit/plugin/plugin-slot-theme.test.mjs` 核对两边一致、示例插件只用这些。

| 变量 | 用途 | 现在对应岛的 |
|---|---|---|
| `--fuyu-plugin-text` | 正文 | `--text-1` |
| `--fuyu-plugin-text-secondary` | 次要文字 | `--text-2` |
| `--fuyu-plugin-text-muted` | 更淡的说明、计数 | `--text-3` |
| `--fuyu-plugin-surface` | 卡片、行的底色 | `--color-white-a06` |
| `--fuyu-plugin-surface-hover` | 悬停时的底色 | `--color-white-a10` |
| `--fuyu-plugin-border` | 分隔线、边框 | `--color-white-a12` |
| `--fuyu-plugin-accent` | 强调色、链接、按钮 | `--color-accent` |
| `--fuyu-plugin-on-accent` | 强调色上的文字 | `--color-on-accent` |
| `--fuyu-plugin-font` | 界面字体 | `--font-ui` |
| `--fuyu-plugin-radius` | 圆角 | `--radius-md` |

这组名字是给第三方的接口：只加不改，去掉或改名要升 `protocol`。岛这边换配色时只改右边的对应。为什么要有：第 1 阶段 Windows 的真岛验收发现示例插件用了岛上没定义的变量，一直落到白色的兜底值，浅色岛上几乎看不见（2026-11-15）。回归页 `tests/regression/plugin/plugin-slot.html` 在深色、浅色岛上各量一次示例那一行的对比度。

## 窗口和 Rust 之间：插件窗口只拿得到外壳用的命令

2026-12-21 起（D265）。插件窗口（label `plugin-window-*`）里跑着插件的界面代码，它和浮屿的外壳在同一个 JS 环境里，所以按插件的身份收口：

- **能力文件**：插件窗口不在 `capabilities/default.json` 里，单独用 `capabilities/plugin-window.json`：只有 Tauri 核心的只读查询、`listen` / `unlisten` 和拖动窗口；没有 `emit`（不能冒充浮屿的窗口发事件）、`core:window:allow-close`（它带 label 参数，能关掉岛和设置）、对话框、打开链接和更新。关窗用应用命令 `close_plugin_window`，只关调用它的那个插件窗口。
- **原生命令**：Tauri 不按能力文件管浮屿自己注册的命令（没有应用权限清单时任何窗口都能调），所以 `lib.rs` 用 `plugin_kernel::window_ipc::guard` 包住整张命令表：插件窗口只能调 `PLUGIN_WINDOW_COMMANDS` 里外壳自己用到的那几个（关自己的窗口、报等待提示的位置、取插件宿主连接、内置插件开关、平台、主题色、自定义字体、复制选中的文字、报错、打开设置），别的直接回错 `Plugin windows cannot call <命令>.`。外壳新用到一个命令时同时加进名单，Rust 测试核对名单里每一项都是登记过的命令。
- **设置文件**：插件窗口不读写设置文件（`main.tsx` 跳过设置同步），设置以别的窗口为准。
- **还没堵上的**（后续步骤见 [D265](../../tasks/0-archive/D/D265.md)）：插件代码和浮屿同源，能读写 `localStorage`；留下的窗口命令（拖动、双击放大）和 `listen` 不限目标窗口，能收到发给岛的定向事件；岛、设置、桌面画布里加载的第三方界面不受这道名单管。最终做法是把第三方界面放进不带原生调用能力的沙箱子帧。

## 改这一页

协议的改动和代码在同一个提交里改这一页。不兼容的改动升 `protocol`。
