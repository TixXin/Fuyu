# SDK 更新日志

npm 包 `fuyu-plugin`（SDK、命令行工具、测试宿主）和 `create-fuyu-plugin`（脚手架）每个版本给插件作者带来了什么，最新的在最前。两个包的版本号始终相同。发布步骤见 [发布插件 SDK](../architecture/plugins/sdk-release.md)。

2026-11 之前的旧版插件用的是这两个包的 0.x，停在 0.7.0，不再更新；它的更新日志随旧版文档删掉了，旧插件改写见 [从旧版插件迁移](migrate-from-v2.md)。

## 2.3.0

- AI 跟得上 SDK 的版本：`create-fuyu-plugin` 新项目的 `AGENTS.md` 顶上有一段受管区块（`<!-- BEGIN:fuyu-plugin-agent-rules -->` 到 `END`），只写要点和指向 `node_modules/fuyu-plugin/docs/` 的路径；`fuyu-plugin dev` 启动时、`check` 跑完后发现区块缺失或和装的 SDK 不一样就写回，区块外不动，老项目的 `AGENTS.md` 在末尾追加一段，没有 `AGENTS.md` 的不新建。`CLAUDE.md` 只剩 `@AGENTS.md`，新加只引用它的 `GEMINI.md`。编程接口 `agentRules`、`syncAgentRules`、`agentDocsPath`。见 [命令行](cli.md#agentsmd-里的受管区块)。
- 报错带编号、修法和文档：`fuyu-plugin` 报的每条错误和告警末尾的编号（如 `[engines]`）有了固定的规则和一页 [报错编号](errors.md)；同一编号第一次出现时下面跟 `fix:`（英文修法）和 `docs:`（那一节的网址），`check --json` 的每条多了 `fix`、`docs`。编程接口 `ISSUE_CODES`、`explainIssue`、`issueDocsUrl`。
- `create-fuyu-plugin` 新建项目的 `engines.fuyu` 改成 `>=0.3.11`（第 3 版插件平台对所有人默认打开的那一版）。以前写的 `>=0.4.0` 现在没有一版浮屿满足，打包上架后谁都装不上，而 `dev` 时浮屿不查开发中插件的 `engines`，开发时看不出来；用 2.2.0 及更早的脚手架建的项目请把 `package.json` 里的 `engines.fuyu` 改成 `>=0.3.11`。`fuyu-plugin check` 在 `engines.fuyu` 连它知道的最新浮屿（打包 SDK 时浮屿的版本号）都不包括时报 `engines`。见 [package.json 清单](package.md)。
- `create-fuyu-plugin` 新项目的 `AGENTS.md` 和 `.claude/skills/fuyu-plugin/SKILL.md` 让 AI 在 `npm run dev` 之后读插件日志（`logs`）、看存的数据（`data`），参考文档的表里加上 [调试插件](debugging.md)；它多了两节：用单独一份数据开发、在 Mac 上用 `ssh -L` 调另一台电脑上的浮屿。npm 包页的 README 列出全部命令。
- 新命令 `fuyu-plugin data`：列出浮屿为插件存的数据文件夹、设置（`config.json`）和密钥的名字（不打值）；`--reset` 把开发中的插件关掉、清空数据和设置、再打开，回到刚装好的样子。编程接口 `inspectPluginData`、`resetPluginData`、`pluginDataFolder`，类型 `PluginDataReport`。见 [命令行](cli.md#data)。
- `fuyu-plugin dev` 在终端里实时打出浮屿那边插件的日志、报错和状态（要新版浮屿）；新的 `--inspect` 打开插件进程的 Node 调试口，用 Chrome 或 VS Code 打断点。新命令 `fuyu-plugin logs [--follow]` 读同一份日志。新版浮屿在 `dev` 重新构建后自动重新加载插件，以前要关开一次或重启浮屿。编程接口 `devLogFile`、`readDevLog`、`followDevLog`、`formatRecord`、`openInspector`，类型 `DevLogRecord`。见 [调试插件](debugging.md)。 窗口部分的 `console.*`、没接住的错误和窗口代码加载失败也进这份日志，带窗口名（`DevLogRecord` 多了 `window`，`error` 多了 `source`）。
- 插件自己提供的服务，名字要以包名的作用域开头：`@someone/fuyu-weather` 只能在 `fuyu.provides` 里写 `someone.<名字>/v<N>`（如 `someone.weather/v1`），不带作用域的包不能提供服务。`fuyu-plugin check` 对不合规的报 `service-scope` 并给出该叫什么；替换内置服务照旧写在 `replaces` 里，不查作用域。市场上现有的插件都没有提供服务，不受影响。见 [package.json 清单](package.md)。
- `fuyu-plugin check` 认的 `inject` 名单（`ctx` 上的成员和 8 个扩展接缝）改为直接取自 `fuyu-plugin/protocol` 的 `INJECTABLE`，和浮屿宿主同一份，不会再漏。
- 新命令 `fuyu-plugin diag [文件夹或插件名]`：插件为什么没启动。缺哪个服务、由哪个插件提供、提供方是停用了还是没启动（附原因）还是自己也在等、没装时市场里有没有，`engines` 不满足、清单或配置不合格、权限被拒，每条一个固定编号（如 `service-provider-failed`）和修法，再列出它依赖谁、谁依赖它；`--all`、`--json`、`--locale zh-CN`。要新版浮屿：登记着开发中的插件时浮屿把全部插件的诊断写到 `dev-logs/diagnosis.json`，开发日志多了 `kind: "diagnosis"` 一行，`dev` 终端里显示原因和修法；浮屿设置的插件详情多了「诊断」页。编程接口 `readDiagnosis`、`DIAGNOSIS`、`explainProblem`，类型 `PluginDiagnosis`、`DiagnosisProblem`；`fuyu-plugin/host` 的 `startHost()` 返回的宿主多了 `diagnose()`。见 [调试插件](debugging.md#插件为什么没启动)。
- 命令能出现在岛的右键菜单和托盘卡片里：`fuyu.commands` 的条目加 `"menus": ["island"]`，这条命令就列在岛折叠条的右键菜单里，排在「整理」上面，点了执行。写 `"tray"` 列在托盘卡片里（最多 8 条），两处都要就写 `["island", "tray"]`；写别的 `check` 报错；`commands/v1` 的 `list()` 条目带 `menus`（类型 `CommandItem.menus`）。见 [package.json 清单](package.md)。
- 新接口 `fuyu-plugin/ui`：浮屿自己的按钮、列表行、开关、输入框、下拉框、分段选择、空状态和加载中，窗口代码直接用，和 React 一样共用一份、不进插件包，市场照收用它的插件。不用写进 `fuyu.experimental`，写了 `"ui/v1"` 的 `check` 提醒 `not-experimental`；`preview`、`shots` 和试用包会把组件和样式一起打进页面。见 [服务、接缝与插槽参考](services-and-slots.md)「九、界面组件」。
- `build()` 的返回值多了 `sharedModules`：窗口代码用到的共享模块。
- `fuyu-plugin/ui`：`Button` 多了 `ariaLabel`、`pressed`（开关式按钮），`TextInput` 多了 `ariaLabel`、`onCompositionStart`、`onCompositionEnd`，`onChange` 的第二个参数 `{ composing }` 说输入法还在不在选字；`Switch` 的长标签会折行。
- 新服务 `system-context/v1`（导出 `systemContextV1`）：`snapshot()` 读前台应用（只给程序名）、空闲、锁屏、电源、网络和显示器的当前状态，事件在它们变化和电脑醒来时发；醒来的 `sleep` 事件带 `since`，是睡前最后一次看到电脑醒着的时刻。不用写进 `fuyu.experimental`，市场照收。见 [服务、接缝与插槽参考](services-and-slots.md)。
- 新服务 `accounts/v1`（导出 `accountsV1`）：宿主代码用系统浏览器登录用户在某个网站的账号（授权码加 PKCE），凭据留在系统凭据里不交给插件，调接口用 `request()` 由浮屿带上授权发出去。用到的主机都写进 `fuyu.network`，`check` 在 `fuyu.network` 是空的时候提醒 `accounts-network`。它还没在真实服务上验证过，欢迎反馈。见 [服务、接缝与插槽参考](services-and-slots.md)「十、登录账号」。
- 插件独立窗口转正：宿主代码用 `ctx.windows` 打开窗口、窗口代码往 `plugin-window.view/v1` 插槽放内容，不用再在 `fuyu.experimental` 里写 `"windows/v1"`，市场照收；`plugin-windows/v1` 的护栏规则照旧。见 [服务、接缝与插槽参考](services-and-slots.md)。
- `fuyu-plugin check` 遇到 `fuyu.experimental` 里写了已经不是实验接口的名字（如 `accounts/v1`、`ui/v1`、`system-context/v1`、`windows/v1`、正式的插槽）时提醒 `not-experimental`，让你删掉：市场不收 `fuyu.experimental` 不为空的版本。
- `fuyu-plugin preview` 能看设置分节和提醒了：设置入口（`fuyu.client.settings`）和岛上入口共用一份 `shots/sample.ts`，设置分节画在浮屿自己样式的插件详情弹窗里、能点，提醒（`island.alert/v1`）和通知横条（`island.notice/v1`）画在收起条上；页面上的开关多了一组宽 / 窄（展开页 792 / 480，详情弹窗 720 / 532），和深浅、中英一起作用于整块。新的 `fuyu-plugin shots --matrix` 把这一整块按深浅 × 中英 × 宽窄截 8 张到 `build/shots-matrix/`，查溢出用，不碰 `screenshots/` 和封面。编程接口 `shotsMatrix`、`planMatrix`，`bundleShots` 多了 `settings` 和 `preview`、`matrix` 两种模式。见 [截图和封面](screenshots.md#外观矩阵)。
- 新命令 `fuyu-plugin test` 和新入口 `fuyu-plugin/testing`：`test` 把插件构建到 `build/test/`、用 esbuild 编译 `tests/` 下的测试（TypeScript 也行）、交给 Node 自带的测试运行器；测试里 `createTestHost()` 在进程里起一个真的插件宿主、装上这次构建，网络（`host.fetch`）、`ctx` 计时器的时钟（`host.clock`）、钥匙串、独立窗口、活动和通知换成假的，`await host.idle()` 等异步收尾，`expectStatus`、`expectPublished`、`expectCalled`、`expectNotified` 失败时说清插件在等什么、发过什么。另导出 `test`、`describe`、`assert`，写测试不用装 `@types/node`。`create-fuyu-plugin` 新项目带示例测试 `tests/host.test.ts` 和 `npm test`。`startHost` 多了 `clock` 选项。见 [测试插件](testing.md)。
- 运行时调试台（要新版浮屿）：新命令 `fuyu-plugin call <服务.方法> --json <参数>` 以开发中的插件的身份调服务并打出返回值或错误码；`fuyu-plugin emit <服务.事件> --data <json>` 把服务事件只发给这个插件的宿主代码；`fuyu-plugin trigger <场景>` 发浮屿真会发的事件（Agent 会话变化、换前台应用、空闲、锁屏、睡眠、电量、网络、显示器、计时到点、待办、播放、日历、消息通知和通知按钮、活动按钮）带示例数据，`--set path=value` 改字段，`--list` 列场景并标出插件在听的。只对 `source: dev` 的插件有效，浮屿登记着开发中的插件时才在 127.0.0.1 上开口子，令牌在 `dev-logs/console.json`。浮屿还给开发中的插件记下每次服务调用（调用方、服务.方法、耗时、成败、参数摘要），开发日志多了 `kind: "call"`，`dev --calls`、`logs --calls` 才打出来。见 [调试插件](debugging.md#手动触发事件和调服务)。
- 新入口 `fuyu-plugin/eslint`：模板里禁裸计时器、`addEventListener`、自己注入样式的规则做成 ESLint 插件（`fuyu/no-unmanaged-timer`、`fuyu/no-unmanaged-listener`、`fuyu/no-injected-style`，报错，`tests/` 和 `*.test.*` 不管），另加 `fuyu/review-sensitive`：审核会标黄的 `eval`、`child_process`、`vm`、主目录、非字面量 `import()` 等写代码时就警告；名单和审核扫描是同一份。`...fuyu.configs.recommended` 一行接入，ESLint 仍是作者项目自己的开发依赖。`create-fuyu-plugin` 新项目的 `eslint.config.mjs` 改用它，老项目照着改就能跟着 SDK 拿到新规则。新项目另带 `.github/workflows/ci.yml`：PR 和推送在 Node LTS 上 `npm ci` 后跑 typecheck、lint、test、check，推 `v*` 标签时核对版本、打出 `.fuyu` 作为构件并试跑 `publish --dry-run`，不放任何密钥。见 [自动检查和代码规则](ci.md)。
- 开发时看性能（要新版浮屿）：`fuyu-plugin dev` 的终端多了三种行：`start` 是每次加载从导入到 `apply` 跑完用了多久（分 import、等服务、apply）；`slow` 是插件的一次回调同步跑超过 50 毫秒，写明是哪个回调（服务事件写成 `timers/v1.on("changed")`）和注册它的那一行源码（`dev` 的构建在宿主部分内嵌 source map，`build`、`pack` 不带），同一个回调 5 秒内反复变慢合成一行；`lag` 是插件进程卡住了却不是哪个计时的回调造成的（`await` 之后的代码、裸计时器、加载模块），附上同一时刻慢了的别的插件。新选项 `dev --slow-ms <毫秒>` 调阈值。开发日志多了 `kind: "perf"`（`type` 是 `startup`、`slow`、`lag`），`registerDevEntry` 多了 `slowMs` 选项。浮屿只在登记着开发中的插件时开这些计时。[调试插件](debugging.md#找出慢在哪) 新增「找出慢在哪」：`dev --inspect` 后录 CPU profile、拍堆快照，所有插件在同一个进程里时怎么只看自己的。
- 接口版本表：`fuyu-plugin/protocol` 新导出 `INTERFACES`，每个服务、插槽、`ctx` 成员、接缝和 `fuyu-plugin/ui` 从哪版浮屿起能用（`since`），实验的标 `experimental`，弃用的标 `deprecated`（附替代项）；服务的类型声明带同样的 `@since`。`fuyu-plugin check` 据此核对：必需注入的服务和 `ctx` 成员、声明的插槽、窗口代码导入的 `fuyu-plugin/ui` 比 `engines.fuyu` 的下限新时报错 `engines-too-low` 并写出该改成的范围（`fuyu.inject.optional` 里的不算），用了弃用接口给告警 `deprecated`；「已经不是实验接口」的提醒也改由这张表生成。用了 0.3.11 之后才有的接口、`engines.fuyu` 还是 `>=0.3.11` 的插件，升级后 `check` 会报错，按提示改下限。编程接口 `checkCompat`、`interfaceUses`、`neededVersion`、`stableNames`，`minVersion`（范围能装的最低版本）。见 [服务、接缝与插槽](services-and-slots.md#各接口从哪版浮屿开始有)。
- 开发中的插件 `engines.fuyu` 不包含当前浮屿时，浮屿照常加载它，但诊断里多一条告警 `dev-engine-mismatch`，`dev` 终端、`logs`、`diag` 和设置的「诊断」页都看得到（要新版浮屿）。
- 新命令 `fuyu-plugin upgrade [--dry-run] [--force]`：把老项目跟上这个 SDK，升 `fuyu-plugin` 依赖、刷新 `AGENTS.md` 的受管区块、按顺序跑迁移（把 2.2.0 及更早的脚手架写的 `>=0.4.0` 改成用到的接口都具备的最早版本，把已转正的名字从 `fuyu.experimental` 删掉）；有没提交的改动或不在 git 里就停下，`--dry-run` 只列不改。用 `npx fuyu-plugin@latest upgrade` 跑。编程接口 `upgrade`、`MIGRATIONS`。见 [命令行](cli.md#upgrade)。
- 给 AI 的调试工具（要新版浮屿）：新命令 `fuyu-plugin dev-mcp [文件夹]` 在标准输入输出上跑一个 MCP 服务器，工具只作用于这个文件夹里开发中的插件：`reload`（构建、需要时登记、让浮屿加载新构建并等到它运行或失败，返回状态、原因和修法、这期间的日志）、`logs`（按种类、级别、时间过滤）、`diag`（每条原因带修法和文档链接）、`shots`（返回图片路径，可附图片）、`call`、`emit`、`trigger`、`data`、`reset_data`（必须传 `confirm: true`）；浮屿没开时要浮屿的工具直接说明怎么做；对应命令退出码是 1 时（调用失败、事件没人听、重新加载后没在运行、诊断有错误）工具结果标 `isError`。同样功能的新命令 `fuyu-plugin reload [--no-build] [--json]`。`AGENTS.md` 的受管区块和模板 skill 写了怎么接。编程接口 `reloadPlugin`、`reloadReport`、`devMcpServer`、`callDevTool`、`runDevMcp`、`DEV_TOOLS`。Claude Code、Codex 的配置见 [调试插件](debugging.md#让-ai-接上调试工具)。
- 修复：`check` 不再把 `fuyu-plugin test` 留下的 `build/test/` 当源码扫；`data` 的文件时间改用本地时间；等服务时重新构建的开发中插件，启动耗时算新的那次构建；`service-missing` 这类诊断的修法写全要改的两处（代码和 `package.json`）。

## 2.2.0

- `fuyu-plugin preview` 能点开插件自己的岛上页面和收起条了：不装浮屿，在浏览器里运行插件的岛上部分，宿主调用和窗口里的服务调用由 `shots/sample.ts` 应答，时间从示例数据的 `now` 往前走；页面上能切深浅色和中英文。`--watch` 在 `127.0.0.1` 上开一个网址，改了源码或示例数据自动刷新。见 [命令行](cli.md#preview)。
- 示例数据能演宿主部分了：应答函数多一个参数 `demo`（`publish`、`serviceEvent`、`every`），新字段 `services`（岛上代码自己调的服务）和 `live`（只在预览里调，让页面动起来）。类型 `ShotsSample`、`SampleDemo`。见 [截图和封面](screenshots.md#让预览能点demo)。
- `create-fuyu-plugin` 建的新项目多了 `shots/sample.ts`（计时器示例能点、能走）、`CLAUDE.md` 和 Claude Code 的 skill `.claude/skills/fuyu-plugin/`；`AGENTS.md` 加上全部服务和插槽的速查表，参考文档指向包里的 `docs/`。
- `fuyu-plugin` 包里带上这套插件文档（`docs/`，中文），和装的版本一致，AI 不联网也能查。
- `fuyu-plugin check` 接受 `inject` 里的 `locale`（之前照文档写会报 `service-name`）；不再把 `package.json` 里声明的每个依赖都当成「新增依赖」报告警，新项目只剩该补的（比如还没有截图）。
- `fuyu-plugin shots` 用完浏览器后关掉它的全部管道，免得浏览器的子进程拖住命令不退出。
- 新命令 `fuyu-plugin publish`：检查、给推上去的提交签名、在市场的提交文件末尾加这个版本、经 `gh` 开 PR，一条命令上架；`--dry-run` 只看不写，没有 `gh` 时写出提交文件让你自己开 PR。编程接口 `publish()`。见 [发布](publish.md#一条命令上架)。
- 新接口 `ctx.locale`：读浮屿的界面语言、跟着切换，`pick()` 按语言挑文案；宿主代码在 `inject` 里写 `locale`。见 [服务、接缝与插槽参考](services-and-slots.md)「六、界面语言」。
- 新接口 `ctx.activities`（把进行中的事放到岛上，带进度和按钮）和 `ctx.mcp.tool()`（把插件的能力做成 AI 代理能调的工具），都只给宿主代码。见 [服务、接缝与插槽参考](services-and-slots.md)「七」「八」。
- `fuyu-plugin/services` 新导出 `secretsV1`（密钥存进系统凭据，只给宿主代码，见同一页「存密钥」）、`aiV1`、`askV1`、`searchV1`、`textActionsV1`、`actionsV1`、`clipboardActionsV1`、`screenshotActionsV1`；`todosV1` 的 `add` 能带 `note` 和 `deadline`，`update` 能改 `deadline`。
- 新接缝「搜索来源」（`ctx.searchSources.register`）；剪贴板动作多了 `surfaces`，截图后动作多了 `icon`、`keeps`，运行时拿到 `saved`、`thumbnail`、`source`。
- 新插槽 `island.widget/v1`（自定义面板里的组件）和 `side-dock.action/v1`（侧边翼快捷条上的按钮）。
- 清单新字段 `fuyu.activation`：宿主部分什么时候启动，`check` 校验写法。见 [package.json 字段](package.md)。
- 编程接口 `reviewSources()` 能把市场试运行的结果交给审核；新的 `tryPackage()` 写出市场「先试再装」的试用包（网页、脚本、样式三个文件，不内联代码）。
- 签名密钥只从 `--key`、`FUYU_PLUGIN_SIGNING_KEY` 和 `~/.fuyu-plugin/signing.key` 读，不再找改名前的 `~/.fly-island-plugin/signing.key` 和 `FLY_ISLAND_PLUGIN_SIGNING_KEY`；`LEGACY_KEY_ENV` 不再导出。

## 2.1.0

- `create-fuyu-plugin` 建的新项目带一份 `AGENTS.md`：给 AI 编程代理的规则（各部分在哪运行、名字去哪查、声明要和代码对得上、停用时要撤干净、做完要报告插件读写了什么）。配套的教程见 [从零做一个插件](first-plugin.md)。
- 新接口 `ctx.island.open(page?)` 和 `ctx.island.collapse()`：打开本插件的岛页面（岛在托盘或贴边时先唤出），在本插件的页面上时收起岛。`open` 窗口代码和宿主代码都能调，宿主代码要在 `inject` 里写 `island`；`collapse` 只给窗口代码。见 [服务、接缝与插槽参考](services-and-slots.md)「五、打开自己的岛页面、收起岛」。
- 新接口 `ctx.settings.open()`：打开设置窗口，落到本插件详情弹窗的「设置」标签，窗口代码和宿主代码都能调，宿主代码要在 `inject` 里写 `settings`。见 [服务、接缝与插槽参考](services-and-slots.md)「四、打开自己的设置」。
- npm 包页的 README 和 `homepage` 链到 [插件文档](README.md)（之前指向已经挪走的 `docs/plugins/v3/`）。
- 新命令 `fuyu-plugin icon --glyph <lucide 名> --color <#rrggbb>`：按官方插件的样式写出 `assets/icon.svg`，主色和官方插件撞色时提醒；`create-fuyu-plugin` 建的新项目自带一个这样的图标。见 [命令行](cli.md#icon)。
- 新命令 `fuyu-plugin shots`：用插件带的示例数据 `shots/sample.ts` 把岛上页面和收起条渲染出来截图，并合成一张封面，要本机有 Chrome、Edge 或 Chromium。见 [截图和封面](screenshots.md)。
- 新命令 `fuyu-plugin preview`：在本地画出插件在市场卡片和详情页里的样子，深色、浅色、中英文各一份。见 [命令行](cli.md#preview)。
- `fuyu-plugin check` 多了上架信息的告警（代码以 `listing:` 开头）：没有截图、说明在市场卡片上两行放不下、说明里写了实现方式、顶层 `description` 和英文说明不一样、没有 README、README 标题或岛页标题里的名字和清单不一样。只是告警，市场不会因此拒收；`--strict` 把它们当错误。
- 市场详情页现在能渲染 README 里的表格。
- `fuyu-plugin` 的依赖多了 `react` 和 `react-dom`（`shots` 渲染组件用，插件项目自己装了就用项目里的）；包里带上了 lucide 图标数据的许可证 `LICENSE-lucide`（ISC）。

## 2.0.0

- 面向现在的插件发布。不用克隆浮屿仓库，`npm create fuyu-plugin@latest` 就能建一个带 TypeScript、React 和 ESLint 生命周期规则的项目。
- 按子路径导入：`fuyu-plugin`（`Context`、`Service`、`defineService` 和命令行的编程接口）、`fuyu-plugin/services`（内置服务的定义和类型，宿主和窗口代码都能用）、`fuyu-plugin/protocol`（插槽、主题变量和协议常量）、`fuyu-plugin/host`（`startHost`，在 Node 里做集成测试）。
- 命令行：`npx fuyu-plugin dev / check / pack / sign`，本地联调、按市场规则自查、打包和签名，见 [命令行](cli.md)。
