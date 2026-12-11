# 最近 3 天 GitHub CI 失败分类与抖动清理（2026-12-04 ~ 2026-12-07）

对应任务：`F80`（#1683）。调查范围覆盖 `2026-12-04T16:00Z` 至 `2026-12-07T16:15Z` 期间 `TixXin/Fuyu` 仓库 `main` 分支与 PR 上的全部失败及取消运行（共 **90** 次工作流运行，其中 `CI` 68 次、`Update behind PRs` 18 次、`Node compatibility` 4 次）。

---

## 一、总体分类统计（按 job 粒度，不含汇总 job `check`）

| 类别 | job 次数 | 占比 / 说明 |
|---|---:|---|
| **并发覆盖取消（Superseded）** | **129** | 124 次 `Canceling since a higher priority waiting request` + 5 次同 PR 取消（`#47861733051`），属 `concurrency.cancel-in-progress` 正常行为 |
| **机器不够（Runner starvation）** | **14** | 100% 发生在 `macos-latest`（`The job was not acquired by Runner`）：`CI / rust-macos` 8 次、`Node compatibility (macos-latest)` 6 次；Windows / Ubuntu 0 次（仅统计，配合 F78 路径跳过缓解） |
| **代码真错（真实编译 / 快照 / 断链 / 行数 / 断言错误）** | **29** | 详见第二节 |
| **测试抖动（时好时坏）** | **19** | 含本次修复的 5 类根因（12 次）、近期主干已修的 4 类（6 次）以及 `win-agy-4` 跟进的 `fuyu-dsh-plugin` `ENOTEMPTY`（1 次，未触碰） |
| **辅助工作流 `Update behind PRs`** | **18 runs** | 自动更新落后 PR 分支（如分支冲突或被并发取消），不属测试抖动 |

---

## 二、代码真错（29 个失败 job，非抖动）

| 类型 | 次数 | 代表运行（Run ID）与原因 |
|---|---:|---|
| 文档断链（`check:doc-links`） | 7 | `47853517027`（`orchestrator.md`）、`47846194284`/`47842184807`/`47840904559`/`47840205259`/`47839623330`（`fly-island-issue-76.md`）、`47839330955`（`E95.md` 归档前旧链接） |
| 快照未随改动更新 | 6 | `47859906888`/`47853517027`（`page-switch.html` 新增 GitHub 加速区块 143 行）、`47844491352`/`47842575811`（`plugin-diagnostics.html` 20 行、`notch-settings.html` 6 行）、`47774671462`（`notch-settings.html` 6 行）、`47674092776`（`plugin-diagnostics.html` 8 行） |
| 单文件行数超限（`check:size`） | 4 | `47844499298`（`src/desktop/tauri/src/agent_status/mod.rs` 804 > 800）、`47825180988`/`47825076894`/`47824600619`/`47824569201`（`tests/regression/settings/settings.tsx` 403 > 400） |
| Rust 编译 / Clippy / 单测真错 | 6 | `47859906888`（`MirrorProbeResult`/`MirrorMode` 缺失导入）、`47858978465`/`47853517027`（Clippy 告警）、`47519429291`（`rust` 与 `rust-macos` Clippy `type_complexity`）、`47534367651`（`a_notch_left_behind_by_a_drag_is_settled_again` 断言随新逻辑需改） |
| 设置同步白名单缺失 | 2 | `47824156077`/`47824127286`（`every field of the object settings is in the sync whitelist`） |
| 功能 PR 回归断言失败 | 4 | `47844491352`/`47842575811`（`island-blank-click.html` 翻译页交接在 `ai-services` 拆分 PR 上失败）、`47651721410`（`island-blank-click.html` 分组菜单上线首版菜单文案匹配失败）、`47638446517`（`liquid-glass.html` PR 首版停 rAF 未达预期，随后已修） |

---

## 三、机器不够统计（14 个 `not acquired` job，仅统计）

所有 14 次 `The job was not acquired by Runner of type hosted even after multiple attempts` 全部发生在 `macos-latest`：

