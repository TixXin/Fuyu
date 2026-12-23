# 阶段和随阶段更新的记录

[插件平台第 3 版：开发计划和进度](../v3-progress.md) 的一部分：各阶段的结果、开工前的准备、基座公开发布的条件核对、风险的现状。谁能改、什么时候改，见那份的「谁能改哪一节」。

## 阶段

状态以任务为准，这张表在阶段开头和结尾更新。

| 阶段 | 内容 | 任务 | 状态 | 开始 | 结束 | 结果 |
|---|---|---|---|---|---|---|
| 0 | 可行性验证（1 周） | E36.0（#290） | 已完成 | 2026-11-14 | 2026-11-15 | 两个系统上前 3 项都成立；定用 Node，安装包不带 Node |
| 1 | 内核（2–3 周） | E36.1（#291） | 已完成 | 2026-11-15 | 2026-11-15 | 宿主、看管、窗口连接、插槽注册表、插件页、安全模式（环境变量）；宿主私有内存约 25 MB，两个系统真岛验收通过 |
| 2 | 插槽化（2 周） | E36.2（#292） | 已完成 | 2026-11-15 | 2026-11-15 | 插槽核心加 6 块界面（展开页、页头按钮、收起条、刘海提醒、设置分类、设置分节），回归页的 DOM 快照逐字不变；另补了插件页的私有内存和安全模式的两个入口。真岛验收还没看 |
| 3 | 内置功能插件化（4–6 周） | E36.3（#293） | 已完成 | 2026-11-15 | 2026-11-17 | E36.3.1–E36.3.53 全部完成：22 个内置功能全部迁成第 3 版内置插件（`updater` 为 `essential`，其余 21 个在 Rust、宿主、窗口三层均通过 `builtins-off` 无残留检查），功能间只经服务与事件通信、`feature-boundary-allowlist.json` 清零，密钥不回 JS 守门就位，旧开关运行时双向镜像已移除（保留一次性升级迁移与设置备份桥接），测试通道与开发版默认开宿主，macOS 第 3 阶段后实测已填表（打包态 22 内置插件宿主 `phys_footprint` 35.0 MB、冷启动 0.58 秒）；等双系统真岛验收与 Windows 补测 |
| 4 | 接缝（2–3 周） | E36.4（#294） | 已完成 | 2026-11-17 | 2026-11-17 | E36.4.1–E36.4.9 全部完成：服务替换与冲突让出（`disabledServices`）、`waiting` 3 种原因说明与 10 秒超时提醒，以及翻译引擎、歌词来源（`lyrics/v1`）、日历来源、AI 代理接入、剪贴板动作、截图后动作、消息来源（`messages/v1`）7 个接缝全部落地并经端到端测试通过；真岛验收列在 [manual-checks.md](manual-checks.md) |
| 5 | 第三方插件（4–5 周） | E36.5（#295） | 已完成 | 2026-11-15 | 2026-11-18 | 地基 E36.5.1–E36.5.7、后半部分 E36.5.8–E36.5.12，以及外围闭环 E43（`market/v1` 服务与设置页界面）、E44（独立离线撤销密钥 `63fd60abfbf525be`）、E45 + E33（全部 12 个 `@fuyu/*` 官方插件含 `@fuyu/launcher` 上架 `index.v3.json`）、E47（`.fuyu` 系统文件关联）、E48（冷静期静默更新、换钥重确认与 `requires` 连带安装）、E49（`fuyu-plugin check` 插槽/服务名校验与合并 `executableKind`）、E50（`fuyu.commands` 与双端热键）、E51（`fuyu.config` JSON Schema 自动设置表单）、E52（受控 `ctx.http`、严格 CSP 与市场富详情页）、E53（实验窗口 `windows/v1`）、E54（正式版默认开宿主）全部完成 |
| 6 | 下线第 2 版（2–3 周） | E36.6（#296） | 已完成 | 2026-11-17 | 2026-11-18 | 计划和结果见 [v3-phase6-plan.md](../../history/v3-phase6-plan.md)。E36.6.1–E36.6.3 把 7 个官方插件重写成第 3 版，E36.6.4 给老用户迁移提示，E36.6.5 删第 2 版宿主和前端模块，E36.6.6 删第 2 版 SDK、脚手架、旧示例和旧名兼容；第 2 版市场文件冻结只给旧岛屿读，`plugin-cli` 的旧私钥位置兼容等用户确认后删 |
| — | 基座公开发布 | E36.3.49（#597）、E46（#855），条件见方案「基座做成开源项目」 | 已完成 | 2026-11-17 | 2026-11-18 | 公开仓库 [`TixXin/tauri-cordis`](https://github.com/TixXin/tauri-cordis)（MIT）已发布 `v0.1.0`：6 个 npm 包（`tauri-cordis`、`@tauri-cordis/manifest`、`@tauri-cordis/market`、`@tauri-cordis/review`、`@tauri-cordis/cli`、`create-tauri-cordis-plugin`）与 2 个 Rust crate（`tauri-cordis`、`tauri-cordis-macros`）全部上架，三平台 CI 全绿，crates.io OIDC 免密钥发布已绑定 |

