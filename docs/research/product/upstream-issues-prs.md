# 上游 fly-island 全量 Issue 与 PR 梳理（值得吸纳清单）

> 日期：2026-12-07。问题：整理上游仓库 `flyl1u/fly-island` 的全部 Issue 与 PR，过滤 Fuyu 已有或已修内容，列出值得吸纳的 Bug 修复、性能/稳定性优化与功能/插件点子。范围：2026-12-07 通过 GitHub REST API 拉取 `flyl1u/fly-island` 全量 126 条 Issue（10 开 / 116 关）、84 条 PR（4 开 / 43 已合 / 37 未合关闭）、全部 337 条评论，以及 2026-12-03 至 2026-12-07 主线提交（接续 [upstream-recent-changes.md](upstream-recent-changes.md)），并逐项核对 Fuyu 当前 `main` 源码。上游快照（2026-12-07）：1,315 star，许可证 GPL-3.0。相关任务：D160–D166、D168、C222–C231、B109（共 19 项，2026-12-07 已全部建单）。

## 结论

上次 2026-12-03 调研立项的 11 个任务（D140、B103–B108、C198、D141、D142、C199）**均已完成并归档**。整体来看，Fuyu 在核心能力广度与架构完整度上明显领先上游（17 个官方 v3 插件、18+ Agent 接入、Toast `AppInfoCache`、Lark 识别、区域录屏、系统监控、文件检索、WebDAV 同步、底边向上展开、未读消息防贴边、双端 macOS 适配等均已具备）。

但本次全量排查仍挖出 **3 类高价值吸纳项**：

1. **立即修复（P0，4 项）**：上游暴露、且在 Fuyu 源码中**已实锤存在**的同类 Bug / 隐患——两处 UTF-8 字节切片 Panic（邮箱中文附件名、`agent-focus.log` 截半）、`overflow: hidden` 导致岛面文字偶发滚出画面、切歌后歌词查询异常卡死无重试。
2. **高优先基础建设（P1，4 项）**：多 GitHub 镜像站测速与可固定、隐藏到托盘后挂起 WebView2（省约 246 MB）与裁剪启动参数、SMTC / `NPSMSvc` 崩溃断开后的重连退避加固、上下双屏顶边「露边」防侵占上屏。
3. **值得立项的新功能与插件（P2，6 组）**：插入 U 盘/移动硬盘上岛浏览拖出（外部存储 v3 插件）、健康提醒（久坐 + 喝水 + 护眼通知模式）、下班倒计时（含午休与四态文案）、外设低电量阈值与迟滞防抖、若干小体验微调（露边圆角、天气 IP 定位与今日温度点、LINE 通知、豆包/Hermes/Sub2API、录屏复制剪贴板），以及 `D114` 可直接参考的 SignPath 签名政策与干跑 CI。

**许可证边界**：Fuyu 本体为 AGPL-3.0，官方 v3 插件为 MIT；上游 `fly-island` 及 PR #190/#207 依赖的 BatteryHub 均为 GPL-3.0。**只借鉴问题定位与产品思路，全部自行重写，不复制上游代码。**

## 一、立即修复：Fuyu 已实锤存在的同类 Bug 与隐患（P0）

2026-12-07 已建任务：1 + 2 → [D168](/docs/tasks/0-archive/D/D168.md)（#1646）、3 → [D160](/docs/tasks/0-archive/D/D160.md)（#1648）、4 → [D161](/docs/tasks/0-archive/D/D161.md)（#1649）。

