# 测试插件

> SDK 下一版起（见[更新日志](changelog.md)）。`fuyu-plugin test` 跑项目里的测试，`fuyu-plugin/testing` 的 `createTestHost()` 在测试进程里起一个**真的**插件宿主，把插件当开发插件装进去；只有碰系统和网络的地方换成假的。这样测出来的行为和装进浮屿时一样：漏写的 `inject` 会让插件一直等，没在 `fuyu.network` 里的主机会被拦下，插件关掉时没收拾干净的计时器会留下来。

## 跑起来

`npm create fuyu-plugin` 建的新项目带一个示例测试 `tests/host.test.ts` 和脚本 `"test": "fuyu-plugin test"`：

```bash
npm test
npx fuyu-plugin test --name "start button"    # 只跑名字匹配的
npx fuyu-plugin test . tests/host.test.ts     # 只跑这几个文件
```

老项目自己加：`package.json` 的 `scripts` 加 `"test": "fuyu-plugin test"`，`tsconfig.json` 的 `include` 加 `"tests"`，测试写在 `tests/` 下，文件名以 `.test.ts`（或 `.tsx`、`.mts`、`.js`、`.mjs`）结尾。

`fuyu-plugin test` 做三件事：

1. 像 `build` 一样把插件构建到 `build/test/package/`。`fuyu-plugin dev` 用的 `build/package/` 不动，开着 `dev` 也能跑测试。
2. 用 esbuild 把 `tests/` 下的测试文件编成 `build/test/tests/*.mjs`：TypeScript 和 JSX 都行，测试里 `import "../src/model.ts"` 的源码一起打进去，`node_modules` 里的包照常引用。
3. 交给 Node 自带的测试运行器（`node --test`），每个文件一个进程。报错的行号指回 `.ts` 源文件。

