# 门禁钩子

[开发与合入流程](../workflow.md) 的细则：会话第一次做某类操作前拦一次的钩子怎么判断、怎么加一行、怎么关。

`scripts/gate/gate.mjs` 是登记在 `.claude/settings.json` 的 PreToolUse 钩子（F42）。它照一张表（`scripts/gate/rules.mjs`），在会话第一次做某类操作前拦一次，提示先读规则文件或加载 skill，重做就放行。对 Claude Code 和 agy 生效（agy 的登记在 `.agents/hooks.json`），Codex、opencode 的会话靠根 `AGENTS.md`。

| 行 | 什么时候拦 | 要求 |
|---|---|---|
| `fuyu-agent-harness` | 写各家 AI 代理的接入点文件，或在 `src/desktop/tauri/src/agent_status/` 或 `src/desktop/tauri/crates/fuyu-kernel/src/agent_status/` 下新建 `.rs` | 加载过这个 skill |
| `src-rules` | 写 `src/desktop/ui/` | 读过 `src/desktop/ui/AGENTS.md` |
| `src-tauri-rules` | 写 `src/desktop/tauri/`（不含 `target/`、`gen/`） | 读过 `src/desktop/tauri/AGENTS.md` |
| `fuyu-next-rules` | 写 `src/fuyu/`（不含两个 `target/`） | 读过 `src/fuyu/AGENTS.md` |
| `fuyu-next-app-rules` | 写 `src/fuyu/app/` | 读过 `src/fuyu/app/AGENTS.md` |
| `fuyu-release` | 跑 `pnpm release`、`release:version`、`release:prebuild`、`release:open`，或直接跑 `scripts/release/` 下的脚本 | 加载过这个 skill |
| `fuyu-video` | 写 `src/video/` | 加载过这个 skill |
| `fuyu-mobile-sim` | 跑 `expo run:ios`、`expo run:android`、`pnpm ios`、`pnpm android`、`xcrun simctl` 或 `adb` | 加载过这个 skill |
| `fuyu-task` | `pnpm task:claim`、`pnpm tasks add … --claim` | 加载过这个 skill |
| `fuyu-skill-writing` | 写 `.claude/skills/` | 加载过这个 skill |
| `fuyu-official-plugin` | 写 `plugins/v3/official/` | 加载过这个 skill |
| `fuyu-view-controls` | 写视图胶囊、显示选项弹层和各面板的切换控件（文件清单在 `rules.mjs`） | 加载过这个 skill |
| `fuyu-land` | 跑 `pnpm mq:land`、`pnpm mq:verify` | 加载过这个 skill |

- **拦一次**：按（会话，子代理，规则）各记一个标记文件，在系统临时目录的 `fuyu-gate/<会话>/<main 或子代理 id>/<规则 id>`。第一次碰到某条规则时查一次会话记录：已经满足就记下、放行，没满足就记下、拦这一次。之后不再查，所以上下文压缩后不会重新拦。一次操作碰到几条规则时合成一条提示。
- **「读过」**：会话记录里有 Read 工具读这份文件，或 Bash / PowerShell 里用 `cat`、`head`、`tail`、`sed -n`、`less`、`more`、`bat`、`nl`、`awk`、`Get-Content` 读它，或它作为规则文件被自动加载。不看读了多少行；`wc`、`ls`、`grep`、`git add` 不算，别的文件里提到它的路径也不算。
- **子代理**单独算：它自己的记录在 `<主会话记录去掉 .jsonl>/subagents/agent-<id>.jsonl`，主会话读过不等于它读过。
- **写入怎么认**：Edit、Write、MultiEdit、NotebookEdit 看文件路径。Bash / PowerShell 看写到哪里：重定向和 heredoc、`tee`、`sed -i`、`perl -i`、`mv`、`cp`、`rm`、`git mv`、`git rm`、`git apply` 后面跟的补丁、内联的 python / node（`python3 - <<'PY'`、`node -e`）里的写文件调用、PowerShell 的 `Set-Content`、`Out-File` 这一类。`cd` 和同一条命令里赋的变量会跟着算。跑现成的脚本文件去改、运行时拼出来的路径、`pnpm settings:index` 这类生成命令认不出来。只是在命令里提到某个文件（`--scope` 参数、`grep`、`git log -- <文件>`）不算写入。
- **skill 还没签入的行不生效**：`.claude/skills/<名字>/SKILL.md` 不在就跳过。被门禁要求的 skill 不能设成只能由用户调用，否则被拦下的会话加载不了。
- **加一行**：在 `scripts/gate/rules.mjs` 的 `RULES` 里加一项：`id`；`when` 写 `paths`（目录以 `/` 结尾，`except` 排除子目录）、`commands`（如 `"pnpm tasks add --claim"`，按实际执行的命令逐词比对，`--` 开头的是必须带的参数）加可选的 `scripts`（直接运行这个目录下的脚本）、或 `tool`（工具名，`input` 是要对上的参数）三种之一；`require` 写 `{ skill }` 或 `{ read }`；`hint` 是提示的前半句，`{target}` 换成命中的文件或命令。再在 `tests/scripts/mq/gate.test.mjs` 加一条。要拦新的工具时，`.claude/settings.json` 里这个钩子的 `matcher` 也要加上工具名。
- **关掉**：会话环境里设 `FUYU_GATE=off`。门禁自己出错（读不到输入、写不了标记文件）时一律放行。删掉某个标记文件，那条规则对那个会话会重新查一次。
- 所有会话的每次工具调用都经过它，改 `scripts/gate/` 先跑 `node --test tests/scripts/mq/gate.test.mjs`，改完马上提交。
