# 文档索引

按文档的性质分目录。同一个领域在不同目录里用同一个名字，例如功能说明 `features/file-shelf.md` 和界面约定 `design/file-shelf.md`。

## 先分清是哪个版本

仓库里有两个同时在发的桌面版，文档大多只讲其中一个：

| | Fuyu（正式版） | Fuyu Next（纯 Rust 新版，抢先试用） |
|---|---|---|
| 代码 | `src/desktop/`、`packages/`、`plugins/` | `src/fuyu/` |
| 先读 | [架构总览](architecture/overview.md) | [新版代码说明](../src/fuyu/README.md)、[目录结构](architecture/rust-rewrite/layout.md) |
| 设计 | `architecture/` 下除 `rust-rewrite/` 以外的 | [architecture/rust-rewrite/](architecture/rust-rewrite/) |
| 插件 | 第 3 版：[写插件](plugins/README.md)、[平台设计](architecture/plugins/v3-progress.md) | 第 4 版：[写插件](plugins/next/README.md)、[能放在哪](architecture/plugins/v4-everything.md) |
| 发布说明 | `releases/v<版本>.md` | `releases/next/v<版本>.md` |

`features/`、`design/`、`architecture/contracts/`、`architecture/data-storage.md` 和 `architecture/platforms.md` 讲的都是 Fuyu。例外都在 `design/` 里：[岛的锁定](design/island-lock.md)、[版本更新和关于页](design/updates-and-about.md)、`design/plugins-next/`、`design/settings-next/` 和 `design/island-notices/` 是 Fuyu Next 的。

## 目录