| 时间（UTC） | 工作流 | 事件 | Run ID | Job |
|---|---|---|---|---|
| 12-07 15:27 | CI | `pull_request` | `47854210336` | `rust-macos` |
| 12-07 15:23 | CI | `pull_request` | `47853517027` | `rust-macos` |
| 12-07 15:20 | CI | `push` | `47852854067` | `rust-macos` |
| 12-07 14:50 | CI | `pull_request` | `47846642060` | `rust-macos` |
| 12-07 14:39 | CI | `pull_request` | `47844491352` | `rust-macos` |
| 12-07 14:27 | CI | `pull_request` | `47842184807` | `rust-macos` |
| 12-07 14:13 | CI | `pull_request` | `47839318236` | `rust-macos` |
| 12-07 14:12 | CI | `push` | `47839162928` | `rust-macos` |
| 12-07 14:10 | Node compatibility | `push` | `47838637656` | `host on Node 22.15.0 (macos-latest)`、`host on Node 24 (macos-latest)` |
| 12-07 13:12 | Node compatibility | `schedule` | `47827995490` | `find Node from user-dir (macos-latest)`、`host on Node 22.15.0 (macos-latest)` |
| 12-04 16:14 | Node compatibility | `push` | `47373655603` | `host on Node 26 (macos-latest)`、`host on Node 24 (macos-latest)` |

结论：`macos-latest` 排队与获取超时集中在批量合入高峰期（12-07 14:10~15:30 UTC 连续 10 次），`F78` 按路径跳过纯前端/纯文档/纯脚本 PR 的 `rust-macos` 将直接减少大部分无效排队。

---

## 四、测试抖动清单、根因与修复

### 4.1 本次（F80）修复根因的 5 类抖动（12 次 CI 失败）

1. **`tests/regression/island/page-switch.tsx`（5 次：`47851559491`、`47796777744`、`47650397277`、`47569023307`、`47561608838`）**
   - **现象**：`FAIL Error: 往下点的页从下面拉开（）`（前两项检查 `.settings-sidebar__ghost` 与 `.settings-switch-arriving` 通过，紧接着 `reveal()` 返回空数组）。
   - **根因**：`click` 封装成 `await act(async () => { button.click(); })`。React 19 的异步 `act()` 在 `useLayoutEffect` 同步启动 `playPageSwitch`（`WIPE_MS = 340ms`，`fill: "backwards"`）之后会跨宏任务让出主线程；CI 负载高时新设置页挂载 + 宏任务耗时超过 340ms，Web Animations 立即把已结束的 `fill: "backwards"` 动画移出 `panel.getAnimations()`，而 `glideIndicator` 的 `fill: "both"` ghost 依赖微任务 `.finished.then(settle)` 尚未移除，因此出现 ghost 仍在但 `reveal()` 为空。此外 `finishAll` 与初始化使用固定 `setTimeout(30)` / `setTimeout(80)`。
   - **修复**：改为同步 `act(() => { button.click(); })` 使 `reveal()` 与 `playPageSwitch` 处于同一同步回合内断言；初始化、搜索命中与 `finishAll()` 改为轮询真实 DOM 状态（`.settings-sidebar__item`、`.settings-sidebar__hit`、ghost 与 `[data-page-switch-overlay]` 移除）。

2. **`scripts/regression/run-regression.mjs` — `@vitejs/plugin-react can't detect preamble`（2 次：`47839162928` `screenshot-measure.html`、`47627298899` `agent-notice-stack.html?test=1`）**
   - **现象**：页面报错 `Error: @vitejs/plugin-react can't detect preamble. Something is wrong.` 并卡死至 120s 超时。
   - **根因**：`withRegressionVite` 启动 Vite 时未关闭 HMR，导致 `@vitejs/plugin-react` 仍为所有 `.tsx` 注入 Fast Refresh 包装与 preamble 运行时校验；在无头回归高并发冷启动或依赖预构建重载期间易与 HTML preamble 注入竞态。
   - **修复**：在 `scripts/regression/run-regression.mjs` 中抽出 `regressionViteConfig(root, port)` 并显式设置 `server.hmr = false`。`@vitejs/plugin-react` 在 `config.server.hmr === false` 时会设 `skipFastRefresh = true`，彻底去除 Fast Refresh 变换与 preamble 依赖；并在 `tests/scripts/regression/run-regression.test.mjs` 实测拉取 `page-switch.tsx` 断言不含 preamble 校验代码。

