---
status: active
last_reviewed: 2026-12-30
---

# 架构总览

本文描述 浮屿 / Fuyu 的运行时架构、平台层、前端依赖方向和仓库目录。

仓库里有两个同时在发、互不影响的桌面版：

| | Fuyu（正式版） | Fuyu Next（纯 Rust 新版，抢先试用） |
|---|---|---|
| 代码 | `src/desktop/` | `src/fuyu/` |
| 界面 | React 跑在系统 WebView 里（Tauri 2） | GPUI 原生绘制，没有网页 |
| 功能 | 内置功能加第 3 版插件 | 主程序里没有具体功能，全由第 4 版插件提供 |
| 标识 | `com.tixxin.fuyu` | `com.tixxin.fuyu-next` |
| 版本标签 | `v<版本>` | `next-v<版本>` |

「Fuyu Next 的架构」一节讲新版，本文其余各节讲正式版。

目录地图见 [src-map.md](src-map.md) 和 [src-tauri-map.md](src-tauri-map.md)，对外契约见 [contracts.md](contracts.md)，结构重构时旧文件到新位置的对照见 [migration-map.md](history/migration-map.md)。编码规则见 [AGENTS.md](../../AGENTS.md)、[src/desktop/ui/AGENTS.md](../../src/desktop/ui/AGENTS.md) 和 [src/desktop/tauri/AGENTS.md](../../src/desktop/tauri/AGENTS.md)，迁移步骤见 [refactor-plan.md](history/refactor-plan.md)，插件系统（第 3 版，万物皆插件）的方案见 [v3-everything-plugin.md](plugins/v3-everything-plugin.md)，协议和边界见 [v3-boundary.md](plugins/v3-boundary.md)。

## Fuyu Next 的架构

```text
插件（sdk/ 写的，Rust 编成 .wasm，Node 打成 .mjs）
  │ 只交界面树和动作，用服务名调能力
  ▼
sandbox：插件进程。Rust 插件跑在 wasmi 里；Node 插件共用一个 Node 进程，每个插件一个 Worker
  ▼
kernel：插件启停、服务和事件、接入点、谁当家、设置和快捷键
  ├─ system/：系统能力（文件、联网、剪贴板、截屏、通知……），契约在 sdk/system/
  ├─ market/：市场目录、验签、装卸和更新，按需下载 Node，主程序自己的更新
  └─ render/ → kit/：把界面树画成 GPUI 组件；窗口、岛和设置在 shell/，入口在 fuyu/
```

- 三个文件夹互相隔开：`app/` 看不见插件，`plugins/` 只能引 `sdk/`，`sdk/` 谁都不引。由 `scripts/check/check-rust-crates.mjs` 检查。
- 安装包不带插件，也不带 Node。插件从市场或 `.fuyu` 文件装，第一次装 Node 插件时才下载 Node。
- 官方插件和第三方插件用同一套接口，不设插件权限；调用没写进清单 `uses` 的服务会被拒绝（错误码 `undeclared`）。

包的引用方向见 [src/fuyu/app/AGENTS.md](../../src/fuyu/app/AGENTS.md)，目录见 [rust-rewrite/layout.md](rust-rewrite/layout.md)，插件能放在哪见 [plugins/v4-everything.md](plugins/v4-everything.md)，三种打包身份见 [打包说明](../../src/fuyu/app/packaging/README.md)。

## 运行时架构（Fuyu）

