# 新手引导与版本更新引导

新装的浮屿第一次启动时，岛先出现，约 1.2 秒后打开首次安装引导（label `onboarding`，`?window=onboarding`）；老用户从旧版本升级到新版本时（已有设置且 `fuyu-onboarding-guide-version` 小于当前版本），只打开精简的**版本更新引导（What's New）**，不重走安装引导。新装用户走完首次引导后会写入当前版本号，不会重复弹出本版本的更新引导。

## 三轨道可扩展架构（`src/desktop/ui/windows/onboarding/flow.ts`）

引导由声明式注册表编排为三条轨道：

1. **首次安装主线（`STEP_REGISTRY`，5 幕，macOS 需权限时自动在练习前插入权限幕）**
   - **认识浮屿（`hello`）**：双栏宽舞台（`760px`），顶部真岛自动演示场景胶囊、可点击切换矢量/像素画风的水母徽标、界面语言切换。
   - **形态与外观（`shape`）**：覆盖浮屿全部真实形态（贴顶 / 悬空药丸 / 刘海 / 底边 / 左侧 / 右侧，Windows 任务栏可用时含任务栏嵌入及透明/跟随主题外观）并支持「轮播形态」；内置主题预设（`src/desktop/ui/lib/theme/builtinThemes.ts` 的 12 套，有几套自带液态玻璃）+ 单独的「液态玻璃」一项 + 强调色 + 水母画风 + 开合动画现场试播。
   - **能力全景（`outfit`）**：4 组身份预设（可多选与无痛撤回）+ 11 项真实内置能力开关（待办、日历、音乐、AI Agent、剪贴板、文件中转、截图、翻译、计时器、语音输入、邮箱），右侧显示聚焦能力介绍并可「在真岛打开这一页」或「自动巡礼已选」；底部内嵌**左右侧翼一键分流卡片**（`SideDockSplitCard`），一键把待办/剪贴板/文件中转/日历分流到左右侧翼并实时展开预览，降低顶岛信息密度。
   - **系统权限（`permissions`，仅 macOS 且需要时，前置在练习之前）**：自动撤掉压暗黑幕，方便切系统设置；可点「跳过此步」。
   - **上手体验（`play`）**：在真岛上完成展开、拖文件、剪贴板快捷键三项任务，每完成一项点亮一颗星；可点「跳过此步」。
   - **准备就绪（`release`）**：汇总当前形态、动效与已启能力数 + 开机启动 + **「你从哪来？」（`OriginPicker`，见下节）** + **按需进阶配置中心（`EXTENSION_REGISTRY`）**（AI Agent 配置、邮箱、全部设置）。
2. **版本更新引导（`WHATS_NEW_REGISTRY`）**
   - **版本说明（`whatsNewNotes`）**：顶部为带水母徽标、版本号徽章、升级跨度与主题/条数统计的 Hero 舞台，下方通过 `releaseShowcase.ts` 自动按主题解析打包的本地中英文 Release Notes（`BUNDLED_RELEASES` + `historyNoteLines`），呈现可点击筛选的分类标签栏、双栏 Bento 特性卡片网格（按冒号拆出粗体标题与说明），并为匹配主题提供「真岛试看」一键联动真岛演示；底部可跳转设置查看完整版本历史。
     - **跨版本升级**：`whatsNewSpan.ts` 的 `resolveGuideSpan` 取上次看过的版本（`fuyu-onboarding-guide-version`）之后、到当前版本为止的全部打包说明，从新到旧最多 6 版；跨度里有正式版时不再列它自己的测试版（正式版说明已合并各测试版）。多于一版时标签栏换成按版本筛选，每版带版本号和发布日期分段。没有上次版本时只显示当前这一版。
   - **新设置与试玩（`whatsNewForms`）**：按版本变。用 `whatsNewIndex.json` 列出跨度内（上次版本之后到当前版本，`since: "next"` 不算）新加的设置，按设置页分组，过滤掉本平台没有的页，「去设置里看看」打开设置窗口（设置里这些行带 NEW）。这几版的说明提到形态才放形态选择器、提到侧边翼才放左右侧翼分流卡（`spanTouches`）；跨度内没有新设置时退回原来的形态选择器 + 侧翼分流卡。
3. **进阶配置工作区（`AGENT_SETUP_REGISTRY`）**
   - 从收尾页点「配置 AI Agent 与手机推送」进入宽卡片无黑幕工作区，串起可视化 5 布局 `AgentCardsAct`、`AgentConnectAct`（SSH / 钩子 / 回复标记）和 5 步 `PushAct`（cc-connect 手机推送）。

## macOS 菜单栏与 Dock 安全区适配

- Rust 覆层线程（`src/desktop/tauri/src/onboarding_window/overlay.rs`）基于当前显示器的 `work_area()` 与覆层窗口边界实时计算 `SafeInsets { top, bottom, left, right }` 并经 `onboarding-insets` 事件推给前端（显示窗口瞬间及 Dock 位置/大小变动时均会同步）。
- 前端将安全区注入 `cardPlacement()` 与 `--safe-top / --safe-bottom / --safe-left / --safe-right` CSS 变量，确保主卡片底栏、右上角 `DirectorHud` 控台与左下角微信二维码卡片均自动避让 macOS 菜单栏及底边/左右侧 Dock。

## 真岛自动化演示导演系统

