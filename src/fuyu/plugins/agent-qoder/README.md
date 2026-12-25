# Qoder、CodeBuddy、Qwen Code

在岛上看这三家的会话、答它们的审批。三家的钩子和 Claude Code 一个样，页面、审批卡和提醒与其他代理插件同一套（`sdk/libs/agents`），这里只写不一样的地方。

- 审批卡出在 `PermissionRequest`。CodeBuddy 的「等你」另外认 `Notification` 的 `permission_prompt`。
- 会话除了钩子，还从 `projects/` 里的文件读：打开页面和改设置时读一遍，不盯着文件夹。从文件读到的状态不弹提醒。

## 钩子

只有点「安装钩子」才写各家文件夹里的 `settings.json`，文件夹不在的那家跳过。文件夹：设置里选的，否则钩子带来的环境变量（`QODER_CONFIG_DIR`、`QODERCN_CONFIG_DIR`、`CODEBUDDY_CONFIG_DIR`、`QWEN_HOME`；现在的中继还不带它们，挪过位置的要在设置里选），否则 `~/.qoder`、`~/.qoder-cn`、`~/.codebuddy`、`~/.qwen`。命令用 `relay/v1` 给的那一条。

旧版浮屿的钩子在时按钮是「接管」：换掉它的条目，原文件另存为 `settings.json.before-fuyu-next`。点「移除钩子」、停用或卸载插件时放回。
