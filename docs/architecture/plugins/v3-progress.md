# 插件平台第 3 版：开发计划和进度

> 历史记录（E36 已于 2026-12-14 结项）：第 3 版插件平台已默认开启、第 2 版已下线删除。本文保留各阶段结论、实测与决定索引；后续插件平台与极简主体改造见 [roadmap.md](roadmap.md) 与 [micro-shell-plan.md](../history/micro-shell-plan.md)，对外开发者文档见 [docs/plugins/README.md](../../plugins/README.md)。

做第 3 版的会话，开工先读这份。它只记「做到哪了、实测结果、下一步」；做什么和为什么在 [方案](v3-everything-plugin.md)，怎么协作在 [流程](v3-workflow.md)。阶段表、实测数字、验收清单和决定记录分在 [v3-progress/](v3-progress/) 下，用到哪份读哪份，见下面「各节在哪」。

## 当前状态

**第 1–5 阶段及全部外围能力（E33、E43–E54）均已完成，正式版与测试版均已默认开启第 3 版宿主（E54，`FUYU_PLUGINS_V3=0` 可关闭），全部官方 `@fuyu/*` 插件已上架 `TixXin/fuyu-plugins` 正式签名索引 `index.v3.json`，开源基座 `tauri-cordis` `v0.1.0` 已发布至 npm 与 crates.io；第 6 阶段（下线第 2 版）2026-11-18 完成：第 2 版插件宿主、前端模块、SDK、脚手架、旧示例与旧名兼容都已删除（E36.6.5、E36.6.6），第 2 版市场文件冻结只给旧岛屿读。代码都做完了。真岛验收 2026-12-04 用户定跳过：[v3-progress/manual-checks.md](v3-progress/manual-checks.md) 里剩下标「待人工验收」的真机项不再做，已测到的结果照实留在表里，没测的行仍是未验；Windows 的闲置内存、冷启动实测数字见 [v3-progress/measurements.md](v3-progress/measurements.md)。E36 已于 2026-12-14 结束。**

- 第 1 阶段（E36.1，#291）2026-11-15 完成：两个系统的测量和真岛验收都过了，细节在归档的任务文件里。
- 第 2 阶段（E36.2，#292）2026-11-15 完成：岛的展开页、页头按钮、收起条、刘海提醒，设置窗口的分类、分节，都经插槽注册，`features.ts`、`categories.ts` 里写死的列表去掉了；回归页 53 页、105 份 DOM 快照和改动前逐字一致。各块在哪注册、和计划不一样的地方、留给后面阶段的事，见 [v3-phase2-plan.md](../history/v3-phase2-plan.md)「收口」。真岛验收列在 [v3-progress/manual-checks.md](v3-progress/manual-checks.md)。
- 第 3 阶段（E36.3，#293）2026-11-17 完成：地基 E36.3.1–E36.3.22 与主体 E36.3.23–E36.3.53 共 53 个子任务全部完成；22 个内置功能全部迁成第 3 版内置插件（`updater` 为 `essential`，其余 21 个关掉即撤掉界面、停掉后台，三层 `builtins-off` 守门通过），密钥类数据不再回传 JS，`scripts/check/feature-boundary-allowlist.json` 清零，旧开关运行时双向镜像已移除（保留首次升级一次性迁移与设置备份桥接），开源基座定名 `tauri-cordis` 且四项公开条件全部满足，macOS「第 3 阶段后」闲置内存与冷启动实测已填入 [v3-progress/measurements.md](v3-progress/measurements.md)；等两台机器真岛验收与 Windows 测量。
- 第 4 阶段（E36.4，#294）与第 5 阶段（E36.5，#295）及跟进闭环（E33、E43–E54）均已完成（见 [v3-progress/phases.md](v3-progress/phases.md)「阶段」）；第 6 阶段（下线第 2 版，E36.6）2026-11-18 全部完成（[v3-phase6-plan.md](../history/v3-phase6-plan.md)）。
- **第 3 版默认打开（E54，2026-11-18）**：E36.3.15（#514）安装包内置宿主、E36.3.20（#550）`custom` 翻译地址收口、E36.3.22（#552）`fuyu-plugin://` 目录白名单、E52 应用与协议级严格 CSP（禁 `eval` 与远程脚本）均已合入；E54 起开发版、测试版与正式版均默认启动第 3 版宿主（不设环境变量即启动，需紧急关闭时设 `FUYU_PLUGINS_V3=0`）。没有 Node 时插件页显示下载进度，失败能重试。
- 自己试第 3 版：`node scripts/plugins-v3/install-demo.mjs` 装演示插件，再用 `pnpm tauri dev` 或 `pnpm build:exe` 启动（均默认开启宿主，`FUYU_PLUGINS_V3=0` 关掉），展开岛屿后最上面有一行插件的问候和每秒加一的计数。正式版和 `build:exe` 用包里的宿主（D136），开发版用仓库里的。
- 包和目录的名字定在 [流程](v3-workflow.md)「代码放哪」：Cordis 在 `vendor/cordis/`，基座的 TS 包是 `packages/plugin-base`，Rust 部分是 `src/desktop/tauri/crates/plugin-base`。

