# Rust 桌面程序怎样同时接 Rust 插件和 Node 插件

> 2026-12-26。问题是，第三方今天开始写插件，在哪一步会卡住？浮屿先补什么？按当天的新决定评估。两种写法都正式支持。旧文中的「没有 Node」「只收 Rust」已作废。本文只提方案，不代表已交付。

**查法。** 搜 GitHub 的上游仓库、开发文档、发布说明和作者博客。按组织和仓库名限定 `site:github.com`，对照 `Cargo.toml`、宿主入口、示例和 `issues`、`pull`、`releases`。关键词有 `extension host`、`plugin protocol`、`WIT`、`activation`、`reload`、`review`、`breaking changes` 和 `Node compatibility`。不按星数或问题单开关状态筛选。下文链接就近给出。默认分支会变，网页缓存也可能不同步。源码链接旁的数字是本次看到的文件行号。引文保留原文。问题单只证明有人遇到过或提出过，不代表现在仍有问题。

## 结论

**第一件事是拿同一张设置页、同一条命令，让两个开发者各写一遍。** 一个用 Rust 编成 Wasm，一个用旧版 Node 的写法。两边都要能在空白安装上看见入口、改设置、点命令、看到结果、改错再重载。用开发样例验，先别动官方插件。

最容易漏掉的三件事，按对开发者的影响排。

1. **Node 入口和旧界面是两件事。** 旧包可以只有界面。接通 Node 后，旧的 React 设置页也不会自己变成 GPUI 控件。先把哪些写法能直接用、哪些要迁移摆给作者看。
2. **设置和市场先读清单。** 两种插件共用菜单、设置表单、视图、报错和停用流程。打开市场不下载 Node，浏览设置不唤醒插件。用户点安装时才准备运行时。
3. **用旧包验证兼容。** 同时留一份旧成品、一份旧源码。前者要能跑，后者要能重新构建或得到具体迁移提示。把这两件事分开验，能提前发现宿主和开发包各自的变化。

已有研究直接接着用。包大小和工作区取舍见[大型 Rust 仓库](rust-repo-layouts.md)，引擎比较见[纯 Rust 插件调研](../plugin/rust-everything-plugin-systems.md)，窗口选型见[GPUI 桌面外壳](gpui-desktop.md)。旧版的[清单对比](../plugin/plugin-architectures.md)、[调试工具](../plugin/plugin-dev-debugging.md)、[作者差距](../plugin/plugin-developer-gap-analysis.md)和[市场分层](../plugin/plugin-market-curation.md)不重列。这里追到实际装载、升级和出错的地方。

## 浮屿走到了哪一步

本地快照 `80221af7d`。下文涉及浮屿的简写路径从 `src/fuyu/` 算。以 `src/` 开头或明确标为仓库根的路径从仓库根算。行号对应这份克隆。只读了源码和文档，没有运行程序。

| 作者做的事 | 已有依据 | 还要补什么 |
|---|---|---|
| 声明类型 | `sdk/api/src/manifest.rs:113–150` 只认 `"rust"`、`"node"`，缺省才算 Rust。`app/market/src/market/index.rs:32–57` 把类型放在每个版本上。`app/market/src/market/putting.rs:146–160` 核对目录与包。 | 保留这条规则。旧包转换时显式写 `"node"`，不可把缺字段的新版包猜成 Node。 |
| 从零建项目 | `sdk/cli/src/plugin.rs:7–9,42–65` 提供 new、build、dev。`sdk/cli/src/new.rs:11–43` 写 Rust 文件和 Cargo 清单。`sdk/cli/src/package.rs:51–64,120–138,190–203` 仍从 Cargo 清单起步，Node 分支复制 dist 和可选的 package.json。 | 这条分支能收集产物。没看到它把旧版源码编成 JS，或让只有 package.json 的项目直接走完。 |
| 保存后重载 | `sdk/cli/src/dev.rs:9–23,54–83` 监视源码、dist、package.json 等。给了应用路径才交给主程序。 | 让作者看出当前是「仅构建」「已加载」还是「试运行失败」。避免源码刚保存就拿旧 dist 报成功。 |
| 浏览市场和已装页 | `app/shell/settings/src/words.rs:26–28`、`app/shell/settings/src/window/plugins.rs:62–65,105–118`、`app/shell/settings/src/window/shop.rs:197–211` 已有「Rust 插件」「Node 插件」及不可用提示。`app/market/src/market/shelf.rs:71–94` 优先展示候选版本，`app/shell/settings/src/desk.rs:184–202` 用已装类型。 | 同一插件从 Rust 换到 Node 时，明确区分「当前」与「更新后」。这是一种需要验证的场景，未核实市场已有这种包。 |
| 启动和试装 | `app/kernel/src/runner.rs:5–20,37–68` 对 Node 返回 false。`app/kernel/src/package.rs:37–45` 给 Node 的 code 是 None。`app/kernel/src/unit/phase.rs:101–107,627–669` 无代码就跳过启动，试装还能先返回成功，接纳时再判断不可用。 | **不能只把 false 改成 true。** 要分开表示无代码、有效入口和入口错误。否则会把没启动过的包当成已试过。 |
| 执行插件 | `app/fuyu/src/engine.rs:63,227` 把 Sandbox 交给内核。`app/sandbox/src/sandbox.rs:273` 实现 Runner，`app/sandbox/src/lane.rs:52–61,95` 起子进程，`app/sandbox/src/serve/machine.rs:8` 用 wasmi。 | 沿用 Runner 接口，在入口组装两种执行器。这个接线处没查到可运行的 Node 宿主。 |
| 传消息和画页面 | `sdk/api/src/message.rs:11–36` 定义 Start 和协议号。`app/kernel/src/unit/phase.rs:183–198` 发出它，`sdk/plugin/src/runtime.rs:153–154` 按相等检查。`sdk/view/src/check.rs:5–37` 定义视图限制，`app/render/src/page.rs:5–14,57,171` 接收 Node 视图树。 | 这里的 `Node` 是界面节点。两种运行时都要生成同一份视图数据。新增可选字段先用旧数据回放，无需每次都升协议号。 |