```text
┌──────────── WebView2 / WKWebView（同一前端包，按 ?window= 分发）────────────────┐
│  main：悬浮岛    translation：快捷翻译    settings：设置                        │
│  side-left / side-right：屏幕左右侧边翼（?window=side&edge=left|right，C182）   │
│  desktop-widgets：桌面组件画布（?window=desktop-widgets，Windows 原型，C233）   │
│  clipboard：剪贴板    clipboard-preview：剪贴板的空格预览（不抢焦点）           │
│  onboarding：新手引导（新装第一次启动时打开）    tray-menu：托盘 / 菜单栏卡片   │
│  screenshot-<n>：截图选区（每个显示器一个）    pin-<n>：贴到屏幕上的截图        │
│  drag-grid：拖岛时的中线辅助线（透明、鼠标穿透，拖岛时创建、松手销毁）          │
│  plugin-window-<n>：第 3 版插件的独立窗口（windows/v1）                         │
│  plugin-try-<n>：插件市场「试用」的试用窗口（卡住只卡它自己，E77.8.5）          │
│  taskbar-lyrics：Win11 任务栏上的歌词条（自己向内核取数据，C154.3）             │
└────────────┬────────────────────────────────────────────────────────────────────┘
             │ invoke（命令，请求/响应）        ▲ emit / emit_to（事件，后端主动推送）
             ▼                                │
┌──────────────────────────────── Rust（Tauri 2）──────────────────────────────────────┐
│  共享内核 crates/fuyu-kernel（不依赖 Tauri）：命令表、设置、提醒出口、同步和各领域   │
│  的后台逻辑；系统调用在 crates/fuyu-platform。下面的模块在外壳里多半只剩命令薄层。   │
│  岛窗口可以关掉（设置 → 通用 → 桌面上显示什么），这些后台照常运行。                  │
│  lib.rs 组装：插件 / setup / 托盘 / collect_commands!（汇总各模块 tauri_commands!）  │
│  plugin_kernel：第 3 版插件宿主的看护（找 Node、拉起宿主、内置插件开关、后台起停）   │
│  领域模块：island · side_dock · desktop_widgets · todos · calendar · timer           │
│           media_control · lyrics · theme_market（主题市场）· custom_fonts            │
│           clipboard_history · file_shelf · screenshot · recording（录屏）            │
│           voice_input（本机语音识别）· sync（跨设备同步）· wallpaper（壁纸给玻璃用） │
│           agent_status · agent_approval · phone_push · claude_usage（用量环）        │
│           pets（只读的 Codex Pets 宠物包）                                           │
│           ssh_tunnel（内置插件：每台主机一条常驻 ssh -R，把本机代理借给服务器）      │
│           cc_connect（内置插件：找 cc-connect、读它的会话列表，经它把推送发到手机）  │
│           local_api（127.0.0.1 HTTP，内置插件 local-api）                            │
│           mail · qq_notifications · wechat_reminders · im_sources（其他聊天软件）    │
│           toast_notifications（系统通知的共享轮询）· translation · settings_window   │
│           app_notices（内置插件：勾选应用的 Windows 通知弹到岛上）                   │
│           tray_menu · onboarding_window · device_use · system_levels · device_events │
│           system · rename_migration · taskbar_host（把窗口挂到 Win11 任务栏上）      │
│           taskbar_lyrics（任务栏歌词条窗口的创建、显示和隐藏）                       │
│           system_widgets（面板组件的 CPU、内存、网速、电池和快捷启动）               │
│           caps_lock（大写锁定提示）· bluetooth_access（Mac 上的蓝牙权限）            │
│           coexist（开发版和正式版谁让谁）· plugin_try_window（插件市场的试用窗口）   │
│  后台服务：IMAP IDLE 收信、剪贴板监听、通知监听、微信窗口闪烁检测、鼠标穿透循环      │
└────────────┬─────────────────────────────────────────────────────────────────────────┘
             ▼
   Windows：Win32 / WinRT（SMTC 媒体、音频端点、通知监听、注册表、窗口）、凭据管理器
   macOS（适配中，G1）：平台层 macos/、钥匙串；暂不支持的模块编译成 unsupported 空实现
```

插件平台第 3 版（E36）：开发版、测试版和正式版均默认启动宿主，设 `FUYU_PLUGINS_V3=0` 关掉（E54）；正式版和 `pnpm build:exe` 用资源目录里的 `plugins-v3/host` 和 `plugins-v3/builtins`，开发版用仓库里的源码。Rust 的 `plugin_kernel` 用基座 crate `src/desktop/tauri/crates/plugin-base` 找电脑上的 Node（没有就下载到数据目录的 `runtime/`，下载进度和失败显示在设置的插件页，失败了在那里重试），拉起没有界面的宿主进程（`packages/plugin-base` 的 host，跑 `vendor/cordis` 内核），标准输入输出上走 JSON-RPC、心跳、退避重启，用作业对象 / 进程组管住它。窗口经本机 WebSocket（令牌、来源核对、快照和序号）连宿主，插件的界面文件和 React 转接模块由自定义协议 `fuyu-plugin` 提供，前端一侧在 `src/desktop/ui/features/plugin-kernel/`。协议和边界见 [v3-boundary.md](plugins/v3-boundary.md)，进度见 [v3-progress.md](plugins/v3-progress.md)。第 2 版插件宿主（`plugin_host`）已删除，只剩 `plugin_kernel/v2_migration.rs`（第 2 版插件）和 `v2_builtins.rs`（第 2 版里内置功能的开关和配置）读旧数据帮老用户迁移。

