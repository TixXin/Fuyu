# 同类产品近 60 天更新扫描与任务池候选（2026-12）

> 日期：2026-12-07。问题：扫描近 60 天（2026-10 至 2026-12）四类同类产品更新，挑出浮屿尚未实现、用户价值高、两天内可完成第一版的 10–15 项候选用作两台机器任务池补充。范围：GitHub Releases 一手接口（`boring.notch`、`Atoll`、`PowerToys`、`ZTools`、`FluentFlyout`、`WinLand`、`OpenPixel`、`DynotchFlow`、`CodexBar`、`AgentDeck`、`CC Switch`）及官网更新日志搜索（NotchNook、DynamicLake、Alcove、Raycast、uTools、Vibe Island）。去重基准：`docs/architecture/platforms.md`、`docs/architecture/history/roadmap-plan.md`、`docs/tasks/`（含 `0-archive/`）、`gh issue list --state open` 与当前源码。相关调研：[competitive-landscape.md](competitive-landscape.md)。

## 结论

近 60 天竞品的迭代重心明显从「堆砌基础组件」转向**高频微交互打磨、跨工具自动化闭环、以及 AI 代理深度成本/路径/防中断管理**：

1. **Mac / Windows 岛类**：Atoll v3.0/3.1、OpenPixel v0.5.145–148、FluentFlyout v2.17、DynotchFlow v1.0.5 都在补齐「不与系统打架」（Windows 隐藏原生 OSD、防误触冷却、非自然滚动归一化、浏览器歌词提前量）和「岛上直接处理完」（输出设备切换、文件转格式/压缩、Top 进程内存整理）。
2. **启动器与效率工具**：Raycast Q4、PowerToys Command Palette v0.102、ZTools v3.3.0/3.3.1-beta.1、uTools v8.0.2 把重心放在「零打字快捷固定栏（`Alt+1~9`）」「兜底搜索与市场直达」「应用级 Cron 定时动作」「AI 对话追问排队与编辑重发」。
3. **AI 代理伴侣**：Vibe Island v1.0.57、CodexBar v0.85、CC Switch v4.0.49 在浮屿已领先的 17+ 家接入与 B100 审批/审阅之外，提供了四个低成本高收益的新切口：**Agent 运行防休眠联动**、**费用按项目/模型拆分排行**、**各家自定义配置目录覆盖**、**审批与提问分开配置自动展开策略**。

经严格对照现有代码、`docs/tasks/` 与 open issues 去重后，共筛出 **14 条**「浮屿还没有、用户价值高、两天内可交付第一版」的候选，其中 **11 条完全不依赖真机验证**（非常适合优先派给两台无人值守会话），**3 条涉及原生系统交互需真机抽测**。

### 推荐优先派单速览（按「价值 × 可无真机闭环」）

