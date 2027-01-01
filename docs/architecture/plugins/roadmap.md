# 插件平台：第 3 版之后的路线图

> 历史快照补充（2026-12-21）：下文的「现状（2026-12-03）」保留立项时记录；目前 E36 已于 2026-12-14 结项、官方插件已扩展至 28 个，现行插件平台现状与下一阶段规划见 [v3-progress.md](v3-progress.md)、[micro-shell-plan.md](../history/micro-shell-plan.md) 与 [docs/plugins/README.md](../../plugins/README.md)。

> 2026-12-03 定：用户看过五个方向后说「都做」。父任务 E88。这份只写方向、分工和三条线之间的接口；每条线的细节计划由负责的会话写进自己的任务文件，或在本目录另起计划文件。第 3 版本身的进度仍记在 [v3-progress.md](v3-progress.md)。

## 现状（2026-12-03）

- **能力基本齐了**：独立 Node 宿主跑 Cordis，22 个内置功能都是内置插件，20 多个服务、十几个插槽（[services-and-slots.md](../../plugins/services-and-slots.md)）；签名市场、审核 CI、冷静期、撤销、套装；插件可以给 AI 提供 MCP 工具、跑 `.fuyuaction` 动作、接入统一搜索；安全模式、自动停用和二分排查都在。
- **没验收完**：E36 还在「待用户确认」，两台机器第 2–6 阶段的真岛验收没做，Windows 第 3、5 阶段的内存和冷启动在 [measurements.md](v3-progress/measurements.md) 里是空的。
- **作者太少**：市场 21 个插件，16 个官方，第三方 5 个，来自 2 位作者。
- **同权只靠审核**：方案「风险」第一条。插件和浮屿同权，审核是唯一真正的防线；现在插件少，压力还没显出来。
- **不按需加载**：Cordis 没有「用到时才加载」，现在靠「`apply` 只做注册」的约定撑着（方案「启动和性能」），插件到上百个时守不住。

## 三条线

| 线 | 任务 | 做什么 | 改哪些地方 |
|---|---|---|---|
| 收口 | E88.1 | 真岛验收、Windows 测量、Node 兼容、两个验收尾巴 | `docs/architecture/plugins/v3-progress/`、CI 工作流、验收中发现的问题 |
| 作者侧 | E88.2 | 用 AI 写插件、不装浮屿就能预览、一步发布、题目墙、文档站 | `packages/create-plugin`、`packages/plugin-cli`、`packages/vscode-extension`、`docs/plugins/` |
| 内核 | E88.3 | 访问记录、按需加载、分级宿主、能力补缺、Cordis 升级 | `packages/plugin-base`、`plugin-manifest`、`plugin-services`、`plugin-review`、`plugin-market`、`vendor/cordis`、`src/desktop/tauri/crates/plugin-base`、`src/desktop/tauri/src/plugin_kernel`、`src/desktop/ui/features/plugin-kernel`、设置窗口的插件页 |

一条线一个会话。三条可以同时开工，碰头的地方见下一节「线之间的接口」。

### E88.1 收口

1. **E36 真岛验收**：[manual-checks.md](v3-progress/manual-checks.md) 第 2–6 阶段还没勾的行，Mac 在本机、Windows 经远程各做一遍；看过的勾掉，看不了的如实写原因。
2. **Windows 测量**：第 3、5 阶段的闲置内存和冷启动，按表里已有的口径（私有工作集，关、开交替）补进 [measurements.md](v3-progress/measurements.md)。
3. **Node 兼容**：[phases.md](v3-progress/phases.md)「风险的现状」里 Node 那一行写着没测的四项：更旧的 Node、版本管理器（nvm、fnm、Volta）装的 Node、只装在用户目录的 Node、下载流程本身（含断网、国内镜像、哈希不对）。能进 CI 的进 CI（几个 Node 主版本、版本管理器的路径），进不了的实测一遍写进实测表。
4. **尾巴**：E77.8.3（先试再装的隔离验证，结论决定 E88.2 的预览怎么做）、E64.3（系统监控 1.1.0 的 Windows 真岛验收）。
5. 验收中发现的问题当场修；落在内核那条线的文件里的，发消息给 E88.3 的会话，或在 E88.3 的任务里记下。

做完的标准：E36 能交给用户确认关闭。

### E88.2 作者侧

1. **用 AI 写插件**：`create-plugin` 生成的项目带一份 `AGENTS.md`（再放一个指向它的 `CLAUDE.md`）和一份 skill，写清服务和插槽表、`plugin-cli check` 的循环、截图和封面命令、市场规则。目标是「一句话说要什么插件 → 产出一个通过 check 的插件」。拿两三个题目、至少两种 AI 工具实测。
2. **不装浮屿就能预览**：`plugin-cli` 现在能本地预览市场卡片；扩到岛上页面，配上模拟服务和插件自带的示例数据，能点能看。沙箱的做法等 E77.8.3 的结论，和市场里的「先试再装」用同一套。
3. **一步发布**：核对现在从写完到上架还要手动做几步；能做成命令的做成命令（比如自动在 `fuyu-plugins` 开 PR）。
4. **题目墙**：一份「想要的插件」清单，题目从用户反馈、群反馈和 [upstream-plugin-system.md](../../research/plugin/upstream-plugin-system.md) 里提到的豆包、Kimi、ZCode 用量环、企业 IM 提醒这类来源挑。
5. **文档站**：`docs/plugins/` 生成一个公开的静态站，外部作者不用翻仓库。

