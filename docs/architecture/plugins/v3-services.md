# 插件平台第 3 版：服务的契约

任务 E36.3.2（#466），第 3 阶段地基（[计划](../history/v3-phase3-foundation-plan.md)）。这一页定下「服务」怎么命名、怎么声明、谁能调谁、出错时调用方看到什么。计时器样板（E36.3.5）、内置插件加载（E36.3.6）、宿主调 Rust（E36.3.3）、宏生成的类型（E36.3.4）都建在它上面。先读 [方案](v3-everything-plugin.md)「核心概念」「服务的替换和冲突」「接口分层和版本」和 [边界](v3-boundary.md)。

## 一句话

服务是**一个带版本的名字 + 一张方法表 + 一张事件表**，用 `defineService`（`@fuyu/plugin-base/services`）声明；浮屿自己的服务声明放在中立的类型包 `@fuyu/plugin-services` 里。提供者用 `ctx.services.provide(定义, 实现)` 注册（底下就是 Cordis 的 `ctx.provide`），使用者在同一个宿主里用 `ctx.services.get(定义)` 调，窗口经 WebSocket 用 `service.call` / `service.on` 按名字调。过边界的只有 JSON。

## 和 Cordis 的关系

| Cordis 的东西 | 在服务里怎么用 |
|---|---|
| `ctx.provide(name, value)` | `ctx.services.provide` 内部就调它，名字是完整的带版本名（`timers/v1`）。所以「一个名字只能有一个提供者」、冲突时失败的插件的错误写明谁占了（保证清单第 6、7 条）、`usage.services` 计数，全部照旧，不另起一套 |
| `inject` | 使用者照旧在插件里写 `export const inject = ["timers/v1"]`。依赖没就绪不启动，状态 `waiting`、`waitingFor: ["timers/v1"]`；提供者停掉或被换掉时使用者跟着停、再起（保证清单第 1、3、4 条） |
| `ctx.<名字>` / `ctx.get(名字)` | **不用**。名字里有 `/`，写成 `ctx["timers/v1"]` 又没类型；拿到的是提供者的原始对象，绕过了「只认声明过的方法」和调用的超时、`peer-gone`。插件一律用 `ctx.services.get(定义)` |
| `Service` 类、`ctx.plugin` 等 | 不变。插件仍然可以用裸的 `ctx.provide` 提供**进程内**的东西（可以带函数、类实例），但那不算本页的「服务」：窗口调不到、没有类型包、不承诺版本 |

为什么不直接用 Cordis 的服务：它没有版本、没有方法清单（窗口来调时宿主不知道哪些方法能调）、提供者对象上的任何属性都能被拿到；而且 Cordis 4 还是 RC，按方案插件不直接用它。

## 名字和版本

- 写法和插槽一样：`<名字>/v<主版本>`，名字是小写字母、数字、`-`，可以用 `.` 分段：`timers/v1`、`translator/v1`、`agent.sessions/v1`。正则 `SERVICE_NAME` 只有一份，在 `@fuyu/plugin-manifest/names`（以后 `fuyu-plugin check` 也用它核对清单的 `provides`），`@fuyu/plugin-base/protocol`、`@fuyu/plugin-base/services` 和 `@fuyu/plugin-services` 都转出同一个对象（E36.3.17）。
- **同一个主版本只加不改**：可以加方法、加事件、给参数加可选字段、给结果加字段；不能删、改名、改已有字段的类型或意思。要做不兼容的修改就出 `/v2`，`/v1` 保留一段时间（按「接口分层和版本」的稳定接口规则）。
- `/v1` 和 `/v2` 在内核看来是**两个服务**。一个插件可以同时提供两个版本（`v1` 包一层转到 `v2`）；使用者依赖哪个版本就 `inject` 哪个。
- 方法名、事件名是小驼峰（`MEMBER_NAME`），不能用 `on`、`then`、`catch`、`finally`、`constructor`、`toJSON`、`toString`、`valueOf`（`RESERVED_MEMBERS`）：`on` 留给订阅事件，`then` 会让客户端对象被当成 Promise。
- 内置服务的名字不带 `fuyu.` 前缀（`timers/v1`）；第三方插件提供的服务名必须以自己包名的作用域开头（2026-12-03 起，E88.3.4）：`@ann/weather` 只能提供 `ann.<名字>/v<N>`（`ann.weather/v1`），清单的 `fuyu.provides` 和运行时的 `ctx.services.provide` 都查，错误码 `service-scope`，包名不带作用域的不能提供服务，替换内置服务照旧只能经 `replaces`。消费方在 `fuyu.requires` 里写提供方和版本范围，宿主加载时按它判断缺依赖，做法见 [kernel-plan.md](kernel-plan.md)「E88.3.4」第 4 项。撞名的后果见「替换和冲突」。

## 怎么声明

```ts
// packages/plugin-services/src/services/timers.d.mts（类型）
export type Timer = { id: string; kind: "countdown" | "stopwatch"; durationMs: number; elapsedMs: number; runningSince: number | null; alerted: boolean };
export type TimersMethods = {
  list(): { timers: Timer[]; at: number };
  start(params: { kind: "countdown"; durationMs: number } | { kind: "stopwatch" }): { timer: Timer };
  // …
};
export type TimersEvents = { changed: { timers: Timer[]; at: number }; due: { timer: Timer; at: number } };
export const timersV1: ServiceDefinition<TimersMethods, TimersEvents, {}>;

// packages/plugin-services/src/services/timers.mjs（运行时）
export const timersV1 = defineService("timers/v1", {
  methods: { list: true, start: true, pause: true, resume: true, extend: true, remove: true, dismissRinging: true },
  events: { changed: true, due: true },
});
```

- `defineService<Methods, Events, Progress>(name, spec)` 返回一个冻结的**定义**：`{ name, base, version, methods, events }`。`spec` 里逐个列出方法和事件的名字（值是 `true` 或选项），**类型检查要求列全**：漏了一个方法就编译不过。宿主靠这张表判断「这个方法声明过没有」，所以名字必须在运行时也有。
- 方法的选项：`timeoutMs`（默认 30 秒，见「错误」）、`progress: true`（会分几次推中间结果，见「流式」）。
- **每个方法最多一个参数**，是 JSON 对象（或没有参数）；返回值是 JSON（或 `Promise`）。这样同一个调用在进程内、经 WebSocket、经 Rust 的 JSON-RPC 三条路上形状一样，和 JSON-RPC 的命名参数一一对应。
- **类型上就挡住不是 JSON 的东西**：参数、返回值、事件数据、流式片段必须能赋给 `Json`。函数、`Date`、`Map`、类实例、值是 `undefined` 的字段都编译不过。可选字段可以（序列化时丢掉）。数据类型要写成 `type` 而不是 `interface`（`interface` 没有隐式的索引签名，赋不给 `Json`，报错会写明 `Index signature … is missing`）。
- 服务自己的错误码写在类型旁边（`TimersErrorCode = "limit" | "not-found" | "bad-duration"`），提供者抛出带 `code` 的错误，调用方按码判断。
- 类型包是中立的：提供者和使用者都只依赖 `@fuyu/plugin-services`，不互相 import（方案「核心概念」的「服务」一行）。内置服务的声明都放这里；第三方插件的服务声明放在提供者自己发的类型包里，写法一样。
- E36.3.4 从 Rust 生成的类型放 `packages/plugin-services/src/generated/`，服务的声明可以直接引用那里的类型（例如翻译引擎的名单）。

这些类型和 `defineService` 本身都在 `@fuyu/plugin-base/services`（`src/services.mjs` / `.d.mts`，不含浮屿的业务，也不引 Cordis，窗口代码可以用；基座、窗口的代理和 `ctx.services` 都用它）。宿主把这个子路径共享给插件（在 `HOST_SHARED_MODULES` 里），所有插件拿到的是宿主那一份。`@fuyu/plugin-services` 原样转出，原来从它 import 的代码照常能用：

