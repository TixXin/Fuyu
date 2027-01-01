---
status: accepted
last_reviewed: 2026-12-30
---

# 第 4 版怎样接入 Node 插件

> 状态（2026-12-30）：**主线已实现。** 清单的 `runtime`、Node 宿主（`app/sandbox/src/node/`）、按需下载并核验官方 Node（`app/market/src/node.rs`、`app/market/src/program/`）、开发包 `@fuyu-app/plugin`（`sdk/node/`）和命令行都有了，写法看[给作者的文档](../../plugins/next/start-node.md)。旧插件的迁移工具没有做，手动改的办法见[从第 3 版迁移](../../plugins/next/from-v3.md)。正文是 12-26 的提案，「现状」和行号都是那天的。

**12 月 26 日已定**　开发者可以选 Rust 插件（编成 Wasm）或 Node 插件。两种都正式支持。先把基座、设置菜单、插件管理、市场和开发工具做好。官方插件暂不加功能。安装包不带官方插件，主程序里不放具体功能，不设插件权限。

清单和市场目录都叫 `runtime`，只认 `"rust"` 和 `"node"`。缺字段按 `"rust"`，写错就报错。市场和设置都显示「Rust 插件」或「Node 插件」。这几条取代[原方案](v4-rust-plugins.md)和[旧 GPUI 计划](../history/gpui-shell-plan.md)里冲突的说法。

**建议先做什么**　安装包只带很小的宿主脚本。首次安装 Node 插件时再下载一份官方 Node。运行中的 Node 插件共用一个独立进程，每个插件各用一个工作线程（Worker）。两种插件交同一棵界面树，主程序用 GPUI 画。先做旧后台的迁移工具，暂不嵌网页。理由是按需打开的网页能保住不少页面，却接不住一直显示的收起条。

下文是提案。标了源码位置的是本次核对的现状。`app/`、`sdk/` 相对 `src/fuyu/`，同段的短文件名沿用前一个目录。代码行号按本地提交 `1b57b129e`。旧版只用来对照，新版不引用旧目录。

## 1. 只在启动时选一次

```text
岛、设置、快捷键 → Kernel → 每个插件的 Unit → Runner::launch
                                          ├─ rust → 现有 Sandbox → wasmi
                                          └─ node → Node 宿主 → 每个插件一个 Worker
两边都用 Running::turn 收 Inbound[]，用 Hears::answer 交回 Outbound[]
```

| 位置 | 现状 | 要改的地方 |
|---|---|---|
| `sdk/api/src/manifest.rs:114–164`，`app/kernel/src/package.rs:12–43` | `Manifest` 留了 `extra`。`Package::read` 只找 `plugin.wasm`，找不到会留下 `code: None` | 加有默认值的 `Runtime` 枚举。按它确定唯一入口。Node 必须有 `plugin.mjs`，Rust 代码包必须有 `plugin.wasm`。拒绝双入口、错入口。继续允许明确的纯资源包不带代码。`app/kernel/src/copy.rs:19–30` 比较副本也按选中的入口读 |
| `app/kernel/src/runner.rs:5–61`，`unit/phase.rs:101–163`（同在 `app/kernel/src/`） | `Launch` 有代码路径、数据目录、内存、来源和录像路径。`Runner` 交回 `Running` | `Launch` 加 `runtime`，由清单赋值。同步改所有构造处和假实现。插件 id、来源、实例号由 Rust 决定。`official` 和 `runtime` 各管一件事 |
| `app/fuyu/src/engine.rs:225–227`，`app/sandbox/src/sandbox.rs:232–255,273–305` | `Options.runner` 接的是 `Sandbox`，它已实现 `Runner` | 在 `Sandbox::launch` 选执行器。Rust 走原路，Node 交给同包新增的进程管理代码。入口把已校验的程序路径和宿主脚本交给它。下载归 `app/market`，内核不依赖下载器、GPUI 或 Node |
| `app/kernel/src/unit/phase.rs:36–50,753–761`，`app/kernel/src/install.rs:206–237` | 首装启用会唤醒，`Unit` 可先闲置，空闲会收起 | 保留内核的启用、`start_if`、安全模式和唤醒规则。只有真的收到 Node 的 `launch` 才起进程。浏览市场、看清单、只装 Rust 都不启动 Node |

### 从拉起到关掉

1. 首个 `launch` 在后台启动绝对路径的 Node，参数是随主程序发布的宿主脚本。并发启动共等一个结果。开发版可显式指定本地 Node。正式版只用已核对的那份。主程序不执行插件脚本，界面线程不等下载或握手。
2. Rust 先接管子进程，再让它读插件。宿主报传输版本、Node 版本和可用能力。建议单独给冷启动 60 秒上限，记录阶段。握手失败，关闭并回收进程，返回 `Refusal::Failed`。缺运行时先在安装或恢复阶段解决，别让内核的重试反复下载。旧版的启动与心跳可对照 `src/desktop/tauri/src/plugin_kernel/mod.rs:282–320,551–583` 和 `src/desktop/tauri/crates/plugin-base/src/supervisor.rs:285–314,406–445,479–550`。
3. 进程就绪后，Rust 分配 `copy`，登记这次的 `Hears`，发 `LOAD`，返回 `Running`。`LOAD` 只给当前实例的入口绝对路径、数据目录和内存预算。宿主主线程管管道、Worker、计时和配额。Worker 用文件 URL 导入入口，取默认导出。载入期间按序暂存首批，失败报 `Fault::Load`。内核在拿到 `Running` 后发 `Inbound::Start`，插件须在 10 秒内答复。握手和插件启动分开计时（`app/kernel/src/unit/phase.rs:166–218`、`app/kernel/src/limits.rs:36–45`）。
4. 收到 `Inbound::Stop { id }` 先交状态。随后 `Running::stop` 只发出清理请求，不同步等 I/O。宿主终止对应 Worker，回 `ENDED`。最后一个实例走了且没有待启动项，就发 `BYE`、关管道、等进程退出。关机沿用 `app/fuyu/src/app/leaving.rs:13–35` 的顺序，先停看护，关内核，再关执行器。Node 不负责重启主程序。

### 管道和批次

沿用 `app/sandbox/src/frame.rs:5–60` 的帧头和 `lane.rs:186–196,228–240` 的批次格式。标准输入输出只传帧。把插件的普通输出接到限速日志，标准错误单独排空。无需开本机端口，也不用第 3 版的 JSON-RPC、窗口 WebSocket 和第二张服务表（[旧协议](v3-boundary.md)，第 19–32、236–268 行）。