不改内核那条线的包；要新接口、新服务或清单新字段，发消息给 E88.3。

### E88.3 内核

分步计划和子任务 E88.3.1–E88.3.5 见 [kernel-plan.md](kernel-plan.md)。按这个顺序做，前一项的公共定义合入之后再做下一项：

1. **访问记录**：内核按插件记下它调过哪些服务、连过哪些域名、碰过哪些数据目录以外的路径（能记到多细先调研：服务调用内核本来就经手；网络可以看 Node 的 `diagnostics_channel`；文件要再看）。插件详情里给用户看；审核 CI 把新版本相对上一版的变化列出来。只记不拦，插件不用改写法。
2. **按需加载**：清单里声明激活条件（打开某一页、执行某个命令、某个服务被调用、定时），内核到条件满足才 `apply`；`apply` 耗时超过阈值时审核 CI 判不通过。先量 20 个和 100 个插件时的冷启动和内存，再定阈值。
3. **分级宿主**：官方和审过的插件留在主宿主；手动安装、没审过的插件放进第二个宿主进程，开 Node 的 `--permission`（限制文件、子进程、worker）。只在装了这类插件时才启动这个进程，内存要有验收线。这会改变手动安装的插件能做什么，动手前先问用户。
4. **能力补缺**：`plugin-window.view/v1` 转正；加托盘菜单、右键菜单的插槽；第三方插件之间互相提供服务（依赖声明、版本范围）；核对 [v3-services.md](v3-services.md)「还没做的」那两项，做了的更新文档。
5. **Cordis 升级**：`vendor/cordis` 2026-12-03 从 `4.0.0-rc.13` 升到 `rc.14`（E88.3.5）；按 [vendor/README.md](../../../vendor/README.md) 的流程升，`tauri-cordis` 跟着发版是对外动作，先问；2026-12-04 用户定「现在就发」，已发 0.4.0（TixXin/tauri-cordis#3，从浮屿 `0b40cbc7a` 导出）。
6. **新接口**（2026-12-03 用户定加）：每项先挂成实验接口（清单的 `experimental`），至少一个真插件用上、两台机器验过后再转正进市场。
   - **系统情境事件**：前台应用切换、空闲 / 锁屏 / 唤醒、电源和电量、网络变化、显示器变化。现在插件要自己用 Node 轮询，还得 Windows、Mac 各写一份；Rust 那边已有设备事件和窗口焦点的底子。
   - **账号登录助手**：打开浏览器走 OAuth、接回调、令牌存进 `secrets/v1`、到期续期。题目墙上的 Google、Outlook 日历，以后的 GitHub、Notion 这类都卡在这一步。
   - **界面组件包**：按钮、列表行、开关、输入框、空状态、加载中，和岛上的样式一致；现在插件只有 `--fuyu-plugin-*` 主题变量。作者文档和脚手架模板由 E88.2 跟着补。

## 线之间的接口

| 碰头的地方 | 规则 |
|---|---|
| 清单格式、服务类型、插槽定义 | 只由 E88.3 改，改定义的提交单独先提交，再告诉 E88.2；`plugin-cli` 的检查规则和作者文档由 E88.2 跟着补 |
| 包的归属 | 方案把「命令行工具」也算在基座里；这一轮按上表拆开：`create-plugin`、`plugin-cli`、`vscode-extension` 归 E88.2，其余基座的包归 E88.3 |
| 沙箱预览 | E88.1 做完 E77.8.3 后把结论告诉 E88.2；E88.2 的预览和市场的「先试再装」用同一套做法 |
| 设置窗口的插件页 | 由 E88.3 改（访问记录、分级宿主的提示）；E88.2 不改设置窗口 |
| 验收中发现的内核问题 | E88.1 交给 E88.3 |

## 先问用户的事

这些是对外动作，或改变用户已有的东西，做到这一步先停下来问：

- 在 `TixXin/fuyu-plugins` 开 PR、合 PR，或在那里发题目墙
- 发 npm 包（`create-fuyu-plugin`、`fuyu-plugin`、`tauri-cordis`）和 crates.io
- 建文档站、改 `tix.xin` 上的东西
- 分级宿主动手之前（手动安装的插件能做的事会变少）

## 提交和合入

照仓库规则：每条线做完一个能验证的单元就提交，提交前跑 `pnpm test:changed`；被派出去的子会话自己不 land，提交号交回派它的会话，由主会话统一 `pnpm mq:verify` 和 `pnpm mq:land`。