| 类型 | 是什么 |
|---|---|
| `ServiceImpl<typeof timersV1>` | 提供者要写的实现：每个方法 `(params, caller) => 结果 \| Promise<结果>`；`caller` 是 `{ plugin?, window?, progress(片段) }` |
| `ServiceClient<typeof timersV1>` | 使用者拿到的客户端：每个方法 `(params, options?) => Promise<结果>`，**不管在哪调都是 Promise**；`on(事件, 监听器)` 返回撤销函数。`options` 是 `{ timeoutMs?, onProgress?, signal? }`（`signal` 只对同一个窗口里的提供者有效，0.4.2-beta.1 起），只有声明了 `progress` 的方法才能传 `onProgress` |
| `ServiceProvider<typeof timersV1>` | `provide` 返回的句柄：`emit(事件, 数据)`、`dispose()` |
| `ServiceErrorShape` | `{ code, message, data? }`，边界规则 1 |

## 插件里怎么用（宿主一侧）

```js
import { timersV1 } from "@fuyu/plugin-services";

export const name = "timer";
export function apply(ctx) {
  const provider = ctx.services.provide(timersV1, {
    list: () => ({ timers, at: Date.now() }),
    start: (params, caller) => { /* 校验 params，失败时 throw Object.assign(new Error(…), { code: "bad-duration" }) */ },
    // …
  });
  ctx.setTimeout(() => provider.emit("due", { timer, at: Date.now() }), ms);
}
```

```js
export const name = "timer-tray";
export const inject = ["timers/v1"];
export async function apply(ctx) {
  const timers = ctx.services.get(timersV1);
  timers.on("due", ({ timer }) => { /* … */ });
  await timers.start({ kind: "countdown", durationMs: 60_000 });
}
```

| 接口 | 做什么 | 受管 |
|---|---|---|
| `ctx.services.provide(定义, 实现)` | 校验定义；检查实现里每个声明的方法都是函数（缺了启动失败，错误写明缺哪个）；`ctx.provide(定义.name, …)`；登记到宿主的服务表 | 是：插件停用时撤掉登记、撤掉 Cordis 的 provide，这个提供者上**还没回答的调用全部以 `peer-gone` 失败** |
| `provider.emit(事件, 数据)` | 发给进程内的订阅者，有窗口订阅时再发给窗口。没声明的事件抛 `no-event`；提供者已经停用时返回 `false`、什么也不做（不抛：停用后迟到的回调不该算成插件的错） | — |
| `ctx.services.get(定义)` | 返回 `ServiceClient`。**按名字晚绑定**：每次调用时才去找当前的提供者，所以提供者换了以后拿着旧客户端的人调到的是新的 | — |
| `client.<方法>(params, options)` | 找当前提供者（没有回 `not-ready`），按声明的超时调，提供者停用时回 `peer-gone` | 否：调用方停用不取消已经发出的调用，结果照常回来；用 `ctx.effect` 守住回来以后要做的事 |
| `client.on(事件, 监听器)` | 订阅。监听器挂在**调用方**的 ctx 上（Cordis 的 `ctx.on`），所以计入调用方的 `usage.listeners`，抛错只记在调用方名下、不影响别的订阅者（保证清单第 20 条）。调用方自己的定义里没有这个事件抛 `no-event`；**当前提供者没声明这个事件也抛 `no-event`**（E72：插件自己写一份带事件的定义绕过服务清单时，订阅不该悄悄永远不触发）；订阅时还没有提供者的，提供者上来时发现没声明，在调用方名下记一条告警 | 是：调用方停用时自动撤掉。订阅按服务名，不按提供者，提供者换了照样收到新提供者发的事件 |

- 进程内调用**不复制参数和结果**（同一个线程，复制是白花的时间），所以提供者不能改调用方传进来的对象、调用方也不能改拿到的结果。类型已经保证它们是 JSON，换到窗口那条路上行为一致。
- 进程内调用和窗口来的调用走**同一套**超时和错误，代码从宿主挪到窗口（或反过来）时不用改错误处理。
- 参数的校验是提供者的事：类型只管编译期，窗口和别的插件可能传任何东西进来（方案「边界」：命令要按调用方可能有问题来写）。

`ctx.services` 和 `ctx.setTimeout` 一样是内核挂在根上下文的访问器（`ctx.reflect.accessor`），插件**不用 `inject: ["services"]`** 就能用；它按读它的那个 ctx 绑定调用方，所以注册和订阅都落在调用方插件名下。除了 `provide`、`get` 还有 `list()`（当前在提供的服务，和快照的 `services` 同一格式）。宿主自己（`main.mjs`）用 `startHost` 返回的 `host.serviceHub` 做窗口分发，`host.services()`、`host.watchServices()` 给快照和增量。

`ctx.services` 的类型是 `Context` 上的增补（`packages/plugin-base/src/index.d.mts`，`ServicesApi`）：`provide(定义, 实现)` 按定义检查实现的类型，`get(定义)` 返回带类型的 `ServiceClient`。

## 窗口怎么调

窗口协议（v3-boundary.md「宿主和窗口之间」）加两个调用，**只加不升**，`WINDOW_PROTOCOL` 仍是 1（第 2 阶段主 agent 2026-11-15 已同意）：

| 方向 | 消息 | 说明 |
|---|---|---|
| 窗口 → 宿主 | `{ type: "call", id, method: "service.call", params: { service, method, params } }` | 调一个服务的方法。回答是方法的返回值（`undefined` 回成 `null`）或错误 |
| 窗口 → 宿主 | `{ type: "call", id, method: "service.on", params: { service, event } }` | 声明「这个窗口要这个事件」，回答 `true`。服务名不合法回 `bad-params`；当前有提供者但没声明这个事件回 `no-event`；**当前没有提供者也回 `true`**（订阅按名字，提供者来了照样收到） |
| 窗口 → 宿主 | `{ type: "call", id, method: "service.off", params: { service, event } }` | 撤销 |
| 宿主 → 窗口 | `{ type: "event", seq, name: "service", data: { service, event, data } }` | 服务的事件 |
| 宿主 → 窗口 | 快照里加 `services`，增量事件 `services` | 当前在提供的服务：`[{ name, plugin, methods, events }]`（`methods`、`events` 是名字列表）。窗口据此知道一个服务在不在、能调什么，不用一次次试 |

- **只认声明过的方法**：`service.call` 查的是当前提供者注册时给的定义里的 `methods`，没有就回 `no-method`，不去碰实现对象上的其他属性（例如 `constructor`、内部的 `_state`）。
- **事件仍然广播**：窗口协议里所有窗口共用一个 `seq`，按窗口挑着发会让序号出缺口、窗口以为丢了事件去要快照。所以服务事件和别的事件一样发给所有窗口，由窗口里的代理分给本地的监听器。`service.on` 的作用是**有人要才发**：一个事件没有任何已连接的窗口要，宿主就不往 WebSocket 发（进程内的订阅者照常收到）。宿主按订阅者记（特权窗口按 label，带插件令牌的连接按「label + 插件」，受限宿主按「peer + 插件」），某个订阅者的最后一条连接断开时撤掉它的订阅，发的时候也顺手去掉已经不在连接里的；窗口重连后由代理把它的订阅重新发一遍。
- 窗口的身份只有 label，**任何窗口都能调任何服务**：同权模型下没有按窗口的权限，这和方案一致。真正要收紧的是 Rust 命令的 capability，不在这里。
- 窗口一侧的代理是 `@fuyu/plugin-base/client` 的 `createServiceProxy(call)`（`ServiceClient` 的同一套类型），用法见 v3-boundary.md「服务」。

### 窗口里的服务表（E36.3.27）

功能的界面部分之间互相调，用窗口里的服务表：`@fuyu/plugin-base/client/window-services` 的 `createWindowServices()`，浮屿的窗口里是 `src/desktop/ui/features/plugin-kernel/services.ts` 的 `windowServices`（每个窗口一份）。