- 帧头 9 字节，依次是 `op: u8`、`copy: u32`、正文长度 `u32`，整数小端。`TURN` 正文先写 4 字节消息数，再写 UTF-8 JSON 数组。控制帧另设版本，新增握手回执、心跳和异步投递。控制消息不进 `fuyu_api`。主进程按管道、进程代次和 `copy` 查接收者，宿主按 Worker 端口绑定实例。重开后旧帧丢弃。
- 同一实例一次只送一批。`PIECE` 和 `ANSWER` 各装完整的 `Outbound[]`，分别调 `answer(bytes, false)` 和 `answer(bytes, true)`。每批恰好一个末帧，没话也回 `[]`。只有末帧会结清当前批和已收事件（`app/kernel/src/unit/pump.rs:217–265`、`unit/heard.rs:18–44`）。`Outbound::Part` 是服务的一段结果，和帧的分段无关。
- **不能等 Promise 才回末帧。** 例如 A 调 B，B 又调 A。先发 `Call` 并结束当前批，等下一批的 `Done` 再接着跑。插件自己读文件、网络、计时器完成时，可能没有下一批。给这种结果单独的 `PUSH` 帧，仍装 `Outbound[]`。Rust 只调 `answer(bytes, false)`，不碰正在等的末帧。Worker 把异步结果排回动作队列，逐个改状态。
- **闲置时也要收得掉。** `Unit::calm` 只看批次、待答、外呼和队列（`app/kernel/src/unit/pump.rs:33–47`）。跨服务的工作已在其中。沿用首次没打开 15 秒、平时空闲 10 分钟的回收时间（`app/kernel/src/limits.rs:39–40`）。Node 自己开的异步任务随实例取消。要在闲置后唤醒的提醒交主程序代管。
- 一批通常攒到 256 条或 1 MiB 就发，硬上限 `BATCH_LIMIT = MESSAGE_LIMIT` 是 4 MiB（`app/kernel/src/unit/pump.rs:10–13,236–250`、`app/kernel/src/runner.rs:3`、`sdk/api/src/lib.rs:24–25`）。先验长度再分配。建议每实例待发最多 8 MiB。`Hears::answer` 只负责入队（`app/kernel/src/unit/mod.rs:274–280`），所以给异步批次带上额度，等 `Unit` 消费后再归还。合并重复重画。调用、结果和事件不静默丢弃，超额先回 `busy`，持续超限停该实例。日志不能挤占答复和心跳。
- 正文按 `sdk/api/src/message.rs:12–49,69–147` 的 Serde 形状编解码，单键外标签、字段名照原样。协议号目前是 1。编号含 `u64`，解析器要保留整数原文，超出 JS 安全整数范围用 `bigint`，回写十进制 JSON 数字。禁止先转成 `number` 再补精度。未知请求带编号回 `unsupported`，无编号跳过并记诊断。

### 点一次按钮

以第 2 节的计数器为例，假设状态从 0 开始。外壳的现有入口在 `app/fuyu/src/plugins/pages.rs:100–110,150–160,180–200,221–234`，内核入口在 `app/kernel/src/kernel.rs:661–722`。

1. `Inbound::Start` 带 `protocol`、`settings`、可选 `state` 和 `memory`、语言、时差、系统和数据目录。开发包恢复状态，运行 `start`，回 `Outbound::Done { id, body: Ready { serves: [] } }`。`id` 原样带回。内核检查声明的服务有没有注册（`app/kernel/src/unit/phase.rs:242–269`）。
2. 打开页，`Kernel::visible` 和 `Kernel::render` 送 `Inbound::Visible`、`Inbound::Render { id: 2, surface, frame }`。`surface` 是 `Surface::page("main")`，`Frame` 带宽、高和深色标记（`sdk/api/src/surface.rs:21–62`）。返回以下一批。`body` 直接是 `fuyu_view::Node::Button`。

```json
[{"done":{"id":2,"body":{"button":{"label":"已点 0 次","on":"\"add\""}}}}]
```

3. 点击走 `Kernel::act`，带印记的按钮走 `Kernel::press`。内核分配 `seq`，发来以下一批。`Action` 里装的是动作值序列化后的字符串，所以 `add` 外还有一层引号（`sdk/view/src/base.rs:34–48`、`app/kernel/src/unit/pump.rs:327–335`）。

```json
[{"act":{"seq":3,"surface":{"point":"island.page/v2","id":"main"},"act":{"action":"\"add\""}}}]
```

4. 开发包读出 `"add"`，调用 `act`，交回下列消息。`Act` 没有请求 `id`，不用回 `Done`。内核留存状态，发 `News::Changed`，可见的页再取一次树，文字变成「已点 1 次」。`Memory` 只在内核里留，`State` 才写盘（`app/kernel/src/unit/heard.rs:91–97,128–181`）。

```json
[{"changed":{"surface":{"point":"island.page/v2","id":"main"}}},{"state":{"body":{"count":1}}}]
```

5. 若这次点击还要读今天的待办，另发 `Outbound::Call { id: 7, service: "todos/v1", method: "list", body: {}, budget_ms: 3000, during: Some(3) }`。内核按 `during` 还原调用链，给所选提供者分配自己的请求号。它回 `Outbound::Done`，内核再给发起者 `Inbound::Done { id: 7, body }`。提供者用 Rust 或 Node 都一样。失败走 `Failed`，中途取消走 `Cancel`。收到 `peer-gone` 不自动重做写操作（`app/kernel/src/unit/heard.rs:208–271`、`sdk/contracts/planner/src/todos.rs:64–84,175–192`）。

## 2. 作者写什么

