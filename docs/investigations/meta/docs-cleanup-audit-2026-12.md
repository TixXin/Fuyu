# 文档与仓库体积清理体检（2026-12-08）

用户要全面分析项目文档、列出过时信息，并解决 Languages 里 HTML 占比过高（27.3%）。四个只读子代理分区审计，加一份联网调研（[research/docs-architecture-practices.md](../../research/product/docs-architecture-practices.md)）。本文只记现状和建议，没有改任何文件；11-19 的 [docs-audit.md](docs-audit.md) 五批问题大部分已修，这里不重复。

## 执行结果（2026-12-08）

| 批 | 做了什么 |
|---|---|
| 1 | `.gitattributes` 给 `tests/regression/snapshots/**` 加 `linguist-generated`、`docs/**` 加 `linguist-documentation`；Languages 统计在 GitHub 重算后生效 |
| 2 | 修 216 条断链：185 条改指 `0-archive` 或 history 里的新位置，30 条指向已删源码的改成代码样式；删 `docs/assets/tasks/`（E64.2、B41）和 `plugin-shots/system-monitor/` |
| 3 | 删 63 个已落地的预览页，92 条指向它们的链接改成代码样式；留 10 个（6 个保留、4 个无法判断） |
| 4 | README 各语言和 roadmap 的代理家数改 21；offline-bundle、actions 状态改已实现；motion、`dev:lane`、索引缺项等更正；5 份已完成计划和 lanes 移 history |
| 5 | G1.29、G1.30、G1.31、E77.8 标已完成并归档（issue 本来就已关） |
| 6 | 新增 `pnpm check:doc-age`：状态行写着草案、进行中等且超过 30 天没改的文档只提醒不挂 |
| 7 | 6 个宣传视频（~78 MB）迁至 GitHub prerelease `media-assets`，更新全部 README、`src/video/README.md`、`fuyu-video` skill 和官网配置，删仓库内 mp4 |
| 8 | 合并全部 Mac / Windows 真机验收任务与 `macos-port-plan.md` 清单为 [real-device-checklist-mac.md](../testing/real-device-checklist-mac.md) 和 [real-device-checklist-windows.md](../testing/real-device-checklist-windows.md)；压缩 C190.5、C191.6 实测日志；F39.6 清理 23 天过期认领并转「待用户确认」 |
| 9 | 复核 `todos-lifecycle.md`、`screenshot-v5-plan.md`、`macos-port-plan.md`（标 G1.15 不做并勾选 2026-12-07 已验项），删残留 `official-plugins-listing-preview/` |
| 10 | 新增 `pnpm check:doc-index`（并入 `pnpm check` 与 CI `docs` job）自动校验 `docs/README.md`、`research/README.md`、`investigations/README.md` 索引覆盖；全部顶层 `docs/architecture/*.md` 补 `status` 与 `last_reviewed` front matter 并由 `check:doc-age` 识别 |

**还留给后续的**：4 个预览页（已用浏览器打开待用户定去留）；大源码目录按 `docs/architecture/dir-split-plan.md` 分步拆分（待其他会话收尾）；`releases:import` 与根 README「尚未代码签名」核对；剩余真机项按两份清单逐机验收。

## 一、Languages 里 HTML 27.3% 的来源

- 元凶是 `tests/regression/snapshots/` 的 130 个 DOM 快照 `.html`，共 10.6MB，最大 756KB。107 个回归页外壳加起来只有 92KB。
- `docs/` 在 GitHub linguist 默认按文档排除，所以 `docs/investigations/` 的 77 个预览页（3.4MB）不影响占比，只占仓库体积。
- 办法（按改动从小到大）：
  1. `.gitattributes` 加 `tests/regression/snapshots/** linguist-generated`，同时给 `docs/**` 加 `linguist-documentation`。占比立刻下降，不改任何测试代码。生效前要确认这些路径没被先判成 vendored（调研里只看过摘要，未核实）。
  2. 快照改成非 `.html` 扩展名（如 `.snap`），需要改 `scripts/regression/snapshots.mjs` 和 `tests/scripts/regression/regression-snapshots.test.mjs`；1 已够用，这条只在想让 diff 不折叠之外也干净时做。
  3. 快照不入库、改成 CI artifact：调研认为只存 hash 无法评审 diff，不建议。

