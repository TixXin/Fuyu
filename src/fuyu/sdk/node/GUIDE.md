# 开发 Node 插件 / Writing a Node plugin

## 1. 声明入口 / Declare the entry

运行 `fuyu plugin new counter --runtime node --author me --sdk <sdk目录>`。目录可以指向 `sdk` 或 `sdk/node`。不传 `--sdk` 时模板使用版本号。开发包发布前请用本地路径。在新目录执行 `npm install --ignore-scripts`，保留锁文件。

Run `fuyu plugin new counter --runtime node --author me --sdk <sdk-directory>`. The path can point to `sdk` or `sdk/node`. Without it, the template requests a version from the registry. Use a local path until publication. Run `npm install --ignore-scripts` in the project and keep the lockfile.

| 项目 / Field | 约定 / Rule |
|---|---|
| `name` | 用 `@作者/名字`。如有 `fuyu.id`，它必须相同。 / Use `@author/name`. An explicit `fuyu.id` must match. |
| `type`、`main` | `type` 写 `module`。`main` 默认是 `src/index.ts`，也支持包内的 `.mts`、`.js`、`.mjs`。 / Set `type` to `module`. The default `main` is `src/index.ts`. Local `.mts`, `.js` and `.mjs` entries also work. |
| `version`、`license`、`repository` | 前两项必填。发布前写源码地址。 / Version and license are required. Add the source URL before publishing. |
| `fuyu.runtime` | 明写 `"node"`。 / Set `"node"` explicitly. |
| `fuyu.title`、`fuyu.summary` | 各写 `zh` 和 `en`。 / Supply `zh` and `en` for both. |
| `fuyu.icon`、`fuyu.categories` | 图标放 `assets/`。至少写一个分类。 / Put the icon under `assets/`. Provide at least one category. |
| `fuyu.points` | 例如 `{"kind":"island.page/v2","id":"main","title":{"zh":"计数","en":"Count"}}`。 / Register each surface with its kind, id and title. |
| `fuyu.commands`、`fuyu.settings` | 用 Rust 清单的键名，例如 `opens_files`、`show_if`。 / Keep the Rust manifest spelling. |
| `fuyu.provides`、`fuyu.uses` | 写完整服务名。工具补充能识别的调用。动态调用请手填。 / Use versioned service names. Add dynamic dependencies explicitly. |
| `fuyu.systems`、`fuyu.memory_mb` | 系统可填 `windows`、`macos`，省略表示两端。Worker 老生代堆上限默认 64 MiB，可填 1–512，进程总内存另计。 / Omit platforms for both systems. The worker old-generation heap limit defaults to 64 MiB (1–512). Total process memory can be higher. |

## 2. 写状态和界面 / State and views

```ts
import { definePlugin, view } from '@fuyu/plugin'

export default definePlugin<{ count: number }, 'add'>({
  initial: () => ({ count: 0 }),
  view(state, surface, env) {
    return view.button(env.text('count').replace('{n}', String(state.count)), 'add')
  },
  act(state, event) {
    if (event === 'add') state.count++
  }
})
```

`text/zh.toml` 写 `count = "已点 {n} 次"`，`text/en.toml` 写 `count = "Clicks: {n}"`。两份键要相同，可以用一层分节。`initial` 只在没有存档时调用。状态和 `cx.remember` 各限 1 MiB。只放能往返 JSON 的值。需要保存大整数时，自己转成十进制字符串。保存失败会通知 `stateSaved`。`cx.memory` 只在内存里保留，传 `null` 清掉。

Put `count = "已点 {n} 次"` in `text/zh.toml` and `count = "Clicks: {n}"` in `text/en.toml`. Both tables need matching keys and support one section level. `initial` runs only without a saved state. State and `cx.remember` each have a 1 MiB limit. Use JSON values and store large integers as decimal strings. `stateSaved` receives save failures. Clear volatile memory with `cx.remember(null)`.