| 目录 | 放什么 | 不放什么 |
|---|---|---|
| [features/](features/) | 功能说明：怎么用、怎么接入、怎么配置（面向用户和维护者） | 设计取舍、排查过程 |
| [architecture/](architecture/) | 整体架构、对外契约、开发流程和还在做的大方案，逐份见[下面](#architecture-里有什么) | 单个功能的说明 |
| [design/](design/) | [界面设计约定](design/README.md)，按区域分文件；[品牌文案与 Slogan](design/brand-slogans.md) 收录中英文定稿、README 导语和场景用语 | 还没定的方案 |
| [plugins/](plugins/) | 给插件作者的对外文档，也显示在官网 fuyu.tix.xin/docs/。Fuyu 从 [plugins/README.md](plugins/README.md) 读起，Fuyu Next 从 [plugins/next/README.md](plugins/next/README.md) 读起 | 浮屿内部实现 |
| [investigations/](investigations/README.md) | 对**我们自己的应用**做的排查、技术验证、实测和验收，按主题分子文件夹 | 外部资料 |
| [research/](research/) | 对**外部**的调研：联网搜索、GitHub 项目、竞品和参考软件，按领域分子文件夹，规则见 [research/README.md](research/README.md) | 我们自己应用的实测 |
| [releases/](releases/) | 每个版本的发布说明，写法见 [releases/README.md](releases/README.md)；还没发的草稿用 `draft-` 开头；手机 App 上架材料在 [releases/mobile/](releases/mobile/README.md)，上线状态看 [launch-status](releases/mobile/launch-status.md) | |
| [readme/](readme/) | 仓库首页 README 的英文和其他语言版本 `README.<语言>.md`（根目录只放简体中文）；以中文版为准翻译，开头注明对应的中文版日期 | 截图和 SVG（在 `assets/readme/`） |
| [tasks/](tasks/) | 任务，规则见 [tasks/README.md](tasks/README.md) | |
| [assets/](assets/) | 演示视频和图片，[怎么重出](#readme-用的图) | |

顶层还有六份：

- [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)：第三方来源和按许可要求保留的声明，用到新的第三方代码或资源时在这里加一节。
- [privacy.md](privacy.md)：中英文隐私政策。
- [CODE_SIGNING_POLICY.md](CODE_SIGNING_POLICY.md)：Windows 代码签名政策，申请 SignPath Foundation 用，两份 README 都链到它。
- [faq.md](faq.md)：常见问题，群里问过、答过的，浮汐每周整理，维护者看过再合。
- [LESSONS.md](LESSONS.md)：开发会话和自动驾驶踩过的工程教训，浮汐复盘时更新。
- [IMPOSSIBLE.md](IMPOSSIBLE.md)：自动修复没能闭环、等新模型重跑的案例，浮汐复盘时更新。

## architecture 里有什么

### 现行的参考

| 文档 | 用来查什么 |
|---|---|
| [overview](architecture/overview.md) | 两个版本的运行时架构、平台层、依赖方向、仓库目录 |
| [src-map](architecture/src-map.md)、[src-tauri-map](architecture/src-tauri-map.md) | Fuyu 各目录和模块放什么，按名字搜一行，不用整份读 |
| [contracts](architecture/contracts.md) | 对外契约的索引，内容按主题分在 [contracts/](architecture/contracts/) 下 |
| [data-storage](architecture/data-storage.md) | 每项数据存在哪、由谁负责 |
| [platforms](architecture/platforms.md) | 各功能在 Windows / macOS 上的支持 |
| [todos-lifecycle](architecture/todos-lifecycle.md) | 待办与笔记的生命周期规格 |
| [profile](architecture/profile.md) | 配置包 `.fuyu-profile` 的格式、命令行与离线包 |
| [headless-kernel-plan](architecture/headless-kernel-plan.md) | 后台怎么从岛窗口搬进共享内核，已做完，底座的用法还在这里查 |
| [agent/](architecture/agent/) | AI Agent 状态协议、各家接入、会话标题 |

### 开发流程

| 文档 | 用来查什么 |
|---|---|
| [workflow](architecture/workflow.md) | 多会话在本地 `main` 上开发、攒批开 PR 合入；只有主线和索引，细则在 [workflow/](architecture/workflow/) 下 |
| [release-ci](architecture/release-ci.md) | 发版构建与签名分工 |
| [dir-split-plan](architecture/dir-split-plan.md) | 大源码目录拆分计划，还没开始 |

### 还在做或等人定的方案

| 文档 | 讲什么 |
|---|---|
| [native-bridge-and-multishell-prd](architecture/native-bridge-and-multishell-prd.md) | 多形态壳、原生 Agent 接管与手机远控（E113）；其中岛改用 GPUI 的部分由纯 Rust 新版接手 |
| [macos-port-plan](architecture/macos-port-plan.md) | macOS 适配（G1） |
| [calendar-graph-plan](architecture/calendar-graph-plan.md) | 微软账号登录读 Outlook / Microsoft 365 日历（C5b），代码已做完 |
| [clipboard-preview-plan](architecture/clipboard-preview-plan.md) | 剪贴板预览增强，只剩真机实测（C101.5） |
| [community-list-signing](architecture/community-list-signing.md) | 交流群和主题列表的来源；官网备份已用上，签名还是方案 |
| [agent-usage-background-refresh](architecture/agent-usage-background-refresh.md) | 岛关着时手机也能看到各家额度，等拍板 |

### 手机 App 的设计（都已实现）

[查看改动](architecture/mobile-session-changes-redesign.md)、[锁屏与灵动岛实时进度](architecture/mobile-live-activity-design.md)、[新建会话与安全模型](architecture/mobile-new-session-design.md)、[会话页的代理待办清单](architecture/mobile-session-todos-design.md)。协议见 [mobile-agent-protocol](architecture/plugins/mobile-agent-protocol.md)、[mobile-push](architecture/plugins/mobile-push.md) 和 [mobile-surface](architecture/plugins/mobile-surface.md)。

### 插件平台的内部设计

都在 [architecture/plugins/](architecture/plugins/)，给插件作者看的在 `plugins/`。

第 3 版（Fuyu 在用），开工先读[开发计划和进度](architecture/plugins/v3-progress.md)，阶段表、实测、验收清单和决定记录分在 [v3-progress/](architecture/plugins/v3-progress/) 下：

- 总体：[万物皆插件的方案](architecture/plugins/v3-everything-plugin.md)、[协议和边界](architecture/plugins/v3-boundary.md)、[怎么开工和推进](architecture/plugins/v3-workflow.md)、[第 3 版之后的路线图](architecture/plugins/roadmap.md)（E88）。
- 市场和发布：[market-ops](architecture/plugins/market-ops.md)（冻结的第 2 版市场与紧急撤销）、[sdk-release](architecture/plugins/sdk-release.md)（发布 npm 包）、[offline-bundle](architecture/plugins/offline-bundle.md)（没联网时装插件）。
- 单项能力：[actions](architecture/plugins/actions.md)（动作格式）、[desktop-widget-container](architecture/plugins/desktop-widget-container.md) 和 [desktop-widgets-service](architecture/plugins/desktop-widgets-service.md)（桌面组件）、[macos-widgetkit-prototype](architecture/plugins/macos-widgetkit-prototype.md)（macOS 小组件原型）。
- 开源基座：[tauri-cordis-export](architecture/plugins/tauri-cordis-export.md)（`pnpm cordis` 导出）、[tauri-cordis-outreach](architecture/plugins/tauri-cordis-outreach.md)（还没发的对外帖子草稿）。

第 4 版（Fuyu Next 在用，Rust 和 Node 两种写法都支持）：

- [v4-everything](architecture/plugins/v4-everything.md)：插件能放在哪，两种写法各怎么接，对着代码写的，先读这份。
- [v4-rust-plugins](architecture/plugins/v4-rust-plugins.md)：插件系统的设计和清单的键；[v4-node-plugins](architecture/plugins/v4-node-plugins.md)：Node 插件怎么接进来。
- [v4-capability-gaps](architecture/plugins/v4-capability-gaps.md)：12 月 26 日的能力盘点，列的缺口有些已经补上，用前先对代码。

### 纯 Rust 新版

都在 [architecture/rust-rewrite/](architecture/rust-rewrite/)。现状和后来改过的决定写在 [PRD](architecture/rust-rewrite/prd.md) 开头。

| 要做的事 | 读哪份 |
|---|---|
| 代码放哪、谁能引用谁 | [layout](architecture/rust-rewrite/layout.md) |
| 旧版的功能去了哪个插件 | [features](architecture/rust-rewrite/features.md)，细稿在 [features/](architecture/rust-rewrite/features/) |
| 旧版行为逐条对照 | [shell](architecture/rust-rewrite/shell.md)、[productivity](architecture/rust-rewrite/productivity.md)、[agents-and-messages](architecture/rust-rewrite/agents-and-messages.md)、[capture-ai-media](architecture/rust-rewrite/capture-ai-media.md)、[data-and-contracts](architecture/rust-rewrite/data-and-contracts.md)，单个插件的在 [checklists/](architecture/rust-rewrite/checklists/) |
| 外壳、组件、系统能力 | [shell-framework](architecture/rust-rewrite/shell-framework.md)、[view-components](architecture/rust-rewrite/view-components.md)、[system-capabilities](architecture/rust-rewrite/system-capabilities.md)、[os-permission](architecture/rust-rewrite/os-permission.md)、[island-materials](architecture/rust-rewrite/island-materials.md) |
| 收起的岛、浮笺和通知形式 | [notice-forms](architecture/rust-rewrite/notice-forms.md)，前三批已写，第 4 批是方案 |
| 设置窗口 | [settings-old-window-removal](architecture/rust-rewrite/settings-old-window-removal.md)（代码现在在哪）、[settings-behavior](architecture/rust-rewrite/settings-behavior.md)；[settings-menu](architecture/rust-rewrite/settings-menu.md) 和 [plugin-gui](architecture/rust-rewrite/plugin-gui.md) 是动工前的设计稿 |
| 插件界面能自定义到什么程度 | [plugin-ui-layers](architecture/rust-rewrite/plugin-ui-layers.md)，前两层和网页窗口已写；用 NSH 画的原生页面见 [plugin-native-page](architecture/rust-rewrite/plugin-native-page.md)，做完第 1 步 |
| AI 会话和子插件 | [agent-suite](architecture/rust-rewrite/agent-suite.md) |
| 市场上架 | [market-publishing](architecture/rust-rewrite/market-publishing.md)（官方插件）、[market-third-party](architecture/rust-rewrite/market-third-party.md)（别人的插件） |
| 内存 | [memory](architecture/rust-rewrite/memory.md) |
| 和 Fuyu 同时装着 | [two-versions](architecture/rust-rewrite/two-versions.md) |
| 要在 Mac 真机上看的 | [mac-queue](architecture/rust-rewrite/mac-queue.md) |
| 主程序缺什么 | [base-gaps](architecture/rust-rewrite/base-gaps.md)，12 月 26 日的盘点，用前先对代码 |

### 历史

[architecture/history/](architecture/history/) 放做完的和被取代的计划，只当记录看，里面的路径和说法不再更新。计划做完或作废就移进去，同一提交里改好指向它的链接。

## README 用的图

`assets/readme/` 是仓库首页 README 用的动图和截图，怎么重出见 [src/video/README.md](../src/video/README.md#readme-里的动图和截图)。同一目录里的 `island-*.svg`（页首和页尾的小岛）、`download-*.svg`（下载按钮）和 `mac-guide-*.svg`（「Mac 安装教程」小字）由 `pnpm readme:assets`（`scripts/readme/assets.mjs`）生成，改文案、尺寸或动画改脚本再重新生成，不直接改 SVG。小岛旁的 `https://fuyu.ing` 是 Kaushan Script（SIL OFL 1.1，声明在 `THIRD_PARTY_NOTICES.md`）转成的路径，存在 `scripts/readme/address-outline.json`，字体文件不在仓库里。

## 加新文档

先按上面的表找目录；哪个都不合适时，先问用户，再在表里加一行。`docs/architecture/` 下新加的文件要在这里登记，`pnpm check:doc-index` 会查。
