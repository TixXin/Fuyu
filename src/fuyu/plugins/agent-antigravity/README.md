# Antigravity

是「AI 会话」（`@fuyu/agents`）的子插件：会话清单、审批卡、提醒和「接上」「断开」按钮都在那里，这里只管接入。它关着时本插件不启动。

在岛上看 Antigravity（IDE、桌面版与 `agy` CLI）的会话状态，接听它的提问，并按需在岛上审批 `run_command` 命令。

- **两套钩子合一**：把旧版主程序的状态钩子（`config/plugins/fuyu/`）与旧官方插件「Antigravity 岛上审批」（`config/plugins/fuyu-antigravity-approval/`）合进同一个插件，装在 `<gemini>/config/plugins/fuyu-next/`，直接调用 `fuyu relay`，不再依赖 Node 中转脚本与本机 HTTP 端口。
- **三档命令审批**：
  - **不拦命令（默认，`turbo`）**：只装非阻塞状态钩子，不装拦 `run_command` 的钩子，不打断 TURBO 自动执行。
  - **AI 分诊（`triage`）**：只读命令、用户填的放行开头与 `agy` CLI 自决规则直接静默放过；高危命令直接上岛；其余命令经 `ai/v1` 在 15 秒内分诊，只有明确回答 `LOW` 才静默交回（模型绝不替人回允许），其余上岛弹卡。
  - **严格（`strict`）**：静默放行规则之外的每条 `run_command` 都在岛上排队逐一询问。
- **只认用户点击放行**：岛上「允许」按钮带 `Respond::seal()` 印记、0.5 秒防误触延迟与 `after_reading` 滚到底保护；截断的超长命令只提供拒绝与交回，绝不默认放行。
- **多 shell 只读校验**：在 Windows 上同时按 POSIX、PowerShell 与 `cmd` 三种拆词规则校验，任何一种读法有写操作、命令替换、重定向或触碰凭据敏感目录都必须询问。
- **会话、转录与跳转**：从钩子输入、`.pbtxt` 注解、转录 JSONL 头尾与 CLI `statusLine` 快照提取会话标题、模型与思考强度、最后回复与 `✓`/`↩`/`⋯` 回复标记、当前工具和上下文占用百分比，同步到 `@fuyu/agents`（`agents.harness/v1`），点击经 `@fuyu/terminals`（`terminals/v1`）跳回对应 IDE、桌面版或终端窗口。
