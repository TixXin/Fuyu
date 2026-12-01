# AI Agent Status Hooks

Fuyu can mirror Codex, Claude Code, WorkBuddy, Antigravity, DeepSeek Harness, Qoder, CodeBuddy Code, Qwen Code, TRAE, TRAE CN, ZCode, Kimi Code, Grok CLI, Copilot CLI, Droid, pi and Cursor task activity on the collapsed island status light (opencode and MiMo Code have no status light; their sessions only count on the Agent page, see [opencode](#opencode)):

- running task: blue
- completed, idle, or no task: green
- failed task, or a running marker older than 10 minutes without a stop event: yellow

Do not use process or CPU detection for this integration. Codex and Claude Code can stay alive while idle, and Claude Code may run inside a VSCode terminal. The reliable path is to wire into lifecycle hooks.

## User Setup

For release users and source builds, use the in-app installer:

1. Open Fuyu.
2. Expand the island and open Settings.
3. Open **AI Agent** → **钩子与代理**. Since 2026-11-19 (B89, #1089) each agent's card has its own **安装** / **修复** button left of its switch; when no agent has hooks yet, a summary at the top offers **全部安装**, and when some hooks are outdated it offers **全部修复** for just those. Before B89 there was one **安装/修复** button in an **AI Agent 状态灯** card that rewrote every agent at once. SSH 远程 shows on macOS too since 2026-11-18 (B64), after a test against a Debian OpenSSH container: adding a host, installing on the remote, remote sessions on the island, removing hooks and the SSH proxy tunnel all work.
4. Restart Codex and any VSCode terminal running Claude Code.
5. For Codex, review and trust the new hooks when Codex prompts you, or use `/hooks`.

The installer writes the hook scripts to the current user's app data directory:

```text
%APPDATA%\com.tixxin.fuyu\
```

On macOS they are the `/bin/sh` scripts `fuyu-agent-*.sh` in `~/.fuyu` (755), and the files below are under `~` instead of `%USERPROFILE%`. Tried on a Mac on 2026-11-16 (B67): Install/repair wrote the scripts and the hooks of Claude Code (`~/.claude/settings.json`), Codex (`~/.codex/config.toml`, appended between the `# BEGIN Fuyu Agent Status Hooks` markers), Antigravity, WorkBuddy (`~/.workbuddy`, `~/.workbuddy-ai`), CodeBuddy, Copilot CLI, Grok CLI and the DSH hooks file. The hooks another island tool had put in `~/.claude/settings.json` (Vibe Island, 16 entries) were all kept; only Fuyu's entries were added, nothing was removed.

It then updates:

```text
%USERPROFILE%\.codex\config.toml
%USERPROFILE%\.claude\settings.json
```

It also writes the hooks, hooks file or plugin of every other agent found on this computer (an agent whose folder does not exist is skipped). Which file each agent gets is listed per agent in [harnesses.md](../architecture/agent/harnesses.md); the sections below say what each agent needs from you.

The status light card in Settings has one row per agent with hooks, showing whether its hooks are current. An agent that is not on this computer (`absent`) gets no row and never counts as outdated. When an install from before the rename is upgraded, the app reinstalls the hooks of every agent that had them, remote ones included ([rename compatibility](../architecture/contracts.md#改名兼容d17)).

**Development build.** `pnpm tauri dev` reads the installed app's agent status. Since 2026-11-16 (B65, #687) its **安装/修复** installs the installed app's hooks, exactly as the installed app would: the scripts go to the installed app's data folder (`~/.fuyu` by default), and Claude Code's approval hooks use the port and token in that folder's `agent-approval.json` (`agent_approval::hook_url`), not the development build's own endpoint. So the two never overwrite each other, the hooks keep working after the development build closes, and the "hooks are outdated" notice compares against the same values in both builds. Tried on a Mac: after the installed app had installed the hooks, Install/repair in the development build rewrote the scripts with the same bytes and left `~/.claude/settings.json`, `~/.codex/config.toml` and `~/.gemini/config/hooks.json` byte for byte the same. Approval cards reach whichever island is listening: the hook scripts and the opencode, DSH and pi plugins try the installed app's `agent-approval.json` first, then each `agent-approval.lane-<N>.json` a running development build writes into the same folder (removed when it stops). So with only `pnpm tauri dev` open, or with the installed app yielding to it on Windows, approvals go to the development build; with the installed app running they go to the installed app. A reply other than 200 (a wrong token, another program on the port) counts as no island. Codex / Claude Code's **清除状态** stays hidden, and the card says that Install/repair sets up the installed app's hooks.

The operation is repeatable. Running **安装/修复** again rewrites Fuyu's managed hooks to the current app-data script path and removes older Fuyu hook entries that referenced development paths, including the ones from before the rename ([rename compatibility](../architecture/contracts.md#改名兼容d17)). Fuyu hooks under events it no longer writes are removed too, and an event left with no hooks is dropped.

**Removing hooks, uninstall cleanup and fail-open guards** (B73, #808):

- **In-app removal (**全部移除** / **Remove all**)**: Outside the development build, **钩子设置** has a **全部移除** row (`uninstall_agent_status_hooks`, confirmed inline; before B89 it was a **移除钩子** button next to **安装/修复**). Switching one agent off can remove just that agent's hooks instead. **全部移除** losslessly strips Fuyu's managed entries, TOML blocks, exclusive hook/plugin files and `dsh-plugin/` across all 19 local harnesses (preserving user and third-party hooks, dropping empty `"hooks"` keys, and skipping unchanged files), deletes `fuyu-agent-*` scripts in Fuyu's data folder, and removes Fuyu's hooks and notifications on enabled SSH remote hosts. It leaves the independent **回复状态标记** switch as configured. On macOS, click **移除钩子** (and turn off the reply status marker if enabled) before dragging `Fuyu.app` to the Trash.
- **Windows NSIS uninstall & reinstall recovery (`--uninstall-cleanup`)**: During a real Windows uninstall (skipped during auto-updates `/UPDATE` and installer-driven upgrades, downgrades or passive reinstalls `/REINSTALL`), `uninstall.exe` runs `fuyu.exe --uninstall-cleanup` after confirming Fuyu has exited and before deleting `fuyu.exe` or `%APPDATA%\com.tixxin.fuyu\home.json`. Every real uninstall removes all 19 local agents' hooks/plugins and local reply status markers (without opening SSH connections). When **Delete the application data** is unchecked, Fuyu records `{ "hooks": …, "replyMarker": … }` in `uninstalled-hooks.json` inside Fuyu's home folder so reinstalling Fuyu later restores them automatically on startup and deletes the marker file. When **Delete the application data** is checked (`--delete-data`), Fuyu also removes `tixxin.fuyu-*` editor extensions, deletes release `com.tixxin.fuyu` credentials from Windows Credential Manager (leaving `lane-*` development credentials untouched), and cleans Fuyu's home folder behind a path gatekeeper: the default `%USERPROFILE%\.fuyu` is removed in full, whereas a custom folder set through `home.json` or `FUYU_HOME` only has Fuyu's managed files and subdirectories removed so user files in a shared folder are never deleted.
- **Fail-open when scripts or `~/.fuyu` are deleted**: Written command hooks check that the target `fuyu-agent-*` script exists before running (`if exist` under `cmd.exe` on Windows, `[ -f … ]` under `/bin/sh` on macOS) and exit `0` silently when missing. Claude Code's hooks on Windows have to run under Git Bash, PowerShell and `cmd.exe` alike, so their guard is `Test-Path` inside a `powershell.exe -Command` string that all three pass through unchanged (B96). External JS plugins (`opencode` 1.x, `MiMo Code`, `pi`, `DeepSeek Harness`) check with `stat` that `FUYU_DIR` already exists before writing markers or notifications and never `mkdir` the top-level home folder themselves, so manually deleting `~/.fuyu` causes neither hook errors nor folder resurrection.

While the approval endpoint runs (approving on the island), Claude Code also gets the approval hooks: a `PermissionRequest` hook, a `PreToolUse` hook for `AskUserQuestion`, and an activity hook on `PostToolUse`, `PostToolUseFailure`, `PermissionDenied`, `Stop`, `SubagentStop` and `UserPromptSubmit`. All three are command hooks that run `fuyu-agent-approval` (`claudeCode`, `claudeCode question`, `claudeCode activity`; the activity one in the background with `"async": true`). Like the other agents' approval hooks, the script reads the port and token from `agent-approval.json` on every call, so the hooks keep working when the island moves to another port (a release that found its preferred port taken and saved another one) without another **安装/修复**. Before 2026-11-19 these were an HTTP hook and a curl call with the port and token written into `settings.json`; when the port changed, every Claude Code approval silently fell back to the terminal until the next repair. Those installs show as needing repair. The script exits `0` with no output when `CURSOR_VERSION` is set (Cursor runs the hooks in `~/.claude/settings.json`) or when nothing listens on the port (after a 0.3-second connect attempt), so Claude Code shows its own prompt. It never delays Claude Code beyond that. It lets the island close a card whose request was already answered in the terminal ([agent-island-interaction.md](../architecture/history/agent-island-interaction.md), 第 2 条). Installs from before 2026-11-07 lack it and show as needing repair.

## Runtime Contract

Prompt submission uses a fast marker file instead of PowerShell JSON work:

```text
agent-codex-running.flag
agent-claudeCode-running.flag
```

Fuyu polls these marker files every 200ms. If either marker exists and is fresh, the island turns blue. If a marker is still present after 10 minutes, Fuyu treats it as stale and turns the island yellow instead of leaving the user waiting on a permanent blue light.

When the turn finishes, `fuyu-agent-status.ps1` removes the marker, writes `agent-status.json`, and keeps a short hold marker when the task completed too quickly. This makes very short prompts still visibly flash blue for about 800ms.

`agent-status.json` uses this shape:

```json
{
  "codex": {
    "phase": "running",
    "taskId": "optional-id",
    "updatedAt": 1783584000000
  },
  "claudeCode": {
    "phase": "completed",
    "taskId": "optional-id",
    "updatedAt": 1783584000000
  },
  "updatedAt": 1783584000000
}
```

`phase === "running"` turns the light blue. `phase === "failed"` turns the light yellow. Missing files, invalid JSON, missing fields, unknown phases, `idle`, and `completed` are treated as green states. A derived `stale` phase is returned by the app when a running marker remains for more than 10 minutes without a later status update.

## Sessions, Titles and Waiting

Session titles and the island's Agent page do not depend on hooks: `list_agent_sessions` reads the Claude Code transcripts (`~/.claude/projects/*/*.jsonl`) and the Codex rollouts (`~/.codex/sessions/`) of the last two hours directly. Titles come from a name the user gave with `/rename` (Claude Code's `custom-title` record, the newest one; B21), else Claude Code's `ai-title` records or the Codex `thread_name` in `~/.codex/session_index.jsonl`, else the first typed prompt, else the project folder. Each session also carries `titleSource` (`rename`, `agent`, `prompt` or `folder`) so the front end knows where its title came from. A rename read once is kept while the session is listed, even when a later tail no longer holds the record. Earlier versions copied the prompt-submit hook input (`capture`, `agent-*-hook-input.json`) for this; that copy held the whole prompt and is gone. Install/Repair deletes leftover copies, and the script ignores the `capture` argument older installs still pass.

**Codex threads database** (`codex_threads.rs`, B46). Codex keeps a thread list in `~/.codex/state_5.sqlite`. The island opens it read-only and lists the threads of the session window from `threads` (not archived; subagent and guardian threads skipped; at most 200). A thread whose rollout still exists is read from the rollout as before (state, tool, todos, context), even when the rollout sits in a date folder older than the last two days; `threads` fills in the model, effort, folder and host (`originator`) when the rollout lacks them, and its `name` is the title after `session_index.jsonl`. Threads whose rollout is gone (the 2026-11-12 storage migration moved older history into `~/.codex/thread_history_1.sqlite`) are listed too: the last prompt and reply are the last `userMessage` and `agentMessage` in `thread_items`, and the state is the last turn's `status` in `thread_turns` (`inProgress` running, `failed` failed, anything else done); such sessions have no current tool, todos or context size. A database with a `-wal` next to it is opened normally (busy timeout 250 ms); one without (no process has it open, as is usual for `thread_history_1.sqlite`) is opened as `immutable=1`, so no `-shm` is created and nothing is locked. Results are cached by the size and modification time of the database and its `-wal`. With no database, or without the `id`, `rollout_path` and `updated_at` columns, the island scans only the rollouts of the last two days, as before. Remote Codex sessions still come from rollouts only.

**Claude desktop app** (`claude_desktop.rs`, B46). Sessions in the Code tab of the Claude desktop app write their transcripts to `~/.claude/projects` like the CLI (`entrypoint` is `claude-desktop`), so they are listed once, as usual. The app keeps its own record of each in `<Claude data folder>/claude-code-sessions/<org>/<account>/local_<id>.json` (`~/Library/Application Support/Claude` on macOS, `%USERPROFILE%\AppData\Roaming\Claude` on Windows, `~/.config/Claude` on Linux); the island reads the records changed within the session window and, by `cliSessionId`, takes the app's title, model and effort for the matching session. A title with `titleSource: user` counts as a rename, others as the agent's title. A record whose `spawnedFrom.sessionId` names another record (a session a lead started with `start_session`) gets that record's `cliSessionId` as `parentId` (B50); the Agent page's list view then hangs it under its parent, behind a collapsed "n child sessions" button that shows a dot and a count when a child needs you, with grandchildren indented one step further. A child whose parent is not on the list (archived, outside the window) is shown on its own. MSIX installs on Windows redirect the data folder to `%LOCALAPPDATA%\Packages\Claude_*\LocalCache\Roaming\Claude`, so the island reads that folder too. A record without a matching transcript is not listed. On the current macOS app every record matched (84 of 84); older Windows records from mid-2026 did not, and the current Windows app is still to be checked (#179). Cowork sessions are not listed: each has its own `.claude` folder under `local-agent-mode-sessions/`, which does not read `~/.claude/settings.json`, so the island's hooks do not run there, and it runs in the app's sandbox, so a click could not reach it.

Waiting is told by hooks that save their input: Claude Code's `PermissionRequest` (fires before every permission prompt) and `Notification` (matcher `permission_prompt|elicitation_dialog|agent_needs_input`), and Codex's `PermissionRequest`. Claude Code's `PreCompact` and `PostCompact` save their input the same way: from one to the other the session is compacting its context, which writes nothing to the transcript for up to a couple of minutes, so the Agent page says "Compacting context" and keeps it running (taken as over after 10 minutes in case `PostCompact` never comes). The waiting hooks:

```text
fuyu-agent-running.cmd claudeCode notification
fuyu-agent-running.cmd codex notification
```

With `notification`, the script copies the hook's stdin JSON (session id, the event or notification type, the tool name or a short message such as "Claude needs your permission to use Bash"; no prompt) to `agent-<provider>-notification.json` (temp file, then moved) and leaves the running marker alone. It prints nothing, so a `PermissionRequest` hook makes no decision and the normal approval prompt follows. A session is listed as `waiting` while its transcript (or Codex rollout) has not changed since then (2 s slack): answering the prompt runs the tool and the transcript grows. A waiting session never turns stale. `idle_prompt` is not counted: it comes after the turn ended. Clearing an agent's status deletes its saved notification.

**Session records.** `SessionStart` and `SessionEnd` (both agents) run `fuyu-agent-session.ps1 <provider> start|end`. The start writes `agent-sessions/<session id>.json`: the source (`startup`, `resume`, `clear`, `compact`, `fork`), the folder, the agent's process id and start time (the nearest ancestor of the hook named `claude.exe` / `codex.exe` / `node.exe`, looked up through WMI), `ORCA_TERMINAL_HANDLE`, `WT_SESSION` and `TERM_PROGRAM`. The end adds `endedAt` and the reason (`clear`, `resume`, `logout`, `prompt_input_exit`, `other`). It prints nothing, never fails the hook, only accepts session ids made of letters, digits, `-` and `_`, and deletes records older than 7 days. The process lookup takes about a second, so Claude Code runs the start hook with `async: true` (in the background). Codex hooks cannot run in the background yet, so a Codex session's first turn waits for it once. These records come from documented hooks and are preferred over Claude Code's undocumented `~/.claude/sessions` registry (`session_records.rs`). After `/clear` or `/resume` the process carries on under a new id, so the old record still leads to it. Codex reviews new hooks before running them: after Install/Repair, trust them with `/hooks`.

The settings page reads `get_agent_hooks_state` when it opens and after every install or removal. It builds the hooks an install would write and compares: each agent is `current` when all of them are there as written, `outdated` when Fuyu hooks differ (for example installed before the `Notification` hook, or pointing at an old script folder), `notInstalled`, or `absent` when the agent itself is not on this computer; it also reports whether the app-data scripts differ from the ones in this build. Nothing is changed until the user clicks, unless the auto settings below are on.

**Per-agent install and the hook settings (B89, 2026-11-19).** Each card on **钩子与代理** shows its hook state left of the switch: a green check (`current`), an orange **修复** (`outdated`), a plain **安装** (`notInstalled`) or nothing (`absent`, which also folds the card into the lower group). These call `install_agent_hooks(providers)`, which writes the shared scripts once and then installs the named agents one by one; each agent's result comes back separately, so one failing (shown under the summary) no longer stops the rest. The card's `⋯` menu reinstalls that agent, clears a stalled status, and carries the agent's own note (Codex: trust the hooks in `/hooks`; DSH: the `cordis.patch.yml` lines; TRAE: auto-run). The switch now means "connect this agent": switching off an agent whose hooks are installed asks whether to only turn it off or also remove its hooks (`uninstall_agent_hooks(provider)`), and switching on an agent without hooks installs them. The **钩子设置** group at the bottom holds **自动配置新 Agent** (`agentHooksAutoInstall`) and **自动更新旧版钩子** (`agentHooksAutoUpdate`), both on by default and stored per computer, plus **全部重装** (`install_agent_status_hooks`, which also covers SSH remote hosts and repairs the reply marker; it now carries on past an agent that fails and reports all failures together) and **全部移除** (`uninstall_agent_status_hooks`). The island checks 20 seconds after it starts and every 10 minutes: only on a computer where at least one agent already has hooks, and only for agents whose switch is on, it installs hooks for agents that turned from `absent` to `notInstalled` and repairs `outdated` ones (or rewrites outdated scripts through one connected agent), then shows a short island notice naming the agents to restart. An agent tried in the same state is not tried again until its state changes or the island restarts, so a DSH home that needs its patch lines by hand is not retried every 10 minutes. The development build never does this on its own. Design notes: [architecture/agent-session-title.md](../architecture/agent/session-title.md).

**Bringing the window forward**: Windows refuses to activate another app's window unless the island got the last input, so the island attaches to the foreground thread's input first (`win32::window::force_foreground`). If Windows still keeps the window behind, its taskbar button flashes and the click counts as found. **Diagnosing**: each click appends one line to `agent-focus.log` in Fuyu's data folder (`%USERPROFILE%\.fuyu` since 0.3.7, `~/.fuyu` on a Mac; see [data-home.md](data-home.md)), naming each step and its result (for example `process=registry(5), tab=process, window=orca | focused`), without window titles or conversation text; ask for it when someone reports "没找到对应的窗口". An ended session that was never seen running by an island with this version cannot be traced and says so ("会话可能已经关掉了").

## Session Source

Each session on the Agent page can show where it runs, as the program's own icon and/or name before its status ("Orca · 正在运行 · 刚刚"). **Settings → AI Agent → 会话来源** picks icon and name (default), icon only (the name shows on hover), name only, or hidden (`agentHostDisplay` in `fuyu-settings`).

- **Claude Code**: `list_agent_sessions` finds each running session's process the same way window switching does (below) and takes the executable of the nearest ancestor with a window, skipping Explorer and other shell hosts (`agent_status/session_host.rs`). Known executables get a product name (Orca, Windows Terminal, VS Code, Cursor, ...); others show their file name. A host found once is remembered while the island runs, so a session keeps its source after it ends; sessions that ended before the island started have none. Windows are only enumerated when a running session has no known host yet.
- **Codex**: the `originator` of the rollout's `session_meta` ("Codex Desktop", `codex_cli_rs`, `codex_vscode`) gives Codex, Codex CLI or VS Code, without an executable.
- **Icons**: `get_agent_host_icon(path)` extracts the executable's large icon (`win32/icon.rs`) and returns a PNG data URL, cached per path. It only reads existing absolute `.exe` files. A host without an executable or icon gets a generic terminal, editor or app icon.

## Session List Settings

**Settings → AI Agent** also sets, in `fuyu-settings`: how far back the list goes (`agentSessionHours`: 1, 2 (default), 6 or 24 hours, passed to `list_agent_sessions` as `windowHours`); which agents are shown (**显示哪些 Agent**: one switch with its icon for every agent Fuyu reads, the list in [harnesses.md](../architecture/agent/harnesses.md); stored as `agentHiddenProviders`, the ids of the hidden agents, so an agent added later shows by default; the older `agentShowClaudeCode` / `agentShowCodex` settings are carried over; hidden agents also leave the island's running count); only sessions in progress (`agentHideFinished`); per card, the running time (`agentShowElapsed`) and the model (`agentShowModel`); and whether subagent lists and Claude desktop child sessions start expanded (`agentExpandChildren`, off by default, B69; a row you open or close yourself keeps its state until the switch changes).

**Hiding sessions and silent launch.** **Settings → AI Agent → 会话 → 隐藏会话** keeps rules in `fuyu-agent-session-filters` (`{ kind: "folder" | "prompt", value }`): a session matching any rule is left out of the list, the counts, the collapsed title, alerts and sounds. A folder rule covers its subfolders; since 2026-11-26 it also takes `*` for any characters (`*/agy-title-*` covers the temp folder a script makes for each run; a rule of only `*` and `/` matches nothing). A session's ⋯ menu offers **隐藏 agy-title-* 这类目录的会话** when the last folder name ends in a random-looking suffix of 5+ letters and digits after `-`, `_` or `.` (`similarFolderPattern` in `sessionFilters.ts`). For one-off agents a script starts itself (`agy -p`, `claude -p`, `codex exec`), the script can set `FUYU_AGENT_STATUS=off` in the child's environment: every hook script (`.sh`, `.ps1`, `.cmd`) and the opencode, pi and DeepSeek Harness plugins exit at once (the `.ps1` status hook still answers `{"continue":true,"suppressOutput":true}` when asked for a hook response), so no status, waiting notice, approval card or saved session record is written. Agents whose sessions come only from hooks (Antigravity and the like) then never show; Claude Code and Codex sessions are still read from their session files, so a hide rule is needed to keep those off the list. The **静默启动** group under 隐藏会话 shows the bash / PowerShell / Node.js syntax with a copy button.

**Running time** counts from the newest typed prompt: Claude Code's last real `user` record, Codex's last `user_message` / `task_started` (`turnStartedAt` in each summary). A session in progress shows "已运行 3 分 20 秒", ticking every second in its own leaf component; a finished one shows "用时 …" up to its last write. When a long turn pushes the prompt out of the 256 KiB tail read, the start found earlier is kept; if it was never seen, no time is shown.

**Sessions that never say they ended.** A session quit mid-turn is listed as finished when its SessionStart record says so (SessionEnd ran, or the recorded process is gone). A Claude Code session the hooks did not record falls back on Claude Code's own registry (`~/.claude/sessions/<pid>.json`): once its file has been quiet for 30 seconds and its id is not among the live registered processes, it counts as finished. Sessions closed in the VS Code extensions often skip SessionEnd (Codex runs it only after the conversation has been idle for 30 minutes), so the Agent page also lets the user archive a row by hand: a grey archive button right of the provider icon shows while the cursor is on the row; the row slides out and folds away, and a "已归档 · 撤销" pill floats at the list's bottom left for 5 seconds (undo unfolds the row back). Archiving only hides the session (`fuyu-agent-hidden-sessions` in localStorage), from the list, the running count and the collapsed island; nothing is deleted, and a removed session that writes to its file again comes back.

**Waiting on you, looked at.** A session waiting on the user (an approval, a question, a turn that ended asking) or failed stops asking once the user has looked at it, the same way as below: it leaves the session ring's count, its dot goes grey and no reminder follows, while its row still says what it waits for (roadmap B15, docs/architecture/agent/session-states.md).

**Finished but not looked at.** A session whose turn completed or failed stays bright on the Agent page (title at full brightness, glowing dot) until the user clicks it there or its window comes to the front. While any session waits to be seen, the island asks `agent_sessions_in_front` every two seconds (focus.rs): a session counts as in front when the foreground window belongs to its process or one of its ancestors (the terminal or editor it runs in), found as in "Switching to a Session's Window" below; Explorer and other shell hosts never count, and a session with no known process never does. Turns are told apart by their prompt time, so the next turn of a session is unseen again. The state is kept in memory only: sessions that finished before the island started count as seen.

**Permission mode and subagents** (`session_mode.rs`, `permissionMode` and `subagents` in each summary). Claude Code writes `permissionMode` on each typed prompt (`bypassPermissions`, `auto`, `acceptEdits`, `plan`, `default`); the newest one in the tail is used, and the one found earlier is kept when a long turn pushes the prompt out. Codex's `turn_context` gives `approval_policy` and `sandbox_policy`: `never` with `danger-full-access` counts as bypass, `never` otherwise as auto. A session in progress gets a badge for any mode but the default ("跳过确认" in orange, "自动", "自动改文件", "计划"). Subagents are the `Agent` (formerly `Task`) calls of the current turn with no `tool_result` yet, shown as "2 个子 Agent" while the turn runs; a subagent started in the background answers at once, so it is not counted. Compacting the context is not in the transcript until it is done, so it is not shown; it needs the `PreCompact` / `PostCompact` hooks.

## Switching to a Session's Window

Clicking a session on the Agent page calls `focus_agent_window` (`provider`, `cwd`, `title`, and the optional `sessionId`). It tries, in order:

0. **The session's SessionStart record** (above): its process if it still runs with the recorded start time, and its Orca tab. Works for Claude Code and Codex.
1. **What was seen of the session before** (`agent-sessions-seen.json` in the app data folder, `session_memory.rs`). Every time the session list is read, each running Claude Code session not seen yet is recorded with its process id and start time, its host program and its Orca terminal, and kept for two days. `/clear` and `/resume` give a session a new id while its process and tab carry on, and an ended session leaves Claude Code's registry, so this is how such a session still finds its window: the remembered process is followed if it still runs with the same start time, else the remembered program's window is preferred.
2. **The session's own process, from Claude Code's registry.** Claude Code records each running session in `~/.claude/sessions/<pid>.json` (`pid`, `sessionId`, `procStart`). The recorded start time must match the live process, so a reused process id is ignored. From that process the island walks up the parent chain (`claude` → `pwsh` → terminal or editor) and focuses the nearest ancestor's window, skipping Explorer and other shell hosts. When that process owns several windows (an editor with several folders open), the folder or title picks one. This works in any terminal or editor, including ones whose window title says nothing about the session.
3. **Orca's window**, when the session's Orca terminal is known (below) but its process is gone.
4. **Orca's list**, when no process is known and Orca is open: `orca terminal list --json`, using a tab only when exactly one live tab of that agent has the session's title (Orca shows the title Claude Code sets; a title the island cut short matches the start of the tab title), or, for Codex, when it is the only Codex tab in the session's folder.
When a session's parent chain breaks before its terminal (Git Bash's fork and exec, as when Happy starts the session, leaves a parent that has already exited), its host comes from the environment it inherited (`session_host.rs`): `TERM_PROGRAM` names the innermost terminal (`WezTerm` with `WEZTERM_EXECUTABLE`, `vscode` with `VSCODE_GIT_ASKPASS_NODE`, `ghostty`, `Apple_Terminal`, `iTerm.app`, `mintty` for Git Bash), else `WT_SESSION` means Windows Terminal. That host gives the session its icon and is the program preferred in step 1. On macOS, a session running inside `tmux` (`TMUX` in its environment or `tmux` in its parent chain, `agent_status/tmux.rs`, A12) resolves its pane and attached `tmux` client through `tmux list-panes` / `list-clients`, appends the client's ancestor chain so the outer terminal (Alacritty, Ghostty, iTerm2, Terminal, WezTerm, VS Code) is found, and runs `tmux select-window` / `select-pane` after focusing.
5. **Title and folder matching**: editors whose title names the folder (markers such as "●", "(Workspace)", "[Administrator]" and the "[SSH: host]" of a remote window are ignored, and a folder above the session's, such as the repository of a worktree, also counts; VS Code, Cursor, Windsurf, VSCodium, TRAE, TRAE CN, Kiro, Zed, JetBrains IDEs and Antigravity IDE are recognized), terminals whose title is the session title, then the Codex app. On macOS, when Accessibility trust is already granted (`macos/accessibility.rs`, A14), the island reads `AXWindows` and `AXTitle` on candidate processes (150 ms messaging timeout), picks the matching window with the same scoring, unminimizes and raises it (`AXRaise`, logged as `ax-window=raised`), and activates its main window; without Accessibility trust it never prompts and activates the whole app as before.

**macOS terminals and WezTerm** (A12). After activating Terminal, iTerm2 or Ghostty (1.3+), the island runs AppleScript (`macos/terminal_tabs.rs`) against the session's tty (or the attached `tmux` client's tty) to select the tab and, in iTerm2 and Ghostty, focus the exact split pane (`mac-tab=selected` or `mac-tab=none`). WezTerm (`wezterm.rs`) runs the `wezterm` CLI beside `wezterm-gui` (`wezterm.exe` on Windows, `WezTerm.app/Contents/MacOS/wezterm` on macOS) to match the pane by `tty_name` first and then by the session title (`wezterm-tab=selected` or `wezterm-tab=none`).

**Window-only fallback notice** (A12). Desktop agent apps without a session-level deep link (Antigravity, Antigravity IDE, Claude desktop's Code tab, Codex desktop, DeepSeek Harness, OpenCode desktop, native TRAE sessions) and terminals whose tab could not be matched still bring the host window forward and return `true`, and also emit `agent-focus-window-only` (`{ provider, sessionId, app, name }`) to the main window so the clicked row shows a 3-second inline notice telling the user to pick the session inside the app; known desktop-only hosts also show a muted note in the row's hover card.

**Orca** runs many terminals in one window titled "Orca". After its window comes to the front, the island also runs `orca terminal switch --terminal <handle>` with the CLI shipped next to Orca (`<Orca.exe folder>\resources\bin\orca.exe`). The CLI is started without a console and not waited for, because it takes a few seconds to reach Orca. The handle comes from the session record above. Installs from before it ran `fuyu-agent-running.cmd claudeCode session` from SessionStart instead, which saved the hook input as `agent-terminals/<handle>.json` inside Orca; those files are still read (only `term_<hex and ->` names, deleted after 7 days). The handle is looked up in this order: (1) for a **running** Claude Code session, its own process's `ORCA_TERMINAL_HANDLE`, read from the process environment (`win32/process_env.rs`; Windows has no API for another process's environment, so it reads the PEB's process parameters, and anything that does not read back cleanly is ignored). This needs no hook and finds sessions opened before the hook was installed; (2) the session record, then the older `agent-terminals` record, which still cover sessions that have ended while their tab stays open; (3) for **Codex**, which has neither, `orca terminal list --json` (about a second; given up after 6 s): only when exactly one live terminal runs Codex in the session's folder is it used, so the island never guesses between several. Split panes in one Orca tab may share the tab: `terminal switch` brings the tab forward.
**Windows Terminal** keeps every tab of a window in one window, and has no command to switch to a tab by session ([microsoft/terminal#19783](https://github.com/microsoft/terminal/issues/19783)). After a Windows Terminal window comes to the front, the island reads the names of its tabs through UI Automation (`win32/uia_tabs.rs`, each call given up after 1 s) and selects the tab whose title is the session title, the title Claude Code sets, with the glyph in front ignored. A title the island cut short matches a tab title that starts with it. Only a tab that alone carries the title is selected, so the island never guesses between two tabs with the same title. When the tab is in another window of the same Windows Terminal process, that window is brought forward instead. The log notes `wt-tab=selected` or `wt-tab=none`; with `none` only the window is brought forward. Codex does not set the tab title, so its tabs are matched only when their title happens to be the session title.

**VS Code** and editors built on it (Cursor, Windsurf, VSCodium, Trae, Kiro) have no way to select one of their terminals from outside. With the **Fuyu extension** (`tixxin.fuyu`, source in `packages/vscode-extension/`) installed in that editor, after the editor window comes to the front the island opens `<scheme>://tixxin.fuyu/focus?pids=<session process chain>&title=<session title>` (`vscode`, `vscode-insiders`, `cursor`, `windsurf`, `vscodium`, `trae`, `kiro`). The editor hands the link to the window used last, which is the one just brought forward, and the extension shows the terminal whose shell is one of those processes, or else the only terminal named like the session; it does nothing when none matches. The island first looks for a `tixxin.fuyu-<version>` folder in the editor's extensions folder (`~/.vscode/extensions`, `~/.cursor/extensions`, ...; ignoring ones listed in `.obsolete`), since opening the link without the extension would make the editor offer to install it. It also skips the link when Windows kept the window behind. The log notes `editor-terminal=sent`, `no-extension` or `failed`.

The extension is on the VS Code Marketplace as `TixXin.fuyu` since 0.2.0 (published 2026-11-10 by uploading the .vsix on the publisher's management page; the publisher id is `TixXin`, so `package.json` says so in that case). It is not on Open VSX, which Cursor, Windsurf and VSCodium search. Either way the island installs it itself (task A9, `editor_extension.rs`). Its files are compiled into the island, which builds the `.vsix` when asked and runs the editor's command line with `--install-extension <vsix> --force`. The command line (`code.cmd`, `cursor.cmd`, ...) is looked for in the `bin` folder next to the running editor, then on `PATH`, then under `%LOCALAPPDATA%\Programs` and Program Files; afterwards the island checks the extensions folder again. Editors already open need Reload Window before the extension takes effect. There are two ways in:

- **Settings → AI Agent → Connection → Editor extension** lists the editors found (an extensions folder or a command line exists), each "Installed" or with an Install button (`get_editor_extension_states`, `install_editor_extension`).
- **After a click** that lands in an editor without the extension (`no-extension`), the island sends `agent-editor-extension-missing` and the Agent page floats a pill at its bottom: Install / Don't ask again. It shows once per editor while the island runs, and never again for an editor dismissed (`fuyu-agent-editor-extension-dismissed`).

What gets installed is the extension as it is in `packages/vscode-extension/` (`tixxin.fuyu`; the .vsix manifest takes its name, publisher, version and description from `package.json`). An editor that still has the extension from before the rename counts as having it, since the island links to that one too ([rename compatibility](../architecture/contracts.md#改名兼容d17)).

## Claude Code Usage from the Status Line

Install/Repair also takes over Claude Code's `statusLine.command` in `~/.claude/settings.json` (B91). Claude Code passes the official `rate_limits` (5-hour and 7-day `used_percentage` and `resets_at`) to the status line command on stdin after every reply, so `fuyu-claude-statusline.ps1` (`.sh` on macOS and Linux) saves that input to `claude-statusline.json` in the app data folder and then hands the same input to the user's own status line command, printing its output unchanged. The original command is kept in `claude-statusline-next.txt`; Remove hooks puts it back (or removes `statusLine` when there was none). On Windows the original command runs through Git Bash when it can be found (`CLAUDE_CODE_GIT_BASH_PATH`, then `EXEPATH`, then the nearest `bin\bash.exe` above `git.exe`, which sits in `cmd\` from cmd and PowerShell but in `ucrt64\bin\` or `mingw64\bin\` inside Git Bash, B95), otherwise `cmd /c`.

Reading Claude's usage picks the newest of this file, the claude-hud snapshot and the `cachedUsageUtilization` reading Claude Code itself keeps in `~/.claude.json`. When all are missing, more than 30 minutes old or past their reset time, the island checks once, at most every 15 minutes: it runs this computer's Claude Code in the background (`claude` on the PATH, or the copy bundled with the Claude desktop app) with `-p --input-format stream-json` and hooks disabled, and sends it a `get_usage` control request, so Claude Code reads and renews its own login and the island never touches the Keychain. This is what keeps usage current for people who only use the desktop app, which has no status line. Only when no Claude Code answers does it ask Anthropic's OAuth usage endpoint, read-only with the token in `~/.claude/.credentials.json` and never refreshing it. Usage that is past its reset time shows as a grey "Expired · n days ago" chip instead of vanishing.

The status line counts towards the "hooks out of date" check only until it has been installed once: installing writes `claude-statusline-installed` to the app data folder, and without that file (and with a `statusLine.command` that is not ours) the Claude Code hooks report out of date, so automatic hook updates install it for existing users. After that, another tool taking `statusLine` over is left alone so the two do not fight; it is only hooked up again on Install/Repair. When Claude's usage has expired, a Fix button next to the grey chip on the agent page reinstalls the Claude Code hooks directly. Claude Code only runs the status line in a terminal, and some versions and plans leave `rate_limits` out ([research](/docs/research/claude-code-usage-sources.md)), which is why the API fallback stays.

## Spend Estimate and Budgets (B100.5)

**Settings → AI Agent → Usage → Spend estimate and budget** shows what the Claude Code and Codex use on this computer would cost at API prices, and the usage hover card on the agent page adds "Estimated spend: 5-hour · today · this week" under Claude Code and Codex. It is worked out the way [ccusage](https://github.com/ryoppippi/ccusage) does it:

- Claude Code: every line of `~/.claude/projects/**/*.jsonl` (or each folder in `CLAUDE_CONFIG_DIR`, and `~/.config/claude/projects`) with `message.usage`, counted once per `message.id` + `requestId`. Input, output, 5-minute cache writes, 1-hour cache writes (`cache_creation.ephemeral_1h_input_tokens`) and cache reads each get their own price; a logged `costUSD` is used as is; fast mode multiplies by the model's `fast` factor.
- Codex: the `token_count` events in `~/.codex/sessions/**` (`.jsonl`, and `.jsonl.zst` once Codex compresses a closed session), using `last_token_usage` or the change in `total_token_usage`, skipping repeats; cached input is priced as a cache read, the model comes from the latest `turn_context`.
- The 5-hour figure is ccusage's active block: it starts at the hour of the first message after a gap of more than five hours and lasts five hours. Today starts at local midnight, the week on Monday.
- Prices: a copy of the Claude and GPT entries of LiteLLM's price list ships with the app (`src-tauri/src/agent_status/cost/prices.json`, refreshed with `node scripts/agent-prices.mjs`); once a day the island downloads the current list through the app's proxy setting and keeps it as `agent-prices.json` in the data folder. Models without a price are listed under the figure instead of being counted as free.
- Files are read once and then only from where the last read stopped, so the 30-second refresh costs milliseconds. The very first read after start goes through a week of logs (about 1 GB on a heavy user's Mac took 12–30 s in a debug build) in the background.

Daily and weekly budgets (whole dollars, 0 = off, both off by default) pop up the usage alert with the quota-low sound once when Claude Code and Codex together go over, again on a new day or week or after the budget is raised.

The same settings page takes an **OpenRouter** API key and a **New API** address and token. The balance (OpenRouter `/api/v1/credits`, or the key's `limit_remaining` when the key cannot read credits; New API `hard_limit_usd` minus `total_usage` from `/v1/dashboard/billing/*`) then shows next to the other credits at the top of the agent page. Keys are kept in the system credential store under `com.tixxin.fuyu.relay-balance` and never sent back to the page.

Checked against ccusage 20.1.2 on 2026-12-01 (macOS): the seven closed days 2026-11-24 to 11-30 matched to the cent for Claude Code ($78.80, $108.78, $119.62, $88.26, $92.90, $22.62, $88.34), the active block started at the same hour, and Codex matched for every day it was used in November (for example $28.09 vs $28.0867 on 11-02, $0.21 vs $0.2059 on 11-22).

## Unpushed Commits, PR and CI (B100.6)

Once a local session is no longer running, its card on the agent page gets a small row under it when the session's folder is a git repository with something to act on:

- **N commits not pushed**: commits on the current branch that are not on its upstream yet (or on no remote branch at all when the branch has no upstream).
- **Open PR**: on a branch other than the remote's default branch, with commits ahead of the default branch and no open PR. It never creates the PR for you: when the branch is pushed it runs `gh pr create --web`, which opens GitHub's form in the browser; when there are still unpushed commits it copies `git push -u <remote> <branch>` and says so on the row instead of pushing.
- **#N · View CI · status**: the branch has an open PR (`gh pr view`); the status rolls up its checks into running, passed, failed or no checks (any failure wins), and the button opens the PR's checks page.

On the default branch only the unpushed count shows. Nothing shows, and nothing is reported as an error, when `gh` or `git` is not installed (looked up on `PATH`, then Homebrew / `/usr/local/bin`, or `Program Files\Git\cmd`, `Program Files\GitHub CLI` and Scoop shims on Windows; on a Mac `/usr/bin/git` is only used when the Command Line Tools or Xcode are installed, so the island never triggers their install prompt), when the folder is not a repository, has no remote, sits on a detached HEAD, or `gh` fails for any reason other than "no pull requests found" (for example not logged in). Running sessions, SSH remote sessions and child sessions are skipped.

Throttling: the page asks only for finished sessions and passes the session's last activity time. The native side (`agent_status/git_state.rs`, command `get_agent_session_git_state`) keeps one answer per folder for 60 seconds, reuses it while it is newer than that activity, never queries a folder twice within 5 seconds and runs one query at a time. `gh` is only called when the branch has an upstream and is not the default branch. While a row is shown it refreshes every 5 minutes, every minute while CI is running, and stops while the page is hidden. One query is about six short `git` calls plus at most one `gh pr view`; on a 2026 MacBook that is about 0.1 s of CPU for git and 0.1 s for gh (mostly waiting on the network).

## Reply Status Marker

**Settings → AI Agent → reply status marker** asks each agent to end every reply with one character (`↩` your turn, `⋯` waiting on a background task, `✓` done), so the Agent page can tell what a finished session waits for. The island appends a marked section to the end of each agent's global prompt file, and only where that agent's folder already exists; which file each agent gets, here and on SSH remote computers, is in [harnesses.md → 回复标记写哪个文件](../architecture/agent/harnesses.md#回复标记写哪个文件). TRAE and Cursor get none.

The rest of each file is kept. A file that is a symlink is written through to its target; when several agents point at the same file it gets one section; a dangling link is reported as an error on the settings page and left alone. Switching the marker off removes the section. Switching it on or off, and **安装/修复**, delete the rules file earlier versions wrote (`~/.claude/rules/fuyu-reply-marker.md`). Windows needs Developer Mode to create symlinks; following one has not been tested there.

## Sessions on Other Computers

### Read over SSH (no setup on the server)

Settings → AI Agent → **Remote computers** lists the `Host` aliases in `~/.ssh/config`, and computers added on that page by address (user, host, port; kept in `agent-remote-hosts.json`, never in `~/.ssh/config`, and reached as `ssh -p <port> <user>@<host>`). For each one switched on, the island keeps one `ssh -F <island config> -o BatchMode=yes <alias> sh -s` open (the config is below; without it, `ssh -o BatchMode=yes -o ClearAllForwardings=yes <alias> sh -s`): the script is sent once, prints `FUYU_READY`, and then answers a request about every 3 seconds while sessions are listed (a request costs a few hundred milliseconds instead of a new login; a broken connection is opened again, after a minute when it failed). Each request reads that computer's Claude Code transcripts and Codex rollouts of the session window: for each file the first 40 lines (first prompt, starting folder, Codex's session meta) and the last 256 KiB, the same parts the local scan reads; unchanged files are only named, and a file whose head the island has gets only its tail. They go into `%APPDATA%\com.tixxin.fuyu\remote-sessions\<alias>\`, laid out like a home folder with the remote modification times, and the local scan reads that folder, so titles, models, effort and states work as for local sessions. `BatchMode` means key login only: a host that would ask for a password fails at once (its error shows on the settings row). The island config, `%APPDATA%\com.tixxin.fuyu\ssh\<alias>.conf`, is written from `ssh -G <alias>` each time a connection opens: every option the host resolves to except its own tunnels (`LocalForward`, `RemoteForward`, `DynamicForward`), control sockets, agent and X11 forwarding and the like, a `ProxyJump` turned into the `ProxyCommand` it means, and one `RemoteForward 127.0.0.1:0 127.0.0.1:<endpoint port>` with `ExitOnForwardFailure no`: port 0 lets the server's sshd pick a free port, so the forward never collides with another user's on a shared server, and ssh says which (`Allocated port N`, hence `LogLevel INFO`). The island passes that port and the host's approval token to the script, which keeps `<port there> <endpoint port> <node name> <token>` in `~/.fuyu/approval-port` while it runs and deletes it when the connection ends. The script runs with `umask 077`, so that file (and the saved notifications) only you can read; the approval hooks take the token from it, so it is never written into `~/.claude/settings.json`, which other users of a shared server may be able to read. Your `~/.ssh/config` is only read. When the endpoint is not running, the config cannot be made, or connecting through it fails, the connection is opened without it, with `ClearAllForwardings`, so the sessions still come and the settings row says why approvals do not. The same run lists the ids in the server's `~/.claude/sessions` whose process is alive (`kill -0`; entries of other machines sharing the home, told by `pidDomain` and `/etc/machine-id`, count as alive), so a Claude Code session quit there is told as for a local one: no longer running, and left out under **Hide sessions that have quit**. The server needs only `sh`, `find`, GNU `stat`, `head`, `tail`, `sed`, `grep` and `dd`. Without hooks there, a remote session never shows as waiting on you, and a Codex session quit mid-turn shows as running until it turns stale.

The same request also brings back DeepSeek Harness checkpoints and the inputs saved by Antigravity CLI's remote hooks (see [DeepSeek Harness](#deepseek-harness) and [Antigravity](#antigravity)). Unlike transcripts, these are whole JSON files: each is fetched in full, up to 512 KB, and a larger one is skipped. WorkBuddy has only a desktop app, so it has no remote sessions. opencode keeps its sessions in sqlite (`${XDG_DATA_HOME:-~/.local/share}/opencode/opencode.db`, or `$OPENCODE_DB`). When that database changes size or time, the remote script uses `sqlite3` (or Python's `sqlite3` module when the command is missing) to copy the sessions in the time window into `~/.fuyu/opencode-recent.db`: the session rows, each session's last 40 messages plus its first prompt, their text and tool parts without tool output or metadata, and the 1.x todos. That small database is fetched whole like a checkpoint (up to 512 KB) and read with the same code as a local one (`opencode_remote.rs`). With neither tool on the remote, opencode sessions are not listed. The remote service state is unknown, so remote sessions are never marked as exited because the service stopped. There is no plugin, approval or reply marker on the remote side for opencode.

**Install/repair** and the **reply status marker** also act on every computer switched on here (`remote_setup.rs`): the island reads the file over the same SSH, changes it as it changes the local one, and writes it back through a full temporary copy and `cat`, so a dropped connection never cuts the file short. A file that is a symlink is not written, here or there (the link would be cut, or a file kept elsewhere, such as an instructions repository, changed); the result says so, and that file is yours to change. The reply marker is the exception to the symlink rule: on a remote computer it goes into each agent's global prompt file as it does locally (see [Reply Status Marker](#reply-status-marker); B35): Claude Code, Codex, Antigravity CLI and DSH, with the paths in [harnesses.md → 回复标记写哪个文件](../architecture/agent/harnesses.md#回复标记写哪个文件). One SSH call lists these files and brings their text back. A link is resolved with `readlink -f` and its target written, each target once; a dangling link is left alone and reported under that computer; a missing file is created when its folder exists, and a missing folder is skipped. Environment variables count only when ssh's non-interactive shell sees them. Switching it on or off deletes the rules file earlier versions wrote there (`~/.claude/rules/fuyu-reply-marker.md`, or its name from before the rename). Remote Install/repair brings the section up to date, and deletes the old file, only on a computer that already has the marker (a section in a prompt file, or the old rules file); one that never had it is left alone. opencode sessions are not read remotely yet, so its file is not written there. Remote Install/repair also writes Antigravity CLI's hooks when the server has `~/.gemini/antigravity-cli` (see [Antigravity](#antigravity)). The remote `~/.claude/settings.json` gets only `PermissionRequest`, the waiting `Notification`, `PreCompact` and `PostCompact` hooks (Claude Code only), each saving its input as one file in `~/.fuyu/agent-notifications/`, as the local hook script does in `%APPDATA%\com.tixxin.fuyu\agent-notifications\`; the fetch above brings the folder along and drops files older than a day, and the newest file of each session decides, so two sessions waiting at once both show as waiting, and a compacting remote session shows so. The settings page lists each computer's result under the card.

**Approvals from a remote computer.** While the approval endpoint runs, Install/repair also writes approval hooks into each remote `~/.claude/settings.json`: `PermissionRequest`, `PreToolUse` for `AskUserQuestion`, and the activity events, as the local install has them, but as commands that read the port file and run `curl -s --noproxy '*' -H "Host: 127.0.0.1:<endpoint port>" … --data-binary @- http://127.0.0.1:<port there>/…`, rather than HTTP hooks, because Claude Code sends HTTP hooks through `http_proxy`, which on a server often leads back out to this computer's proxy with the token and the tool input. Each carries `X-Fuyu-Remote: <alias>` and a token of its own for that computer (a hash of the island's token and the alias), so a token copied from one server is good only for requests claiming that server. The request goes through the reverse forward of the session connection above to the island, which shows the card with the computer's name before the project; **Terminal** on such a card looks for a window by folder and title only. The fallback is the terminal: with no port file (no connection), one written on another node (a home shared by login nodes; the forward listens on one), a refused connection or the island gone, the command exits 1 without output (never 2, which would deny) and Claude Code asks there, as it also does while the card waits. Run Install/repair once after updating from a version without these hooks.

On a shared server, another user can listen on a loopback port but cannot write your home, so the hooks only post to the port your own connection got. What is left: should the script be killed outright (`kill -9`) its port file stays behind, and until the next connection writes a new one, a user who then took that port would get the hooks' requests. If the server refuses the forward, the settings row says approvals from that computer cannot reach the cards.

### Reported by the server

Claude Code or Codex running on another computer (an SSH server, a dev container, VS Code Remote) writes its session files and runs its hooks there, so the island cannot see it, and `127.0.0.1` in a hook there means that computer. Such a session can still be listed: a hook there reports it over the local API (below), through an SSH tunnel back to this computer, or a plugin reports it with `agentStatus.report`. A report that names the machine (`host`) and the agent (`agent`: `claudeCode` or `codex`) is listed on the Agent page with the local sessions, the machine's name in place of the program; clicking it says where it runs instead of looking for a window. Other reports only light the island, as before. Reports are kept in memory (gone after a restart), at most 16 sources at once.

1. Turn on the built-in **Local API** plugin and its "allow changes" switch. `%APPDATA%\com.tixxin.fuyu\local-api.json` has the `port` (usually 39271) and the `token`.
2. Forward that port, unchanged, from the server back to this computer. The local API only answers requests addressed to `127.0.0.1:<its port>`, so the port number must be the same on both ends. In `~/.ssh/config` on this computer:

   ```
   Host dev-box
     RemoteForward 39271 127.0.0.1:39271
   ```

3. On the server, save this as `~/.local/bin/fuyu-remote-hook.sh` and make it executable. It needs `curl` and `python3`, gives up after a second and always exits 0, so a closed tunnel never holds the session up. A script set up before the rename under its old names keeps working ([rename compatibility](../architecture/contracts.md#改名兼容d17)); the names are only what this example uses.

   ```sh
   #!/bin/sh
   # fuyu-remote-hook.sh <running|waiting|completed|end> [claudeCode|codex]
   # Reports this session to Fuyu through the SSH tunnel. Needs FUYU_TOKEN.
   phase="$1"; agent="${2:-claudeCode}"; port="${FUYU_PORT:-39271}"
   input=$(cat)
   source=$(printf '%s' "$input" | python3 -c 'import json,sys; print("r-" + json.load(sys.stdin).get("session_id", "x")[:24].lower())') || exit 0
   url="http://127.0.0.1:$port/v1/agent-status/$source"
   if [ "$phase" = end ]; then
     curl -s -m 1 -X DELETE -H "Authorization: Bearer $FUYU_TOKEN" "$url" >/dev/null 2>&1
     exit 0
   fi
   body=$(printf '%s' "$input" | PHASE="$phase" AGENT="$agent" HOST_NAME="$(hostname)" python3 -c '
   import json, os, sys
   hook = json.load(sys.stdin)
   report = {"phase": os.environ["PHASE"], "agent": os.environ["AGENT"], "host": os.environ["HOST_NAME"][:64],
             "name": "Codex" if os.environ["AGENT"] == "codex" else "Claude Code"}
   if hook.get("cwd"): report["cwd"] = hook["cwd"][:260]
   if hook.get("prompt"): report["title"] = " ".join(hook["prompt"].split())[:120]
   print(json.dumps(report))') || exit 0
   curl -s -m 1 -X PUT -H "Authorization: Bearer $FUYU_TOKEN" -H "Content-Type: application/json" \
     --data "$body" "$url" >/dev/null 2>&1
   exit 0
   ```

4. Set `FUYU_TOKEN` on the server (for example in `~/.profile`) and add the hooks to `~/.claude/settings.json` there. Fields left out of a report keep their last value, so the title from the prompt stays after the turn ends.

   ```json
   {
     "hooks": {
       "UserPromptSubmit": [{ "hooks": [{ "type": "command", "command": "~/.local/bin/fuyu-remote-hook.sh running" }] }],
       "Notification": [{ "hooks": [{ "type": "command", "command": "~/.local/bin/fuyu-remote-hook.sh waiting" }] }],
       "Stop": [{ "hooks": [{ "type": "command", "command": "~/.local/bin/fuyu-remote-hook.sh completed" }] }],
       "SessionEnd": [{ "hooks": [{ "type": "command", "command": "~/.local/bin/fuyu-remote-hook.sh end" }] }]
     }
   }
   ```

   Codex takes the same script with `codex` as the second argument, on its `UserPromptSubmit`, `PermissionRequest` (waiting), `Stop` and `SessionEnd` hooks.

Without the tunnel the requests fail at once and nothing else changes. A remote session that never sends `end` can be removed from the Agent page by hand like any other.

## WorkBuddy

WorkBuddy (Tencent's desktop agent) is listed on the Agent page with its own icon (task B23.2, issue #155). The Chinese edition and WorkBuddy AI are both read and shown as one agent (B49). Only the session format has been checked against real files; the hooks have not been run with WorkBuddy yet (#179). Details: [harnesses.md → WorkBuddy](../architecture/agent/harnesses.md#workbuddyb232b37b49).

- **Hooks**: **安装/修复** adds Fuyu's hooks to each edition that is installed. WorkBuddy reads them only at start, so quit it completely and reopen it after installing. It then has its own status light row, shows when a session waits on you, and with approvals on its permission prompts can be allowed or denied on the island (with approvals off the prompt stays in WorkBuddy).
- **Clicking a session** opens that conversation in WorkBuddy, starting it or bringing back a closed window if needed. Without a session file it brings up the WorkBuddy window; when WorkBuddy is not running, or is hidden in the tray and cannot be woken, the row says so. Tried with WorkBuddy AI on a Mac; Windows and the Chinese edition are not tried (A19).
- **Usage** (B25, B75): switching **WorkBuddy** on under **Settings → AI Agent → Usage rings** (off by default) adds today's, 7-day and total credits and your plan to the usage hover card, without a ring. Remaining credits are only visible inside the signed-in WorkBuddy app.
- Not done: SSH (WorkBuddy has only a desktop app).

## Antigravity

Google Antigravity (the IDE, the 2.0 desktop app and the `agy` CLI) is listed on the Agent page with its own icon (task B23.3, issue #155). Its hooks have fired with the `agy` CLI on Windows, and the 2.32.1 App was tried with the island on a Mac (B67); the IDE and approvals were never part of it (#179). Details: [harnesses.md → Antigravity](../architecture/agent/harnesses.md#antigravityb233a10).

- **Hooks**: **安装/修复** adds a `fuyu` group to `~/.gemini/config/hooks.json` when Antigravity is installed, keeping other groups. Conversations then light the island and have their own status light row, with title, model and current tool. Sessions start showing only after the hooks are installed.
- **No approving on the island, no waiting on you**: Antigravity has no hook for permission prompts. The only blocking hook would also stop read-only commands and `TURBO` sessions, so island approvals were removed on 2026-11-24; approve in Antigravity. Upgrading removes the old entry.
- **Over SSH** (Antigravity CLI only): remote **安装/修复** adds the same hooks on a server that has `~/.gemini/antigravity-cli`; remote sessions show running and done on the Agent page. Not yet run on a server (#179).
- **Clicking a session**: in the 2.0 desktop app it switches to that conversation (on a Mac this needs Accessibility; without it, or when the conversation is not found, only the window comes forward with a notice). IDE sessions bring up the IDE window for the session's folder; CLI sessions look for the terminal.
- **Usage** (B25, #170): switching **Antigravity** on under **Settings → AI Agent → Usage rings** (off by default) adds a 5-hour / 7-day ring for Gemini models and lists the Claude / GPT windows in the hover card. The endpoints are undocumented, so when they change the card says **接口失效 / Endpoint changed** instead of `0%`.
- Not done: telling whether a session has quit.

## DeepSeek Harness

DeepSeek Harness (DSH) sessions are listed on the Agent page with DeepSeek's icon (task B24, issue #155). None of this has been run with DSH yet (#179). Details: [harnesses.md → DeepSeek Harness](../architecture/agent/harnesses.md#deepseek-harnessb24b721).

- **Folders**: the island finds the official app's, DSH NEXT's, DSH Desktop's, DSH Desktop Beta's and dshed's folders by itself, including a folder picked inside the app. `DSH_HOME` and `DSH_DESKTOP_NEXT_HOME` are read only when the island starts: after setting them, restart the island.
- **Plugin**: **安装/修复** generates a Fuyu plugin for DSH and mounts it through `<DSH home>/cordis.patch.yml`. If that file already has rules of your own, it is left alone and the settings page shows the three `- insert:` lines to add yourself (or run `dsh plugin --profile <name> add <fuyu-home>/dsh-plugin`).
- **With the plugin mounted** the island lights up live and DSH has a status light row. When DSH asks for approval, the card shows the command or file and DSH's reason: **Allow** allows once, **Deny** rejects, and **Terminal**, a 2-minute timeout or approvals off hand it back to DSH's own dialog. Cancelling the turn in DSH closes the card.
- **Without the plugin** only the session list shows state (waiting on an open question, running, done), a little behind the app.
- **Over SSH**: sessions in the server's `~/.dsh`, `~/.dsh-beta` and `$DSH_HOME` are listed with the same states, without hooks or approvals. `$DSH_HOME` counts only when ssh's non-interactive shell sees it (set near the top of `~/.bashrc` or in `~/.ssh/environment`). Not yet run on a server (#179).
- **Clicking a session** brings up the running DSH desktop window; it cannot open a specific conversation.
- **Usage** (B25, #170): switching **DeepSeek Harness** on under **Settings → AI Agent → Usage rings** (off by default) shows the wallet balance in the usage hover card, without a ring.

## opencode

opencode sessions are listed on the Agent page with opencode's icon (task B30, issue #349). The island only reads opencode's own database; nothing is installed except a plugin for opencode 1.x. opencode has no status light row: it only counts through the Agent page's sessions. None of this has been run against a real opencode with the island yet (#179). Details: [harnesses.md → opencode](../architecture/agent/harnesses.md#opencodeb30b34).

- **What shows**: title, model, folder, last prompt and reply, and running / done / failed. In 2.x, sessions show as ended once opencode's background service has stopped.
- **Waiting on you and approvals, 2.x**: while opencode's background service runs, a pending permission request shows the session as waiting on you, and with approvals on it also gets a card: allow once, or deny with your reason. There is no "always allow", because opencode would store it as a permanent rule for the project. A request answered in opencode first closes its card; a card nobody clicks closes after 2 minutes.
- **Waiting on you and approvals, 1.x**: **安装/修复** writes a plugin into opencode's config folder that does the same (allow once, always, or deny). opencode's own prompt still shows, and whoever answers first wins. An outdated plugin is not pointed out, since opencode has no status light row.
- **Answering questions, 1.x** (B100.7, since 2026-12-01): when opencode's `question` tool asks you something, the same plugin shows the session as waiting on you and, with approvals on, puts the question on the island's question card (the one Claude Code's `AskUserQuestion` uses). Your answer goes back to opencode through its own reply endpoint, so the question in opencode closes too; **去终端** leaves it to opencode's own prompt. Answering in opencode first closes the card. Run **安装/修复** once to get the new plugin. Tried against a stand-in island and opencode client only (#179).
- **Over SSH**: remote opencode sessions are listed when the server has `sqlite3` or Python 3; no plugin, approvals or reply marker there.
- **Clicking a session** brings up the OpenCode desktop window when it runs, otherwise looks for a terminal by folder and title. It cannot open a specific session.
- Not done: waiting and approvals for `opencode --standalone`, answering questions in 2.x, usage (only OpenCode Go subscriptions have quota windows), cc-connect.

## MiMo Code

Xiaomi's MiMo Code is a fork of opencode, so it works like opencode 1.x (task B54, issue #530): **安装/修复** installs the same plugin into MiMo's config folder, which gives waiting on you, approving on the island and, since 2026-12-01, answering its questions there (B100.7, assuming MiMo kept opencode's `question` tool). Like opencode it has no status light row. Not yet run with the island (#179). Folders, database and plugin: [harnesses.md → MiMo Code](../architecture/agent/harnesses.md#mimo-codeb54).

## Qoder, CodeBuddy Code and Qwen Code

These three CLIs copy Claude Code's hooks and session folders (B48). Each has its own icon, switch and status light row; **安装/修复** writes Fuyu's hooks into each one's `settings.json`, after which sessions light the island, show when they wait on you and can be approved on the island. Clicking a session looks for a terminal by folder and title. None has been run with the island yet (#179). Folders, session formats, events and approval routes: [harnesses.md → Claude Code 兼容的三家](../architecture/agent/harnesses.md#claude-code-兼容的三家b48).

**Agents that also run Claude Code's hooks** (Grok CLI and Copilot CLI, B56): the island tells their requests apart from Claude Code's and does not show them twice. Claude Code's status light still lights up when such an agent runs Claude Code's hooks; to avoid that, turn off Claude hooks in that agent (Grok: `[compat.claude] hooks = false` in `~/.grok/config.toml`).

## Grok CLI

xAI's Grok CLI is listed with its own icon (task B57, issue #544). **安装/修复** writes a hooks file of its own into `~/.grok/hooks/`, so sessions light the island and show when they wait on a permission prompt. There is no approving on the island: Grok's hooks can only block, never approve on the user's behalf. Checked with Grok 1.0.77 on macOS in headless mode; the interactive TUI, waiting and the reply marker are not yet checked (#179). Details: [harnesses.md → Grok CLI](../architecture/agent/harnesses.md#grok-clib57).

## GitHub Copilot CLI

Listed with its own icon (task B55, issue #542). **安装/修复** writes a hooks file of its own into `~/.copilot/hooks/`; sessions light the island, waiting on you comes from the hooks, and requests can be approved on the island. Not yet run with the island (#179). Details: [harnesses.md → GitHub Copilot CLI](../architecture/agent/harnesses.md#github-copilot-clib55).

## Droid

Factory's Droid is listed with its own icon (task B58, issue #546; island approvals in B72.2, issue #782). **安装/修复** adds Fuyu's hooks next to the user's own; reopen the Droid session afterwards. Commands and file edits can be allowed, denied or handed back to the terminal on the island; read-only tools are not stopped. Not yet run with the island (#179). Details: [harnesses.md → Droid](../architecture/agent/harnesses.md#droidb58b722).

## pi (pi-coding-agent / PiDeck)

`@earendil-works/pi-coding-agent` (CLI `pi` and the `PiDeck` / `PiCove` desktop app) is listed with its own icon (task B71, issue #745). **安装/修复** writes an extension into pi's folder that lights the island and records when a session quits. pi does not prompt on every tool call, so approving on the island is opt-in: set `FUYU_PI_APPROVAL=1` in pi's environment. Clicking a session focuses its terminal, or `PiDeck` / `PiCove` when running. Sessions on SSH remote computers are listed too. Not yet run with the island (#179). Details: [harnesses.md → pi](../architecture/agent/harnesses.md#pib71).

## TRAE and TRAE CN

TRAE IDE's international and Chinese editions are two agents with the same icon, each with its own hooks, status light row and switch (task B29, issue #312). TRAE's session database is encrypted, so sessions are pieced together from what the hooks save: a session shows up only after the hooks are installed. Neither has been run with the island yet (#179). Details: [harnesses.md → TRAE 和 TRAE CN](../architecture/agent/harnesses.md#trae-和-trae-cnb29b723).

- **Approving on the island**: commands, file edits and MCP tools can be allowed, denied or handed back to TRAE. When TRAE's tool is set to confirm manually, allowing on the island does not skip TRAE's own prompt; set TRAE to **Auto Run** so allowing on the island runs directly.
- **Two things to check in TRAE's settings**: if Hooks run "in the sandbox", the scripts may be unable to write to the island's data folder, so switch to running them locally; and if "import Claude Code hooks" is on, the hooks the island installed for Claude Code also run in TRAE and its sessions show up as Claude Code, so turn that switch off.
- Clicking a session brings up the TRAE or TRAE CN window. No reply marker (the path of TRAE's personal rules file is not documented).

## ZCode

Zhipu's ZCode (desktop app and `zcode` CLI) is listed with its own icon (task B53, issue #529). **安装/修复** writes Fuyu's hooks into ZCode's config and turns its hooks on; open a new session afterwards. Turning hooks off in ZCode's settings shows the hooks as needing repair. Requests can be approved on the island. Since 2026-12-01 (B100.7), questions ZCode asks with its `AskUserQuestion` tool show on the island's question card too, and the session shows as waiting on you meanwhile; your answer goes straight back to ZCode, and **去终端** leaves the question to ZCode's own prompt. Run **安装/修复** once and open a new ZCode session to get this; until then the hooks show as needing repair. Not yet run with the island (#179). Details: [harnesses.md → ZCode](../architecture/agent/harnesses.md#zcodeb53).

## Kimi Code

Moonshot's Kimi Code CLI (the TypeScript `kimi`) is listed with its own icon (task B52, issue #528). **安装/修复** appends a marked block of hooks to its `config.toml`; open a new session afterwards. If `hooks` is written as an inline array, or the file cannot be read, nothing is written and an error is shown. A session waiting on you shows as such, but it has to be answered in the terminal: Kimi's hooks cannot approve. The usage ring is the existing Kimi one (API key in settings). Not yet run with the island (#179). Details: [harnesses.md → Kimi Code](../architecture/agent/harnesses.md#kimi-codeb52).

## Cursor

The Cursor editor Agent (Composer) is listed with its own icon. **安装/修复** merges Fuyu's entries into `~/.cursor/hooks.json`, keeping other hooks; Cursor reloads it on save. Shell commands and MCP calls can be approved on the island; when the island is not listening, Cursor shows its own confirmation. There is no waiting event: a session counts as waiting only while an island approval is pending. Clicking a session opens it in Cursor's Agents window. The optional usage ring is off by default. No reply marker. Not yet tried end to end on the island (#179). Details: [harnesses.md → Cursor](../architecture/agent/harnesses.md#cursor编辑器-agent).

## Other Agents

Tools other than the agents above can report their status and sessions too, with no Fuyu release needed:

- **Hook scripts & `agent-status.json` (B71)**: `fuyu-agent-running` and `fuyu-agent-status` accept any valid third-party provider id (`[A-Za-z][A-Za-z0-9_-]{0,31}`), writing `agent-<id>-running.flag` and updating `<id>` in `agent-status.json` (with optional `name`, `title`, `cwd`, `sessionsDir`). Non-built-in entries in `agent-status.json` and `agent-<id>-running.flag` automatically join the snapshot's `others` list and drive the status light.
- **Third-party session directories (B71)**: configure `{ "id": "<provider>", "name": "<label>", "sessionsDir": "~/..." }` in `<fuyu-home>/agent-providers.json` (or `sessionsDir` on the provider's entry in `agent-status.json`), or drop `.jsonl` (Claude Code / pi / Droid format) or `.json` session files into `<fuyu-home>/agent-third-party/<provider>/`. They are listed on the Agent page with a robot icon and support window switching by folder and title.
- **Plugin & Local API**: from a plugin with the `agent-status:write` permission (`agentStatus.report`), or over the local API (`PUT /v1/agent-status/{source}`). See [local-api.md](local-api.md#ai-agent-状态) and [plugins/README.md](../plugins/README.md).

## Manual Smoke Test

After using the in-app installer, run these commands with the app-data scripts:

```powershell
$dir = Join-Path $env:APPDATA 'com.tixxin.fuyu'
& "$dir\fuyu-agent-running.cmd" codex
powershell -NoProfile -ExecutionPolicy Bypass -File "$dir\fuyu-agent-status.ps1" codex completed

& "$dir\fuyu-agent-running.cmd" claudeCode
powershell -NoProfile -ExecutionPolicy Bypass -File "$dir\fuyu-agent-status.ps1" claudeCode completed

powershell -NoProfile -ExecutionPolicy Bypass -File "$dir\fuyu-agent-status.ps1" claudeCode failed
```

Expected behavior:

- The island turns blue after the `fuyu-agent-running.cmd` command.
- The island returns green after the `fuyu-agent-status.ps1 ... completed` command.
- The island turns yellow after the `fuyu-agent-status.ps1 ... failed` command and returns green after clearing that status from the app.

## Notes For Manual Configuration

Manual configuration is usually unnecessary. Prefer the in-app installer because it uses the user's actual app-data path and handles Claude Code's Windows command behavior.

Fuyu writes every Claude Code hook as a single `command` string, without `args` (B83, #889). Claude Code reads `args` (its exec form) only from 2.1.139 on, and Cursor also runs the hooks in `~/.claude/settings.json` but keeps only `command`. With the old exec form both of them ran the bare program, so the activity hook became a bare `curl` that exited `2`, which Cursor reported as `Hook blocked with message: curl: try 'curl --help'`. The string works in every shell these hosts use:

- **macOS**: `[ -f '<script>' ] && exec /bin/sh '<script>' claudeCode … || exit 0`, run by `sh -c`.
- **Windows**: `powershell.exe -NoProfile -ExecutionPolicy Bypass -Command "if (Test-Path -LiteralPath '<script>') { & '<script>' claudeCode … }"` for every script, the `.cmd` running script included (B96). The path uses forward slashes and doubles any `'`; with no `$` or backtick in it, Git Bash, PowerShell (Cursor's runner) and `cmd.exe` all hand the string to PowerShell unchanged, stdin and arguments reach the script, and a missing script exits `0`. It costs about 140 ms more per running hook than calling the `.cmd` directly (measured under Git Bash). A path with `$` or a backtick falls back to the unguarded `-File` form. Hooks in the older unguarded form (`"C:/…/fuyu-agent-running.cmd" claudeCode`, `-File "<script>"`) are rewritten on startup.

The scripts exit `1`, never `2`, on bad arguments, and the `claudeCode` running, status and session scripts exit `0` at once when `CURSOR_VERSION` is set (Cursor sets it only for hooks it runs), so Cursor's sessions are not counted as Claude Code's; Cursor has its own hooks. On startup Fuyu looks for its hooks in the exec form in `~/.claude/settings.json` and, if any are there, rewrites the scripts and Claude Code's hooks as **安装/修复** would.