岛和设置窗口的界面经插槽拼装（E36.2，第 2 阶段；E125.1 起次级窗口按窗口范围与功能开关懒加载）：`src/desktop/ui/features/plugin-kernel/slots.ts` 给每个窗口一份不依赖宿主的注册表。主岛窗口经 `windows/island/slots/builtins.ts` 与 `pluginFiles.ts` 的 6 条 eager glob 同步引入全部功能的 `plugin/{island,runners,line,side,overlay,widget}.tsx`（不登记懒加载占位、首帧前不等 `get_builtin_plugins`，但 `slots.ts` 与 `services.ts` 在所有窗口都会先按本地开关快照 `fuyu-builtin-switches-cache` 隐藏已关功能，避免主岛收起条首帧闪出已关项；缓存缺失新键时回退 `features/builtins.json` 的 `defaultOff`），外壳自己的项留在 `windows/island/slots/`；另外三个次级窗口按需加载：设置窗口（E36.3.26 起）在 `windows/settings/slots/featureSettings.ts` 按 `settingsManifest.ts` 同步登记轻量占位、启动仅预加载含 `settings.runner/v1` 的功能根而将其余分类与分节的 `features/<领域>/plugin/settings.tsx` 推迟到对应设置页挂载时按开关懒加载，窗口自己的页面留在 `categories.tsx`；侧边翼（`sideDockBuiltins.ts`）与桌面画布（`desktopBuiltins.ts`）经 `pageBuiltins.ts`、`widgetBuiltins.ts`、`runnerBuiltins.ts`（对照 `runnerManifest.ts`）按目录字母序同步登记轻量元数据占位，再由 `features/plugin-kernel/builtinSlotLoader.ts` 按需加载（侧边翼收起态常挂 `dockPages` 所需 runner 以保持把手状态点实时联动，抽屉页面与自定义面板组件按展开页懒加载；桌面画布只加载已放置卡片的小组件与 runner；`defineSlot().add()` 保证懒加载占位绝不覆盖已登记真项，真实模块替换同拥有者占位时在 `SlotRegistry` 里保留原序位；这三个次级窗口关掉功能后不再请求对应 chunk，命中本地开关快照 `fuyu-builtin-switches-cache` 时首帧不等待 `get_builtin_plugins` 直接渲染，真值到达后自动增删对账，无缓存时最多等待 1.5 秒；若罕见遇到旧缓存记为关、内核真值为开且 `get_builtin_plugins` 失败或一直未返回，该功能在本次窗口会话内保持隐藏）；岛的形状（收起条主行和宽度、贴边保持、弹出、侧边岛的行、提醒）由各功能的 runner 往 `plugin-kernel/islandContributions.ts` 的贡献表里交，外壳只读汇总，不 import 功能（E36.3.51，规则见 [v3-boundary.md](plugins/v3-boundary.md)「岛的贡献表」）；功能只从 `features/plugin-kernel/`（`slots.ts`、`settingsSlots.ts`、`settingsCategories.ts`）拿句柄，不 import 窗口（`tests/unit/settings/feature-boundaries.test.mjs` 检查）；由 `SlotView` 渲染（内置项不加外层，第三方插件的项包 `.plugin-slot`，每项有自己的错误边界）。不设 `FUYU_PLUGINS_V3` 时也走这条路。插槽的名单和规则在 `@fuyu/plugin-base/protocol` 的 `SLOTS`，见 [v3-boundary.md](plugins/v3-boundary.md)「插槽」。

