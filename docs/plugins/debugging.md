# 调试插件

插件出了问题，先看三样：浮屿有没有加载新代码、插件自己打了什么、哪里报错。宿主部分（`src/host.ts`）跑在浮屿的插件进程里，窗口部分（`src/island.tsx` 这类）跑在浮屿的窗口里，两边调试的办法不一样。

| 想做什么 | 用什么 |
|---|---|
| 改了代码马上在浮屿里生效 | `npm run dev`（`fuyu-plugin dev`），见[改了自动重新加载](#改了自动重新加载) |
| 看宿主部分和窗口部分的 `console.log`、报错、启动没启动 | `npm run dev` 的终端，或 `npx fuyu-plugin logs`，见[看日志](#看日志) |
| 不开终端，在浮屿里看日志、重新加载 | 设置 → 插件，开发中的插件那一行的「日志」「重新加载」，见[在设置里看](#在设置里看) |
| 插件一直 `waiting`、启动失败，想知道为什么、怎么修，谁依赖谁 | `npx fuyu-plugin diag`，或 设置 → 插件 → 详情的「诊断」，见[插件为什么没启动](#插件为什么没启动) |
| 在宿主代码里打断点 | `npx fuyu-plugin dev --inspect`，见[打断点](#打断点) |
| 插件启动慢、让浮屿一卡一卡的，想知道慢在哪 | `npm run dev` 终端里的 `start`、`slow`、`lag` 行，`dev --inspect` 后录 CPU profile、拍堆快照，见[找出慢在哪](#找出慢在哪) |
| 调界面：看元素、样式、界面代码的控制台和网络 | `npx fuyu-plugin preview --watch --open`，用浏览器自带的开发者工具，见[调界面](#调界面) |
| 看插件存了什么数据、设置和密钥名字，清成刚装好的样子 | `npx fuyu-plugin data`、`npx fuyu-plugin data --reset`，见[看和重置插件的数据](#看和重置插件的数据) |
| 不真去锁屏、等计时到点，直接看插件怎么反应；以插件的身份调服务；看插件调了哪些服务 | `npx fuyu-plugin trigger`、`emit`、`call`，`npm run dev -- --calls`，见[手动触发事件和调服务](#手动触发事件和调服务) |
| 让 Claude Code、Codex 这类 AI 自己重新加载插件、看日志和诊断、截图、调服务 | `npx fuyu-plugin dev-mcp`（MCP），或同样功能的命令，见[让 AI 接上调试工具](#让-ai-接上调试工具) |
| 用单独一份数据开发，不碰平时用的待办、剪贴板和设置 | 用 `FUYU_HOME` 另开一份浮屿，`dev --data-dir` 指过去，见[用单独一份数据开发](#用单独一份数据开发) |
| 在 Mac 上调另一台电脑（比如 Windows）上浮屿里的插件 | `ssh -L 9229:127.0.0.1:9229` 转发调试口，见[调另一台电脑上的浮屿](#调另一台电脑上的浮屿) |
| 看插件实际用了哪些服务、连了哪些网址、读写了哪些文件 | 浮屿 设置 → 插件 → 这个插件的详情 |

下面说的开发日志、自动重新加载和 `--inspect` 要 0.3.15 之后的浮屿和下一版 `fuyu-plugin`（[SDK 更新日志](changelog.md)）。

## 改了自动重新加载

在插件文件夹里开着：

```bash
npm run dev
```

它先构建，把插件登记进浮屿（`plugins.yml` 里 `source: dev`），然后盯着 `src/` 和 `package.json`：保存后重新构建，浮屿大约一秒内停掉旧的、加载新的，宿主部分和窗口部分一起换。不用重启浮屿。

- 构建失败时终端里有错误和文件位置，浮屿继续跑上一次构建好的版本。
- 插件停用时撤不掉的东西（全局 `setTimeout`、`addEventListener`）会在每次重新加载后多一份，这也是 `npm run lint` 拦它们的原因。
- 不想让浮屿再加载开发中的版本：`npx fuyu-plugin dev --clean`。

## 看日志

`npm run dev` 的终端除了构建结果，还会实时打出浮屿那边这个插件的情况：

```text
dev @someone/fuyu-water -> build/package (registered in ~/.fuyu/plugins-v3/plugins.yml)
21:04:12 status running
21:04:12 info   water: loaded 3 cups for today
21:05:40 reload reloaded the new build
21:05:40 error  TypeError: Cannot read properties of undefined (reading 'cups')
    at file:///…/build/package/dist/host.js?fuyu-v=…:41:18
21:05:40 status failed: TypeError: Cannot read properties of undefined (reading 'cups')
```

| 一行开头 | 是什么 |
|---|---|
| `info`、`warn`、`error`、`debug` | 宿主代码里的 `console.log` / `info` / `warn` / `error` / `debug` |
| `error` 后跟堆栈 | 宿主代码里没接住的错误：事件回调、定时器、服务方法里抛出来的 |
| `status` | 插件的状态：`running` 运行中，`failed: …` 启动失败和原因，`waiting for …` 在等别的插件提供服务，`disabled` 被关掉了 |
| `reload` | 浮屿加载了新构建的版本 |
| `start`、`slow`、`lag` | 加载用了多久、卡住插件进程的回调、查不到是谁的卡顿，见[找出慢在哪](#找出慢在哪) |

窗口部分（岛上页面、收起条、设置页、插件窗口）的 `console.*`、没接住的错误和 Promise 拒绝、窗口代码没加载起来的原因也进同一份日志，前面用括号标出是哪个窗口：

```text
21:06:02 info   (island) cups clicked 4
21:06:03 error  (island) TypeError: Cannot read properties of null (reading 'focus')
    at fuyu-plugin://localhost/dev/@someone/fuyu-water/dist/island.js?v=…:12:9
21:06:09 error  (settings) unhandled rejection: Error: 401 Unauthorized
```

浮屿按调用栈里的文件地址认是哪个插件打的，所以插件自己的代码直接调 `console` 才认得出来；经过别的库转一道、栈里看不到插件文件的那种不算。一个窗口每 0.25 秒最多送 100 行，多出来的只记一句「dropped N more lines」。

`warn` 和 `error` 写到标准错误，其余写到标准输出；终端支持颜色时按级别上色（设了 `NO_COLOR` 不上色）。

没开着 `dev` 时，用 `logs` 翻：

```bash
npx fuyu-plugin logs              # 最近 50 行
npx fuyu-plugin logs --follow     # 接着往下看，Ctrl+C 停
npx fuyu-plugin logs --lines 0 --json > log.jsonl
```

日志只写开发中的插件（`source: dev`），从市场装的插件不写。文件在浮屿插件数据目录的 `dev-logs/` 下，一个插件一个 `.jsonl`，超过 1 MB 时旧的挪成 `.old`。浮屿的家目录不在默认位置时，和 `dev` 一样用 `--data-dir` 或环境变量 `FUYU_PLUGINS_V3_DIR` 指过去。

`dev` 开了 10 秒还没有任何日志，会提示一句：多半是浮屿没在运行，或者浮屿的版本太旧、还不写开发日志。

## 在设置里看

浮屿 设置 → 插件 里，开发中的插件（`npm run dev` 登记的）那一行多两个按钮：

- **日志**：打开这个插件最近 200 条开发日志，和 `logs` 读的是同一份，开着时每 2 秒刷新；「清空」删掉日志文件（`dev-logs/` 下这个插件的 `.jsonl` 和 `.old`）。
- **重新加载**：不用重新构建，让浮屿把插件的宿主部分和窗口部分再加载一次，像刚构建完那样。插件里有只在启动时跑一次的逻辑、或者想把内存里的状态清掉时用。

插件这次运行里写进日志的错误（报错、启动失败、窗口里没接住的错误）还没看过时，插件名旁有一个红点，打开「日志」看过就消失。浮屿重启后从零算。从市场装的插件没有这两个按钮。

## 插件为什么没启动

插件一直 `waiting for …`、启动失败、被停掉时，浮屿会算出具体原因，每条带一个固定的编号和修法：

```bash
npx fuyu-plugin diag                     # 当前文件夹的插件
npx fuyu-plugin diag @someone/fuyu-water # 指定插件，也可以是别人的插件
npx fuyu-plugin diag --all               # 所有插件一行一个
npx fuyu-plugin diag --json              # 给脚本和 AI 读
npx fuyu-plugin diag --locale zh-CN      # 中文的原因和修法
```

```text
@someone/fuyu-water (1.0.0, dev): waiting
  error   Waits for the service fuyu.weather/v1: @fuyu/weather provides it but did not start (weather API key missing). [service-provider-failed]
          fix: Fix @fuyu/weather first; fuyu-plugin diag @fuyu/weather shows why it did not start.
  error   Waits for the service bob.calendar/v1, and no installed plugin provides it. [service-missing]
          The market has @bob/calendar, which provides it.
          fix: Install the plugin that provides bob.calendar/v1 (a plugin named @bob/…). …
  depends on
    clients                 from Fuyu
    fuyu.weather/v1         from @fuyu/weather (failed)
    bob.calendar/v1         nobody provides it
    ann.maps/v1 (optional)  from @ann/maps (disabled)
  used by
    nobody
  development log: waiting since 21:04:12 (fuyu-plugin logs for the rest)
```

「depends on」是插件 `inject` 的服务（可选的标 `optional`）和 `fuyu.requires` 里的插件，后面是谁提供、提供方现在什么状态；「used by」是哪些插件经哪个服务用到它。有 `error` 级的原因时退出码是 1。

原因的编号：

| 编号 | 什么情况 | 怎么修 |
|---|---|---|
| `service-missing` | 等的服务（`<scope>.<名字>/v1`）没有已装的插件提供；`diag` 和设置页会再查市场里有没有 | 装上提供它的插件；插件没有它也能跑就两处都改成可选：代码的 `inject` 里写 `{ required: false }`，`package.json` 里挪进 `fuyu.inject.optional` |
| `app-service-missing` | 等的是浮屿自己的服务（名字里没有 `.`），这一版浮屿没有 | 升级浮屿；作者把 `engines.fuyu` 提到加入这项服务的那一版，或像上一行一样两处都改成可选 |
| `service-provider-off` / `-failed` / `-waiting` / `-not-running` | 有插件提供这项服务，但它停用了 / 没启动（附原因）/ 自己也在等 / 没在运行 | 先处理提供方，`diag <提供方>` 看它的原因 |
| `service-not-provided` | 提供方在运行，却没提供（`provide` 出错，或插件页里这项服务被关了） | 看提供方的日志和服务开关 |
| `required-plugin-missing` / `-off` / `-version` | `fuyu.requires` 里的插件没装 / 停用了 / 版本不对 | 安装、打开或更新那个插件 |
| `engine-mismatch` | `engines.fuyu` 不包含当前浮屿 | 升级浮屿，或把下限改成插件用到的接口都有的最早版本 |
| `dev-engine-mismatch` | 开发中的插件 `engines.fuyu` 不包含当前浮屿（告警）：开发插件照常加载，打包后在这一版上装不上 | 跑 `fuyu-plugin check`，按 `engines`、`engines-too-low` 的提示改范围 |
| `manifest-invalid`、`load-rejected`、`package-missing` | `package.json` 没通过检查、文件被改坏、包或开发文件夹不见了 | `fuyu-plugin check`，重新安装或重新 `dev` |
| `import-failed`、`start-failed` | 代码没加载起来、`apply` 里抛了错 | 看 `logs` 里的完整堆栈 |
| `config-invalid`、`config-ignored` | 配置不符合插件的 `Config`；保存的设置里有不合格式的值（这几项改用默认值） | 在插件设置里改正或重置 |
| `service-restricted` | 插件在等一项服务，但它是手动安装的、受限运行，这项服务（如 `approvals/v1`、`secrets/v1`、`capture/v1`、`input/v1`、`mcp.client/v1`、`selection/v1`、`windows.manage/v1`、`agents.transcript/v1` 等 17 项）在受限运行里不开放 | 从市场安装，或在插件详情里信任它；作者：这些服务只给市场安装或已信任的插件用，写插件时别把它们当成受限运行里必有的 |
| `service-out-of-reach` | 插件在等的服务其实已在主插件宿主里运行，但这个插件跑在受限进程或独立进程里，不能直接注入它 | 手动安装的插件：从市场安装或信任它；作者：声明了 `isolation: "process"` 的插件改用 `ctx.extensions` 或别的服务，或去掉这个设置 |
| `seam-out-of-reach` | 插件在等 `search.sources` 这类内置接缝，但它跑在受限进程或独立进程里，够不到主宿主里的接缝；插件照常运行，只是加在那里的内容不出现 | 从市场安装或信任它；声明了 `isolation: "process"` 的去掉这个设置，或改用 `ctx.extensions.contribute` |
| `permission-restricted`、`permission-denied` | 手动安装的插件受限运行、用了不能用的 `ctx.*`；插件进程拒绝了一次文件或程序访问 | 从市场安装或信任它；文件放在 `ctx.dataDir` 下 |
| `network-undeclared`、`experimental-undeclared`、`manifest-undeclared` | 访问没写进 `fuyu.network` 的地址被拦；用了没声明的实验服务；注册了清单没声明的服务、窗口或命令 | 写进对应的清单字段，再重新构建 |
| `service-conflict`、`service-name-not-allowed` | 服务已经由别的插件提供；服务名不在插件的 scope 下 | 停用其中一个；按 `<scope>.<名字>/v1` 改名（`defineService()` 和 `fuyu.provides` 一起改），替换内置服务写进 `fuyu.replaces` |
| `paused-errors` | 短时间内反复报错被暂停 | 修好后在详情页重启插件 |
| `turned-off`、`dormant`、`safe-mode`、`bisect-off`、`optional-service-missing` | 说明，不是错：停用了、用到时才启动、安全模式或插件二分关了它、可选服务暂时没有 | 按需处理 |

编号和中英文的原因、修法在 `fuyu-plugin` 包里（`DIAGNOSIS`，`explainProblem()`），自己的工具可以直接用。

- `diag` 读的是浮屿写的 `dev-logs/diagnosis.json`：只要登记着开发中的插件（`npm run dev`），浮屿就把**所有**插件的诊断写在这里，浮屿退出时删掉。已安装的插件只写状态和问题编号，不写它报错时的原话（里面可能有路径或密钥）；开发中的插件照写全文。浮屿没在运行或没有开发中的插件时，`diag` 会说明，并给出开发日志里最后记下的状态和原因。
- `npm run dev` 的终端和 `logs` 里，开发中的插件出问题时多一行 `diag`，写着原因和修法。
- 不开终端：设置 → 插件 → 插件详情 → **诊断**，内容和 `diag` 一样（措辞面向用户），提供方和依赖它的插件可以点过去，缺的服务市场里有时直接给出入口。这一页对所有插件都有，不需要开发中的插件。

## 打断点

```bash
npx fuyu-plugin dev --inspect
```

它让正在运行的插件进程打开 Node 的调试口 `127.0.0.1:9229`，然后照常盯着源码。接着用下面任一种连上去：

- **Chrome 或 Edge**：地址栏打开 `chrome://inspect`（Edge 是 `edge://inspect`），「Remote Target」下面出现浮屿的插件进程，点 `inspect`。在 Sources 里按 Ctrl+P（Mac 上 ⌘P）搜 `host.ts` 打开源码，点行号打断点。
- **VS Code**：装了浮屿的 VS Code 扩展（0.4.0 起，见下面「VS Code 扩展」），「运行和调试」的下拉里直接有「Fuyu: attach to the plugin host」，新建 `launch.json` 时也会自动填上。没装时在命令面板里运行「Debug: Attach to Node Process」，或者在 `.vscode/launch.json` 里加：

  ```json
  {
    "type": "node",
    "request": "attach",
    "name": "浮屿插件进程",
    "port": 9229,
    "skipFiles": ["<node_internals>/**"]
  }
  ```

`dev` 的构建在宿主部分末尾内嵌了 source map，调试器按它把 `build/package/dist/host.js` 映回 `src/` 下的源码，断点直接打在源码里；`build`、`pack` 的产物不带。构建不压缩，打在 `dist/host.js` 里也行，变量名和代码结构跟源码一致，只是多个文件合成了一个。在控制台里能直接看变量、调函数。

注意：

- 调试口一直开到浮屿退出，而且整个插件进程（包括别的插件）都能被连上的调试器读写。调完退出浮屿再打开，调试口就关了。
- 9229 被别的程序占了时打不开，浮屿的日志里会写原因；先关掉占着它的程序。
- 每次重新加载，插件的代码换成新地址（`?fuyu-v=…`），之前打在旧文件里的断点要在新文件里再打一次。

### VS Code 扩展

浮屿在设置的「AI 代理」→「编辑器扩展」里给 VS Code（以及 Cursor、Windsurf、VSCodium 等）装的扩展 `tixxin.fuyu`，0.4.0 起也帮插件作者：

- `package.json` 的 `fuyu` 段有补全、悬停说明和校验，规则和 `fuyu-plugin check` 用的清单 Schema 是同一份；别的 `package.json` 不受影响。
- 片段：宿主代码里打 `fuyu-host`、`fuyu-handle`、`fuyu-publish`、`fuyu-command`、`fuyu-service`、`fuyu-test`，窗口代码（`.tsx`）里打 `fuyu-page`、`fuyu-collapsed`、`fuyu-settings`、`fuyu-window`、`fuyu-render`。
- 调试：上面那个「Fuyu: attach to the plugin host」配置，先在终端跑 `npx fuyu-plugin dev --inspect`。
- 问题面板：命令面板里运行「Fuyu: Check plugin」，在插件项目里跑 `npx fuyu-plugin check --json`，清单的问题标在 `package.json` 对应的键上，源码的问题标在文件和行上。设置 `fuyu.checkOnSave` 打开后，保存插件里的文件就自动查一次（默认关，查一次要构建一遍）。插件项目里要先 `npm install` 装好 `fuyu-plugin`。

## 找出慢在哪

所有插件的宿主部分跑在浮屿的同一个插件进程、同一个线程里：一个回调同步跑 200 毫秒，这 200 毫秒里别的插件、浮屿窗口发来的请求都得等，用户看到的就是岛和插件一起卡一下。`npm run dev` 的终端会把这几种情况打出来：

```text
21:04:12 start  started in 48.2 ms (import 31 ms, apply 17.2 ms)
21:04:30 slow   clipboard/v1.on("changed") at src/host.ts:27:13 blocked the plugin host for 212 ms (limit 50 ms)
21:04:35 slow   clipboard/v1.on("changed") blocked 3 more times in the last 5 s, up to 230 ms
21:05:02 lag    event loop blocked 304.9 ms, not inside a timed callback (…): profile it with --inspect
```

| 一行开头 | 是什么 |
|---|---|
| `start` | 每次加载（包括改了代码后的重新加载）从开始导入到 `apply` 跑完用了多久：`import` 是读入模块并执行顶层代码，`waiting for services` 是等 `inject` 里的服务，`apply` 是 `apply` 或构造函数（`async` 的算到它返回的 Promise 完成） |
| `slow` | 插件的一次回调同步跑超过 50 毫秒：写着是哪个回调（`apply`、服务事件的 `<服务>.on("事件")`、`ctx.on("事件")`、`ctx.setTimeout()`、`ctx.setInterval()`、`command <命令>`、`ctx.config.onChange()` 这类）和注册它的那一行（`dev` 的构建带 source map，写源码的文件、行号、列号；旧版 `fuyu-plugin` 构建的没有 source map，写构建产物 `dist/host.js` 里的）。同一个回调 5 秒内又慢了，不再一行一行打，攒成一行「N more times … up to …」 |
| `lag` | 插件进程卡住超过 100 毫秒，但不是哪个计时的回调造成的，见下面 |

- 只算同步的部分：`await` 之前那一段。回调里 `await fetch(…)` 等网络不算慢，它不挡别人。
- 默认 50 毫秒，`npm run dev -- --slow-ms 100` 调；它写进 `plugins.yml` 里这个插件那一项，下次不带就回到 50。`lag` 从 100 毫秒起报，`--slow-ms` 大于 100 时跟着它。
- `slow` 和 `lag` 是 `warn`：写到标准错误、标黄，设置 → 插件 → 日志 里也有。`logs` 不合并，每条都打，`--json` 看全部字段（见[命令行](cli.md#logs)）。
- 只有登记着开发中的插件（`npm run dev`）时浮屿才开这些计时，只给开发中的插件写；平时用的浮屿不多花开销。设置 → 插件 → 详情里的累计 CPU、`apply` 耗时、计时器和监听器个数是另一回事：所有插件都有，看的是总量。

**`lag` 为什么归不到某个插件。** 浮屿能计时的是插件「被叫到」的那一下：`apply`、事件回调、`ctx.setTimeout` / `ctx.setInterval`、命令、设置变化这类。下面这些跑在计时之外，卡住了只量得出进程卡了多久，量不出是谁：

- `await` 之后的代码、`.then()` 里的回调（Promise 接着跑的那一段）；
- 直接用的全局 `setTimeout` / `setInterval`、Node 的流和事件（这也是要用 `ctx.setTimeout` 的原因之一）；
- 加载模块、浮屿自己的工作、垃圾回收。

这时 `lag` 写进每个开发中的插件的日志。同一时刻别的插件（比如从市场装的）有回调慢了，会列在 `slow at that moment:` 后面，那多半就是它；同一时刻自己的插件已经有一条 `slow` 能解释这次卡顿时，不再重复记 `lag`。要找到 `lag` 是哪段代码，录一份 CPU profile。

### 录 CPU profile

1. `npm run dev -- --inspect`，Chrome 打开 `chrome://inspect` 连上插件进程（同[打断点](#打断点)）。先在 Sources 里点「Deactivate breakpoints」把断点停用，免得录到一半停住。
2. 打开 **Performance** 面板（旧版 Chrome 叫 **Profiler**），点录制，在浮屿里把卡的操作做一遍，停止。
3. 看长条：火焰图里最宽的那段就是卡住的那次，点它看是哪个函数、哪个文件的哪一行；下面的 **Bottom-up** 按自身耗时排，最上面的就是最花时间的函数。

插件进程里混着所有插件和浮屿自己的代码（`plugin-base`、Node 内部），profile 里也全在。只看自己的：

- 每个函数后面写着它来自哪个文件。开发中的插件的文件是 `…/build/package/dist/host.js?fuyu-v=…`，从市场装的插件是 `…/plugins-v3/packages/@作者/插件名/dist/host.js`。
- **Bottom-up** 或 **Call tree** 的分组选「Group by URL」，自己那份 `dist/host.js` 一组就是自己插件花的时间；上面的过滤框输入插件文件夹名，只留匹配的行。
- 想把别的插件排除干净，用[单独一份数据](#用单独一份数据开发)、里面只装自己的插件再录。

### 看内存

1. 连上插件进程后打开 **Memory** 面板，选「Heap snapshot」，拍一张。
2. 在浮屿里把怀疑漏内存的操作反复做几遍（比如重新加载几次、开关几次窗口），再拍一张。
3. 第二张的视图选「Comparison」和第一张比，按「# Delta」或「Size delta」排，看哪类对象一直在涨；点开一个对象，下面的 **Retainers** 说明是谁拿着它不放。

堆快照也是整个进程的：所有插件的对象混在一起，浮屿分不出一个对象属于哪个插件。上面的「Filter by class」输入自己代码里的类名过滤，所以给要找的数据结构写成 `class`，比一堆字面量 `{}`（显示成 `Object`）好找；重新加载以后旧版本的类还在快照里，多半是有计时器、监听器或全局变量没在插件停下时清掉。

调完退出浮屿再打开，调试口就关了。

## 调界面

窗口部分在浮屿里调试不方便：浮屿的正式版没有开发者工具。界面先在浏览器里调：

```bash
npx fuyu-plugin preview --watch --open
```

浏览器里运行的是插件真的岛上页面和收起条（主题、语言能切），宿主调用由 `shots/sample.ts` 里的示例数据应答，改了源码或示例数据页面自己刷新。按 F12 打开浏览器的开发者工具：

- **Elements**：看元素和样式，主题变量 `--fuyu-plugin-*` 在这里能直接改着试。
- **Console**：界面代码的 `console.log` 和报错。插件跑在一个沙箱框架里，控制台上方的下拉框选那个框架，才能在控制台里访问它的变量。
- **Network**：界面代码自己发的请求。
- **Sources**：按 Ctrl+P 搜插件的文件打断点。

示例数据就是模拟数据：想看空状态、出错、数据很多的样子，改 `shots/sample.ts` 的应答就行，写法见[截图和封面](screenshots.md#示例数据)。示例数据没接住的调用，页面底下会提示。

界面在浏览器里对了，再用 `npm run dev` 到浮屿里看真实数据。

## 手动触发事件和调服务

想看插件对「Agent 会话变了」「锁屏」「计时到点」「通知上的按钮被按了」怎么反应，不用真去做一遍。浮屿开着、插件在 `npm run dev` 下时：

```bash
npx fuyu-plugin trigger --list                       # 能发的场景，* 标出插件在听的
npx fuyu-plugin trigger timer-due                    # 这个插件开的倒计时到点了
npx fuyu-plugin trigger battery-low --set percent=5  # 改数据里的字段，--set 可以写多个
npx fuyu-plugin emit timers/v1.changed --data '{"timers":[],"at":0}'   # 自己写事件和数据
npx fuyu-plugin call clipboard/v1.history --json '{"limit":3}'         # 以插件的身份调服务
```

- `trigger` 的场景都是浮屿真会发给插件的事件，数据照真的格式：Agent 会话变化（`agents/v1`），换前台应用、空闲、锁屏、睡眠、电量、网络、显示器（`system-context/v1`），计时、待办、播放、日历，新复制（`clipboard/v1` 的 `captured`），消息通知和通知上的按钮（`messages/v1`），还有活动上的按钮（`ctx.activities.onPress`）。浮屿没有给插件的「岛展开收起」事件，所以也没有这个场景；剪贴板内容用 `call clipboard/v1.history` 看；岛上页面是展开到它时才挂载的，用 [`preview`](#调界面) 调。
- 事件只发给这个插件**宿主代码**里的监听：别的插件、浮屿自己的窗口都收不到，不会被假数据弄乱；插件窗口代码里的监听也收不到。插件没在听这个事件时，命令列出它在听什么，退出码 1。
- `call` 和插件里 `ctx.services.get(…)` 再调方法一样：服务那头看到的调用方就是这个插件，实验接口照样要写进 `fuyu.experimental`。返回值以 JSON 打到标准输出，可以接 `jq`；失败时打出错误码，退出码 1。会改数据的方法（比如 `todos/v1.add`）是真的改。
- 只对开发中的插件（`source: dev`）有效，市场装的、手动装的插件一律拒绝。浮屿登记着开发中的插件时才在 `127.0.0.1` 上开这个口子，端口和每次启动新生成的令牌写在 `plugins-v3/dev-logs/console.json`，只有你自己的账户读得到；没有开发中的插件了就关掉。

选项见[命令行](cli.md#call)。

### 看插件调了哪些服务

```bash
npm run dev -- --calls
npx fuyu-plugin logs --calls
```

```text
21:10:03 call   timers/v1.list -> 1.2 ms
21:10:04 call   todos/v1.add {"title":"buy milk"} -> failed after 0.4 ms: bad-params: …
21:10:05 call   (window island) timers/v1.start {"kind":"countdown","durationMs":300000} -> 2.1 ms
21:10:07 call   (console) clipboard/v1.history {"limit":3} -> 8.7 ms
```

一行是一次服务调用：服务.方法、参数摘要、耗时，失败时是错误码和原因。括号里是调用方：没有括号是插件的宿主代码，`window island` 是它在岛上的页面，`console` 是 `fuyu-plugin call`；别的插件调你提供的服务时，括号里是那个插件。参数只记摘要：字符串截到 40 个字，看着像密码、令牌的字段和 `secrets/v1`、`accounts/v1` 的参数只记长度。每个插件每秒最多记 20 次，多出来的只记个数。不加 `--calls` 时不显示，设置里的日志也不显示。

## 看和重置插件的数据

```bash
npx fuyu-plugin data            # 数据文件夹里的文件、设置、密钥的名字
npx fuyu-plugin data --reset    # 清掉数据和设置，插件从头开始
```

```text
@someone/fuyu-water (dev entry in ~/.fuyu/plugins-v3/plugins.yml)
data folder  ~/.fuyu/plugins-v3/data/@someone/fuyu-water (2 files, 1.4 KB)
  cups.json     1.1 KB  2026-12-04 09:12
  config.json    312 B  2026-12-04 09:10
settings     config.json
  {
    "goal": 8
  }
secrets      token (in the system credential store; values are not shown)
```

- 数据文件夹就是插件的 `ctx.dataDir`，设置是 `ctx.config` 存的 `config.json`，都在里面。
- 密钥只列名字，值从来不打，命令行也不去读系统凭据。
- `--reset` 只给开发中的插件用：浮屿开着时先把插件关掉、等它停下，再删数据文件夹，然后打开，插件像刚装好一样从头跑。删之前会问一句，脚本里加 `--yes`。密钥不删，要清就在插件里调 `secrets.remove`。

测「第一次打开」的流程（引导、默认设置、迁移旧数据）时最有用。详见[命令行](cli.md#data)。

## 让 AI 接上调试工具

AI 改完插件代码，要自己知道插件跑起来没有、报了什么错，不用你截图转述。`fuyu-plugin dev-mcp` 把这一页的命令做成一个 MCP 服务器，只作用于一个文件夹里开发中的插件（`source: dev`）：

| 工具 | 做什么 | 同样功能的命令 |
|---|---|---|
| `reload` | 构建，没登记就登记成开发中的插件，让浮屿加载新构建，等到它运行或失败；返回状态、没跑起来的原因和修法、这期间的日志 | `fuyu-plugin reload` |
| `logs` | 最近的开发日志，可按种类（`log`、`error`、`status`、`diagnosis`、`perf`、`reload`、`call`）、级别、时间过滤，限条数；返回的 `now` 下次传给 `since`，只读新的 | `fuyu-plugin logs --json` |
| `diag` | 现在的状态，每条原因带修法和这一页的链接，用到的服务和提供方、谁依赖它 | `fuyu-plugin diag --json` |
| `shots` | 用 `shots/sample.ts` 的示例数据截岛上页面、收起条和设置分节（不是浮屿里正开着的窗口），返回图片路径，`inline: true` 时把图片一起返回 | `fuyu-plugin shots --matrix` |
| `call`、`emit`、`trigger` | 以插件的身份调服务、只给它发服务事件、发浮屿真会发的场景；`trigger` 不给场景时列出场景和插件在听哪些 | `fuyu-plugin call`、`emit`、`trigger` |
| `data` | 数据文件夹里的文件、存的设置、密钥的名字 | `fuyu-plugin data --json` |
| `reset_data` | 清掉数据和设置，插件从头跑；必须传 `confirm: true`，工具说明要 AI 只在你要求时用 | `fuyu-plugin data --reset` |

浮屿要开着。第一次 `reload` 会把插件登记进浮屿，之后 AI 每改一次代码调一次 `reload` 就行，`npm run dev` 开不开都可以。浮屿没开时，要浮屿的工具直接回「浮屿没在运行」和该怎么做；`logs`、`data` 照样读得到上次留下的。对应的命令退出码是 1 的情况（`call` 失败、`emit` / `trigger` 没有监听收到、`reload` 后插件没在运行、`diag` 有 `error` 级的原因），工具结果都标 `isError`，内容照样是完整的答复。

**Claude Code**：在插件文件夹里跑一次，写进项目的 `.mcp.json`（提交后一起开发的人也有）：

```bash
claude mcp add --scope project fuyu-plugin -- npx fuyu-plugin dev-mcp
```

等于在插件文件夹里写：

```json
{
  "mcpServers": {
    "fuyu-plugin": { "command": "npx", "args": ["fuyu-plugin", "dev-mcp"] }
  }
}
```

Claude Code 在项目文件夹里启动它，所以不用写路径；第一次用项目里的服务器时它会问一句。Windows 上（不是 WSL）`npx` 要经 `cmd /c`：`claude mcp add --scope project fuyu-plugin -- cmd /c npx fuyu-plugin dev-mcp`。在 PowerShell 里后面还要带参数（例如 `--data-dir <文件夹>`）时，把开头的 `claude` 写成 `claude.cmd`：PowerShell 调 `claude.ps1` 会吃掉 `--`，报 `unknown option '--data-dir'`。

**Codex**：写进 `~/.codex/config.toml`，`cwd` 写插件文件夹的绝对路径：

```toml
[mcp_servers.fuyu-plugin]
command = "npx"
args = ["fuyu-plugin", "dev-mcp"]
cwd = "/Users/me/fuyu-water"
tool_timeout_sec = 120
```

同样的内容也可以放进插件文件夹的 `.codex/config.toml`（Codex 只读它信任的项目里的这个文件）。`tool_timeout_sec` 默认 60 秒，`reload` 最多等 20 秒、`shots` 一次截 8 张，留宽一点。

- 数据不在默认的 `~/.fuyu/plugins-v3/` 时，`args` 末尾加 `"--data-dir", "<文件夹>"`，或在 `env` 里设 `FUYU_PLUGINS_V3_DIR`，见[用单独一份数据开发](#用单独一份数据开发)。
- 不接 MCP 的 AI 直接跑表里右列的命令，内容一样；`reload` 加 `--json` 出 JSON。
- `fuyu-plugin mcp` 是另一个服务器：把浮屿自己的数据（待办、剪贴板、通知）经本机接口交给 AI，和写插件无关。

## 用单独一份数据开发

插件会读写待办、剪贴板这类浮屿自己的数据，或者要反复测「第一次打开」时，别拿平时用的那份数据试。浮屿的家目录可以用环境变量 `FUYU_HOME` 换成另一个文件夹（绝对路径），插件列表在它下面的 `plugins-v3/`，`dev` 用 `--data-dir` 指过去：

1. 退出平时开着的浮屿。浮屿同时只能开一个，再开一次只会把开着的那个调出来。
2. 用另一个家目录启动浮屿：

   ```powershell
   # Windows（PowerShell）
   $env:FUYU_HOME = "$HOME\fuyu-dev"
   & "$env:LOCALAPPDATA\Programs\Fuyu\fuyu.exe"
   ```

   ```bash
   # Mac
   FUYU_HOME="$HOME/fuyu-dev" /Applications/Fuyu.app/Contents/MacOS/fuyu
   ```

3. 在插件文件夹里：

   ```bash
   npm run dev -- --data-dir ~/fuyu-dev/plugins-v3            # Mac
   npm run dev -- --data-dir "$HOME\fuyu-dev\plugins-v3"     # Windows（PowerShell）
   ```

   `logs`、`data` 加同样的 `--data-dir`；或者在这个终端里设好环境变量 `FUYU_PLUGINS_V3_DIR`，几个命令都不用再写。

用完退出这个浮屿，照常打开就回到原来的数据。第一次用一个空文件夹时，浮屿按[家目录](../features/data-home.md)的规则准备它（可能从更早的旧数据目录复制一份过来），之后两边互不影响。用 `FUYU_HOME` 启动时，浮屿会自动暂停所有后台安装和更新 Agent 钩子的动作，不会改动 `~/.claude`、`~/.codex` 等本机全局的 Agent 钩子配置；不过这些全局配置文件在整台电脑上只有一份，如果在这份临时浮屿的「设置 → AI Agent」里手动点了安装、修复、重装或移除，就会把全局钩子改指到这个临时目录（或移除），平时调试插件时不要去点它们。分不开的：密钥（`secrets/v1`）和登录的账号存在系统凭据里，两边读到的是同一份；界面里存在 WebView 里的一些偏好也共用。Windows 上也可以用便携版（Release 里的 `Fuyu_<版本>_x64-portable.zip`），数据在解压出来的 `data\` 里，`--data-dir` 指向 `data\plugins-v3`。

## 调另一台电脑上的浮屿

代码在 Mac 上写，插件要在另一台电脑（比如 Windows）的浮屿里试时，`dev`、`logs`、`data` 都在浮屿那台电脑上跑：它们读写的是那台电脑的 `plugins.yml` 和开发日志。在那台电脑上拿到源码（`git pull`，或共享文件夹），经 SSH 登录过去跑，终端里照样出日志。

要打断点，登录时把调试口转发过来：

```bash
ssh -L 9229:127.0.0.1:9229 me@win-pc
# 登录后，在那台电脑的插件文件夹里
npx fuyu-plugin dev --inspect
```

`--inspect` 打开的调试口只绑那台电脑的 `127.0.0.1`，网络上的别的电脑连不上，不能直接拿 Chrome 连 `win-pc:9229`。`-L` 把本机的 9229 接到那台电脑的 9229：本机 Chrome 打开 `chrome://inspect`，「Remote Target」里出现那边的插件进程（没有就点「Configure…」加上 `localhost:9229`）。VS Code 用[打断点](#打断点)里的 `launch.json`，端口照样是 9229；断点打在调试器里看到的 `host.js` 上，不用本机有一样的文件。

- `--inspect` 在 SSH 里报找不到插件进程或没有权限时，在那台电脑桌面上的终端里跑 `npx fuyu-plugin dev --inspect`，SSH 只管转发。
- 本机的 9229 被占了，换一个本地端口：`-L 9230:127.0.0.1:9229`，`chrome://inspect` 里加 `localhost:9230`。
- Windows 要先装好 OpenSSH 服务器：设置 → 系统 → 可选功能 → 添加「OpenSSH 服务器」，再在「服务」里启动 `sshd`。
- SSH 断开转发就断，调试口还开着，重新连上就行；调试口开到浮屿退出为止。

## 常见问题

**改了代码浮屿里没变化。** 看 `dev` 的终端：有构建错误就先修；没有 `reload` 那一行，确认浮屿是新版本，`--data-dir` 指对了地方（`dev` 第一行会打出登记到的 `plugins.yml`）。

**状态一直是 `waiting for …`。** 插件在 `inject` 里要了某个服务，但没有插件提供它，或者提供它的插件被关掉、没启动。`npx fuyu-plugin diag` 或插件详情的「诊断」会写明是哪种、怎么修，见[插件为什么没启动](#插件为什么没启动)。

**`failed: … is experimental`。** 用了实验接口但没在 `fuyu.experimental` 里写。开发中的插件可以用实验接口，市场上的不行，见[清单和安装包](package.md)。

**插件被自动停用了。** 短时间内反复报错，浮屿会先把它停到下次启动，插件页里写着原因，报错在 `dev` 的终端里。修好后退出浮屿再打开。