## 二、预览页（docs/investigations，77 个共 3.4MB）

| 类 | 数量 | 体量 | 处理 |
|---|---|---|---|
| 已落地可删 | 63 | 2.62MB | 删（git 历史可找回） |
| 保留 | 6 | | island-motion-lab（fuyu-motion skill 在用）、island-jitter-fixture、superisland-island-motion-preview、jellyfish-set-preview（scripts/logo/open.mjs 在用）、clipboard-preview-preview（C101 待做）、settings-ia-redesign-preview（12-06 才定稿） |
| 无法判断 | 4 | | notch-panel-tabs、stock-ui、plugin-settings-page、onboarding-redesign：0 引用且无对账，请用户定 |

- 63 个里 5 个是中置信：agent-silent-sessions、tuck-hint、screenshot-shortcut-panel、timer-panel-redesign、jellyfish-logo。
- 55 个还被 design/、architecture/history/、research/ 的活文档链着，删之前要先改链接，否则 `check:doc-links` 挂。
- 「已落地」是按任务、文档、src 判断，不是逐像素对稿。
- 子目录：`official-plugins-listing-preview/` 磁盘 11MB 但 git 只跟踪一个 `.gitignore`，本地直接删；`plugin-shots/system-monitor/` 约 0.93MB 0 引用可删，`plugin-shots/harness/` 要留；`investigations/assets/`（252KB）跟着两个 jellyfish 预览页走。
- 长期建议：新预览页不再入库，走 PR 预览部署（调研结论）。

## 三、docs/tasks（1301 个 md，2.6MB）

- A–G 68 个、239KB；`0-archive` 1232 个、2.35MB。已完成的都进了归档，没有滞留。
- **不能整批删归档**：`scripts/tasks/taskIds.mjs` 靠它防编号复用，`taskRules.mjs` 校验依赖，8 个测试和 fuyu-task skill 写了 `0-archive/` 路径。可删的只有「完成超 30 天且全仓库无引用」的 38 个（约 20KB），收益不值得，建议压缩而不是删。
- 状态与实际不符：E77.8、F39.6 标进行中但认领已失效 19、23 天；G1.29/30/31 功能已合入、issue 已关，应 done；G1.3/6/7/8/9/11 是同一份 Mac 验收清单散在 6 个任务里，可合并；28 个待做 needs:user 真机实测单可合成 Windows、Mac 两份清单；C209/C210 缺 `## 提交` 节；F33 被 G1.6 无谓阻塞。
- 体量大的 20 个文件共 227KB，其中 17 个是按会话堆叠的实测日志，可压成条目表，先压进行中的 C190.5（15.7KB）、C191.6（13.7KB）。G5、D149 是调研结论，应迁到 investigations。`docs/tasks/README.md` 本身 19KB，流程和 issue 两节偏长。
- 断链 216 条，分布在 177 个文件：50 条链接仍写 `/docs/tasks/C/Cxx.md`，目标已在 `0-archive`，批量替换；137 条指向被删或改名的 docs；29 条指向被删或改名的源码；只有 1 条在未归档任务里。
- `docs/tasks-inbox.local/`：未被 git 追踪（`.gitignore` 的 `*.local`），内容 issue #312–#327 已建好，可本地删。

## 四、现行文档仍然过时的地方（30 条，高优先）

1. `architecture/plugins/offline-bundle.md:3` 写「草案，等用户确认」，E94 已完成、`node_import.rs` 已存在；`docs/README.md` 的措辞同步改。
2. `docs/README.md` 称 `plugins/actions.md` 为草案，该文档自己写「方案已定」，E84 已完成。
3. AI 代理家数：`harness.rs` 实有 21 家；`README.md:114` 和 zh-TW 版写 19，`roadmap-plan.md` 写 17。
4. 官方插件数：`v3-progress`、`docs/plugins/screenshots.md` 写 12，`plugins/v3/official/` 实有 20 个目录。
5. `macos-port-plan.md:70` 写已删的 `pnpm dev:lane`（现为 `dev:app`）；该文件 75 个未勾项需对照 platforms.md 复核。
6. `design/motion.md:5` 写「token 还没进代码」，D85 已完成。
7. `design/README.md:3` 日期 11-22，:5 仍写「QQ、微信、邮箱三项」。
8. `workflow.md` 索引缺 `workflow/orchestrator.md`。

