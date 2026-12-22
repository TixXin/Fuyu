# 报错编号

`fuyu-plugin` 报的每一条错误和告警末尾都有一个方括号里的编号，例如：

```text
error: engines.fuyu: ">=0.4.0" leaves out Fuyu 0.3.16, the newest Fuyu this fuyu-plugin knows, … [engines]
  fix: Lower engines.fuyu so the newest Fuyu fits: …
  docs: https://tixxin.github.io/Fuyu/errors#engines
```

同一个编号第一次出现时下面跟两行：`fix:` 是英文的标准修法，`docs:` 指向本页那个编号的一节。`check --json` 里每条也带 `code`、`fix`、`docs` 三个字段。下面按编号来源分节，每节说什么时候报、怎么改。改不明白就把整条输出连同编号交给 AI，`AGENTS.md` 里的受管区块会让它来查这一页（见[命令行](cli.md#agentsmd-里的受管区块)）。

## 编号的规则

- 编号是小写英文单词，用 `-` 连接。发布过的编号不改名、不换含义、不复用；不再报的编号留在本页注明从哪一版起不报。
- 由某一类检查统一发出的，加前缀和冒号：`review:` 是审核分析器（冒号后是审核项），`listing:` 是上架信息，`icon:`、`shots:`、`preview:`、`publish:` 是对应的命令。没有前缀的来自清单校验、构建和 `check` 自己的检查。
- 本页每个编号一节，小节标题就是编号；链接是 `errors#<编号>`，编号里的冒号去掉，例如 `review:network` 是 `errors#reviewnetwork`。
- 别处给出的编号（比如插件没在运行时浮屿给的诊断原因）也用这套写法，不和本页已有的重名；要写长一点的说明，放在本页末尾单独一节，小节标题同样是编号。

## 清单（package.json）

### `required`

缺了必填的字段：`name`、`version`、`license`、`repository`、`engines.fuyu`、`fuyu`、`fuyu.displayName`、`fuyu.description`、`fuyu.icon`、`fuyu.categories`，或某个字段要求的子项（命令的 `id`、本地化文字里的 `zh-CN` 或 `en`）。照报出的路径补上，每个字段的写法见[清单和安装包](package.md)。

### `type`

字段的值类型不对：该是文字的写成了别的，该是列表的写成了文字，或 `package.json` 根本不是一个 JSON 对象。照报错里说的类型改。

### `unknown`

不认识的字段，浮屿会忽略它（告警）。多半是拼错了，对照[清单和安装包](package.md)改名，或者删掉。

### `localized`

要中英两种文字的地方写成了一段字符串。写成 `{ "zh-CN": "…", "en": "…" }`。

### `empty`

`fuyu.activation` 是空列表。至少写一个条件，或者整个删掉，让插件随浮屿启动。

### `duplicate`

同一项写了两次：列表里重复的条目（告警），重复的命令 `id`，重复的启动条件，或两个入口构建到同一个产物。删掉重复的，或给它换个名字。

### `too-many`

`fuyu.screenshots` 超过 6 张。留最能说明问题的 6 张。

### `path`

路径不合规：要相对插件文件夹、用 `/`、不带 `..`、不以 `/` 或盘符开头，并且是报错里说的扩展名（图标 `.png` / `.svg`，截图 `.png` / `.jpg` / `.webp`，入口 `.js` / `.mjs`，配置表单 `.json`）。`files` 里的路径同样要在插件文件夹里面。

### `semver`

`version`（或构建写的 `builtWith`）不是语义化版本。写成 `1.2.0` 这样的三段，前面不带 `v`。

### `range`

`engines.fuyu` 或 `fuyu.requires` 里的版本范围写不对。写成 `>=0.3.11` 这样的 semver 范围。

### `engine`

安装或加载时报：这个版本的插件要的浮屿版本（`engines.fuyu`）不包括正在用的浮屿。用户升级浮屿，或装一个 `engines.fuyu` 包括当前浮屿的插件版本；作者见下面的 [`engines`](#engines)。

### `name`

包名不合规。写成 `@作用域/名字`，只用小写字母、数字、`-`、`.`、`_`，两段都不以 `.` 结尾、不超过 127 个字符（浮屿用包名建数据文件夹）；`fuyu.requires` 里的插件名也是这个格式。

### `name-unscoped`

包名没有作用域。写成 `@<仓库所有者>/<名字>`，作用域就是 GitHub 用户名或组织名的小写。

### `name-reserved`

`@fuyu/` 留给官方插件，宿主表面作用域（`@settings/`、`@island/`、`@plugin-window/`、`@desktop/`、`@side-dock/`、`@clipboard/`、`@tray-menu/`、`@builtin/`）留给浮屿主体。换成自己的作用域，也就是仓库所有者。

### `name-owner`

作用域和 `repository` 的所有者对不上。把作用域改成仓库所有者，或把 `repository` 改成自己的仓库，见[发布](publish.md)。

### `repository`

`repository` 认不出是哪个仓库。写成 `"github:<所有者>/<名字>"`。

### `license`

写了 `UNLICENSED`。插件必须开源，写一个 SPDX 许可证，例如 `MIT`。

### `module`

`type` 不是 `"module"`。在 `package.json` 里写 `"type": "module"`。

### `manifest`

`fuyu.manifest` 不是 `1`。写 `"manifest": 1`。

### `experimental`

用了实验接口（插槽、服务或界面模块），但没写进 `fuyu.experimental`；或者加了 `--market`，而 `fuyu.experimental` 不为空。开发时把用到的名字写进 `fuyu.experimental` 就能试；市场不收用实验接口的插件，上架前换成稳定的接口。哪些是实验接口见[服务、接缝与插槽](services-and-slots.md)。

### `service-scope`

`fuyu.provides` 里的服务不在插件自己的作用域下。`@someone/fuyu-weather` 提供的服务要叫 `someone.weather/v1` 这样；要替换浮屿内置的服务，写进 `fuyu.replaces`，名字不变。

### `self-dependency`

`fuyu.requires` 或 `fuyu.enhances` 里写了本插件自己的包名。从依赖表里去掉自身包名。

### `cyclic-dependency`

`fuyu.requires` 或 `fuyu.enhances` 与目标插件形成了循环依赖（例如 `A -> B -> A`），会导致硬依赖永远停在等待状态。拆开循环依赖，使基座与下游插件保持单向无环。

### `slot-point-name`

`fuyu.slotPoints` 里的插槽点名称格式不对。写成 `<作用域>.<名称>/v<版本>`，例如 `alice.cards/v1`。

### `slot-point-scope`

`fuyu.slotPoints` 里声明的插槽点不在本插件自己的作用域下。第三方插件只能定义 `<自己作用域>.<名称>/v<版本>`；无作用域的既有老插槽名（如 `desktop.widget/v1`）仅限授予表内的官方基座插件声明。

### `slot-point-limit`

单个插件最多在 `fuyu.slotPoints` 中声明 16 个插槽点。合并同类插槽或删除不用的条目。

### `slot-point-surface`

`fuyu.slotPoints.<插槽>.surface` 缺失或不在允许的表面列表中。请设为 `"island"`、`"desktop"`、`"settings"`、`"plugin-window"`、`"side-dock"` 或 `"clipboard"` 之一。

### `slot-point-accepts`

`fuyu.slotPoints.<插槽>.accepts` 必须是非空数组，元素只能是 `"view"` 和/或 `"react"`。

### `slot-point-schema`

`fuyu.slotPoints.<插槽>.meta` 使用了不支持的 JSON Schema 关键字，或超出嵌套深度（6 层）与体积上限（16 KB）。

### `slot-point-props`

`fuyu.slotPoints.<插槽>.props` 白名单不合规：最多列出 32 个合法属性标识符，且禁止 `__proto__`、`constructor`、`prototype`。

### `slot-point-permission`

`fuyu.slotPoints.<插槽>.permission` 填写了未知权限名（只能是 `null` 或浮屿已知权限），或者贡献方插件使用了带 `permission` 要求的动态插槽却未在自身 `fuyu.permissions` 中声明该权限。

### `extension-point-name`

`fuyu.extensionPoints` 里的扩展点名称格式不对。写成 `<作用域>.<名称>/v<版本>`，例如 `alice.sinks/v1`。

### `extension-point-scope`

`fuyu.extensionPoints` 里声明的扩展点不在插件自己的作用域下。第三方插件只能定义 `<自己作用域>.<名称>/v<版本>`，或在 `fuyu.replaces` 中接管对应内置点。

### `extension-point-schema`

`fuyu.extensionPoints.<点>.schema` 使用了不支持的 JSON Schema 关键字，或超出嵌套深度（6 层）与体积上限（16 KB）。仅支持 `type`、`properties`、`required`、`items`、`enum`、`const`、`minLength`、`maxLength`、`minimum`、`maximum`、`minItems`、`maxItems`、`additionalProperties` 和 `description`。

### `extension-point-limit`

单个插件最多在 `fuyu.extensionPoints` 中声明 16 个扩展点。请合并同类扩展点或删掉不用的条目。

### `contributes-point`

`fuyu.contributes` 的目标扩展点名格式不对。目标名须符合 `<名称>/v<版本>`（例如 `alice.sinks/v1` 或 `translator.engines/v1`）。

### `contributes-entry`

`fuyu.contributes` 下的贡献项不合规：每个扩展点对应 1–32 项合法 JSON 值、整个 `fuyu.contributes` 序列化后不超过 64 KB，且若目标扩展点声明了 `schema` 须满足其校验。

### `activation`

`fuyu.activation` 里有认不出的条件。只能写 `startup`、`service:<名字>/v<n>`、`command:<id>`、`window:<窗口>`、`schedule:<n>m` 或 `schedule:<n>h`（最多 24 小时），以及实验中的 `event:<服务>/v<n>#<事件>`、`uri:<路径>`（或 `uri:*`）、`cron:<分> <时> <日> <月> <周>`、`extends:<名字>/v<n>`，选法见[清单和安装包](package.md)。

### `activation-service`

`service:` 条件里的服务不是这个插件提供的，没人会来要它。把服务写进 `fuyu.provides`（或 `fuyu.replaces`），或者删掉这个条件。

### `activation-command`

`command:` 条件里的命令不在 `fuyu.commands` 里。补上命令，或者删掉条件。

### `activation-window`

`window:` 条件里的窗口插件没有对应的 `fuyu.client` 入口（告警）：那个窗口一连上浮屿插件就启动。给那个窗口写个入口，或者删掉条件。

### `activation-startup`

`startup` 已经让插件随浮屿启动，其余条件不起作用（告警）。留 `startup`，或者留其余条件。

### `activation-event`

`event:<服务>#<事件>` 条件里的服务没写进 `fuyu.inject`（告警）：事件能把插件叫起来，但启动后它订阅不到这个服务。把服务加进 `fuyu.inject.required` 或 `fuyu.inject.optional`。

### `activation-uri`

写了 `uri:` 条件，但 `fuyu.inject` 里没有 `uri`（告警）：深链能把插件叫起来，插件却收不到这条链接。在 `inject` 里要 `uri`，并用 `ctx.uri.onOpen` 接链接。

### `activation-extends`

`extends:` 写的是插件自己提供的服务。自己提供的服务被调用时启动，写 `service:<名字>`；`extends:` 是给往别人的服务里添东西的插件用的。

### `idle-unload`

`fuyu.idleUnload` 写得不对：要写 `"<n>m"` 或 `"<n>h"`，5 分钟到 24 小时，比如 `"15m"`。

### `idle-unload-startup`

插件随浮屿启动（没写 `activation`，或写了 `startup`），这样的插件永远不卸载，`idleUnload` 不起作用（告警）。给它写不含 `startup` 的启动条件，或者删掉 `idleUnload`。

### `file-handler-command`

`fuyu.fileHandlers[].command` 不是本插件 `fuyu.commands` 里的命令，或者那条命令的 `mode` 是 `view`。文件处理器会带着 `args: { files, source }` 调用这条命令，所以它要是一条会运行的命令（`mode` 不写或写 `run`）。

### `file-handler-extension`

`fuyu.fileHandlers[].extensions` 要写 1 到 32 个扩展名，小写、不带点，只含字母、数字、`_`、`-`，例如 `"png"`。写成 `".png"`、`"PNG"`、空列表或超过 32 个都会报这个编号。

### `file-handler-dangerous`

`extensions` 里有程序或脚本类的扩展名（`exe`、`bat`、`cmd`、`ps1`、`lnk`、`msi`、`dll`、`sh` 等）。这类文件一被「处理」就可能执行代码，浮屿不让插件登记它们，从清单里删掉。

### `asset-limit`

声明式静态资产条目超过了每插件数量上限：`fuyu.themes` 最多 16 个，`fuyu.mascots` 最多 8 个，`fuyu.soundPacks` 最多 8 个。

### `asset-id`

`fuyu.themes`、`fuyu.mascots` 或 `fuyu.soundPacks` 中的 `id` 格式不合规：需为 1–64 个小写字母、数字、`.` 或 `-`，并以字母或数字开头。

### `asset-size`

声明的静态资产文件为空或超过单文件大小上限（主题 JSON / 矢量吉祥物 SVG ≤ 256 KB，像素吉祥物 `pet.json` ≤ 64 KB，精灵图与音频文件 ≤ 4 MB）。

### `asset-content`

声明的静态资产内容无效或不安全：主题 JSON 须为包含 `appearance` 对象的合法 JSON，像素吉祥物清单须为合法 JSON 对象，矢量吉祥物 SVG 不得包含 `<script>`、`javascript:` 或内联事件处理器（`on*=`）。

### `sound-event`

`fuyu.soundPacks[].events` 包含未知的语义音效事件名。只支持 `start`、`complete`、`error`、`approval`、`question`、`ack`、`compact`、`idle`、`quotaLow`、`quotaReset`、`notify`、`warning`。

### `command-view-missing`

`fuyu.commands` 里有 `mode: "view"` 的命令，宿主代码却没有 `ctx.commands.view("<命令 id>", …)`（告警）：快速面板里打开它只会显示出错。补上 `ctx.commands.view`，或去掉这条命令的 `mode: "view"`。命令 id 用变量传的时候 `check` 认不出，不报这条。

### `command-view-mode`

宿主代码给某条命令提供了视图（`ctx.commands.view("<命令 id>", …)`），`fuyu.commands` 里却没有这条命令，或者它没写 `mode: "view"`（告警）：快速面板不会打开这个视图。给命令加上 `mode: "view"`，或删掉这次调用。视图协议见 [命令的声明式视图](../architecture/plugins/command-views.md)。

### `command-payload-type`

`fuyu.commands[].accepts` 或 `fuyu.commands[].produces` 中包含了无效的语义载荷类型。只允许内核定义的 7 种基础类型（`text/plain`、`text/markdown`、`url`、`file`、`files`、`image`、`json`）或自定义结构化子类型 `json/<schema>`（如 `json/invoice-v1`，最多 8 项）。

### `binary-name`

`fuyu.binaries` 里的名字不合规：要 1–32 个小写字母、数字或 `-`，字母开头，也不能和运行时同名（`python`）。`ctx.process.run` 就用这个名字。

### `binary-source`

`fuyu.binaries.<名字>.source` 不是 `https://github.com/<所有者>/<仓库>/releases/download/<标签>/`（以 `/` 结尾），或者仓库不是 `package.json` 的 `repository` 那一个。二进制只能来自插件自己仓库的 Release，别人发布的程序（比如 FFmpeg）由插件仓库的工作流按固定哈希取来、带上来源证明再发一份。见 [伴生二进制](../architecture/plugins/companion-binaries.md)。

### `binary-target`

`targets` 是空的，或者键不是 `win32-x64`、`win32-arm64`、`darwin-arm64`、`darwin-x64`、`linux-x64`、`linux-arm64` 之一。

### `binary-sha256`

`sha256` 不是 64 位小写十六进制。写下载下来的那个文件（压缩包就是压缩包）的哈希：`shasum -a 256 <文件>`。

### `binary-path`

`file` 要是 Release 里的一个文件名，不能带 `/`；它是 `.zip`、`.tar.gz`、`.tgz` 时必须写 `path`（程序在包里的相对路径），不是压缩包时不能写 `path`；`path` 不能是绝对路径、带 `..` 或 `\`。

### `binary-platform`

`fuyu.platforms` 列了某个系统，某个二进制却没有这个系统的任何一项（告警）：插件在那里装得上，`ctx.process.run` 会报 `binary-unsupported`。补上那个系统的文件，或从 `platforms` 里去掉。

### `runtime`

`fuyu.runtimes` 里有不认识的运行时（现在只有 `python`），或 `version` 写法不对：写 `">=3.11"`、`"==3.12"`、`"~=3.12"` 或 `"3.12"`。

### `runtime-requirements`

`fuyu.runtimes.python.requirements` 的路径不规矩、文件不在插件文件夹里，或者里面有依赖没用 `==` 钉版本、没带 `--hash=sha256:…`、不是来自包索引（git、网址、本地路径都不收）。用 `uv pip compile --generate-hashes requirements.in -o requirements.txt` 生成。

### `node-modules`

打包时文件里有 `node_modules`。依赖由构建打进 `dist/`，`files` 里别列 `node_modules`。

### `native`

打包时有 Node 原生扩展（`.node`）。包里不能带原生扩展：换成纯 JavaScript 的库，或用浮屿的服务。

### `executable`

打包时有可执行程序或编译过的代码（`.exe`、`.dll`、`.so`、`.dylib`、`.wasm`、`.jar` 等）。从 `files` 里拿掉，包里不能带这类文件。

### `package`

构建过了，但产物装不进 `.fuyu` 安装包，`fuyu-plugin pack` 会同样失败：包超过 20 MB（解压后 100 MB、5000 个文件），或文件名带 `\`、控制字符这类在另一个系统上放不下的写法。报错里写了是哪个文件或哪一条上限：压小或拿掉大文件（图标、截图、音频最常见），给文件改名。

## 构建

### `missing`

找不到文件：插件文件夹里没有 `package.json`，或 `files` 里列的路径不存在。把文件补上，或改对路径。

### `json`

`package.json` 不是合法的 JSON。按报错里的位置找缺的逗号、引号或括号。

### `build`

构建在这里停下了。看它下面列出的那几条，逐条改。

### `esbuild`

打包器 esbuild 处理不了的代码：语法错误、找不到导入的模块、写法不支持等。按显示的文件和行号改；找不到模块的，先 `npm install`，再查名字拼写。

### `output`

`fuyu.host` 或 `fuyu.client` 里的入口没指向 `dist/`。写成 `"dist/host.js"` 这样，构建从 `src/` 里同名的源码生成它，见[命令行](cli.md#源码怎么放)。

### `source`

入口找不到源码，或一个产物对应了不止一份源码，或 `fuyu.config` 指的表单文件不存在。`dist/x.js` 的源码是 `src/x.ts`、`.tsx`、`.mts`、`.js`、`.jsx`、`.mjs` 里的一个，只留一份。

### `symlink`

`files` 里有符号链接。包里只放普通文件，换成文件本身。

### `special`

`files` 里列的既不是普通文件也不是文件夹（设备文件、管道等）。只列普通文件和文件夹。

### `skipped`

`files` 里列的文件夹带着 `.git` 或 `node_modules`，构建跳过了它们（告警）。不用处理；插件确实要用的东西挪出这两个文件夹。

### `pattern`

`files` 里写了通配符。`files` 只认文件名和文件夹名，逐个写出来。

### `node-apis`

源码的 `package.json` 里写了 `fuyu.nodeApis`（告警）。这个字段由构建按代码实际用到的 Node 模块写进产物，删掉源码里的。

### `undeclared-domain`

代码里访问的域名不在 `fuyu.network` 里（告警）。把域名加进 `fuyu.network`，或者去掉这个请求；请求放在宿主部分用 `fetch` 发，见[服务、接缝与插槽](services-and-slots.md)。

### `undeclared-slot`

代码往一个插槽里加了东西，插槽却不在 `fuyu.slots` 里（告警）。把插槽名加进 `fuyu.slots`。

### `undeclared-window`

代码往一个窗口里加了东西，窗口却不在 `fuyu.client` 里（告警）。给那个窗口写入口，或者去掉这段代码。

### `undeclared-seam`

代码里通过 `ctx.inject` 用到了内置扩展点（如 `search.sources`、`translator.engines`、`clipboard.actions`、`screenshot.actions` 等），`package.json` 的 `fuyu.inject` 却没声明（告警）。内置扩展点只在主插件宿主提供；未声明时插件会先在 Worker 池启动再迁移重启。按提示把扩展点名加进 `package.json` 的 `fuyu.inject.optional`（功能关着时插件仍启动）或 `fuyu.inject.required`。

### `css-global-selector`

插件的 CSS 里写了 `:root`、`html` 或 `body`（告警）。从 0.3.17-beta.6 起浮屿把插件的 CSS 限定在它自己的插槽、弹层和窗口里（构建时给每条选择器加上 `[data-plugin="<包名>"]`），这几个选择器只指向插件自己的插槽，改不了页面背景、字体这些整页的样式。给自己最外层的元素起个类名，把样式写在它上面。见[服务、接缝与插槽](services-and-slots.md)「插件 CSS 的作用域」。

## check 自己的检查

### `engines`

`engines.fuyu` 连这个 `fuyu-plugin` 知道的最新浮屿都不包括，这样的版本上架后用最新浮屿的人装不上。改成脚手架写的范围（现在是 `>=0.3.11`），或用到的接口都已具备的最早那一版；如果新的浮屿已经发了，先升级 `fuyu-plugin`。

### `engines-too-low`

插件用到的接口比 `engines.fuyu` 的下限新：必需注入的服务或 `ctx` 成员、`fuyu.slots` 里的插槽、窗口代码导入的共享模块（如 `fuyu-plugin/ui`），有一项是在下限之后的浮屿才有的，下限那一版装上以后插件会一直「等待」或加载失败。把下限改成报错里写的版本（各接口从哪版起有，见[服务、接缝与插槽](services-and-slots.md#各接口从哪版浮屿开始有)）；注入的服务和 `ctx` 成员也可以挪进 `fuyu.inject.optional`，代码里用前判断它在不在，这样老版本上插件照常运行，只是没有这项功能。下限低于 0.3.11 的不算：0.3.11 之前的浮屿装不了第 3 版插件。

### `deprecated`

插件用到的接口已经弃用（告警）。报错里写了从哪版起弃用、换成什么；趁它还在，照着换掉。

### `bad-key-combo`

`ctx.keys.bind` 的第一个参数读不出是哪个键。写成用 `+` 连起来的键，例如 `"Mod+K"`、`"Shift+Enter"`、`"Alt+ArrowUp"`、`"F2"`；`Mod` 在 macOS 上是 ⌘，别处是 Ctrl。

### `reserved-key`

`ctx.keys.bind` 用了岛自己的键：`Escape`、`Tab`、`Shift+Tab`、`Mod+,`、`Ctrl+Tab`、`Ctrl+Shift+Tab` 和 `Alt+数字`。换一个键；运行时绑这些键会抛出 `reserved`。

### `unknown-slot`

`fuyu.slots` 里的插槽不存在。从[服务、接缝与插槽](services-and-slots.md)的插槽表里挑，注意拼写和末尾的 `/v1`。编出来的插槽名会让插件加载失败。

### `builtin-only-slot`

`island.alert/v1`、`island.notice/v1`、`island.line/v1`、`island.side/v1` 已标为过渡期弃用且仅限内置功能使用，第三方插件不会在岛上渲染。请从 `fuyu.slots` 移除，改用声明式公开服务 `island.surface/v1`（`setLine` / `setGlow` / `setProgress` / `setHoverCard` / `setHold` / `requestReveal` / `showBanner` / `flashWings` / `requestPage` / `setStatus`）。

### `service-name`

`fuyu.inject`、`fuyu.provides` 或 `fuyu.replaces` 里的名字不像服务名。服务写成 `<名字>/v<版本>`，例如 `timers/v1`；`ctx` 成员（`clients`、`http`、`island` 等）按报错里列出的名字写。

### `not-experimental`

`fuyu.experimental` 里的接口已经转正（告警）。从 `fuyu.experimental` 删掉它：列表不为空，市场就不收。

### `accounts-network`

用了 `accounts/v1` 却没写 `fuyu.network`（告警）。`accounts/v1` 只登录、只发请求到 `fuyu.network` 里的域名，把服务商的登录、换令牌和 API 的域名都写进去。

### `permission-requires`

`fuyu.permissions` 声明了高风险写权限（`"approvals:decide"`、`"approvals:submit"` 或 `"system:audio"` / `"system:display"` / `"system:power"` / `"system:apps"`），但没同时声明对应的读权限（`"approvals:read"` 或 `"system:read"`）。补齐对应的读权限即可。

### `non-replaceable`

`fuyu.replaces` 写了不可被第三方替换的安全核心服务（如 `"agents.control/v1"`、`"agents.transcript/v1"`、`"approvals/v1"`、`"pointer-monitor/v1"`、`"sound/v1"`、`"system-control/v1"` 等）。从 `fuyu.replaces` 中移除它。

### `approvals-inject`

源码用到了 `approvalsV1` / `"approvals/v1"`，但 `fuyu.inject` 里没声明。把 `"approvals/v1"` 加进 `fuyu.inject.required` 或 `fuyu.inject.optional`。

### `approvals-permission`

注入或使用了 `approvals/v1`，但 `fuyu.permissions` 没声明 `"approvals:read"`。把 `"approvals:read"` 写进 `fuyu.permissions`。

### `approvals-decide-permission`

源码在使用 `approvals/v1` 的同时调用了 `decide()`，但 `fuyu.permissions` 没声明 `"approvals:decide"`（告警）。若插件需要代为裁决审批，把 `"approvals:decide"`（与 `"approvals:read"` 一起）写进 `fuyu.permissions`。


### `approvals-submit-permission`

源码在使用 `approvals/v1` 的同时调用了 `submit()`，但 `fuyu.permissions` 没声明 `"approvals:submit"`（告警）。若插件要替没有审批钩子的代理在岛上弹审批卡片，把 `"approvals:submit"`（与 `"approvals:read"` 一起）写进 `fuyu.permissions`。

### `system-control-inject`

源码用到了 `systemControlV1` / `"system-control/v1"`，但 `fuyu.inject` 里没声明。把 `"system-control/v1"` 加进 `fuyu.inject.required` 或 `fuyu.inject.optional`。

### `system-control-permission`

注入或使用了 `system-control/v1`，但 `fuyu.permissions` 没声明 `"system:read"`。把 `"system:read"` 写进 `fuyu.permissions`。

### `system-control-write-permission`

源码在使用 `system-control/v1` 的同时调用了音频、亮度、防休眠和电源、应用/内存或蓝牙 Wi-Fi 的写方法，但 `fuyu.permissions` 没声明对应的 `"system:audio"` / `"system:display"` / `"system:power"` / `"system:apps"` / `"system:radio"`（告警）。补齐对应写权限（与 `"system:read"` 一起）。

### `computer-control-inject`

源码用到了 `computerControlV1` / `"computer-control/v1"`，但 `fuyu.inject` 里没声明。把 `"computer-control/v1"` 加进 `fuyu.inject.required` 或 `fuyu.inject.optional`。

### `computer-control-permission`

注入或使用了 `computer-control/v1`，但 `fuyu.permissions` 没声明 `"computer:read"`。列窗口、读无障碍树、截窗口图都要它；手动安装的插件即使声明了也拿不到。

### `computer-control-act-permission`

源码在使用 `computer-control/v1` 的同时调用了 `act()`，但 `fuyu.permissions` 没声明 `"computer:control"`（告警）。补上它（与 `"computer:read"` 一起）；装好后还要用户在插件详情里打开「桌面操控」，只有宿主部分能调用。

### `input-inject`

源码用到了 `inputV1` / `"input/v1"`，但 `fuyu.inject` 里没声明。把 `"input/v1"` 加进 `fuyu.inject.required` 或 `fuyu.inject.optional`。

### `input-permission`

注入或使用了 `input/v1`，但 `fuyu.permissions` 没声明 `"input:simulate"`。模拟打字和按键都要它；装好后默认关，要用户在插件详情里打开「模拟键盘输入」，只有宿主部分能调用，手动安装的插件拿不到。

### `mcp-client-inject`

源码用到了 `mcpClientV1` / `"mcp.client/v1"`，但 `fuyu.inject` 里没声明。把 `"mcp.client/v1"` 加进 `fuyu.inject.required` 或 `fuyu.inject.optional`。

### `mcp-client-permission`

注入或使用了 `mcp.client/v1`，但 `fuyu.permissions` 没声明 `"mcp:client"`。调用用户配好的 MCP 服务器要它；装好后插件看不到任何服务器，要用户在插件详情里按服务器逐个打开，手动安装的插件拿不到。

### `pointer-monitor-inject`

源码用到了 `pointerMonitorV1` / `"pointer-monitor/v1"`，但 `fuyu.inject` 里没声明。把 `"pointer-monitor/v1"` 加进 `fuyu.inject.required` 或 `fuyu.inject.optional`。

### `pointer-monitor-permission`

注入或使用了 `pointer-monitor/v1`，但 `fuyu.permissions` 没声明 `"pointer:region"` 或 `"pointer:global"`。按需把对应鼠标监听权限写进 `fuyu.permissions`。

### `selection-inject`

源码用到了 `selectionV1` / `"selection/v1"`，但 `fuyu.inject` 里没声明。把 `"selection/v1"` 加进 `fuyu.inject.required` 或 `fuyu.inject.optional`。

### `selection-permission`

注入或使用了 `selection/v1`，但 `fuyu.permissions` 没声明 `"selection:read"`。写上它；装好后还要用户在插件详情里打开。

### `command-selection-permission`

`fuyu.commands[]` 里声明了 `captureSelection: true`，但 `fuyu.permissions` 没声明 `"selection:read"`。把 `"selection:read"` 加进 `fuyu.permissions`；装好后还需用户在插件详情里打开选中文字权限，否则全局热键触发时不会捕获选区。

### `windows-manage-inject`

源码用到了 `windowsManageV1` / `"windows.manage/v1"`，但 `fuyu.inject` 里没声明。把 `"windows.manage/v1"` 加进 `fuyu.inject.required` 或 `fuyu.inject.optional`。

### `windows-manage-permission`

注入或使用了 `windows.manage/v1`，但 `fuyu.permissions` 没声明 `"windows:read"`。写上它；装好后还要用户在插件详情里打开。

### `windows-manage-write-permission`

源码在使用 `windows.manage/v1` 的同时调用了 `focus`、`move`、`resize`、`minimize` 或 `snap`，但 `fuyu.permissions` 没声明 `"windows:write"`（告警）。和 `"windows:read"` 一起写上。

### `windows-above-fullscreen-permission`

源码在 `ctx.windows` 中使用了 `aboveFullscreen: true`，但 `fuyu.permissions` 没声明 `"windows:above-fullscreen"`。把 `"windows:above-fullscreen"` 加进 `fuyu.permissions`（市场审核会标黄复核）。

### `notifications-inject`

源码用到了 `notificationsV1` / `"notifications/v1"`，但 `fuyu.inject` 里没声明。把 `"notifications/v1"` 加进 `fuyu.inject.required` 或 `fuyu.inject.optional`。

### `notifications-permission`

注入或使用了 `notifications/v1`，但 `fuyu.permissions` 没声明 `"notifications:show"`。写上它。

### `capture-inject`

源码用到了 `captureV1` / `"capture/v1"`，但 `fuyu.inject` 里没声明。把 `"capture/v1"` 加进 `fuyu.inject.required` 或 `fuyu.inject.optional`。

### `capture-permission`

注入或使用了 `capture/v1`，但 `fuyu.permissions` 没声明 `"capture:screen"`。读取显示器、窗口几何或抓屏都要它；装好后默认关，要用户在插件详情里打开「屏幕捕获」，只有宿主部分能调用，手动安装的插件拿不到。

### `ocr-inject`

源码用到了 `ocrV1` / `"ocr/v1"`，但 `fuyu.inject` 里没声明。把 `"ocr/v1"` 加进 `fuyu.inject.required` 或 `fuyu.inject.optional`。

### `ocr-permission`

注入或使用了 `ocr/v1`，但 `fuyu.permissions` 没声明 `"ocr:read"`。调用本地文字识别与二维码解码前请写上它（手动安装的受限插件只能传 `imageDataUrl`，不能传本地 `path`）。

### `drag-inject`

源码用到了 `dragV1` / `"drag/v1"`，但 `fuyu.inject` 里没声明。把 `"drag/v1"` 加进 `fuyu.inject.required` 或 `fuyu.inject.optional`。

### `drag-permission`

注入或使用了 `drag/v1`，但 `fuyu.permissions` 没声明 `"drag:files"`。发起原生系统文件拖出需要它；装好后默认关，要用户在插件详情里打开「原生文件拖出」，只有宿主部分能调用，手动安装的插件拿不到。

### `biometrics-inject`

源码用到了 `biometricsV1` / `"biometrics/v1"`，但 `fuyu.inject` 里没声明。把 `"biometrics/v1"` 加进 `fuyu.inject.required` 或 `fuyu.inject.optional`。

### `biometrics-permission`

注入或使用了 `biometrics/v1`，但 `fuyu.permissions` 没声明 `"biometrics:authenticate"`。发起系统生物识别验证需要它；插件初次使用需在详情里开启「生物识别验证」。仅受信任的插件宿主可发起认证，未授权时请提供口令等其他方式。

### `desktop-canvas-inject`

源码用到了 `desktopCanvasV1` / `"desktop.canvas/v1"`，但 `fuyu.inject` 里没声明。把 `"desktop.canvas/v1"` 加进 `fuyu.inject.required` 或 `fuyu.inject.optional`。

### `desktop-canvas-permission`

注入或使用了 `desktop.canvas/v1`，但 `fuyu.permissions` 没声明任何桌面画布权限（`"desktop:bounds"`、`"desktop:layout"` 或 `"desktop:media"`）。按插件实际调用的方法补上对应最小权限。

### `desktop-canvas-bounds-permission`

调用 `desktop.canvas/v1` 的 `displays()`，但 `fuyu.permissions` 没同时声明 `"system:read"` 与 `"desktop:bounds"`（或 `"desktop:layout"`）。补齐对应权限后再调用。

### `desktop-canvas-layout-permission`

调用 `desktop.canvas/v1` 的全局画布协调方法（`state`、`syncOwnedWidgets`、`ensureAddGrant`）或订阅 `grantDecision`，但 `fuyu.permissions` 没声明 `"desktop:layout"`。把 `"desktop:layout"` 加进 `fuyu.permissions`（市场审核会标黄复核，受限宿主禁用）。

### `desktop-canvas-media-permission`

调用 `desktop.canvas/v1` 的受控媒体原语（`pickMedia`、`listMedia`、`removeMedia`），但 `fuyu.permissions` 没声明 `"desktop:media"`。把 `"desktop:media"` 加进 `fuyu.permissions`（市场审核会标黄复核，受限宿主禁用）。

### `settings-kv-inject`

源码用到了 `settingsKvV1` / `"settings.kv/v1"`，但 `fuyu.inject` 里没声明。把 `"settings.kv/v1"` 加进 `fuyu.inject.required` 或 `fuyu.inject.optional`。

### `settings-kv-permission`

注入或使用了 `settings.kv/v1`，但 `fuyu.permissions` 没声明 `"settings:desktop-widgets"`。`settings.kv/v1` 按设置键白名单绑定独立权限，只有宿主代码可调用且受限宿主禁用，把 `"settings:desktop-widgets"` 加进 `fuyu.permissions`（市场审核会标黄复核）。

### `agents-transcript-inject`

源码用到了 `agentsTranscriptV1` / `"agents.transcript/v1"`，但 `fuyu.inject` 里没声明。把 `"agents.transcript/v1"` 加进 `fuyu.inject.required` 或 `fuyu.inject.optional`。

### `agents-transcript-permission`

注入或使用了 `agents.transcript/v1`，但 `fuyu.permissions` 没声明 `"agents:transcript"`。读 AI 会话全文需要它；装好后默认关，要用户在插件详情里打开「读取 AI 会话内容」。没声明时调用回 `permission-undeclared`，声明了没打开回 `forbidden`。

### `island-surface-inject`

源码用到了 `islandSurfaceV1` / `"island.surface/v1"`，但 `fuyu.inject` 里没声明。把 `"island.surface/v1"` 加进 `fuyu.inject.required` 或 `fuyu.inject.optional`。

### `island-surface-badge-slot`

调用 `island.surface/v1` 的 `setBadge()`，但 `fuyu.slots` 里没声明 `"island.page/v1"`。角标只允许标记本插件自己注册的岛页面，不能标记内置页或其他插件的页面。

### `island-surface-tint-css`

调用 `island.surface/v1` 的 `setTint()` 时传入了 `className`、`vars`、`style` 等原始 CSS 字段。`setTint()` 只接受单个 `#RGB` / `#RRGGBB` 十六进制色值与可选 `strength`，主体会自动计算并保证明暗双主题与液态玻璃下的文字对比度。

### `island-surface-elevated-permission`

调用 `island.surface/v1` 使用了高优先车道（`lane: "elevated"` / `level: "elevated"`）、`setLine` 的下垂（`drop: true`）/ 常显（`always: true`），但 `fuyu.permissions` 没声明 `"island:surface-elevated"`。请加进 `fuyu.permissions` 并在插件说明里写明用途；装好后默认关闭，需用户在插件详情页打开「高优先显示」才会生效。

### `island-surface-urgent-card-permission`

调用 `island.surface/v1` 的 `setHoverCard({ urgent: true })`，但 `fuyu.permissions` 没声明 `"island:surface-elevated"`。这是警告：调用不会报错，悬浮卡照常显示，只是不加急（返回 `urgent: false`、`reason: "permission-undeclared"`）。想让卡片在插件卡里排前面，就加进 `fuyu.permissions`；装好后默认关闭，需用户在插件详情页打开「高优先显示」才会生效。

### `island-surface-force-reveal-permission`

调用 `island.surface/v1` 的 `requestReveal({ force: true })`，但 `fuyu.permissions` 没声明 `"island:surface-force-reveal"`。请加进 `fuyu.permissions` 并在插件说明里写明用途；装好后默认关闭，需用户在插件详情页打开「强制探出」，且仍受主体勿扰与 10 分钟 3 次注意力额度限制。

### `island-surface-urgent-page-permission`

调用 `island.surface/v1` 的 `requestPage({ urgent: true })`，但 `fuyu.permissions` 没声明 `"island:surface-urgent-page"`。请加进 `fuyu.permissions` 并在插件说明里写明用途；装好后默认关闭，需用户在插件详情页打开「紧急弹起页面」，仅可展开本插件拥有的岛页面且受勿扰与注意力额度限制。

### `island-surface-status-permission`

调用 `island.surface/v1` 的 `setStatus()`，但 `fuyu.permissions` 没声明 `"island:surface-status"`。请加进 `fuyu.permissions` 并在插件说明里写明用途；装好后默认关闭，需用户在插件详情页打开「全岛状态灯」，参与全岛单一状态灯仲裁并在停用或超时后释放。

### `island-surface-status-blink-permission`

调用 `island.surface/v1` 的 `setStatus({ blink: true })`，但 `fuyu.permissions` 没声明 `"island:surface-elevated"`。这是警告：调用不会报错，状态灯照常显示但保持常亮不闪烁；如需闪烁，请加进 `fuyu.permissions` 并由用户在插件详情页打开「高优先显示」。

### `process-experimental`

写了 `fuyu.binaries` 或 `fuyu.runtimes`，或者源码调用了 `ctx.process`，但 `fuyu.experimental` 里没有 `"process"`。`ctx.process` 现在是实验接口，市场暂不收，转正后去掉这一条。

### `process-inject`

源码调用了 `ctx.process.run` 或 `ctx.process.status`，`fuyu.inject` 里却没有 `"process"`。加进 `inject.required` 或 `inject.optional`。

### `process-undeclared`

源码调用了 `ctx.process`，清单里却没声明任何二进制或运行时：`run` 只跑 `fuyu.binaries` 和 `fuyu.runtimes` 里声明过的名字。

### `process-unused`

声明了二进制或运行时，源码里却没有调用 `ctx.process.run`（告警）。删掉用不到的声明，免得用户白下载。

## 上架信息（`listing:`）

只给告警，市场不会因此拒收；`check --strict` 把它们当错误。各条的判定方法见[命令行](cli.md#check)。

### `listing:screenshots`

一张截图都没有。用 `fuyu-plugin shots` 截图，写进 `fuyu.screenshots`，配中英文说明。没有自己界面的插件截它起作用的地方。

### `listing:description-length`

`fuyu.description` 在市场卡片上两行放不下。缩短到大约 58 个汉字宽（一个拉丁字母算半个）。

### `listing:description-how`

说明里写了怎么做的或怎么配置。只写对用户有什么用，其余写进 README。

### `listing:description-mismatch`

顶层 `description` 和 `fuyu.description.en` 不一样。改成同一句话。

### `listing:readme`

没有 `README.md`。写一份，第一个一级标题是插件的名字。

### `listing:name-readme`

README 的第一个一级标题里没有插件的名字。把 `fuyu.displayName` 写进标题。

### `listing:name-page`

岛上页面的 `title` 和 `fuyu.displayName` 不一样。用同一个名字。

## 审核分析器（`review:`）

`check` 对源码和产物跑一遍市场审核用的分析器。红档算错误，黄档里对作者有用的算告警，细节见[审核看什么](review.md)。

### `review:manifest`

读不到 `package.json`，或 `fuyu.experimental` 不为空（只在 `--market` 时报）。修好清单，上架前去掉实验接口。

### `review:network`

代码访问的域名没在 `fuyu.network` 里声明，或网址是运行时拼出来的。声明每一个访问的域名，网址里的域名写完整，别拼接。

### `review:dependencies`

依赖相关：有依赖却没有锁文件、依赖带安装脚本、锁文件读不懂。用 npm 官方源生成 `package-lock.json` 或 `pnpm-lock.yaml` 并提交；带安装脚本的依赖市场构建时不运行它，确认没有它也能用。

### `review:sensitive`

敏感调用：运行程序、`eval`、`new Function`、非字面量的 `import()` / `require()`、主目录或系统目录里的路径、绝对路径、别的插件的数据目录。确认只做插件需要的事；维护者审核时会逐条看。

### `review:obfuscation`

混淆的迹象：`_0x…` 变量名、`fromCharCode` 拼字符串、密集转义、超长行、大块十六进制或 base64。提交可读的源码，不提交压缩或打包过的代码。

### `review:files`

仓库里有原生扩展、可执行程序或编译过的代码（错误），或新的脚本、二进制文件、符号链接（告警）。删掉不该有的，留下的在 README 里说明来源。

## 其他命令

### `icon:grey`

`fuyu-plugin icon` 的颜色接近灰色，在深色和浅色背景上都不显眼。换一个饱和一点的颜色。

### `icon:dark`

颜色太深，深色的岛上看不清。换浅一点的。

### `icon:light`

颜色太浅，浅色的岛上看不清。换深一点的。

### `icon:same-colour`

和某个官方插件的颜色一样。换一个颜色。

### `icon:close-colour`

和报出的官方插件颜色太接近，用户分不清。换一个离它远一点的颜色。

### `shots:unanswered`

截图或预览时，界面调了宿主的方法（或服务），`shots/sample.ts` 没有给答案。在 `host.calls`（或 `services`）里补上，写法见[截图、封面和示例数据](screenshots.md)。

### `shots:unsettled`

页面 8 秒后还在变（动画、时钟），截图截的是那一刻。示例里让页面停下来，或者接受这张截图。

### `shots:cover-colour`

图标没有底色可取，封面用了默认颜色。传 `--color "#rrggbb"`，或用 `fuyu-plugin icon` 画官方样式的图标。

### `preview:icon`

`fuyu.icon` 指的文件不存在，预览里显示不出图标。用 `fuyu-plugin icon` 画一个，或改对路径。

### `preview:screenshot`

`fuyu.screenshots` 里的图片不存在。用 `fuyu-plugin shots` 截图，或改对路径。

### `preview:sample`

没有 `shots/sample.ts`，界面拿不到数据，每个宿主调用都失败。照[截图、封面和示例数据](screenshots.md)写一份示例。

### `preview:island`

岛上页面的代码在预览里运行出错。按报错改代码。

### `publish:check-folder`

`publish` 检查的是文件夹现在的样子，不是要上架的那个提交。先提交改动，让检查的和市场构建的是同一份代码。

### `publish:gh`

没装 GitHub 命令行 `gh` 或没登录，PR 没开。装好 `gh` 并 `gh auth login`，或照提示自己开 PR。

### `publish:new-key`

这次用的签名密钥这个插件以前没用过，市场当作换了作者，用户要重新确认更新。用以前那把密钥签名；确实换了密钥的，见[发布](publish.md)。