3. **`tests/regression/settings/i18n.tsx`（2 次：`47840205259` `Language changes immediately and persists`、`47824156077` `User task content stays as written`）**
   - **现象**：切语言后立即断言 `document.documentElement.lang === "en"` 失败，或切到待办页后断言任务文本失败。
   - **根因**：`switchTo`、`toggleExtraUi` 与切归档标签后都使用了固定 `setTimeout(resolve, 40)`，而切换英文会触发异步动态 `import()` 加载英文词典；CI 上首次加载超过 40ms 即失败。同时 `waitForSelector` 超时后静默返回 `null`，且懒加载 `TodoIslandPage` 在慢 CI 上偶发超过 4s 导致后续断言报出误导信息。
   - **修复**：去掉全部固定 40ms 睡眠，改为 50ms 轮询真实就绪信号（`document.documentElement.lang === locale && localStorage.getItem(LOCALE_STORAGE_KEY) === locale`、`.first-hint__text`、`.todo-island__archive-preview`），并在 `waitForSelector` 超时时明确抛出选择器名称。

4. **`tests/regression/plugin/plugin-diagnostics.tsx`（1 次：`47838637497` `snapshot settled late`）**
   - **现象**：`plugin-diagnostics.html` 在 CI 严格模式下报 `snapshot settled late`（页面上报通过后 DOM 仍在变动）。
   - **根因**：页面错峰（每段 `settle(80)`）挂载了 4 个 `<PluginDiagnosticsView>`，每个内部各自运行 `useAppUsage()` 并在 2000ms 后将 `[data-usage='cpu']` 从 `"—"` 更新为 `"0.0%"`。测试只等待了第 1 个阶段（`safe`）到达 `"0.0%"`，导致第 2~4 阶段在 `testResult = "passed"` 之后 ~80~240ms 更新 DOM。
   - **修复**：轮询直到全部 4 个阶段的 `[data-app-usage] [data-usage='cpu']` 全部就绪为 `"0.0%"` 再继续断言与上报通过。

5. **`src/desktop/ui/features/messages/island/useSummaryFit.ts` — `collapsed-message-animation.html`（2 次：`47692019892`、`47675355082`）**
   - **现象**：`FAIL Error: 等待超时：放不下一行的消息换行`。
   - **根因**：`useSummaryFit` 首次 `measure()` 若在 Web 字体就绪前执行或返回 `deficit <= 1`，`stepFit` 返回原状态且不再预约 `timer`；后续字体加载完成使文字在固定宽度裁剪容器内变宽，但外框 `clientWidth` 不变、`ResizeObserver` 不会再次触发。
   - **修复**：在 `useSummaryFit` 中监听 `document.fonts?.ready`（带 `cancelled` 守卫）再次触发 `measure()`。

### 4.2 近期主干已修复的 4 类抖动（6 次 CI 失败，本次无需再改）

| 回归页 | 3 天内失败 Run ID | 已有修复提交 |
|---|---|---|
| `agent-sessions-interact.html`（`悬停不到一会儿不出卡片（1ms 后出现）`） | `47825180988`、`47824569201` | `e0c6c267a`（关闭行菜单后清理行焦点避免悬停卡片立即复用焦点显示） |
| `track-notice.html?test=1`（`Cannot read properties of undefined (reading 'querySelector')`） | `47696588598`、`47641345054` | `6f46f480b`（样式断言阶段改用长停留时长，与短时自动收起断言拆分） |
| `todo-island.html`（`已设次数的重复待办菜单显示当前剩余次数` / `null click`） | `47765958337`、`47764041327` | `cfecc07e5`（`scrollQuiet()` 等页面布局引发的滞后 `scroll` 事件静默后再开菜单） |
| `plugin-market.html`（`.plugin-toast` 定时消失进快照） | `47702284358` | `6ccd99d2f`（消除 `useRimBox` 角点竞态并断言定时 toast 消失后再截快照） |

### 4.3 已分配其他会话的抖动（1 次，本次未触碰）

- `fuyu-dsh-plugin handles allow, deny, hand-back, cancellation, and status files`（`ENOTEMPTY`，Run `47858741443`）：已分配给 `win-agy-4`，本任务未改动。

### 4.4 后续补记

