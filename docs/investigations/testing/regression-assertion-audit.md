# 回归页断言审计报告（F85）

- 日期：2026-12-07
- 任务：F85（issue #1741）
- 审计范围：`tests/regression/*.html` + `tests/regression/*.tsx`（共 **98** 个回归页，含对应引用的回归辅助模块）

## 1. 审计方法与总体结论

对全部 98 个回归页做静态扫描（统计入口文件及引用辅助模块中的显式 `check(` 断言数、`.click()` / `KeyboardEvent` / `PointerEvent` / 输入事件数及快照数）并结合源码逐页人工核对（区分封装 `click()` 辅助函数与真正的无交互静态页）：

- **审计前总览（98 页）**：
  - 静态显式断言 `< 5` 的页面：**1 页**（`cover-edge`，仅 1 处循环内 `check()`，0 交互）。
  - 静态显式断言 `5–15` 的页面：**14 页**（`icon-tooltip-hidden`、`builtins-off`、`island-colors`、`island-hover-preview`、`screenshot-record`、`plugin-settings-open`、`clipboard-links`、`shortcut-taken`、`screenshot-measure`、`todos-off`、`plugin-slot`、`pomodoro-start`、`agent-remote`、`drag-grid`、`dev-build`）。
  - 零用户交互（0 点击 / 0 输入）的页面：**13 页**，分为两类：
    - **存在明确核心交互缺口（2 页，已在本轮补齐）**：`cover-edge`、`island-hover-preview`。
    - **纯视觉 / 样式 / 原生状态驱动校验页（11 页，定位本身无交互或通过状态事件驱动）**：`island-colors`（色板对比度与调色板过渡）、`plugin-slot`（插槽主题变量与对比度）、`drag-grid`（拖拽辅助线纯显示 + 原生事件）、`notification-startup`（启动通知链路）、`widget-entrance`（组件入场动画）、`tuck-hint`（贴边提示几何尺寸与位置）、`notch-rim`（刘海描边几何）、`plugin-collapsed-width`（折叠态宽度计算）、`tucked-hover`（Hook 状态机与原生悬停事件驱动）、`liquid-glass`（液态玻璃渲染）、`island-forms`（形态几何与裁剪）。
  - **重要发现（翻译窗口覆盖缺口）**：全仓 98 个回归页中，仅 `i18n.tsx` 一处挂载了真实 `TranslationWindow`，且原测试只断言了标题与空文本校验 2 项，完全缺少选择方向、输入文本、提交翻译、复制译文、清空内容、失败告警与 `Escape` 关闭等核心交互断言。
- **审计后总览**：
  - 静态显式断言 `< 5` 的页面：**0 页**（清零）。
  - 在**岛主界面、设置主要页、剪贴板、翻译、待办、Agent** 6 大核心领域挑选 **10 个高价值回归页**按页独立补齐行为断言并逐页实跑通过，累计新增 **+73 条运行时行为检查**，既有页面终态快照全部保持稳定。

## 2. 审计前重点低断言 / 低交互页面清点

下表列出审计前断言数 `< 20` 或存在核心交互缺口的重点页面（已人工核对源码，标注静态 `check` 处数、快照数与评估结论）：

