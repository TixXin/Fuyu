# 命令行

> 命令行是 npm 上的 `fuyu-plugin`（2.0 起，[#483](https://github.com/TixXin/fuyu/issues/483)）。2026-11 下线的旧版插件用的是 1.x，已停止更新。早期设计稿见 [v3-cli.md](../architecture/history/v3-cli.md)。

## 怎么运行

要 Node 22.15 或更新。脚手架 `npm create fuyu-plugin@latest` 生成的项目已经把 `fuyu-plugin` 装成开发依赖，在项目里用 `npx fuyu-plugin` 运行；也可以全局装：

```bash
npm install -g fuyu-plugin
fuyu-plugin <命令> [插件文件夹] [选项]
```

插件文件夹不写就是当前文件夹。

新项目用脚手架建：`npm create fuyu-plugin@latest <文件夹>`，交互里选模板（`island`、`command`、`search-source`、`clipboard-action`、`desktop-widget`），或者用 `-- --template <名字>` 直接指定；各模板生成什么见[从零做一个插件](first-plugin.md#建项目)，全部选项看 `npm create fuyu-plugin@latest -- --help`。

| 命令 | 作用 |
|---|---|
| [`build [文件夹]`](#build) | 构建到 `build/package/`：带 `nodeApis`、`builtWith` 的 `package.json`，`dist/`，图标、README 等 |
| [`pack [文件夹]`](#pack) | 先构建，再打成 `build/<作用域>-<名字>-<版本>.fuyu` |
| [`check [文件夹]`](#check) | 不运行插件的静态检查：清单、试构建、审核分析器的扫描 |
| [`icon [文件夹]`](#icon) | 按官方插件的样式写出图标 `assets/icon.svg`：主色浅底的圆角方块加同色线条图标 |
| [`shots [文件夹]`](#shots) | 用示例数据把岛上页面和收起条渲染出来截图，并合成封面；`--matrix` 把深浅、中英、宽窄 8 种组合各截一张 |
| [`preview [文件夹]`](#preview) | 不装浮屿就能点开插件的岛上页面、收起条、提醒和设置分节（用示例数据，2.2.0 起），能切深浅、中英、宽窄，再画出市场卡片和详情页 |
| [`review <旧> <新>`](#review) | 和市场一样比较两个版本，给出绿 / 黄 / 红三档 |
| [`keygen`](#keygen) | 生成作者签名密钥（只做一次），打印要登记给市场的公钥 |
| [`sign [文件夹]`](#sign) | 给提交号签名，输出市场提交要的内容 |
| [`sign <文件.fuyu>`](#sign) | 给包加作者签名 |
| [`publish [文件夹]`](#publish) | 检查、给推上去的提交签名，在市场开 PR，一条命令上架（2.2.0 起） |
| [`dev [文件夹]`](#dev) | 构建并登记进浮屿的开发模式，改了自动重新构建、浮屿自动重新加载，终端里实时出插件的日志和状态 |
| [`logs [文件夹]`](#logs) | 看浮屿给开发中的插件写的日志 |
| [`diag [文件夹或插件]`](#diag) | 插件为什么没启动：状态、每条原因和修法、它依赖谁、谁依赖它 |
| [`stats [文件夹或插件]`](#stats) | 上架后的反馈：市场里的安装量、每个版本的下载量和占比；拿到用户发来的错误记录时再统计错误数 |
| [`data [文件夹]`](#data) | 看浮屿给这个插件存的数据、设置和密钥名字；`--reset` 清成刚装好的样子 |
| [`call <服务.方法>`](#call) | 以开发中的插件的身份调服务，打出返回值或错误 |
| [`emit <服务.事件>`](#emit) | 把服务事件只发给开发中的插件 |
| [`trigger <场景>`](#trigger) | 发浮屿真会发的事件（Agent 会话变化、锁屏、计时到点、通知按钮……），带示例数据，`--set` 改字段 |
| [`reload [文件夹]`](#reload) | 构建，让正开着的浮屿加载新构建（没登记就先登记），等到插件运行或失败，打出状态、原因和这期间的日志 |
| [`dev-mcp [文件夹]`](#dev-mcp) | 把调试命令做成 MCP 服务器交给 AI：重新加载、日志、诊断、截图、调服务、发事件、看数据 |
| [`test [文件夹] [文件…]`](#test) | 构建插件，编译 `tests/` 下的测试（TypeScript 也行），在内存里的测试宿主上跑 |
| [`upgrade [文件夹]`](#upgrade) | 把老项目跟上这个 SDK：升依赖、刷新 `AGENTS.md` 区块、跑迁移（2.3.0 起） |
| `mcp [--config <文件>]` | 把浮屿的本机接口做成 MCP 服务器给 AI 用，和写插件无关 |
| `version`、`help` | 版本号、帮助；每个命令都能加 `-h` |

**退出码**：0 完成；1 有错误（`review` 是红档时也是 1）；2 参数不对（不认识的选项、`--theme`、`--scale`、`--timeout`、`--config` 这类写错了值）。错误和告警写到标准错误，结果写到标准输出。

还没有的：换密钥。

## 源码怎么放

清单（`package.json`）里写的是**构建产物**的路径，源码的位置按约定从产物路径推出来，不另写构建配置。市场构建时也不读作者仓库里的构建配置。

| 清单里写 | 源码放在 |
|---|---|
| `fuyu.host: "dist/host.js"` | `src/host.ts`（或 `.tsx`、`.mts`、`.js`、`.jsx`、`.mjs`，只能有一个） |
| `fuyu.client.island: "dist/island.js"` | `src/island.tsx` 等 |
| `fuyu.client.settings: "dist/pages/settings.js"` | `src/pages/settings.tsx` 等 |
| `fuyu.config: "dist/config.schema.json"` | `src/config.schema.json`，原样复制 |

- `host` 和 `client` 的入口必须在 `dist/` 下；`config` 不在 `dist/` 下时当作普通文件，从源码里直接带上。
- 源码里的 `dist/` 一律不进包，进包的 `dist/` 都是这次构建出来的。
- 宿主部分默认导出插件，界面部分默认导出 `apply(ctx)`。宿主部分登记界面文件时写 `new URL("./island.js", import.meta.url)`，按产物的位置算。
- 一个完整的小例子在浮屿仓库的 `packages/plugin-cli/test/fixtures/hello/`（TypeScript、JSX、样式文件各有一处）。

### 哪些文件进包

1. 构建产物：`package.json` 和 `dist/` 下的入口。
2. 顶层的 README、CHANGELOG、LICENSE（或 LICENCE）、NOTICE，包括 `README.zh-CN.md` 这类按语言分的。
3. `files` 里列的文件和文件夹；没写 `files` 时默认带 `assets/`（没有就跳过）。只认路径，不认 `*` 这类通配符；`dist`、`package.json` 写了也跳过，它们由构建生成。
4. 清单引用的图标、截图和不在 `dist/` 下的 `config`，没列在 `files` 里也会带上；文件不存在就报错。

`.DS_Store`、`Thumbs.db`、`desktop.ini` 跳过；`node_modules`、`.git` 跳过并给告警；符号链接和特殊文件报错。包里不能有的东西见[清单和安装包](package.md#包里不能有的)。

## build

```bash
fuyu-plugin build [文件夹] [--out <文件夹>] [--config <文件>] [--official]
```

| 选项 | 作用 |
|---|---|
| `--out <文件夹>` | 输出到别处，默认 `build/package/` |
| `--config <文件>` | 构建设置（JSON），见下文。市场构建时用市场自己的 |
| `--official` | 允许 `@fuyu/*` 作用域，只给官方插件用 |

用 esbuild 构建，宿主部分和界面部分分开打包：

- **宿主部分**：按 Node、ES 模块、目标 `node22` 打包，npm 依赖全部打进这一个文件。`@fuyu/plugin-base`、`fuyu-plugin` 留在外面，由浮屿提供，保证全进程只有一份内核。只有这两个名字本身留在外面：浮屿不提供它们的子路径，`@fuyu/plugin-base/protocol` 这类子路径会打进包里。宿主代码用到的 Node 内置模块被扫出来写进 `fuyu.nodeApis`（`fs/promises` 记成 `fs`，和审核分析器一样）。打进去的 CommonJS 依赖里有 `require()` 时，产物开头会用 `node:module` 造一个 `require`，`nodeApis` 里也就多一个 `module`。
- **界面部分**：按浏览器、ES 模块、目标 `es2022` 打包，`process.env.NODE_ENV` 是 `"production"`，JSX 用自动运行时。
  - **共享模块**：`react`、`react/jsx-runtime` 和 `fuyu-plugin/ui` 不打进去，所有插件共用浮屿提供的一份。构建时把对它们的引用（包括依赖里的引用）改写成浮屿的转接模块，默认写根路径 `/__shared/react.js`、`/__shared/react-jsx-runtime.js`、`/__shared/ui.js`。根路径在 Mac 和 Windows 上都落到插件协议的根，和插件装在哪一层无关。
  - 浮屿提供、但还没有转接模块的包（`react-dom`、`fuyu-plugin` 的其他入口、`@fuyu/plugin-base`，以及名单外的 `react/*`）用到就报错，不让插件自己打一份进去。它们有了转接模块后会进名单，到时不用改插件。
  - **样式**：`import "./x.css"` 的样式合并后打进 JS。插件启用时插一个 `<style data-fuyu-plugin="<插件名>">`，停用时撤掉。
  - 图片、字体、音频按 `data:` 地址打进去。
- **产物的 `package.json`**：源码清单加上 `fuyu.nodeApis` 和 `fuyu.builtWith`（这个命令行的版本），去掉只在构建时有用的字段（`scripts`、各种 `dependencies`、`overrides`、`workspaces`、`packageManager` 等，依赖已经打进 `dist/`）。构建前按源码清单、构建后按产物清单各校验一次，规则见[清单和安装包](package.md)。
- **同样的输入，同样的输出**：同一份源码、同一版命令行，放在哪个文件夹里构建都得到逐字节相同的产物。为此不出 source map、不压缩、不读你的 `tsconfig.json`。只有 `dev`、`reload` 的构建在宿主部分末尾内嵌 source map，好让浮屿和调试器把位置映回源码；`pack` 总是重新构建，包里不带。不同系统之间不保证相同，所以市场只认自己构建的包。

**声明和代码对照**：下面这些只给告警，不让构建失败，但市场审核时会看（见[审核看什么](review.md)）：

| 告警 | 什么时候 |
|---|---|
| `undeclared-domain` | 产物里出现了 `fuyu.network` 没有的域名，打进去的依赖也算 |
| `undeclared-slot` | 界面代码里 `slots.add("<名字>"` 的名字不在 `fuyu.slots` 里 |
| `undeclared-window` | 宿主代码里 `clients.add("<窗口>"` 的窗口不在 `fuyu.client` 里 |
| `node-apis` | 源码清单自己写了 `nodeApis`，和扫描结果不同（构建会覆盖它） |
| `esbuild` | esbuild 自己的告警 |

**输出文件夹**：只会清空空文件夹或以前构建出来的文件夹（里面的 `package.json` 带 `builtWith`），也不能是插件文件夹本身或它的上级。在 `.gitignore` 里加一行 `build/`。

### 构建设置（`--config`）

一个 JSON 对象，只认下面这些键，写了别的报错。平时不用写；市场构建时由市场给一份自己的（例如 `market.json`），不用作者仓库里的。

| 键 | 默认 | 说明 |
|---|---|---|
| `shared` | `react`、`react/jsx-runtime`、`fuyu-plugin/ui` 三项 | 共享模块名单：模块名对应插件协议根下的路径 |
| `packageDepth` | 不写 | 不写或 `false`：共享模块写根路径 `/__shared/…`。`true`：按已安装包的 3 层（`packages/@作用域/名字/`）写相对路径。非负整数：按给的层数写相对路径 |
| `hostExternal` | `["@fuyu/plugin-base", "fuyu-plugin", "@fuyu/plugin-base/services"]`（与 `HOST_SHARED_MODULES` 一致） | 宿主部分留在外面的模块，按名字精确匹配，子路径不算 |
| `appModules` | `["react", "react-dom", "fuyu-plugin", "@fuyu/plugin-base"]` | 界面部分不许自己打进去的包 |
| `nodeTarget`、`browserTarget` | `node22`、`es2022` | esbuild 的目标 |

相对路径是「产物在包里的深度 + 层数」个 `../`：`packageDepth: true` 时 `dist/island.js` 里写成 `../../../../__shared/react.js`。层数写多了没关系，多出来的 `..` 会停在协议根上；写少了才会指错地方。根路径在两个系统的真岛上能不能加载还要实测，不行的话默认值会改回相对路径。

## pack

```bash
fuyu-plugin pack [文件夹] [--out <文件>] [--sign] [--key <文件>] [--config <文件>] [--official]
```

先 `build`，再打成 `build/<作用域>-<名字>-<版本>.fuyu`，读回来再校验一次。打印包的摘要（签名签的就是它）和整个文件的 SHA-256。同样的文件永远打出逐字节相同的包。

| 选项 | 作用 |
|---|---|
| `--out <文件>` | 包写到别处 |
| `--sign` | 同时加一条作者签名，手动安装时显示是谁签的。不改变包的摘要 |
| `--key <文件>` | 签名用的密钥，见[密钥](#密钥) |
| `--config`、`--official` | 同 `build` |

上架市场不用自己打包：市场从你交的提交号构建。`pack` 是给手动分发和自己试装用的。

## check

```bash
fuyu-plugin check [文件夹] [--market] [--strict] [--json] [--config <文件>] [--official]
```

不运行插件，把市场会拦的东西提前报出来：

1. 在临时文件夹里试构建一次：清单校验、入口、挑文件、esbuild、声明对照，再试装一次安装包（装不进时报 `package`），失败的都算错误。`engines.fuyu` 连这个 `fuyu-plugin` 知道的最新浮屿（打包 SDK 时浮屿的版本号）都不包括时报 `engines`：这样的版本上架后用最新浮屿的人装不上，改成脚手架写的 `>=0.3.11` 或用到的接口最早出现的那一版，见 [package.json 清单](package.md)。反过来，必需注入的服务和 `ctx` 成员、`fuyu.slots` 里的插槽、窗口代码导入的 `fuyu-plugin/ui`，有一项比 `engines.fuyu` 的下限新时报 `engines-too-low`，报错里写好该改成的范围（每个接口从哪版起有，见[服务、接缝与插槽](services-and-slots.md#各接口从哪版浮屿开始有)；`fuyu.inject.optional` 里的不算）；用了弃用的接口给告警 `deprecated`，写着换成什么。
2. 对源码和产物跑审核分析器的单版本扫描。红档的（混淆、可执行程序、原生扩展）算错误；实验接口（`fuyu.experimental` 不为空）只在加 `--market` 时算错误，开发时可以用；黄档里对作者有用的（敏感调用、没声明的域名、有依赖却没有锁文件、依赖的安装脚本、新的脚本和二进制文件）算告警。只对首次上架有意义的项不报。

3. 上架信息的检查（代码以 `listing:` 开头），是用户在市场卡片和插件页上会看到的问题。只给告警，市场不会因此拒收；加 `--strict` 当错误。

| 告警 | 什么时候 |
|---|---|
| `listing:screenshots` | `fuyu.screenshots` 一张都没有。至少放一张；没有自己界面的插件截它起作用的地方 |
| `listing:description-length` | `fuyu.description` 的某个语言在市场卡片上两行放不下（卡片最多显示两行，后面的被截掉）。按宽度估：一个汉字算 1，一个拉丁字母、数字或空格算 0.46，超过 58 告警。这是照默认大小的设置窗口量的，窗口拉宽能多放几个字 |
| `listing:description-how` | 说明里写了怎么做的或怎么配置：「基于…」「API Key」「免注册」「在设置中配置…」「owner/repo」「原生接口」，英文的 based on、powered by、built with、configure … in settings。说明只说对用户有什么用，其余写进 README |
| `listing:description-mismatch` | `package.json` 顶层的 `description` 和 `fuyu.description.en` 不一样，npm 和市场上会是两种说法 |
| `listing:readme` | 没有 `README.md`，市场详情页的「说明」页签是空的 |
| `listing:name-readme` | README 的第一个一级标题里没有插件的名字（`fuyu.displayName` 的中文或英文有一个就行；`README.zh-CN.md` 这类带语言的要有那个语言的名字） |
| `listing:name-page` | 岛上页面（`island.page/v1`）的 `title` 和 `fuyu.displayName` 不一样 |

名字的检查只读源码、不运行插件：岛上页面的 `title` 写成字面量、`{ "zh-CN": …, en: … }`，或指向同一个插件里的常量和它的属性（`PAGE_TITLE`、`zhCN.title`）时读得出来；运行时算出来的标题读不出，这一条就不检查。设置分节的标题画在插件自己的组件里，读不出来，不检查，照[官方插件标准](official-quality.md)自己对一遍。

| 选项 | 作用 |
|---|---|
| `--market` | 按市场的规则查：`fuyu.experimental` 不为空就报错（清单校验和审核分析器各报一条） |
| `--strict` | 上架信息的告警当错误。官方插件按这个标准，见[官方插件标准](official-quality.md) |
| `--json` | 输出 `{ ok, errors, warnings }`；每条有 `code`，编号登记过的还有 `fix`（英文修法）和 `docs`（[报错编号](errors.md)里那一节的网址） |
| `--config`、`--official` | 同 `build` |

有错误时退出码是 1。提交市场前建议跑 `check --market`。

每条错误和告警末尾方括号里是编号，例如 `[engines]`；同一编号第一次出现时，下面跟一行 `fix:`（英文修法）和一行 `docs:`（文档网址）。每个编号的意思和改法见[报错编号](errors.md)，别的命令报的编号也在那一页。`check` 跑完还会按需更新 `AGENTS.md` 的受管区块，见下面的 [AGENTS.md 里的受管区块](#agentsmd-里的受管区块)。

## icon

```bash
fuyu-plugin icon [文件夹] --glyph <lucide 名 | 文件.svg> --color <#rrggbb> [--out <文件>]
fuyu-plugin icon --search <词>
```

写出和官方插件同一个样式的图标：铺满的圆角方块填主色的 16%，上面一个同色的线条图标，缩到 56% 居中（规则见[官方插件标准](official-quality.md#5-图标)）。脚手架生成的项目自带一个这样的图标，换图形和颜色用这条命令。

| 选项 | 作用 |
|---|---|
| `--glyph <名字>` | [lucide](https://lucide.dev/icons) 的图标名，例如 `alarm-clock`；lucide 改过名的旧名字也认 |
| `--glyph <文件.svg>` | 自己画的图形：一个 24 格的 SVG，只用 `path`、`circle`、`rect`、`line`、`polyline`、`polygon`、`ellipse`，不写 `fill`、`stroke`、`style`（颜色由图标给）。lucide 里没有合适的图形时用 |
| `--color <#rrggbb>` | 插件的主色，`#rgb` 也认。要加引号（`--color "#e0a020"`）：不加的话 `#` 在多数 shell 里是注释的开头 |
| `--out <文件>` | 写到别处。默认写清单的 `fuyu.icon`（要是 `.svg`），清单没写就是 `assets/icon.svg`；已有的文件会被换掉 |
| `--search <词>` | 列出名字里带这个词的 lucide 图标，不写文件 |

主色有这几种情况时给告警，文件照写：和某个官方插件的主色相同（`icon:same-colour`）或太近（`icon:close-colour`，OKLab 距离小于 0.05）；太浅（`icon:light`）、太深（`icon:dark`）、接近灰色（`icon:grey`），这三种在深色或浅色底上看不清。

lucide 的图形数据随命令行一起带（`packages/plugin-cli/src/icon/lucide.json`，1.23.0 版，ISC 许可证见同目录的 `LUCIDE-LICENSE`），不用另装 lucide。要更新到新版 lucide，在浮屿仓库里跑 `node packages/plugin-cli/scripts/gen-lucide.mjs`。

## shots

```bash
fuyu-plugin shots [文件夹] [--out <文件夹>] [--sample <文件>] [--theme dark|light] [--locale zh-CN|en] [--color <#rrggbb>] [--no-cover] [--scale 1|2|3]
fuyu-plugin shots [文件夹] --matrix [--out <文件夹>] [--sample <文件>] [--theme dark|light] [--locale zh-CN|en] [--scale 1|2|3]
```

把插件自己的岛上页面（`island.page/v1`）和收起条（`island.collapsed/v1`）组件渲染进岛的外壳，用本机的 Chrome、Edge 或 Chromium 无界面截图，写进 `screenshots/`，再合成一张 `cover.png`。页面要的数据来自插件带的示例数据 `shots/sample.ts`，不启动浮屿、不运行宿主部分。示例数据的写法、外壳和真岛的差别、封面怎么用见[截图和封面](screenshots.md)。

| 选项 | 作用 |
|---|---|
| `--out <文件夹>` | 图写到别处，默认插件文件夹里的 `screenshots/` |
| `--sample <文件>` | 用这个示例数据文件，不用 `shots/sample.*` |
| `--theme`、`--locale` | 示例数据里没写主题、语言的图用这个，默认 `dark`、`zh-CN` |
| `--color <#rrggbb>` | 封面的主色，默认取图标里圆角方块的颜色 |
| `--no-cover` | 不合成封面 |
| `--scale <1\|2\|3>` | 每个点几个像素，默认 2（展开页是 1584 × 720） |
| `--matrix` | 不截上架用的图，改截 [`preview`](#preview) 里那整块（收起条、提醒、通知横条、岛上页面、设置分节）：深色 / 浅色 × 中文 / 英文 × 宽 / 窄，8 张，文件名是 `<主题>-<语言>-<宽窄>.png`（如 `dark-zh-CN-wide.png`），默认写进 `build/shots-matrix/`。用来查窄窗口、英文、浅色下有没有溢出和看不清的字；不写 `screenshots/`、不合成封面，`--color`、`--no-cover` 不能和它一起用；`--theme`、`--locale` 只截这一种。插件有岛上部分、设置部分或独立窗口部分都能截 |

- 找浏览器：环境变量 `CHROME_PATH`，否则常见的安装位置。找不到就报错。
- 渲染组件要 `react` 和 `react-dom`：先在插件项目里找，没有就用命令行自己带的；两处都没有时报错，提示在项目里装。
- 告警：示例数据没应答的宿主调用（`shots:unanswered`，逐个列出方法名）；8 秒后界面还在变（`shots:unsettled`）；图标里取不到主色（`shots:cover-colour`）。
- 报错并退出 1：组件渲染失败；收起条在这份示例数据下什么也没显示；插件没有岛上部分（`--matrix` 是岛上部分、设置部分和独立窗口部分都没有）。
- 截好的图要自己写进清单的 `fuyu.screenshots`。`--matrix` 的图只给自己看，`build/` 在脚手架的 `.gitignore` 里，打包也不收（包里只有 `files` 和清单引用的图）。

## preview

```bash
fuyu-plugin preview [文件夹] [--out <文件>] [--theme dark|light] [--locale zh-CN|en] [--surface <表面>] [--png] [--open] [--watch] [--host] [--port <端口>]
```

不装浮屿，在浏览器里看这个插件：上面是插件自己的岛上界面和设置分节，能点；下面是市场卡片和详情页，深色、浅色、中文、英文各一份。都画在一个网页里（默认 `build/preview.html`，图标、截图和插件界面都嵌在文件里，可以直接发给别人）。

**插件界面**（2.2.0 起，设置分节、提醒和宽窄开关是 2.3.0 起）：把插件的岛上入口、设置入口（`fuyu.client.settings`）和示例数据 `shots/sample.ts` 打成一个自带一切的小网页，放进 `sandbox="allow-scripts"` 的框里运行。框里从上到下是收起条（`island.collapsed/v1`）、提醒（`island.alert/v1`，收起条上的那种和刘海两翼的那种各画一条）、通知横条（`island.notice/v1`，内容加按钮）、岛上页面（`island.page/v1`）、设置窗口里插件详情「设置」标签里的设置分节（`settings.section/v1`），最后是独立窗口（`plugin-window.view/v1`，SDK 下一版起，入口是 `fuyu.client["plugin-window"]`，每个注册的视图画一个带标题条的小窗口：宽 480 × 320，窄 320 × 240）；插件没注册的就不画。页面上方三组开关同时作用于整块：深色 / 浅色、中文 / English、宽 / 窄，另有「重新开始」。

- 宽是默认的展开页（792px）和插件详情弹窗（720px）；窄是最窄的展开页（480px，外观里能调到的下限）和设置窗口拉到最窄（580px）时的弹窗（532px）。
- 组件、样式、文字是插件真的。外面那层岛是照默认外观重画的，和 [`shots`](#shots) 截图用的是同一套外壳和装载代码；设置分节外面那层用的是浮屿自己的样式（设置窗口的底、插件详情弹窗、`.plugin-slot` 和主题变量，见下面「和真的市场差在哪」），和真的设置窗口一样。
- 岛上入口和设置入口共用一份示例数据和事件：在设置分节里点按钮（脚手架的「清掉已到点的」），示例数据推的事件也会到岛上页面。两个入口各拿自己窗口的 `ctx`，在岛上入口注册的设置分节不画（浮屿里也不会出现）。
- 提醒和通知横条按「正在显示」画：浮屿里只有轮到它时才出现，这里不看 `active`。
- 不运行宿主部分。`ctx.host.call` 和窗口里 `ctx.services.get(…)` 的调用都由示例数据应答；示例数据里的函数能在应答之后推事件（点了「开始」，倒计时才会走），写法见[截图和封面](screenshots.md#示例数据)。示例数据没接住的调用，页面底下提示一句「示例数据里没有接这个操作」。
- 时间从示例数据的 `now` 开始往前走（`shots` 是冻住的），动画照常播放。`ctx.settings.open()`、`ctx.island.open()` 这类只提示一句在浮屿里会怎样。
- 别的插槽（`desktop.widget/v1`、`island.widget/v1` 等）还不画。插件岛上部分、设置部分、独立窗口部分都没有时这一块不出现；构建失败时给告警 `preview:island`，市场部分照画。没有示例数据时给告警 `preview:sample`。
- 要把 8 种组合一次存成图，用 `fuyu-plugin shots --matrix`。
- 市场详情页里「先试再装」用的是同一份装载代码，但只有岛上页面和收起条：`tryPackage(文件夹)` 把它拆成 `index.html`、`try.js`、`try.css` 三个文件，网页里不内联任何脚本和样式，按 `TRY_PACKAGE_CSP`（不联网，只认自己的文件和 `data:` 资源）跑在沙箱框架里；主题、语言写在地址的 `#theme=light&locale=en` 里。它拿不到浮屿的任何数据和接口，只有示例数据。浮屿里怎么打开它见 E77.8.3 的真机结论（[调研](../research/plugin/plugin-bundles-and-try-before-install.md)）。

**市场部分**：只读清单、图标、`fuyu.screenshots` 列的图和 README。

| 选项 | 作用 |
|---|---|
| `--out <文件>` | 网页写到别处 |
| `--theme`、`--locale` | 市场部分只画这一种主题或语言，默认都画；插件界面从这一种开始 |
| `--surface <表面>` | 声明式跨端表面（`fuyu-view/v1`）初始预览表面，可选 `command-palette`、`tray`、`mobile`、`island-gpui`、`desktop-card`、`macos-widget`（见[声明式跨端表面协议](view-protocol.md)） |
| `--png` | 再把市场部分的每一份存成 `preview-<主题>-<语言>.png`（和网页放一起），要本机有 Chrome、Edge 或 Chromium |
| `--open` | 写完用默认浏览器打开 |
| `--watch` | 不写文件，在 `127.0.0.1` 上开一个只给本机看的网址；`src/`、`shots/`、`assets/`、`screenshots/`、清单或 README 改了就重新打包，浏览器里的页面自己刷新。按 Ctrl+C 停 |
| `--host` | 在 `--watch` 之上再跑宿主部分（SDK 下一版起），见下面「跑宿主部分」 |
| `--port <端口>` | `--watch`、`--host` 用的端口，默认随便挑一个空的 |

**跑宿主部分**（`--host`，SDK 下一版起）：像 `--watch` 一样开本机网址，另外把插件构建到 `build/preview-host/`，在本机起一个和 [`createTestHost()`](testing.md) 同一份代码的插件宿主跑宿主部分。

- 插件界面里的 `ctx.host.call` 由宿主代码的 `ctx.clients.handle` 回答，宿主 `ctx.clients.publish` 的消息推到界面的 `ctx.host.on`；示例数据里的 `host.calls`、`host.events` 这时不用。
- 宿主要的服务（`inject` 里的 `timers/v1`、别的插件的服务）都是假的，由示例数据的 `services` 回答：`calls` 里的值或函数照答，`events` 在宿主起来后发一次。示例数据里没有的服务，插件会一直等，终端里的宿主状态会写它在等什么。界面里 `ctx.services.get(…)` 的调用照旧由示例数据回答。
- `ctx.http.fetch` 连真网络（照样只放行 `fuyu.network` 里写的主机）；`ctx` 的计时器按真实时间走，从示例数据的 `now` 开始。密钥、独立窗口、快捷键、活动存在内存里，和测试宿主一样。
- 宿主的日志（`console.*`、状态变化、报错）打在终端里，每行以 `host` 开头。改了代码，宿主和页面一起重启。
- 页面上方那一块的标题变成「In Fuyu, with the host code running」。这个网址只在 `127.0.0.1` 上听；框里的页面经它的 `/host/call`、`/host/events` 和宿主说话。

命令顺带跑一遍 `check` 的上架信息检查（`listing:`），告警打在终端里，也列在网页顶上。清单里写了但找不到的图标、截图给告警 `preview:icon`、`preview:screenshot`。

### 和真的市场差在哪

样式是浮屿自己的：市场卡片、详情页、按钮、Markdown，以及设置分节外面的设置窗口底、插件详情弹窗、`.plugin-slot` 用到的 CSS 规则和主题变量由 `packages/plugin-cli/scripts/gen-preview-styles.mjs` 从 `src/` 抽成 `packages/plugin-cli/src/preview/app-styles.json`，随命令行一起带。README 的渲染规则也和详情页一样：标题从三级开始；表格能渲染（表头一行、`|---|` 分隔行、数据行，支持 `:---:` 对齐）；图片和 HTML 不渲染，图片只留说明文字；只有 `http(s)` 链接能点。

照着画的是结构（HTML），和真的有这些差别：

- 卡片按默认大小的设置窗口里的宽度画（403px，两列中的一列）；窗口拉宽、拉窄时真卡片跟着变。
- 详情页真的最高 760px、里面滚动，这里整页展开。
- 只有市场才知道的不显示：包的大小、更新日期、点赞数、「会做什么」的权限清单、命令列表、更新日志和版本两个页签。
- 按钮是「安装」这一种状态，点了没反应；截图不能点开放大。
- 发布者：`@fuyu/` 下的包显示官方标记和「浮屿团队」，别的显示 `package.json` 的 `author`，没有就用仓库地址或包名里的账号名；真市场上是提交插件的 GitHub 账号。
- 字体用浏览器里的系统界面字体，Windows 上和设置窗口一致，Mac 上略有出入。

浮屿改了市场的样式后，`tests/unit/plugin/plugin-cli-preview.test.mjs` 会失败，照提示跑 `node packages/plugin-cli/scripts/gen-preview-styles.mjs` 并提交生成的文件。

## review

```bash
fuyu-plugin review <旧> <新> [--repo <文件夹>] [--path <文件夹>] [--old-built <文件夹>] [--new-built <文件夹>] [--format markdown|json] [--json <文件>] [--markdown <文件>]
```

调用市场用的同一个审核分析器，报告和市场贴进 PR 的一样，分档条件见[审核看什么](review.md)。两边各是：

- **文件夹**：先复制一份再比较，跳过 `node_modules`、`.git` 和以前构建出来的 `build/`。
- **git 提交**（提交号、标签、`HEAD~1` 这类）：从仓库里取这个提交下插件文件夹的全部文件，不切分支、不动工作区。
- **`-`**：没有旧版本（首次上架），至少黄档。

| 选项 | 作用 |
|---|---|
| `--repo <文件夹>` | 取提交的 git 仓库，默认当前文件夹 |
| `--path <文件夹>` | 插件在仓库里的位置，默认是当前文件夹在仓库里的位置 |
| `--old-built`、`--new-built` | 两个版本的构建产物，一起扫 |
| `--format markdown\|json` | 标准输出的格式，默认 Markdown |
| `--json <文件>`、`--markdown <文件>` | 另外把报告写到文件 |

例如和上一个上架的版本比：`fuyu-plugin review v1.2.0 HEAD`。红档时退出码是 1，绿档和黄档是 0。

## dev

```bash
fuyu-plugin dev [文件夹] [--data-dir <文件夹>] [--out <文件夹>] [--once] [--clean] [--inspect] [--slow-ms <毫秒>]
```

开发时用：先构建（允许实验接口），再把构建产物登记进浮屿的插件列表 `plugins.yml`（标成 `source: dev`），然后盯着 `src/` 和清单，改了自动重新构建。正在运行的浮屿读到 `plugins.yml` 的变化就加载它，之后构建产物一变就重新加载。脚手架生成的项目里 `npm run dev` 就是它。

登记之后，终端里接着打出浮屿那边这个插件的日志：宿主代码的 `console.*`、没接住的错误、状态变化（运行中、启动失败和原因、在等服务）、重新加载，以及每次加载用了多久（`start`）、卡住插件进程的回调（`slow`）和查不到是谁的卡顿（`lag`），同一个回调反复变慢时 5 秒合成一行。`warn`、`error` 写到标准错误。10 秒没有任何日志会提示浮屿可能没在运行或版本太旧。怎么读见[调试插件](debugging.md#看日志)。

- `plugins.yml` 默认在 `~/.fuyu/plugins-v3/`；浮屿的家目录不在默认位置时，用 `--data-dir` 或环境变量 `FUYU_PLUGINS_V3_DIR` 指过去。
- `--once`：构建、登记一次就退出，不盯改动。
- `--clean`：从 `plugins.yml` 里去掉这个插件的开发登记，不构建。只删 `source: dev` 的那一条，从市场或手动装的同名插件不动；没有开发登记时会说没有。
- `--calls`：终端里也打出插件的服务调用（`call` 行），见[看插件调了哪些服务](debugging.md#看插件调了哪些服务)。
- `--inspect`：让正在运行的插件进程打开 Node 调试口 `127.0.0.1:9229`，用 Chrome 的 `chrome://inspect` 或 VS Code 连上去打断点。调试口开到浮屿退出为止，见[调试插件](debugging.md#打断点)。
- `--slow-ms <毫秒>`：插件的一次回调同步跑多久算慢，默认 50，可填 1 到 60000；写进 `plugins.yml` 里这个插件那一项（`slowMs`），下次不带就回到默认。见[找出慢在哪](debugging.md#找出慢在哪)。

0.3.15 及更早的浮屿不会在重新构建后重新加载开发中的插件，也不写开发日志：改了代码要重启浮屿，终端里也看不到插件的日志。

### AGENTS.md 里的受管区块

脚手架生成的 `AGENTS.md` 顶上有一段夹在 `<!-- BEGIN:fuyu-plugin-agent-rules -->` 和 `<!-- END:fuyu-plugin-agent-rules -->` 之间的区块：几条要点，加上指向装的这一版 SDK 自带文档（`node_modules/fuyu-plugin/docs/`）的路径，让 AI 照装的版本写代码，不照它记得的旧接口。区块外是作者自己的。

`dev` 启动时和 `check` 跑完后会看一眼插件文件夹里的 `AGENTS.md`（2.2.0 之后的 `fuyu-plugin`）：

| `AGENTS.md` 的样子 | 做什么 |
|---|---|
| 有区块，和装的 SDK 一致 | 不动 |
| 有区块，内容旧了（升级了 `fuyu-plugin`） | 只换掉两个标记之间的内容，打一行 `updated the fuyu-plugin block …` |
| 没有区块（2.2.0 及更早的脚手架建的项目） | 在文件末尾追加区块，原来的内容一字不动，打一行 `added the fuyu-plugin block …` |
| 标记不成对、重复或顺序反了 | 不动，提示怎么修：把剩下的半截删掉，下次会补上新的 |
| 文件里有 `<!-- fuyu-plugin-agent-rules: off -->` | 不动，想自己管这个文件时加这一行 |
| 没有 `AGENTS.md` | 不新建 |

区块里的文档路径跟着项目装的 SDK 走：装 npm 上的 `fuyu-plugin` 是 `node_modules/fuyu-plugin/docs`；用浮屿仓库里的包（`file:` 链接，`create-fuyu-plugin --fuyu <仓库>` 建的项目）是仓库的 `docs/plugins`。区块变了就和代码一起提交，不然每次 `dev` 都会把它改回来。`CLAUDE.md`（`@AGENTS.md`）和 `GEMINI.md`（`@./AGENTS.md`）只引用 `AGENTS.md`，Claude Code 和 Gemini CLI 读到的是同一份。

## logs

```bash
fuyu-plugin logs [文件夹] [--follow] [--lines <n>] [--json] [--calls] [--data-dir <文件夹>]
```

打出浮屿给这个插件写的开发日志，只有开发中的插件（`source: dev`）有。文件在插件数据目录的 `dev-logs/<编码后的插件名>.jsonl`，一行一个 JSON；超过 1 MB 时旧的挪成 `.old`，`logs` 两个一起读。

| 选项 | 作用 |
|---|---|
| `--follow`（`-f`） | 打完接着等新的，Ctrl+C 停 |
| `--lines <n>` | 最近几行，默认 50，`0` 是全部 |
| `--json` | 原样一行一个 JSON，给脚本用 |
| `--calls` | 也打出服务调用记录（`kind: "call"`），不加时连 `--json` 也不出，`--lines` 只数打出来的 |
| `--data-dir <文件夹>` | 和 `dev` 一样 |

一行 JSON 的字段：`at`（毫秒时间戳）、`kind`（`log`、`error`、`status`、`reload`、`diagnosis`、`perf`）、`level`（`error`、`warn`、`info`、`debug`）；`log` 有 `source`（`console` 或 `logger`）和 `text`，`error` 有 `text`（带堆栈）；窗口部分打的和抛的多一个 `window`（`island`、`settings` 这类窗口名），`error` 的 `source` 是 `error`（没接住的错误）、`rejection`（没接住的 Promise 拒绝）或 `load`（窗口代码没加载起来）；`status` 有 `state`，失败时有 `error`，在等服务时有 `waitingFor`；`diagnosis` 有 `problems`（和 `diag` 一样的原因，见[diag](#diag)），终端里显示成 `diag` 一行加修法；`perf` 有 `type`、`ms`（毫秒）和 `text`（一句英文说明）：`startup` 另有 `importMs`、`waitMs`、`applyMs`，`slow` 另有 `label`（哪个回调，如 `ctx.on("clipboard/changed")`、`apply`）、`thresholdMs` 和 `where`（注册它的那一行），`lag` 另有 `suspects`（同一时刻慢了的别的回调：`plugin`、`label`、`ms`）。`logs` 不合并 `perf`，每条都打。类型是 `DevLogRecord`。

## stats

```bash
fuyu-plugin stats [文件夹或插件名] [--reports <文件或地址>] [--index <文件或地址>] [--no-releases] [--json]
```

看一个已上架插件过得怎么样。不给参数时看当前文件夹的插件，也可以给插件名（如 `@someone/clock`）。

- **安装量**：市场索引里的 `stats.installs`，口径是各版本发布附件的下载次数之和（每个版本扣掉发布时的 3 次自动下载），更新一次算一次、同一人重装也算，不是人数。
- **版本分布**：每个版本的下载次数和占比，按版本号从新到旧排。数字来自 `TixXin/fuyu-plugins` 的 GitHub 发布附件，不用登录；GitHub 限流或连不上时只打印一行原因，其余照常显示。`--no-releases` 不去取。
- **错误数**：只有给了错误记录才显示（`--reports` 或环境变量 `FUYU_PLUGIN_REPORTS_URL`）：按错误类型、插件版本、系统各数一遍，只数这个插件的。记录来源是用户在浮屿设置 → 关于插件系统 → 错误反馈里开启后攒下的：用户复制记录发给你，存成文件传给 `--reports`；或者你自己有收集服务，把它的地址配进插件说明里让用户填，再把服务里的记录以 JSON 行或 JSON 数组的形式取出来。没给记录时不显示错误数，只提示怎么拿。

| 选项 | 作用 |
|---|---|
| `--reports <文件或地址>` | 错误记录：一行一个 JSON（`{ at, plugin, version, host, os, code }`），或一个 JSON 数组；地址要是 http(s)；默认读 `FUYU_PLUGIN_REPORTS_URL` |
| `--index <文件或地址>` | 读这份市场索引，默认是公开的 `index.v3.json`（只读展示，不验签） |
| `--no-releases` | 不取每个版本的下载次数 |
| `--json` | 输出 JSON：`name`、`tier`、`installs`、`versions`（`version`、`publishedAt`、`engines`、`downloads`、`share`）、`downloadsError`、`errors`（没给记录时是 `null`） |

退出码：插件不在市场索引里或读不到索引、记录读不到是 1，没给插件名是 2，否则 0。

## diag

```bash
fuyu-plugin diag [文件夹或插件名] [--all] [--json] [--locale <en|zh-CN>] [--data-dir <文件夹>]
```

说清一个插件为什么没在运行：缺哪个服务、谁能提供（停用了、没启动和原因、自己也在等、没装，没装时再查市场里有没有）、`engines` 不满足、清单不合格、配置不合格、权限被拒，每条一个固定编号和修法；再列出它依赖的服务（谁提供、什么状态）和依赖它的插件。不给参数时看当前文件夹的插件，给插件名（如 `@fuyu/weather`）可以看别的插件。编号的含义见[调试插件](debugging.md#插件为什么没启动)。

读的是浮屿写的 `dev-logs/diagnosis.json`：浮屿登记着开发中的插件时才写，写的是全部插件，浮屿退出时删掉。浮屿没在运行时，开发中的插件退回开发日志里最后记下的状态和原因。

| 选项 | 作用 |
|---|---|
| `--all` | 所有插件，一行一个：状态和最要紧的那条原因 |
| `--json` | 一个 JSON：`live`（浮屿在不在运行）、`appVersion`、`plugin`（或 `--all` 时的 `plugins`），每条原因带 `code`、`level`、参数、`message`、`fix`；开发中的插件还有 `devLog`（日志里最后的状态） |
| `--locale <en\|zh-CN>` | 原因和修法的语言，默认英文 |
| `--data-dir <文件夹>` | 和 `dev` 一样 |

退出码：有 `error` 级的原因、找不到插件或浮屿没在运行时是 1，否则 0。编程接口 `readDiagnosis({ dataDir, id, locale })` 返回和 `--json` 一样的内容（类型 `DiagnosisReport`）；原因的编号表和中英文案是 `DIAGNOSIS`，`explainProblem(problem, locale)` 给出 `{ code, level, message, fix }`。

## data

```bash
fuyu-plugin data [文件夹] [--reset] [--yes] [--json] [--data-dir <文件夹>]
```

列出浮屿为这个插件存的东西：

- **数据文件夹** `plugins-v3/data/<插件名>/`（`ctx.dataDir`）：每个文件的大小和修改时间；
- **设置** 同一个文件夹里的 `config.json`（`ctx.config` 存的），原样打出来；
- **密钥** 只列名字（`secrets/v1` 存在系统凭据里的条目），从不打值：命令行本来就不读系统凭据，名字来自浮屿家目录里的 `plugin-secrets.json`。

`--json` 出同样的内容（类型 `PluginDataReport`），给脚本用。

`--reset` 只对开发中的插件（`plugins.yml` 里 `source: dev`，`dev` 登记的）可用，先问一句（不在终端里跑时要加 `--yes`）：

1. 浮屿开着时，先在 `plugins.yml` 里把这个插件关掉，等浮屿停下它（最多 5 秒，看开发日志里的 `disabled`）；
2. 删掉整个数据文件夹，设置也在里面；
3. 再把插件打开，浮屿用全新的数据重新启动它。

密钥不删：它们在系统凭据里，命令行碰不到。要清就在插件里调 `secrets.remove`，或者卸载插件。浮屿没开着时只删文件夹，不动 `plugins.yml`。

| 选项 | 作用 |
|---|---|
| `--reset` | 清掉数据和设置，见上 |
| `--yes`（`-y`） | `--reset` 不再问 |
| `--json` | 原样一个 JSON |
| `--data-dir <文件夹>` | 和 `dev` 一样 |

## call

```bash
fuyu-plugin call <服务.方法> [--json <参数>] [--timeout <毫秒>] [--raw] [--plugin <文件夹或插件名>] [--data-dir <文件夹>]
```

以开发中的插件的身份调一个服务，和插件代码里 `ctx.services.get(…)` 再调方法一样：服务那头看到的调用方是这个插件，实验接口要写进 `fuyu.experimental`。服务名和方法用最后一个点分开，如 `clipboard/v1.history`、`acme.weather/v1.now`。返回值以 JSON 打到标准输出，耗时写到标准错误；失败时打出错误码、原因和附带的数据，退出码 1。

| 选项 | 作用 |
|---|---|
| `--json <参数>` | 方法的参数，一段 JSON；不写就不传 |
| `--timeout <毫秒>` | 比方法自己的时限更早放弃 |
| `--raw` | 原样打出 `{ ok, result 或 error, ms }` |
| `--plugin <文件夹或插件名>` | 哪个开发中的插件，默认是当前文件夹的 |
| `--data-dir <文件夹>` | 和 `dev` 一样 |

`call`、`emit`、`trigger` 要浮屿正开着、插件登记成开发中的（`source: dev`）：浮屿这时在 `127.0.0.1` 上开一个只给开发用的口子，端口和令牌写在 `dev-logs/console.json`，三个命令从那里读；别的插件一律拒绝。

浮屿还给开发中的插件记下每次服务调用，`dev --calls`、`logs --calls` 打出来（见[看插件调了哪些服务](debugging.md#看插件调了哪些服务)）。开发日志里是 `kind: "call"`：`service`、`method`、`ms`（毫秒）、`ok`、`params`（参数摘要，一段截短的 JSON 文本），失败时有 `code` 和 `error`；不是插件宿主代码调的有 `from`（`console`、`window <窗口名>` 或调你服务的插件），前一秒超过 20 次没记下的有 `skipped`。

## emit

```bash
fuyu-plugin emit <服务.事件> [--data <json>] [--plugin <文件夹或插件名>] [--data-dir <文件夹>]
```

把一个服务事件只发给开发中的插件宿主代码里的监听（`ctx.services.get(…).on(事件, …)`），别的插件和浮屿的窗口收不到。`--data` 是事件数据，默认 `{}`。插件没在听这个事件时什么也不发，列出它在听的，退出码 1。

## trigger

```bash
fuyu-plugin trigger <场景> [--set <路径=值>]… [--plugin <文件夹或插件名>] [--data-dir <文件夹>]
fuyu-plugin trigger --list [--json]
```

发浮屿真会发给插件的事件，带一份示例数据：

| 场景 | 事件 |
|---|---|
| `agent-changed`、`agent-next-waiting` | `agents/v1` 的 `changed`（Agent 会话开始、换阶段、结束）、`nextWaiting`（按了跳到下一个等回复的快捷键） |
| `app-switched`、`idle`、`active`、`lock`、`unlock`、`sleep`、`wake`、`battery-low`、`plugged-in`、`offline`、`online`、`displays-changed` | `system-context/v1` 的 `app`、`idle`、`lock`、`sleep`、`power`、`network`、`displays` |
| `timer-due`、`timers-changed` | `timers/v1` 的 `due`、`changed`（计时器的 `owner` 是这个插件） |
| `todos-changed`、`media-playing`、`media-paused`、`calendar-changed` | `todos/v1`、`media/v1`、`calendar/v1` 的 `changed` |
| `clipboard-captured` | `clipboard/v1` 的 `captured`（剪贴板历史记下了新复制的一段文字，不带内容） |
| `notice-arrived`、`notice-action` | `messages/v1` 的 `arrived`、`action`（按了这个插件发的通知上的按钮） |
| `activity-press` | `ctx.activities.onPress`：按了这个插件的活动上的按钮 |

- `--set <路径=值>`：改数据里的一个字段，路径用点分开，值能当 JSON 读就按 JSON（`5`、`true`、`null`），否则是字符串；可以写多个。路径不在示例数据里时照样加上，并提醒一句。
- `--list`：列出场景，浮屿开着时用 `*` 标出插件在听的；`--json` 出 JSON。
- 和 `emit` 一样只发给这个插件的宿主代码，它没在听时退出码 1。

## reload

```bash
fuyu-plugin reload [文件夹] [--no-build] [--timeout <毫秒>] [--json] [--data-dir <文件夹>]
```

改完代码后一步做完「构建、让浮屿换上新构建、看它跑起来没有」：先像 `dev` 一样构建到 `build/package/`；插件已经登记成开发中的就让浮屿重新加载，没登记（或登记的是别的文件夹、被停用了）就登记进 `plugins.yml`；然后等浮屿报出插件在运行、启动失败、停用，或一直在等服务，最多等 `--timeout`（默认 20000 毫秒）。打出状态、没跑起来的原因和修法，以及这期间插件写的日志。在运行时退出码 0，否则 1。

- `--no-build`：不构建，让浮屿重新加载上次的构建。
- `--json`：出 `{ plugin, state, settled, built, registered, outDir, ms, problems, lines, warnings }`，`problems` 每条有 `message`、`fix`、`docs`。
- 浮屿没开时报错退出；插件登记好了，浮屿下次启动会加载它。
- 不用一直开着 `dev`，给 AI 用正合适；开着 `dev` 也不冲突。

## dev-mcp

```bash
fuyu-plugin dev-mcp [文件夹] [--data-dir <文件夹>]
```

在标准输入输出上跑一个 MCP 服务器（一行一个 JSON-RPC 消息），工具只作用于这个文件夹里开发中的插件：`reload`、`logs`、`diag`、`shots`、`call`、`emit`、`trigger`、`data`、`reset_data`，每个对应一条命令。Claude Code、Codex 怎么配、每个工具做什么，见[让 AI 接上调试工具](debugging.md#让-ai-接上调试工具)。`fuyu-plugin mcp` 是另一个：本机接口的 MCP，给 AI 用浮屿自己的数据。

## test

```bash
fuyu-plugin test [文件夹] [测试文件…] [--name <模式>] [--reporter <名字>] [--config <文件>] [--official]
```

跑插件自己的测试：先像 `build` 一样构建到 `build/test/package/`（不碰 `dev` 用的 `build/package/`），再用 esbuild 把 `tests/` 下的 `*.test.ts`（`.tsx`、`.mts`、`.js`、`.mjs` 也行）编到 `build/test/tests/`，交给 Node 自带的测试运行器，每个文件一个进程，报错的行号指回源文件。测试里用 `fuyu-plugin/testing` 的 `createTestHost()` 起测试宿主，装的就是这次构建的插件。怎么写测试见[测试插件](testing.md)。

- 后面写了测试文件就只跑这几个；文件夹不能省，在插件文件夹里写 `fuyu-plugin test . tests/host.test.ts`。
- `--name <模式>`：只跑名字匹配的测试（Node 的 `--test-name-pattern`）。
- `--reporter <名字>`：Node 的测试报告格式，默认 `spec`；CI 里可以用 `tap`、`junit`。
- `--config`、`--official` 和 `build` 一样。

测试全过退出码是 0，有没过的、编译失败的是 1。

## 密钥

签名用 Ed25519。命令按这个顺序找私钥：

1. `--key <文件>`；
2. 环境变量 `FUYU_PLUGIN_SIGNING_KEY`，值是 PEM 原文（在 CI 里用）；
3. `~/.fuyu-plugin/signing.key`。

**和旧版插件的 `fuyu-plugin` 1.x 是同一个文件、同样的格式**，以前生成过的密钥不用重新生成。Windows 上密钥文件用 DPAPI 按当前 Windows 用户加密，只有这个用户能解开；其他系统存 PEM，权限 `0600`。

备份好密钥文件。丢了只能换新密钥，而换密钥当作重新上架，已经装了的用户要重新确认（见[市场规则](market-rules.md#换密钥换人换仓库)）。私钥不要放进仓库。

### keygen

```bash
fuyu-plugin keygen [--key <文件>]
```

生成密钥，打印 `{ "keyId", "publicKey" }`，这是要登记给市场的作者公钥。密钥文件已经存在时不覆盖，只打印它的公钥。

### sign

给提交号签名，上架市场用：

```bash
fuyu-plugin sign [文件夹] [--commit <提交>] [--repository <地址>] [--key <文件>] [--out <文件>]
```

- `--commit` 默认 `HEAD`，解析成完整的 40 位提交号。读的是**这个提交里**的 `package.json`，不是工作区里的；它要能通过源码清单的校验，不许用实验接口，否则不签。
- 仓库地址取清单的 `repository`，写成 `https://github.com/<所有者>/<仓库>`（市场只收 GitHub 上的仓库），`--repository` 可以直接给。
- 签的是插件名、版本、仓库、提交号四样（`fuyu-plugin-commit/1`，见[市场规则](market-rules.md#作者签名)），签完用公钥验一遍，输出：

```json
{
  "name": "@someone/fuyu-hello",
  "version": "1.0.0",
  "repository": "https://github.com/someone/fuyu-hello",
  "commit": "<40 位提交号>",
  "authorSignature": { "keyId": "…", "signature": "…" },
  "publicKey": "…"
}
```

`--out <文件>` 另外写一份。其中 `version`、`repository`、`commit`、`authorSignature` 四项照抄进市场提交文件 `versions` 的新一行，第一次提交时 `authorKeys` 写 `keygen` 打印的公钥，见[发布](publish.md#提交文件)。

给手动分发的包加作者签名：

```bash
fuyu-plugin sign <文件.fuyu> [--key <文件>] [--out <文件>]
```

加上或替换这把密钥的作者签名，原地改写（`--out` 写到别处），签完验一遍。签名不改变包的摘要。

## publish

```bash
fuyu-plugin publish [文件夹] [--commit <提交>] [--dry-run] [--out <文件>] [--no-check] [--market <所有者/仓库>] [--key <文件>]
```

2.2.0 起。一条命令上架：没提交的改动就停 → `check --market` → 确认提交在 GitHub 上 → 签名 → 在市场的 `plugins/v3/<作用域>/<名字>.json` 末尾加这个版本 → 开 PR。要装好并登录 [`gh`](https://cli.github.com/)，没有时把提交文件写到 `build/<名字>.json` 让你自己开 PR。每一步和选项见[发布](publish.md#一条命令上架)。

## upgrade

```bash
npx fuyu-plugin@latest upgrade [文件夹] [--dry-run] [--force]
```

把老项目跟上这个 `fuyu-plugin`，按顺序做三件事：

1. `devDependencies`（或 `dependencies`）里的 `fuyu-plugin` 改成 `^<这个 SDK 的版本>`。只往上升；链接到浮屿检出的项目（`@fuyu/plugin-cli: file:…`）、写成 `file:` 或标签的不动，打一行 `note:` 说明。
2. 刷新 `AGENTS.md` 的受管区块（同 [dev](#agentsmd-里的受管区块)）。
3. 按顺序跑迁移，每个迁移自己判断要不要改，已经改过的项目跑多少遍都一样：

| 迁移 | 改什么 |
|---|---|
| `engines-floor` | `engines.fuyu` 的下限比这个 SDK 知道的最新浮屿还高（2.0.0 到 2.2.0 的脚手架写的 `>=0.4.0` 就是这样，哪一版浮屿都装不上），改成 `package.json` 里用到的接口都具备的最早版本，只用老接口的就是脚手架写的 `>=0.3.11`。下限是真实发过的浮屿版本的，算作者自己的选择，不动 |
| `graduated-experimental` | 把已经转正的名字从 `fuyu.experimental` 删掉（列表空了就删掉这个字段），市场不收这里写了东西的版本 |

改的只有这几处，别的文件不碰。项目在 git 里、而且没有没提交的改动时才动手，这样改了什么一目了然、不满意能整个退回；有没提交的改动或不在 git 里就停下，`--force` 照样做。`--dry-run` 只列出会改什么，不写文件，也不管有没有没提交的改动。

做完按提示 `npm install`（依赖版本变了时）、`npm run check`，看一遍改动再提交。用 `npx fuyu-plugin@latest` 跑，才是拿最新的 SDK 来升；用项目里装的那个 `fuyu-plugin` 跑，只会刷新区块、跑它知道的迁移。

## 在代码里用

命令也能当函数调用，类型声明在 `packages/plugin-cli/src/index.d.mts`：

```js
import { build, pack, check, icon, publish, reviewSources, signCommitAt, loadSigningKey } from "@fuyu/plugin-cli";

const result = await build("path/to/plugin", { outDir });
const packed = await pack("path/to/plugin", { signingKey });
const { ok, errors, warnings } = await check("path/to/plugin", { allowExperimental: false });
const { url } = await publish("path/to/plugin", { privateKey: loadSigningKey().privateKey });
```

给 AI 的调试工具也能调：`await reloadPlugin("path/to/plugin", { dataDir })` 构建、登记、等结果，`reloadReport(result, { dataDir })` 拼成 `reload --json` 的样子；`devMcpServer({ dir, dataDir })` 返回处理单条 MCP 消息的函数，`callDevTool(name, args, { dir, dataDir })` 直接调一个工具，`DEV_TOOLS` 是工具清单。

截图、图标和预览也能调：`await shots("path/to/plugin", { outDir })`、`await shotsMatrix("path/to/plugin", { theme: "light" })`（`planMatrix()` 列出 8 种组合）、`await icon("path/to/plugin", { glyph: "rocket", color: "#e0a020" })`、`await preview("path/to/plugin", { png: true })`、`const server = await servePreview("path/to/plugin")`（`server.url`，用完 `server.close()`）。

`check()` 默认不做上架信息的检查，`listing: "warn"` 或 `"error"` 打开；单独要这部分结果用 `lintListing(dir, manifest)`。

构建出错时抛 `BuildError`，它的 `issues` 是 `{ code, message, path?, file?, line?, column? }` 的列表。在浮屿仓库里它叫 `@fuyu/plugin-cli`；npm 上的 `fuyu-plugin` 包从根入口导出同样的函数（`import { build, check, pack, dev } from "fuyu-plugin"`）。

## 待补

- `dev`：看插件的占用。
- 换密钥：用旧密钥给新密钥签证明（旧版 1.x 是 `keys rotate`）。