### 旧版这三种包要分别验

仓库根的[旧清单](../../architecture/plugins/v3-package.md)第 15–27、51–54 行把应用字段放在 package.json 的 `fuyu` 下。[旧作者手册](../../plugins/package.md)第 75–77、85、88、118 行分别说明宿主、窗口入口、命令、设置和首次调用。下面是建议的接法。

| 样例 | 第一版应该得到什么 | 什么算失败 |
|---|---|---|
| 只有 host、命令和 config | 导入时把命令和能表达的设置转成公共清单，保留 Node 入口。打开设置先显示默认值，首次调用再启动。 | 必须手写 Cargo.toml，或者设置页必须等 Node 回来。 |
| 同时有 host 和 client | 分开报告服务和各窗口的支持情况。命令能用，界面有缺口时逐项列出文件、窗口和替代控件。缺核心入口就挡在安装前。 | 仅因 host 能启动就挂「完全兼容」。 |
| 只有 client | 先判断能否转成声明式视图。能转就正常显示，不能转就明确提示迁移。 | 因为没有 host 就把插件当空包，装好后找不到入口。 |

真实对照在仓库根 `plugins/v3/official/calculator/package.json:63–66`。它同时声明 host、island 和 settings。`plugins/v3/official/calculator/src/settings.tsx:1–14` 用了 React 和 HTML。只读这个例子，别把这个插件做进基座。

## 逐家看过什么

按浮屿要解决的问题分组。下文说「未核实」，表示没查到足够的一手证据。开发流程来自说明或示例，没有替上游实测。Raycast 和 Obsidian 只对照公开扩展、类型和官方说明，拿不到的宿主实现不推断。

### 先让作者做出一页能用的界面

#### 1. VS Code · 点到命令才启动

