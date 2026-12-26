# 本机接口（Local API）

给本机脚本与 AI 工具提供只监听 `127.0.0.1` 的 `/v1` HTTP 接口，以及一键配置 Claude Code、Codex、Cursor 的 MCP 入口。

- 只听回环地址 `127.0.0.1`，首选端口 `39271`（被占时换空闲端口并写回 `local-api.json`），所有请求必须带 `Authorization: Bearer <令牌>`，拒绝带 `Origin` 或非本机 `Host` 的请求。
- 按开关分别控制修改待办 / 每日笔记 / Agent 状态（`allowWrite`）、弹消息（`allowNotify`）、实时活动（`allowActivities`）与读取剪贴板历史（`allowClipboardRead`）；修改剪贴板历史每次都在岛上当场询问，超时或无人作答绝不替用户放行。
- 关联的功能插件（`@fuyu/todos`、`@fuyu/notes`、`@fuyu/clipboard-history`、`@fuyu/agents`、`@fuyu/messages`）未启用时对应路由回 `503`。
- 支持一键把 `fuyu mcp` 写进 Claude Code（`.claude.json`）、Codex（`config.toml`）和 Cursor（`mcp.json`），保留原有注释与排版、改前留 `.fuyu-backup` 备份，停用或卸载插件时由主程序按还原单自动撤回。

## 命令

- 打开本机接口
- 复制本机接口令牌
