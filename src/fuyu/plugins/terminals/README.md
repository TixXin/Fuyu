# 终端和编辑器

从 AI 会话跳到它所在的终端标签、编辑器窗口或桌面版应用。

- Windows Terminal、WezTerm、Git Bash、PowerShell、cmd；macOS 的 Terminal、iTerm2、Ghostty、tmux。
- VS Code、Cursor、Windsurf、Trae、Kiro 等编辑器：装了浮屿扩展时直接切到那个终端。
- Claude、Cursor、WorkBuddy、Antigravity、Orca 的桌面版。
- 能确定到标签就切到标签，否则只把窗口带到前面并如实回报；拿不准是哪个窗口时不乱抬。

## 给别的插件用

接口是 `terminals/v1`（`fuyu_contracts_agents::jump`）。

```rust
let terminals = cx.service::<TerminalsV1>();
let goto = Goto {
    agent: "claudeCode".into(),
    session: session.id.clone(),
    folder: session.folder.clone(),
    title: session.title.clone(),
    host: session_host.clone(),
    link: claude_desktop_link(&local_id).unwrap_or_default(),
    ..Goto::default()
};
cx.run(async move { terminals.jump(Caller::default(), goto).await }, Act::Jumped);
```

- `host`：每次收到钩子时记下，取最新的一份。`processes` 是钩子上面的进程（近的在前），`env` 只放 `ENV` 列出的变量。
- 远程会话置 `remote`。
- `link` 只用 `claude_desktop_link`、`cursor_link`、`workbuddy_link` 生成。
- 回来的 `Landed`：`reach` 是 `Session` 时什么都不用说；`Window` 时提示「已切到窗口，请选会话」；`Nowhere` 时提示「没找到窗口」，按 `why` 补原因；`extension` 非空时提示装扩展。
- `in_front` 传入等着看的会话，回来窗口在最前的会话号。

在插件的测试里用 `FakeTerminals`。