## 开工前的准备

来自 [流程](../v3-workflow.md)「开工前要准备的」。

| # | 事项 | 谁做 | 状态 | 记录 |
|---|---|---|---|---|
| 1 | 方案的 15 项决定 | 用户 | 已完成 | 2026-11-14 |
| 2 | 确认开发流程 | 用户 | 已完成 | 2026-11-14 |
| 3 | 处理和第 3 版冲突的旧任务（E28、E11、E29、E33、G1.15） | 用户定，会话执行 | 已完成 | 2026-11-14：E28（#195）、E11、G1.15 标「不做」；E29（#196）并入 E36.6；E33（#204）照常上架 |
| 4 | 建父任务 E36、各阶段的子任务和 issue | 会话 | 已完成 | 2026-11-14：E36（#289），E36.0–E36.6（#290–#296） |
| 5 | 量基线 | 会话；Windows 上要那台机器 | 已完成 | 2026-11-14：Mac 的三项填在 [measurements.md](measurements.md)；2026-11-15：Windows 的内存和冷启动，tixxin-computer |
| 6 | 通知其他会话和 ShengLin1001：旧插件系统冻结 | 会话 | 已完成 | 2026-11-14：规则写进根 `AGENTS.md`；给本机的两个会话发了消息；在 #289 里知会了 ShengLin1001。Windows 那台机器上的会话同步后从 `AGENTS.md` 看到 |
| 7 | 两台机器都能用 | 用户 | 已确认 | 2026-11-14：用户说到 Windows 那台机器上开会话补测第 0 阶段 |
| 8 | Mac 的签名身份（第 0 阶段第 2 项要用） | 用户 | 待确认 | 自签名证书测不了公证。2026-11-14 实测：这台 Mac 上 `security find-identity -v -p codesigning` 返回 0 个，第 0 阶段全部用临时签名，公证未测 |
| 9 | 第 0 阶段的临时项目放哪 | 用户定 | 已完成 | 2026-11-14 用户定：不建 GitHub 仓库，放本机，在仓库之外（Mac 上是 `~/Desktop/projects/fuyu-v3-spike`）。Windows 上要测的项目，在那台机器上另放一份，代码靠任务的交接或手动拷过去 |
| 10 | 开源基座的名字、仓库、许可证 | 用户 | 已完成 | 许可证 MIT（2026-11-15）；名字定为 `tauri-cordis`，公开仓库 [`TixXin/tauri-cordis`](https://github.com/TixXin/tauri-cordis) 已于 2026-11-17 对外建立（E46，#855） |

## 基座公开发布的四个条件核对（E36.3.49，2026-11-17）

对照 [方案](../v3-everything-plugin.md)「基座做成开源项目 → 公开发布的条件」逐条核对：

| # | 条件 | 状态 | 证据 |
|---|---|---|---|
| 1 | 第 1 阶段做完，内核的保证清单都有测试 | 已满足 | E36.1（#291）2026-11-15 完成；[v3-guarantees.md](../v3-guarantees.md) 登记 62 条承诺，由 `packages/plugin-base/test/*.test.mjs` 与 `src/desktop/tauri/crates/plugin-base/tests/` 全部守住 |
| 2 | 第 3 阶段里至少有三个内置功能已经是插件（计时器、翻译，再加一个界面重的），而且期间接口没有因为新功能再大改 | 已满足 | 计时器（E36.3.28）、翻译（E36.3.29）、日历（E36.3.30）三个样板及后续待办、剪贴板、音乐、截图、Agent、消息等十余个内置功能均已按同一套写法迁成插件；期间 `@fuyu/plugin-base` 接口未发生破坏性变更（仅增量加入窗口服务表 `createWindowServices`） |
| 3 | 有一个不带浮屿业务的最小示例应用能跑起来：证明它确实不依赖浮屿 | 已满足 | `packages/plugin-base/examples/minimal-app/`（外壳管道 + Node 宿主 + 内置服务插件 `notes` + 第三方插件 `@demo/word-count` + 窗口客户端与插槽 `main.panel/v1`），不引任何浮屿业务代码，可由 `node packages/plugin-base/examples/minimal-app/run.mjs` 直接跑通，并由 `packages/plugin-base/test/minimal-app.test.mjs` 自动化守门 |
| 4 | 写好了文档和每条保证的说明 | 已满足 | [packages/plugin-base/README.md](../../../../packages/plugin-base/README.md) 写明架构、各包与子路径导出、宿主可配置项、最小示例应用与九类保证说明；每条承诺与对应测试见 [v3-guarantees.md](../v3-guarantees.md) |

## 风险的现状

来自方案「风险」。每个阶段结尾更新。

| 风险 | 现状 | 最近一次更新 |
|---|---|---|
| 安全：审核是唯一真正的防线 | 没变 | 2026-11-14 |
| 审核跟不上 | 第三方插件只有 2 个，暂时不是问题 | 2026-11-14 |
| 依赖用户电脑上的 Node，没有就首次下载（原来是「多带一个 Node」，决定 16 后改） | 安装包不再变大。宿主最低要 Node 22.15.0，更旧的不用、转去下载（`plugin-base` 的 `node.rs` 有单测）。2026-11-15 两边实测过官方安装包和下载的 Node 能当宿主（macOS 多约 22 MB，Windows 宿主约 27 MB 私有内存）。2026-12-03 E88.1 把当时没测的四项补齐，能自动的进了 CI：`.github/workflows/node-compat.yml`，手动和每周一跑全套，Windows 和 macOS 各一套；改到宿主相关文件推 `main` 时跑 Windows 全套，macOS 只跑 Node 22.15.0 的 `host`（GitHub 的 Mac 机器 15 分钟排不到就取消任务）。① 更旧的 Node：打包的宿主用正式版参数加载 28 个内置插件和一个第三方探针插件，Node 22.15.0、22 最新、24、26 都是 29/29 运行中（`host` 作业，脚本 `scripts/plugins-v3/node-compat.mjs`）。② 版本管理器：nvm（macOS 的 nvm、Windows 的 nvm-windows 1.2.2）、fnm、Volta 装的 Node 22.15.0，按从桌面启动的环境都能找到并跑起宿主（`managers` 作业）。macOS 的环境是 `PATH=/usr/bin:/bin:/usr/sbin:/sbin`，Windows 是注册表里机器加用户的变量。Windows 的 Volta 2.x 把 `node.exe` 放在 `%ProgramFiles%\Volta\`：从桌面启动时它在 `PATH` 里能找到；但备选清单原来只查 `%LOCALAPPDATA%\Volta\bin`，浮屿开着时才装 Volta、再点「重试」会找不到。E88.3 已在 `1322c30a7` 补上它和 `C:\nvm4w\nodejs`，「开着浮屿装 Volta 再点重试」的真机检查记在那个提交里。③ 只装在用户目录：Windows 的 `%LOCALAPPDATA%\Programs\nodejs`、macOS 的 `~/.local/bin/node` 都能找到（`managers` 的 user-dir）。④ 下载流程：官方站、npmmirror、腾讯镜像都能下到钉死的版本并跑起来（`download` 作业跑 `plugin-base` 带 `--include-ignored` 的下载测试；本机实测官方 10 秒、npmmirror 6 秒、腾讯 37 秒）。哈希不对、下到一半断掉、包里缺目录都会被拒，不留残留；官方站失败时换镜像。断网时插件页的「没能下载 Node」和「重试」、签名包在没有 Node 的电脑上第一次启动，还待人工验收（[manual-checks.md](manual-checks.md) 的 E36.3.15、E36.3.47 几行） | 2026-12-03 |
| 本机端口 | macOS 27.2 和 Windows 11（WebView2 157）实测可用：令牌不对的连接被拒，宿主能看到 `Origin` 头（两个系统的值不同）。macOS 15 未测 | 2026-11-15 |
| 先例不完全对得上（Tauri 加 Node 宿主） | 两个系统上最小的应用都跑通了：Node 跑 Cordis、窗口经 WebSocket 连它、崩溃后约 0.3 秒恢复（Windows 0.23–0.29 秒）、应用被强行结束时宿主跟着退出。宿主卡死时应用被结束没测，第 1 阶段要用作业对象 | 2026-11-15 |
| 一个插件拖慢全部 | 第 1–3 阶段已落地单插件异常隔离、5 次/60 秒自动停用（`auto-disabled`）、连续启动失败进安全模式（`safe-mode`）和二分排查向导（`bisect`）；内置插件与第三方插件都在独立作用域受管运行 | 2026-11-17 |
| 启动变慢 | 第 1 阶段双系统冷启动 0.69 秒（快于基线），第 3 阶段迁完 22 个内置插件后 macOS 冷启动中位数 0.58 秒（关 562 ms / 开 582 ms），宿主异步拉起不阻塞首屏窗口；Windows 第 3 阶段后数字待补测 | 2026-11-17 |
| Cordis 不稳定 | 4.0.0-rc.13（2026-11-12）。实测：正式使用不需要 Node 的内部接口，只有热重载要；加载器和 `--disallow-code-generation-from-strings` 冲突，要改 6 行；第 1–5 阶段全套 22 个内置插件与接缝均在其上稳定跑通 | 2026-11-17 |
| 改动面大 | 第 2 阶段插槽化与第 3 阶段 22 个内置功能插件化全部落地：`scripts/check/feature-boundary-allowlist.json` 已清零，Rust、宿主、窗口三层 `builtins-off` 检查全部通过，63 个回归页守住界面与浅色对比度；剩下的平台级真机行为（快捷键、权限、原生监听线程起停）已逐项列在 [manual-checks.md](manual-checks.md) | 2026-11-17 |
| 开源基座分散精力 | 公开发布前不存在 | 2026-11-14 |
| 旧插件全部失效 | 已发生：E36.6.5 起岛屿不再运行第 2 版插件，7 个官方插件已有第 3 版，装过第 2 版插件的老用户启动时看到迁移提示（E36.6.4） | 2026-11-18 |