- 导演场景注册表（`src/desktop/ui/windows/onboarding/directorScenes.ts`）与前端导演 hook（`useOnboardingDirector.ts`）将真实演示分为三组并在真岛上连播或按需点播：
  1. **形态与吸附（`forms`）**：落岛问候 → 悬空胶囊（`pill`）→ 刘海双翼（`notch`）→ 右侧吸附 → 左侧吸附 → 底边吸附 → 任务栏嵌入（Windows 可用时）→ 贴边收起（`tuck`）→ 唤出回位（`collapse`）。
  2. **Agent 通知（`agents`，启用 AI Agent 时出现）**：直接复用 `requestAgentTestNotice` + `previewSamples` 驱动真岛展示全部真实 Agent 通知形态——审批弹窗（`approval`）、提问卡片（`question`）、等待回复（`yourTurn`）、任务完成（`done`）、运行异常（`failed`）与多条堆叠（`stack`）。
  3. **面板与侧翼（`panels`）**：经跨窗口键 `fuyu-onboarding-director` 驱动真岛依次展开 Fuyu 看板、Agent 页与音乐歌词页（**100% 真实的 `IslandShell` 和 `IslandPages`**），并紧接演示**左右侧翼一键分流（`sideSplit`）**、**右侧翼抽屉（`sideRight`）**与**左侧翼抽屉（`sideLeft`）**（通过 `applySideDockSplitPreset` + `previewSideDock` 实时在屏幕左右边缘展开真侧翼）。
- **原始形态与侧翼自动保护**：首次切换形态、停靠边或演示一键分流前自动快照用户原本的 `islandForm`、停靠边、任务栏状态以及 `fuyu-side-docks` / `fuyu-island-pages`；切出首页、关闭引导（含 `pagehide` 兜底）或点「还原原形态」时自动还原并收起侧翼预览；用户在「形态与外观」「能力全景」或「多形态体验」中主动选择形态/开启分流时则释放快照、保留用户的新选择。
- 右上角提供悬浮导演控台 `DirectorHud`（显示当前演出的片段与进度计数、暂停/继续、下一段）；遵循**用户优先原则**、切后台自动暂停（`visibilitychange`）与 `prefers-reduced-motion`（开启减少动画时停用自动轮播，但仍支持手动点击单段预览）。

## 左下角微信交流群二维码

- 首次引导与版本更新引导左下角常驻 `WechatCommunityCorner`，直接复用 `src/desktop/ui/features/updater/community/` 的线上拉取机制（读 `community.json`、GitHub 连不上时换官网、过期判断，见 [community.md](community.md)）。
- 去掉独立放大按钮，默认展示 **`128 × 128px`** 清晰竖版二维码卡片（自动避让 macOS Dock），整个卡片任意位置点击即可弹出屏幕正中央的 `320 × 320px` 超大白底二维码灯箱，点击遮罩空白、关闭按钮或按 `Esc` 关闭；右上角提供「收起」折叠为小胶囊。
- `useCardRect.ts` 通过 `requestAnimationFrame` 合帧并去重，将主卡片、右上角导演 HUD、左下角二维码卡片及打开时的居中灯箱矩形列表上报给 Rust 的 `set_onboarding_card_rects`，保证所有悬浮控件精准接鼠标、其余区域完全穿透到真岛和桌面。

## 「你从哪来？」与按身份装插件（E119.14）

收尾页问一句「你从哪来」，帮新电脑上的用户尽快配齐（调研 [plugin-developer-gap-analysis.md](../research/plugin/plugin-developer-gap-analysis.md) 5.5 节）：

- **从旧电脑同步**：「打开同步设置」结束引导，设置窗口跳到同步页（`fuyu-settings-focus` 的 `section: "sync"`），WebDAV 和局域网都在那页。
- **按身份装插件**：列出市场索引里所有带 `onboarding: true`、还有插件没装的套装（最多 6 个，按索引顺序），可以多选；「一键装 N 个套装」结束引导，设置窗口打开插件市场，弹出一个合并的确认框：所选套装的插件各列一次，没装的每个旁边有「试用」（用 E77.8.4 的试用窗口当场点开），确认后逐个套装安装。索引里没有带 `onboarding` 的套装时这一项不显示。
- **跳过**：什么都不做。
- **导入配置包**（E119.16）：选一个 `.fuyu-profile` 文件后离开引导，转到设置窗口「通用」页弹出应用确认，列出要装的插件和要改的设置，点应用才执行；格式见 [profile.md](../architecture/profile.md)。

引导窗口没有插件宿主的连接，所以套装列表由主窗口读市场目录后写进 `fuyu-onboarding-bundle`（格式见 [contracts.md](../architecture/contracts.md)），安装和试用都在设置窗口里做。

五个身份套装（开发者、设计、学生、办公、AI 重度用户）的草稿在 [onboarding-bundles.json](onboarding-bundles.json)，格式就是 `index.v3.json` 的 `bundles` 一项（`packages/plugin-market/src/bundles.mjs` 校验，每个 2–6 个插件，只用已上架的官方插件）。上架到 `TixXin/fuyu-plugins` 是对外动作，问过用户再做；上架时可以考虑把 `pomodoro-flow` 的 `onboarding` 改成 `false`，免得和学生套装重复。`@fuyu/selection-ask` 上架后适合加进 AI 重度用户套装。

## 回归页与单测

- 单元测试：`tests/unit/settings/onboarding-flow.test.mjs`、`tests/unit/settings/onboarding-bundle.test.mjs`、`tests/unit/settings/onboarding-whats-new-span.test.mjs`、`tests/unit/settings/onboarding-placement.test.mjs`、`tests/unit/settings/onboarding-personas.test.mjs`。
- 回归页：`tests/regression/settings/onboarding.html`（`?act=1-5`、`?locale=en`、`?light=1`、`?open=1`、`?test=1`；`?mode=whatsNew&version=<当前>&from=<上次>` 手动看更新引导）与 `tests/regression/settings/onboarding-push.html`。
