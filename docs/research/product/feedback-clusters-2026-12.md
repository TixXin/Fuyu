# 近 30 天群反馈聚类与崩溃可观测性调研（2026-12）

> 日期：2026-12-07。问题：（1）近 30 天浮屿用户群反馈与 GitHub `[群反馈]` issue 的聚类分布、已修却反复冒头的问题、平台集中度，以及 **5 个「修一次能消掉一批反馈」的根因方向**；（2）仅通过阅读源码评估浮屿现有崩溃日志与 `frontend-errors.log` 机制在用户崩溃时「能知道什么 / 不知道什么」，给出最小可落地的改进方案。范围：`fuxi-fb list --days 30`（截至 2026-12-07 22:42，80 条，只读未认领）、GitHub `TixXin/Fuyu` 带 `from-wechat` 标签与 `[群反馈]` 标题前缀的全部 issue（42 条 `from-wechat`，其中 39 条带 `[群反馈]`）、仓库崩溃与宿主日志源码（**未读取任何真实用户日志文件**）。相关调研：[autonomous-dev-pipeline.md](../agent/autonomous-dev-pipeline.md)。

## 结论

### 1. 群反馈聚类与 5 个根因方向（修一次消一批）

近 30 天（2026-11-24 至 2026-12-07）共沉淀 **80 条**浮汐群反馈（问题 38、建议 28、提问 14；已处理 65、处理中 7、已建单 3、群里已答 5），对应 GitHub `from-wechat` issue **42 条**（带 `[群反馈]` 标题 39 条，其中 OPEN 12、CLOSED 27）。平台分布呈现**极强 Windows 偏斜**：42 条 `from-wechat` issue 中明确指向 Windows 的有 11 条、双端 7 条、仅 macOS 为 0 条（其余 24 条未写明系统但大部分为通用交互/待办/插件问题，80 条群反馈里仅 `FB-12` 明确为 Mac 独有）。

高频重复与「已标已处理/已合入但仍以变体反复出现」的问题高度集中在两处：**① 展开岛的空白点击/下拉菜单/滚轮切页交互**（近两周连爆 8 条），**② 升级后 Windows 启动/插件/渲染失效**（6 条均为高严重度阻断）；同时浮汐 30 天回访闭环存在明显断层（**已修 35 合并 / 30 发版 / 0 确认，12 条 30 天回访全部处于「等回复」**），导致不少已修或边界明确的问题仍在群里被反复提问。

| 序号 | 根因方向（修一次消一批） | 覆盖反馈（示例） | 核心根因 | 预计消解量 | 优先级 |
|---|---|---|---|---|---|
| 1 | **收口展开岛「浮层退栈 + 外部点击 + 页头排序」统一状态机** | `FB-78`、`FB-79`、`FB-70`、`FB-66`、`FB-67`、`FB-62`、`FB-55`、`FB-47`、`FB-30`、`FB-25`、`FB-14`、`FB-13` | 浮层关闭、空白退层、自动收起、滚轮切页顺序分散在各面板局部回调，缺单一真源，修一个点就回归相邻点 | 12+ 条（且阻断未来高频回归） | **P0** |
| 2 | **Windows 发版前补齐「干净启动 + 升级迁移 + 插件宿主」冒烟门禁** | `FB-80`（#1623）、`FB-75`、`FB-74`（#1604）、`FB-4`/`FB-3`（#1255）、`FB-2`（#1246）、`FB-42`（#1306） | CI 只跑单测和无头回归页，发版前未实跑 Windows Release 产物的导入表/冷启动/旧版升级迁移与宿主就绪探活 | 7 条（全为 P0 级阻断/升级炸裂） | **P0** |
| 3 | **固化 V3 插件设计令牌、语言透传与「首页组件槽位」契约** | `FB-73`（#1685）、`FB-77`（#1605）、`FB-63`、`FB-69`（#1609）、`FB-44`（#1355）、`FB-51`（#1452）、`FB-32`/`FB-29`/`FB-28` | 插件生态起量后缺构建期 UI/暗黑/i18n/首页槽位静态门禁，各插件自行写样式与文案造成割裂 | 11+ 条（覆盖整个 v3 插件体验面） | **P1** |
| 4 | **抽离待办/笔记「实体-归档-循环-提醒」统一生命周期引擎** | `FB-65`（#1500）、`FB-68`、`FB-64`（#1572）、`FB-60`（#1570）、`FB-59`（#1531）、`FB-58`（#1564）、`FB-53`（#1473）、`FB-49`（#1370） | 归档拷贝静态快照、每日重复与提醒状态分散补丁，改编辑或删除路径即出现归档失步/历史丢失/重复失效 | 11 条 | **P1** |
| 5 | **窗口高 DPI/溢出/对比度基座 + 能力边界可见化与发版回访闭环** | `FB-54`、`FB-48`、`FB-45`、`FB-39`、`FB-38`、`FB-33`、`FB-22`、`FB-1`、`FB-11`/`FB-76`、`FB-46`、`FB-21`、`FB-42` | 极端 DPI/美化桌面/毛玻璃缺统一几何与对比度兜底；第三方集成失败静默无提示且群内已修事项缺乏触达确认 | 13+ 条 | **P2** |