### 平台层

- 系统 API 的 `unsafe` 调用只放在平台层：不依赖 Tauri 的共享平台包 `src/desktop/tauri/crates/fuyu-platform/src/{win32,macos}/`，以及留守 Tauri 壳层的 `src/desktop/tauri/src/{win32,macos}/`（决定 M10；工作区另有 `crates/sherpa-runtime` 一处例外）。不依赖 Tauri 的错误、原子写文件、家目录解析与日志脱敏抽在 `src/desktop/tauri/crates/fuyu-base/`（禁止 `unsafe`），不依赖 Tauri 的内核命令表、事件/设置/提醒出口/内置插件开关底座（`foundation`）与已迁出领域模块（待办、同步核心等）在 `src/desktop/tauri/crates/fuyu-kernel/`（禁止 `unsafe`），依赖方向为 `fuyu-platform -> fuyu-base`、`fuyu-kernel -> fuyu-base`（`tests/unit/settings/feature-boundaries.test.mjs` 守住三包不依赖 Tauri）。业务模块不直接调系统 API。
- 两个平台都有的能力（进程树、进程启动时间、可执行文件路径、进程环境变量、程序图标、作业对象、提示音等）在 `win32/` 和 `macos/` 里用同名模块和同样的函数签名，业务代码经 `src/desktop/tauri/src/platform.rs`（重导出 `fuyu_platform::platform`）引用，不写 `cfg`。
- 只在 Windows 上有的模块，在 `lib.rs`（或所在模块的 `mod` 声明）上用 `#[cfg_attr(not(windows), path = "…unsupported.rs")]` 换成 Mac 上的空实现：命令名、参数和其他模块用到的函数保持不变，命令返回错误码 `platform.unsupported`（`user_error::unsupported_commands!` 批量生成）或无害的默认值。Windows 上原文件一行不改。
- 只差几处的文件在原处用 `#[cfg(windows)]` / `#[cfg(not(windows))]` 写两份函数。
- 各功能在每个平台上的状态见 [platforms.md](platforms.md)，迁移表见 [macos-port-plan.md](macos-port-plan.md)「第 0 步的迁移表」。

各项数据存在哪里见 [data-storage.md](data-storage.md)。

## 目标结构

