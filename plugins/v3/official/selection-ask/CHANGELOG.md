# 更新记录 · Changelog

## 0.1.3

- 修复复制过一次回答后，新的回答也显示「已复制」的问题。

- Fixed a new answer showing "Copied" because an earlier one had been copied.

## 0.1.2

- 修复在较旧版本浮屿上因打包了新版宿主导出而无法启动的问题。

- Fixed startup failures on older Fuyu versions caused by statically importing newer host service exports.

## 0.1.1

- 改为按需激活并在闲置 15 分钟后休眠（`activation: ["command:ask"]`、`idleUnload: "15m"`），接入 `ctx.lifecycle.onSuspend` / `onResume` 在休眠前后保留最近一次划词问答状态。
- 需要浮屿 0.3.18-beta.1 或更新的版本，更早的浮屿继续用上一版。

- Switched to on-demand activation with 15-minute idle unload (`activation: ["command:ask"]`, `idleUnload: "15m"`), and wired `ctx.lifecycle.onSuspend` / `onResume` to preserve the latest selection Q&A state across hibernation.
- Needs Fuyu 0.3.18-beta.1 or later; older Fuyu stays on the previous version.

## 0.1.0

第一个版本，实验插件（用到实验接口 `selection/v1`，暂不上架市场）。

- 在任意应用里选中文字，按 Ctrl+Alt+D（或在快速面板运行「选中文字问 AI」），岛上打开页面，AI 用「设置 → AI 服务」里选的模型解释这段文字；还能一键翻译、总结，或就这段文字自己提问。
- 读取选中文字要先在 设置 → 插件 → 选中文字问 AI 里授权「选中文字」，每次读取都记在那里。

First release, experimental (it uses the experimental `selection/v1` service and is not in the market yet).

- Select text in any app and press Ctrl+Alt+D (or run "Ask AI about selection" from the quick panel): a page opens on the island and AI explains the text with the model chosen in Settings → AI services. One click translates or summarizes it, or ask your own question about it.
- Reading the selection needs the "Selected text" grant in Settings → Plugins → Ask AI about selection, where every read is listed.
