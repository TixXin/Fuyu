# 调试插件

插件出了问题，先看三样：浮屿有没有加载新代码、插件自己打了什么、哪里报错。宿主部分（`src/host.ts`）跑在浮屿的插件进程里，窗口部分（`src/island.tsx` 这类）跑在浮屿的窗口里，两边调试的办法不一样。

| 想做什么 | 用什么 |
|---|---|
| 改了代码马上在浮屿里生效 | `npm run dev`（`fuyu-plugin dev`），见[改了自动重新加载](#改了自动重新加载) |
| 看宿主部分和窗口部分的 `console.log`、报错、启动没启动 | `npm run dev` 的终端，或 `npx fuyu-plugin logs`，见[看日志](#看日志) |
| 不开终端，在浮屿里看日志、重新加载 | 设置 → 插件，开发中的插件那一行的「日志」「重新加载」，见[在设置里看](#在设置里看) |
| 在宿主代码里打断点 | `npx fuyu-plugin dev --inspect`，见[打断点](#打断点) |
| 调界面：看元素、样式、界面代码的控制台和网络 | `npx fuyu-plugin preview --watch --open`，用浏览器自带的开发者工具，见[调界面](#调界面) |
| 看插件存了什么数据、设置和密钥名字，清成刚装好的样子 | `npx fuyu-plugin data`、`npx fuyu-plugin data --reset`，见[看和重置插件的数据](#看和重置插件的数据) |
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

## 打断点

```bash
npx fuyu-plugin dev --inspect
```

它让正在运行的插件进程打开 Node 的调试口 `127.0.0.1:9229`，然后照常盯着源码。接着用下面任一种连上去：

- **Chrome 或 Edge**：地址栏打开 `chrome://inspect`（Edge 是 `edge://inspect`），「Remote Target」下面出现浮屿的插件进程，点 `inspect`。在 Sources 里按 Ctrl+P（Mac 上 ⌘P）搜 `host.js` 打开构建产物，点行号打断点。
- **VS Code**：命令面板里运行「Debug: Attach to Node Process」，或者在 `.vscode/launch.json` 里加：

  ```json
  {
    "type": "node",
    "request": "attach",
    "name": "浮屿插件进程",
    "port": 9229,
    "skipFiles": ["<node_internals>/**"]
  }
  ```

断点打在构建产物 `build/package/dist/host.js` 里：构建不压缩，变量名和代码结构跟源码一致，只是多个文件合成了一个。在控制台里能直接看变量、调函数。

注意：

- 调试口一直开到浮屿退出，而且整个插件进程（包括别的插件）都能被连上的调试器读写。调完退出浮屿再打开，调试口就关了。
- 9229 被别的程序占了时打不开，浮屿的日志里会写原因；先关掉占着它的程序。
- 每次重新加载，插件的代码换成新地址（`?fuyu-v=…`），之前打在旧文件里的断点要在新文件里再打一次。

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

## 常见问题

**改了代码浮屿里没变化。** 看 `dev` 的终端：有构建错误就先修；没有 `reload` 那一行，确认浮屿是新版本，`--data-dir` 指对了地方（`dev` 第一行会打出登记到的 `plugins.yml`）。

**状态一直是 `waiting for …`。** 插件在 `inject` 里要了某个服务，但没有插件提供它，或者提供它的插件被关掉了。插件页里那一行会写在等哪个插件。

**`failed: … is experimental`。** 用了实验接口但没在 `fuyu.experimental` 里写。开发中的插件可以用实验接口，市场上的不行，见[清单和安装包](package.md)。

**插件被自动停用了。** 短时间内反复报错，浮屿会先把它停到下次启动，插件页里写着原因，报错在 `dev` 的终端里。修好后退出浮屿再打开。