| 页面 | 领域 | 审计前静态断言 | 快照数 | 人工核对结论与缺口 |
|---|---|---:|---:|---|
| `cover-edge` | 岛主界面 / 媒体 | 2（运行时 4） | 1 | **已补齐（本轮 #1）**：原 0 交互；缺少封面取色关闭对比、播放/暂停/切歌/音乐设置及展开岛头按钮点击交互 |
| `island-hover-preview` | 岛主界面 | 9（运行时 14） | 1 | **已补齐（本轮 #2）**：原仅测悬停进出，0 点击交互；缺少多源圆点切换、点击预览卡展开、滚轮上滑关闭/下滑展开与收起返回 |
| `side-island` | 岛主界面 | 40（运行时 39） | 1 | **已补齐（本轮 #3）**：原仅点了插件行，缺少点击 Agent/音乐/待办/中转侧边图标、贴边悬停唤醒与把手点击、展开后页头按钮交互 |
| `i18n`（`TranslationWindow`） | 翻译 | 22（运行时 23） | 1 | **已补齐（本轮 #4）**：全仓唯一挂载 `TranslationWindow` 的页面，原仅验标题与空提交；缺少改方向、翻译提交、复制、清空、失败提示、Esc 关闭 |
| `clipboard-links` | 剪贴板 | 11（运行时 10） | 1 | **已补齐（本轮 #5）**：缺少点击书签打开链接、↑ 上移与首尾边界按键、空态提示、白名单站点模式过滤 |
| `clipboard-notice` | 剪贴板 | 18（运行时 17） | 1 | **已补齐（本轮 #6）**：缺少「改为仅复制」按钮、管理员窗口阻塞提示、书签保存失败反馈、悬停暂停/移出恢复自动关闭计时 |
| `todos-off` | 待办 | 12（运行时 11） | 1 | **已补齐（本轮 #7）**：原切到待办页后直接收起；缺少验证初始待办展示、表单新增待办与持久化、勾选完成与视图标签切换 |
| `plugin-settings-open` | 设置主要页 | 11（运行时 10） | 2 | **已补齐（本轮 #8）**：原打开设置表单后未操作控件；缺少切换配置开关、恢复默认、切到命令标签校验及关闭/重开弹窗 |
| `plugin-settings-hub` | 设置主要页 | 20（运行时 19） | 2 | **已补齐（本轮 #9）**：缺少在总览内直接改配置开关、无结果搜索与清空恢复、点击退出安全模式、空态与宿主关闭态 CTA 跳转 |
| `agent-asks` | Agent | 19（运行时 18） | 1 | **已补齐（本轮 #10）**：缺少空白输入禁止发送、点击自定义选项传回自定义 id、自由回复框回车提交、同客户端跨目录独立授权隔离 |
| `icon-tooltip-hidden` | 通用组件 | 6 | 1 | 专注单一回归缺陷（面板折叠与页面隐藏时关闭 tooltip），断言精炼且覆盖悬停/折叠/恢复/隐藏闭环 |
| `builtins-off` | 插件内核 | 7 | 1 | 自动化遍历全部内置插件关闭残留检测，内部由循环驱动，单条断言覆盖全量模块 |
| `shortcut-taken` | 设置主要页 | 12 | 1 | **建议后续跟进**：当前仅测错误显示与点重启，未测点击冲突横幅跳转与录制新键消除冲突（本轮避开与 `origin/main` 冲突文件，待下轮补齐） |
| `screenshot-record` | 截图/录屏 | 10 | 1 | 仅 1 处点击，可后续补录屏倒计时取消、选区改尺寸与音频开关交互 |
| `screenshot-measure` | 截图/测量 | 12 | 1 | 仅 2 处点击，可后续补拖动量尺、右键/Esc 退出与单位切换交互 |
| `pomodoro-start` | 计时器 | 13 | 1 | 已含 5 处点击，断言集中在番茄钟启动与暂停主链路 |
| `agent-remote` | Agent 设置 | 13 | 1 | 已含 5 处点击与输入校验（添加/校验端口/切换/刷新/删除/空态），交互较完整 |
| `bottom-island` | 岛主界面 | 30 | 1 | 偏贴底形态几何与任务栏样式断言，仅 1 处点击，可后续补底部岛展开/收起按钮点击交互 |
| `side-dock` | 侧边翼 | 19 | 2 | 仅 1 处点击，可后续补侧边翼快捷动作按钮与抽屉切页交互 |
| `settings-actions-import` | 设置主要页 | 20 | 4 | 快照数多（4 份）而点击少，可后续补取消导入对话框与覆盖确认交互 |

## 3. 本轮补齐的 10 个核心回归页明细

每页单独验证（`pnpm test:regression <页>` 全部通过）并按页独立提交，确保断言聚焦用户可见行为而非内部实现：