- 和宿主同一套 `defineService` 定义、同一套错误码：`provide(定义, 实现, { owner: 插件 id })` 返回 `{ emit, dispose }`，`get(定义)` 返回和 `ctx.services.get` 一样的客户端（方法回 promise，`on(事件, 监听器)` 回取消函数）。
- **先找本窗口，再找宿主**：本窗口有提供者就直接调；没有时经 `attach` 接上的宿主代理（`runtime.ts` 连上宿主后接）走 WebSocket；都没有回 `not-ready`。所以 `FUYU_PLUGINS_V3` 没开、宿主没起时，同一个窗口里的服务照常能用。同一个名字本窗口和宿主都有时，用本窗口的。
- **跟着开关走**：`windowServices` 订阅了内置插件的开关表，拥有者被关掉时它提供的服务对调用方等于不存在（`not-ready`），正在等的调用回 `peer-gone`；打开后照常。提供者卸下（`dispose`）也一样。
- 超时、流式进度（`onProgress`）、提供者抛出带 `code` 的错误原样传给调用方，和宿主一致；错误是 `HostCallError`（`code`、`message`、`data`）。
- 取消（0.4.2-beta.1 起，C349）：调用时传 `signal`，中止后调用当场回 `canceled`；提供者从 `caller.signal` 得知调用方取消、超时或自己被卸下，好停掉手里的请求。发给宿主的调用不理 `signal`。
- 事件：本窗口的提供者 `emit` 直接分给本窗口的监听器；接上宿主后，同名事件也从宿主转过来。
- 测试 `packages/plugin-base/test/window-services.test.mjs`。

### 流式

声明了 `progress: true` 的方法（`translator/v1` 的 `rewrite`）可以分几次推中间结果：

- 提供者在实现里调 `caller.progress(片段)`，片段是 JSON；
- 进程内的调用方用 `options.onProgress` 收；
- 窗口这条路：宿主给调用它的**那一个连接**发 `{ type: "progress", id, data }`（`id` 是那次调用的 id），窗口的代理转给 `onProgress`。这是窗口协议里新的消息类型（只加，旧窗口不调这类方法就收不到）。它不进 `seq`、只发给一个连接：`host/sockets.mjs` 给 `onCall` 多传一个「回给这个连接」的函数，窗口带 `onProgress` 调时 `service.call` 的参数多一个 `progress: true`，宿主只在这时把片段转给那个连接（2026-12-11 起，E119.22）。没声明 `progress` 的方法带 `onProgress` 调，窗口的代理当场回 `unsupported`。受限插件宿主（`peer`）那条路还不转片段，回答照常。
- 经 Rust 的流式由 E36.3.3 定（计划里写的是「调用 id + 进度通知」），形状和这里一致：一个 id、多条片段、最后一个结果。

### Rust 那条路

- **宿主调 Rust**：不是服务，是 E36.3.3 的 `ctx.rust.call(方法, 参数)`，**只有内置插件能用**，别的插件回 `forbidden`（E36.3.18，见 [v3-boundary.md](v3-boundary.md)「宿主发给 Rust 的请求」）。内置插件把它包成服务（`translator/v1` 的实现里调 `ctx.rust.call("translator.translate", …)`），第三方插件和窗口用的是服务。
- **Rust 一侧怎么提供方法**（E36.3.4）：在领域的自由函数上标 `#[plugin_base::host_service("translator.translate")]`，同步或 `async` 都行，可以和 `#[tauri::command]` 叠在同一个函数上（原函数原样保留，Tauri 那边照旧）。例子是 `src/desktop/tauri/src/platform_support.rs` 的 `get_platform_support`（`app.platformSupport`）和 `src/desktop/tauri/src/plugin_kernel/methods.rs`。

  ```rust
  #[derive(Serialize)]
  #[cfg_attr(test, derive(ts_rs::TS))]
  pub struct Translated { text: String, engine: Engine }

  #[tauri::command]
  #[plugin_base::host_service("translator.translate", timeout_ms = 60000)]
  pub async fn translate_text(text: String, engine: Option<Engine>) -> Result<Translated, UserError> {
      let home = crate::home_dir::current().ok_or_else(|| UserError::new("internal", "…"))?;
      …
  }
  ```

  | 写法 | 宏做的事 |
  |---|---|
  | 普通参数 | 从调用的 JSON 对象里按 camelCase 名字取（`right_side` → `rightSide`），`Option` 的可以不传，多出的字段不管；类型不对回 `bad-params`，`message` 写明方法和字段，`data` 是 `{ method, field }`。参数必须是自己拥有的类型（`String` 而不是 `&str`） |
  | `inject(<参数>, …)` 列出的参数 | 不从 JSON 取，从 `Serve::manage` 放进去的状态里取一份克隆；没放的类型回 `failed` 并写明缺哪个类型 |
  | `AppHandle` | **编译不过**（E36.3.53）：`inject(app)`、或任何类型名是 `AppHandle` 的参数（注入的、从 JSON 取的、`&AppHandle` 都算），宏都用 `compile_error!` 拒绝。理由两条：服务要能在没有 Tauri 的地方运行和测试，以后还会挪到别的宿主；服务方法拿到 `AppHandle` 就绕开了插件权限，能直接调任何窗口和命令。要数据目录用 `crate::home_dir::current()`（返回 `Option<&Path>`，宿主起来前浮屿已经设好），例子是 `calendar/mod.rs` 的 `home_for_host`；要别的应用状态，放进不依赖 tauri 的类型里再 `Serve::manage`。方法体里怎么写见下一条 |
  | `call: &Call` 参数 | 这次调用本身：`call.progress(片段)` 推流式片段，`call.cancelled()` 看宿主是否已经不等了 |
  | 返回 `T` | `T` 编码成 JSON 回答；不能编码回 `bad-result`。不写返回值回 `null` |
  | 返回 `Result<T, E>` | `E` 要实现 `plugin_base::ServiceFailure`：`String`、`&str` 回 `failed`，`ServeError` 和自己实现了它的错误类型保留自己的码和 `data`（例如翻译的 `no-secret`）。`Result` 要写全两个类型参数，别名认不出来 |
  | `async fn` | 在工作线程上用应用给的运行时跑完（`Serve::block_on_with`，浮屿给的是 Tauri 的 `block_on`，没给时用 `pollster`）。超时、取消、panic 和同步的一样 |
  | `timeout_ms = …` | 这个方法的超时，默认 30 秒 |

- **方法体里也不直接用 `AppHandle`**（E36.3.30、E36.3.32）：理由同上一条宏拒绝参数，服务不依赖 tauri。写法：要数据目录用 `crate::home_dir::current()`；要发事件或调别的要 `AppHandle` 的代码，在模块的 `init(app)` 里登记一个 `OnceLock<Box<dyn Fn(…) + Send + Sync>>`，闭包里拿着 `app.clone()`，方法里只调这个闭包（例子是 `file_shelf/mod.rs` 的 `notify_island`、`announce_change`）。服务的状态结构体里也不要放 `AppHandle`。

  这条以前是硬性限制：`inventory` 登记让方法连同它直接或间接调到的代码都留在 Rust 测试程序里，走到 tauri 运行时就会导入 comctl32 v6 才有的 `TaskDialogIndirect`，没有 manifest 的测试程序在 Windows 上一启动就报 `0xc0000139`，一个测试都不跑（日历 c811bcbf、文件中转 dbe0cc6e 修过）。D77（#657）起 `src/desktop/tauri/build.rs` 给 Windows MSVC 上链接出的所有程序（`fuyu.exe`、examples、测试程序）用链接器嵌同一份带 Common-Controls v6 的 manifest（`src/desktop/tauri/windows-app-manifest.xml`，内容和 tauri-build 原来嵌进 `fuyu.exe` 的一样），测试程序不再因此起不来：dbe0cc6e 修之前的那份代码原样跑 Windows CI 报 `0xc0000139`，加上 manifest 后通过。只把 `emit_to` 留进测试程序并不会触发它，D77 试过。D159（#1623）起 comctl32 还改成延迟加载（`/DELAYLOAD:comctl32.dll`），程序启动时不再因为只有 v6 才有的函数起不来，manifest 照旧嵌；`scripts/release/comctl32-check.mjs` 在 Windows CI 和发版构建里核对启动时的导入表里没有只在 v6 才有的 comctl32 函数，延迟导入里也只留 `TaskDialogIndirect`（tauri 的 WebView2 出错对话框）。