## 各节在哪

| 节 | 在哪 | 什么时候读 |
|---|---|---|
| 当前状态、谁能改哪一节、等你定的事、相关文档 | 这份 | 开工先读 |
| 阶段、开工前的准备、基座公开发布的四个条件核对、风险的现状 | [v3-progress/phases.md](v3-progress/phases.md) | 阶段开头和结尾更新，或查某个阶段的结果 |
| 基线和实测 | [v3-progress/measurements.md](v3-progress/measurements.md) | 量内存、冷启动、安装包大小，或要引用这些数字 |
| 待人工验收 | [v3-progress/manual-checks.md](v3-progress/manual-checks.md) | 加验收项、做真岛验收、勾掉看过的行；按任务编号搜那一行，不用整份读 |
| 决定记录 | [v3-progress/decisions.md](v3-progress/decisions.md) | 用户定了事要记，或查某件事当时怎么定的 |

别处写的「v3-progress.md 某节」，节名都没变，按上表找文件。

## 方案和流程什么时候查

[流程](v3-workflow.md)（18 KB）和 [方案](v3-everything-plugin.md)（73 KB）不用开工就整份读，碰到下面的情况读对应的节：

| 情况 | 读哪里 |
|---|---|
| 要改内核、基座的包，或插槽定义、服务类型、清单格式这类公共定义 | 流程「几个会话一起做」：这些由一个会话负责，改定义的提交单独先合入 |
| 要开子代理分工 | 流程「一个会话里开子代理」 |
| 新代码不知道放哪个包、能依赖什么 | 流程「代码放哪」 |
| Mac 和 Windows 两边都要做 | 流程「Mac 和 Windows 同时做」 |
| 要做对外的动作（建仓库、发 npm 包、合第三方或市场规则的 `fuyu-plugins` PR、通知协作者）、把开关改成默认开，或碰到方案里没写又会改变工作量、用户体验的事 | 先问用户；官方插件上架 PR 改走自动上架，清单在流程「什么时候停下来问你」 |
| 要知道某个设计是什么、为什么这样定 | 方案开头的「目录」和「怎么读这份文档」（前 53 行），再读要用的那一节 |

## 谁能改哪一节

这份文档会被几个会话、两台机器同时用到。为了不改到同一行：

| 节 | 谁改 | 什么时候 |
|---|---|---|
| 当前状态、阶段 | 负责当前阶段的会话 | 阶段开头和结尾各一次；中途的进度不记在这里 |
| 开工前的准备 | 做那一项的会话 | 做完时 |
| 基线和实测 | 在哪台机器上测的就由那台机器上的会话改，一个系统一行 | 测完时 |
| 待人工验收 | 列验收项的会话加行；用户看过后由当时的会话勾掉 | |
| 等你定的事、决定记录 | 和用户对话的那个会话 | 用户定了之后 |
| 风险的现状 | 负责当前阶段的会话 | 阶段结尾 |

- **每一步的进度不记在这里**：记在各自认领的任务文件里（步骤写在任务的「验收」，交接写在「交接」）。看全局用 `pnpm tasks show E36`。
- 子代理不改这份文档。
- 和代码改动放在同一个提交里。只写事实：日期、提交号、数字。
- 一个阶段结束后，这里只留一行结果；它的细节在任务文件里，随任务归档。

## 等你定的事

| 提出 | 事项 | 影响 |
|---|---|---|
| 2026-11-14 | ~~Mac 上现在用什么签名身份~~（已定：Apple Developer ID Application 签名加公证，0.3.18-beta.1 起发布，见 [updater.md](../../features/updater.md)「Mac 版」） | 已解决 |

方案里留到实现时再定的细则（审核的快速通过规则、冷静期天数、手动安装默认开关、基座的名字和许可证）不在这里重复，到对应的阶段再提出来。

## 相关文档

- [方案](v3-everything-plugin.md) · [流程](v3-workflow.md) · [第 3 版之后的路线图](roadmap.md)（E88）
- 调研：[DeepSeek Harness 和 Cordis](../../research/plugin/everything-is-a-plugin.md) · [同类插件架构](../../research/plugin/plugin-architectures.md) · [安全](../../research/plugin/plugin-security.md) · [技术可行性](../../research/plugin/plugin-host-feasibility.md) · [桌面框架](../../research/platform/desktop-frameworks.md) · [MyGo 对比](../../research/platform/mygo-vs-tauri.md) · [有没有人做过](../../research/plugin/tauri-plugin-base-prior-art.md) · [Cordis 对 rutis](../../research/plugin/cordis-vs-rutis.md)
- 第 0 阶段的实测报告：[v3-feasibility.md](../../investigations/plugins/v3-feasibility.md)
