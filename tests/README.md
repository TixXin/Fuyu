# tests

浮屿的自动化测试。三个子目录，各管一类：

| 目录 | 放什么 | 怎么跑 |
|---|---|---|
| [unit/](unit/README.md) | 纯逻辑单测（`node:test`，`*.test.mjs`），按功能领域分文件夹 | `pnpm test:changed`；单个文件见下 |
| [regression/](regression/README.md) | 回归页：一个 `.html` 加一个 `.tsx`，在无头 Chrome 里跑，带 DOM 快照 | `pnpm test:regression [词]` |
| [scripts/](scripts/README.md) | 仓库自己的脚本（发布、合并队列、门禁、各项检查）的单测 | `pnpm test:changed`；单个文件见下 |

Rust 的测试在 `src/desktop/tauri/` 里（内联测试或同目录 `tests.rs`），不在这里。

## 常用命令

- 开发中和提交前不跑测试，推 PR 时由 CI 跑（根 `AGENTS.md`「验证」）。用户点名要跑时用 `pnpm test:changed`，按改动文件只跑碰到的回归页、单测和 Rust 模块。
- 跑单个文件：`pnpm heavy -- node --test tests/unit/<领域>/<文件>.test.mjs`。这台机器配了远程机器，测试一律经 `pnpm heavy` 转过去，不在本机跑。
- 全量留到推 PR 前：`pnpm mq:verify`。

## 约定

- 文件按领域放进子文件夹，领域名见各子目录的 README；新文件先找已有的领域，实在没有再新建，并在对应 README 里加一行。
- 测试里引用仓库文件用相对 `import` 或 `new URL(…, import.meta.url)`；搬动文件后用 `grep` 查旧路径，一起改掉。
- 测试和快照都不写注释，原因写进提交说明或 `docs/`。
- 规则细节和排查见 `fuyu-testing` skill。