- **登记和重名**：每个标记生成一条 `inventory` 登记，`Serve::registered()` 读出全部；两个函数用了同一个方法名时它返回错误，写明两边的函数路径和文件行号，`plugin_kernel` 启动时就报出来，插件内核不启动。浮屿自己的方法表就是 `Serve::registered()` 加上 Tauri 的 `block_on`（`plugin_kernel/methods.rs`；那里还 `manage` 了 `AppHandle`，但宏不让任何方法取它）。
- **生成的类型**：被标记函数的参数和返回值的类型在测试构建里派生 `ts_rs::TS`（`#[cfg_attr(test, derive(ts_rs::TS))]`，正式版不编译 `ts-rs`）。Rust 单元测试 `plugin_kernel::tests::the_generated_typescript_for_rust_methods_is_up_to_date` 把它们和方法表生成出来，和 `packages/plugin-services/src/generated/rust.d.mts`、`rust.mjs` 比对，不一致就失败；`pnpm gen:rust-types` 重写这两个文件。`rust.d.mts` 里是每个类型的声明和 `RustMethods`（`{ "<方法>": { params, result } }`），`rust.mjs` 是方法名清单 `RUST_METHODS`，都从 `@fuyu/plugin-services` 导出。`pnpm check` 里的 `check:rust-types` 不编译，只核对源码里标记的方法名和清单一致、生成的文本字段没有像密钥的名字（规则同 `check:secrets`，[v3-secrets.md](v3-secrets.md)）。
- **Rust 调服务**（例如以后托盘菜单要调 `timers/v1`）：Rust 发给宿主的请求里留一个方法名 `service.call`，参数和窗口的一样（`{ service, method, params }`），错误码一样。要不要做、什么时候做由 E36.3.3 或托盘菜单的子任务定；同步等待不能成环（边界规则 5），所以宿主在处理 Rust 的 `service.call` 时，提供者不能再同步等 Rust 的回答。

## 错误

全部是 `{ code, message, data? }`（边界规则 1），`message` 写明服务名和方法名：

| `code` | 什么时候 | 调用方怎么办 |
|---|---|---|
| `bad-params` | 服务名不合法，或 `service.call` 的参数不是 `{ service, method, params }` | 是调用方的 bug |
| `not-ready` | 现在没有这个服务的提供者：从没有过、还在启动、被停用、反复出错被自动停用、被安全模式拦下，都是这个。`data` 是 `{ service }` | 进程内的使用者应该 `inject` 它，那样根本不会启动；窗口看快照里的 `services` 等它出现，或给用户显示「这个功能没开」 |
| `no-method` | 当前提供者的定义里没有这个方法（窗口按名字调错了，或者对方提供的是更早的同一主版本、还没加这个方法） | 是调用方的 bug，或要求更新提供者 |
| `no-event` | 订阅或发出了定义里没有的事件 | 同上 |
| `peer-gone` | 调用发出后、回答之前，提供者被停用、换掉或宿主在停止 | 和边界规则 3 一样，立刻失败不等超时。可以等新的提供者出现后重试 |
| `timeout` | 超过方法的 `timeoutMs`（默认 30 秒；调用方可以用 `options.timeoutMs` 改短，不能改长）。`message` 写明服务、方法和等了多久 | 边界规则 4 |
| `bad-result` | 提供者返回了不能变成 JSON 的东西（只在窗口那条路上查，进程内靠类型） | 是提供者的 bug |
| 服务自己的码 | 提供者抛的错误带了字符串的 `code`（如 `limit`），原样传出，`data` 只有是 JSON 时才带 | 按服务的类型文件里列的码处理 |
| `failed` | 提供者抛的错误没有 `code` | 看 `message` |

提供者抛错**不算**插件出错，不计入「60 秒 5 次自动停用」：参数不对、没配密钥这类是正常的业务错误。提供者自己的 bug 让宿主进程层面出了没人接的异常时，照旧按调用栈记到它名下。

## 替换和冲突

沿用方案「服务的替换和冲突」，这里只写到服务这一层落在哪：

- **同一个名字只有一个提供者**：第二个提供者启动失败，状态 `failed`，错误写明「这个服务已经由插件 `<id>` 提供」（Cordis 的冲突 + `status.mjs` 的解释，保证清单第 6、7 条，不用新写）。
- **启用时就挑**：插件清单的 `provides`、`replaces` 在启用时检查，两个插件提供同一个服务时让用户选一个、停用另一个的这项服务。这是 E36.3.6（内置插件清单）和插件页的事；本页只要求清单里的 `provides` 写**完整的带版本名**（`translator/v1`），和这里的名字一一对应。
- **换掉提供者的时候**：旧提供者停用 → 它上面没回答的调用 `peer-gone`、`inject` 它的插件停下来回到 `waiting`、快照的 `services` 少一项；新提供者起来 → `inject` 它的插件重启、`services` 多一项。窗口的订阅和进程内拿着客户端的人不用重新订阅，后面的事件来自新的提供者。
- 内置的提供者和第三方的地位一样：换掉内置翻译服务只需让第三方插件声明 `replaces: ["translator/v1"]`（内置 `ai-services` 自动只让出 `translator/v1`、`ai/v1` 照常提供，第三方停用后自动接回），或停用内置的 `ai-services` 插件。

## 状态视图：在等哪个服务

- 插件状态里的 `waitingFor` 已经是 Cordis 的 `inject` 名，用了带版本的名字以后直接是 `["timers/v1"]`，不用改 `status.mjs`。
- 插件页显示等待的原因时，把 `waitingFor` 里的每个名字和快照的 `services`、内置插件清单（E36.3.6）的 `provides` 对一下，分成三种说法：「没有插件提供 `timers/v1`」「`timer` 插件提供它，但它已停用 / 出错 / 在安全模式里」「`timer` 插件正在启动」。
- 内置插件启动后一段时间（先定 10 秒）还在等，岛上报一条（方案的要求，界面等插槽，归内置插件那一轮）。
- `usage.services` 仍是这个插件提供的服务数。
- **谁调了哪个服务记进访问记录**（2026-12-03 起，E88.3.1）：`Services.invoke` 和 `get(…).on(event)` 按调用方插件记下服务名和方法（事件记成 `on(<事件>)`），窗口里的插件经令牌调的也算它的；提供方的方法在提供方的插件上下文里跑，它在里面联网、读文件记在提供方名下。宿主自己（`host`）和不带插件令牌的窗口调的不记。见 [kernel-plan.md](kernel-plan.md)「E88.3.1 访问记录」。

## 内置服务（这一轮先声明两个）

