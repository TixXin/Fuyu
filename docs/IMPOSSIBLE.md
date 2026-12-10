# IMPOSSIBLE.md

本文件记录浮汐自动驾驶（`fuxi-autopilot`）或开发代理在自动修复中因复现受阻、跨端环境限制或能力边界未能自动闭环的真实案例（灵感来自 Addy Osmani 能力边界重跑池实践）。

## 用途与重跑规则

- 当任务在沙盒内耗尽重试轮次进入 `stuck` 或 `ci_gave_up` 时，脱敏记录任务目标、关联 Issue、当时模型版本与具体失败检查，不丢弃上下文。
- 每当升级新一代底座模型或补齐新的自动化回归基建后，可用 `fuxi-autopilot.py retry-impossible` 在隔离沙盒中重跑本表案例；实测通过并合入 PR 后从待攻克列表中移除。
- 记录中不得包含任何群友昵称、微信号、本地绝对路径或凭据信息。

---

## 待攻克案例池（Open）

| 代号 | Issue | 模块 | 问题摘要 | 卡住阶段与具体门禁/原因 | 记录时模型 | 记录日期 |
|---|---|---|---|---|---|---|
| FB-64 | #1572 | `src/desktop/ui/features/todos` | 删除待办时增加原位确认 | 已经修到第 2 轮（上限 2 轮），CI 还是没过。这次挂的是 notch-settings 的 DOM 快照，灵动岛边框路径的圆角从 30 变成了 14。这个结果是确定的，不是… | `gemini-4-neon-high` | 2026-12-07 |
| FB-77 | #1605 | `feature` | 自选股插件希望支持添加到首页组件 | 改到了禁区：plugins/v3/official/stock/package.json | `gemini-4-neon-high` | 2026-12-07 |
| FB-56 | #1525 | `src/desktop/ui/features/todos` | 待办下拉选项混在一起希望分组或二级菜单 | 自动驾驶出错：fetch 失败：fatal: unable to access 'https://github.com/TixXin/Fuyu.git/': LibreSSL S… | `gemini-4-neon-high` | 2026-12-06 |
| GH-1522 | #1522 | `src/desktop/ui/features/center-pattern` | 164Hz 显示器上岛收起闲置时 CPU 占单核 76%（文档为 6.4%）——rAF 未限帧 | 已经到第 2 轮，修复轮数用完了（round 2 / max 2）。挂掉的是 track-notice.html 回归页，报错是读 undefined 的 querySelect… | `gemini-4-neon-high` | 2026-12-06 |
| GH-1473 | #1473 | `src/desktop/ui/features/todos` | 待办「笔记」跨天重置后，归档界面看不到历史笔记 | 跟 FB-53 是同一个问题，FB-53 已由 PR #1478 修好合并，不重复做 | `gemini-4-neon-high` | 2026-12-05 |

---

## 已随模型或基建升级攻克（Resolved）

| 代号 | Issue | 解决 PR | 原卡点简述 | 攻克方式 / 模型版本 | 解决日期 |
|---|---|---|---|---|---|
| *(暂无记录)* | - | - | - | - | - |
