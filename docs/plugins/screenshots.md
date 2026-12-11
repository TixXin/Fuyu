# 截图和封面

> `fuyu-plugin shots` 的约定和做法（E77.4，2026-11-19），以及官方插件的截图是怎么截的（E77.6）。命令的选项见[命令行](cli.md#shots)。同一份示例数据也喂给 [`fuyu-plugin preview`](cli.md#preview) 里能点的插件界面（E88.2，2026-12-03；设置分节、提醒和深浅、中英、宽窄矩阵是 E92.7，2026-12-04）。

市场卡片和详情页要截图，官方插件至少一张（见[官方插件标准](official-quality.md)）。截图是真界面：`shots` 把插件自己的岛上页面和收起条组件渲染出来截图，不画示意图。它不启动浮屿、不运行插件的宿主部分，所以页面要的数据由插件带的一份示例数据给。

## 怎么截

1. 用 esbuild 把插件的岛上入口（`fuyu.client.island` 对应的源码）、示例数据和一个小的装载页打成一个网页，样式照常带上。
2. 装载页给入口一个 `ctx`：`ctx.slots.add` 记下插件注册的项；`ctx.host.call` 和 `ctx.services.get(…)` 的方法用示例数据应答；`ctx.host.on` 和服务的 `on` 收示例数据里的事件；`ctx.locale` 给的是这张图的语言。
3. 把要截的那一项放进岛的外壳，用本机的 Chrome、Edge 或 Chromium 无界面打开，等界面不再变化后截图，2 倍像素。
4. 再用第一张图合成一张封面。

不依赖浮屿的源码，第三方插件装了 `fuyu-plugin` 就能用。要一个 Chromium 内核的浏览器；找不到时设环境变量 `CHROME_PATH`。

### 外壳是照着画的

组件、样式、文字是插件真的；外面那层岛是照浮屿的默认外观重画的，不是浮屿的代码：

| | 展开页（`island.page/v1`） | 收起条（`island.collapsed/v1`） |
|---|---|---|
| 尺寸 | 792 × 360，页面区域 752 × 274 | 高 38，宽度跟内容，左右各留 18 |
| 圆角 | 32 | 23.5 |
| 底色 | 深色 `#030303`，浅色 `#f2f2f5` | 同左 |
| 其他 | 页头只画这个插件自己的页面按钮（选中态） | 只放这个插件的这一项 |

主题变量（`--fuyu-plugin-*`）和岛上的取值一样，字体用系统界面字体。和真岛的差别：页头没有别的页面按钮和右侧的操作按钮；收起条没有岛自己的文字和别的插件项；岛的自定义外观（背景色、圆角、像素字体）都按默认值。要这些的截图仍然在真岛上截。

上架用的截图只支持岛上页面和收起条。岛上提醒（`island.alert/v1`、`island.notice/v1`）和设置分节（`settings.section/v1`）能在 `preview` 里看、用 `shots --matrix` 截下来自查（见下面「外观矩阵」），要放进清单的仍在真岛和设置窗口里截；插件独立窗口还都不支持。

## 外观矩阵

浮屿要求界面在深色和浅色、中文和英文、窄窗口下都不溢出、看得清。`preview` 和 `shots --matrix` 把这三组当成开关（照 Storybook 的工具栏开关和 Chromatic 的 modes）：

| 开关 | 取值 | 改的是什么 |
|---|---|---|
| 主题 | 深色、浅色 | 岛和设置窗口的主题变量（`--fuyu-plugin-*`）、`<html data-theme>` |
| 语言 | 中文、English | `navigator.language`、`<html lang>`、`ctx.locale.current` |
| 宽窄 | 宽、窄 | 展开页 792 或 480 宽（默认的面板宽度和外观里能调到的下限）；插件详情弹窗 720 或 532 宽（设置窗口默认大小和拉到最窄 580 时） |

- **`preview`**：页面上方三组按钮，切了整块重新加载：收起条、提醒（收起条上的那种和刘海两翼的那种）、通知横条、岛上页面，最后是设置窗口里插件详情「设置」标签里的设置分节。设置分节外面那层用的是浮屿自己的样式，不是照着画的。岛上入口和设置入口共用一份示例数据，在设置里点的按钮，示例数据推的事件岛上页面也收得到。
- **`shots --matrix`**：同一整块，按 8 种组合各截一张，时间冻在 `now`、动画关掉，写进 `build/shots-matrix/<主题>-<语言>-<宽窄>.png`。这些图只给自己看：不写 `screenshots/`、不合成封面，`build/` 在脚手架的 `.gitignore` 里，打包也不收。`--theme`、`--locale` 只截其中一种。

示例数据对两个入口都有效：设置分节里调的 `ctx.host.call` 也写在 `host.calls` 里。提醒和通知横条按正在显示画，不看 `active`；它们的组件拿到的 `props` 是空对象。

## 示例数据

放在插件文件夹的 `shots/sample.ts`（也认 `.tsx`、`.mts`、`.js`、`.jsx`、`.mjs`、`.json`，只能有一个），默认导出一个对象。它和岛上入口一起打包、在浏览器里运行，所以可以引用插件自己的类型，数据和协议对不上时 `tsc` 会报出来；也可以写函数，按参数算出应答。`shots/` 不进安装包。

```ts
import type { MonitorState } from "../src/protocol.ts";

const state: MonitorState = { /* … */ };

export default {
  now: "2026-11-19T10:24:00",
  host: {
    calls: {
      getState: state,
      watchPage: state,
      getHistory: () => ({ windowMs: 300_000, points: [] }),
    },
    events: [{ topic: "state", data: state }],
  },
  shots: [
    { slot: "island.page/v1", file: "page.png" },
    { slot: "island.collapsed/v1", file: "bar.png" },
  ],
};
```

| 字段 | 说明 |
|---|---|
| `now` | 可选。页面里的当前时间（`Date.now()` 和不带参数的 `new Date()`）：`shots` 固定在这一刻，带相对时间、倒计时、曲线的界面每次截出来都一样；`preview` 从这一刻开始往前走。写成 `Date` 能解析的字符串或毫秒数 |
| `host.calls` | 对 `ctx.host.call(方法, 参数)` 的应答，键是方法名。值是数据，或 `(参数, demo) => 数据`（可以返回 Promise）。没写的方法调用会失败：`shots` 在结束时列出这些方法名，`preview` 在页面上提示一句 |
| `host.events` | 可选。界面挂上之后依次发给 `ctx.host.on(topic, …)` 的事件，`{ topic, data }` |
| `services` | 可选。岛上代码自己用 `ctx.services.get(定义)` 调的服务，键是服务名（`"todos/v1"`），值是 `{ calls, events }`：`calls` 的写法同 `host.calls`，`events` 是 `{ event, data }` |
| `live` | 可选。`(demo) => void`，只在 `preview` 里、界面挂上之后调一次，让页面自己动起来（时钟、倒计时），`shots` 不调 |
| `shots` | 可选。要截哪几张，见下表。不写时：插件有岛上页面就截一张 `page.png`，有收起条就截一张 `bar.png` |

`shots` 的每一项：

| 字段 | 说明 |
|---|---|
| `slot` | `island.page/v1` 或 `island.collapsed/v1` |
| `file` | 文件名（`.png`），写进输出文件夹 |
| `id` | 可选。插件在这个插槽注册了不止一项时，按注册时的 `id` 选；不写取第一项 |
| `theme` | 可选。`dark`（默认）或 `light` |
| `locale` | 可选。`zh-CN`（默认）或 `en`，页面里的 `navigator.language` 和 `<html lang>` 跟着它 |
| `width`、`height` | 可选。展开页外壳的宽高，默认 792 × 360，用来截窄面板或更高的面板 |

没有 `shots/sample.*` 也能跑：`ctx.host.call` 全部失败，截出来的是插件的「读不到」状态。

### 让预览能点（`demo`）

`preview` 里的岛上页面是能点的，宿主部分却不运行，所以点了按钮之后发生什么由示例数据来演。应答函数的第二个参数、`live` 的参数都是 `demo`：

| 成员 | 作用 |
|---|---|
| `demo.publish(topic, data)` | 发给 `ctx.host.on(topic, …)`，就像宿主部分的 `ctx.clients.publish` |
| `demo.serviceEvent(服务名, 事件, data)` | 发给 `ctx.services.get(…).on(事件, …)` |
| `demo.every(毫秒, 函数)` | 每隔这么久调一次，返回停下的函数；`shots` 里什么也不做 |

脚手架生成的计时器示例就是这样写的：`start` 往示例数据的列表里加一个倒计时，再 `demo.publish` 新列表；`live` 每秒推一次，倒计时就走起来了。

```ts
import type { SampleDemo, ShotsSample } from "fuyu-plugin";

let cups = 3;

export default {
  now: "2026-12-03T15:20:00",
  host: {
    calls: {
      get: () => ({ cups }),
      add: (_params: unknown, demo: SampleDemo) => {
        cups += 1;
        demo.publish("state", { cups });
        return { cups };
      },
    },
  },
} satisfies ShotsSample;
```

类型 `ShotsSample`、`SampleDemo` 从 `fuyu-plugin` 导入（浮屿仓库里是 `@fuyu/plugin-cli`）。应答函数的参数要自己标类型。

### 宿主服务怎么模拟

多数插件不用模拟：岛上的界面代码通过 `ctx.host.call` / `ctx.host.on` 和自己的宿主部分说话，示例数据应答的就是这一层。岛上代码自己用 `ctx.services.get(…)` 调服务的（比如直接读待办），在 `services` 里按服务名写应答。`ctx.settings.open()`、`ctx.island.open()`、`ctx.island.collapse()` 在截图页里什么也不做，在 `preview` 里提示一句在浮屿里会怎样。

## 封面

`cover.png`，默认 1280 × 800：插件主色的浅底（深色图是主色 22% 叠在深底上，浅色图是 14% 叠在白底上，和市场卡片封面的底色一样）中间放第一张图（优先展开页），带一圈投影。主色取图标 `assets/icon.svg` 里第一个 `<rect>` 的 `fill`（`fuyu-plugin icon` 生成的图标就是主色），也可以用 `--color` 给。

市场卡片上的封面不用这张图：浮屿在卡片上用清单里第一张截图和图标的主色现场拼（`src/desktop/ui/windows/settings/PluginMarketCover.tsx`）。`cover.png` 是给 README、发布说明和分享用的，不必写进 `fuyu.screenshots`。

## 给官方插件加截图

官方插件的截图都是这样来的（E77.6，2026-11-19）。

### 有岛上页面或收起条的

1. 在插件文件夹里加 `shots/sample.ts`：照这个插件的 `protocol.ts` 写一份好看的状态，`host.calls` 里把岛上页面和收起条启动时调的方法都答上（跑一次 `shots`，没答的方法会列出来）。带时间的写 `now`。数据写得像一个真用户的一天，不用 foo、test 这类占位。
2. `fuyu-plugin shots <文件夹> --no-cover`，图写进 `screenshots/`。看一眼图，不对就改示例数据；再跑 `fuyu-plugin shots <文件夹> --matrix`，翻一遍 `build/shots-matrix/` 的 8 张，看浅色、英文、窄面板下有没有溢出和看不清的地方，这些图不留在仓库里。
3. 把 `screenshots/page.png`、`screenshots/bar.png` 写进 `fuyu.screenshots`，页面排第一，各配中英文 `caption`；`tsconfig.json` 的 `include` 加上 `shots`。
4. `fuyu-plugin check <文件夹> --official --strict --market` 和 `fuyu-plugin preview <文件夹>` 看卡片封面露出来的那一段。

做的时候碰到的几件事：

- **第一张图的上半截要说明用处**。市场卡片的封面只露出第一张图顶上一段（792 × 360 的岛上页面露出上面约 54%），再缩到四成左右，所以示例数据要让最要紧的数字、列表的前两三行落在上半截。
- **默认关着的收起条**：示例数据里把那个设置打开再截（闹钟的 `barMode: "always"`、倒数日的 `barStyle: "title"`）。
- **世界时钟要固定时区**：`now` 只固定时刻，各城市的时间还按本机时区算。它的示例数据按上海写，重截时加 `TZ=Asia/Shanghai`。
- **示例数据里的网址**：`check` 也扫 `shots/`，写了清单 `network` 之外的域名会被报出来。示例数据里的链接写成不带域名的路径。
- **清单里引用的旧图**：真岛上截的图（闹钟的 `ringing.png`、GitHub Issues 的 `settings.png`）可以留在后面当第二、第三张；不再引用的旧图从 `screenshots/` 删掉。

### 没有岛上页面的

`shots` 只会截岛上页面和收起条。离线词典、待办摘要、截图图床、换歌提示没有岛上页面，它们截的是起作用的地方：翻译窗口、插件详情里的设置、岛上弹出的卡片。做法是回归页那一套：写一个临时的页面，用浮屿自己的窗口组件渲染，数据来自插件自己的代码或一份示例，再用无界面浏览器按 2 倍像素截那个元素，四角透明。

| 插件 | 截的是什么 | 数据 | 怎么重截 |
|---|---|---|---|
| `ecdict` | 快捷翻译窗口（`TranslationWindow`）：查词、变形词还原、中文反查 | 执行插件 `src/host.ts` 的 `apply`，用它登记的引擎查真实词表 | `node docs/investigations/plugin-shots/harness/shoot.mjs ecdict` |
| `todo-digest` | 插件详情对话框的「设置」页（`PluginDetailModal` 加插件自己的设置组件）、写完后岛上的提示 | 执行插件的 `apply`，给它 7 条示例待办，调它登记的 `state` 和 `writeDigest` | `node docs/investigations/plugin-shots/harness/shoot.mjs todo-digest` |
| `image-host` | 插件详情对话框的「设置」页 | 执行插件的 `apply`，给它内存里的密钥服务、总是回 200 的 `ctx.http.fetch` 和示例的 R2 设置，用它登记的截图动作传一张图后调 `state` | `node docs/investigations/plugin-shots/harness/shoot.mjs image-host` |
| `now-playing` | 换歌卡片（`IslandShell` 加 `MessageArrivalsPanel`） | 示例曲目，封面和播放器图标是生成的，不用真实专辑封面和平台图标 | 脚本没进仓库，做法见下 |

`shoot.mjs` 把同目录的页面临时放进 `tests/regression/`、起 vite、截图、删干净，约半分钟；每张图的界面、数据来源和它跟真机的差别写在[那个目录的 README](../investigations/plugin-shots/harness/README.md)。换歌卡片是同样的做法：临时回归页里放真的岛外壳和消息面板，给一条带媒体控制的示例消息，页面渲染完在 `body` 上标 `data-shot-ready`，脚本用 `scripts/regression/run-regression.mjs` 导出的 `withRegressionBrowser` 起浏览器，设 2 倍像素和透明底，取 `.island` 的位置四周留 12 像素截下来。

这样截的图和 `shots` 的一样，是照默认外观渲染的组件，不是真机截图：没有桌面背景和系统阴影，快捷键按截图那台机器的写法显示。发版前在真岛上对一眼。