| 编号 | 候选名称 | 平台 | 无真机可验 | 预计工期 | 适合优先派给 |
|---|---|---|---|---|---|
| 1 | 有 Agent 运行时自动防休眠（含手动限时锁） | 双端 | 核心可单测，实睡需真机 | 1–1.5 天 | Win / Mac |
| 2 | Windows 隐藏系统原生音量/亮度 OSD（防双弹窗） | 仅 Windows | 否（需 Win 真机） | 1–1.5 天 | Windows |
| 3 | 统一搜索「快捷固定栏」+ `Alt+1~9` / `⌘1~9` 直达 | 双端 | **是** | 1–1.5 天 | 任意（优先 Win） |
| 4 | 统一搜索直达插件市场 + 自定义兜底搜索项（Fallbacks） | 双端 | **是** | 1–1.5 天 | 任意（优先 Win） |
| 5 | 应用级定时动作调度器（Cron / 每日 / 间隔触发已有动作） | 双端 | **是** | 1.5–2 天 | 任意（优先 Win） |
| 6 | 岛上快问流式生成时「追问排队」与「编辑重发」 | 双端 | **是** | 1 天 | 任意（优先 Win） |
| 7 | AI Agent 费用按「项目 / 模型」维度拆分排行 | 双端 | **是** | 1–1.5 天 | 任意（优先 Win） |
| 8 | AI Agent 自定义配置目录覆盖（按家覆盖） | 双端 | **是** | 1.5–2 天 | 任意（优先 Win） |
| 9 | AI 审批与提问分开自动展开策略 + 收起条紧凑额度微条 | 双端 | **是** | 1–1.5 天 | 任意（优先 Win） |
| 10 | 音频输出设备一键切换（岛内系统组件 / 音乐页） | 双端 | 否（需双端真机） | 1.5–2 天 | Win + Mac 协作 |
| 11 | 文件中转一键图片格式转换与多选 ZIP 压缩 | 双端 | **是** | 1.5 天 | 任意（优先 Win） |
| 12 | 系统组件「高内存进程 Top 5 一览 + Windows 安全释放」 | 双端（Trim 仅 Win） | 列表可单测，Trim 需 Win 抽测 | 1.5 天 | Windows |
| 13 | 浏览器/原生播放器歌词人声提前量补偿 + 滚轮切页方向反转 | 双端 | **是** | 1 天 | 任意（优先 Win） |
| 14 | AI 服务商配置复制/快速启停 + 录屏停止按钮 350ms 防误触 | 双端 | **是** | 0.5–1 天 | 任意（优先 Win） |

---

## 详细候选清单（14 条）

### 1. 有 Agent 运行时自动防休眠（Keep Awake / Caffeine 联动）

- **是什么**：提供轻量防休眠能力：既支持手动开关（附 30 分钟 / 1 小时 / 2 小时限时自动释放），也支持在「AI Agent」设置开启「有会话运行或等待时自动阻止系统休眠」，全部会话空闲后自动释放系统电源断言，不阻止息屏或提供可选「允许息屏仅保活系统」。
- **谁有**：Vibe Island（2026-10~11，Agent 活跃时保持 Mac 唤醒）[1]、Atoll v3.0+（2026-11，防休眠功能）[2]、PowerToys v0.103.3151（2026-11-13，Awake 增强）[3]。
- **为什么值得做**：长耗时 Claude Code / Codex / Antigravity 任务跑到一半电脑睡眠断网是最常见的开发者翻车点；系统 API 极简（Windows `SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED)`，macOS `IOPMAssertionCreateWithName`），零额外权限、零后台轮询、进程退出自动释放。
- **Windows / Mac 哪边做**：双端（两平台各自封装几十行电源断言，共享引用计数管理器与前端控制）。
- **大致改哪些目录**：`src/desktop/tauri/src/win32/`、`src/desktop/tauri/src/macos/`、`src/desktop/tauri/src/system/`、`src/desktop/ui/features/agent-status/`、`src/desktop/ui/i18n/sections/`（手动开关也可按阶段 4.4 兼作官方插件样板 `plugins/v3/official/`）。
- **能不能不靠真机验证**：引用计数合并（手动锁 + Agent 锁）、超时释放、异常释放与设置联动可完全靠 Rust / `node:test` 单测与回归页验证；实际阻止系统睡眠需真机静置一次抽测确认。

### 2. Windows 隐藏系统原生音量/亮度 OSD 弹窗（防双弹窗）