选项见[命令行](cli.md#test)。退出码：测试全过是 0，有没过的是 1。

## 一个测试长什么样

```ts
import { assert, createTestHost, test } from "fuyu-plugin/testing";
import { timersV1, type Timer } from "fuyu-plugin/services";
import { METHODS, TOPICS } from "../src/timers.ts";

const countdown = (at: number): Timer => ({ id: "t1", kind: "countdown", durationMs: 60_000, elapsedMs: 0, runningSince: at, alerted: false });

test("while a timer runs the windows get it every second", async (t) => {
  const host = await createTestHost();
  t.after(() => host.stop());
  const at = host.clock.now();
  const timers = host.provide(timersV1, { list: () => ({ timers: [countdown(at)], at }) });
  await host.idle();
  host.expectStatus("running");

  await host.clock.advance(3000);
  assert.equal(host.published.filter((message) => message.topic === TOPICS.timers).length, 4);

  timers.emit("changed", { timers: [], at: at + 3000 });
  await host.idle();
  assert.equal(host.clock.pending(), 0);
});
```

- `createTestHost()` 不带参数时装的是 `fuyu-plugin test` 刚构建的那份（它把路径放在环境变量 `FUYU_TEST_PLUGIN` 里）。每个测试起一个自己的宿主，用完 `host.stop()`，它会删掉宿主的临时文件夹。
- `test`、`describe`、`assert`（`node:assert/strict`）从 `fuyu-plugin/testing` 导入，不用装 `@types/node`。要用 `node:test` 的其他东西，装上 `@types/node` 直接导入也行。

## 什么是真的，什么是假的

| 真的（和浮屿里同一份代码） | 假的 |
|---|---|
| 按 `package.json` 当开发插件加载、`inject` 没到齐就等、启动失败的原因 | `ctx.http.fetch`：`host.fetch` 按路由回答，没路由的请求像断网一样失败 |
| `ctx.services`：注册、调用、事件，插件自己提供的服务 | `ctx.setTimeout`、`ctx.setInterval`、`ctx.sleep` 的时钟：`host.clock`，测试拨它才走 |
| `ctx.clients.handle` 和 `publish`（数据经过 JSON，和窗口收到的一样） | 浮屿主程序那头：`secrets/v1` 的钥匙串、独立窗口（`ctx.windows`）、全局快捷键、活动（`ctx.activities`），都存在内存里 |
| `ctx.commands`、`ctx.config`（按 `fuyu.config` 校验）、`ctx.settings.setup`、`ctx.locale` | `messages/v1`：默认的假实现回 `{ shown: true }`，发的通知记在 `host.notifications` |
| `ctx.dataDir`：临时文件夹里的真文件 | |
| `fuyu.network` 的检查：没声明的主机报 `undeclared-network`，进不到假网络 | |
| 插件关掉时撤掉它加的一切 | |

测试宿主里没有的：

- 窗口。没有岛和设置窗口连着，所以 `ctx.settings.open()`、`ctx.island.open()` 报 `not-ready`，和浮屿刚启动、岛还没连上时一样。窗口代码（`src/island.tsx`）用 `fuyu-plugin preview` 看，见[命令行](cli.md#preview)。
- 浮屿的内置服务（`timers/v1`、`todos/v1`、`media/v1`……）：插件用到的自己用 `host.provide()` 给一个假的。`accounts/v1` 要真的浏览器登录，测试里调用报 `no-method`。
- 假时钟只管插件的 `ctx` 计时器。`Date.now()`、全局的 `setTimeout` 都是真的；要测和钟点有关的逻辑，把时间当参数传进纯函数去测。

## 常用写法

### 给服务一个假的

```ts
const timers = host.provide(timersV1, {
  list: () => ({ timers: [], at: host.clock.now() }),
  start: () => ({ timer: countdown(host.clock.now()) }),
});
timers.emit("changed", { timers: [], at: 0 });   // 发事件给插件
timers.calls("start");                            // 插件调过的 start
await timers.dispose();                           // 服务走了，插件跟着等
```

只写用到的方法：没写的方法被调到时报 `not-faked`，提醒你补上。插件启动时就要用、又没写进 `inject` 等的服务，放进 `createTestHost({ services: [[timersV1, { ... }]] })`，宿主起来前就在。插件在等的服务，`provide` 之后 `await host.idle()` 它就启动了。

### 网络

```ts
import { json } from "fuyu-plugin/testing";

host.fetch.route("https://api.example.com/items", json([{ id: 1 }]));   // 这个地址、它下面的路径和带查询的都算
host.fetch.route("POST https://api.example.com/items", 201);            // 前面写方法只匹配这个方法；数字是状态码
host.fetch.route(/\/repos\/[^/]+$/, (request) => json({ url: request.url }));
host.fetch.fallback(() => { throw new TypeError("fetch failed"); });   // 没路由的请求怎么回
host.fetch.requests;                                                    // 到过假网络的请求：url、method、headers、body
host.fetch.reset();                                                     // 清掉路由和记录
```

回答可以是 `Response`、状态码、函数，别的值都当 JSON 回。后加的路由先匹配。`createTestHost({ fetch })` 设的是 `fallback`。

插件只有经 `ctx.http.fetch` 发的请求会进假网络，全局的 `fetch` 照样连真网络，所以宿主代码里发请求用 `ctx.http.fetch`（`inject` 里写 `http`）。

### 时间

```ts
await host.clock.advance(60_000);   // 往前走一分钟，途中到点的计时器按顺序跑
await host.clock.next();            // 走到下一个计时器并跑它
await host.clock.runAll();          // 跑到一个不剩（停不下来的 setInterval 跑 1000 次后报错）
host.clock.timers();                // 还在等的计时器：id、到点时间 at、设的毫秒数 delay、是否重复
host.clock.pending();               // 还剩几个；插件关掉后应该是 0
```

`createTestHost({ now })` 定假时钟从哪一刻开始，默认是现在。

### 等异步收尾

`await host.idle()` 等到插件把手上的事做完：宿主加载、对假服务的调用、假网络的请求，以及已经到点的计时器。窗口方法里 `void` 出去的后台工作，在 `host.call()` 之后再 `idle()` 一次就收得住。5 秒还没完就失败，告诉你在等什么（`idle({ timeoutMs })` 改时长）。

它看不见插件自己碰的东西：真的文件读写、子进程、全局计时器。要等这些，让插件在做完时 `publish` 一下，或者通过窗口方法把结果交回来。

### 数据、设置和重启

```ts
const host = await createTestHost({
  data: { "cache.json": { items: [] }, "notes/a.txt": "hi" },   // 启动前放进 ctx.dataDir，对象存成 JSON
  config: { city: "Hangzhou" },                                 // ctx.config 存好的设置
  secrets: { token: "abc" },                                    // secrets/v1 里已经有的
  locale: "en",
});
host.readJson("cache.json");          // 插件写下的文件；没有是 null
await host.setConfig({ city: "" });   // 像设置页那样改设置，ctx.config.onChange 会跑
await host.restart();                 // 关掉再打开，数据文件夹留着：测保存和读回
await host.disable();                 // 关掉：插件加的计时器、服务、窗口方法都该没了
await host.setLocale("zh-CN");
```

### 断言

| 方法 | 不对时说什么 |
|---|---|
| `host.expectStatus("running")` | 插件现在的状态；在等哪些服务、启动失败的原因和最近几条报错 |
| `host.expectPublished(topic, data?)` | 返回最近一条匹配的；没有就列出发过的 |
| `host.expectCalled(timersV1, "start", params?)` | 返回第一次匹配的调用；没有就列出调过的 |
| `host.expectNotified({ title: /完成/ })` | 返回第一条匹配的通知；没有就列出发过的 |

匹配的写法：对象只比写出来的字段（可以嵌套），字符串字段可以给正则，也可以给一个返回真假的函数。`host.status()` 是浮屿设置页看到的那份状态，`host.status().setup` 是 `ctx.settings.setup` 报的「待设置」。

### 窗口方法、命令、独立窗口、活动

```ts
await host.call("getState", { soft: true });                   // 像岛那样调 ctx.clients.handle 的方法
await host.call("getState", null, { window: "settings" });      // 换成设置窗口来调
await host.command("refresh");                                   // 跑 ctx.commands.register 的命令
await host.windows();                                            // 插件开着的独立窗口
await host.windowEvent("panel", "closed");                       // 发窗口事件给 ctx.windows.onEvent
host.activities();                                               // 插件放在岛上的活动
await host.pressActivity("sync", "stop");                        // 像用户那样按活动上的按钮
```

## 不用 `fuyu-plugin test` 时

`createTestHost({ plugin: "build/package" })` 装 `fuyu-plugin build` 构建好的那份，测试可以用任何运行器跑。注意先重新构建，不然测的是旧代码；`fuyu-plugin test` 每次都重新构建，就是为了这个。

## API 一览

| `fuyu-plugin/testing` 导出 | 是什么 |
|---|---|
| `createTestHost(options?)` | 起宿主、装插件、等它加载完。选项：`plugin`、`data`、`config`、`secrets`、`services`、`fetch`、`now`、`locale`、`appVersion` |
| `json(data, init?)` | JSON 的 `Response` |
| `test`、`describe`、`it`、`before`、`after`、`beforeEach`、`afterEach`、`assert` | `node:test` 和 `node:assert/strict` |
| `FakeClock`、`FakeFetch`、`matches` | 单独用的假时钟、假网络、匹配函数 |

测试宿主的成员：`id`、`dataDir`、`clock`、`fetch`、`calls`、`published`、`notifications`、`logs`、`status()`、`idle()`、`call()`、`command()`、`provide()`、`config()`、`setConfig()`、`readData()`、`readJson()`、`writeData()`、`secrets()`、`windows()`、`windowEvent()`、`activities()`、`pressActivity()`、`setLocale()`、`disable()`、`enable()`、`restart()`、四个 `expect*`、`stop()`；底下的真宿主在 `host.host`、它的根上下文在 `host.ctx`。签名和说明在包里的类型声明 `types/testing.d.mts`。

浮屿仓库里官方插件的测试也用它（`tests/unit/plugin/e66-countdown.test.mjs`、`official-plugin-stock.test.mjs`、`e66-weather.test.mjs`），可以照着写。