已完成计划还在现行目录，应移 `architecture/history/`：`agent/session-states.md`、`ai-services-provider-plan.md`、`ai-services-settings-plan.md`、`clipboard-sqlite-plan.md`、`feature-misc-plan.md`、`workflow/lanes.md`；`todos-lifecycle.md` 看是否仍作规格；`v3-workflow.md` 等 E36 结项再移。

其他小项：`src-tauri-map.md` 缺 `integration_health`，`src-map.md` 缺 quit-guard 等；`docs/README.md` 的 architecture 行漏点名约 15 个文件；`gate.md`、`troubleshooting.md`、`island-lab.md` 把 `tests/scripts/*.test.mjs` 写成 `scripts/…`；`vscode-extension/README.md` 仍写「仅 Windows、Claude Code 和 Codex」；4 个 packages 没有 README。

需先核对再改：`updater.md` 和 fuyu-release skill 引用的 `releases:import`、`scripts/import-release.mjs` 本仓库没有，可能在官网仓库；根 `README.md:160`「尚未代码签名」12-07 已加 SignPath 策略，可能过时。

好消息：根 `AGENTS.md` 14.8KB（上限 24KB）、`src/desktop/ui/AGENTS.md` 13.6KB、`src/desktop/tauri/AGENTS.md` 14.0KB 都合规；`.claude/skills` 的 SKILL.md 里仓库路径都存在；`docs/README.md` 没有指向不存在文件的链接。

## 五、investigations / research / releases

- 已落地但没标「历史」的 investigations（按引用任务已归档判断，未逐篇核代码）：system-monitor-plan、official-plugins-audit、plugin-release-readiness、release-0.3.12-retro、release-timing、startup-races、emit-frequency-audit、island-jitter、e32-plugin-window-prototype、v3-feasibility 等。
- 被代码推翻：`expansion-performance.md` 已推翻；`updater-release-20261030.md` 部分推翻（除 DPAPI 还有 Mac Keychain，稳定版端点改到官网）；`notification-first-run-verification.md` 很可能过时，未核。
- 重复：clipboard-*、desktop-frameworks 三份文内已声明系列或附录，不是真重复；真正没互链的是 dotnet-rewrite 两份、upstream-* 加 `fly-island-issue-76` 共四份、内存/性能八份。
- `docs/releases`（87 个，928KB）：60 个 beta 已有正式版（453KB）。脚本层面可删，但 `src/desktop/ui/features/updater/bundledReleases.ts` 用 glob 把所有说明打进应用做版本历史，`tests/unit/release/release-history.test.mjs` 和 `scripts/ci/scope.mjs` 硬引用 `v0.3.9-beta.1.md`。体积小，不建议动。

## 六、大二进制

- `docs/assets` 6 个 mp4 共 68MB、2 个 gif 共 9.9MB，前 8 名（promo-004/005/001 的中英版和 tour-en/zh.gif）都被 README、`docs/readme/*` 和 website 引用，不能直接删。mp4 由 `src/video/` 的 `pnpm render` 生成但依赖 `src/video/assets` 的 76 个 mp3（12.95MB），不是一键。
- 死图可删：`tasks/E64.2/*` 4 张（约 0.77MB）、`tasks/B41/{dark,light}.png`（约 0.27MB）。
- 长期：视频、gif 迁 GitHub Release asset 或 LFS，README 改链接；这会动 README 和官网引用，需要单独评估。

## 七、建议的执行顺序

1. 立刻见效：`.gitattributes` 两行（一项即可把 HTML 占比降到几乎为零）。
2. 零风险批量：改 50 条指向 `0-archive` 的旧任务链接；删 `tasks/E64.2`、`tasks/B41` 死图和 `plugin-shots/system-monitor`。
3. 删预览页：先改 55 个活文档里的链接，再删 63 个，保留 6 个，4 个待用户定。
4. 更新第四节的 8 条高优先过时项，并移 6 个已完成计划进 history。
5. 任务整理：结 G1.29/30/31，合并 Mac 验收清单与 28 个真机实测单，压缩 C190.5、C191.6。
6. 机制防回潮（调研建议）：md 加 `status`、`last_reviewed`，`docs/README.md` 索引改脚本生成，`check:doc-links` 已有，可加超龄告警。