- **是什么**：在 Windows 设置的「系统提示（音量 / 亮度）」下增加可选开关（默认关闭）：启用后按硬件音量/亮度键时隐藏 Windows 原生 `NativeHWNDHost` / `XamlExplorerHostIslandWindow` 弹层，只由浮屿顶部岛提示；关闭开关或浮屿退出时自动恢复原生弹层。
- **谁有**：FluentFlyout v2.16.1（2026-10-27，优化原生音量 OSD 隐藏防双弹）[4]、OpenPixel v0.5.145（2026-12-05，Native Windows OSD Replacement）[5]。
- **为什么值得做**：浮屿已有音量/亮度岛内提示，但 Windows 用户按音量键常出现「左上角原生条 + 顶部浮屿」双弹窗，观感割裂；在 Windows 岛类工具里属于呼声极高的体验分水岭。
- **Windows / Mac 哪边做**：仅 Windows（macOS 的 `OSDUIHelper` 受 SIP 限制不宜强杀，Mac 设置里隐藏该项）。
- **大致改哪些目录**：`src/desktop/tauri/src/win32/`、`src/desktop/tauri/src/system_levels/`、`src/desktop/ui/lib/settings/`、`src/desktop/ui/features/system-levels/`、`src/desktop/ui/i18n/sections/settings/`。
- **能不能不靠真机验证**：**不能完全不靠真机**——窗口类名筛选与恢复状态机可写 Rust 单测，但真实 Win11 硬件音量/亮度键压制与退出恢复必须在 Windows 真机确认。

### 3. 统一搜索「快捷固定栏」与快捷键直达（`Alt+1~9` / `⌘1~9`）

- **是什么**：在统一搜索（`Ctrl+Alt+Space`）空输入态下，于搜索框正下方展示一排可自定义的「快捷固定栏」（最多 9 格），支持把高频应用、文件、动作或插件命令右键固定、拖拽重排，打开搜索后直接按 `Alt+1~9`（Mac `⌘1~9`）一键执行。
- **谁有**：PowerToys Command Palette v0.102（2026-10-21，Quick-Access Shelf + `Alt+1~9` / 拖拽重排）[6]。
- **为什么值得做**：目前统一搜索每次都需键入关键词过滤；补上固定栏后，高频打开终端、文档或一键动作变成「呼出 + 数字键」两下完成，与浮屿「一眼 + 一下」理念高度契合。
- **Windows / Mac 哪边做**：双端（纯前端 + `localStorage`）。
- **大致改哪些目录**：`src/desktop/ui/features/search/`、`src/desktop/ui/i18n/sections/`、`tests/unit/`、`tests/regression/`、`docs/architecture/contracts.md`。
- **能不能不靠真机验证**：**能**（固定项存储/归一化、拖拽顺序、快捷键分发走 `node:test` 单测，界面走统一搜索回归页快照）。

### 4. 统一搜索直达插件市场 + 自定义兜底搜索项（Fallbacks）

- **是什么**：① 当统一搜索结果为空或排在列表末尾时，提供可自定义的兜底搜索项（默认内置「网页搜索」「交给岛上快问」「在插件市场搜索」），并可在搜索项动作菜单一键「加入 / 移出兜底项」；② 支持直接在统一搜索框检索并跳转到设置窗口对应插件市场分类或详情。
- **谁有**：uTools v8.0.2（2026-11，搜索框新增应用市场分类直达）[7]、Raycast（2026-11~12，动作面板一键 `Add to / Remove from Fallbacks`）[8]。
- **为什么值得做**：解决启动器「搜不到即死胡同」的断点，同时给浮屿插件市场增加高频曝光入口，促进生态转化。
- **Windows / Mac 哪边做**：双端（通用前端 + Node 搜索宿主）。
- **大致改哪些目录**：`src/desktop/ui/features/search/`、`src/desktop/ui/features/search/host/`、`src/desktop/ui/windows/settings/`（接收市场定位参数）、`src/desktop/ui/i18n/sections/`、`tests/unit/`、`tests/regression/`。
- **能不能不靠真机验证**：**能**（兜底规则、URL/动作拼装与市场索引匹配全可 `node:test` 与回归页覆盖）。

### 5. 应用级定时动作调度器（Cron / 每日 / 间隔触发已有「动作」）