- **`tests/regression/agent/agent-sessions-interact.tsx`（2026-12-10，PR #1890 的 Run `48625570992`，regression 3/3，rerun 后通过）**
  - **现象**：`FAIL Error: minimal：菜单里 ↓ 选下一项`。
  - **根因**：按 `ArrowDown`、放出暂存的 `requestAnimationFrame` 回调后，马上同步判断 `document.activeElement` 是不是下一项；菜单靠 rAF 和 React 提交移焦点，CI 负载高时这一刻焦点还没移过去。同一页里行列表与菜单的其他按键（`ArrowUp` / `Home` / `End` / `Escape` / `Delete` / `Backspace`，以及各视图的「↓ 选下一项」）也都是按键后同步断言。
  - **修复**：这些按键后的焦点和归档断言全改成 `await until(...)`（`tests/regression/shared/pollUntil.ts`，每 50ms 查一次、最多 2s），检查内容不变。winrel 上单独连跑 20 次全过。

---

## 五、Windows（`winrel`）连续 30 次压测验证

在本机 Windows（`Tixxin-Computer` / `winrel`）使用 `scripts/regression/run-regression.mjs` 真实无头浏览器连续运行 30 轮（合计 120 次完整页面执行；`i18n`、`plugin-diagnostics`、`collapsed-message-animation` 均按 CI 严格模式 `ci: true` 校验 `settledSnapshot` 含 `snapshot settled late` 拦截；`page-switch` 全量校验全部 18 项断言与 0 控制台/异常错误，其快照差异源于工作区未同步的 D162 增量设置区块，未修改快照）：

| 验证项 | 连续运行次数 | 结果 | 说明 |
|---|---:|---|---|
| `page-switch.html` | 30 | **30/30 通过（0 失败）** | 18 项断言全过，0 次动画过期 / 0 次 preamble 报错 |
| `i18n.html?test=1` | 30 | **30/30 通过（0 失败）** | 21 项断言全过，暗色快照 30/30 无变化 |
| `plugin-diagnostics.html` | 30 | **30/30 通过（0 失败）** | 16 项断言全过，CI 严格模式下 0 次 `snapshot settled late` |
| `collapsed-message-animation.html?test=1` | 30 | **30/30 通过（0 失败）** | 65 项断言全过，暗色快照 30/30 无变化 |
| `tests/scripts/regression/run-regression.test.mjs` | 10/10 | **通过** | 含真实启动 `withRegressionVite` 拉取 `page-switch.tsx` 断言不含 `can't detect preamble` / `$RefreshReg$` |

### 复盘结论与后续建议

1. 本次清理后，最近 3 天 CI 中除 `win-agy-4` 负责的 `fuyu-dsh-plugin` `ENOTEMPTY` 外，所有可归因于测试或运行器竞态的抖动（12 次未修 + 6 次近期主干已修）均已完成根因修复。
2. 机器不足的 14 次失败 100% 集中在 `macos-latest`。据此在 `F78`（按改动路径分流）与 `F82`（PR 上按需运行 `rust-macos`）中确立以下策略：**Mac runner 排队是当前合入的最大瓶颈，PR 阶段仅在改动可能影响 macOS 编译时（`src/desktop/tauri/src/macos/**`、含 `cfg(target_os = "macos")` / `not(windows)` / `unix` 的 `.rs`、`*_macos.rs`/`*_unsupported.rs`、`Cargo.toml`/`Cargo.lock`/`rust-toolchain.toml`/`build.rs`/`tauri.conf.json`/`capabilities/**`、`src/desktop/tauri/crates/**`）才触发 `rust-macos`，纯 Windows 与其余跨平台 Rust PR 跳过 `rust-macos`；`main` 分支 `push` 始终全量运行 `rust-macos` 兜底。**
3. **已知权衡与兜底纪律**：不带 `cfg` 属性的跨平台 `.rs` 文件也可能只在 macOS 下触发 clippy 告警或编译错误（例如 D162 的 `download_mirrors/mod.rs` 因某个 `pub use` 在 macOS 上无调用方而触发 `unused_imports`）。这类问题会漏到 `main` 分支 `push` 的全量 `rust-macos` 才暴露；一旦 `main` 上 `rust-macos` 失败，须当场修复，不可积压。