### 2. 崩溃可观测性结论与最小改进方案

当前浮屿已有三份本地 64 KB 滚动日志（`crash.log`、`webview-crashes.log`、`frontend-errors.log`）以及前端崩溃边界 + Windows WebView2 GPU 自动降级 WARP，但一旦真实用户在 Release 版本撞上崩溃，**开发侧仍有 6 个关键盲区**：

1. **Rust `crash.log` 无调用栈且符号被 strip**：只记 `file:line:col` 一行且 `Cargo.toml` 开 `strip = true` 无 PDB/dSYM 归档；且钩子在 `home_dir::init()` 之后才装，早期启动 panic 全丢。
2. **原生/系统级崩溃与启动前 DLL 错零记录**：Windows SEH 异常、进程 `abort`、以及像 `FB-80`（#1623 `GetWindowSubclass` 缺符号）这种未进 `main()` 就死的错误完全不触发 `panic::set_hook`。
3. **WebView2 日志缺版本/原因/浏览器进程退出，且 macOS 彻底空白**：`webview-crashes.log` 没记版本号、OS/WebView2 版本与 `FailureReason`（如 `OUT_OF_MEMORY`），丢弃了 `BROWSER_PROCESS_EXITED`；macOS `webview_recovery_unsupported.rs` 对 `WKWebView` 进程终止完全是空实现。
4. **Node 插件宿主崩溃在 Release 下彻底「哑巴」**：`src/desktop/tauri/src/plugin_kernel/mod.rs` 把宿主 `Event::Stderr` 与 `HostState::Down { reason }` 全部 `eprintln!`，而 Windows Release 带 `#![windows_subsystem = "windows"]`、macOS 为 `.app`，stderr 直接丢弃；`safe-mode.json` 只留一个失败计数。
5. **前端堆栈无 sourcemap 映射且截断过狠**：`vite.config.ts` 不产出 sourcemap，`frontend-errors.log` 单行 600 字上限经常把压缩栈顶裁断，无法还原到源码行。
6. **无聚合、无主动提示、用户手工找日志门槛高**：设置页只能定位「最新单个文件」（忽略 `webview-gpu.json` 与 `safe-mode.json`），没有一键复制脱敏诊断摘要，也没有版本级聚合手段。

**最小改进方案（隐私优先，不引入强制远端埋点，分三步 3–5 天落地）**：
- **P0（1–2 天，先把盲区补齐）**：① `main()` 入口即装 panic hook（先缓存后落盘或直接写临时目录）并带前 12 帧回溯摘要；② 给 `webview-crashes.log` 补 `vVERSION` + `FailureReason` + `BrowserProcessExited`，给 macOS 补 `webViewWebContentProcessDidTerminate` 回调记日志并重载；③ 给 `plugin_kernel` 补 `plugin-host-errors.log`（64 KB 滚动，仅记 `HostState::Down` 原因与退出前最后 20 行脱敏 stderr，直接治 `FB-74`/`FB-75` 类无痕失效）。
- **P1（1–2 天，把用户报障成本降到一键）**：在设置页「崩溃诊断日志」与崩溃兜底页加**「复制脱敏诊断摘要」**与**「预填 GitHub Issue」**按钮（一次性拼合版本/OS/WebView 版本/GPU 模式/`safe-mode` 状态及四份日志最近 N 行，自动剔除用户路径与敏感字段），并在检测到上次非正常退出或新增日志时给出可关闭的轻提示条。
- **P2（1 天，发版级可还原与聚合）**：发版 CI 将 Vite hidden sourcemaps 与 Rust PDB/dSYM 作为私有构建产物归档（不打进安装包），并提供本地还原脚本；结合浮汐机器人/GitHub Issue 模板解析脱敏诊断头，按版本号聚合崩溃指纹（完全自愿提交，无后台静默上报）。

---

## 详细

### 一、近 30 天群反馈全景聚类

基于 `fuxi-fb list --days 30` 全量 80 条记录（覆盖 `2026-11-24` 至 `2026-12-07`）与 GitHub 42 条 `from-wechat` issue 交叉归类（每条反馈归入唯一主类，合计 80 条）：