`view` 只读状态。`view.button(label, act)` 自动编码动作。给其他节点的 `on` 传 `view.action(act)`。`view.row` 和 `view.column` 接收子节点数组。可用节点以 `@fuyu/plugin` 导出的 `nodes` 为准，例如 `view.timeText({ clock: { ago: 1000n } })`。当前表里没有 `chat`、`sprite`、`canvas`。每棵树最多 500 个节点、12 层、256 KiB。`rows` 返回所需范围内的行，左闭右开。一次最多 60 行。只改行时调用 `cx.rowsChanged(surface, list)`。

Treat state as read-only in `view`. The button shortcut encodes actions. Use `view.action(act)` for an `on` prop. Rows and columns take child arrays. Check the exported `nodes` for available builders. The current list omits `chat`, `sprite` and `canvas`. A tree may have up to 500 nodes, 12 levels and 256 KiB. Return at most 60 rows for the half-open interval in `rows`. Use `cx.rowsChanged(surface, list)` for a list-only refresh.

## 3. 调用和订阅 / Calls and subscriptions

```ts
import { definePlugin, TimerV1, view } from '@fuyu/plugin'

export default definePlugin<{ time: string }, string>({
  initial: () => ({ time: '' }),
  start(_, cx) {
    const timer = cx.service(TimerV1)
    cx.run(timer.methods.now(), t => String(t.unixMs), err => String(err))
    const off = cx.watch(TimerV1.events.clock, null, t => String(t.unixMs), err => err.code)
    cx.onDispose(off)
  },
  view: state => view.text(state.time),
  act(state, time) { state.time = time }
})
```

回调同步执行。用 `cx.run` 把 Promise 结果送成新动作，`cx.post` 排入一个动作。停止时 `cx.signal` 中止，`cx.onDispose` 倒序清理。`cx.env.time()` 一次取 `unixMs`、`localMs`、`utcOffsetMinutes`。偏移量来自启动消息，在收到 `TimerV1` 的 `now` 答复或 `clock` 信号时更新。用 `unixMs` 表示时刻，`localMs` 只用来算当地日期。持续时间用毫秒。

Keep lifecycle callbacks synchronous. Route Promise results through `cx.run` and enqueue actions with `cx.post`. Stop aborts `cx.signal` and runs disposal callbacks in reverse order. `cx.env.time()` samples the clock once. The UTC offset starts with the host value and updates on timer replies or clock signals. Use `unixMs` for instants, `localMs` for calendar calculations and milliseconds for durations.

- `methods`、`states`、`events` 互相独立。`cx.service(TimerV1).now()` 也能调用方法。`cx.watch` 返回撤销函数，回调第二个参数有 `watch` 和 `seq`。订阅失败后可以重试。 / Queries, state and events have separate namespaces. `watch` returns an unsubscribe function. Callbacks get the subscription and sequence numbers. A failed subscription can be retried.
- 在 `start` 用 `cx.provide(契约, 实现)` 注册服务，并写入 `fuyu.provides`。实现接收请求和上下文，可以返回 Promise。分段方法用 `cx.part(value)`，调用方传 `{ onPart, signal }`。停止工作时监听 `cx.signal`。用 `cx.publish` 发布无参数的状态或事件。 / Register providers in `start` and list them in `fuyu.provides`. Implementations receive a request and context and may return a Promise. Send stream parts with `cx.part`. Callers pass `onPart` and an optional abort signal. Publishing currently accepts unfiltered signals only.
- 64 位字段和编号都用 `bigint`。数据库的 `1n` 是整数，`1` 是浮点数。图片和二进制用 `Uint8Array`。`await cx.blobs.read({ blob: id }, { release: true })` 分段读完并释放自己持有的 blob，默认限 64 MiB。借来的不要释放。 / Use `bigint` for 64-bit fields and ids. SQL distinguishes integer `1n` from real `1`. Use `Uint8Array` for binary data. The blob reader fetches chunks and optionally releases owned blobs, even on failure. Its default limit is 64 MiB. Keep release off for borrowed blobs.