- **是什么**：在已有 `actions`（E84）之上新增定时触发类型（单次、固定间隔、每日/每周、五段式 Cron）：设置页可视化配置并实时预览「接下来 3 次运行时间」，支持「错过后开机补跑」「立即试跑」「失败上岛通知」；调度器常驻 Node 宿主，不依赖岛面板打开。
- **谁有**：ZTools v3.3.0（2026-12-01，应用级定时任务与错过补执行）[9] 及 v3.3.1-beta.1（2026-12-07，五段式 Cron + 预览下次运行时间 + 插件定时任务 API）[10]。
- **为什么值得做**：浮屿已有声明式多步骤动作（HTTP、命令、写待办、调 AI、发通知），补上定时触发后，每日定时汇总、周期接口巡检、准点打开工作流全部无需写脚本或折腾系统任务计划，且顺带可复用为插件 `ctx.schedule` 底座。
- **Windows / Mac 哪边做**：双端（Node 插件宿主 + 前端动作设置页）。
- **大致改哪些目录**：`src/desktop/ui/features/actions/host/`、`src/desktop/ui/features/actions/settings/`、`src/desktop/ui/i18n/sections/`、`tests/unit/`、`tests/regression/`。
- **能不能不靠真机验证**：**能**（Cron 解析、未来触发点预览、错过补跑判定与虚拟时钟调度均可用 `node:test` 全覆，界面走动作设置回归页）。

### 6. 岛上快问流式生成时「追问排队」与「编辑重发上一条」

- **是什么**：解除 `src/desktop/ui/features/ask/useAskConversation.ts` 当前在 `state === "asking"` 时丢弃新输入的限制：回答流式生成期间允许继续输入并回车加入「待发队列」（展示排队条，支持编辑或取消），当前轮结束自动接续发送；同时在已发送的问题上提供「编辑并重发」，修改后截断该轮后续对话并重新请求。
- **谁有**：Raycast AI Chat（2026-11~12，Queue follow-up messages while responding + Edit and resend earlier messages）[8]。
- **为什么值得做**：短平快的岛上快问最常出现「刚发出去发现漏了条件」或「边看前半段回答边想到下一个问题」；改动完全局限在前端会话状态机，投入小、体感提升大。
- **Windows / Mac 哪边做**：双端（纯前端通用代码）。
- **大致改哪些目录**：`src/desktop/ui/features/ask/`、`src/desktop/ui/i18n/sections/`、`tests/unit/`、`tests/regression/`。
- **能不能不靠真机验证**：**能**（队列入队/出队/取消、流式中断竞态、编辑截断重发全可 `node:test` 单测 + 快问回归页覆盖）。

### 7. AI Agent 费用按「项目 / 模型」维度拆分排行

- **是什么**：在已有 `src/desktop/tauri/src/agent_status/cost/`（当前只输出 Claude/Codex 的 5h / 今日 / 本周总花费）基础上，直接利用 `Ledger` 已解析的记录按「项目目录」与「模型名」做二级聚合，在 Agent 费用面板提供「总览 / 按项目 / 按模型」切换排行（今日与本周）。
- **谁有**：CodexBar v0.85.0（2026-11-21，Claude/Pi cost by session & project + Models view in Usage & Spend）[11]。
- **为什么值得做**：底层日志解析和价格表都已就绪，几乎零新增磁盘 I/O；让重度开发者一眼定位「哪个项目或哪个模型最烧钱」，明显增强浮屿 Agent 面板的专业度。
- **Windows / Mac 哪边做**：双端（通用 Rust 聚合 + 前端视图）。
- **大致改哪些目录**：`src/desktop/tauri/src/agent_status/cost/`、`src/desktop/ui/features/claude-usage/`、`src/desktop/ui/features/agent-status/`、`src/desktop/ui/i18n/sections/`、`tests/regression/`。
- **能不能不靠真机验证**：**能**（Rust 侧用样本 JSONL 单测验证项目/模型归集与排序，前端用回归页验证空态与长项目名截断）。

### 8. AI Agent 自定义配置目录覆盖（按家覆盖）