前端和 Rust 的目录树，以及各目录的职责，分别见 [src-map.md](src-map.md) 和 [src-tauri-map.md](src-tauri-map.md)；顶层分层和写法规则见 [src/desktop/ui/AGENTS.md](../../src/desktop/ui/AGENTS.md#目标结构) 和 [src/desktop/tauri/AGENTS.md](../../src/desktop/tauri/AGENTS.md#目标结构)。结构重构时旧文件到新位置的对照在 [history/migration-map.md](history/migration-map.md)。

### 前端依赖方向

```text
main.tsx → windows/ → features/ → components/、lib/、utils/、i18n/、styles/
```

功能之间不直接 import（插件平台第 3 版的要求，见 [v3-phase3-plan.md](history/v3-phase3-plan.md)「关键设计」第 4 条）。不属于任何一个功能的共享代码在 E36.3.24 与 E36.3.50 上提了：岛屿设置的模型（含日历 `calendarSettings.ts`、歌词 `lyricsSettings.ts`、Agent `agentSettings.ts` 的设置字段与默认值）在 `lib/settings/`，待办项目的类型与规整在 `lib/todo-projects/`，主题、强调色和动效在 `lib/theme/`，快捷键工具在 `lib/shortcut/`，设置文件和备份在 `lib/settings-backup/`，系统权限在 `lib/system-permissions/`，设置页共用的分节在 `windows/settings/sections/`，岛的「第一次」提示在 `windows/island/first-hints/`；原来的 `features/appearance`、`settings-backup`、`system-permissions`、`first-hints` 不再存在。`scripts/check/feature-boundary-allowlist.json` 已在 E36.3.50 清零，由 `tests/unit/settings/feature-boundaries.test.mjs` 守住零跨功能 import 和零下层反向 import。

## 仓库目录

根 [AGENTS.md](../../AGENTS.md)「目录总览」每个目录只写一行用途，下面是其中几个目录的细节。

- `src/`：按应用分。`fuyu/` 纯 Rust 新版（`app/` 主程序、`sdk/` 插件开发包、`plugins/` 官方插件，两个 Cargo 工作区，见 [rust-rewrite/layout.md](rust-rewrite/layout.md)；其中 `sdk/wasm-opt/` 只在构建时压插件体积，不进安装包），`desktop/ui/` 正式版的 React 界面，`desktop/tauri/` 正式版的 Tauri / Rust（Cargo 工作区根，构建缓存在它的 `target/`；`crates/` 含 `fuyu-base`、`fuyu-platform`、`fuyu-kernel`、`plugin-base`、`plugin-base-macros`、`fuyu-cli`、`sherpa-runtime`），`website/` 官网，`mobile/` 手机 App（E113.6 起），`video/` 宣传视频，`bot/` QQ 机器人插件。`packages/`、`plugins/`、`tests/` 服务所有端，不放进 `src/`。搬迁经过见 [src-layout-plan.md](history/src-layout-plan.md)。
- `vendor/`：拷进仓库的第三方代码。`cordis/` 是插件平台第 3 版的内核（Cordis 的 6 个包，npm 构建产物）。不受行数和「不写注释」的约束；版本、上游提交和本地改动记在 [vendor/README.md](../../vendor/README.md)。
- `packages/`：不进入岛屿的发布产物。
  - `plugin-base`：插件平台第 3 版的基座（宿主、插件接口、协议）；不能 import `src/`，有测试检查。
  - 插件开发者工具（pnpm workspace，第 3 版）：`plugin-cli`（命令行，npm 上发成 `fuyu-plugin` 2.x）、`create-plugin`（脚手架，发成 `create-fuyu-plugin` 2.x）、`plugin-manifest`、`plugin-market`、`plugin-review`、`plugin-services`。第 2 版的 SDK、脚手架和 PowerShell 模块已在 E36.6.6 删除。
  - `vscode-extension`：切到会话终端的 VS Code 扩展，不在 workspace 里，`pnpm dlx @vscode/vsce package --no-dependencies` 打包。
  - `mobile-relay`：手机远控的零依赖无状态 E2EE 盲中继与 Docker Compose 一键自托管部署包（E113.4），不在 workspace 里，单测由根 `pnpm test` 自动覆盖。
  - `mobile-client`：手机远控的共享协议包（E113.5）：ECDH 握手与 AES-256-GCM 防重放帧、一次性配对码、局域网 → Tailscale → 中继三路选路、桌面网关；只用 WebCrypto，手机 App 和桌面插件共用，`node` 子路径是桌面直连的 WebSocket 服务端。不在 workspace 里，官方插件 `@fuyu/mobile-bridge` 按相对路径打进自己的产物，单测由根 `pnpm test` 自动覆盖。
  - `own-data-file`：官方插件读写自己数据目录里用户内容的那一份代码：一时读不出就不写、过一会儿再读，坏了改名留底、有备份用备份，写入先写临时文件再改名。只用 `node:fs`，插件按相对路径引用、打包时带进去；第三方插件的公开接口里没有它。
  - `jellyfish-pixel`：像素画风水母的造型、表情动作、上色和取格子（C177 的六种像素画风），只产出逐格颜色，不碰浏览器和画布。桌面岛（`src/desktop/ui/components/jellyfish/pixel/` 用画布画）和手机 App（用 SVG 画）按相对路径共用，不在 workspace 里，单测在 `tests/unit/island/`。
- `plugins/`：插件市场，不进入发布产物。
  - `v3/official/` 第 3 版的官方插件。
  - 冻结的第 2 版市场，只给切换到 `TixXin/fuyu-plugins` 之前发布的旧岛屿读，内容不再改（E36.6.6）：`index.json` 与 `index.json.sig` 索引，`revoked.json` 与 `revoked.json.sig` 撤销名单，`packages/` 已签名的 zip；`signing-keys.json`（旧岛屿编译进去的可信公钥）、`legacy-index-key.json`（给索引签名的旧密钥）、`author-key.json`（官方作者公钥）。紧急撤销时用 `pnpm plugins:resign` 重签，见 [market-ops.md](plugins/market-ops.md)。第 2 版的示例插件、草稿、单文件 SDK 和协议描述已删除。
- `scripts/`：
  - `next/` Fuyu Next 的开发监听（`pnpm dev:next`）、市场打包和内存测量；它的发版在 `release/next/`（`pnpm release:next`）。
  - `release/` 发布、签名与 `latest.json` 生成；`msix/` 打 Microsoft Store 的 MSIX 包（`pnpm msix`，清单模板和商店身份在 `src/desktop/tauri/msix/`，D116）；`readme/` 生成仓库首页 README 用的 SVG；`plugins/` 冻结的第 2 版市场的重签；`plugins-v3/` 第 3 版的内置插件构建、宿主打包和 npm SDK 打包。
  - `mq/` 攒批开 PR 合入（`pnpm mq:*` 和 pre-push 检查）；`island-lab/` 岛屿实验台（`pnpm lab`）；`progress/` 进度汇总（`pnpm progress`）。
  - `githooks/` git 钩子（`core.hooksPath` 指向这里，`pnpm install` 时由同目录的 `install-git-hooks.mjs` 设置，之前设成 `.githooks` 的会自动改过来）：
    - `pre-push`：合并队列的推送保护与检查。
    - `pre-commit`：在 `main` 上提交必须写文件名（`git commit -- <文件>`），免得带走别的会话暂存的改动；同步写到一半停了、文件还是旧内容时也拦（`pnpm mq:commit-part` 同样）。
    - `pre-rebase`：和另一台机器配了对时，不让在 `main` 上开始 rebase（含 `pull --rebase`），免得停在半途。
    - `reference-transaction`：不让 `main` 丢掉另一台机器已经有的提交（amend、rebase、reset），没和别的机器配对时不起作用。
    - `commit-msg`：拒绝 Claude 署名行（只管本仓库自己的提交，合入的外部 PR 可以带）。
  - 顶层不放文件，脚本按用途进子目录：`check/` 各项 `check:*` 检查和它们的放行名单；`build/` 构建与开发流程（`build:exe`、dev 前停止运行中的岛屿、设置搜索索引）；`regression/` 浏览器回归页运行器（`run-regression.mjs`）和 `test:changed`；`mq/` 里还有合并队列的检查（`land-check.mjs`）；门禁钩子（`gate/`，Claude Code 的 PreToolUse 钩子，登记在 `.claude/settings.json`：第一次改 `src/desktop/ui/`、`src/desktop/tauri/`、各家 AI 代理的接入点等之前拦一次，要求先读规则文件或加载 skill，见 [workflow/gate.md](workflow/gate.md)）。
- `src/video/`：宣传视频。真的前端加假后端在浏览器里跑，按时间表逐帧渲染成 MP4；自带 `package.json`，不在 workspace 里（用法见 [src/video/README.md](../../src/video/README.md)）；成片不进仓库。
- `src/bot/`：本项目的 QQ 机器人插件，不进入发布产物。`astrbot/` 下每个 AstrBot 插件一个目录（目录名就是插件名），跑在用户自己的 AstrBot + NapCat 上；第一个是 `astrbot_plugin_fuyu_release`，`pnpm release` 发布后把分享图推到 QQ。部署和本地测试见 [src/bot/README.md](../../src/bot/README.md)。
- `docs/`：按文档性质分目录，索引和各目录放什么见 [docs/README.md](../README.md)。`features/` 功能说明，`architecture/` 架构与契约（`agent/`、`plugins/` 内部设计，`history/` 做完的计划），`design/` 界面约定，`plugins/` 插件开发，`investigations/` 自己应用的排查与验收，`research/` 外部调研，`releases/` 发布说明，`assets/` 演示视频与图片，`tasks/` 任务（`README.md` 是规则，按编号首字母分文件夹，`0-archive/` 放已结束的）。

## 其他文档

- [data-storage.md](data-storage.md)：每项数据存在哪里、由哪个模块负责
- [contracts.md](contracts.md)：对外契约清单（localStorage key、事件、命令与文件格式）
- [migration-map.md](history/migration-map.md)：结构重构时旧文件到新位置的对照