- **分工与运行。** 工作台的 [browser/mainThreadCommands.ts，15–27](https://raw.githubusercontent.com/microsoft/vscode/main/src/vs/workbench/api/browser/mainThreadCommands.ts) 接命令，[common/extHostExtensionService.ts，82](https://raw.githubusercontent.com/microsoft/vscode/main/src/vs/workbench/api/common/extHostExtensionService.ts) 管扩展，[node/extensionHostProcess.ts，21](https://raw.githubusercontent.com/microsoft/vscode/main/src/vs/workbench/api/node/extensionHostProcess.ts) 是宿主进程入口。[宿主说明](https://code.visualstudio.com/api/advanced-topics/extension-host)区分本地 Node、远程 Node 和浏览器 Worker。界面知道命令名时，扩展可以还没启动。
- **演进。** [清单](https://code.visualstudio.com/api/get-started/extension-anatomy)用 contributes 声明命令。[从 1.74 起](https://code.visualstudio.com/api/references/activation-events)，点已声明的命令就会激活，不再要求重复写 onCommand。[实验 API](https://code.visualstudio.com/api/advanced-topics/using-proposed-api)另发类型声明，显式选用，[不能据此发布市场版](https://code.visualstudio.com/updates/v1_76)。稳定版用 [engines.vscode](https://code.visualstudio.com/api/working-with-extensions/publishing-extension) 约束宿主版本。
- **作者路径。** [生成器、F5 和 Reload Window](https://code.visualstudio.com/api/get-started/your-first-extension)把调试放进另一个窗口，可断点调试。修改后重载窗口，发布用 [vsce 打包或上架](https://code.visualstudio.com/api/working-with-extensions/publishing-extension)。
- **教训。** [1.82 公告](https://code.visualstudio.com/updates/v1_82)为兼容旧扩展给宿主加了 DNS 顺序参数，理由是 “to avoid breaking extensions that might not have yet adopted this change”。浮屿换 Node 时要拿旧成品跑一遍网络和模块加载。

#### 2. Raycast · 开发时就告诉作者上架会卡在哪

- **分工与运行。** [公开仓库](https://github.com/raycast/extensions)按 extensions 下的项目组织。GitHub 扩展在 [package.json，67–73](https://raw.githubusercontent.com/raycast/extensions/main/extensions/github/package.json) 声明命令和偏好，在 [src/search-repositories.tsx，1–16](https://raw.githubusercontent.com/raycast/extensions/main/extensions/github/src/search-repositories.tsx) 读配置、画列表。[官方说明](https://developers.raycast.com/information/security)写明多个扩展按需装卸到一个 Node 子进程，通过标准句柄传 RPC。共享进程意味着进程退出时要考虑同一批插件。
- **演进。** [版本规则](https://developers.raycast.com/information/versioning)按扩展使用的 API 与应用提供的运行时判断兼容，应用管理 Node 版本。作者升级 API 依赖才能用新能力。
- **作者路径。** [Create Extension](https://developers.raycast.com/basics/create-your-first-extension)选界面模板，[开发命令](https://developers.raycast.com/information/developer-tools/cli)保存即重载，配合[开发日志和崩溃信息](https://developers.raycast.com/basics/debug-an-extension)。[发布命令](https://developers.raycast.com/basics/publish-an-extension)走 PR 审核。[人工看行为，CI 看清单、资源、类型和构建](https://developers.raycast.com/information/security)。
- **教训。** [变更记录](https://developers.raycast.com/misc/changelog)说 “Node and React types have been added back”，原因是编辑器补全。浮屿要从空目录打开模板验一次补全，别让仓库根装好的依赖掩盖缺项。

#### 3. Obsidian · 发布时保留旧用户可装的版本

- **分工与运行。** [样板仓库](https://github.com/obsidianmd/obsidian-sample-plugin)、[公开类型 obsidian.d.ts](https://github.com/obsidianmd/obsidian-api)和[社区目录](https://docs.obsidian.md/plugins/releasing/submit-plugin)分开维护。应用加载 main.js，调用 [onload 和 onunload](https://docs.obsidian.md/plugins/anatomy)。资源要跟着[组件卸载](https://docs.obsidian.md/plugins/guides/lifecycle-management)清理。未核实私有宿主的进程划分。
- **演进。** [minAppVersion 和 versions.json](https://docs.obsidian.md/Reference/Versions)把插件版本映射到最低应用版本。提高要求时保留旧映射。
- **作者路径。** [从模板构建](https://docs.obsidian.md/plugins/build)，[重新启用，或另装 Hot-Reload 插件](https://docs.obsidian.md/plugins/workflow)，在[开发者工具控制台](https://docs.obsidian.md/plugins/anatomy)看输出。先发与版本匹配的 GitHub Release，再[交社区目录审核](https://docs.obsidian.md/plugins/releasing/submit-plugin)。
- **教训。** [官方回顾](https://obsidian.md/blog/future-of-plugins/)说 “we struggled to keep pace with submissions, and subsequent versions were not reviewed”。后来改成每个版本都过自动检查。浮屿不能只检查首发包，更新换运行时更要重验。

#### 4. gpui-component · 让组件有一处能单独看

- **分工与运行。** [原仓库](https://github.com/longbridge/gpui-component)本次打开跳到了 [GPUI Kit](https://github.com/longbridge/gpui-kit)。按[工作区清单，2–12](https://raw.githubusercontent.com/longbridge/gpui-kit/main/Cargo.toml)，crates/base 放基础件，kit 给应用使用，story 做展示。控件随应用编译。这里比较的是组件开发，不适用插件进程和消息协议。
- **演进。** [贡献约定，88–123](https://raw.githubusercontent.com/longbridge/gpui-kit/main/CONTRIBUTING.md)区分自有 API 与转出的 GPUI API。1.x 自有接口先弃用，影响外部的 GPUI 升级放在次版本并写出变化。此处是这条发布线的规则。
- **作者路径。** [最小应用](https://github.com/longbridge/gpui-kit/blob/main/website/docs/installation.md)起步，去 [story 和独立示例](https://github.com/longbridge/gpui-kit/blob/main/README.md)看效果。改组件跑受影响的示例，按 Rust 包发布。组件代码热替换和专用断点工具未核实。
- **教训。** [#2064](https://github.com/longbridge/gpui-kit/issues/2064)报告拆包后 “gpui-component crashes on Linux because no platform is enabled”。浮屿应在真实入口和独立样例里各验一次平台初始化。只在大工作区内能编过还不够。

### 看清 Wasm 边界，留住旧包

#### 5. Zed · 版本适配留在宿主一侧

- **分工与运行。** [仓库清单，73–78](https://raw.githubusercontent.com/zed-industries/zed/main/Cargo.toml)把 extension、extension_api、extension_host、extensions_ui 分开。[宿主，39–63](https://raw.githubusercontent.com/zed-industries/zed/main/crates/extension_host/src/wasm_host.rs)用 Wasmtime 和 WASI 跑扩展代码。[GPUI](https://github.com/zed-industries/gpui)又把界面类型和操作系统接入拆成 gpui、gpui_platform。扩展接口无需跟着控件类型变化。
- **演进。** [构建过程](https://zed.dev/blog/zed-decoded-extensions)区分清单格式和编译所用 API 版本。[宿主的 WIT 适配文件，1–10、48–54、107–155](https://raw.githubusercontent.com/zed-industries/zed/main/crates/extension_host/src/wasm_host/wit.rs)保留多个 since_v 分支。WIT 是描述 Wasm 组件两边能调用什么的接口文件。支持范围内的旧包能继续用，代价是每个分支都要维护。
- **作者路径。** [extension.toml 加可选 Rust 项目、本地装载和日志](https://zed.dev/docs/extensions/developing-extensions)，改代码后用[重建开发扩展](https://zed.dev/docs/all-actions)。[向扩展目录提 PR](https://zed.dev/docs/extensions/publishing/publishing-guide)，合入后打包发布。
- **教训。** [#10484](https://github.com/zed-industries/zed/issues/10484)希望界面 “explicitly showed the version that is installed”。用户怀疑推荐入口装了不兼容版本。浮屿的推荐、详情、自动更新要共用选版逻辑，且同时展示当前版和目标版。

#### 6. Zellij · 旧成品和旧源码分开承诺

- **分工与运行。** [仓库](https://github.com/zellij-org/zellij)分客户端、服务端、公共包和插件开发包。[服务端插件模块，3–11、21](https://raw.githubusercontent.com/zellij-org/zellij/main/zellij-server/src/plugins/mod.rs)分加载器、工作任务和 Wasm 桥。作者用 [zellij-tile](https://zellij.dev/documentation/plugin-lifecycle) 接事件，更新后决定是否重画。
- **演进。** [0.38 公告](https://zellij.dev/news/session-manager-protobuffs/)说旧 JSON 结构 “created a lot of grief when loading plugins compiled for a different version of Zellij”。传输仍用标准输入输出，结构换成 Protobuf。[升级文档](https://zellij.dev/documentation/plugin-upgrading.html)承诺旧成品向后兼容，源码 API 仍可能变。
- **作者路径。** [样例开发布局](https://zellij.dev/documentation/plugin-dev-env)把编辑器、构建、插件预览、重载日志摆在一起。重编后只替换指定插件。[本地路径或 URL](https://zellij.dev/documentation/plugin-loading)就能交付 Wasm。统一商店审核未核实。
- **给浮屿。** 优先固定消息样例和缺字段行为。换编码也解决不了同名字段换含义的问题。

#### 7. Lapce · 关掉插件以后仍然要能管理

- **分工与运行。** [仓库](https://github.com/lapce/lapce)分 lapce-app、lapce-core、lapce-proxy、lapce-rpc。[代理里的 WASI 模块，31–32、183–218](https://raw.githubusercontent.com/lapce/lapce/master/lapce-proxy/src/plugin/wasi.rs)运行 Wasm，处理初始化。[RPC 中的 Volt 元数据，44–69](https://raw.githubusercontent.com/lapce/lapce/master/lapce-rpc/src/plugin.rs)描述版本、设置、语言或工作区文件触发条件。
- **演进。** [Rust 开发包，114、259–270](https://raw.githubusercontent.com/lapce/lapce-plugin-rust/master/src/lib.rs)有注册宏和 JSON-RPC 消息处理。插件版本、激活条件有明确定义。未核实跨代二进制兼容承诺。
- **作者路径。** 对照[官方扩展清单，1–6](https://raw.githubusercontent.com/lapce/lapce-rust/master/volt.toml)或[社区模板](https://github.com/lapce-community/lapce-volt-template)。[社区示例](https://github.com/xiaoxin-sky/lapce-vue)解压到插件目录，[问题单](https://github.com/lapce/lapce/issues/1792)可见 Reload Plugin 和服务路径排查。[代理消息，28–37](https://raw.githubusercontent.com/lapce/lapce/master/lapce-proxy/src/plugin/psp.rs)有日志和诊断类型。自动热加载、断点调试和[市场](https://plugins.lapce.dev/)投稿流程未核实。
- **教训。** [夜间版记录](https://github.com/lapce/lapce/commit/8a529e6)对应的 [PR #4096](https://github.com/lapce/lapce/pull/4096)写着 “Let a plugin that is off be turned on and uninstalled”。浮屿也要从宿主侧提供恢复、移除和查看错误的操作，不能等插件先启动。

#### 8. Typst · 把重复初始化的成本说清楚

- **分工与运行。** [typst-library 的 plugin.rs，7–21、70–72、88–114](https://raw.githubusercontent.com/typst/typst/main/crates/typst-library/src/foundations/plugin.rs)在编译过程中用 wasmi 执行 Wasm。函数收多个字节缓冲区，返回一个。文档编译的变化监听另在 [typst-cli](https://github.com/typst/typst/blob/main/crates/typst-cli/src/watch.rs)。
- **演进。** [协议说明](https://typst.app/docs/reference/foundations/plugin)把普通调用和 transition 分开。后者返回带新状态的派生模块，只保证内存变化。没有核实通用的版本协商。
- **作者路径。** [社区宏和多语言样例，15–37](https://raw.githubusercontent.com/typst-community/wasm-minimal-protocol/main/README.md)省掉手写传参。用一份调用插件的文档检查结果和错误，watch 重编文档。包通过[独立仓库，1–16](https://raw.githubusercontent.com/typst/packages/main/README.md)分发到 Universe。未核实插件源码自动重编或 Wasm 断点流程。
- **教训。** [#3313](https://github.com/typst/typst/issues/3313)说 “`mitex` plugin has to retrieve a list of TeX commands/packages data per call.” 浮屿应把大块初始化数据留在实例里，换实例时明确何时作废。

#### 9. Extism · 用真正的产物检查接口

- **分工与运行。** [工作区，3–17](https://raw.githubusercontent.com/extism/extism/main/Cargo.toml)把 runtime、manifest、convert、libextism 分开。[宿主 SDK](https://extism.org/docs/quickstart/host-quickstart/)嵌入运行时，[插件 PDK](https://extism.org/docs/concepts/pdk/)把各语言接到同一套 [Wasm 二进制接口](https://extism.org/docs/questions/)。是否另开进程由使用方设计。
- **演进。** [宿主函数](https://extism.org/docs/concepts/host-functions/)可按应用提供。引擎能调一个导出函数，不等于两边理解同一份业务数据。业务协议的版本承诺未核实。
- **作者路径。** [按语言样例编成 Wasm，用 CLI 直接调用](https://extism.org/docs/quickstart/plugin-quickstart/)，再用[真实模块核对输入、输出和状态](https://extism.org/docs/concepts/testing/)。[宿主示例](https://github.com/extism/extism/blob/main/runtime/README.md)能从发布地址取模块。统一商店和自动重载未核实。
- **教训。** [1.11.0 发布记录](https://github.com/extism/extism/releases/tag/v1.11.0)中的 [修复 #836](https://github.com/extism/extism/pull/836)写过 “throw error on reentrant plugin call”。浮屿要给同一次调用绕回原插件的情形留样例，保证有明确结果或错误，不能一直等。

### 进程、协议和运行时怎么接

#### 10. Nushell · 握手失败先告诉作者是哪一层不兼容

- **分工与运行。** [仓库清单，68–72](https://raw.githubusercontent.com/nushell/nushell/main/Cargo.toml)分 nu-plugin-protocol、nu-plugin-core、nu-plugin-engine、作者用的 nu-plugin 和 nu-plugin-test-support。[插件是独立程序](https://www.nushell.sh/contributor-book/plugins.html)，可走本地套接字或标准输入输出。走后者时，调试信息应送标准错误。
- **演进。** [消息类型](https://github.com/nushell/nushell/blob/main/crates/nu-plugin-protocol/src/lib.rs)里有 Hello。握手交换协议、版本、特性，版本不合就退出。[0.91 公告](https://www.nushell.sh/blog/2024-03-05-nushell_0_91_0.html)说明 Rust API 未变仍需重编。
- **作者路径。** [从示例编译并手动发消息](https://www.nushell.sh/contributor-book/plugins.html)，用 [add、use、stop](https://www.nushell.sh/commands/categories/plugin.html)注册、加载、停止。改后可停掉旧进程再注册。[分发示例](https://www.nushell.sh/book/plugins.html)包括 crates.io 安装。自动热换未核实。
- **教训。** [#14126](https://github.com/nushell/nushell/issues/14126)里有人说 “I have given up on all third-party Nu plugins”，抱怨每次升级都得等插件跟上。这里讨论的是解耦提案，未当成已落地功能。

#### 11. Flow Launcher · 同叫 JSON-RPC，写法也可能差很远

- **分工与运行。** [仓库](https://github.com/Flow-Launcher/Flow.Launcher)分 Flow.Launcher.Plugin、Flow.Launcher.Core 和 Plugins。[NodePlugin.cs，13–40](https://raw.githubusercontent.com/Flow-Launcher/Flow.Launcher/dev/Flow.Launcher.Core/Plugin/NodePlugin.cs)准备进程与入口，[JsonRPCPlugin.cs，124–128](https://raw.githubusercontent.com/Flow-Launcher/Flow.Launcher/dev/Flow.Launcher.Core/Plugin/JsonRPCPlugin.cs)执行。[Node 指南](https://raw.githubusercontent.com/Flow-Launcher/docs/main/develop-nodejs-plugins.md)演示从命令行参数读请求，向标准输出写结果。
- **演进。** [V2 实现，22、103–119](https://raw.githubusercontent.com/Flow-Launcher/Flow.Launcher/dev/Flow.Launcher.Core/Plugin/JsonRPCPluginV2.cs)另有连接、错误流、reload_data 和释放逻辑。reload_data 是重读数据，不能据此承诺能换代码。两代协议的差异要落实到实际字节和调用顺序。
- **作者路径。** [官方示例与打包流程](https://raw.githubusercontent.com/Flow-Launcher/docs/main/develop-nodejs-plugins.md)从 main.js 到发布 ZIP，[社区模板](https://github.com/Joehoel/flow-launcher-plugin-template-node)把开发目录接到插件目录，编译后由应用加载。排查时区分输出与错误流。[向目录仓库提 PR](https://github.com/Flow-Launcher/Flow.Launcher.PluginsManifest/blob/main/README.md)，后续从发布包更新元数据。官方断点工作流未核实。
- **教训。** [文档问题 #87](https://github.com/Flow-Launcher/docs/issues/87)原话是 “The docs for JSON-RPC appear inaccurate or misleading in three ways”。浮屿要在文档放一组可回放的双向消息，覆盖日志混入、分段和进程中断。

#### 12. Ulauncher · 改一个扩展，单独重启它

补看它是因为它也是启动器，设置可以由清单描述，调试能只重启一个扩展。

- **分工与运行。** 按 [5.x 概览](https://docs.ulauncher.io/en/stable/extensions/intro.html)和[对应客户端代码，12–31](https://raw.githubusercontent.com/Ulauncher/Ulauncher/5.15.0/ulauncher/api/client/Extension.py)，应用启动时拉起独立 Python 进程。[项目根](https://docs.ulauncher.io/en/stable/extensions/tutorial.html)放 main.py、manifest.json、versions.json。偏好页按清单顺序画。
- **演进。** [版本表](https://docs.ulauncher.io/en/stable/extensions/tutorial.html)把所需 API 版本对应到分支、标签或提交。[主分支的旧导入路径，1–10](https://raw.githubusercontent.com/Ulauncher/Ulauncher/main/ulauncher/api/client/Extension.py)仍能转到新实现并给弃用提示。两份资料来自不同开发阶段。
- **作者路径。** 从开发教程的目录起步。[调试时关掉自动启动](https://docs.ulauncher.io/en/5.12.2/extensions/debugging.html)，根据日志单跑目标扩展，可用 ipdb，改完只重启它。作者发布对应版本的仓库引用。[目录适配讨论](https://github.com/Ulauncher/Ulauncher/issues/1084)涉及市场，当前审核流程未核实。
- **教训。** [#1084](https://github.com/Ulauncher/Ulauncher/issues/1084)担心目录校验 “will not work with some upcoming changes to the manifest”。浮屿发新字段要在同一批样例里检查作者工具、目录、客户端和旧包。

#### 13. Tauri · 让工具生成前端绑定的骨架

- **分工与运行。** [插件项目](https://v2.tauri.app/develop/plugins/)里 src 是 Rust，guest-js 是可选的前端绑定。以文件插件为例，[原生端，26](https://raw.githubusercontent.com/tauri-apps/plugins-workspace/v2/plugins/fs/src/lib.rs)随应用注册，[前端，87](https://raw.githubusercontent.com/tauri-apps/plugins-workspace/v2/plugins/fs/guest-js/index.ts)发命令。[capability](https://v2.tauri.app/security/capabilities/)按窗口或 WebView 划分可用命令和范围。它解决的是应用内前后端访问问题。
- **演进。** [官方升级说明](https://v2.tauri.app/develop/updating-dependencies/)要求对应插件的 npm 包与 Rust 包精确对齐，补丁版也可能一起变。浮屿可以一起生成两侧类型，没必要要求所有作者同时发版。
- **作者路径。** [plugin new](https://v2.tauri.app/develop/plugins/)生成骨架。[tauri dev](https://v2.tauri.app/develop/)监听工作区，Rust 变更会重编并重启应用。[调试入口](https://v2.tauri.app/develop/debug/)区分前后端。[文件插件，18–50](https://raw.githubusercontent.com/tauri-apps/plugins-workspace/v2/plugins/fs/README.md)分别从 crates.io 和 npm 分发。
- **教训。** [文档问题 #3536](https://github.com/tauri-apps/tauri-docs/issues/3536)里用户已经配了命令，仍遇到 “you will still meet a "forbidden path" error”。对浮屿有用的部分是让诊断指出哪项条件没满足。按本次决定不引入权限系统。

#### 14. Helix · 别让基础设置依赖还在变的脚本接口

- **分工与运行。** [主工作区，4–6](https://raw.githubusercontent.com/helix-editor/helix/master/Cargo.toml)分 helix-core、helix-view 和 helix-term。[Steel 提案 #8675](https://github.com/helix-editor/helix/pull/8675)页面本次显示 Draft，计划把可选 Scheme 引擎接入编辑器，核心在 engine.rs 和 scheme.rs。不能按稳定版已发来介绍。
- **演进。** [配置迁移讨论](https://github.com/helix-editor/helix/issues/10389)把配置结构、脚本接入、旧格式兼容分成多项。跨版本插件协议未核实。
- **作者路径。** [作者分支示例](https://github.com/mattwparas/helix-config)从配置项目开始，用 REPL 试代码，forge 从 Git 安装。[主线命令](https://docs.helix-editor.com/master/commands.html)有配置重读和日志。插件热换、稳定 SDK 和商店发布未核实。
- **教训。** [跟踪单 #10389](https://github.com/helix-editor/helix/issues/10389)讨论调整配置时说 “we are breaking users configs anyway”。这是迁移风险预判。浮屿应把持久设置键留在清单一侧，即使换宿主也读得到。

#### 15. Deno · 能找到 npm 包只是第一步

- **分工与运行。** [工作区，5、22–27、65](https://raw.githubusercontent.com/denoland/deno/main/Cargo.toml)分 cli、runtime、ext/node 和 ext/napi。Node 兼容属于 Deno 运行时。这里看模块加载，没有独立的桌面插件协议。
- **演进。** [兼容说明](https://docs.deno.com/runtime/fundamentals/node/)分开写内置模块、node_modules 布局、原生扩展和安装脚本。即便能解析包名，依赖可能还需要本地目录或构建步骤。
- **作者路径。** [init](https://docs.deno.com/runtime/reference/cli/init/)建项目，[run 的 watch 模式](https://docs.deno.com/runtime/reference/cli/run/)监听重跑，[Inspector](https://docs.deno.com/runtime/fundamentals/debugging/)调试，[publish](https://docs.deno.com/runtime/reference/cli/publish/)发 JSR。它们适用于程序或模块。
- **教训。** [Deno 2 候选版说明](https://deno.com/blog/v2.0-release-candidate)在讨论不用本地依赖目录时提醒 “frameworks that expect a `node_modules` directory will not work”。浮屿应在干净目录试最终包，避免误用开发机上的依赖。

#### 16. Bun · 把热重载、重启和兼容度分开写

- **分工与运行。** 源码可对照 [src/js/node/fs.ts，1–16](https://raw.githubusercontent.com/oven-sh/bun/main/src/js/node/fs.ts) 和 [src/js/builtins/BundlerPlugin.ts](https://github.com/oven-sh/bun/blob/main/src/js/builtins/BundlerPlugin.ts)。前者实现 Node 模块接口，后者处理构建插件。[插件](https://bun.com/docs/runtime/plugins)在 Bun 加载或构建模块时注册 setup、onLoad 等回调。
- **演进。** [Node 兼容表](https://bun.com/docs/runtime/nodejs-compat)按模块列出差异。[1.4 公告](https://bun.sh/blog/bun-v1.4)说明继续引入 Node 的测试。构建插件回调的长期二进制兼容承诺未核实。
- **作者路径。** [init](https://bun.com/docs/runtime/templating/init)建项目，[watch 重启进程，hot 在进程内重载](https://bun.com/docs/runtime/watch-mode)。用 [Inspector](https://bun.com/docs/runtime/debugger) 调试，用 [publish](https://bun.com/docs/pm/cli/publish) 发布包。热换保留的状态要单独验证。
- **教训。** [Bun 1.4 公告](https://bun.sh/blog/bun-v1.4)直说 “Bun is not 100% compatible with Node.js yet.” 浮屿既然承诺 Node，就用官方 Node 验收。兼容表适合用来说明旧浮屿 API 的覆盖程度。

## 值得马上学的

按能替第三方省掉多少返工排序。下列路径从 `src/fuyu/` 算。写「新增」的是提案。各项的通过条件都还没实测。

### 1. 先把作者能做什么摆出来

建议改 `sdk/api/`、`sdk/view/`、`sdk/cli/`、`sdk/fixtures/`，新增 `sdk/node/`。学 VS Code 的贡献点、Raycast 的模板、Flow 的协议教训。

- 新项目只选一次写法。Rust 继续用 Cargo。Node 允许从旧版 package.json 的 fuyu 段开始。两边构建后都交同一种 plugin.toml，市场按版本读 runtime。旧版入口导入时补上 node，转换前后核对 id、版本、命令和设置键。两份清单冲突就指出字段，别静默覆盖。
- 给作者一张兼容表。按「服务调用、订阅、命令、设置 schema、声明式视图、React 窗口」逐行标明能直接用、需转换或未支持。每项附最小项目和真实报错。保留旧版 Node 的调用写法，由适配器翻成公共消息。新版工程不引用旧目录。
- 做两个同题样例。各有一条命令、一个带条件显示的设置、一张能点选的列表。再拿前面三种旧包做导入样例。用同样的输入比设置、视图、事件和错误。命令清单、设置、贡献点沿用 `sdk/api/src/manifest.rs:22–65,91–110,163–175`。
- **先定兼容目标。** 建议把「旧版源码可继续开发」和「已发 .fuyu 包原样安装」列为两项。后者还涉及旧清单、目录格式和窗口实现。若要求原样加载 React 界面，必须在对外承诺前验证窗口方案。不能把一个能运行的 host 当成整包验收。

### 2. 复用内核的启动、取消和停用流程

建议改 `app/kernel/src/`、`app/sandbox/src/`、`app/fuyu/src/`。学 Nushell 的握手、Ulauncher 的单独调试和 Zellij 的旧包兼容约定。

1. 让 Package 读出「只有声明」「Wasm 文件」「Node 入口」三种结果。声明了入口却缺文件时直接报错。Launch 带着解析好的入口交给 Runner。让 `app/fuyu/src/engine.rs:225–233` 组装分派，内核不依赖两种执行器。
2. 再核对 `app/kernel/src/unit/phase.rs:101–107,639–653,711–714` 的首次启动、试装和回退。三处都按同一份入口判断。`app/kernel/src/install.rs:160–175` 的服务登记、`app/kernel/src/roster.rs:118–122` 的启用判断也要一起接通。
3. 沿用 `sdk/api/src/message.rs:68–98` 的调用、取消、绘制、设置和停止消息。Node 侧把协议与日志分流。明确消息长度、请求编号、超时和取消。特别验 `u64` 编号超过 JS 安全整数范围时的往返，可在 Node 适配层做无损转换。
4. 先按**所有 Node 插件共用一个独立宿主进程**估算。它和 Rust 沙箱分开，复用 `app/kernel/src/runner.rs:31–47` 的终止通知。退出时只结束该进程内的调用，按 `sdk/api/src/contract.rs:35–49` 返回中断原因。执行结果未知时不自动重放写操作。旧实例迟到的回包要丢弃，参考 `app/kernel/src/unit/phase.rs:166–172`。

**代价和取舍。** 共享一份 Node 安装与共享一个进程可以分开决定。共享进程里，一个插件拖住事件循环可能影响其他 Node 插件。建议先让两个 Node 插件同时工作，再结束宿主进程，按下表验收。若要求 Node 插件之间也互不影响，改成每插件一进程，再量启动耗时和内存。没有测量数据前不填预算。

### 3. 让设置和市场在运行时缺席时也能用

建议改 `app/shell/settings/src/`、`app/market/src/market/`、`app/fuyu/src/`。学 Zed 的版本教训、Lapce 的停用管理、Obsidian 的兼容选版。

- **菜单。** 已装、市场、插件设置、排错都从宿主打开。沿用 `app/shell/settings/src/pages.rs:327–354` 的按插件分组和已修改项、`app/shell/settings/src/spec.rs:17–22` 的表单、`app/shell/settings/src/window/find.rs:16–34` 的搜索分组。搜索结果要能跳到插件和字段。停用时保留名称、类型、错误、启用和移除，不能运行的操作显示原因。检查中英文长标题、窄窗、键盘焦点和返回位置。
- **搜索。** `app/shell/settings/src/window/hits.rs:39–80` 用中英文标题、简介和 id 匹配插件，没把类型单列进去。让搜索「Node 插件」也能命中简介没提 Node 的插件。已装结果跳设置，未装结果跳市场。
- **版本。** `app/market/src/market/choose.rs:24–29,51–72` 已考虑系统、最低浮屿版本、所需能力和自动更新的运行时过滤。`app/market/src/market/putting.rs:47–65` 区分手动与自动。建议在同一位置显示「已装 1.0 · Rust 插件」「可更新 2.0 · Node 插件」。跨类型先让用户看见下载成本，别在后台第一次下载 Node。若目标版不适用，列出原因和仍可装的版本。
- **首次安装。** 安装包不带 Node 或官方插件。首个 Node 插件安装前，按系统和架构选定官方发行包，下载到临时目录，校验固定哈希后再启用。并发安装共用一份下载。展示进度、取消、重试。离线或校验失败保留旧版本。市场、手动安装、开发加载共用准备逻辑。第一次需要执行 Node 插件代码时才启动进程，最后一个停用或卸载后退出。
- **边界。** `app/market/src/market/fetch.rs:12–17,34–47` 有网络和下载描述，`app/market/src/market/putting.rs:135–165` 有安装前核对。把运行时准备放在允许联网的一侧。旧版[下载设计](../../architecture/plugins/v3-node-runtime.md)第 3–11 行会先找系统 Node。新版建议固定官方版本，避免同一插件因电脑不同而换行为。

### 4. 让作者看见从保存到屏幕的每一步

建议改 `sdk/cli/`、`app/render/`、`app/kit/examples/gallery/` 和 `app/shell/settings/src/window/`。学 GPUI Kit 的样例、Raycast 的反馈、Extism 的成品调用。

- 复用 `plugin dev`。分开显示「等编译」「已产出」「主程序已接收」「插件已就绪」「页面已画出」。给每次构建一个编号，失败保留上次可用页面并标明旧版本。`sdk/cli/tests/scaffold.rs:65–101` 的样例先写好 dist 再验证打包。下一份样例从未构建的 Node 项目开始。
- `app/kit/examples/gallery/main.rs:11–23` 已有列页、截图、滚动、高对比度入口。保留纯控件展示。另在 `app/render/` 用两种插件的同一份数据展示加载、空、失败和成功四态。标出节点路径、重复 id 和触发动作。别让 kit 反过来依赖 SDK。
- `app/kernel/src/diagnostics.rs:87–115,130–159` 已整理日志，`app/shell/settings/src/desk.rs:184–198` 已取插件记录。给作者补运行时版本、激活原因、最后一条失败消息和源码位置。Node 开发模式可单独附加调试器。Rust 至少能用固定消息复现，明确区别于 Wasm 源码断点。

### 5. 把升级承诺带到发布前

建议改 `sdk/api/`、`sdk/contracts/`、`sdk/fixtures/`、`sdk/cli/` 和 `app/market/`。学 VS Code 的实验接口和 Zellij 的兼容约定。

- 分开记录插件版本、最低浮屿版本、消息协议、服务契约和实际运行时版本。`src/fuyu/AGENTS.md:37–42` 规定 M5 起契约只加不改。可选字段给缺省值，删字段、改语义或改必填项才另开版本。实验项允许本地试，正式发布前逐项指出替代方案。
- 每次发布拿同一批样例做三件事。让新宿主运行旧成品，用新开发包构建旧源码，再看旧宿主遇到新包时能否选旧版或明确拒绝。对同一个包检查本地构建、目录、安装和更新，核对类型、入口、设置和最低版本。每次更新都过自动检查。人工看首次上架、切换类型和可见行为变化。
- 作者看到的错误至少有文件、字段、原因和修法。例如「package.json 的 fuyu.host 指向 dist/host.js，包内没找到。请先构建宿主入口」。界面给中英文，日志保留稳定错误码。

### 第一轮怎么验

以下场景待实现者验证。建议把样例放在 `sdk/fixtures/`，不随安装包发布。

| 操作 | 该看到什么 |
|---|---|
| 新装浮屿，打开市场、搜索、改主程序设置，再装 Rust 样例 | 两种类型都能查到。全程没有 Node 下载或进程，Rust 样例正常响应。 |
| 同时安装两个 Node 样例，断网一次再重试 | 同一版本只准备一份运行时。失败时能重试，Rust 样例不受影响。完成后可分别停用和移除。 |
| 用两种样例改同一类设置，再点命令 | 首次启动拿到最新值。列表选择、取消、切语言和再次打开的结果一致。 |
| 故意改坏 Node 入口，再改好，连续重载两次 | 看得到具体文件和本次构建编号。旧页有提示。恢复后点一次只执行一次，旧监听没有留下。 |
| 把同一 id 的更新从 Rust 改为 Node，再让试装失败 | 安装前能看到类型变化。旧版本仍可用，设置和快捷键不丢。 |
| 两个 Node 样例工作时结束宿主，恢复后逐个停用 | 两个样例都能报告中断并恢复。主程序和 Rust 样例继续响应。最后没有残留 Node 进程。 |

## 以后再说的

也按收益排。每项给一个值得重看的信号。

1. **细分 Node 进程。** 在 `app/sandbox/` 记录按插件归因的卡顿、重启和内存。若实测共享进程经常连累其他插件，再试按插件分进程。先问清隔离目标，别把进程数写进作者 API。
2. **多代协议适配。** `sdk/api/` 和 `app/kernel/` 先保留旧消息。第一次遇到必须破坏兼容的改动，再像 Zed 一样集中做版本转换。先用相同样例对比编码成本，再决定是否引入 Protobuf。
3. **更复杂的界面和调试器。** `sdk/view/` 与 `app/render/` 先收集作者做不出的页面。多个样例都缺同一种交互时再补公共控件。`sdk/cli/` 先有可重放的错误，再按实际需求加 Wasm 源码断点。旧 React 窗口是否要求原样运行要现在定，不能靠以后补控件代替答案。

## 不要学的

按避免返工的收益排。

1. **不要做两套插件界面。** `app/shell/settings/` 和 `app/render/` 不分 Rust 页、Node 页。运行时只决定执行方式。别让主程序通过具体插件名决定布局，也别为演示方便把业务塞进安装包。
2. **不要照搬 Tauri 的 capability 表。** `sdk/api/` 只写插件需要的接口和版本，`app/market/` 解释缺哪项。按用户决定不设权限，不在设置里加授权菜单。进程分离只用来划清崩溃影响范围。
3. **不要像 Ulauncher 5.x 那样全量唤醒，也不要默认用 Deno 或 Bun 代替 Node。** `app/fuyu/` 和 `app/sandbox/` 按需启动，`sdk/node/` 对照官方 Node 做兼容。空白安装和只用 Rust 时都应没有 Node 进程。
4. **不要让主程序每发一次版都要求插件重编。** `sdk/contracts/` 按接口演进，`app/market/` 按实际需求选版。编译器换版、SDK 换版和用户必须换插件是三个判断。

## 最后单看目录，建议保留骨架，只搬一份说明

**分得好的地方。** `Cargo.toml:1–14` 和 `app/Cargo.toml:1–26` 已把作者工作区与主程序分开。`src/fuyu/AGENTS.md:5–15` 约束 SDK、插件和主程序的引用方向。`app/AGENTS.md:5–18` 把界面链和系统能力分开。仓库根 `scripts/check/check-rust-crates.mjs:27–52` 还检查了引用。继续保留 app、sdk、plugins 三个顶层。无需仿照 Zed 把所有包改成 crates 平铺。

| 容易难受的地方 | 最小处理 | 为什么值得 |
|---|---|---|
| `sdk/templates/README.md:1–3` 把这里标作模板目录，`sdk/cli/src/new.rs:11–22` 实际嵌入的是 sdk/cli/template。 | 只把前者的说明移到 `sdk/cli/template/README.md`，原处留链接。新增 Node 模板放 `sdk/cli/template/node/`。Rust 模板原地不动。 | 作者找得到入口，现有 include_str 路径不变。先搬说明，再加模板。 |
| `app/sandbox/` 和具体 Wasm 实现靠得很近，`app/fuyu/src/engine.rs:227` 又直接注入 Sandbox。 | 在 `app/sandbox/src/node/` 新增进程适配。已有 Wasm 文件不搬。入口按 Launch 分派。下载交给允许联网的上层，执行器只接收准备好的路径。 | 现有引用检查第 28、46–51 行已允许 sandbox 引内核。无需加一个未登记的 app 包，也无需让内核依赖执行器。 |
| 第二套作者 SDK 容易复制一份清单、错误码和控件定义。 | 在 `sdk/node/` 放作者接口与生成的类型，`sdk/api/`、`sdk/view/` 保留格式定义，`sdk/fixtures/` 放共享样例。主程序专用的进程入口留在 app 一侧。 | 两边能用同一批数据发现差异。MIT 与主程序的代码边界也清楚。 |

**许可边界。** 仓库根 `packages/plugin-services/package.json:6` 和 `packages/plugin-view/package.json:6` 标了 MIT。按 `src/fuyu/AGENTS.md:13–15`，可以核对来源后借用这两处，其他旧版 AGPL 实现不能搬进 MIT SDK。此次没有复制代码。

**实施前要定两件事。** 旧包兼容是否包括无需修改就能运行的 React 窗口？「Node 插件单独一个进程」是把所有 Node 插件和主程序隔开，还是还要把每个 Node 插件彼此隔开？第一项影响窗口技术，第二项影响资源预算。这两项不会阻塞共同清单、设置表单和开发样例。