- **是什么**：在「设置 → AI Agent → 连接」新增可选的「自定义配置目录」覆盖表，允许按每家 Agent（Claude Code、Codex、Antigravity、Cursor、OpenCode、WorkBuddy、Kimi Code、Copilot CLI 等）分别填写自定义目录，优先级高于默认家目录与环境变量，并统一作用于会话扫描、钩子安装/修复/卸载、回复标记与用量读取。
- **谁有**：CC Switch v4.0.49（2026-12-06，全部 19 家应用支持配置目录覆盖，优先于环境变量）[12]。
- **为什么值得做**：用户使用多账号隔离目录、便携盘或非标 `*_HOME` 路径时，当前只能靠修改系统环境变量且重启浮屿生效；可视化按家覆盖直接解决「明明在跑但浮屿扫不到」的长期痛点。
- **Windows / Mac 哪边做**：双端（Rust `agent_status` 统一路径解析 + 前端设置项）。
- **大致改哪些目录**：`src/desktop/tauri/src/agent_status/harness.rs`、`src/desktop/tauri/src/agent_status/mod.rs`、`src/desktop/tauri/src/agent_status/session_scan.rs`、`src/desktop/ui/features/agent-status/`、`src/desktop/ui/i18n/sections/settings/`、`docs/architecture/contracts.md`。
- **能不能不靠真机验证**：**能**（用临时目录覆盖测试各家扫描、安装/卸载钩子与回退逻辑，100% Rust 单测 + 设置回归页可覆盖）。

### 9. AI 审批与提问分开自动展开策略 + 收起条紧凑额度微条

- **是什么**：① 把 Agent 提醒的「自动展开」拆分为「权限审批」与「Agent 提问」两个独立开关（可设为审批自动展、提问仅亮收起条徽标，避免打断当前输入）；② 在收起条增加可选的极简 AI 额度微条（默认关），支持「常显」或「仅高水位（如 ≥75%）显示」并在接近限额时变色预警。
- **谁有**：Vibe Island v1.0.57（2026-11-27，Usage on the Collapsed Island opt-in；审批与提问分开控制自动展开）[1]。
- **为什么值得做**：多 Agent 并发时，用户对「阻塞审批」和「非紧急提问」的打扰容忍度不同；收起态高水位微条能在不点开面板的情况下提前感知 5 小时限额逼近。
- **Windows / Mac 哪边做**：双端（纯前端设置与收起条组件）。
- **大致改哪些目录**：`src/desktop/ui/lib/settings/`、`src/desktop/ui/features/agent-status/`、`src/desktop/ui/features/claude-usage/`、`src/desktop/ui/windows/island/`、`src/desktop/ui/i18n/sections/`、`tests/unit/`、`tests/regression/`。
- **能不能不靠真机验证**：**能**（自动展开决策函数与高水位阈值计算走 `node:test` 单测，收起条窄宽排版走回归页快照验证）。

### 10. 音频输出设备一键切换（岛内系统组件 / 音乐页）

- **是什么**：在系统组件音量区与音乐页新增当前音频输出设备选择按钮，弹出本机可用输出设备列表（附蓝牙耳机 / USB 耳麦 / 扬声器动态图标），一键切换系统默认输出设备；第一版聚焦输出切换，不碰复杂的分应用混音器以控制在两天内交付。
- **谁有**：boring.notch v2.8-rc.1（2026-09-25，Audio output selector）[13]、Atoll v2.3+/3.0（输出切换）[2]、FluentFlyout v2.17.0（2026-12-03，动态音频端点图标）[14]。
- **为什么值得做**：听歌/开会在耳机、音箱、显示器之间切输出是高频刚需；浮屿在 `device_events` 里已具备双端输出设备枚举，只需补一个「设为默认输出」命令和轻量弹出选择器。
- **Windows / Mac 哪边做**：双端（macOS 用 CoreAudio `AudioObjectSetPropertyData(kAudioHardwarePropertyDefaultOutputDevice)`；Windows 用 `IPolicyConfig::SetDefaultEndpoint`）。
- **大致改哪些目录**：`src/desktop/tauri/src/macos/audio.rs`、`src/desktop/tauri/src/win32/audio.rs`、`src/desktop/tauri/src/system_levels/`、`src/desktop/ui/features/system-widgets/`、`src/desktop/ui/features/media/`、`src/desktop/ui/i18n/sections/`。
- **能不能不靠真机验证**：**不能完全不靠真机**——设备列表映射、图标分类与 UI 交互可单测/回归页覆盖，但实际切换系统默认音频输出需在 Windows 与 Mac 真机接多设备实测。