## 4. 测试和打包 / Test and bundle

在项目里保存 `test/counter.test.mjs`。Node 22.12 开发机先执行 `fuyu plugin build`，再执行 `node --test`。假主程序也能直接接收用 ESM 写的插件。异步回调可用 `await host.settle()` 等当前事件循环的工作结束。文件读写等外部任务要等它们自己的完成信号。

Save the following as `test/counter.test.mjs`. Run `fuyu plugin build` and then `node --test`. The fake also accepts an ESM definition directly. Use `await host.settle()` for queued continuations. Wait for explicit completion when testing external I/O.

```js
import test from 'node:test'
import assert from 'node:assert/strict'
import { page } from '@fuyu/plugin'
import { fake } from '@fuyu/plugin/fake'
import counter from '../target/fuyu/counter/plugin.mjs'

test('count', () => {
  const host = fake(counter).locale('en').start()
  host.show(page())
  host.click(page(), 'Clicks: 0')
  assert.deepEqual(host.stop(), { count: 1 })
})
```

`fuyu plugin check` 读取清单、对照文案、检查类型，并在内存里试打包。开发机用 Node 22.12 以上。若写 `engines.node`，范围要包含打包工具核对的 26.13.1。`fuyu plugin build` 输出目录，内有 `plugin.toml`、`plugin.mjs`、`assets/`、`THIRD_PARTY_NOTICES` 和可选说明。入口上限 5 MiB。工具把 SDK 和纯 JS 依赖一起打包，外部导入只留 Node 内置模块。

`check` validates metadata, translations and types and tries an in-memory bundle. Use Node 22.12 or newer. If specified, `engines.node` must include the bundler baseline of 26.13.1. `build` writes a directory containing `plugin.toml`, `plugin.mjs` (up to 5 MiB), `assets/`, `THIRD_PARTY_NOTICES` and optional documents. The SDK and JS dependencies ship inside the entry. Only Node built-ins remain external.

`fuyu plugin dev` 监听并重编。用 `--app` 或 `FUYU_APP` 指向调试版主程序，退出安全模式，启动主程序前把 `FUYU_NODE_PATH` 设为 Node 可执行文件的绝对路径。当前调试版读默认导出的函数或 `turn`，模板导出的定义只有 `createRuntime` 能创建带 `turn` 的实例。两边还没接上，先用上面的模拟宿主看效果。

`dev` watches and rebuilds. Set `--app` or `FUYU_APP` to the debug app, leave safe mode and set `FUYU_NODE_PATH` to an absolute Node executable path before launching the app. The current host expects a function or a default export with `turn`. The template exports a definition whose `createRuntime` returns that instance. Until the host handles this, use the fake above.

## 5. SDK 的宿主接口 / SDK host API

从 `plugin.mjs` 取默认导出，每个实例调用一次 `definition.createRuntime({ push, diagnostic })`。`runtime.turnJson(text, piece)` 接收原始 UTF-8 JSON 文本。`piece(text)` 收到前面的批次，返回值是最后一批，空批返回 `[]`。异步的 `push(batch)` 接收对象数组，先用入口导出的 `stringifyWire(batch)` 编码，再交给管道。传输整数是十进制 JSON 数字。保留原文，普通 JSON 解析会丢失大整数和 SQLite 的浮点标记。关闭实例时调用 `runtime.dispose()`。

Import the default definition from `plugin.mjs`. Create one runtime per instance. Pass original JSON text to `turnJson`. Send any earlier pieces before its returned final array. Encode asynchronous pushes using the entry's `stringifyWire` before crossing a worker boundary. Keep decimal integers and SQL real literals intact. `turn(batch)` is also available for in-process callers. Dispose the runtime when unloading.
