# 文档索引

按文档的性质分目录。同一个领域在不同目录里用同一个名字，例如功能说明 `features/file-shelf.md` 和界面约定 `design/file-shelf.md`。

| 目录 | 放什么 | 不放什么 |
|---|---|---|
| [features/](features/) | 功能说明：怎么用、怎么接入、怎么配置（面向用户和维护者） | 设计取舍、排查过程 |
| [architecture/](architecture/) | 整体架构和对外契约：[overview](architecture/overview.md)、[contracts](architecture/contracts.md)、[data-storage](architecture/data-storage.md)、[migration-map](architecture/history/migration-map.md)；目录地图：[src-map](architecture/src-map.md)、[src-tauri-map](architecture/src-tauri-map.md)（各目录和模块放什么，用来查，不用整份读）；开发流程：[workflow](architecture/workflow.md)（多会话在本地 main 上开发、攒批开 PR 合入；只有主线和索引，细则按主题在 [architecture/workflow/](architecture/workflow/) 下）、[release-ci](architecture/release-ci.md)（发版构建与签名分工）、[dir-split-plan](architecture/dir-split-plan.md)（大源码目录拆分计划）、[src-layout-plan](architecture/src-layout-plan.md)（`src/` 分桌面端、手机端、官网的目录调整计划）；跨平台：[platforms](architecture/platforms.md)（各功能在 Windows / macOS 上的支持）、[macos-port-plan](architecture/macos-port-plan.md)（macOS 适配计划）；路线图与现行大方案：[roadmap-plan](architecture/roadmap-plan.md)（下一阶段功能扩展与完善的分阶段计划，依据 [research/competitive-landscape](research/product/competitive-landscape.md)）、[todos-lifecycle](architecture/todos-lifecycle.md)（待办与笔记统一生命周期规格）、[screenshot-v5-plan](architecture/screenshot-v5-plan.md)（截图第五版计划）、[desktop-widgets-plan](architecture/desktop-widgets-plan.md)（桌面组件架构方案）、[clipboard-preview-plan](architecture/clipboard-preview-plan.md)（剪贴板预览增强计划）、[collapsed-bar-customization-plan](architecture/collapsed-bar-customization-plan.md)（收起条三区居中、让位策略、悬浮长条与内置时钟方案，C253）、[native-bridge-and-multishell-prd](architecture/native-bridge-and-multishell-prd.md)（下一代多形态壳、原生 Agent 接管与手机远控 PRD，E113） | 单个功能的说明 |
| [architecture/agent/](architecture/agent/) | AI Agent 状态、岛上交互、会话标题的方案 | |
| [architecture/plugins/](architecture/plugins/) | 插件平台的内部设计：[方案：万物皆插件](architecture/plugins/v3-everything-plugin.md)、[开发计划和进度](architecture/plugins/v3-progress.md)（开工先读；阶段表、实测、验收清单和决定记录分在 [v3-progress/](architecture/plugins/v3-progress/) 下）、[怎么开工和推进](architecture/plugins/v3-workflow.md)、[第 3 版之后的路线图](architecture/plugins/roadmap.md)（E88），以及同目录里各部分的设计（服务、包格式、市场、内置插件、密钥边界等）；维护：[market-ops](architecture/plugins/market-ops.md)（冻结的第 2 版官方插件与紧急撤销）、[sdk-release](architecture/plugins/sdk-release.md)（发布 npm 包）、[tauri-cordis-export](architecture/plugins/tauri-cordis-export.md)（`pnpm cordis` 导出开源基座）；[tauri-cordis-outreach](architecture/plugins/tauri-cordis-outreach.md) 是还没发的对外帖子草稿；[actions](architecture/plugins/actions.md) 是「动作」格式的方案（路线图阶段 4.1，已实现）；[offline-bundle](architecture/plugins/offline-bundle.md) 是没联网时装插件（插件连同 Node 运行时的离线包）的方案（E94，已实现）；[desktop-widget-container](architecture/plugins/desktop-widget-container.md) 是桌面组件空白容器、8 向边缘缩放、附带悬浮窗与 L2 全局鼠标权限的设计方案（E116 / #1882）。已下线的旧版设计（v1/v2、builtins、plugin-windows、author-signing、macos-webview）与已完成的第 3 版各阶段计划均归档于 [architecture/history/](architecture/history/) | 给插件作者看的文档（在 `plugins/`） |
| [architecture/history/](architecture/history/) | 已经做完的大计划，留作记录 | |
| [design/](design/) | 已确认的界面约定，按区域分文件（全局方向见 [design/README.md](design/README.md)） | 还没定的方案 |
| [plugins/](plugins/) | 给插件作者的对外文档（也显示在官网 fuyu.ing/docs/）：从 [plugins/README.md](plugins/README.md) 读起；2026-11 下线的旧版插件的文档已删除，要看在 git 历史里 | 岛屿内部实现 |
| [investigations/](investigations/README.md) | 对**我们自己的应用**做的排查、技术验证、实测和验收，按主题分子文件夹 | 外部资料 |
| [research/](research/) | 对**外部**的调研：联网搜索、GitHub 项目、竞品和参考软件，按领域分子文件夹，规则见 [research/README.md](research/README.md) | 我们自己应用的实测 |
| [releases/](releases/) | 每个版本的发布说明 `vX.Y.Z.md`（release 脚本按这个名字读）；还没发的草稿用 `draft-` 开头 | |
| [readme/](readme/) | 仓库首页 README 的英文和其他语言版本 `README.<语言>.md`（根目录只放简体中文）；以中文版为准翻译，开头注明对应的中文版日期 | 截图和 SVG（在 `assets/readme/`） |
| [tasks/](tasks/) | 任务，规则见 [tasks/README.md](tasks/README.md) | |
| [assets/](assets/) | 演示视频和图片；`readme/` 是仓库首页 README 用的动图和截图，怎么重出见 [src/video/README.md](../src/video/README.md#readme-里的动图和截图)；同一目录里的 `island-*.svg`（页首会展开的小岛、页尾收回去的小岛）、`download-*.svg`（下载按钮）和 `mac-guide-*.svg`（按钮下面的「Mac 安装教程」小字）由 `pnpm readme:assets`（`scripts/readme/assets.mjs`）生成，改文案、尺寸或动画改脚本再重新生成，不直接改 SVG；小岛旁的 `https://fuyu.ing` 是 Kaushan Script（SIL OFL 1.1，声明在 `THIRD_PARTY_NOTICES.md`）转成的路径，存在 `scripts/readme/address-outline.json`，字体文件不在仓库里 | |

目录之外还有五份顶层文档：[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)（第三方来源和按许可要求保留的声明，用到新的第三方代码或资源时在这里加一节）、[privacy.md](privacy.md)（浮屿中英文隐私政策）、[CODE_SIGNING_POLICY.md](CODE_SIGNING_POLICY.md)（Windows 代码签名政策，申请 SignPath Foundation 用，两份 README 都链到它），以及浮汐自动驾驶每晚复盘时更新的 [LESSONS.md](LESSONS.md)（开发会话和自动驾驶踩过的工程教训）与 [IMPOSSIBLE.md](IMPOSSIBLE.md)（自动修复没能闭环、等新模型重跑的案例）。

新文档先按上表找目录；哪个都不合适时，先问用户，再在这张表里加一行。