| 聚类主题 | 数量（占比） | 代表反馈与 Issue | 平台集中度 | 典型特征 |
|---|---|---|---|---|
| 1. 展开岛交互：空白点击、弹窗联动、滚轮切页与开合控制 | **17（21.3%）** | `FB-78`(#1622), `FB-79`(#1696), `FB-70`(#1603), `FB-66`/`FB-67`(#1557), `FB-62`(#1565), `FB-55`(#1524), `FB-47`, `FB-36`/`FB-37`(#1292), `FB-30`(#331), `FB-25`(#1295), `FB-23`/`FB-26`, `FB-20`, `FB-14`(#1308), `FB-13` | 双端共有，Windows 上报最多 | **最易连环回归**：修完溢出出滚轮跳跃，修完待办下拉收岛出选项窗未跟随 |
| 2. 插件生态一致性、首页/桌面组件化、SDK 与外观自定义 | **16（20.0%）** | `FB-77`(#1605), `FB-73`(#1685), `FB-72`(#1579), `FB-71`(#1576), `FB-69`(#1609), `FB-63`, `FB-51`(#1452), `FB-50`(#1436), `FB-44`(#1355), `FB-34`, `FB-32`(#1166), `FB-29`(#1230), `FB-28`, `FB-27`(#1357), `FB-10`, `FB-6` | 双端共有（`FB-34` 便携版偏 Win） | 需求高度集中于「把插件放上首页/桌面」和「UI/语言/菜单风格统一」 |
| 3. 即时通讯 / 日历 / 邮件 / 媒体 / 外设集成与零散咨询 | **13（16.3%）** | `FB-76`, `FB-46`(#1369), `FB-43`(#1305), `FB-42`(#1306), `FB-41`, `FB-40`(#1310), `FB-35`, `FB-24`(#1311), `FB-16`, `FB-12`, `FB-11`(#1309), `FB-8`(#1093), `FB-7`(#1094) | 微信/企微/多开强集中 Windows；`FB-12` 仅 Mac | 外部生态变更频繁；失败常静默（如 `FB-42`），已修能力易被重复询问 |
| 4. 待办与笔记数据模型、循环/提醒/归档及交互 | **12（15.0%）** | `FB-68`, `FB-65`(#1500), `FB-64`(#1572), `FB-61`(#832), `FB-60`(#1570), `FB-59`(#1531), `FB-58`(#1564), `FB-57`(#1529), `FB-56`(#1525), `FB-53`(#1473), `FB-52`(#1467), `FB-49`(#1370) | 双端共有 | 12-02 至 12-06 集中爆发 12 条，属于深度重度用户把待办当主力工具后的系统性短板 |
| 5. 窗口几何、任务栏/美化桌面兼容、视觉渲染与 DPI | **11（13.8%）** | `FB-54`(#1475), `FB-48`, `FB-45`, `FB-39`(#1294), `FB-38`(#1293), `FB-33`(#1151), `FB-31`(#1356), `FB-22`(#1312/#1296), `FB-15`, `FB-5`(#1254), `FB-1`(#1244) | **强集中 Windows**（任务栏、美化桌面、DWM 阴影、高 DPI） | 外部桌面环境多样性大，仅靠默认分辨率回归页覆盖不到 |
| 6. 升级破坏、启动/渲染/进程崩溃 | **6（7.5%）** | `FB-80`(#1623), `FB-75`, `FB-74`(#1604), `FB-4`(#1255), `FB-3`(#1255), `FB-2`(#1246) | **几乎 100% 集中 Windows** | 占比虽仅 7.5%，但每条都是「装完打不开 / 升级全灭 / 黑屏」，破坏力最大 |
| 7. AI Agent 卡片、用量环与审批联动 | **5（6.3%）** | `FB-21`(#1307), `FB-19`(#1297), `FB-18`, `FB-17`, `FB-9` | 双端共有 | 多为小尺寸卡片信息截断、开关隐藏入口不可逆、跨窗跳转与焦点联动 |

#### 「已标记已处理/已修复，但仍反复冒头」的典型问题

1. **空白点击与弹层关闭联动（连发 4 轮）**：`FB-55`（#1524，12-06 已处理：待办下拉点岛其他处收起岛）→ 同日又出 `FB-62`（#1565，岛收起后弹出选项窗未跟随收起）→ 随后 `FB-66`/`FB-67`（#1557，点空白收整个岛，要求先收菜单再返上级）。根因是按单个弹窗打补丁而非统一浮层退栈。
2. **页头溢出与滚轮切页（连发 4 轮）**：`FB-30`（#331，11-26 已处理：展开页图标溢出需滚轮拨动）→ 12-07 连续冒出 `FB-70`（#1603，滚轮切页顺序跳跃）、`FB-78`（#1622，不循环且卡顿）、`FB-79`（#1696，滚轮切页时选项菜单展示不完整）。属于修溢出引入滚轮切页后，缺少统一排序源和联动退栈约束。
3. **升级后插件不可用 / 界面起不来（跨版本反复）**：11-24 的 0.3.14-beta.1 出现 `FB-3`/`FB-4`（#1255，升级后黑屏/GPU 崩溃）与 `FB-2`（#1246，关机 `node.exe` 报错）；12-06/07 的 0.3.16-beta.9 再次出现 `FB-74`/`FB-75`（#1604，升级后本地/全部插件无法运行）与 `FB-80`（#1623，安装后直接报 `GetWindowSubclass` 缺失无法启动）。说明发布门禁尚未兜住「安装包级 + 升级态」回归。
4. **企业微信消息详情与微信多开（修完仍被重复问）**：`FB-11`（#1309，11-30 已合入 PR#1313）解决企微详情显示后，12-06 仍有 `FB-76` 重复询问是否支持；`FB-46`（#1369 微信多开）也反复出现。配合 `fuxi-fb` 头部统计「已修 35 合并 / 30 发版 / **0 确认**；30 天回访 12：**等回复 12**」，说明「修完合入」到「群友感知并验证」之间存在信息断层。

---

### 二、5 个「修一次能消掉一批反馈」的根因方向

#### 方向 1：收口展开岛「浮层退栈 + 外部点击 + 页头切页」统一状态机（P0）
- **覆盖反馈**：`FB-78`、`FB-79`、`FB-70`、`FB-66`、`FB-67`、`FB-62`、`FB-55`、`FB-47`、`FB-30`、`FB-25`、`FB-14`、`FB-13`（12+ 条）。
- **根因**：各面板的下拉菜单、选项弹窗、确认框、空白点击监听与页头滚轮切页各自维护局部状态，缺乏统一「轻浮层栈（dismiss stack）」与「可见标签单一顺序源」。
- **治本做法**：
  1. 在岛容器层建统一浮层注册表：空白点击或 `Esc` 严格按「栈顶菜单/弹窗 → 子页面返回上级 → 收起展开岛」三级消费；岛收起（含自动收缩、失焦、快捷键）前强制清空浮层栈。
  2. 页头渲染顺序与滚轮切页共享同一纯函数输出的有序页签列表，内置循环、节流防卡顿，切页时自动关闭已打开的浮层菜单。
  3. 补 1 组纯函数单测 + 展开岛交互回归用例锁死这三条不变量。

#### 方向 2：Windows 发版前补齐「干净启动 + 升级迁移 + 插件宿主」冒烟门禁（P0）
- **覆盖反馈**：`FB-80`（#1623）、`FB-75`、`FB-74`（#1604）、`FB-4`/`FB-3`（#1255）、`FB-2`（#1246）、`FB-42`（#1306）（7 条高危阻断）。
- **根因**：如 [autonomous-dev-pipeline.md](../agent/autonomous-dev-pipeline.md) 所指，常规 CI 只跑 `cargo test` / `clippy` 与无头前端测试，[.github/workflows/release-smoke.yml](../../../.github/workflows/release-smoke.yml) 仅在发版时手动跑且覆盖面偏薄；Release 产物缺少 ComCtl32 v6 清单、旧版插件升级目录兼容破坏、关机时 Node 宿主异常退出均未能提前拦截。
- **治本做法**：
  1. 在 Windows Release 产物构建后强制跑静态 + 动态冒烟：① 校验 PE 导入表与内嵌 manifest（阻断 `GetWindowSubclass` 等 ComCtl32 v6 缺失回归）；② 启动打包后 `fuyu.exe`（配隔离 `FUYU_HOME`），验证主窗口就绪 + 插件宿主 `ready` + 模拟上一版本第三方插件目录升级加载成功 + 优雅退出无崩溃日志；③ 写入 `plugin-host-errors.log`（见第三节），让任何插件升级失败都有明确落盘原因与前端可读提示。

#### 方向 3：固化 V3 插件设计令牌、语言透传与「首页组件槽位」契约（P1）
- **覆盖反馈**：`FB-73`（#1685）、`FB-77`（#1605）、`FB-63`、`FB-69`（#1609）、`FB-44`（#1355）、`FB-51`（#1452）、`FB-32`、`FB-29`、`FB-28`、`FB-72`、`FB-71`（11+ 条）。
- **根因**：v3 插件体系刚开放，各插件的配色、暗黑模式、字体、右键菜单、语言来源（系统语言 vs 应用通用设置）和首页展示方式各自为政，导致用户同时反馈「UI 质量参差」「语言不跟随」「想把插件放到首页/桌面」。
- **治本做法**：
  1. 在 `packages/plugin-base` 与宿主协议层固化「设计令牌 + `locale` 强同步 + 统一暗黑右键菜单原语」，并在 `pnpm check` 对官方插件跑样式/i18n 一致性门禁。
  2. 提供标准化的「首页小组件槽位（Home Widget Slot）」宣言协议，允许任意插件声明紧凑卡片视图供用户一键固定到首屏（同时消解 `FB-63`、`FB-77` 并为 `FB-69` 桌面组件复用同一卡片契约）。

#### 方向 4：抽离待办与笔记「实体-归档-循环-提醒」统一生命周期引擎（P1）
- **覆盖反馈**：`FB-65`（#1500）、`FB-68`、`FB-64`（#1572）、`FB-61`（#832）、`FB-60`（#1570）、`FB-59`（#1531）、`FB-58`（#1564）、`FB-57`（#1529）、`FB-56`（#1525）、`FB-53`（#1473）、`FB-49`（#1370）（11 条）。
- **根因**：待办归档采用静态快照拷贝、循环规则与提醒判定分散在 UI 和不同钩子中，导致「改待办归档不跟着变」「删待办归档没了」「每日重复隔天失效」「笔记隔天看不到历史」在同一周集中爆发。
- **治本做法**：
  1. 将待办的归档视图改为基于主实体状态（`archivedAt` / `deletedAt`）的投影而非独立静态副本；统一循环推进引擎（处理跨日重置、循环节点信息、次数/日期停止条件）和临期/到期/逾期提醒调度器。
  2. 笔记默认保留日期索引与历史时间线切换；高危删除动作统一走原位二次确认。用纯函数单测覆盖跨天、编辑后归档同步、软删恢复。

#### 方向 5：窗口高 DPI/溢出/对比度基座 + 能力边界可见化与发版回访闭环（P2）
- **覆盖反馈**：`FB-54`、`FB-48`、`FB-45`、`FB-39`、`FB-38`、`FB-33`、`FB-31`、`FB-22`、`FB-15`、`FB-5`、`FB-1`、`FB-11`/`FB-76`、`FB-46`、`FB-21`、`FB-42`（15 条）。
- **根因**：① 折叠条、展开面板、任务栏模式和新手引导在高缩放/窄屏/流彩毛玻璃/第三方美化桌面下缺少统一的溢出保底、阴影边界和对比度护栏；② 第三方集成（钉钉日历、代理邮箱、企微）静默失败不报错，且已修复的问题在群里缺少触达与验证闭环（`0 确认 / 12 等回复`）。
- **治本做法**：
  1. 在回归测试矩阵里纳入 150%/200% 缩放、收起条满载与流彩毛玻璃文字对比度检查；把「面板尺寸恢复默认」与「被全关的开关仍留重开入口（如 `FB-21`）」作为设置页通用规范。
  2. 所有外部集成（日历/邮箱/通知源）强制保留最后一次错误摘要与状态徽章（消灭静默失败）；发版时自动生成简明群内变更摘要（带已修 `FB-N` 列表），缩短回访确认路径。

---

### 三、崩溃报告与可观测性现状审计（仅基于源码）

以下审计严格基于仓库源码（未读取任何真实用户日志），按崩溃发生面逐层对照「现在能知道什么」与「不知道什么」：

| 崩溃 / 异常面 | 现有实现源码 | 本地落盘文件与规则 | 现在能知道什么 | 现在的盲区（不知道什么） |
|---|---|---|---|---|
| **1. Rust Panic** | [panic_log.rs](../../../src/desktop/tauri/crates/fuyu-kernel/src/home_dir/panic_log.rs)、[home_dir.rs](../../../src/desktop/tauri/src/home_dir.rs#L198)、[lib.rs](../../../src/desktop/tauri/src/lib.rs#L133) | `<home>/crash.log`，64 KB 封顶删前半，每条 1 行（msg 截 240 字） | 时间、`vVERSION`、线程名、`info.location()`（`file:line:col`）、单行脱敏 msg | ① **无调用栈（backtrace）**，遇到 `core::panicking` 或通用 helper 无法定位上层调用者；② [Cargo.toml](../../../src/desktop/tauri/Cargo.toml#L116-L118) 开 `strip = true` 且无 PDB/dSYM 归档；③ hook 在 `home_dir::init()` 后才装，此前启动阶段（`rename_migration`、`dev_lane` 等）panic 丢失 |
| **2. 原生崩溃 / 启动前加载失败** | [main.rs](../../../src/desktop/tauri/src/main.rs)（Release 隐藏控制台） | **无** | **几乎为零** | Windows SEH（访问冲突、栈溢出）、FFI/C 库 abort、`FB-80`（#1623 `GetWindowSubclass` 缺符号在 `main()` 前由 OS Loader 终止）、macOS `SIGSEGV`/`EXC_BAD_ACCESS` 均不走 Rust `panic::set_hook`，本地无任何记录 |
| **3. Windows WebView2 进程崩溃/白屏** | [webview_recovery.rs](../../../src/desktop/tauri/src/webview_recovery.rs)、[win32/webview_crash.rs](../../../src/desktop/tauri/crates/fuyu-platform/src/win32/webview_crash.rs)、[webview_gpu.rs](../../../src/desktop/tauri/src/webview_gpu.rs)、[webview_visibility.rs](../../../src/desktop/tauri/src/webview_visibility.rs) | `<home>/webview-crashes.log`（64 KB 封顶）+ `webview-gpu.json` | 窗口 label、`renderer-exited` / `renderer-unresponsive` / `gpu-process-exited`、退出码、自愈动作（`reloaded` / `gave-up` / `switch-to-warp-restart`）及窗口可见性自愈 | ① 日志行**缺 `vVERSION`、OS 版本与 WebView2 Runtime 版本**，升级后多版本混在一份文件里难区分；② `classify_kind()` 丢弃了 `BROWSER_PROCESS_EXITED`、`FRAME_RENDER_PROCESS_EXITED`、`UTILITY_PROCESS_EXITED`；③ 未读取 `COREWEBVIEW2_PROCESS_FAILED_REASON`（如 `OUT_OF_MEMORY`、`UNEXPECTED`） |
| **4. macOS WKWebView 崩溃/白屏** | [webview_recovery_unsupported.rs](../../../src/desktop/tauri/src/webview_recovery_unsupported.rs) | 仅调用 `panic_log::install()`，**无 WebView 恢复与日志** | **零** | 未挂接 `WKNavigationDelegate` 的 `webViewWebContentProcessDidTerminate:`，macOS 上 WebContent 进程 OOM/崩掉导致白屏时既不自动重载，也不留任何日志 |
| **5. 前端 JS / React 异常** | [crashReporter.ts](../../../src/desktop/ui/lib/crash-report/crashReporter.ts)、[errorSummary.ts](../../../src/desktop/ui/lib/crash-report/errorSummary.ts)、[recovery.ts](../../../src/desktop/ui/lib/crash-report/recovery.ts)、[main.tsx](../../../src/desktop/ui/main.tsx)、[frontend_log.rs](../../../src/desktop/tauri/crates/fuyu-kernel/src/home_dir/frontend_log.rs) | `<home>/frontend-errors.log`，64 KB 封顶，单行 600 字；单会话限流 20 条 | 覆盖面较好：`error`、`unhandledrejection`、React `render`/`uncaught`、`startup`、`slot`、`island-frames`；记录时间、`vVERSION`、窗口 label、kind、消息与脱敏去 origin 的压缩栈；支持 60s 内重载一次再进兜底页 | ① [src/desktop/ui/vite.config.ts](../../../src/desktop/ui/vite.config.ts) 不生成 sourcemap，日志里只有压缩后 `assets/xxx.js:1:2345`，难以反查源码行；② Rust 侧单行 600 字上限经常把 message 后的关键栈帧截断；③ 通过 Tauri `invoke` 上报，若启动期 IPC/WebView 桥损坏则落盘失败 |
| **6. Node 插件宿主崩溃与退出** | [plugin_kernel/mod.rs](../../../src/desktop/tauri/src/plugin_kernel/mod.rs#L245-L260)、[safe_mode.rs](../../../src/desktop/tauri/src/plugin_kernel/safe_mode.rs)、[supervisor.rs](../../../src/desktop/tauri/crates/plugin-base/src/supervisor.rs#L285-L299) | `plugins-v3/safe-mode.json`（仅 `{ failures, updatedAt }`） | 安全模式触发计数与时间戳；开发控制台可见 stderr | **重大盲区**：`mod.rs:256-257` 将 `HostState::Down { reason }` 与全部 `Event::Stderr(line)` 仅打到 `eprintln!`；Release 版无控制台，**所有 Node 宿主崩溃堆栈、退出码、插件加载报错在用户机器上彻底蒸发**，导致 `FB-74`/`FB-75`/`FB-2` 事后无从取证 |
| **7. 用户取证入口与发版级聚合** | [CrashLogsSection.tsx](../../../src/desktop/ui/windows/settings/sections/CrashLogsSection.tsx)、[home_dir/commands.rs](../../../src/desktop/tauri/src/home_dir/commands.rs#L31-L40)、[panic_log.rs](../../../src/desktop/tauri/crates/fuyu-kernel/src/home_dir/panic_log.rs#L60) | 设置页只调用 `latest_crash_log()` | 有日志时在资源管理器/访达高亮最新那 **1 个**文件 | ① 只扫描 3 个文件，忽略 `webview-gpu.json`、`safe-mode.json` 与宿主错误；② 只能开单文件，多文件并发故障（如 GPU 崩 + 前端报错）易漏；③ 无「一键复制脱敏诊断包」、无「上次异常退出」提示、无跨用户按版本聚合，开发侧只能等群友手动找文件截图 |

> 顺带核实：[uninstall_cleanup.rs](../../../src/desktop/tauri/src/uninstall_cleanup.rs#L15-L19) 清单同时包含历史文件名 `"panic.log"` 与现行 `"crash.log"`、`webview-crashes.log`、`frontend-errors.log`，卸载清理已覆盖现行三份日志；后续若新增 `plugin-host-errors.log` 须同步加入该清单及 [data-storage.md](../../architecture/data-storage.md)。

---

### 四、崩溃可观测性最小改进方案（隐私优先、可渐进落地）

坚持浮屿「默认零静默遥测、所有日志本地可控且脱敏」原则，按收益/工期分三阶段：

#### P0：先堵住 4 个最痛的本地盲区（1–2 天，纯后端/原生改动，零隐私风险）
1. **插件宿主错误落盘（`plugin-host-errors.log`，64 KB 滚动）**：
   - 在 [plugin_kernel/mod.rs](../../../src/desktop/tauri/src/plugin_kernel/mod.rs#L254-L260) 中维护一个 30 行环形内存缓冲存 `Event::Stderr`（脱敏去除绝对用户路径），当触发 `HostState::Down { generation, reason }` 或 `safe_mode` 升级时，将 `time vVERSION gen=... reason=...` 连同最近 10–20 行 stderr 摘要追加写入 `<home>/plugin-host-errors.log`（复用 `append_capped`），并同步加入 `latest_crash_log()` 与 `uninstall_cleanup.rs`。
2. **Rust `crash.log` 提前安装 + 精简回溯帧**：
   - 在 `fuyu_lib::run()` 开头即安装 panic hook（若 `home_dir::current()` 尚未就绪，退回 `std::env::temp_dir().join("fuyu-early-crash.log")`），并在 hook 内以 `std::backtrace::Backtrace::force_capture()` 抽取前 12 帧非 `std::`/`core::` 符号（或原始帧地址），单条上限从 240 放宽到 1024 字节，仍保持 64 KB 总上限。
3. **补齐双端 WebView 崩溃字段**：
   - Windows（[win32/webview_crash.rs](../../../src/desktop/tauri/crates/fuyu-platform/src/win32/webview_crash.rs) + [webview_recovery.rs](../../../src/desktop/tauri/src/webview_recovery.rs)）：日志头补 `vVERSION`、OS 版本与 WebView2 版本；通过 `ICoreWebView2ProcessFailedEventArgs2::Reason` 读取并记录失败原因（如 `OUT_OF_MEMORY`）；补录 `BROWSER_PROCESS_EXITED`、`FRAME_RENDER_PROCESS_EXITED`、`UTILITY_PROCESS_EXITED`（后两类仅记日志不强行整窗重载）。
   - macOS（[webview_recovery_unsupported.rs](../../../src/desktop/tauri/src/webview_recovery_unsupported.rs) → 拆出 `macos` 实现）：挂载 `webViewWebContentProcessDidTerminate:` 回调，复用同一限流恢复与 `webview-crashes.log` 格式记录并尝试重载。
4. **放宽 `frontend-errors.log` 单行预算**：
   - [frontend_log.rs](../../../src/desktop/tauri/crates/fuyu-kernel/src/home_dir/frontend_log.rs) 将单行上限从 600 字节提至 1200 字节（单独给 `msg` 300 字 + `stack` 900 字），避免长报错把顶层调用栈全截掉。

#### P1：把用户报障变成「一键复制脱敏诊断摘要」（1–2 天）
1. **新增 Tauri 命令 `collect_diagnostic_summary`**：
   - 一次性读取并拼装纯文本 Markdown 诊断块（≤ 8 KB）：应用版本、OS 版本/架构、WebView 运行时版本、GPU 模式（`webview-gpu.json`）、插件安全模式（`safe-mode.json`），以及 `crash.log` / `webview-crashes.log` / `frontend-errors.log` / `plugin-host-errors.log` 各自最近 5 条记录。
   - 统一脱敏管线：把用户主目录替换为 `~`、剔除 `email`/`token`/`key=` 类片段，绝不读取剪贴板、消息正文或密钥文件。
2. **设置页与崩溃兜底页加一键按钮**：
   - 在 [CrashLogsSection.tsx](../../../src/desktop/ui/windows/settings/sections/CrashLogsSection.tsx) 与 `WindowCrashFallback` 并排提供「复制诊断摘要」和「打开预填 Issue」按钮（保留原有「定位日志」入口），用户往微信群或 GitHub 粘贴一次就能交齐全部现场。
3. **上次崩溃轻提醒（可选开关）**：
   - 启动时比对四份日志最新时间戳与 `localStorage` 里记录的 `lastAckCrashAt`：若检测到上次运行后新增崩溃日志（如 GPU 刚自动切 WARP 或刚触发插件安全模式），在设置入口或岛内弹出一次性轻提示，引导一键复制反馈。

#### P2：发版级堆栈还原与轻量版本聚合（1 天，配合发版流水线）
1. **发版 CI 归档符号与 Hidden Sourcemap**：
   - Vite 生产构建启用 `build.sourcemap = "hidden"`（浏览器不加载、不打进最终安装包，由打包脚本移出 `dist` 另存为 GitHub Release 私有/Workflow 产物）；Rust Release 保留分离调试符号（Windows `.pdb` / macOS `.dSYM`，通过 `split-debuginfo` 或 `debug = "line-tables-only"` + 独立 strip 归档）。新增本地 CLI 脚本，输入版本号 + 用户贴出的堆栈即可 1 秒还原源码文件与行号。
2. **基于现有反馈通道的版本级聚合（零新增后台服务）**：
   - 为诊断摘要首行加入固定格式指纹（如 `FuyuDiag v0.3.16-beta.10 win-x64 gpu=auto safe=0`），由浮汐机器人 / GitHub Actions 在收到含诊断头的反馈时自动提取版本号与错误指纹并按版本聚类统计；若未来需要主动捕获全量无反馈崩溃，再评估**明确 opt-in（默认关闭）**的匿名崩溃计数/摘要上报，绝不默认静默上传。

---

## 来源

- 浮汐群反馈快照（只读）：`fuxi-fb list --days 30`（查询时间 2026-12-07 22:42，80 条：`FB-1` 至 `FB-80`）。
- GitHub Issue 检索（查询时间 2026-12-07）：`gh issue list --repo TixXin/Fuyu --state all --label from-wechat`（42 条）与 `--search "[群反馈] in:title"`（39 条）。
- 仓库崩溃与日志源码：
  - [src/desktop/tauri/src/main.rs](../../../src/desktop/tauri/src/main.rs)
  - [src/desktop/tauri/src/lib.rs](../../../src/desktop/tauri/src/lib.rs)
  - [src/desktop/tauri/Cargo.toml](../../../src/desktop/tauri/Cargo.toml)
  - [src/desktop/tauri/src/home_dir.rs](../../../src/desktop/tauri/src/home_dir.rs)
  - [src/desktop/tauri/crates/fuyu-kernel/src/home_dir/panic_log.rs](../../../src/desktop/tauri/crates/fuyu-kernel/src/home_dir/panic_log.rs)
  - [src/desktop/tauri/crates/fuyu-kernel/src/home_dir/frontend_log.rs](../../../src/desktop/tauri/crates/fuyu-kernel/src/home_dir/frontend_log.rs)
  - [src/desktop/tauri/src/home_dir/commands.rs](../../../src/desktop/tauri/src/home_dir/commands.rs)
  - [src/desktop/tauri/src/webview_recovery.rs](../../../src/desktop/tauri/src/webview_recovery.rs)
  - [src/desktop/tauri/src/webview_recovery_unsupported.rs](../../../src/desktop/tauri/src/webview_recovery_unsupported.rs)
  - [src/desktop/tauri/src/win32/webview_crash.rs](../../../src/desktop/tauri/crates/fuyu-platform/src/win32/webview_crash.rs)
  - [src/desktop/tauri/src/webview_gpu.rs](../../../src/desktop/tauri/src/webview_gpu.rs)
  - [src/desktop/tauri/src/webview_visibility.rs](../../../src/desktop/tauri/src/webview_visibility.rs)
  - [src/desktop/tauri/src/uninstall_cleanup.rs](../../../src/desktop/tauri/src/uninstall_cleanup.rs)
  - [src/desktop/tauri/src/plugin_kernel/mod.rs](../../../src/desktop/tauri/src/plugin_kernel/mod.rs)
  - [src/desktop/tauri/src/plugin_kernel/safe_mode.rs](../../../src/desktop/tauri/src/plugin_kernel/safe_mode.rs)
  - [src/desktop/tauri/crates/plugin-base/src/supervisor.rs](../../../src/desktop/tauri/crates/plugin-base/src/supervisor.rs)
  - [src/desktop/ui/main.tsx](../../../src/desktop/ui/main.tsx)
  - [src/desktop/ui/lib/crash-report/crashReporter.ts](../../../src/desktop/ui/lib/crash-report/crashReporter.ts)
  - [src/desktop/ui/lib/crash-report/errorSummary.ts](../../../src/desktop/ui/lib/crash-report/errorSummary.ts)
  - [src/desktop/ui/lib/crash-report/recovery.ts](../../../src/desktop/ui/lib/crash-report/recovery.ts)
  - [src/desktop/ui/lib/crash-report/api.ts](../../../src/desktop/ui/lib/crash-report/api.ts)
  - [src/desktop/ui/components/window-crash/WindowCrashBoundary.tsx](../../../src/desktop/ui/components/window-crash/WindowCrashBoundary.tsx)
  - [src/desktop/ui/windows/settings/sections/CrashLogsSection.tsx](../../../src/desktop/ui/windows/settings/sections/CrashLogsSection.tsx)
  - [src/desktop/ui/vite.config.ts](../../../src/desktop/ui/vite.config.ts)
  - [.github/workflows/release-smoke.yml](../../../.github/workflows/release-smoke.yml)
- 相关调研文档：[docs/research/agent/autonomous-dev-pipeline.md](../agent/autonomous-dev-pipeline.md)。