| 服务 | 方法 | 事件 | 说明 |
|---|---|---|---|
| `agents/v1` | `sessions()` → `{ sessions, others }`；`usage({ refresh? })`（60 秒）→ `{ claude, codex, extra?, prefs? }`；`focus({ provider, sessionId?, cwd?, title? })` → `{ found }`；`remoteHosts()` → `{ hosts }` | `changed`（`{ count, running?, waiting?, failed? }`）；`nextWaiting`（`{}`） | AI 代理的会话、用量和跳到会话窗口（2026-11-16 起，E36.3.37）。`nextWaiting` 由宿主的命令 `agents` 插件的 `next-waiting`（缺省快捷键 `Alt+Shift+W`，B100.3）发出，岛收到后依次跳到下一个等你的会话，没有时用 `reminders/v1` 提示。用量环（`claude-usage`，E36.3.39）的 Claude Code、Codex 两个环读 `usage()`，`agents` 关掉时回 `not-ready`，环的卡片写「需要打开 AI Agent 插件」。`sessions` 的每项 `{ key, provider, sessionId, title, cwd, phase, light, updatedAt, remoteHost, listed, unseen, compacting?, lastReply?, turnStartedAt?, failureReason? }`（`compacting` 只在会话正在压缩上下文时有，值是 `true`；2026-11-23 加的，收起条的水母读它。`lastReply` 是最后一条助手回复压成的一行，最多 120 字；`turnStartedAt` 是这一轮开始的毫秒时间；两个都是 2026-12-11 为手机远控加的，拿不到时不出现，见 [mobile-agent-protocol.md](mobile-agent-protocol.md)。`failureReason` 是 2026-12-15 E113.19.39 加的可选失败原因码：`quota` / `rateLimit` / `network` / `stopped` / `other`，只在 `phase` 为 `failed` 且能从会话记录判断出来时出现，变化同样触发 `changed`），`light` 是 Agent 页状态灯的判断（`needs`、`failed`、`yourTurn`、`working`、`stale`、`done`，E36.3.40 加的），`key` 是岛上用的 `<provider>:<sessionId>`；`others` 是只报状态、不列会话的代理（本机接口上报的、第三方写进状态文件或运行标记的；内置代理的状态灯不在里面，和岛上同一个口径）`{ id, name, phase, updatedAt }`。窗口那份是岛上算好的列表：含引导演示的会话，`listed` 是会话列表里显示的（过滤、隐藏后），`unseen` 是做完了还没看的；宿主那份直接读 Rust，`listed` 是没退出的会话，`unseen` 都是 `false`，列的时间范围跟岛上 Agent 列表最近一次读会话时用的「显示多久内的会话」一致（岛还没读过时按 24 小时）。`usage` 的每项 `{ updatedAt, fiveHour, sevenDay, models, plan, source, error, balance? }` 或 `null`，`error` 只给类别（`tokenExpired` 这类）；2026-12-15 起（E113.19.39）`agents.usage` 将 `antigravity`、`cursor`、`glm`、`kimi`（窗口类）及 `workbuddy`、`dsh`、`openrouter`、`newapi`、`sub2api`（余额类，附带可选 `balance: { available?, wallets?, credits? }`）放进 `extra` 返回（没有数据时不返回空壳，均无数据时省略 `extra`），2026-12-17 起支持可选 `{ refresh?: boolean }` 与可选 `prefs`，其中 `refresh: true` 在宿主层只给非受限调用方放行（受限插件经 `isRestrictedCaller` 降级为普通读取），未配置的套餐/中转站密钥在 Rust 侧对「无密钥」状态缓存 5 分钟并在保存或删除密钥时立即清除，避免反复查钥匙串。`focus` 的参数都是字符串，多给字段回 `bad-params`；宿主那份不弹「装编辑器扩展」的提示。`remoteHosts` 的每项和设置 → 远程里的一样，cc-connect 的远程电脑列表读它（E36.3.41）。宿主里由内置插件 `agents` 调 Rust 方法 `agents.sessions`、`agents.usage`、`agents.focus`、`agents.remoteHosts`、`agents.watch` 提供（有人订阅 `changed` 时才开启 Rust 按需监听，停用时显式关闭监听，收到 `agents.changed` 后约 150 ms 防抖去重再发 `changed`；监听线程在有会话运行或等确认时每秒查一次，闲着 3 秒，一分钟没变化放宽到 10 秒，岛刚按同一时间范围扫过时不另扫；Agent 关着时 Rust 回 `inactive`，宿主转成 `peer-gone`）；**窗口里也提供**：`src/desktop/ui/features/agent-status/plugin/services.ts`（拥有者 `agents`，在岛窗口和设置窗口登记，同样按约 150 ms 合并去重并发出 `changed`），中心图案、截图「发给 Agent」、会话环、用量环均调它。**AI 代理接入接缝**（2026-11-17 起，E36.4.5）：插件既可整体替换 `agents/v1`，也可通过宿主 `ctx.agentSources.register(spec)` 或窗口 `registerAgentSource(spec)` 注册外部 AI 代理来源（贡献 `sessions`、`others`、`focus` 与 `usage`），汇总进 `agents/v1` 并触发 `changed` 事件，插件停用后自动撤除。Agent 关掉时回 `not-ready` |
| `ai/v1` | `ask({ messages, system?, engine? })`（300 秒，流式，片段 `{ piece }`）→ `{ text, engine, local }`；`status({ engine? })` → `{ engine, ready, local, images }`（C191.2，只看密钥和地址配没配好、是不是本机，不发请求；`images` 是用户在「设置 › AI 服务」里把这个服务和模型标成「能看图」，C191.4；E95 起宿主侧也从 `settings.json` 读取并返回真实值） | 无 | 多轮 AI 问答（2026-11-30 起，C191.1），2026-12-07 起（C221 / C232）改由内置插件 `ai-services` 提供（关闭快捷翻译不影响 `ai/v1`），用「设置 › AI 服务」里的服务、模型和密钥；`messages` 是 `[{ role: "user" \| "assistant", text?, images? }]`，`images` 是 PNG / JPEG / WebP 的 data URL，只能放在 `user` 里；`local` 表示请求发往本机。没放进 `translator/v1`，是为了不让替换翻译服务的插件多实现一个方法；插件注册的翻译引擎不支持问答（`unsupported`）。上限和错误码见 contracts.md「其他」C191.1 |
| `ask/v1` | `open({ text? })` → `{ opened: true }` | `open`（`{ text }`） | 岛上快问（2026-12-01 起，C191.2），由内置插件 `ask` 提供（默认关）：让岛打开快问页并把 `text`（最多 4000 字）填进输入条；快捷键 `Alt+Shift+A` 触发时 `text` 为空。划词动作条（C191.3）可以经它把选中文字交给快问 |
| `text-actions/v1` | `open({ text? })` → `{ opened: true }`；`actions({ text, locale? })` → `{ actions: [{ id, label, note, icon }] }`；`run({ id, text, locale? })` → `{ text }`（30 秒） | `open`（`{ text, unsaved? }`，`unsaved: true` 表示剪贴板存不全、没有取选中的文字，这时 `text` 是空的） | 划词动作条（2026-12-01 起，C191.3），由内置插件 `text-actions` 提供（默认关）：`open` 让岛打开「划词」页；`actions` / `run` 列出并执行插件用 `clipboardActions.register({ surfaces: ["selection"] })` 登记的文本动作（`match` 用 `{ id: "selection", kind: "text", text }` 判断）。`text` 最多 2 万字 |
| `actions/v1` | `list()` → `{ actions, broken }`；`get({ id })`；`save({ doc })`；`remove({ id })` → `{ removed }`；`run({ id, input?, params?, surface?, runId?, confirmed? })`（75 秒）→ `{ runId, actionId, state, output, shown, ai, error, … }`；`cancel({ runId })` → `{ canceled }`；`secrets({ id })`、`setSecret({ id, name, value })`、`removeSecret({ id, name })` → `{ names, missing }` | `changed`（`{ ids }`）、`run`（`{ runId, actionId, surface, state, step?, result? }`） | 动作的执行器（2026-12-01 起，E84.2），由内置插件 `actions` 提供（默认开）：读写插件数据目录里的动作文件（写之前用 `@fuyu/plugin-market/actions` 校验，不过回 `invalid`），逐步执行，`state` 为 `needs-params`、`needs-secrets`、`needs-confirm` 时由调用方问完再带 `params`、`confirmed` 重跑。密钥值从不返回。字段和错误码见 [actions.md](actions.md) 第十八节 |
| `clipboard.actions/v1` | `actions({ item, surface?, locale? })` → `{ actions: [{ id, label, note, icon, group, keywords, order }] }`；`run({ id, item, surface?, locale? })`（75 秒）→ `{ text }` | `changed`（`{}`） | 剪贴板动作的跨进程桥（2026-12-01 起，E84.2），由内置插件 `clipboard` 提供：列出并执行宿主里经 `clipboard.actions` 接缝注册的动作（含动作执行器注册的 `action:<id>`），剪贴板窗口打开 `Ctrl+K` 面板时调它。`item` 是 `{ id, kind, text, masked? }`，`text` 最多 20 万字 |
| `cc-connect/v1` | `targets({ host })`（60 秒）→ `{ exe, running, projects }`；`send({ host, project, key, text })`（60 秒）→ `{ sent }` | 无 | 经 cc-connect 发手机推送、列推送目标（2026-11-16 起，E36.3.41）。**只在窗口里**：定义在 `src/desktop/ui/lib/cc-connect/service.ts`（内部服务，不进公开的 `@fuyu/plugin-services`），由 `src/desktop/ui/features/cc-connect/plugin/services.ts` 在每个窗口提供（拥有者 `cc-connect`）。`host` 为 `""` 是本机，其他是 AI Agent 页加的远程电脑；程序路径由 cc-connect 自己读（插件配置 `path`、`fuyu-cc-connect-remote-paths`）。`projects` 的每项 `{ name, agent, chats: { key, platform, userName }[] }`。原生错误回 `failed`，`data.reason`、`data.args`、`data.detail` 是原来的码和参数，调用方用 `ccConnectReason` 换回去显示中英文提示；参数不对回 `bad-params`。手机推送（`agent-status/push`）经它发送和列目标；cc-connect 关掉时回 `not-ready`，推送设置写「cc-connect 手机连接没打开」 |
| `calendar/v1` | `events({ refresh? })`（60 秒）→ `{ events, problems, fetchedAt, fromMs, toMs, sourceCount }`；`sources()` → `{ sources: [{ id, kind, name, host }] }` | `changed`（`{}`） | 读日程（2026-11-15 起，E36.3.30）。读的是岛上日历页看到的同一份：上个月初到下个月底，Rust 缓存 15 分钟，`refresh: true` 重新读。`events` 每项 `{ uid, title, startMs, endMs, allDay, location, meetingLink, calendar }`；读不到的日历不让整个调用失败，记进 `problems`（`{ sourceId, reason, message }`，`reason` 是原来的错误码，如 `calendar.linkExpired`）。**接口里没有密钥**：订阅链接和 CalDAV 密码只在 Rust 里用，`sources` 只给名字和主机名，不给账号和地址；添加、删除日历照旧走设置窗口的命令。宿主里由内置插件 `calendar` 调 Rust 方法 `calendar.events`、`calendar.sources` 提供；**窗口里也提供**：`src/desktop/ui/features/calendar/plugin/services.ts`（拥有者 `calendar`），岛上日历页与会前提醒经 `useCalendar.ts` 统一调它（E36.4.4）。**日历来源接缝**（2026-11-17 起，E36.4.4）：插件既可整体替换 `calendar/v1`，也可通过宿主 `ctx.calendarSources.register(spec)` 或窗口 `registerCalendarSource(spec)` 注册新的日历来源（日程与内置 ICS/CalDAV 按时间合并去重，单个来源抛错记入 `problems`），注册或卸载时发 `changed` 事件 |
| `clipboard/v1` | `history({ limit? })` → `{ items: [{ id, text, truncated, copiedAt, favorite }] }`；`copyText({ text })` → `{ ok: true }`；`pasteText({ text, enter? })` → `{ ok: true }` | 无 | 读剪贴板历史里最近复制的文字（2026-11-16 起，E36.3.34）以及复制/粘贴文字（2026-11-17 起，E36.4.6），第 6 阶段去掉第 2 版的 `clipboard.history` 时第三方插件改用它。新的在前，`limit` 1–50、默认 20，别的值或多给字段回 `bad-params`；不含图片和文件，打码的条目只给打码后的预览，超过 4000 字截断（`truncated: true`）。`copyText` 写入系统剪贴板，并记进剪贴板历史置顶（宿主和窗口里的提供方都先写系统剪贴板，记历史失败不算失败，E84.9、E84.10），文字为空或只有空白回 `bad-params`；`pasteText` 直接粘贴文字并可选回车（`enter?: boolean`），文字为空或多给字段回 `bad-params`。宿主里由内置插件 `clipboard` 调 Rust 方法 `clipboard.history`、`clipboard.copyText`、`clipboard.pasteText` 提供（剪贴板关着时 Rust 回 `inactive`，宿主转成 `peer-gone`）；**窗口里也提供**：`src/desktop/ui/features/clipboard/plugin/services.ts`（拥有者 `clipboard`），宿主没开也能用。**剪贴板动作接缝**（2026-11-17 起，E36.4.6）：插件既可整体替换 `clipboard/v1`，也可通过宿主 `ctx.clipboardActions.register(spec)` 或窗口 `registerClipboardAction(spec)` 注册剪贴板动作（支持 `label`、`note`、`keywords`、`group`、`surfaces`、`match(item)` 与 `run(context)`；`surfaces` 缺省 `["clipboard"]`，写 `"selection"` 的经 `text-actions/v1` 出现在划词动作条，C191.3），接入剪贴板弹窗 `Ctrl+K` 动作面板与岛上剪贴板行菜单，插件停用后自动撤除。剪贴板关掉时回 `not-ready` |
| `file-shelf/v1` | `list()` → `{ items }`；`add({ paths })` → `{ items }`；`drag({ paths })` → `{ dropped }` | 无 | 文件中转（2026-11-15 起，E36.3.32），截图和录屏的「加进中转」调 `add`（2026-11-16 起，E36.3.35），C222 起新增 `drag({ paths })` 从岛窗口直接发起原生系统文件拖出。`items` 每项 `{ id, path, name, isDir, size, addedAt, pinned, missing, unreachable }`，和岛上文件中转页看到的同一份；`paths` 是 1–20 个绝对路径，不存在的跳过（`drag` 全部不存在时报错），形状不对回 `bad-params`。服务名按命名规则用短横线，JS 里导出名是 `fileShelfV1`。宿主里由内置插件 `file-shelf` 调 Rust 方法 `fileShelf.list`、`fileShelf.add`、`fileShelf.drag` 提供（`add` 加完让岛重新读，`drag` 经 `init` 闭包调用原生拖出，方法体不碰 `AppHandle`）；**窗口里也提供**：`src/desktop/ui/features/file-shelf/plugin/services.ts`（拥有者 `file-shelf`），宿主没开也能用。文件中转关掉时回 `not-ready`。另：截图插件（`screenshot`）在宿主与窗口开放**截图后动作接缝**（`ctx.screenshotActions.register(spec)` / `registerScreenshotAction(spec)`，E36.4.7），插件注册的截图后动作按 `order` 显示在截图通知卡片与截图历史面板上，插件停用后自动移除 |
| `lyrics/v1` | `lookup(query)`（30 秒）→ `{ source, lrc, translation? } \| null`；`sources()` → `{ sources: [{ id, label?, builtin?, order }] }` | `changed`（`{}`） | 查同步歌词（2026-11-17 起，E36.4.3）。`query` 收 `{ title, artist?, album?, durationMs?, folder?, online?, chinese?, trackId?, sourceApp? }`（`sourceApp` 是当前播放器，2026-11-20 起，C153：内置源据此决定要不要问 Apple Music），`title` 必填非空字符串，多给字段回 `bad-params`。内置 `music` 插件在宿主（`src/desktop/ui/features/media/host/index.mjs`）和窗口（`src/desktop/ui/features/media/plugin/services.ts`，拥有者 `music`）提供它：宿主里内置源走 Rust 方法 `lyrics.lookup`（2026-12-01 起，E84.11；之前没登记，宿主里一走到内置源就失败），和窗口用的 `get_lyrics` 命令是同一段查找，音乐关着时 Rust 回 `inactive`，宿主转成 `peer-gone`；宿主读不到设置，所以不问 Apple Music，窗口按设置 `lyricsAppleMusic` 决定。`useLyrics.ts` 统一经 `windowServices.get(lyricsV1).lookup(...)` 查歌词并订阅 `changed` 事件重查。**歌词来源接缝**：插件既可整体替换 `lyrics/v1`，也可通过宿主 `ctx.lyricsSources.register(spec)` 或窗口 `registerLyricsSource(spec)` 注册自定义歌词来源（`order < 50` 或 `beforeBuiltin: true` 优先于内置源，否则作为内置源未命中时的兜底；单源抛错自动隔离跳过），注册或停用时发 `changed` 事件 |
| `media/v1` | `nowPlaying()` → 当前在放什么；`playPause()`、`next()`、`previous()`、`seek({ positionMs })` → 操作后的同一形状 | 无 | 读当前在放什么、播放控制（2026-11-16 起，E36.3.33）。回答 `{ available, playing, audible, title, artist, album, sourceApp, sourceFrontmost, positionMs, durationMs, canSeek, canNext, canPrevious, updatedAt }`：`playing` 是播放器报的「在播放」，`audible` 是系统真的在出声（Windows 读输出电平，Mac 同 `playing`）；`sourceFrontmost` 是播放软件现在是不是最前面的应用（E66.12 起，旧版浮屿没有这个字段，当作 `false`；Mac 按应用包比较，Windows 按前台窗口的进程名比较，认不出来源时是 `false`）；没有封面、音量和会话列表（岛上的音乐页照旧走原来的命令）。控制作用在系统当前的媒体会话上，不选会话；`positionMs` 是从 0 起的整毫秒，形状不对回 `bad-params`。Agent 读「在放音乐」、收起时的保持以后改调 `nowPlaying`；要「变了就通知」时再加 `changed` 事件。宿主里由内置插件 `music` 调 Rust 方法 `media.nowPlaying`、`media.playPause`、`media.next`、`media.previous`、`media.seek` 提供（音乐关着时 Rust 回 `inactive`，宿主转成 `peer-gone`）；**窗口里也提供**：`src/desktop/ui/features/media/plugin/services.ts`（拥有者 `music`），宿主没开也能用。音乐关掉时回 `not-ready` |
| `messages/v1` | `sources()` → `{ sources: [{ id, label, builtin, enabled, unreadCount, pending, order, replacedBy? }] }`；`notify(notice)` → `{ shown, receivedAt }`；`clear({ source? })` → `{ ok: true }` | `changed`（`{}`）、`arrived`（到达通知）、`action`（`{ pluginId, source, action }`） | 消息来源与到达通知（2026-11-17 起，E36.4.8）。内置插件 `messages` 在宿主（`src/desktop/ui/features/messages/host/index.mjs`）和岛窗口（`src/desktop/ui/features/messages/plugin/services.ts`，拥有者 `messages`）提供它，内置 `qq`、`wechat`、`qqMail` 三个来源保持在一个 `messages` 插件下按统一消息来源契约登记。**消息来源接缝**：插件既可整体替换 `messages/v1`，也可通过宿主 `ctx.messageSources.register(spec)` 或窗口 `registerMessageSource(spec)` 注册新消息来源（如飞书、Slack）或按同名 `id`（如 `qqMail`）替换单个内置来源，或调 `notify(notice)` 推送新消息进岛上收起条预览、下方横幅与到达面板，停用后自动恢复原来源。**宿主里的 `notify`**（2026-11-19 起，E76）：宿主的提供方把规范化后的通知经 E60.16 的岛窗口通道（`island.request`，`action: "notify"`）交给岛窗口，岛窗口调 `deliverNotice` 显示并把真实的 `shown` 经 `island.result` 回给宿主；岛窗口 3 秒（`ISLAND_NOTICE_TIMEOUT_MS`）内没回话或回了错误时 `shown: false`，不报错；没连上、中途离开或页面还没就绪时交给提醒出口的宿主方法 `messages.notify`（2026-12-13 起，规则见 [headless-kernel-plan.md](../headless-kernel-plan.md)「提醒出口怎么用」），岛关着就发系统通知。岛窗口显示宿主转来的通知时不再本地发 `arrived`（宿主已经发过），这条通知上的按钮经 `island.noticeAction` 回到宿主，由宿主的提供方发 `action`。转发通知和收按钮的 `ctx.island.notify` / `ctx.island.onNoticeAction` 只给内置插件，第三方插件的 `ctx.island` 只有 `open`。**用户静音**（2026-11-19 起，E77.7）：用户在插件页把某个插件的「岛上提醒」关掉后，`pluginId` 是它的通知不在岛上显示，`notify` 回 `shown: false`，`arrived` 照发；两条路（岛窗口里的 `notify`、宿主转来的）都在岛窗口的 `features/messages/plugin/services.ts` 拦，名单是 `localStorage` 的 `fuyu-plugin-notice-mutes`（见 [contracts.md](../contracts.md)）。通知不写 `pluginId` 时用的是 `source`，和插件 id 不同就匹配不上，所以插件应当把 `pluginId` 写成自己的包名 |
| `reminders/v1` | `push({ id, source, icon, title, detail?, snoozable? })` → `{ shown }` | 无 | 只在主窗口的服务表里（窗口服务，2026-11-15 起，E36.3.28）：计时器插件在 `src/desktop/ui/features/timer/plugin/services.ts` 提供（拥有者 `timer`，`main.tsx` 的 glob 收集，只在没有 `?window=` 的岛窗口登记），把提醒放进岛上的提醒队列；`icon` 只收 `stand`、`eye`、`water`、`stretch`、`coffee`、`bell`、`flag`。待办的到期提醒调它，计时器关掉时拿到 `not-ready`，提醒不显示。2026-12-13 起（E113.11.3）队列在内核里；插件在宿主里调 `push` 时，岛窗口关着就发系统通知，被静音的插件返回 `shown: false` |
| `screenshot.actions/v1` | `list()` → `{ actions }`；`run({ id, context })`（60 秒）→ `{ message, dismiss }` | `changed`（`{ actions }`） | 宿主里登记的截图后动作（2026-11-20 起，C150.11）。由内置插件 `screenshot` 在宿主里提供：`list` 列出宿主里 `ctx.screenshotActions.register` 登记的动作，每项 `{ id, label, icon, order, disabled, disabledTitle, keeps, readsText? }`（`readsText: true` 表示动作要图里的文字：截图还没有文字时，窗口先用本机 OCR 识别，结果作为 `context.text` 传给 `run`）；`run` 在宿主里运行，`context` 是 `{ path, saved, thumbnail, text, source, locale }`（`source` 是截图开始时前台的 `{ app, title, url }` 或 `null`，`locale` 是 `zh-CN` 或 `en`）。截图卡片和截图历史面板把它和窗口里登记的合起来列（同一个 `id` 以窗口的为准），点了宿主的动作就经它运行。动作声明 `keeps: true` 时，窗口先让 Rust 把截图复制进 `screenshots/kept/`，再把复制后的路径交给动作。没有这个动作回 `not-found`，动作停用回 `disabled` |
| `timers/v1` | `list`、`start`、`pause`、`resume`、`extend`、`remove`、`dismissRinging`、`adopt` | `changed`（全部计时器和宿主当前时间）、`due`（到点的那个） | 计时规则用 `src/desktop/ui/features/timer/timers.ts` 的纯函数（E36.3.5）。`Timer` 的形状和 `timers.ts` 一致；类型包不能 import `src/`，E36.3.5 加一条类型测试核对两边相同。超过 12 个回 `limit`，找不到 id 回 `not-found`；`adopt({ timers })`（E36.3.48）把升级前 `localStorage` 里 `fuyu-timers` 尚未存在于宿主的条目一次性并入 `plugins-v3/data/timer/timers.json`（期间已到点的倒计时当场置 `alerted` 并发 `due`）。岛上计时器界面和引擎经它驱动（E36.3.48）；宿主没启用时（如正式通道默认未开 `FUYU_PLUGINS_V3`）窗口内回退提供同名服务 |
| `kernel.notices/v1` | 无 | `notice`（`{ topic, data }`） | **内部服务**，把内核（Rust）的「某处变了」转给内置功能（2026-12-22 起，C312），由内核模块 `plugin-kernel` 提供（`src/desktop/ui/features/plugin-kernel/host/noticesHost.mjs`），不进公开的 `@fuyu/plugin-services`。内置功能不能新增 `ctx.rust` 调用，要收内核的通知就走它：在 `KERNEL_NOTICE_RECEIVERS` 加一行「主题 → 收的插件 id」，再在自己的宿主部分调 `onKernelNotice(ctx, 主题, 回调)`。只发给表里写的插件，别的插件监听不到，第三方也不能顶替。现有主题：`todos.changed`（`{ date, noteOnly? }`，给 `todos`；`noteOnly` 为 `true` 表示只改了今天的笔记） |
| `kernel.countdowns/v1` | `standby({ timers, merged })`（120 秒）→ `[{ id, durationMs, dueAt, outcome }]` | 无 | **内部服务**，计时插件把还在走的倒计时告诉内核、取回内核兜底响过的记录（2026-12-23 起，D295 的后续），由内核模块 `plugin-kernel` 提供（`src/desktop/ui/features/plugin-kernel/host/countdownsHost.mjs`），不进公开的 `@fuyu/plugin-services`。参数、返回和错误码原样转给 Rust 方法 `timers.standby`（[data-sync.md](../contracts/data-sync.md)）。只有内置插件 `timer` 的宿主部分能调，窗口、手机和别的插件一律回 `forbidden`，第三方也不能顶替。计时插件等到这个服务在了才报到，服务重新提供时再报一次 |
| `todos/v1` | `list({ date? })` → `{ date, todos, scheduled, activeTodoId, archived? }`；`days({ from, to })` → `{ days }`；`add({ title, date?, project?, note? })` → 新的待办（`note` 最多 1000 字，排到以后的日子时不带，C150.11）；`update({ id, title?, completed?, addFocusMinutes? })`（`addFocusMinutes` 是 1–600 的整数，给这条待办加专注分钟数，一次最多加从上次记到现在经过的分钟数，C140.5）；`remove({ id })` → `{ id }`；`note({ date? })` → `{ date, note, archived? }`；`setNote({ note } \| { append })` → `{ date, note }` | `changed`（`{ date }`） | 待办和每日笔记（2026-11-16 起，E36.3.38）。方法和形状同本机接口的 `todos.*`、`note.*`（[local-api.md](../../features/local-api.md)）：不传 `date` 是今天，传过去的日子读归档、传以后的日子读排期；`add` 的 `date` 晚于今天就排到那天，早于今天回 `bad-params`；`project` 是可选的项目名（多于 20 个字截断）。错误码：参数不对 `bad-params`，找不到待办或归档 `not-found`，待办存在窗口里（`todos.json` 用不了）时宿主那份回 `unavailable`。宿主里由内置插件 `todos` 调 Rust 方法 `todos.list`、`todos.days`、`todos.add`、`todos.update`、`todos.remove`、`todos.note`、`todos.setNote` 提供（Rust 方法体里不碰 `AppHandle`，通知岛和第 2 版插件用 `init` 时登记的闭包）。宿主那份的 `changed` 来自 Rust 的宿主事件 `todos.changed`，由 `plugin-kernel` 经 `kernel.notices/v1` 转来（2026-12-22 起，C312）：待办、排期、归档、今天的笔记或正在做的那条存进 `todos.json` 后就发，只改了笔记本不发；第一次立刻发，之后 300 毫秒内的合成一次；只写今天的笔记时，停笔 1.5 秒后才发一次。它只说「变了」，要内容再调 `list`；收到后不要无条件写回待办，不然会一直互相触发。**窗口里也提供**：`src/desktop/ui/features/todos/plugin/services.ts`（拥有者 `todos`，只在岛窗口登记），走岛上的待办列表，`changed` 在今天的待办、排期或笔记变了时发，岛窗口只听自己这份，不再收宿主那份；日历（读带时间的待办、在某天加待办）和本机接口（`todos.json` 用不了时由岛来答）调这一份。本机接口在 Rust 里走 `todos.*` 宿主方法背后的同一个入口，`todos` 关着时回 503（E36.3.43）。待办关掉时回 `not-ready` |
| `translator/v1` | `translate`（120 秒）、`rewrite`（120 秒，流式，片段 `{ piece }`）、`engines` | `changed`（`{}`） | **接口里没有密钥**：没有存、取密钥的方法，`engines` 只回每个引擎 `{ engine, hasSecret, label?, defaultModel? }`；保存密钥照旧走窗口的 `invoke("save_translation_secret")`（只进不出），翻译时 Rust 自己读（E36.3.7、E36.3.8）。`engine` 可选，只收 `{ engine, model }`，多给的字段回 `bad-params`；不传时窗口和宿主都用设置里选的引擎和模型（E95 起宿主经 Rust 读 `<fuyu_home>/settings.json` 里的 `fuyu-translation-settings`，同时按服务与模型透传思考深度，并在选中插件引擎时路由到注册表；没读到时退回 DeepSeek）。**自定义接口用 Rust 存的地址**（2026-11-15 起，E36.3.20）：`engine: "custom"` 可以选，地址是用户在「设置 › AI 服务」里填的、由窗口交给 Rust 存在凭据里的那个（`save_translation_custom_address`，只进不出），Rust 给宿主的入口照旧没有地址参数，调用方给的地址进不来（[v3-secrets.md](v3-secrets.md) 原则 7）。没填地址回 `no-address`（`data.reason` 是 `translation.noAddress`）。没配密钥回 `no-secret`。**由内置插件 `ai-services` 提供**（2026-12-07 起由 `translation` 拆出，C221 / C232；关闭快捷翻译不影响 `translator/v1`）：宿主侧由 `src/desktop/ui/features/ai-services/host/index.mjs` 提供，**窗口里也提供**：`src/desktop/ui/features/ai-services/plugin/services.ts` 往每个窗口的服务表里放一份（拥有者 `ai-services`），翻译窗口、岛内翻译面板、划词快捷翻译、剪贴板 AI 改写、截图翻译均统一调它（E36.4.2、C221）。**翻译引擎接缝**（2026-11-17 起，E36.4.2）：插件既可通过 `replaces: ["translator/v1"]` 整体替换 `translator/v1`（`ai-services` 自动只让出 `translator/v1`、保留 `ai/v1`），也可通过宿主 `ctx.translatorEngines.register(spec)` 或窗口 `registerTranslationEngine(spec)` 注册新的翻译引擎（含 `label`、`defaultModel`、`translate` 与可选流式 `rewrite`），注册或卸载时发 `changed` 事件，「设置 › AI 服务」下拉框自动列出 |