### 11. 文件中转一键图片格式转换与多选 ZIP 压缩

- **是什么**：在文件中转（File Shelf）单条菜单与多选工具栏新增两项纯本地离线处理：① 图片一键转换/压缩为 PNG / JPG / WebP（可选预设画质）；② 多选文件一键打包为 `.zip`，生成结果自动加入中转架顶部，方便直接拖给聊天软件或网页上传。
- **谁有**：DynamicLake v2.0（2026-Q4，DynaDrop 文件快捷格式转换）[15]、NotchNook（文件架压缩与转换）[competitive-landscape.md](competitive-landscape.md)。
- **为什么值得做**：高度契合路线图「处理完，不只是看到」与阶段 4.4 样板规划；仓库已内置 `zip` crate 与图像编解码能力，零外网隐私风险，两天内即可完备交付。
- **Windows / Mac 哪边做**：双端（纯 Rust 离线文件处理 + 通用前端）。
- **大致改哪些目录**：`src/desktop/tauri/src/file_shelf/`、`src/desktop/ui/features/file-shelf/`、`src/desktop/ui/i18n/sections/`、`tests/regression/`。
- **能不能不靠真机验证**：**能**（图片转码、透明通道转白底 JPG、ZIP 打包、重名防覆盖与坏文件报错全可 Rust 单测覆盖，菜单交互走回归页）。

### 12. 系统组件「高内存进程 Top 5 一览 + Windows 安全释放」

- **是什么**：在系统组件的内存监控卡片上支持展开「内存占用 Top 5 应用」，显示进程名与当前内存；Windows 侧提供免管理员权限的「整理后台内存」及单应用「释放」按钮（调用 `EmptyWorkingSet` / `SetProcessWorkingSetSizeEx(-1, -1)`，强制跳过前台窗口、全屏游戏与系统核心进程）；macOS 侧仅提供只读 Top 5 展示。
- **谁有**：OpenPixel v0.5.148（2026-12-06，RAM Optimizer Tab：Top Memory Apps + Smart Clean / Per-app Trim，保护前台与全屏游戏，免 UAC）[16]。
- **为什么值得做**：用户看到系统组件内存条变红时，最直接的诉求是「谁占的」和「顺手缓一下」；底层 `private_memory` 与进程遍历代码在 `src/desktop/tauri/src/win32/` 与 `macos/` 已现成，复用成本极低。
- **Windows / Mac 哪边做**：双端 Top 5 只读列表 + Windows 专属安全 Trim（macOS 内存压缩由内核管理，不提供清理按钮）。
- **大致改哪些目录**：`src/desktop/tauri/src/system_widgets/`、`src/desktop/tauri/src/win32/`、`src/desktop/tauri/src/macos/`、`src/desktop/ui/features/system-widgets/`、`src/desktop/ui/i18n/sections/`。
- **能不能不靠真机验证**：进程聚合、按应用名归并、前台/系统白名单保护与 UI 展示可完全单测 + 回归页覆盖；Windows 侧实际 Trim 行为建议在 winrel 真机抽测一次。

### 13. 浏览器/原生播放器歌词人声提前量补偿 + 滚轮切页方向反转