| # | 问题 | 上游来源 | Fuyu 实锤位置 | 根因与修复要点 |
|---|---|---|---|---|
| 1 | **中文名邮箱附件保存时直接 Panic** | [PR #175](https://github.com/flyl1u/fly-island/pull/175) | `src/desktop/tauri/src/mail/attachments.rs:109-111` | 判断 Windows 保留设备名时写了 `stem.len() == 4 && (stem[..3].eq_ignore_ascii_case("COM") \|\| ...)`。遇到 `1月.xlsx`、`A股.pdf` 这类恰好 4 字节（1 ASCII + 3 字节汉字）的文件名，`stem[..3]` 切在 UTF-8 字符中间直接 panic。改为先判断 `stem.is_ascii()` 或按字节切片比较即可。 |
| 2 | **`agent-focus.log` 超过 64 KiB 截半时 Panic** | [PR #175](https://github.com/flyl1u/fly-island/pull/175) | `src/desktop/tauri/src/agent_status/focus_log.rs:45-46` | `let half = text.len() / 2; text[half..].find('\n')` 未对齐 UTF-8 字符边界；日志含中文窗口标题或目录路径时可能直接 panic。改用 `text.ceil_char_boundary(half)`（或向后找合法边界）后再切。 |
| 3 | **岛面结构裁剪用 `overflow: hidden`，内容偶发滚出画面** | [Issue #177](https://github.com/flyl1u/fly-island/issues/177)、[`ed7e8b2a`](https://github.com/flyl1u/fly-island/commit/ed7e8b2a) | `src/desktop/ui/windows/island/IslandShell.css:115`（`.island__surface`）、`IslandOutline.css:11` | WebView2/Chromium 允许对 `overflow: hidden` 容器做隐式编程滚动（如焦点变化、选区、`scrollIntoView`），导致半个岛面消失且重启前无法恢复。把非滚动用途的结构裁剪容器改为 `overflow: clip`。 |
| 4 | **歌词查询失败后永久卡在「无歌词」** | [Issue #211](https://github.com/flyl1u/fly-island/issues/211) | `src/desktop/ui/features/media/lyrics/useLyrics.ts:40-53` | `lookup()` 抛出瞬时网络错误或返回空结果时，直接写入 `{ key, lines: [] }` 显示 `notFound: true`，既无自动退避重试也无手动刷新入口，只能切开关或重启恢复。建议区分请求异常与确认无歌词：异常时做有限次退避重试（如 5s / 15s），并在无歌词态增加手动重试按钮。 |

## 二、高优先级增强：性能、网络与稳定性（P1）

2026-12-07 已建任务：5 → [D162](/docs/tasks/0-archive/D/D162.md)（#1650）、6 → [D163](/docs/tasks/0-archive/D/D163.md)（#1651）、7 → [D164](/docs/tasks/0-archive/D/D164.md)（#1652）、8 → [D165](/docs/tasks/0-archive/D/D165.md)（#1653）。

| # | 吸纳项 | 上游来源 | Fuyu 现状与差距 | 建议做法 |
|---|---|---|---|---|
| 5 | **多 GitHub 镜像测速、可固定、全链路共用** | [Issue #171](https://github.com/flyl1u/fly-island/issues/171)、[PR #178](https://github.com/flyl1u/fly-island/pull/178)、[`4bad8242`](https://github.com/flyl1u/fly-island/commit/4bad8242) | `src/desktop/tauri/src/system/download_mirrors.rs:5` 与 `src/desktop/ui/features/updater/host/marketSources.mjs:2` 仅硬编码 `ghfast.top`、`gh-proxy.com` 两个镜像，串行回退、不可配置；国内 `ghfast.top` 经常 TLS 握手失败。 | 扩充镜像表，在设置里增加「GitHub 加速」开关、一键并发测速（6s 超时）与「自动 / 固定某站」选项，供更新、插件市场、语音/OCR 模型与主题市场共用。吸纳 `4bad8242` 经验：测速后按顺序回退下载，不盲目并发下载大文件，下载后照旧校验签名与 SHA-256。 |
| 6 | **隐藏到托盘后挂起 WebView2 + 裁剪启动参数** | [Issue #147](https://github.com/flyl1u/fly-island/issues/147)、[PR #179](https://github.com/flyl1u/fly-island/pull/179)、[`555828c6`](https://github.com/flyl1u/fly-island/commit/555828c6)、[`7e15b4d4`](https://github.com/flyl1u/fly-island/commit/7e15b4d4) | `win32/webview_memory.rs` 仅做了 `SetMemoryUsageTargetLevel(LOW)`；`webview_gpu.rs` 只在 WARP 时写入 `--use-angle=warp`，未裁剪 Chromium 后台服务参数，也未在隐藏后调用 `TrySuspend`。 | ① 启动前为所有窗口统一追加 `--disable-background-networking --disable-component-update --disable-sync --disable-breakpad --no-first-run --metrics-recording-only`（用户已有环境变量时让位；吸纳 `7e15b4d4` 教训，**不**设 V8 堆上限）；② 隐藏到托盘 180 秒后调 `ICoreWebView2_3::TrySuspend`（上游实测省约 246 MB 工作集），显示或托盘派发事件前先 `Resume` 并用代际计数防竞态。 |
| 7 | **SMTC / `NPSMSvc` 崩溃重启时的弹性退避** | [Issue #202](https://github.com/flyl1u/fly-island/issues/202) | `media_control/session.rs:34` 有 3 秒 `MANAGER_RETRY_COOLDOWN`，但 `media_control/events.rs:94` 在 `watch()` 出错后事件监听线程直接退出不再重启，且未针对 `NPSMSvc` 被结束/重启的 COM/RPC 失效错误做集中失效与指数退避验证。 | 核查 `session.rs` 与 `events.rs` 在 `NPSMSvc` 进程被终止/重启后的行为：收到 RPC 断开错误码时立刻 `invalidate_manager()` 并做指数退避重连，避免死循环重试或事件订阅永久失效。 |
| 8 | **上下双屏布局下，下屏顶边露边防侵占上屏** | [Issue #103](https://github.com/flyl1u/fly-island/issues/103) | `island/side.rs` 与 `bottom_edge.rs` 已用 `is_outer(...)` 判断左/右/底边，但 `island/geometry.rs:386` 顶边贴边直接算负偏移 `tucked_y`，笔记本内屏在下、外接屏在上时露边窗口会伸进上屏任务栏。 | 顶边贴边时复用 `is_outer(Edge::Top, ...)`：上方紧邻另一块屏幕时，改用高度裁剪/缩窗而不是将 Y 坐标推入上屏。 |

## 三、值得吸纳的新功能与插件点子（P2）

2026-12-07 已建任务：外部存储 → [C222](/docs/tasks/0-archive/C/C222.md)（#1656）、健康提醒 → [C223](/docs/tasks/0-archive/C/C223.md)（#1657）、下班倒计时 → [C224](/docs/tasks/0-archive/C/C224.md)（#1658）、外设低电量阈值 → [C225](/docs/tasks/0-archive/C/C225.md)（#1659）、露边圆角与平滑 → [C226](/docs/tasks/0-archive/C/C226.md)（#1660）、天气增强 → [C227](/docs/tasks/0-archive/C/C227.md)（#1661）、滚轮切页流畅度 → [C228](/docs/tasks/0-archive/C/C228.md)（复用群反馈 #1622）、录屏交付增强 → [C229](/docs/tasks/0-archive/C/C229.md)（#1662）、IM 增量（LINE / 微信白名单）→ [C230](/docs/tasks/0-archive/C/C230.md)（#1663）、最大化自动贴边与浏览器识别防误判 → [C231](/docs/tasks/0-archive/C/C231.md)（#1664）、Agent 增量（豆包 / Hermes / Sub2API）→ [B109](/docs/tasks/0-archive/B/B109.md)（#1665）、SignPath 政策与干跑 CI → [D166](/docs/tasks/0-archive/D/D166.md)（#1654）。

### 1. 「外部存储」官方 v3 插件（高亮点）

- **来源**：[PR #210](https://github.com/flyl1u/fly-island/pull/210)（作者 `@ChenWooong`，仍在审阅）
- **核心体验**：插入 U 盘或移动硬盘时，不再只是弹 3 秒设备提示（Fuyu 现状 `src/desktop/ui/features/device-events/`），而是展开询问「是否读取其中的文件？」。选「是」直接在岛内浏览子目录、重命名、复制/剪切/删除、直接拖出到资源管理器或微信、一键安全弹出；选「否」在该设备拔出前静默；选「稍候提醒」几分钟后再提示。
- **Fuyu 落地**：做成官方 v3 插件（Windows 用 `WM_DEVICECHANGE`，macOS 监听 `/Volumes` 挂载），复用 Fuyu 已有的文件拖出能力，对办公/拷贝文件场景极有记忆点。

### 2. 「健康提醒」官方 v3 插件（久坐 + 喝水 + 护眼通知模式）

- **来源**：[Issue #184](https://github.com/flyl1u/fly-island/issues/184)、[PR #142](https://github.com/flyl1u/fly-island/pull/142)（`@baiyu0111`）、[PR #149](https://github.com/flyl1u/fly-island/pull/149)（`@zloghs`）
- **核心体验**：
  - **久坐提醒**：连续用电脑 N 分钟提醒，提供「已起身 / 稍后 10 分钟」；超过 X 分钟无键鼠输入自动视为已离开并重置计时。
  - **喝水提醒**：定间隔提醒 + 每日杯数目标，岛上点 `+1 杯` 记账，达标后当日不再打扰。
  - **护眼「通知模式」**：不强制多屏锁屏，仅在岛上展开「休息时间到」卡片（由「推迟 / 休息完成」作答）；全屏游戏、系统勿扰、会议期间自动暂停计时。
- **Fuyu 落地**：三类需求场景高度重叠，建议合并为一款轻量的官方 v3 插件 `@fuyu/health-reminders`（三项独立开关，默认全关）。

### 3. 「下班倒计时」官方 v3 插件

- **来源**：[PR #154](https://github.com/flyl1u/fly-island/pull/154)、[PR #165](https://github.com/flyl1u/fly-island/pull/165)、[PR #167](https://github.com/flyl1u/fly-island/pull/167)、[PR #174](https://github.com/flyl1u/fly-island/pull/174)（作者 `@yiumanlenong`）
- **核心体验**：2026-12-03 调研已推荐但尚未立项；后续 PR 补齐了**午休倒计时与四态文案**（距午休 / 距下班 / 下班后距下次上班 / 周末节假日剩余）、大小周与调休、发薪日、今日已赚与字号滑块、以及防闪黑框（`CREATE_NO_WINDOW`）的节假日拉取。面向国内上班族传播性很强，核心算法纯函数好测。

### 4. 外设电池低电量阈值与迟滞防抖

- **来源**：[PR #180](https://github.com/flyl1u/fly-island/pull/180)（作者 `@SeanWang114514`）
- **核心体验**：Fuyu 的 `src/desktop/ui/features/peripheral-battery/` 已有外设电量展示，但尚无低电量提醒阈值设置。可补齐「低电量提醒」开关 + 阈值滑杆（5%–50%，步进 5，默认 20%）+ 迟滞防抖（电量 `<= 阈值` 且未充电提醒一次，充电或回升到 `阈值 + 10%` 才重新武装，避免临界跳变反复弹窗）。

### 5. 若干低成本体验微调（可并入现有模块或任务）

| 方向 | 上游来源 | 可吸纳的具体点 |
|---|---|---|
| **贴边露边圆角与缩放平滑** | [PR #196](https://github.com/flyl1u/fly-island/pull/196)（仅后半段） | 贴边「露边」形态保留底部圆角（收敛在露边高度内）并做 150% DPI 边缘平滑，避免切平呈直角。 |
| **天气插件微调** | [Issue #185](https://github.com/flyl1u/fly-island/issues/185)、[#192](https://github.com/flyl1u/fly-island/issues/192)、[PR #206](https://github.com/flyl1u/fly-island/pull/206) | Fuyu 的 `@fuyu/weather` 已有 7 天预报与降雨/极端天气提醒；可补：① 一键 IP 定位（免手动搜城市）；② 温度条上标出「今日当前温度白点」；③ 预报天数可选 7 / 15 天。 |
| **按应用自动贴边（并入 `C209`）** | [Issue #127](https://github.com/flyl1u/fly-island/issues/127)、[PR #209](https://github.com/flyl1u/fly-island/pull/209) | ① 若做浏览器自动识别，吸纳 PR #209 规则：过滤注册表 `StartMenuInternet` 中位于 `Application\app\` 的 Electron 应用（如豆包），避免误判导致反复贴边；② 顺带评估 #127「前台窗口最大化时自动贴边、无最大化窗口时恢复」选项。 |
| **滚轮切页流畅度** | [Issue #148](https://github.com/flyl1u/fly-island/issues/148) | 对照 `wheelPageSwitch.ts`：确认连续滚轮切换不必干等上次动画结束，以及是否开放「悬停顶栏/指定区免按 Ctrl 滚轮切页」。 |
| **录屏交付体验** | [PR #191](https://github.com/flyl1u/fly-island/pull/191)、[`fb721c44`](https://github.com/flyl1u/fly-island/commit/fb721c44) | Fuyu 已有 `src/desktop/tauri/src/recording/` 与「放进文件中转站」；可补「录完一键复制 MP4 / GIF 到剪贴板」与轻量片头片尾剪切预览。 |
| **IM 与 Agent 增量** | [Issue #172](https://github.com/flyl1u/fly-island/issues/172)、[#139](https://github.com/flyl1u/fly-island/issues/139)、[#140](https://github.com/flyl1u/fly-island/issues/140)、[PR #141](https://github.com/flyl1u/fly-island/pull/141)、[PR #205](https://github.com/flyl1u/fly-island/pull/205) | IM：`im_sources/specs.rs` 已覆盖国际版飞书 Lark，可顺手补 **LINE**；微信可选评估联系人白名单。Agent：后续按需接 **豆包桌面端**（窗口标题 + `TH32CS_SNAPPROCESS` 兜底 + 区分最小化与关闭）、**Hermes 多 profile**（扫 `profiles/*/state.db`）、**Sub2API 中转站**（我们已有 `newapi` / `openrouter`）。 |

### 6. SignPath 开源代码签名政策与干跑工作流（并入 `D114`）

- **来源**：[PR #212](https://github.com/flyl1u/fly-island/pull/212)
- **参考点**：`D114` 已定采用 SignPath Foundation 免费代码签名。上游 PR #212 整理了完整的签名政策文档（覆盖签名产物范围、审批人机制、全部联网行为披露）及先跑通无签名 Windows dry-run CI、再接证书生成 `.sig` 与 `latest.json` 的分步方案，可直接参考落地。

## 四、已核对：Fuyu 已有或更领先，无需再跟

下面这些上游高频 Issue/PR 均已核对 Fuyu 源码，确认无需重复投入：

| 上游 Issue / PR | 主题 | Fuyu 现状（代码证据） |
|---|---|---|
| [Issue #161](https://github.com/flyl1u/fly-island/issues/161)、[PR #168](https://github.com/flyl1u/fly-island/pull/168) | 通知轮询引发 WPN 大量写盘（67 MB/s） | **已解**：`src/desktop/tauri/src/toast_notifications/cache.rs` 已有 `AppInfoCache` 按通知 ID 缓存来源并在消失时回收 |
| [Issue #203](https://github.com/flyl1u/fly-island/issues/203) | 有新提醒时不自动贴边收成线 | **已有**：`src/desktop/ui/features/messages/island/tuckHold.ts` 已有 `autoTuckHoldMessages && state.messagesUnread` |
| [Issue #194](https://github.com/flyl1u/fly-island/issues/194) | 关机/注销时 `tao 0.35.3` `WM_ENDSESSION` panic | **已领先**：Fuyu 用 `tao 0.37.2`（`Cargo.lock:5746`）且有独立 `win32/session_end.rs`（建议 Windows 真机关机顺手核实无回归） |
| [Issue #169](https://github.com/flyl1u/fly-island/issues/169) | 设置页「立即截图」非 async 死锁主线程 | **无此问题**：`screenshot/mod.rs:151` 的 `screenshot_start` 非阻塞派发，未在主线程 `recv_timeout` 等待自身 |
| [Issue #183](https://github.com/flyl1u/fly-island/issues/183) | 贴边唤醒后 0.5 秒缩回吞掉闲置贴边延迟 | **机制不同**：Fuyu 将 `autoTuckRetract` 与 `autoTuckRetractDelayMs` 做成独立设置项（`useIslandTucking.ts:19`） |
| [Issue #195](https://github.com/flyl1u/fly-island/issues/195)、[PR #213](https://github.com/flyl1u/fly-island/pull/213) | `list_agent_effort_labels` 未注册导致每 5 秒报错 | **无此问题**：仅上游遗留代码 |
| [PR #191](https://github.com/flyl1u/fly-island/pull/191) | Windows 区域录屏 | **已有更全**：`src/desktop/tauri/src/recording/` 已支持 Win/Mac 区域录屏、系统音+麦混音、GIF 导出、文件中转站投递 |
| [Issue #176](https://github.com/flyl1u/fly-island/issues/176) | 岛上系统监控（CPU/GPU/温度/内存/网速） | **已有**：官方 v3 插件 `plugins/v3/official/system-monitor/` |
| [Issue #122](https://github.com/flyl1u/fly-island/issues/122)、[#100](https://github.com/flyl1u/fly-island/issues/100) | 轻量级快速文件检索（对接 Everything） | **已有**：官方 v3 插件 `plugins/v3/official/file-search/` |
| [Issue #185](https://github.com/flyl1u/fly-island/issues/185)、[#192](https://github.com/flyl1u/fly-island/issues/192)、[PR #206](https://github.com/flyl1u/fly-island/pull/206) | 天气未来几天预报与降雨提醒 | **已有更全**：`plugins/v3/official/weather/` 已支持多城市、多免费源自动回退、逐小时+7天预报、降雨与极端天气提醒 |
| [Issue #172](https://github.com/flyl1u/fly-island/issues/172)（Lark 部分） | Lark 国际版飞书消息提醒 | **已有**：`src/desktop/tauri/src/im_sources/specs.rs:168-187` 已完整匹配 `Lark` / `LarkSuite` / `Lark.exe` |
| [Issue #166](https://github.com/flyl1u/fly-island/issues/166)、[#61](https://github.com/flyl1u/fly-island/issues/61) | 放在屏幕底部/任务栏时向上展开 | **已有**：`src/desktop/tauri/src/island/bottom_edge.rs` 与 `IslandBottomEdge.css` |
| [PR #175](https://github.com/flyl1u/fly-island/pull/175)（部分） | 跟随主屏时挂起轮询线程、剪贴板原子写盘 | **已有**：`island/watch.rs:124` 已挂起；`clipboard_history/store/backup.rs:122` 已用 `replace_file`，且已有 SQLite 存储（D147） |
| [Issue #113](https://github.com/flyl1u/fly-island/issues/113) | 睡眠唤醒后 WebView2 变黑矩形 | **已有**：`win32/webview_visibility.rs:62` 已监听 `WM_POWERBROADCAST` 唤醒重检，配 `webview_gpu.rs` WARP 恢复 |
| [PR #182](https://github.com/flyl1u/fly-island/pull/182)、[Issue #57](https://github.com/flyl1u/fly-island/issues/57) | 跨设备配置同步（GitHub / WebDAV） | **已有**：`src/desktop/tauri/src/sync/` 支持同步文件夹与 WebDAV |
| [Issue #144](https://github.com/flyl1u/fly-island/issues/144)、[#48](https://github.com/flyl1u/fly-island/issues/48) | 通用本地 HTTP 上报入口 / TRAE / ZCode | **已有**：`src/desktop/ui/features/local-api/`（C190 实时活动/CLI/MCP）及 `agent_status/harness.rs`（含 TRAE / TRAE CN / ZCode 等 18+ 家） |
| [PR #143](https://github.com/flyl1u/fly-island/pull/143) / [#146](https://github.com/flyl1u/fly-island/pull/146) / [#204](https://github.com/flyl1u/fly-island/pull/204) / [#208](https://github.com/flyl1u/fly-island/pull/208) | 居中时钟插件与防重叠/字号修正 | **已有替代**：`world-clock` 官方插件 + `CollapsedLanes` 布局 |

## 五、明确不建议吸纳的项

- **随包内置 BetterNCM DLL（[Issue #198](https://github.com/flyl1u/fly-island/issues/198)、上游 [`aba780d2`](https://github.com/flyl1u/fly-island/commit/aba780d2) 已放弃随包内置）**：BetterNCM 注入层会导致新版网易云（3.1.43 / 3.1.44）关闭按钮被挤出窗口，且易被杀毒拦截；Fuyu 继续保持按需安装 InfLink-rs，不打包 DLL。
- **直接内嵌 BatteryHub 可执行文件（[PR #181](https://github.com/flyl1u/fly-island/pull/181) / [#190](https://github.com/flyl1u/fly-island/pull/190) / [#207](https://github.com/flyl1u/fly-island/pull/207)）**：BatteryHub 是 GPL-3.0，且 Fuyu 已有自研 `peripheral-battery`，避免引入外部 GPL 子进程。
- **WorkBuddy 网页登录抓积分（[PR #136](https://github.com/flyl1u/fly-island/pull/136) / [#201](https://github.com/flyl1u/fly-island/pull/201)）**：Fuyu 已明确采用离线只读本地会话记录方案，不触碰用户网页登录态与 Cookie。
- **剪贴板超长图自动智能切图（[PR #153](https://github.com/flyl1u/fly-island/pull/153) → [PR #175](https://github.com/flyl1u/fly-island/pull/175) 上游自删）**：一张长图会把未收藏剪贴板历史挤爆，属于反面教材。
- **贴边像素桌宠（[PR #133](https://github.com/flyl1u/fly-island/pull/133)）**：偏离效率工具定位，上游亦未合入。
- **面板插件按需启停进程（[PR #179](https://github.com/flyl1u/fly-island/pull/179) → [`f3421857`](https://github.com/flyl1u/fly-island/commit/f3421857) 上游撤回）**：会导致依赖后台计时的插件停摆；Fuyu 的 v3 插件已有按电源模式调度（D158）。
- **多语种界面（西/日/韩/土耳其语，[PR #158](https://github.com/flyl1u/fly-island/pull/158) / [#145](https://github.com/flyl1u/fly-island/pull/145)）**：翻译与回归维护成本过高，维持中英双语。
- **旧版线性设置图标开关（[PR #180](https://github.com/flyl1u/fly-island/pull/180)）、浏览器移开鼠标跳过折叠直接贴边（[PR #196](https://github.com/flyl1u/fly-island/pull/196) 前半段）**：前者是上游改版回退负担，后者增加状态机复杂度（上游亦拒绝）。

## 六、开放 Issue / PR 与 12-03 后新增项速查表

### 全部 10 条 Open Issue（截至 2026-12-07）

| 编号 | 标题 | 判定 |
|---|---|---|
| [#211](https://github.com/flyl1u/fly-island/issues/211) | 切歌后歌词一直不显示，切开关或重启恢复 | **P0 吸纳**：Fuyu 存在同类缺重试/刷新问题 |
| [#203](https://github.com/flyl1u/fly-island/issues/203) | 有新提醒时灵动岛不收成一条线 | 已有（`autoTuckHoldMessages`） |
| [#202](https://github.com/flyl1u/fly-island/issues/202) | 音乐控制导致 `NPSMSvc` 飙升，杀掉后失控 | **P1 核查加固**：SMTC 断开重连退避 |
| [#195](https://github.com/flyl1u/fly-island/issues/195) | `list_agent_effort_labels` 命令未注册每 5 秒报错 | 无此问题 |
| [#194](https://github.com/flyl1u/fly-island/issues/194) | 关机/注销时 `tao 0.35.3` `WM_ENDSESSION` panic | 已有 `tao 0.37.2` + `session_end.rs`（建议顺手真机确认） |
| [#193](https://github.com/flyl1u/fly-island/issues/193) / [#192](https://github.com/flyl1u/fly-island/issues/192) | 「时间与天气」加未来几天预报页（重复提单） | 已有 7 天预报；可酌情补 15 天与当前温度白点 |
| [#185](https://github.com/flyl1u/fly-island/issues/185) | 「本地即将下雨」预警提醒 | 已有（`@fuyu/weather` 下雨与极端天气提醒） |
| [#184](https://github.com/flyl1u/fly-island/issues/184) | 「久坐提醒 + 喝水提醒」健康提醒插件 | **P2 吸纳**：合并进 `@fuyu/health-reminders` |
| [#176](https://github.com/flyl1u/fly-island/issues/176) | 灵动岛上加系统监控（CPU/GPU/温度/内存/网速） | 已有（`plugins/v3/official/system-monitor/`） |

### 全部 4 条 Open PR（截至 2026-12-07）

| 编号 | 作者 | 标题 | 判定 |
|---|---|---|---|
| [#213](https://github.com/flyl1u/fly-island/pull/213) | `@flyl1u` | `fix(agent): remove dead list_agent_effort_labels polling` | 无此问题 |
| [#210](https://github.com/flyl1u/fly-island/pull/210) | `@ChenWooong` | 外部存储插件：插 U 盘/移动硬盘上岛浏览与拖出 | **P2 强烈推荐**：做成官方 v3 插件 |
| [#207](https://github.com/flyl1u/fly-island/pull/207) | `@flyl1u` | 无线设备电量插件（基于 BatteryHub，重审 #190） | 不跟（GPL-3.0 外部二进制，我们已有 `peripheral-battery`） |
| [#196](https://github.com/flyl1u/fly-island/pull/196) | `@SeanWang114514` | 浏览器移开直接贴边 + 露边底部圆角平滑 | **P2 局部吸纳**：只取「露边底部圆角与 150% 缩放平滑」 |

### 12-03 至 12-07 重要新增 PR（已合入 / 已关）

| 编号 | 状态 | 标题 | 判定 |
|---|---|---|---|
| [#212](https://github.com/flyl1u/fly-island/pull/212) | 已合 | SignPath 代码签名政策与 Windows 干跑 CI | **P2 吸纳**：供 `D114` 直接参考 |
| [#209](https://github.com/flyl1u/fly-island/pull/209) | 已合 | 修掉豆包被 `StartMenuInternet` 误判为浏览器 | **P2 吸纳**：并入 `C209` 浏览器识别防护 |
| [#206](https://github.com/flyl1u/fly-island/pull/206) / [#189](https://github.com/flyl1u/fly-island/pull/189) | 已合 | 天气 15 天预报 + 降雨提醒 + iOS 温度条 | 已有大部分；可择优吸纳今日温度点与 15 天选项 |
| [#205](https://github.com/flyl1u/fly-island/pull/205) / [#187](https://github.com/flyl1u/fly-island/pull/187) | 已合 | 豆包桌面端会话插件（窗口标题 + Toolhelp 兜底） | **P2 可选**：按需接入 `fuyu-agent-harness` |
| [#201](https://github.com/flyl1u/fly-island/pull/201) | 已合 | WorkBuddy 登录过期额度环提示重新登录 | 不跟（Fuyu 离线只读本地日志） |
| [#191](https://github.com/flyl1u/fly-island/pull/191) | 已合 | Windows 区域录屏 | 已有核心能力；可补「复制 MP4/GIF 到剪贴板」与剪切预览 |
| [#182](https://github.com/flyl1u/fly-island/pull/182) | 未合 | GitHub 私有仓库加密同步备份 | 已有（同步文件夹 + WebDAV） |
| [#180](https://github.com/flyl1u/fly-island/pull/180) | 合入后关 | 旧版线性图标开关 + 低电量提醒阈值与迟滞防抖 | **P2 局部吸纳**：只取低电量阈值与迟滞防抖 |
| [#179](https://github.com/flyl1u/fly-island/pull/179) | 合入后关 | 隐藏挂起 WebView2 + 裁剪启动参数 + 面板插件按需加载 | **P1 吸纳前两项**（上游已撤回第三项） |
| [#178](https://github.com/flyl1u/fly-island/pull/178) | 已合 | 多 GitHub 镜像站测速、固定与竞速选路 | **P1 吸纳** |
| [#175](https://github.com/flyl1u/fly-island/pull/175) | 已合 | Rust 侧体检 6 项修复、删除智能切图、关闭后停轮询 | **P0 吸纳其中 2 处 UTF-8 Panic 修复** |
| [#174](https://github.com/flyl1u/fly-island/pull/174) | 已合 | 节假日拉取隐藏 `curl` 黑框 + 重试与镜像兜底 | **P2 参考**：做下班倒计时或网络拉取时避坑 |

## 来源

查询日期均为 2026-12-07。

- 上游仓库：https://github.com/flyl1u/fly-island （1,315 star，GPL-3.0）
- 上游全量 Issue（126 条）：https://github.com/flyl1u/fly-island/issues?q=is%3Aissue
- 上游全量 PR（84 条）：https://github.com/flyl1u/fly-island/pulls?q=is%3Apr
- 上游 2026-12-03 至 2026-12-07 提交：https://github.com/flyl1u/fly-island/commits/main
- BatteryHub 仓库与许可证核实（GPL-3.0，1,632 star）：https://github.com/ferloom/Wireless-Device-Battery-Monitor
- 前次主线提交调研：[upstream-recent-changes.md](upstream-recent-changes.md)（2026-11-18、2026-12-03）
