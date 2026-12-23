# 清单和安装包

> 字段已经转正（2026-11-17），之后只增不改。这一页写给插件作者，完整的规则、错误码、摘要和签名格式见[包格式](../architecture/plugins/v3-package.md)，校验代码在 `packages/plugin-manifest`。

## 清单

清单就是插件的 `package.json`，浮屿的字段放在 `fuyu` 下。不认旧版插件的 `fuyu-plugin.json`。

```json
{
  "name": "@someone/fuyu-weather",
  "version": "1.2.0",
  "type": "module",
  "description": "Weather on the island",
  "author": { "name": "someone", "url": "https://example.com" },
  "license": "MIT",
  "homepage": "https://example.com/weather",
  "repository": "github:someone/fuyu-weather",
  "bugs": "https://github.com/someone/fuyu-weather/issues",
  "keywords": ["weather", "forecast"],
  "engines": { "fuyu": ">=0.3.11" },
  "fuyu": {
    "manifest": 1,
    "displayName": { "zh-CN": "天气", "en": "Weather" },
    "description": { "zh-CN": "岛上看天气和降雨提醒", "en": "Weather and rain alerts on the island" },
    "icon": "assets/icon.png",
    "categories": ["information"],
    "screenshots": [
      { "path": "assets/forecast.png", "caption": { "zh-CN": "预报页", "en": "Forecast page" } }
    ],
    "platforms": ["windows", "macos"],
    "host": "dist/host.js",
    "client": { "island": "dist/island.js", "settings": "dist/settings.js" },
    "inject": { "required": ["messages/v1", "timers/v1"], "optional": ["calendar/v1"] },
    "provides": ["someone.weather/v1"],
    "slots": ["island.page/v1", "settings.section/v1"],
    "commands": [
      { "id": "weather.refresh", "title": { "zh-CN": "刷新天气", "en": "Refresh weather" }, "keybinding": "Ctrl+Alt+W", "menus": ["island"] }
    ],
    "network": ["api.open-meteo.com"],
    "config": "dist/config.schema.json"
  }
}
```

全部已转正的服务名、扩展接缝与插槽名见[服务、接缝与插槽参考](services-and-slots.md)。

### npm 的标准字段