- **是什么**：两项高频手感细节打包：① 在歌词时间线推算中区分浏览器播放源（Chromium/Web 播放器经 SMTC/MediaRemote 上报进度通常滞后）与原生播放器，提供内置默认提前量补偿与按播放源记住用户手调偏移；② 在「行为」设置增加「反转滚轮 / 触控板切页方向」选项，兼容关闭 macOS 自然滚动或 Windows 反转滚轮习惯的用户。
- **谁有**：DynotchFlow v1.0.5（2026-12-07，浏览器 +0.38s / 原生 +0.28s 自适应人声提前量补偿）[17]、boring.notch v2.8-rc.2（2026-10-10，非自然滚动手势方向归一化）[18]。
- **为什么值得做**：网页听歌（B 站 / YouTube Music / 网页版网易云）逐字歌词慢半拍、以及非自然滚动用户切页方向相反，都是极易影响日常第一印象的小痛点；纯逻辑改动、零性能负担。
- **Windows / Mac 哪边做**：双端（通用前端 + 歌词时钟计算）。
- **大致改哪些目录**：`src/desktop/ui/features/media/`、`src/desktop/ui/windows/island/usePageSwipe.ts`、`src/desktop/ui/lib/settings/`、`src/desktop/ui/i18n/sections/`、`tests/unit/`。
- **能不能不靠真机验证**：**能**（来源分类、偏移计算与持久化、滚轮方向映射均为纯函数，100% `node:test` 单测覆盖）。

### 14. AI 服务商配置复制 / 快速启停 + 录屏停止按钮防误触保护

- **是什么**：两项极轻量口碑微改：① 在「设置 → AI 服务」为自定义供应商增加「一键复制配置」和单家快速启停开关（方便同一中转站拆多模型或临时停用不可用端点）；② 为录屏悬浮控制条的「停止」按钮增加出现后 350 ms 防误触保护（防止录屏刚开始或控制条刚落到鼠标下时误点中止）。
- **谁有**：ZTools v3.3.0（2026-12-01，AI 供应商复制）[9]、uTools v8.0.2（2026-11，自定义大模型一键启停）[7]、Atoll v3.0.1（2026-11-30，录屏停止按钮防出现瞬间误触）[19]。
- **为什么值得做**：每项半天到一天可完结，风险接近零，能直接消除设置页配置繁琐与录屏误触两类挫败感，非常适合做无人值守队列里的轻量插空任务。
- **Windows / Mac 哪边做**：双端（纯前端通用代码）。
- **大致改哪些目录**：`src/desktop/ui/features/ai-services/`、`src/desktop/ui/lib/ai-services/`、`src/desktop/ui/features/recording/`（或录屏控制条组件）、`src/desktop/ui/i18n/sections/`、`tests/unit/`、`tests/regression/`。
- **能不能不靠真机验证**：**能**（配置复制/启停状态转换与 350 ms 冷却窗口全走 `node:test` 单测 + 回归页）。

---

## 去重核对记录（本次已排除项）

以下近 60 天竞品新功能经核查源码、`docs/tasks/` 及 open issues，确认浮屿**已有、已建任务或不符路线图原则**，不重复列入候选：

| 竞品功能 | 来源 | 排除原因 |
|---|---|---|
| 计划审阅卡、审批卡 Diff 摘要、按状态分组 + 下一个等你快捷键、上下文进度条、花费估算与预算告警、跑完开 PR / 看 CI | Vibe Island、CodeIsland、CodexBar、Claude Agent View | 已随 `B100.1–B100.6` 实现并归档（`docs/tasks/0-archive/B/B100*.md`） |
| 豆包桌面端 Agent 接入、中转站余额（Sub2API） | Vibe Island v1.0.57、Atoll | 已有待认领任务 `B109`（`#1665`） |
| 统一搜索基础计算器 / 单位换算 / 汇率 / 日期计算 | Raycast v2.12、OpenPixel v0.5.147 | 官方插件 `plugins/v3/official/calculator/` 已内置 `expr.ts`、`units.ts`、`currency.ts`、`dates.ts`、`searchSource.ts` |
| 插件市场详情页「更新日志」与开源仓库链接、应用内「更新说明」引导 | ZTools v3.3.0、FluentFlyout v2.17.0 | `PluginMarketDetailModal.tsx` 已有 `changelog` 标签与 `repository/homepage` 外链；关于页已有 `openWhatsNewOnboardingWindow` |
| 文件中转空格键 Quick Look 与系统分享 | OpenPixel v0.5.147、DynamicLake | 已随 `C216` 合入（Mac `QuickLookUI` + `NSSharingServicePicker`，WinRT Share UI） |
| 任意应用通知上岛、实时活动接口 v2、MCP 服务 | boring.notch、Raycast 2.13、WinLand | 已随 `C57`、`C190.1–C190.4` 实现 |
| AI 服务按用途指定不同模型（翻译 / 问答 / 看图） | 多家桌面 AI | 已有任务 `C214`（`#1594`）刚完成 |
| 岛内快速切换多个正在播放的媒体会话、SMTC 断连重连 | FluentFlyout v2.16、DynotchFlow v1.0.3 | 浮屿已有音乐来源优先级切换，SMTC 断连加固已有任务 `D164`（`#1652`） |
| Android 伴侣 App 转发手机短信 OTP 验证码、手机原生伴侣、锁屏组件 | OpenPixel v0.5.145、Droppy、Atoll v3.0 | 超出两天工期，且原生手机端在路线图「暂不做」表里需等阶段 0 收口与 PWA 先行 |
| 浏览器全自动操控（Browser Use）、常驻屏幕感知 | Raycast Browser Use | 不符合路线图「不做常驻扫屏/自主代理」边界 |