## 代码在哪

包已接进 pnpm workspace（`pnpm-workspace.yaml`、根 `package.json` 的 `dependencies`、`packages/tsconfig.json`），测试按包名 `@fuyu/plugin-services` import；`plugin-base` 只有测试 import 它，源码不依赖。

| 东西 | 位置 | 状态 |
|---|---|---|
| `defineService`、`isServiceDefinition`、方法名规则和声明时的类型检查（`MethodTable` 等） | `packages/plugin-base/src/services.mjs` / `.d.mts`（子路径 `@fuyu/plugin-base/services`，宿主共享）；`packages/plugin-services/src/define.mjs` / `.d.mts` 只转出 | E36.3.17，已做 |
| 用服务的类型（`ServiceClient`、`ServiceImpl`、`ServiceProvider`、`Json` 等）、`ctx.services` 的类型 | `packages/plugin-base/src/services.d.mts`、`src/index.d.mts` | 已做 |
| `SERVICE_CALLS`、`SERVICE_TIMEOUT_MS` | `packages/plugin-base/src/protocol.mjs` / `.d.mts`，宿主、窗口的代理和 `services.mjs` 都引这一份 | 已做 |
| `SERVICE_NAME` | `packages/plugin-manifest/src/names.mjs`（子路径 `@fuyu/plugin-manifest/names`，不碰 Node 模块，窗口也能用），`protocol` 转出 | E36.3.17，已做 |
| 内置服务的声明 | `packages/plugin-services/src/services/<名字>.mjs` / `.d.mts` | 这一轮：`timers`、`translator`；`reminders`（E36.3.28，窗口服务） |
| 测试 | `packages/plugin-services/test/define.test.mjs`（经转出测 `defineService`，已在 `pnpm test` 的范围里）、`types.check.mts`（在 `pnpm check:packages-types` 里）；`packages/plugin-base/test/services.test.mjs` 核对转出的是同一个函数、正则只有一个 | 这一轮 |
| 宿主的服务表和窗口分发 | `packages/plugin-base/src/host/services.mjs`；`kernel.mjs` 装上访问器、`main.mjs` 的 `onCall`、快照和增量接上；测试 `packages/plugin-base/test/services.test.mjs` | 第二步，已做（Rust 来的 `service.call` 留给 E36.3.3；窗口来的 `progress` 2026-12-11 随 E119.22 做了，测试 `test/sockets-progress.test.mjs`） |
| 窗口的代理 | `packages/plugin-base/src/client/services.mjs`，测试 `test/service-proxy.test.mjs` 和 `services.test.mjs` 里经真 WebSocket 的那条 | 已做 |
| 窗口里的服务表 | `packages/plugin-base/src/client/window-services.mjs`（子路径 `@fuyu/plugin-base/client/window-services`），浮屿的接线在 `src/desktop/ui/features/plugin-kernel/services.ts`、`runtime.ts`；测试 `test/window-services.test.mjs` | E36.3.27，已做 |
| Rust 生成的类型 | `packages/plugin-services/src/generated/`（`rust.d.mts`、`rust.mjs`），生成脚本 `scripts/plugins-v3/gen-rust-types.mjs`，宏在 `src/desktop/tauri/crates/plugin-base-macros` | E36.3.4，已做 |

`plugin-base` 的源码**不 import `@fuyu/plugin-services`**（依赖是反过来的，`plugin-services` 依赖 `plugin-base`）：`plugin-base` 是要单独开源的基座，不能依赖浮屿的服务名单。它按形状认定义（`{ name, methods, events }`，和 `isServiceDefinition` 同一套检查）。

## 还没做的

- Rust 调服务（Rust 发 `service.call`）：随 E36.3.3 之后要用它的子任务（托盘菜单）。