| 字段 | 必填 | 说明 |
|---|---|---|
| `name` | 是 | `@<源码仓库的所有者>/<名字>`，规则见[市场规则](market-rules.md#名字)。它是插件的唯一标识，也是安装目录和数据目录的名字 |
| `version` | 是 | semver，例如 `1.2.0`、`1.2.0-beta.1`，不带 `v`。带预发布标记的是预发布版 |
| `type` | 是 | 固定 `"module"`：入口都是 ES 模块，默认导出插件 |
| `license` | 是 | SPDX 标识；`UNLICENSED` 不收 |
| `repository` | 是 | 源码仓库。认 `owner/repo`、`github:owner/repo`、`https://github.com/owner/repo`、`git+https://…`、`{ "url": "…" }` 这些写法。上架市场的要在 GitHub 上 |
| `engines.fuyu` | 是 | 兼容的浮屿版本范围，npm 的写法（`>=0.3.11`、`>=0.3.14 <0.5.0`……），测试版也算（`>=0.3.11` 包括 `0.3.16-beta.2`）。不满足的浮屿不装它；旧版浮屿会拿到它能用的最新版本。脚手架写 `>=0.3.11`：第 3 版插件平台从这一版起对所有人默认打开，模板用到的接口那时都有。下限写成用到的接口最早出现的那一版（[各接口从哪版浮屿开始有](services-and-slots.md#各接口从哪版浮屿开始有)），比它低时 `fuyu-plugin check` 报 `engines-too-low` 并写出该改成的范围；范围连 `check` 知道的最新浮屿都不包括时报 `engines`（例如下限写成了还没发布的版本），这样的版本上架后用最新浮屿的人装不上，老项目的 `>=0.4.0` 用 `npx fuyu-plugin@latest upgrade` 改。开发中的插件（`dev`）不满足时浮屿照常加载，只在诊断和开发日志里给告警 `dev-engine-mismatch` |
| `description`、`author`、`homepage`、`bugs`、`funding`、`keywords` | 否 | 市场详情页：作者、主页、报告问题、赞助作者的链接。`keywords` 是搜索用的别名，字符串数组，最多 32 个：市场和插件页的搜索框除了名字和说明也搜它，写用户会搜而名字和说明里没有的词（中英文都写，例如「任务管理器」「task manager」）；详情页不显示成标签以外的东西 |
| `files` | 否 | 除构建产物外还有哪些文件进包，不写时带 `assets/`；README、CHANGELOG、LICENSE、NOTICE 和清单引用的图标、截图总会带上（见[命令行](cli.md#哪些文件进包)） |

`scripts`、`dependencies`、`exports` 这些 npm 认识的字段照常写；npm 也不认识的顶层字段给告警。

### `fuyu` 下的字段

| 字段 | 必填 | 说明 |
|---|---|---|
| `manifest` | 是 | 清单格式的版本，现在是 `1` |
| `kind` | 否 | 插件形态：`"island"`（默认，岛插件）、`"desktop-widget"`（纯桌面组件，不占岛页头与收起条，市场归入「桌面组件」分栏并支持装完一键放到桌面）或 `"hybrid"`（同时包含岛扩展与桌面组件，两个分栏都显示）。老版本忽略此字段 |
| `displayName`、`description` | 是 | 名字和一句话介绍，按语言写，要有 `zh-CN` 和 `en` |
| `icon` | 是 | 包内的 `.png` 或 `.svg`。方形，至少 256 像素，深色和浅色的岛上都要看得清。`fuyu-plugin icon` 能按官方插件的样式生成一个（见[命令行](cli.md#icon)） |
| `categories` | 是 | 市场分类，至少一个，从 `productivity`、`todos`、`developer`、`media`、`messages`、`information`、`utilities` 里选。**第一项是主分类**：市场的分类片按它计数和筛选，一个插件只算一次；搜索时所有分类都算 |
| `screenshots` | 否 | 详情页的截图，最多 6 张，`{ path, caption? }`，图片是 `.png`、`.jpg`、`.jpeg` 或 `.webp`，说明按语言写。第一张也是市场卡片的封面：卡片顶上有一条高 104 css 像素的封面，把第一张图放在插件主色的浅底上，只露出图顶上的一段（792 × 360 的岛上页面露出上面约一半，16:10 的图约四成；宽高比大于 3.4 的图，例如收起条，整张显示）。所以第一张放最能说明用处的那张，要紧的内容放在图的上半截，不要放已经带彩色底的合成封面。见[截图和封面](screenshots.md#封面) |
| `preview` | 否 | `true` 表示还不稳定，市场上标「预览」 |
| `platforms` | 否 | 能用的系统：`windows`、`macos`、`linux`。不写就是都能用；双端开发时的 macOS 差异见[跨平台与 macOS 差异](#跨平台与-macos-差异) |
| `host` | 否 | 宿主部分的入口（`.js` / `.mjs`），跑在 Node 里，可以用 Node 的接口。只加界面的插件可以没有 |
| `isolation` | 否 | 第三方插件宿主代码的故障域：`"worker"`（默认，跑在有界 `worker_threads` 故障池，最多 4 个线程、单线程 48 MB 老生代堆配额与事件循环心跳）或 `"process"`（计算密集/大内存插件按需跑在独立 Node 子进程，192 MB 堆上限，须同时声明 `host`）。手动安装且未信任的插件始终强制跑在带 `--permission` 的受限子进程，写 `"process"` 也不能越权。`fuyu.inject` 里写了 `search.sources`、`translator.engines` 这类[扩展点](services-and-slots.md)的插件跑在主宿主，因为扩展点只在那里有；所以用到扩展点的一定写进 `fuyu.inject`（没写的会先在 Worker 里启动一次，再挪过去重新启动），并且不要同时写 `"process"`：独立进程和受限进程里够不到扩展点，诊断会报 `seam-out-of-reach` |
| `client` | 否 | 各窗口的界面入口，键是窗口名；每个窗口只加载自己的那份 |
| `inject` | 否 | 用到哪些服务：`required` 缺了插件就不启动，`optional` 有就用。市场据此显示这个插件会用到浮屿的什么（剪贴板、待办、媒体……） |
| `requires` | 否 | 硬依赖的其他插件和版本范围，`{ "@作用域/名字": "^1.0.0" }`。市场安装确认时会列出并将缺失的依赖一并装上；任一项缺失、停用或版本不满足时本插件进入等待状态；停用或卸载被依赖的插件时，插件页会弹出下游提示 |
| `enhances` | 否 | 软依赖的基座插件和版本范围，`{ "@作用域/名字": "^1.0.0" }`。安装时不强装、缺失或停用时不阻塞本插件运行（本插件照常运行，只少掉依赖该基座的增强部分，基座恢复后自动恢复）；停用或卸载基座时，插件页会在下游提示中列出受影响的软依赖插件，市场详情页也会展示可配合增强的插件 |
| `provides`、`replaces` | 否 | 提供哪些服务、替换哪些内置服务。自己提供的服务名要以包名的作用域开头：`@someone/fuyu-weather` 只能提供 `someone.<名字>/v<N>`（如 `someone.weather/v1`），不带作用域的包不能提供服务，写错 `check` 报 `service-scope`；替换内置服务写进 `replaces`，那里的名字不查作用域（安全核心服务如 `approvals/v1` 不可替换）。启用时用来检查冲突；市场和插件页的详情在「它会做什么」里列出它替换的内置服务 |
| `slots` | 否 | 往哪些插槽放界面 |
| `activation` | 否 | 宿主部分什么时候启动，一个列表：`startup`（和浮屿一起，不写就是它）、`service:<服务名>`（这个服务被调用时，要在 `provides` 或 `replaces` 里）、`command:<命令 id>`（要在 `commands` 里）、`window:<窗口>`（那个窗口打开时）、`schedule:<n>m` 或 `<n>h`（定时，最长 24 小时）；实验中的三种：`event:<服务>/v<n>#<事件>`（服务发这个事件时）、`uri:<路径>` 或 `uri:*`（打开指向这个插件的深链时）、`cron:<分> <时> <日> <月> <周>`（按 cron 周期）；`extends:<服务名>`（别的插件提供的这个服务第一次被调用时，那次调用等它启动完）。空列表、写错、重复都报错，和别的条件一起写 `startup` 告警。怎么选见下面[什么时候启动](#什么时候启动activation) |
| `idleUnload` | 否 | 多久没用到就卸掉宿主部分，`"<n>m"` 或 `"<n>h"`，5 分钟到 24 小时，如 `"15m"`。只对写了 `activation` 且不含 `startup` 的插件生效，写了但随浮屿启动的给告警。见下面[空闲卸载](#空闲卸载idleunload) |
| `commands` | 否 | 命令和默认快捷键，`{ id, title, keybinding?, menus? }`，`id` 不能重复，`title` 按语言写。不运行插件也能列出来、检查快捷键冲突。`menus` 是这条命令出现在哪些菜单里，可以写 `"island"`、`"tray"` 或两个都写：`island` 列在岛折叠条的右键菜单里，排在「整理」上面；`tray` 列在托盘卡片里（入口型、状态型在开关下面单独一组「插件命令」，精简型排在最上面，卡片打不开时弹的系统菜单也列在最上面），最多 8 条，长名字收成省略号。点了就执行。设置里隐藏了托盘图标时卡片打不开，命令只剩岛的右键菜单和快捷键。写别的报错，旧版浮屿忽略这个字段。另有三个可选字段（浮屿 0.3.17-beta.6 起）：`mode` 写 `"view"` 时快速面板回车打开宿主代码用 `ctx.commands.view` 给的视图（列表、网格、详情、表单，见[命令的声明式视图](../architecture/plugins/command-views.md)），默认 `"run"`；`fallback: true` 时快速面板没有别的结果，就把这条命令列在底部并把输入交给它，每个插件最多 2 条；`keywords` 是快速面板额外匹配的词，最多 16 个。旧版浮屿忽略这三个字段，`view` 命令照常调 `ctx.commands.register` 注册的处理函数 |
| `network` | 否 | 要连的域名：小写，可以用 `*.` 开头和 `localhost`，不写协议和端口。审核时看，详情的「它会做什么」里列出；界面的 CSP、`ctx.http` 以及宿主运行时出站网络守卫（`ControlledNetGateway`）只放行这些域名（拒绝未声明域名、IP 直连、越权 `30x` 重定向与内网/元数据地址，代理不可用或规则非法时默认拒绝） |
| `permissions` | 否 | 极少数需要显式门禁的高风险能力：Agent 审批类 `"approvals:read"`、`"approvals:decide"`、`"approvals:submit"`（后两者须含 `"approvals:read"`）；系统级控制类 `"system:read"`、`"system:audio"`、`"system:display"`、`"system:power"`、`"system:apps"`、`"system:radio"`（写权限须同时含 `"system:read"`，且仅主宿主代码可调）；模拟键盘输入 `"input:simulate"`（`input/v1`，仅主宿主代码可调，审核判黄）；调用户配好的 MCP 服务器 `"mcp:client"`（`mcp.client/v1`，按服务器逐个授权，受限宿主拿不到，审核判黄）；鼠标监听类 `"pointer:region"`、`"pointer:global"`（仅主宿主代码可调，绝不含键盘事件，活跃监听时岛上常驻提示）；底层视觉、生物识别与剪贴板/拖拽原语 `"clipboard:rich"`（`clipboard/v1` 富条目）、`"capture:screen"`（`capture/v1` 屏幕/窗口抓帧与几何，默认关闭须授权）、`"ocr:read"`（`ocr/v1` 本地文字与二维码识别，受限宿主禁传 `path`）、`"drag:files"`（`drag/v1` 原生文件拖出，默认关闭须授权）、`"biometrics:authenticate"`（`biometrics/v1` 系统生物识别验证，仅主宿主代码可调、默认关闭须授权，系统提示自动标明插件 ID 和名称），以上五项审核均判黄。读 AI 会话全文 `"agents:transcript"`（`agents.transcript/v1`，以及 `agents/v1` 的 `sessions` 里每个会话的 `title`、`cwd`、`lastReply`；默认关闭须授权，审核判黄）。读剪贴板历史 `"clipboard:read"`（`clipboard/v1` 的 `history` 与 `image`，默认关闭须授权，受限宿主禁用，审核判黄；`pasteText` 另需 `"computer:control"` 授权）。实验中的：读选中文字 `"selection:read"`、管理别的应用的窗口 `"windows:read"`、`"windows:write"`（写须含读）、全屏上浮 `"windows:above-fullscreen"`、系统通知 `"notifications:show"`。桌面组件与受控设置键值类：改自己的位置和尺寸 `"desktop:bounds"`（`desktop.widget/v1` 的 `requestBounds` 及 `desktop.canvas/v1` 的 `displays` / 自身 `grantStatus`，只需声明、不用用户授权）、全局桌面组件布局与投放编排 `"desktop:layout"`（`fuyu.desktop-widgets/v1` 全局实例管理与 `desktop.canvas/v1` 画布协调，受限宿主禁用，审核判黄）、通过原生文件/文件夹选择框登记受控图片媒体句柄 `"desktop:media"`（`desktop.canvas/v1` 的 `pickMedia` / `listMedia` / `removeMedia`，仅前台窗口可唤起且不返回宿主磁盘真实路径，受限宿主禁用，审核判黄）、读写白名单设置键 `"settings:desktop-widgets"`（`settings.kv/v1` 访问 `fuyu-desktop-widgets`，受限宿主禁用，审核判黄）。所有写权限、鼠标监听权限、`"input:simulate"`、`"capture:screen"`、`"drag:files"`、`"biometrics:authenticate"`、`"mcp:client"`、`"agents:transcript"`、`"clipboard:read"` 与 `"approvals:decide"` 安装与更新后均默认关闭，需用户在插件详情显式授权并可随时撤销，卸载时自动清除；详见 [服务、接缝与插槽参考](services-and-slots.md) |
| `config` | 否 | 设置项的 schema（`.json`，含默认值），设置窗口据此自动生成表单 |
| `desktopWidgets` | 否 | 桌面组件摘要元数据（`{ defaultSize?, resizable?, supportsFrameless?, lockChrome? }`），供市场卡片展示默认尺寸、是否支持自由拉伸、透明无框模式与是否锁定空白外壳 |
| `mobile` | 否 | 放到已配对手机上的面板，写的是上限：`{ surfaces: [{ id, level, methods, events? }] }`；也可以写 `{ id, level, view, staleAfterMs? }`，`view` 是本插件一条 `mode: "view"` 命令的 id，它的 `list` 视图会直接显示成手机上的列表卡片（不写 `methods` / `events`，视图里每条的主动作可在手机上点，`destructive` 的算「控制」档，其余算「可写」档）。`id` 是 1–32 个小写字母、数字或 `-`，`level` 是 `read`（只读）、`write`（改浮屿自己的数据）或 `control`（影响别的应用或系统），`methods` / `events` 是方法和事件名（字母开头的字母数字，各最多 16 个），最多 8 个面板。宿主代码再用 `fuyu.mobile/v1` 登记，手机只能调这里写过的方法；每一档都要用户在电脑的设置里打开，默认关。手动安装的插件上不了手机。详见 [插件上手机](../architecture/plugins/mobile-surface.md) |
| `fileHandlers` | 否 | 浮屿 0.3.18 起。插件能处理的文件：`[{ id, title, extensions, command, multiple? }]`，最多 8 个。`extensions` 是 1 到 32 个小写、不带点的扩展名（`exe`、`bat`、`lnk`、`sh` 这类程序和脚本会被拒绝），`command` 是本插件一条会运行的命令（`mode` 不是 `view`），`multiple` 默认 `false`。文件拖到岛上、或用户在设置里打开「系统右键与打开方式」后从资源管理器 / 访达送来时，浮屿让用户选处理器，再用 `args: { files, source }` 调这条命令。详见 [文件处理器](file-handlers.md) |
| `binaries` | 否 | 浮屿 0.3.17-beta.6 起，实验中。插件要用的自己的程序（例如 FFmpeg），`{ <名字>: { source, license, targets } }`：`source` 是插件自己仓库的 GitHub Release 地址，`targets` 按 `win32-x64`、`darwin-arm64` 这样的平台写 `{ file, sha256, path? }`。程序不进包，浮屿按哈希下载、核对后放进共用的目录，宿主代码用 `ctx.process.run(<名字>, args)` 运行。见下面[伴生程序和运行时](#伴生程序和运行时) |
| `runtimes` | 否 | 浮屿 0.3.17-beta.6 起，实验中。现在只有 `python`：`{ "python": { "version": ">=3.11", "requirements": "python/requirements.txt" } }`，浮屿用自带的 uv 准备解释器和插件自己的虚拟环境，`ctx.process.run("python", args)` 运行。见[伴生程序和运行时](#伴生程序和运行时) |
| `experimental` | 否 | 用到的实验接口，逐个按名字写。写了的只能在开发模式加载，市场不收。现在的实验接口：插槽 `settings.layout/v1`，以及浮屿 0.3.17-beta.6 起的 `selection/v1`、`windows.manage/v1`、`notifications/v1` 和 `ctx` 成员 `uri`、`process`。`accounts/v1`、`system-context/v1`、`ui/v1`、独立窗口（`windows/v1`）都已转正，写着的删掉，`fuyu-plugin check` 会提醒 `not-experimental` |
| `nodeApis` | 自动 | 宿主部分用到的 Node 内置模块（`fs`、`child_process`、`net`、`http`……），构建时扫出来写入。市场和插件页的详情据此在「它会做什么」里写「会读写文件」「会运行程序」这类话（只是照清单列出，浮屿不按它限制插件）。作者不能自己填：源码的清单里写了会给告警，构建时被覆盖 |
| `builtWith` | 自动 | 构建时写入的 SDK 版本 |

- 路径（`icon`、`host`、`client` 的值、`config`、截图）都是包内的相对路径：用 `/`，不以 `/` 或盘符开头，不含 `\`、`.`、`..` 和空段。
- `fuyu` 下面和嵌套对象里不认识的字段给告警，不报错：以后加字段只会是新增的可选字段。

**`network` 分级拦截边界。** 主宿主通过本机受控网络网关（`ControlledNetGateway`）对第三方插件的 `ctx.http`、`fetch`、`node:http`、`node:https` 做逐跳域名与公网单播 DNS 校验，未声明域名、IP 直连与越权重定向一律默认拒绝；用户的代理用 fake-IP（`198.18.0.0/15`）解析时，已声明的域名照常能连。各类插件的实际情况：

| 插件 | 联网 |
|---|---|
| 第三方插件，跑在 Worker 故障池或主宿主 | 只放行 `fuyu.network` 声明的域名，`connect` 类的裸套接字（`net.connect`、`tls.connect`、`dgram`、`WebSocket`）也被拦下。但 `net.createServer`、`http.createServer` 不拦：插件可以在本机监听端口，`localhost` 和 IP 字面量的 `dns.lookup` 也放行（监听要用）。读写文件和运行程序也不拦，插件可以另起程序去联网 |
| 第三方插件，`isolation: "process"` 独立进程 | 同上，且连监听端口也被拦下 |
| 手动安装且未信任的插件（受限宿主） | 运行在没有 `--allow-net` 的 Node `--permission` 子进程内，裸套接字由运行时权限硬阻断，只能经网关访问声明的域名，也不能监听端口 |
| 官方插件 | 不受网关拦截。条件是：从市场装的（或验签通过的手动包）且标了官方，或开发时加载的 `@fuyu/` 作用域文件夹。手机远控、审批这类要监听端口、做局域网发现、连自建中继的官方插件靠这一点，这些用法清单里写不出来 |

已信任的市场插件和开发中加载的第三方插件虽受上面的拦截，但仍能调用受允许的 Node API（运行程序、读写文件），所以上架审核仍须核对 `network` 与 `nodeApis`。

### 什么时候启动（`activation`）

不写 `activation` 的插件，宿主部分和浮屿一起启动。装的插件一多，浮屿启动就慢、闲着也占内存，所以能等的就写条件，等到真用上再启动：

| 插件是 | 写 |
|---|---|
| 有界面、宿主部分只回界面调用的（岛上页面、设置分节、独立窗口） | 按其余几行写它的命令、服务条件；界面调用本身也算一个条件，不用另写：还没启动的插件，界面部分照样交给窗口、照常显示，界面第一次调宿主部分（`ctx.host.call`）时才启动它，那次调用等它启动完。界面只订阅宿主的话题不会叫醒它，要「一显示就有数据」就在挂载时调一次方法。`window:island` 的意思是「岛一连上就启动」，岛一起来就连上，所以写了它就省不下什么。浮屿 0.3.17 及以前，界面要等宿主启动才出现，要兼容它们就再写 `window:<窗口>` |
| 只给别的插件提供服务的 | `service:<服务名>`（如 `service:someone.weather/v1`，要在 `provides` 或 `replaces` 里）：别人调它或在 `inject` 里要它时启动，第一次调用等它启动完，最多 30 秒 |
| 只靠命令、快捷键触发的 | `command:<命令 id>` |
| 要定时拉数据、但不急的 | `schedule:5m`：浮屿启动后过这么久再启动，之后自己用 `ctx.setInterval` |
| 等某个系统事件的（换了前台应用、接上某个网络） | `event:system-context/v1#app` 这类，服务写进 `inject`（实验中） |
| 靠深链唤起的（终端里 `open fuyu://plugin/...`） | `uri:*` 或 `uri:<路径>`，在 `inject` 里要 `uri`（实验中） |
| 按钟点周期跑的（工作日 9 点同步） | `cron:0 9 * * 1-5`（实验中，本地时间） |
| 往别的插件的扩展点里添东西的（搜索源、翻译引擎、截图后动作） | `extends:<那个插件的服务>`，如 `extends:search/v1`、`extends:translator/v1`、`extends:screenshot.actions/v1`：有人第一次调这个服务时先把你启动起来、等你登记完再接着调，所以第一次搜索、翻译就能用上你。要浮屿 0.3.18-beta.1，更早的版本认不出这个条件，插件装不上，所以 `engines.fuyu` 要写 `>=0.3.18-beta.1` |
| 一启动就得在的（盯系统事件、常驻提醒） | 不写，或写 `startup` |

- 能写几个就写几个，满足任何一个就启动。
- 还没启动的插件，别的插件只订阅它服务的事件不会把它叫醒；插件自己的界面调宿主部分会。浮屿重启后又回到没启动。插件页上显示「还没用到，没有加载」。
- `apply` 只做登记（`provide`、`on`、`commands.register`、`clients.handle`），重活放到第一次用到的时候或定时器里。市场的试运行会给 `apply` 计时：和浮屿一起启动的超过 30 ms 黄档、超过 100 ms 不收；按需启动的超过 500 ms 黄档，不判红（见[审核看什么](review.md#试运行)）。
- 老版本的浮屿不认这个字段，只给告警，插件照样和浮屿一起启动。

### 空闲卸载（`idleUnload`）

按需启动的插件默认启动后一直留着。写了 `idleUnload` 的，这么久没人用就被卸掉宿主部分，回到「还没用到」，下次用到再启动，和第一次一样。

- **算「用到」的**：它提供的服务被调用、它的命令被执行、它的命令视图打开/触发动作/关闭、它的界面调宿主部分、它订阅的事件派发进来。
- **有这些情况不卸**：正在运行的插件在 `inject` 里要了它提供的服务；有窗口订阅着它的话题；它还有打开中的命令视图（`ctx.commands.view`）；它还有没结束的调用；它自己开着受管定时器（`ctx.setInterval` / `ctx.setTimeout`）。有常驻定时器、提醒、监听或对外服务的插件不要写 `idleUnload`。开着独立窗口（`ctx.windows`）不算在用，卸载时窗口会一起关掉，窗口要一直留着的插件也不要写。
- **卸载与状态快照（`ctx.lifecycle`）**：卸载前若插件注册了 `ctx.lifecycle.onSuspend(fn)`，宿主会给它最多 2000 ms 返回一份可 JSON 序列化的轻量快照（UTF-8 ≤ 64 KB，返回 `undefined` 表示跳过）；快照保存在宿主内存中，不写磁盘。下次唤醒时在 `apply(ctx)` 里通过 `ctx.lifecycle.onResume((state, info) => ...)` 恢复，消费后即清除；禁用插件、启动失败或宿主重启也会清除快照。`onSuspend` 抛错、超时、超限或不可序列化时宿主只记警告并继续按既有方式 `dispose()`，绝不卡住卸载。卸载时经 `ctx` 登记的东西（服务、命令、监听、定时器、界面方法）全部撤掉，界面部分按需恢复，存储里的东西不受影响。浮屿 0.3.18-beta.1 起才有 `ctx.lifecycle`，更老的浮屿上读它就抛错，用了它 `engines.fuyu` 要写 `>=0.3.18-beta.1`。
- **能省下的只有 `apply` 里建的东西**：代码留在 Node 的模块缓存里，模块顶层的变量卸载后还在、下次 `apply` 还能看到。所以要让缓存、索引这类大东西随卸载释放，把它们建在 `apply` 里（闭包或 `ctx` 上），别放在模块顶层。一般的插件省不到 1 MB，攒大索引的才值得开。

### 声明要和代码对得上

`inject`、`provides`、`replaces`、`slots`、`commands`、`network`、`permissions`、`nodeApis` 在三处核对：

1. `fuyu-plugin build` 打包时对照代码。
2. 市场审核时（见[审核看什么](review.md)）。
3. 浮屿加载插件时：内核发现插件实际做了没声明的事（注册了没写的插槽、服务），就在插件页标「和声明不符」。

### 伴生程序和运行时

> 浮屿 0.3.17-beta.6 起，实验接口：要写 `"experimental": ["process"]` 并在 `inject` 里写 `process`，转正前只能在开发模式和内置插件里用，市场不收。完整的设计见[伴生二进制和运行时](../architecture/plugins/companion-binaries.md)。

包里不能带可执行程序（见[包里不能有的](#包里不能有的)）。插件要用自己的程序时，把它声明在清单里，由浮屿下载：

```json
"fuyu": {
  "experimental": ["process"],
  "inject": { "required": ["process"] },
  "binaries": {
    "ffmpeg": {
      "source": "https://github.com/someone/fuyu-ffmpeg/releases/download/bin-7.1.0/",
      "license": "GPL-3.0-or-later",
      "targets": {
        "win32-x64": { "file": "ffmpeg-win32-x64.zip", "sha256": "<64 位小写十六进制>", "path": "ffmpeg.exe" },
        "darwin-arm64": { "file": "ffmpeg-darwin-arm64.tar.gz", "sha256": "…", "path": "ffmpeg" }
      }
    }
  }
}
```

| 字段 | 规则 |
|---|---|
| 名字 | 小写字母开头，小写字母、数字和 `-`，最长 32 个字符；不能叫 `python`。最多 8 个 |
| `source` | `https://github.com/<所有者>/<仓库>/releases/download/<标签>/`，以 `/` 结尾，必须是 `package.json` 的 `repository` 那个仓库。别人的程序也要由你的仓库的工作流按固定哈希下载或从源码构建后重新发布 |
| `license` | 这个程序本身的 SPDX 许可证 |
| `targets` | 键是 `win32-x64`、`win32-arm64`、`darwin-arm64`、`darwin-x64`、`linux-x64`、`linux-arm64`。`file` 是 Release 里的文件名，`sha256` 是这个文件的哈希，`file` 是 `.zip`、`.tar.gz`、`.tgz` 时 `path` 写程序在包里的路径。单个文件最大 256 MB |

- 插件载入时浮屿在后台下载本平台那一项，边下边核对 sha256，对不上就丢掉；同样哈希的文件各插件共用一份。`ctx.process.status(<名字>)` 看下好了没有。
- `ctx.process.run(name, args, { cwd, env, timeoutMs, stdin, signal, encoding })` 只能跑清单里声明过的名字，不经过 shell，参数按数组原样传；默认在插件的数据目录里跑，60 秒超时，最长 30 分钟；环境变量只带 `PATH`、临时目录、主目录和语言几项，再叠上 `env`。每个插件同时最多 4 个进程，插件停用时全部结束。每次运行都记进插件的访问记录（「运行过的程序」）。
- Python：写 `fuyu.runtimes.python`，`requirements` 里每个依赖都要钉版本并带 `--hash=sha256:…`（`uv pip compile --generate-hashes` 生成），只装现成的 wheel，不在用户电脑上从源码构建。插件自己的 `.py` 文件放在包里。
- 上架市场时，Release 工作流要用 [`actions/attest-build-provenance`](https://github.com/actions/attest-build-provenance) 给每个文件签出处证明，市场 CI 核对它出自插件仓库、构建它的提交在这次提交的历史里（见[市场规则](market-rules.md#代码)）。
- 手动安装、没有「信任它」的插件用不了 `ctx.process`，也不下载它的程序。
- `fuyu-plugin check` 查这些字段，错误码见[检查码](errors.md)里 `binary-` 和 `runtime` 开头的几条，以及 `process-experimental`、`process-inject`、`process-undeclared`、`process-unused`。

#### 示例：转码一个文件

宿主部分：

```js
export const name = "convert";
export const inject = ["process"];

export function apply(ctx) {
  ctx.clients.handle("convert", async ({ input, output }) => {
    if (ctx.process.status("ffmpeg").state === "unsupported") return { ok: false, reason: "unsupported" };
    const result = await ctx.process.run("ffmpeg", ["-y", "-i", input, output], { timeoutMs: 10 * 60_000 });
    return { ok: result.code === 0, log: result.stderr.slice(-2000) };
  });
}
```

插件仓库里发布程序的工作流（`.github/workflows/binaries.yml`），推 `bin-*` 标签时跑。上游文件按固定的 sha256 下载，对不上就失败；`attest-build-provenance` 给上传的每个文件签出处证明：

```yaml
name: Binaries
on:
  push:
    tags: ["bin-*"]
permissions:
  contents: write
  id-token: write
  attestations: write
jobs:
  release:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - name: Fetch upstream at a pinned hash
        run: |
          curl -fsSL -o ffmpeg-win32-x64.zip "https://example.com/ffmpeg-7.1-win64.zip"
          echo "<上游文件的 sha256>  ffmpeg-win32-x64.zip" | sha256sum -c -
      - uses: actions/attest-build-provenance@v2
        with:
          subject-path: ffmpeg-win32-x64.zip
      - run: gh release create "$GITHUB_REF_NAME" ffmpeg-win32-x64.zip --verify-tag
        env:
          GH_TOKEN: ${{ github.token }}
```

发布后把 `sha256sum ffmpeg-win32-x64.zip` 的结果写进清单的 `targets.win32-x64.sha256`，`source` 写 `https://github.com/<你>/<仓库>/releases/download/bin-…/`。打这个标签的提交要在之后提交上架的那个提交的历史里。

### 零代码声明式资产（`themes` / `mascots` / `soundPacks`）

插件可以不提供 `fuyu.host` 与 `fuyu.client`（零 JS 代码），仅通过以下清单字段分发主题皮肤、像素/矢量吉祥物与音效包。此类纯静态资产插件无代码执行面，构建时自动打入引用的资产文件，市场审阅自动判定为安全绿档：

| 字段 | 规则 |
|---|---|
| `fuyu.themes` | 最多 16 项，每项 `{ id, name, description?, file }`；`file` 为包内相对 `.json` 路径（复用 `ThemeFile` 格式，须含 `appearance` 对象，≤ 256 KB，禁止 `..`） |
| `fuyu.mascots` | 最多 8 项，每项 `{ id, name, kind: "pixel" \| "vector", file, sheet? }`；`pixel` 的 `file` 为 `.json`（≤ 64 KB）且可选 `sheet` 为 `.webp`/`.png`（≤ 4 MB）；`vector` 的 `file` 为无脚本 `.svg`（≤ 256 KB） |
| `fuyu.soundPacks` | 最多 8 项，每项 `{ id, name, description?, dir, events }`；`dir` 为包内相对目录，`events` 将语义事件名映射到 `dir` 下的 `.wav`/`.mp3`/`.ogg`/`.m4a` 文件（单文件 ≤ 4 MB） |

### 不在清单里的

| 东西 | 在哪 |
|---|---|
| 发布者、作者的签名公钥 | 市场的提交文件：要由市场核实，不能由包自己说了算 |
| 作者签名、哪个版本被审过、下载地址和哈希 | 市场索引，由市场 CI 生成 |
| 通用权限表 | 不设通用权限表：插件原则上和浮屿同权，仅极少数高风险动作（如 `approvals/v1` 裁决）通过 `fuyu.permissions` 显式门禁并由用户在插件详情单独授权 |
| 按系统带的可执行程序 | 不进包：在 `fuyu.binaries` 里声明下载地址和哈希，见[伴生程序和运行时](#伴生程序和运行时) |

## `.fuyu` 安装包

文件名是 `<作用域>-<名字>-<版本>.fuyu`（例如 `someone-fuyu-weather-1.2.0.fuyu`），内容是 zip。市场构建出来的、作者自己用 `fuyu-plugin pack` 打出来的都是这个格式。里面是：

```text
package.json          清单（构建时写入 nodeApis 和 builtWith）
dist/host.js          宿主部分：单个文件，跑在 Node 里，npm 依赖都打进去
dist/island.js        各窗口的界面部分
dist/settings.js
dist/config.schema.json
assets/               图标、截图、插件自己的图片和音效
README.md             市场详情页的说明（可以另有 README.zh-CN.md）
CHANGELOG.md          市场详情页的版本历史
LICENSE
fuyu-signature.json   签名，可选，见下文
```

- **不带 `node_modules`。** 依赖在构建时打进 `dist/`，浮屿不在用户电脑上跑 `npm install`。
- **界面部分不打进 React。** 所有插件共用浮屿提供的一份：`fuyu-plugin build` 把对 `react`、`react/jsx-runtime`、`fuyu-plugin/ui` 的引用改写成浮屿提供的转接模块。名单和改写方式见[命令行](cli.md#build)。样式由打包器打进 JS。
- **同样的文件永远打出逐字节相同的包**：文件按路径排序，时间戳固定，文本文件统一成 `\n` 换行。所以同一份源码在不同电脑上打出的包摘要相同。

### 包里不能有的

打包和安装时都会检查，有一条不满足就拒绝：

| 不能有的 | 说明 |
|---|---|
| `node_modules` | 任何一级目录叫这个名字都不行 |
| Node 原生扩展 | `.node` 文件 |
| 可执行程序和编译过的代码 | 按扩展名认 `.exe .dll .sys .scr .com .msi .so .dylib .bin .elf .app .appimage .deb .rpm .pkg .dmg .wasm .jar .class`；按文件头认 Windows、Linux、macOS 的可执行文件（PE、ELF、Mach-O）、WebAssembly、Java 的 class 和 jar |
| 符号链接、设备文件这类非普通文件 | |
| 不规矩的路径 | 绝对路径、盘符、`\`、`.`、`..`、空段、控制字符 |
| 重名的文件 | 只差大小写或 Unicode 写法的两个路径算重名，免得在不区分大小写的系统上互相覆盖 |
| 顶层没有 `package.json` | 或者它不是 JSON |
| 太大 | 包超过 20 MB；解压后超过 100 MB 或超过 5000 个文件 |
| 不支持的 zip | 加密的条目、zip64、分卷，除 stored 和 deflate 以外的压缩方式 |

### 签名

包里可以带一个 Ed25519 签名文件 `fuyu-signature.json`，包含两种签名角色：

- **市场签名（`market`）**：由浮屿市场构建出 `.fuyu` 后使用官方密钥签。
- **作者签名（`author`）**：手动分发的包可由作者用 `fuyu-plugin pack --sign` 或 `fuyu-plugin sign <文件.fuyu>` 签名（首次需先运行 `fuyu-plugin keygen` 生成密钥，旧版插件用过的作者签名密钥可以直接复用）。

签名签的是包的摘要（按每个文件的路径和内容算），所以加签不改变包的内容。上架市场时作者签的是**提交号**，不是包，见[市场规则](market-rules.md#作者签名)。签名命令见[命令行](cli.md#sign)。

#### 手动安装验签规则

检视或安装本地 `.fuyu` 文件时，浮屿都会用**钉扎的官方公钥**以及市场缓存索引里的 `authorKeys` / 本机已固定的作者公钥校验 `fuyu-signature.json`，按结果分四种状态：

| 包与签名情况 | 安装确认弹窗 | 安装结果与后续标记 |
|---|---|---|
| **官方包（`@fuyu/*`）且通过官方钉扎公钥校验**（`verified-market`） | 蓝框提示「已通过浮屿签名校验」并显示密钥 ID | 允许安装；安装后在插件页与详情标为「**已验签**」，详情列出 `浮屿签名 · <keyId>` |
| **官方包（`@fuyu/*`）缺少签名或验签失败** | 红框拦截提示「官方插件签名校验未通过，已拒绝安装」，**不提供确认按钮** | **一律拒绝安装**，后端返回错误码 `bad-official-signature`（防止冒充或篡改官方插件） |
| **第三方包通过市场签名或已知作者公钥校验**（`verified-market` / `verified-author`） | 蓝框提示已通过浮屿签名或作者签名校验并显示密钥 ID | 允许安装；若为作者签名且匹配市场 `authorKeys` 或本机已固定密钥（含旧密钥 `endorsedBy` 证明的新密钥），安装后固定该作者密钥；插件页与详情标为「**已验签**」 |
| **第三方包无签名（`missing`）或签名不匹配 / 密钥未知（`mismatch`）** | 黄框告警（未签名，或签名不匹配 / 内容可能被改过 / 密钥不在本机可信列表），确认按钮为「仍然安装」 | 用户确认信任作者后仍可安装（默认仍在受限进程运行）；结果持久化到 `market-state.json`，插件页与详情标为「**未验证**」，详情列出 `未验证（无签名）` 或 `未验证（签名不匹配）` |

- 仅在本机手工分发、且该插件从未上过市场时，收件方电脑尚未认识你的公钥，首次安装也会显示「未验证（签名不匹配）」或无签名提示；插件上架市场后，其公钥进入市场索引 `authorKeys`，或用户此前装过你的同名已签包并固定了密钥，后续手动发的作者签名包就会显示「已验签」。

## 三种装法

| 装法 | 作者要做什么 | 用户那边 |
|---|---|---|
| **从市场装** | 不用打包：提交并推送这个版本，把提交号交给市场，市场从源码构建出 `.fuyu`（见[发布](publish.md)） | 默认的方式。每个版本审过才上架，有冷静期和自动更新，撤销名单生效 |
| **手动装一个 `.fuyu` 文件** | `fuyu-plugin pack` 打出 `.fuyu`，自己发给别人 | 默认关，要在设置里打开一次；关着时双击 `.fuyu` 只说明怎么打开，不安装。见下文 |
| **从文件夹加载** | 不用打包 | 开发模式，单独的开关；可以用实验接口 |

手动安装绕过了市场构建与冷静期，只剩包内签名校验和安装时那一次确认。所以：

- 安装确认按[手动安装验签规则](#手动安装验签规则)区分官方拒装、已验签与未验证，并显示包的 SHA-256；它和市场里的插件一样，安装确认里列出「它会做什么」，包括按 `inject` 和 `permissions` 写的「能看到」「能替你操作」（见[发布](publish.md#用户那边会看到什么)）。
- 验签通过的手动包在插件页标「已验签」，未签名或验签失败的第三方包一直带「未验证」标记（详情里列出具体签名状态）；所有手动安装的包都不会自动更新。
- 撤销名单对它同样生效（按名字和版本）。
- 它在一个受限的插件进程里运行，见下面。

适合内部工具、还没上架或不想上架的插件。

### 手动安装的插件受限运行

从市场装的、从文件夹加载的插件在文件和运行程序上和浮屿同权；联网只放行 `fuyu.network` 声明的域名（官方插件不受这条限制）。手动装的 `.fuyu` 没人审过，浮屿把它放进另一个插件进程，用 Node 的权限开关真的拦住：

| | 受限进程里 |
|---|---|
| 文件 | 只能读自己的包和数据目录（`ctx.dataDir`），只能写数据目录 |
| 运行程序、worker、原生扩展、WASI | 被拦下，插件页的访问记录里写明「被拦下了」 |
| 联网 | 只能访问 `fuyu.network` 声明的域名，其余拒绝（经网关，不能直连、不能监听端口），照样记进访问记录 |
| 调浮屿和别的插件的服务、界面调宿主部分、命令和快捷键 | 除下一行的敏感服务外照常，经主插件进程转过去 |
| 敏感服务：AI 会话内容和控制（`agents.transcript/v1`、`agents.control/v1`）、审批、账号和密钥、截屏、模拟输入、桌面操控、窗口管理、读选中文字、系统通知、文件拖出、生物识别、调 MCP、鼠标监听、手机授权、岛上的状态行 | 调用和订阅事件都报错误码 `forbidden`；`ctx.services.get` 本身不报错，插件照样起得来。完整名单是 `packages/plugin-base/src/host/tiers.mjs` 的 `RESTRICTED_BLOCKED_SERVICES` |
| 界面（`fuyu.client`、插件窗口里的界面、`slotPoints`） | 不加载：用户点「信任它」之后浮屿才下发界面文件，之前岛上、桌面、设置里和插件窗口里都看不到；清单和安装确认照常检查 |
| `provides`、`replaces` | 不生效：受限的插件还不能给别人提供服务、替换内置功能 |
| `ctx.secrets`、`ctx.windows`、`ctx.island`、`ctx.settings`、`ctx.activities`、`ctx.mcp` | 不给，调用时报错误码 `restricted` |

- 写插件时按受限进程里也能跑来写：数据放 `ctx.dataDir`，用到上面不给的接口时先判断、给一句说明，别让整个插件起不来。
- 插件页上它带「受限运行」标记。用户在插件详情里点「信任它」、在浮屿弹出的系统确认框里再确认一次，它就回到主插件进程，界面随即加载；文件和运行程序上和浮屿同权，联网仍只放行声明的域名；「取消信任」再放回来。信任没有审核兜底，只信自己认识的作者。
- 开发时用 `npm run dev` 从文件夹加载，跑在主插件进程里，界面照常加载，看不到这些限制。想看受限时的样子，用 `fuyu-plugin pack` 打出 `.fuyu` 手动装一次。

## 跨平台与 macOS 差异

浮屿的插件平台在 Windows 与 macOS 上使用同一套清单、宿主协议、服务和插槽，大多数只用到通用服务（待办、日历、AI 问答、定时、界面插槽）的插件不用写平台分支。用到系统快捷键、外部程序、桌面控制、通知或平台专有能力的插件，开发时注意下面这些差异（各功能的最新状态以 [platforms.md](../architecture/platforms.md) 为准）：

### 目标平台与打包

- **系统与架构**：浮屿 macOS 正式版要求 **macOS 15 及以上**且仅发布 **Apple 芯片**（`aarch64-apple-darwin`）。只在单个系统可用的插件应在 `fuyu.platforms` 明确声明 `["windows"]` 或 `["macos"]`；声明了 `fuyu.binaries` 时提供 `darwin-arm64` 目标（供自编 Intel Mac 使用可另附 `darwin-x64`）。
- **包内禁令**：`.fuyu` 包按扩展名与文件头（PE / ELF / Mach-O）统一拒绝可执行文件和原生扩展，`.app`、`.dylib`、`.dmg`、`.node` 都不能打进包。

### 宿主进程、目录与 `PATH`

- **进程看管**：Windows 用作业对象（Job Object），macOS 将 Node 宿主放进独立进程组，浮屿退出或宿主重启时以 `killpg` 整组结束子进程。
- **图形启动的 `PATH`**：macOS 上从「访达 / 应用程序」直接打开 `Fuyu.app` 时，环境变量 `PATH` 默认只有 `/usr/bin:/bin:/usr/sbin:/sbin`，不包含 `/opt/homebrew/bin`、`/usr/local/bin` 或 nvm / fnm 等目录。插件宿主代码若通过 `node:child_process` 调用本机命令行工具（如 `git`、`gh`），不要假定它们在默认 `PATH` 里；优先用 `fuyu.binaries`（`ctx.process`），或显式补充常见安装路径。（`mcp.client/v1` 拉起 stdio MCP 服务器时宿主已自动补齐登录 shell 的 `PATH`。）
- **数据目录与命令行**：默认用户家目录为 `~/.fuyu`（插件在 `~/.fuyu/plugins-v3/`），应用数据目录（WebView 存储、日志等）在 `~/Library/Application Support/com.tixxin.fuyu`；隔离数据调试的启动命令见[调试插件](debugging.md#用单独一份数据开发)。随安装包分发的 `fuyu` 独立命令行在 `Fuyu.app/Contents/MacOS/fuyu-cli`（Windows 在安装目录的 `bin\fuyu.exe`）。

### 快捷键与前台应用识别

- **全局快捷键（`fuyu.commands[].keybinding`）**：macOS 走 Carbon `RegisterEventHotKey`（`global-hotkey`），无需系统权限，也不劫持系统组合键；**不支持 `F21`–`F24`**。设计默认快捷键时避开 macOS 系统组合键（例如 `Ctrl+Alt+Space` 会和切换输入法冲突，内置统一搜索在 Mac 上使用 `⌃⌥⌘Space`）。
- **插槽内快捷键（`ctx.keys`）**：组合键里的 `Mod` 在 macOS 上自动对应 `⌘`（Command），在 Windows 上对应 `Ctrl`。
- **前台应用标识**：`fuyu.commands[].when.app` 与 `system-context/v1` 的 `app.id` 在 macOS 上是应用包名（如 `Safari.app`），在 Windows 上是可执行文件名（如 `chrome.exe`），做应用条件过滤时两个平台都要写上。

### 服务与能力在 macOS 上的差异

| 能力 / 服务 | macOS 行为与系统权限 | 对比 Windows / 开发建议 |
|---|---|---|
| `secrets/v1`、`accounts/v1` | 凭据保存在 macOS 登录钥匙串 | Windows 保存在凭据管理器；已公证正式版跨版本保留钥匙串授权 |
| `clipboard/v1`（`pasteText`）、`selection/v1`、`input/v1`、`computer-control/v1`、`commands[].captureSelection` | 需要系统**辅助功能**权限；未授权时 `permissions().osReady` 为 `false`，调用回 `not-ready` / `NO_PERMISSION`。`computer-control/v1` 走 `AXUIElement`（Electron 窗口自动开启 `AXManualAccessibility`），`input/v1` 的 `meta` 对应 `⌘` | Windows 无需额外系统权限（`computer-control/v1` 与 `selection/v1` 走 UI Automation，目标为管理员窗口时粘贴受限）；插件应先检查 `permissions()` 并提示用户去「设置 → 通用 → 系统权限」开启 |
| `capture/v1`、`ocr/v1` | `capture/v1` 走 ScreenCaptureKit，需要**屏幕录制**权限（首次授权后需重启浮屿生效）；`ocr/v1` 走 Apple Vision，原生同时识别简繁中文、英文和日文（首次加载模型会慢几秒） | Windows 截屏无需单独系统权限，OCR 走系统自带引擎；调用 `capture/v1` 前检查 `permissions().osReady` |
| `biometrics/v1` | 支持（0.3.18-beta.4 起）：走 `LocalAuthentication`（Touch ID / Face ID / Optic ID，默认允许系统登录密码回退，无需额外系统权限） | **Windows 暂不支持**（`available()` 返回 `false`，`authenticate()` 返回 `unavailable`）；调用前务必先查 `available()` 并做降级 |
| `system-control/v1` | `setBrightness` 仅支持内建屏（私有 DisplayServices，不支持外接屏 DDC/CI，无内建屏时只读）；`radios()` / `setRadio()` 读写蓝牙需要**蓝牙**权限（未授权时蓝牙为 `null`），Wi-Fi 走 `networksetup`；`power` 支持锁屏、睡眠与关屏 | Windows 亮度支持笔记本内建屏（WMI）与开启 DDC/CI 的外接显示器，无线电控制需系统允许应用控制无线电；读不到亮度或无线状态时妥善处理 `null` |
| `media/v1` | 通过内置 `MediaRemoteAdapter.framework`（私有接口）读取和控制播放，失败时降级为 AppleScript（仅 Apple Music / Spotify，首次需要**自动化**权限）；不支持多播放器切换与系统音频峰值 | Windows 走 SMTC；不要假定 `sessions()` 总能返回多个播放器 |
| `notifications/v1`、`messages/v1.notify`（关岛后的系统通知） | 走 `UNUserNotificationCenter`，需要运行在 `.app` 包内且开启了浮屿的系统通知权限；未打包的开发二进制调用时 `shown` 为 `false` | Windows 走 WinRT Toast；`shown === false` 时视为未弹出并准备备用提示 |
| `fuyu.fileHandlers` | `Info.plist` 声明了通配文档类型（`public.data`、`Alternate`），访达「打开方式」默认列出浮屿，无设置开关；**不做 macOS 服务菜单**，也不能按插件动态增减关联 | Windows 由用户在设置里手动开启总开关，按插件动态写入 HKCU 注册表并提供右键「用浮屿处理…」，详见[文件处理器](file-handlers.md) |
| `ctx.windows` | 坐标直接使用 macOS 全局逻辑点；`nonActivating` / `aboveFullscreen` 转为非激活 `NSPanel`（支持跨 Space 与全屏上浮）；`layer: "desktop"` 置于 `kCGDesktopWindowLevel + 1`（不进 Mission Control、不抢焦点） | 跨屏或光标附近定位统一优先传 `displayId` / `anchor`，不要自行按缩放换算物理像素，详见[服务、接缝与插槽参考](services-and-slots.md#十一独立窗口ctxwindows) |

### 窗口引擎差异

- macOS 使用系统自带的 `WKWebView`（WebKit），Windows 使用 `WebView2`（Chromium）。
- 界面 CSS 用到 `mask` 等特性时同时写 `-webkit-mask-*` 前缀；颜色统一使用 `--fuyu-plugin-*` 变量与 `light-dark()`，不要依赖 `@media (prefers-color-scheme)`。
- macOS 的系统「文本大小」不会缩放 `WKWebView` 整页，但开发时仍应在窄面板和不同缩放屏下检查文字溢出。
