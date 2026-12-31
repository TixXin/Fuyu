---
status: active
task: E113.19
last_reviewed: 2026-12-15
---

# 手机 App 第二阶段计划：补齐功能、循环打磨

2026-12-15 用户通读手机端和电脑端内核后列了 10 项非界面功能短板，并交代：建任务、按 Claude 和 agy 的额度分派、做完后把开发中记下的问题再建任务接着做，循环到没有问题为止；同时调研同类产品，好的功能也加上；桌面端和插件一并打磨。全程不向用户提问，由统筹会话 `[任务] 手机 App 功能补齐与产品打磨统筹` 决定。总 issue：#2117。上线标准和已定做法沿用 [mobile-app-launch-plan.md](mobile-app-launch-plan.md)。

## 任务

| 编号 | 内容 | 级别 | 主要目录 | 谁做 |
|---|---|---|---|---|
| E113.19.26 | 手机上直接回答 AI 提问 | P0 | `approvals/v1`、`agent_approval/`、手机审批卡 | agy Gemini，Claude 审 |
| E113.19.27 | 不能回复时说清原因，锁屏时排队补发 | P0 | `controlHost.mjs`、手机会话页与待发队列 | agy Gemini |
| E113.19.19 | 会话里发图片、截图和文件 | P0 | 手机输入栏、`fileTransfer`、手机桥 | agy Gemini |
| E113.19.20 | 手机上新建会话 | P0 | 协议、手机桥、电脑端起进程 | Claude 设计与审查，agy 实现 |
| E113.19.28 | Codex 与 Antigravity 会话从手机回复 | P0 | 内置 agent-status 控制适配器 | Claude（要操作电脑界面） |
| E113.19.21 | 更多代理边写边显示、工具进度实时推送 | P1 | `agent_status/transcript/` | agy Gemini carbon |
| E113.19.22 | 手机本机加密缓存 | P1 | `src/mobile/` | agy Gemini |
| E113.19.23 | 推送分类开关、按会话静音 | P1 | 手机桥、手机设置 | agy Gemini |
| E113.19.24 | 剪贴板发图片、收藏和删除 | P1 | 手机剪贴板页、手机桥 | agy Gemini |
| E113.19.25 | 多电脑筛选、待办切换条、诊断复制、热更新评估 | P2 | `src/mobile/`、`docs/research/platform/` | agy Gemini |

同类产品调研见 [mobile-remote-agent-apps.md](../../research/product/mobile-remote-agent-apps.md)，从中加的任务：

| 编号 | 内容 | 级别 | 谁做 |
|---|---|---|---|
| E113.19.30 | 手机上看用量和额度，快用完和用完时提醒 | P1 | agy Gemini |
| E113.19.31 | 输入栏快捷回复与斜杠命令 | P1 | agy Gemini |
| E113.19.32 | 看这一轮改了哪些文件和改动内容（只读） | P1 | agy Gemini，Claude 审路径限制 |
| E113.19.29 | 锁屏与灵动岛实时进度 | P1 | Claude（要 Xcode 和重编原生包） |
| E113.19.33 | 代理运行时不让电脑睡眠，睡了能从手机叫醒 | P2 | agy Gemini，真机实测归 Claude |

E113.19.28 的范围 2026-12-15 扩成：普通终端里的代理、Antigravity IDE、Codex 桌面 App 的回复，以及 agy 关掉后续上，由做 E113.19.15 的会话接着做。

## 顺序

1. 第一批（互不碰同一批文件）：.26、.27 并行；空出来接 .25、.19。
2. 第二批：.22、.24、.23（.23 依赖 E113.19.7 真推送验收）、.21。
3. 要 Claude 的：.20 的设计与安全审查、.28、每项的模拟器验收和换模型审查，排在 12-17 Claude 周额度刷新后。
4. 每批收完做一轮：汇总问题单 → 建任务 → 再派。

## 额度（2026-12-15 18:50 UTC）

| 池子 | 周剩余 | 刷新 | 怎么用 |
|---|---|---|---|
| Claude Code | 3% | 12-17 04:00 UTC | 刷新前只留统筹这一个会话，少醒；不开 Claude 子会话，审查和模拟器验收攒到刷新后 |
| agy Gemini | 13% | 12-20 03:17 UTC | 同时最多 2 路 `gemini-4-neon-high`，用到剩 4% 左右停；刷新前按价值排队，不铺开 |
| agy 里的 Claude | 0% | 12-19 11:52 UTC | 不用 |
| Gemini API 赠金 | 另一个池子 | 每月 | 只用来跑一次同类产品的联网调研 |

额度见底就停在提交干净的地方，等最近的刷新再接着派，不空转。

## 规矩

- 每路在独立克隆 `~/.fuyu-dispatch/clones/` 里做，验过用 `pnpm mq:bring` 搬回本地 `main`；只提交不推，推送归推手。
- 开发中发现的、不在自己任务范围里的问题，写进各自报告的「发现的问题」一节，由统筹汇总到 [phase2-issues.md](../../investigations/mobile/phase2-issues.md)，不顺手改别人的文件。
- agy 说做完不算数：统筹核对提交和验收；模拟器里没看过的写「没在模拟器里看」，不标完成。
- 交接文件：`~/.fuyu-dispatch/handoff-mobile-phase2.md`。
