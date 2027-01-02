# Changelog

## 0.1.4

- 会话中途被关掉后不再一直显示「工作中」；十分钟没有动静的标「久未响应」。
- 计时从这一轮开始算起，不再随每次调用模型重来。

## 0.1.0

- 合并 Antigravity 会话状态、钩子管理与 `run_command` 岛上命令审批为纯 Rust 插件 `@fuyu/agent-antigravity`。