---

## 来源

1. [Vibe Island 更新日志（v1.0.57，2026-11-27）](https://vibeisland.app)（通过公开搜索核对，含收起态用量指示、审批/提问分开自动展开、防休眠）
2. [Atoll v3.0.0–v3.1.0 "Santorini" Releases（2026-11-28 ~ 11-30）](https://github.com/Ebullioscopic/Atoll/releases/tag/v3.1.0)
3. [PowerToys Dev preview v0.103.3151.0（2026-11-13）](https://github.com/microsoft/PowerToys/releases/tag/v0.103.3151)
4. [FluentFlyout v2.16.1（2026-10-27）](https://github.com/unchihugo/FluentFlyout/releases/tag/v2.16.1)
5. [OpenPixel v0.5.145（2026-12-05）](https://github.com/JustNightt/OpenPixel/releases/tag/v0.5.145)
6. [PowerToys v0.102 发布说明（2026-10-21）](https://github.com/microsoft/PowerToys/releases/tag/v0.102.3290)
7. uTools v8.0.2 更新日志（2026-11，经公开聚合站检索摘要核对：超级面板文件拖入、搜索框应用市场分类、自定义大模型启停）
8. [Raycast 更新日志（2026-10 ~ 12，v2.8–v2.13）](https://www.raycast.com/changelog)
9. [ZTools v3.3.0（2026-12-01）](https://github.com/ZToolsCenter/ZTools/releases/tag/v3.3.0)
10. [ZTools v3.3.1-beta.1（2026-12-07）](https://github.com/ZToolsCenter/ZTools/releases/tag/v3.3.1-beta.1)
11. [CodexBar v0.85.0（2026-11-21）](https://github.com/steipete/CodexBar/releases/tag/v0.85.0)
12. [CC Switch v4.0.49（2026-12-06）](https://github.com/farion1231/cc-switch/releases/tag/v4.0.49)
13. [Boring Notch v2.8-rc.1（2026-09-25）](https://github.com/TheBoredTeam/boring.notch/releases/tag/v2.8-rc.1)
14. [FluentFlyout v2.17.0（2026-12-03）](https://github.com/unchihugo/FluentFlyout/releases/tag/v2.17.0)
15. [DynamicLake v2.0 更新说明（2026-Q4）](https://www.dynamiclake.com)
16. [OpenPixel v0.5.148（2026-12-06）](https://github.com/JustNightt/OpenPixel/releases/tag/v0.5.148)
17. [DynotchFlow v1.0.5（2026-12-07）](https://github.com/Asikraam/DynotchFlow/releases/tag/v1.0.5)
18. [Boring Notch v2.8-rc.2（2026-10-10）](https://github.com/TheBoredTeam/boring.notch/releases/tag/v2.8-rc.2)
19. [Atoll v3.0.1（2026-11-30）](https://github.com/Ebullioscopic/Atoll/releases/tag/v3.0.1)