| # | 回归页 | 领域 | 运行时 Checks（前 → 后） | 新增核心用户交互断言 | 提交号 | 快照状态 |
|---|---|---|---:|---|---|---|
| 1 | `tests/regression/island/cover-edge.tsx` | 岛主界面 / 媒体 | 4 → **11**（+7） | 关闭封面取色对比；曲目/歌手展示与不可切歌禁用态；点击播放/上一首/下一首/音乐设置及播放态切「暂停」；点击展开岛头切页、收起、设置、翻译按钮 | `5c074321c` | 顺带补刷 `396ae9bdc` 遗留的 1 行 `Music -> 音乐` 快照，之后 2 unchanged |
| 2 | `tests/regression/island/island-hover-preview.tsx` | 岛主界面 | 14 → **24**（+10） | 多活跃源（待办+计时器）圆点点击切卡与选中态更新；滚轮上滑关闭预览；点击预览卡展开面板；点击收起返回折叠态；滚轮下滑直接展开 | `3b81a2c37` | 2 unchanged |
| 3 | `tests/regression/island/side-island.tsx` | 岛主界面 | 39 → **46**（+7） | 点击侧边竖向岛 `agent`/`music`/`todo`/`shelf` 四项打开对应页；贴边收起态鼠标移入触发 `onReveal` 与点击侧边把手打开页面；展开态页头切页/收起/设置/翻译按钮响应 | `b12d20707` | 顺带补刷 `396ae9bdc` 遗留的 1 行 `Music -> 音乐` 快照，之后 2 unchanged |
| 4 | `tests/regression/settings/i18n.tsx` | 翻译（`TranslationWindow`） | 23 → **29**（+6） | 切换翻译方向更新目标语种标签；输入源文点击翻译校验 `translate_text` 参数与译文渲染；点击复制校验 `copy_translation_result` 与 `Copied` 反馈；点击清空复位输入/输出并禁用复制；回车提交失败弹出告警；按 `Escape` 关闭翻译窗口 | `b1ca0d83a` | 2 unchanged |
| 5 | `tests/regression/clipboard/clipboard-links.tsx` | 剪贴板 | 10 → **16**（+6） | 键盘 `ArrowUp` 上移书签；首行 `ArrowUp` / 末行 `ArrowDown` 边界不越界；点击书签行调用 `plugin:opener\|open_url` 打开链接；清空列表显示空状态；白名单站点模式过滤未命中并提示命中站点 | `985bd5fc1` | 2 unchanged |
| 6 | `tests/regression/clipboard/clipboard-notice.tsx` | 剪贴板 | 17 → **24**（+7） | 辅助功能受阻时点击「改为仅复制」关闭 `autoPaste` 并收起提示；管理员窗口受阻显示专属提示且不显示辅助功能设置按钮；书签保存失败反馈；`pointerover` 悬停暂停计时、`pointerout` 移出恢复自动消失 | `da56b16cb` | 2 unchanged |
| 7 | `tests/regression/todo/todos-off.tsx` | 待办 | 11 → **20**（+9） | 挂载待办页后校验初始任务「写周报」可见；表单输入并提交新增待办验证 DOM 更新与 `fuyu-todos` 持久化；点击完成按钮校验勾选持久化；切换次级视图标签再切回「今日」 | `df34a4cc2` | 2 unchanged |
| 8 | `tests/regression/plugin/plugin-settings-open.tsx` | 设置主要页 | 10 → **17**（+7） | 切换天气插件 `autoRefresh` 开关验证 `pluginConfigV1.set`；点击恢复默认验证 `pluginConfigV1.reset` 还原；切到 `commands` 标签验证命令渲染；点击关闭按钮关闭弹窗后从岛上重新打开 | `ca2d13e42` | 2 unchanged |
| 9 | `tests/regression/plugin/plugin-settings-hub.tsx` | 设置主要页 | 19 → **27**（+8） | 在总览直接切换天气插件设置开关并保存；输入无匹配关键词清空列表与清空搜索恢复 5 项；点击「退出安全模式」调用 `exit_plugin_safe_mode` 并禁用按钮防重复点击；点击空态与宿主关闭态 CTA 跳转按钮 | `cc7929be1` | 2 unchanged |
| 10 | `tests/regression/agent/agent-asks.tsx` | Agent | 18 → **23**（+5） | 空白自由输入不出现「发送」按钮；等待防误触解除后点击自定义选项返回自定义 option id；自由回复框按 `Enter` 直接提交；同客户端切换 `cwd` 时不复用旧目录「总是允许」授权且可独立拒绝 | `b5a76e1d7` | 2 unchanged |

## 4. 后续建议跟进

1. **`shortcut-taken.tsx`**：在 Windows 整批 PR 合入并完成 `mq:sync` 后，补齐点击 `ShortcutConflictsBanner` 跳转设置页及录入新快捷键消除冲突的交互断言。
2. **独立翻译窗口回归页**：当前 `TranslationWindow` 仅附着在 `i18n.tsx` 末尾验证；若后续继续扩展翻译窗口功能（如剪贴板自动填充、Tab 粘贴、超 5000 字校验、自动翻译防抖），建议拆出独立 `translation-window.html` 回归页。
3. **`bottom-island.tsx` / `side-dock.tsx` / `screenshot-record.tsx`**：补充点击展开/收起、侧边翼快捷动作按钮点击与录屏控制条交互断言。
4. **其余 11 个纯视觉/事件驱动 0 交互页面**：保持其视觉/几何/状态机断言职责，无需为凑点击数而引入伪交互。