建议新建 **src/fuyu/sdk/node/**，MIT，开发包暂名 `@fuyu/plugin-node`。作者写 TypeScript 或 ESM，导出一个插件。`src/fuyu/sdk/` 只依赖同目录的契约。负责管道、起 Worker、回收资源的宿主放在 `app/sandbox`，随主程序构建。旧基座和工具只读，不把 AGPL 代码放进 SDK。要移植旧视图或服务的 MIT 代码，先核对文件出处并保留许可（`packages/plugin-view/package.json:6`、`packages/plugin-services/package.json:6`）。

### 清单逐项对照

Rust 从 `Cargo.toml` 的 `[package]`、`[package.metadata.fuyu]` 取值。Node 从 `package.json` 的顶层和 `fuyu` 对象取值。两边最后都交 `Manifest`，都生成根目录的 `plugin.toml`。下面未特别说明的键原名、原值照搬，不另起驼峰拼法。

以 `sdk/api/src/manifest.rs:9–164` 的结构和 `sdk/cli/src/manifest.rs:9–65,128–130` 的校验、输出为准。[原方案的清单](v4-rust-plugins.md#清单)还列了计划项。能放进 `extra` 只说明能随包带过去，不能据此说外壳已经支持。

| Rust 来源 | Node 来源 | 生成规则 |
|---|---|---|
| `package.name`、`fuyu.id` | 顶层 `name`、`fuyu.id` | Node 的 `name` 用 `@作者/名字`，省略 `id` 就取它，两处写了须相同。原 id、数据目录、快捷键和升级链不变 |
| `package.version`、`license`、`repository` | 顶层同名三项 | 版本、许可必填。上架要源码仓库，沿用作者和仓库核对 |
| `edition`、编译目标 | `type: "module"`、`main`、`engines.node` | 只管源码和工具。`main` 指向包内源码，默认 `src/index.ts`。声明引擎范围时必须容纳主程序选的版本。安装后不靠 `main` 找入口 |
| `fuyu.runtime` 缺省或 `"rust"` | `fuyu.runtime: "node"` | Node 必须显式写。`plugin.toml` 根和市场每个版本各记同一值。没写的旧 v4 包按 Rust，绝不靠扩展名猜 Node |
| `title`、`summary`、`icon` | `fuyu` 下同名 | 前两项都是 `{zh, en}`，图标是包内相对路径。顶层英文 `description` 不能替代双语介绍 |
| `categories`、`keywords`、`screenshots` | 同名 | 分类至少一个，后两项可省。截图跟包走，索引取构建后的值 |
| `min_fuyu`、`systems` | 同名 | 缺省取所用开发包和契约支持的最低版本。Node 还须达到有 Node 宿主的首版。平台不写就是两端，单端写 `windows` 或 `macos` |
| `provides`、`uses` | 同名 | 服务全名带版本。`provides` 对照 `Ready.serves`。`uses` 可显式补充，工具合并可静态识别的调用。动态依赖列为待核对，不拿它拦调用 |
| `start_if`、`listens`、`hooks`、`off_at_first` | 同名 | 沿用文件夹或设置条件、预先监听、接管登记和初始开关。见 `app/kernel/src/needed.rs:14–23,79–97`、`package.rs:52–63` 和 `Manifest::off_at_first` |
| `memory_mb`、`cache` | 同名 | 默认 64，上限 512。Node 计量口径见第 5 节。`cache` 列相对目录，快照跳过。见 `app/kernel/src/package.rs:65–73,91–101` |
| `points[]` | 同名 | 每项 `kind/id/title`，可带 `icon/replaces`，其余按接入点校验，如 `height`、`sizes`。声明可替换，仍由用户选 |
| `commands[]` | 同名 | `id/title/icon/key/mac_key/opens_island/takes_selection/only_in/in_tray/opens_links/opens_files` 对齐 `Command`。`fallback/accepts/view` 等扩展要逐个核对外壳支持情况 |
| `files` | 同名扩展 | 旧设计的顶层关联表。能落在命令上的文件关联统一转成 `commands[].opens_files`，冲突报错 |
| `settings[]` | 同名 | `key/kind/title/default/help/options/min/max/systems` 对齐 `Setting`。`page/section/show_if/disabled_if/since/restart/sync` 走同一套扩展。`sync` 沿用 `yes/local/ask`，默认 `yes` |
| `themes/fonts/sounds/mascots` | 同名资源声明 | 无代码时走纯资源安装，不产生 Node 依赖，不增第三种 `runtime` |
| Cargo 依赖、锁文件 | `dependencies/devDependencies`、锁文件 | 构建输入。不得把包管理器、安装脚本和依赖目录交给用户执行 |

### 接口和类型从哪来

- **手写执行逻辑。** `definePlugin<State, Act>` 接收 `initial()`、`view(state, surface, env)`、`act(state, action, cx)`。可选 `start`、`rows`、`visible`、`command`、`settingsChanged`、`stateSaved`、`stop`。`view` 只读，`act` 同步改状态。`cx.run` 把异步结果变成新动作，`cx.post` 排队，`cx.onDispose` 登记倒序清理。可恢复的状态必须能往返 JSON。回调、文件句柄和 Promise 不进状态。对应 `sdk/plugin/src/lib.rs:43–93`、`cx.rs:86–169`、`runtime.rs:92–180,253–293`。
- **从 Rust 生成通信类型。** 给 `sdk/api` 的 `service!` 加构建期描述输出，从 `sdk/contracts`、`sdk/system` 取服务名、方法、时限、分段、状态和事件。从 `sdk/api`、`sdk/view` 取消息、`Point`、`Surface` 和 `Node`，输出 TypeScript 类型、运行时校验和带类型的调用器。遵守 Serde 的改名、默认、空值、展开及枚举标签。手写编解码的类型要有成对样本，生成器不认识就报构建错误。发布前比对生成结果，用同一份 JSON 让两边互读。`service!` 当前生成 Rust 接口，见 `sdk/api/src/macros.rs:14–70`。旧 `packages/plugin-services/src/define.mjs:1` 还转出旧基座，不能直接引。
- **同一个服务。** `cx.service(TodosV1).list({}, { signal })` 返回 Promise。`cx.provide(TodosV1, impl)` 登记提供者，`cx.watch` 返回撤销函数，`cx.publish` 发布。分别翻成 `Call`、`Ready.serves` 与入站 `Call` 的处理器、`Watch/Unwatch`、`Publish`。订阅的 `Signal` 保留 `watch/seq`。流式方法用 `Part` 加一次终态，`AbortSignal` 对应 `Cancel`。异常转成 `Failure { code, message }`（`sdk/api/src/contract.rs:28–53`）。用调用上下文传 `during`，不接受作者自报点击来源。超时、调用深度、替换、断开都由内核管。
- **同一个接入点。** 岛页用 `points` 登记，动态内容用 `Put/Remove`，局部列表用 `Rows`。`view.button` 等构造器返回 `sdk/view/src/lib.rs:62–89` 的节点，不传 React、HTML 或函数。两边共用 `sdk/view/src/check.rs:5–17,108–113` 的检查，树最多 500 节点、256 KiB、深度 12。输入法、主题、滚动和焦点归主程序。业务扩展按已有服务契约登记，不给 Node 私设插槽。

### 一个完整的小插件

以下五个文件是拟议模板。Node 开发包名、`0.1.0` 版号和 Node 命令参数都只作示例。本地开发可以不填仓库，上架前填作者自己的源码地址。

`package.json`

```json
{
  "name": "@sample/counter",
  "version": "1.0.0",
  "license": "MIT",
  "type": "module",
  "main": "src/index.ts",
  "devDependencies": { "@fuyu/plugin-node": "0.1.0" },
  "fuyu": {
    "runtime": "node",
    "title": { "zh": "计数器", "en": "Counter" },
    "summary": { "zh": "点一下加一", "en": "Count each click" },
    "icon": "assets/icon.svg",
    "categories": ["tools"],
    "points": [
      { "kind": "island.page/v2", "id": "main", "title": { "zh": "计数", "en": "Count" } }
    ]
  }
}
```

`src/index.ts`

```ts
import { definePlugin, view } from "@fuyu/plugin-node"

type State = { count: number }

export default definePlugin<State, "add">({
  initial: () => ({ count: 0 }),
  view(state, _surface, env) {
    const label = env.text("count").replace("{n}", String(state.count))
    return view.button(label, "add")
  },
  act(state, action) {
    if (action === "add") state.count += 1
  }
})
```

`text/zh.toml`

```toml
count = "已点 {n} 次"
```

`text/en.toml`

```toml
count = "Clicks: {n}"
```

`assets/icon.svg`

```svg
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
  <path d="M10 3h4v7h7v4h-7v7h-4v-7H3v-4h7z"/>
</svg>
```

沿用 `sdk/cli/src/plugin.rs:6–9,25–65` 的命令。拟用 `fuyu plugin new counter --runtime node` 建目录。进入目录后，`fuyu plugin dev` 监听源码、清单、锁文件、文字和资源。`fuyu plugin build` 检查两种语言的键，编进同一入口，输出 `plugin.toml`、`plugin.mjs` 和 `assets/`。点击、存盘、重启还原都由开发包和内核合作完成。开发者不需要实现管道。

## 3. 旧市场的 34 个能带过来多少

**先分清三件事。** 原包能否直接安装，后台源码能否保留，原有界面能否全部显示，答案不同。下面按插件 id 计数，一个插件用三个插槽仍只算一个。没运行旧包，数字是静态清点和带条件的估算。

### 名单和算法

[原方案](v4-rust-plugins.md)第 45、386–391 行记的是市场 34 个，官方 25 个，第三方 9 个。设置分节 28 个，岛页 26 个，收起条 20 个。[平台拆分](../rust-rewrite/features/platform.md)第 210 行注明索引日期为 12 月 23 日。不能把三个插槽的数相加。

这次逐份读 `plugins/v3/official/` 下 28 份 `package.json` 的 `fuyu.host/client/slots`，再看源码。按 `scripts/plugins-v3/publish-official.mjs:48–57` 排除私有包和实验接口。排掉的正好是 `selection-ask:77`、`settings-spotlight:66`、`window-snap:75` 三项 `experimental`。下表的 `名字:行号` 均指该目录下对应插件的 `package.json`。分组互斥，行号指入口或关键插槽。

| 旧包要画在哪里 | 插件和证据 | 个数 | 按需开网页能留下什么 |
|---|---|---:|---|
| 没有 `client` | `bookmarks:49–77`、`ecdict:76–85` | 2 | 无需网页。分别要接命令视图、翻译引擎 |
| 只有设置分节 | `antigravity-approval:62–77`、`image-host:63–79`、`mobile-bridge:66–111`、`now-playing:61–73`、`todo-digest:77–90` | 5 | 设置页。仍要补后台服务 |
| 岛页和设置 | `agent-history:65–68`、`calculator:75–78`、`file-search:70–73`、`launcher:72–75` | 4 | 两种页面 |
| 还占收起条 | `countdown:82–86`、`external-storage:90–94`、`github-issues:88–92`、`system-monitor:94–98`、`todo-ring:77–81` | 5 | 页面可留，收起条另做 |
| 收起条之外还有其他位置 | `alarm:91`、`health-reminders:97` 的后台挂钩，`off-work-countdown:89` 的浮层，`pomodoro:90` 的侧边翼，`stock:92`、`weather:114` 的面板组件，`teleprompter:90` 的独立窗口，`world-clock:78` 的桌面组件 | 8 | 页面可留，附加位置和常驻逻辑另做 |
| 桌面画布和设置 | `base-desktop-widgets:62–99` | 1 | 设置可留，桌面画布仍需原生接入 |

合计 25 个都有后台。其中 23 个带 `client`，都能在各自 `src/settings.tsx` 第 2 行找到 React 引用（`external-storage`、`weather` 在第 3 行）。17 个声明岛页，13 个声明收起条。按这 25 个插件的 `src/` 统计，`.tsx` 14,724 行、`.css` 11,842 行。两者合计 26,566 行，用来估工作量，没把普通 `.ts` 全算成后台。

**第三方的证据较少。** 本地没找到 12 月 23 日完整签名目录和这 9 个包的源码。`src/website/src/data/plugins.generated.json:2–5` 是 12 月 11 日的旧快照，能对上以下 8 个名字。另一个来自[平台拆分](../rust-rewrite/features/platform.md)第 434 行。不能据此给每个插件指定插槽。

| 作者 | 本地能找到的名字 | 位置 |
|---|---|---|
| `@shenglin1001` | `battery`、`mcp-keeper`、`timesync`、`squeue` | 官网快照第 554、800、922、954 行 |
| `@pdone` | `fuyu-freecontrol` | 第 765 行 |
| `@abramovathekla621` | `antigravity-usage`、`crypto-ticker`、`macos-mail`、`authenticator` | 第 986、1025、1157 行，最后一个见上面的平台拆分 |

假设本地官方清单和 12 月 23 日上架版的插槽一致，按同口径反推，第三方有 **26 − 17 = 9 个岛页插件、28 − 23 = 5 个设置分节插件、20 − 13 = 7 个收起条插件**。也就是 9 个都要接岛页，至多 2 个不用接收起条。要精确到每个名字，得补齐当天 34 个版本的清单和发布包，逐个比对 `client`、`slots`、运行时登记和依赖。不能拿 12 月 11 日快照代替。

### 两种做法用同一把尺子

先假定都做了清单转换、旧后台适配和命令视图转换。表里「覆盖」只看旧界面位置，后台服务、数据迁移和双端运行仍要逐包验收。

| 比什么 | A　只收新版界面树 | B　另外按需嵌系统网页视图 |
|---|---|---|
| 原封不动双击旧 `.fuyu` | 0/34 | 0/34。加浏览器不会把旧清单和后台协议变成新版 |
| 不改 React 就能覆盖全部旧界面位置 | 2/34 候选，书签和离线词典本来就没有 React 入口 | 官方 2 + 5 + 4 = 11 个候选。第三方最多再加 2 个，共 **11–13/34** |
| 能保留至少一个旧网页入口 | 0。23 个官方和推算的 9 个第三方要改界面，共约 32 个 | 官方 23 个，第三方最多 9 个，合计上限 32 个。加上无网页的 2 个，最多 34 个可以保留部分功能 |
| 还要改的界面 | 按插槽逐个转树。设置能用清单的先转表单 | 20 个收起条加 1 个专做桌面画布的，至少 21 个仍要动。独立窗口、浮层等也要验 |
| 预计新增工作，均不含两边共用的 Node 基座 | 旧后台和视图转换约 2,000–3,500 行。23 个官方界面约 1.2 万–2.4 万行，按每个普通页 1–2 人日、复杂页 3–6 人日，约 40–85 人日 | 在共用转换之上，双端网页容器、React 运行环境和旧通信桥约 6,000–10,000 行、20–35 人日。常驻位置和特殊交互另约 20–45 人日，后续两套渲染都要维护 |

按名单中「只有设置」「岛页和设置」「还占收起条」三组共 14 个算普通改造，其余 9 个有网页的算复杂改造。工期按熟悉现有接口、有双端调试环境估算。第三方重写、缺失服务和逐包联调未计。B 的 11–13 是按位置筛出的候选数，不能当成 11 个已兼容。若要求岛内嵌入的体验完全一致，独立窗口也不能算过关。

### 后台怎么迁

旧版入口、依赖和加载方式见[第 3 版方案](v3-everything-plugin.md)第 159–174、206–224、437–456 行，[旧服务](v3-services.md)第 20–28、65–87、200–207 行和 `packages/plugin-cli/src/bundle.mjs:123–154,202–215`。建议给作者一个 `fuyu plugin migrate`，只读旧目录，生成新目录和未转换清单。安装器遇到 v3 根 `package.json` 提示找新版，保留原数据。转换后重新构建、审核、签名。

- **可以原样留的源码**　纯 JS 算法、解析器、没有环境依赖的 npm 包。只用 `apply(ctx, config)`、受管定时器、清理函数和已逐项对齐服务的后台，可由生成的入口包一层，目标是作者零手改。没有证据证明 34 个里哪一个完整旧包可直接跑。
- **预计改几行的地方**　改入口和导入，`displayName/description` 的 `zh-CN` 转 `title/summary` 的 `zh`，`platforms` 转 `systems`，`engines.fuyu` 核最低版。`inject/requires/enhances` 分清服务和宿主工具再转 `uses`。硬依赖改成能处理 `not-ready` 的软依赖。命令和设置保留原键。`permissions/network/isolation` 只写迁移报告，不恢复权限弹框。无法静态得知的页 id、标题和动态条件标出源码位置让作者补。
- **两个不必重画 React 的候选**　`bookmarks/src/host.ts:67–93` 用 `commands.view/onAction`。复用[旧命令视图](command-views.md)第 20–40、80–106 行的语义，把列表、详情、复制、链接和返回栈转成树和动作。`packages/plugin-view/src/adapters-command.mjs:111–204` 转到的是旧 `fuyu-view/v1`，还要再转新版。`ecdict/src/host.ts:14–26` 的 `translatorEngines.register` 要接 `sdk/contracts/ai/src/engines.rs:116–131` 的 `put/wanted/take/answer/dropped`，适配器还要调整资源相对路径（`ecdict/src/dictionary.ts:229–237`）。这两项都依赖适配器，没做之前不能承诺只改几行。
- **同名服务仍要逐个核对。** 比如旧 `messages/v1` 有 `notify`（`packages/plugin-services/src/services/messages.mjs:3–6`），新版对应契约列的是 `post` 等方法（`sdk/contracts/messages/src/lib.rs:92–102`）。要核对参数、事件和提示方式，不能直接改名。无法保留语义的调用报 `unsupported`，迁移报告列出替代办法。
- **在 A 里直接跑不了**　React 组件、DOM、CSS、浏览器存储、窗口私有接口、依赖旧 Cordis 对象身份或同步回调的扩展、原生模块。旧后台 `ctx.clients.handle/publish` 和界面 `ctx.host` 的私有通信，优先改为本插件状态和动作。跨插件才提成公开契约。例子见 `github-issues/src/host.ts:113,279,343`、`island.tsx:224–225` 和 `settings.tsx:155`。

**如果选 B**，在 GPUI 预留的矩形里按需创建 WebView2 或 WKWebView。外壳管位置、缩放、输入法、焦点、无障碍和销毁。先只接岛页、设置分节。透明圆角、遮挡或键盘焦点做不到时改独立窗口，并标清差别。Windows 还要处理缺 WebView2 的机器。只载入包内资源，补 React 共享模块、样式、主题、插槽参数和消息桥。网页经绑定当前实例的桥调自己的后台，后台照旧走内核。外链交给系统。关页销毁网页，后台不靠隐藏网页跑。旧的独立窗口思路见 [GPUI 计划](../history/gpui-shell-plan.md)第 212–217、321 行和[视图对接契约](gpui-view-contract.md)第 115 行。

**推荐 A。** 先把计数器、命令列表、翻译扩展、收起条和设置表单做成开发包样例，暴露缺的公共接口。保留 v3 迁移报告。等第三方逐包核完，再用最难迁的一页对比 WebView 的冷启动、关闭后内存、输入法和双端维护成本。现在不为迁移先重做 34 个插件。

## 4. Node 从哪里来

**只准备一份。** 旧版先找本机 Node，再下载（[旧运行时设计](v3-node-runtime.md)第 3–26 行）。建议新版正式环境只用浮屿管理的官方发行包。这样用户升级系统 Node、切换开发环境，都不会改变已装插件的运行版本。暂以旧代码锁定的 **26.13.1** 做首轮互通基线，发版前复核支持期和公告。这里没联网核实最新版本。旧代码的版本、四个平台、来源和下载上限在 `src/desktop/tauri/crates/plugin-base/src/runtime.rs:11–48`。

| 什么时候 | 怎么做 |
|---|---|
| 选版本 | 每个浮屿版本内置一份运行时清单，锁定大、小、补丁版，按系统和架构列出文件名、字节数、归档和程序各自的 SHA-256、允许的下载源、宿主协议版本。发版流水线先核对 Node 官方签名的校验清单，再生成这份表。插件不能指定下载地址或私带 Node |
| 首次安装 | 市场包先核对签名、摘要、清单和入口。确认要装 Node 插件才准备运行时，成功后再交给 `Kernel::install_from`。从文件装、恢复和回退也共用这一步。以版本和平台为键加锁，多个安装共用进度。最后一位取消才停下载。失败不登记半个插件，旧版本还能用 |
| 联网 | 先试 nodejs.org 的官方发行目录，再试配置内的 npmmirror、腾讯镜像。都要 HTTPS，同一文件同一哈希。复用 `app/market/src/market/fetch.rs:77–108,184–224` 的 `Net`、续传和进度逻辑。它的镜像规则针对 GitHub，Node 另给来源表。走设置中的系统代理、手动代理或直连，重试重新读设置，不在代理失败后擅自直连 |
| 校验和落盘 | 同盘临时目录流式写入，建议归档最多 200 MiB，独立于插件包上限。续传须核对范围，源不支持就重下。核对长度和完整归档哈希后只解指定程序，拒绝链接和越界路径。再核对程序哈希、平台、架构和版本，原子改名到数据目录的 `runtime/node-v<版本>-<平台>-<架构>/`。启动前再验程序。失败清临时目录，断电下次接着处理 |
| 断网 | 已核验缓存可直接用。没有时显示确切文件名、大小、哈希、重试和「从文件导入」。可在另一台电脑带来官方归档，也可用单独的离线包把原归档和签名插件包放在一起。只换取文件这一步，校验不变。缺包只暂停相关 Node 插件，岛、市场本地页和 Rust 插件照常。旧导入参考 `src/desktop/tauri/crates/plugin-base/src/download.rs:292–323`、[离线包](offline-bundle.md)第 22–27 行 |
| 更新 | 只有已装 Node 插件的机器随主程序预取匹配版本。新旧目录并排，先试握手和样例，等旧实例停妥再切换。失败退回匹配的主程序、脚本和 Node。已撤销的版本不再起。紧急停用按签名运行时公告处理，设置给出修复入口 |
| 删除 | 最后一个实例退出就停进程。最后一个 Node 插件卸载后，设置显示可释放空间，允许删缓存。删除前查运行中、安装中和回退占用，只删浮屿管理的目录。旧版正在用或文件被锁就留到下次启动。不能误删系统 Node、旧版运行时或插件数据 |

**Windows**　`win-x64.zip` 和 `win-arm64.zip` 取 `node.exe`。用参数数组传中文和空格路径，隐藏控制台，挂入带关闭即结束策略的 Job 后再恢复执行。检查嵌套 Job 是否成功，失败不留下孤儿进程。真机要测杀毒扫描延迟、被占用时升级和主程序异常退出。

**macOS**　`darwin-x64.tar.xz` 和 `darwin-arm64.tar.xz` 取 `bin/node`。按目标架构选择，检查可执行位、签名和系统首次打开提示，不改应用包，不移除隔离标记。用独立进程组。主管道 EOF 时让宿主主动退，另由独立于 Node 事件循环的看护者在父进程消失时收掉进程组。只建进程组不能保证父进程崩溃后自动清理。两端的旧接线可对照 `src/desktop/tauri/crates/fuyu-kernel/src/plugin_kernel/containment.rs:18–38`。

## 5. 出错只停该停的部分

**运行中的 Node 插件默认共用一个进程。** 每个插件各有一个 Worker。一个 Worker 抛出普通 JS 异常，宿主可以单独结束它。整个进程退出时，同进程的 Node 插件都会中断。主程序和 Rust 插件在别的进程里。

| 情况 | 谁发现，怎么处理 |
|---|---|
| 普通调用报错、等待太久 | 开发包回 `Failed`，超时取消单次请求。插件等网络时仍应回心跳。内核已有的等待启动 5 秒、普通调用 30 秒、16 层和 64 个在途上限沿用（`app/kernel/src/limits.rs:36–48`）。不因单次超时杀 Worker |
| 代码抛错、入口坏、帧过大 | 可恢复的处理器错误回该请求。未捕获异常、加载失败、超限分别用 `Fault::Code/Load/Oversize`。通过 `Hears::ended(Ending::Fault { fault, detail })` 只报一次。正常停用不记过。允许复制脱敏诊断，不录剪贴板、输入和网络正文 |
| JS 死循环或同步阻塞 | Node 没有 Wasm 的指令计数。宿主主线程每 250 毫秒问每个活动 Worker，回应必须来自那个 Worker 的事件循环。连续 4.5 秒无响应且该线程消耗至少 2.7 秒 CPU，判忙循环。CPU 低或没有可靠的线程数据时，持续 18 秒仍无响应再终止。扣除休眠和看门狗自身迟到的时间，闲置降频。参考 `packages/plugin-base/src/host/worker-stall.mjs:1–25,57–77` 和[旧边界](v3-boundary.md)第 171–183 行 |
| 杀不掉、宿主本身卡死 | 先 `Worker.terminate()`，确认终止后报 `Fault::Endless`。2 秒仍不退就由 Rust 杀进程树并等待退出。Rust 每秒另问宿主主线程，连续 3 次没答先查休眠和调度延迟，持续 10 秒无进展就回收。另查每实例未结批次，宿主只回心跳却不转发也要能发现 |
| 内存持续增长 | `memory_mb` 限制 Worker 的 V8 老生代。Buffer 等外部内存也占用整个进程的内存。进程常驻内存达到 512 MiB 时告警，达到 768 MiB 时通知各实例腾出内存，持续约 5 秒会回收整个进程。短时猛增也可能先耗尽内存。插件要限制并发、分块处理大文件。见 `app/sandbox/src/node/host.mjs:227–231` 和 `app/sandbox/src/node/host.rs:33–34,383–405` |
| 共享进程突然退出 | Rust 给每个受影响的 `Hears` 发 `Ending::ProcessLost { running, alone: false }`，`running` 取当时是否在处理一批。断掉已发调用，返回 `peer-gone`。先恢复其他插件，把当时在执行或有异常迹象的插件逐个放入临时独立进程复核。仅在独占且正在执行时按 `alone: true` 归因。无从判断就分组排查，重复整组退出要退避，停止无限重拉，提供安全模式和二分排查 |

崩溃重开由内核统一决定。`app/kernel/src/unit/phase.rs:28–33,200–234,363–410` 区分进程丢失、插件故障和启动失败。已有故障计数是 10 分钟 3 次后停用，启动失败按 200 毫秒、1 秒、5 秒、30 秒退避。共享进程由一个管理器合并重启请求。普通重开恢复最近 `State`，补发可见状态和订阅，不重放已发送的写请求。Rust 插件、岛和设置不随 Node 重启。

### 停用、卸载和热重载

1. **停止分两段。** 内核给 `Inbound::Stop` 最多 2 秒。开发包停止接新活，取消任务，倒序执行清理，回 `Done { id, body: 最终状态 }`。超时也执行 `Running::stop`。内核按 `run` 丢弃旧答复，撤掉服务调用、监听、页面和受管资源。依据是 `app/kernel/src/unit/phase.rs:445–481,504–543,731–735`、`unit/mod.rs:460–465` 和 `sdk/plugin/src/runtime.rs:134–143`。
2. **真退了才换。** `Running::stop` 目前不返回等待句柄。复用 `app/sandbox/src/leftover.rs:48–72,139–147` 的退出通知，给 `Runner` 加通用的异步等待接口。停用完成、拷数据、回退和删除前等 `ENDED` 或进程回收。旧实例未退时同 id 暂停启动。用 `app/kernel/src/install.rs:267–289,396–425` 的暂停、快照和试装流程。平常等空位可回 `Refusal::Later`。试装收到它会回退（`app/kernel/src/unit/phase.rs:200–205`），所以试装前先等旧实例退出。
3. **让主程序代管外部程序。** 停用或崩溃时，宿主只结束对应的 Worker。只要还有其他插件在运行，共用的 Windows Job 或 macOS 进程组就可能继续存在。用 `node:child_process` 直接启动的程序也可能继续运行、占用文件。见 `app/sandbox/src/node/host.mjs:208–216`、`app/sandbox/src/node/win.rs:61–78` 和 `app/sandbox/src/node/mac.rs:12–40`。用 `cx.service(ProcessV1)` 调主程序的进程接口。一次性任务用 `run`，常驻任务用 `keep`，提前结束用 `let_go`。主程序按插件管理常驻任务。休眠、重启和更新时保留，停用或退出时清理。见 `sdk/system/machine/src/process.rs:328–360`。
4. **保存代码后换整个 Worker。** 编译失败沿用旧版，显示构建错误。成功走 `--dev-plugin` 和 `Kernel::develop`（`sdk/cli/src/dev.rs:9–37`、`app/fuyu/src/engine.rs:439–451`、`app/kernel/src/source.rs:107–110`）。同版本可热换。先等在途调用，手动更新至多等 10 秒。新实例恢复状态并试画每个岛页，校验树通过才切换。失败恢复旧包和快照。现有试画见 `app/kernel/src/unit/phase.rs:288–307`、`unit/heard.rs:185–200`。这里还要补实际解码和树检查。试装期间暂扣经内核发出的副作用，插件直接对外写入无法回滚，开发包约定加载和试画只读。

## 6. 市场、打包和签名

### 用户先看到类型

在 `index.v4.json` 的每个 `versions[]` 条目加 `runtime`，不从发布者、分类或包名推断。列表、详情、安装确认、更新对比和已安装列表都显示「Rust 插件 / Rust plugin」「Node 插件 / Node plugin」。已安装类型读本机清单，候选类型读所选版本。两者不同时并排列出，建议改为手动更新，先说明运行时下载、数据迁移和能否退回。同一 id 同一版本只许一种构建。

市场沿用这条数据流。`Release`（`app/market/src/market/index.rs:41–75`）→ `Item`（`app/market/src/market/shelf.rs:15–33,70–97`）→ `good`（`app/fuyu/src/market.rs:75–97`）→ `Good`（`app/shell/settings/src/shop.rs:39–57`）。已安装页优先读 `Plugin.manifest`（`app/kernel/src/kernel.rs:76–85`）。清单损坏就显示「无法读取」，不能当作字段缺省。

陌生值只跳过该版本，记入 `unread`。首批 Node 包同时写 `minFuyu` 和 `needs`，让老客户端在选版时排除。`needs` 检查主程序是否支持 Node 宿主，不能因为机器还没下载 Node 就隐藏可安装的插件（`app/market/src/market/choose.rs:24–35,50–56`）。

设置的插件页集中显示运行时版本、来源、占用空间、共用插件数、下载进度和错误。准备中分「下载、校验、解压、启动」四步，能取消、重试、从文件导入。插件详情另列实例状态、最近错误、重启、停用和诊断。空岛不出现缺 Node 的报警。中英文窄窗里类型文字不截断，长版本号可换行。

### 从源码到用户电脑

1. **作者和市场用同一套打包规则。** 市场取指定提交。锁定工具链和依赖完整性，隔离构建，无签名材料。只在构建机按锁文件取依赖，关闭安装脚本，构建阶段断网。用市场控制的配置打成单文件 ESM，把开发包的运行时代码和纯 JS 依赖一起打进去，只允许声明好的 Node 内置模块留作外部引用。打包后再查残留裸导入、动态加载和运行时下载代码。用户电脑上不跑 `npm install`。
2. **包仍是 `.fuyu`。** 根目录是 `plugin.toml` 和唯一代码入口 `plugin.mjs`，另带 `assets/`、说明、更新记录、许可和第三方声明。第一版不收 `node_modules`、原生扩展 `.node`、伴生程序、安装器和自更新器。需原生能力优先走公开系统服务。纯 JS 依赖也要审。旧版打包的对照在 `packages/plugin-cli/src/bundle.mjs:135–145`。
3. **体积和路径。** 沿用压缩包 20 MiB、解压后合计 100 MiB、最多 5,000 项，再给 `plugin.mjs` 单独定 5 MiB 未压缩上限，首轮看实包再调。运行时另计，仅首次显示额外下载量。复用 `app/market/src/package/mod.rs:20–22,126–159` 和 `package/rules.rs:7–26,36–73`。目录安装也按同一清单检查。Node 归档走第 4 节的专用入口，不放宽插件包规则。
4. **签名各管一段。** 第三方作者签 id、版本、仓库和提交，市场从该提交读出 `runtime`。独立签名任务签市场索引及撤销名单，索引覆盖版本、类型、包大小和 SHA-256。离线包沿用 `fuyu-signature.json`，文件摘要覆盖 `plugin.toml`、入口和资源。保持原签名文本兼容，不给旧签名擅自加字段。依据在 `app/market/src/market/author.rs:36–56`、`market/index.rs:193–206`、`market/seal.rs:63–85`、`package/signed.rs:33–55`。
5. **装之前核对。** 在线验索引、时效、序号和撤销状态，再核整包长度和哈希。解包后在 `app/market/src/market/putting.rs:134–158` 的 id、版本检查旁加类型和入口检查。离线验包内市场签名并用本机最近的撤销名单，写明核对时间。已知撤销一律停用。缺签名的手动包明确标「未经市场审核」，不冒充官方。已声明签名但验不过就拒绝，不降级成未签名安装。拒绝时不改原安装，不下载 Node。
6. **增量审核。** 每版比对锁文件、传递依赖、许可证、构建产物、Node 内置 API 和上版差异。重点看动态执行、外部程序、联网、持久后台和退出清理。试跑两端的启停、断网和资源峰值。`uses` 只是依赖说明，Node 直接调用系统的行为不能保证记全，设置里要写清记录范围。不新增权限清单或授权弹窗。保留冷静期、作者变更确认和版本撤销。

## 7. 怎么分步做

行数是新增和修改的手写代码估算，含定向用例，不含生成文件、依赖和 34 个插件本体。新目录按所属包列。先跑通最短的一圈，再让开发工具、下载和界面并行。

### 第一步只花半天验证一个点击

只给开发版。用开发者明确指定的本地 Node 和测试目录，里面放手写的 `plugin.toml`、`plugin.mjs` 和图标。清单取第 2 节计数器的字段。脚本直接实现第 1 节的最小批次协议。先用单实例子进程，正式版再把同一段逻辑放进 Worker。不要下载、发市场包、做通用生成器或为样例写专门的岛页。

| 顺序 | 改哪里 | 估计行数 | 当场看什么 |
|---|---|---:|---|
| 1 | `sdk/api`、`app/kernel` 的 `Manifest`、`Package::read`、`Launch` 和构造处。别漏 `app/sandbox/tests/process.rs:116,395` | 35–65 | 缺省仍走 Wasm，明确写 Node 选中 `plugin.mjs`。无效入口报错 |
| 2 | `app/sandbox` 在 `Runner::launch` 分发，借用 `Frame` 传 `TURN/ANSWER`，接通子进程退出和 `stop` | 80–130 | `--dev-plugin` 指向样例目录后，`Kernel::develop` 能把首批交给脚本。无 Node 插件时不拉进程 |
| 3 | `app/sandbox` 的测试样例目录，写一个通用的小宿主和一个计数器模块 | 60–100 | 逐项接 `Start/Visible/Render/Act/Stop`。混合批次也能答。岛上初次显示 0，点两次显示 2，停用后页和子进程消失，原 Rust 页仍能点 |

合计约 175–295 行。第一步只证明真实管道、真实岛页和点击往返。命令行入口已在 `app/fuyu/src/start.rs:21–22`、`app/fuyu/src/engine.rs:439–451`，不用另开调试端口。半天按开发环境能启动新版岛、手边已有 Node 算。

### 后面的交付和验收

| 步骤 | 改哪些包 | 估计行数 | 前置和验收 |
|---|---|---:|---|
| 2　正式宿主 | `app/sandbox`、`app/kernel`、`app/fuyu` | 1,500–2,400 | 接第一步。两个 Node 插件和一个 Rust 插件同开。测空批、迟到答复、异步推送、取消、超限、死循环、内存超额、杀宿主、主进程异常退出、休眠唤醒。其余插件能恢复或继续响应，重复启停 1,000 次后资源回到基线 |
| 3　开发包和契约 | `sdk/api`、`sdk/view`、`sdk/contracts`、`sdk/system`、新增 `sdk/node` | 1,800–3,200 | 和 2 并行。先用录好的消息和假宿主。双向跑 Rust 调 Node、Node 调 Rust，覆盖订阅换提供者、分段取消、超大整数、未知消息、状态恢复和界面树校验 |
| 4　作者工具 | `sdk/cli`、`sdk/node` | 800–1,400 | 先按第 2 节做模板，接 3 后验收。新建、检查、构建、开发热换、打包串起来。坏构建保住旧页，坏首屏回退，连续换 100 次无重复定时器 |
| 5　准备 Node | `app/market`、`app/system/net`、`app/fuyu`、`app/packaging` | 1,000–1,700 | 和 2、3 并行。四种目标包核对版本和哈希，覆盖代理变更、断点、坏包、断电、离线、并发首装、更新回退和删除。安装包里没有 Node 和官方插件 |
| 6　市场和设置 | `app/market`、`app/fuyu`、`app/shell/settings`，另接市场仓库的构建签名任务 | 1,200–2,000 | 类型表定后并行做。接 2、4、5 后验收。新旧目录混读，中英文列表和详情对得上。错误类型、签名、摘要和平台被拒，撤销能停，跨类型更新能退 |
| 7　旧包迁移工具 | `sdk/cli`、`sdk/node`，必要时补公开契约 | 2,000–3,500 | 依赖 3、4。先用测试夹具覆盖书签、词典、React 分节和常驻区域。能转的保留 id、设置和数据，不能转的列出具体文件、接口和改法。补齐实际发布包后再公布逐包兼容表 |

**发布前还要定两件事。** 是否投入 B 的网页兼容层，建议先不做。另一件是共享进程的内存预算。分别量 0、1、5、20 个活跃 Node 插件的冷启动、闲置占用、点击延迟和全关后的残留。Windows 和 Mac 分开记，Rust 单独跑一组作对照。第 5 节的阈值在这些数字出来前只用于试验。
