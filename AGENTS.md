# AGENTS.md

本文件是仓库总规则，面向 AI 编程代理与协作者。规则按目录就近生效（冲突时以子目录为准）：

- 修改 `src/fuyu/`（纯 Rust 新版）先加载 `fuyu-next` skill、读 [src/fuyu/AGENTS.md](src/fuyu/AGENTS.md)，改 `src/fuyu/app/` 再读 [src/fuyu/app/AGENTS.md](src/fuyu/app/AGENTS.md)。
- 修改 `src/desktop/ui/` 先读 [src/desktop/ui/AGENTS.md](src/desktop/ui/AGENTS.md)；修改 `src/desktop/tauri/` 先读 [src/desktop/tauri/AGENTS.md](src/desktop/tauri/AGENTS.md)。`src/website/`（官网）、`src/mobile/`（手机 App）、`src/video/`（宣传视频）、`src/bot/`（QQ 机器人插件）是独立应用，只守本文件；颜色、动效、多语言、无障碍检查不扫它们（`scripts/check/app-dirs.mjs`）。
- 目标架构、窗口清单与目录细节见 [docs/architecture/overview.md](docs/architecture/overview.md)。
- 做 `docs/tasks` 任务或处理 issue：先读 [docs/tasks/README.md](docs/tasks/README.md) 并加载 `fuyu-task` skill。
- **插件平台第 3 版（万物皆插件）**已完成并默认开启；改插件平台前先读 [docs/architecture/plugins/v3-progress.md](docs/architecture/plugins/v3-progress.md)；流程 [v3-workflow.md](docs/architecture/plugins/v3-workflow.md) 与方案 [v3-everything-plugin.md](docs/architecture/plugins/v3-everything-plugin.md) 不整份读，按它的「方案和流程什么时候查」读对应的节。第 2 版宿主与 SDK 已删，仅剩 `src/desktop/tauri/src/plugin_kernel/v2_migration.rs`、`v2_builtins.rs` 做迁移；`plugins/` 下冻结的第 2 版市场文件只给旧岛屿读，不再改。

## 通用开发约定

- 和用户说话用中文（回复、计划、总结、提问、按钮、会话标题）；提交标题和 PR 标题用英文。
- **代码和脚本不写注释**（用户定）：适用于 `src/`、`scripts/`、`tests/`、`packages/` 全部源码与脚本。解释"为什么"写进提交说明、`docs/` 或任务文件。唯一例外是工具指令（`eslint-disable*`、`@ts-expect-error` / `@ts-ignore`、`/// <reference>`、`#!`、`#Requires`、`@vite-ignore`）、发布给第三方插件开发者的 `*.d.mts` JSDoc 和 `src/fuyu/sdk/` 公开接口的 `///`。
- 优先复用现有组件、类型、工具函数和 CSS class，不为小改动引入新抽象层。
- 前端状态继续用 `localStorage` 持久化，除非明确要求迁到文件、数据库或云同步。
- 新增 Tauri 命令时同步更新 Rust handler、前端类型化封装和权限配置（细则见子目录规则）。
- 修改窗口大小、定位、透明度、置顶、托盘或注册表逻辑时，同时考虑折叠态、展开态、贴边收起和托盘隐藏。
- 用户可见文案必须支持中英文，注意窄窗口下按钮、标签和标题不溢出。
- 避免与任务无关的改动和修改生成产物。

## Git 与协作

所有管理员和协作者的会话都在**主工作区、本地 `main`** 上工作，攒成一批再经 PR 合入（细则与排障按 [docs/architecture/workflow.md](docs/architecture/workflow.md) 的索引读对应那一份）。其他协作者（如 ShengLin1001）和外部贡献者在自己分支或 fork 上开发提 PR，不改写别人已推分支。

- **不开 worktree、不切分支、不跑破坏性命令**：主工作区和用户的 `pnpm tauri dev` 及其他会话共用，禁用 `git stash`、`git reset --hard`、`git checkout -- <文件>`（除非用户明确要求）。例外仅两个 detached worktree：`../Fuyu-release`（发版，见 `fuyu-release` skill）和 `../Fuyu-verify`（推前验证）。会让开发版编不过或起不来的大改（搬模块、换依赖、几路同时改 Rust）在独立克隆里做，验过再用 `pnpm mq:bring` 搬回本地 `main`，做法见 `docs/architecture/workflow/shared-workspace.md`「在独立克隆里做大改」；克隆不算 worktree。
- **只提交自己的文件**：修改前先看 `git status --short`，保留他人未提交改动；提交必须显式指定文件（`git add <文件>` 或 `git commit -- <文件>`），禁用 `git add -A` / `git add .`；同一文件有他人改动时用 `pnpm mq:commit-part`，不手写 `GIT_INDEX_FILE`。认领任务写 `--scope`，热点文件（清单见 `docs/architecture/workflow/shared-workspace.md`「没提交的文件」）改完单独提交；停下时 `pnpm tasks note` 记清自己的未提交文件。
- **完成可验证功能单元即主动提交，无需再次确认**：同一功能单元的改动合在一个提交里，提交前不跑测试（见「验证」）。用户可感知的提交在正文末尾写一行 `Release note: <中文一句>` 和一行 `Release note (en): <英文一句>`（写法见 `docs/releases/README.md`），正文写清行为、契约和默认值的变化，需真机确认的加 `Manual check: <在哪台机器上看什么>`。汇报时给出提交号，并写明没跑测试。
- **修补未推提交**：`HEAD` 是自己刚做的提交就 `git commit --amend -- <文件>`，否则新开小提交写明补哪个提交；主工作区禁止 `git rebase`（独立克隆里可以对自己没搬回的提交用）；已合入 `main` 或另一台机器已经有的提交（钩子会拦）不再改写（仅用户明确要求去 Claude 署名行时按 `docs/architecture/workflow/land.md`「改写已推送的提交」处理）。
- **只有推手推 PR，各台机器各自推自己做的 PR**（用户定）：Mac 和 Windows 各自推本机本地 `main` 的提交（各用本机的 `land/<用户名>/<机器名>-main` 分支，不再把 Windows 的提交搬回 Mac 推）。干活的会话在所在机器的本地 `main` 提交后汇报提交号就停下，不跑 `mq:verify`、不 `mq:land`、不等合入，也不关 issue；每台机器只有一个推手（总管指定，没指定时总管自己推）整批推（平时由本机定时任务 `pnpm mq:autoland` 自动推，推手处理报警和受保护路径），合入后由推手核实并关 issue，细则见 `docs/architecture/workflow/land.md`「谁来推：每台一个推手」。几个会话各自 land 会抢同一条 land 分支、互相顶掉 PR，还要排队等同一把验证锁。用户明确说先不推的除外。`main` 不手动直推，紧急时管理员可 `gh pr merge --admin`。
- **Rust 构建与重任务**：代理用共用的构建目录（旧版 `src/desktop/tauri/target/agents`，新版 `src/fuyu/target/agents`、`src/fuyu/app/target/agents`，`pnpm heavy` 按 `--manifest-path` 选），不碰 `debug`、不另建缓存目录、不跑 `pnpm tauri dev`；`cargo build/test/check/clippy`、`tauri build` 统一走 `pnpm heavy -- <命令>`。测试一律转远程：别的会话在用远程不是本机跑的理由（那边自己排队），不加 `FUYU_HEAVY_REMOTE=off` / `FUYU_HEAVY_LOCAL_TESTS=1`，远程连不上就告诉用户（用户定）。唯一例外（用户定，只指旧版；新版的 Mac 代码交给 CI 的 Mac 机器）：改了只在 macOS 上编的 Rust（`cfg(target_os = "macos")` 的代码），远程 Windows 编不到它，提交前在 Mac 上跑一次 `FUYU_HEAVY_REMOTE=off pnpm heavy -- cargo clippy --manifest-path src/desktop/tauri/Cargo.toml -p fuyu --all-targets -- -D warnings`。

## 验证

- **开发中不跑任何测试，推 PR 时才跑**（用户定，Windows 和 Mac 一样）：改代码时、提交前都不跑 `pnpm test:changed`、`pnpm test`、`pnpm test:regression`、`cargo test`，也不跑 `pnpm check`、`pnpm verify`、`pnpm build`、`pnpm build:exe`、`pnpm mq:try`，除非用户点名。测试会占满机器，用户自己开 `pnpm dev:next` 都要排队。改 `src/fuyu/` 完工提交前，若用户正开着 `pnpm dev:next`，先读 `src/fuyu/app/target/dev/last-build.log` 把落在自己改动上的编译错误和警告修干净再交（细则见 `src/fuyu/AGENTS.md`「编译和测试」）。测试由 PR 的 CI 跑，下一条列的几种情况再由推手跑 `pnpm mq:verify`。子目录规则、skill、文档和简报里写的「提交前跑测试」都以这条为准。
- **常规改动靠 PR 的 CI 把关**（用户定）：推手用 `pnpm mq:land --yes --unverified --upto <提交>` 推，不先跑本地全量验证。这一批改了旧版（`src/desktop/tauri/`）的 Rust、Tauri 命令、窗口、托盘、注册表或受保护路径（`.github`、`scripts/mq|heavy|release|gate|githooks`、capabilities），或者是发版时，才先跑 `pnpm mq:verify`（在 `../Fuyu-verify` 跑 `pnpm verify`、回归页、`build:exe` 与 try CI；挂了修好再验，可 `--only <项>`、`--pages <词…>` 重跑挂项）。本地验证一台只能排一个、一次 20–40 分钟，是合入卡住的主因。
- **等结果在前台等**：等 `pnpm heavy`、CI、`mq:wait` 时用前台命令或 Monitor 等到出结果，不放后台后结束回合；每结束一个回合都会叫醒派活的会话，白耗额度。
- **推时修了别的会话的提交**，用 SendMessage 告知对方改了什么、为什么（找不到就 `pnpm tasks note <任务> "<内容>"`）。
- 写/改测试、用 `--update-snapshots` 或测试失败/抖动时，先加载 `fuyu-testing` skill。不得因构建耗时跳过必要验证，受阻须如实报告。

| 改动范围 | 必须跑过（PR 的 CI 会跑；推手跑本地验证时也照这张表） |
|---|---|
| 仅文档 | 无需构建，确认 Markdown 可读 |
| 前端逻辑、样式、依赖或脚本 | `pnpm check` + `pnpm build` |
| 旧版的 Rust、Tauri 命令、窗口、托盘、注册表、系统 API、桌面配置 | `cargo test --manifest-path src/desktop/tauri/Cargo.toml` + `pnpm build:exe` |
| 岛屿 / 消息 / 设置界面或 `api.ts` 类型 | 另加 `pnpm test:regression`（同步更新 mock 与快照） |
| 发布相关 | `pnpm tauri build` |
| `src/fuyu/` | 改到的包的 `cargo test` 和 clippy（命令见 `src/fuyu/AGENTS.md`），其余交给 CI |

## 本机更新与桌面快捷方式

- `pnpm build:exe` 随推前验证跑，生成 `src/desktop/tauri/target/release/fuyu.exe`（Mac 为 `Fuyu.app`）；`pnpm release` 后不用重跑。
- **默认不改桌面快捷方式 / `~/Applications/Fuyu.app`**（用户定）：仅用户明确要求时设 `FUYU_SYNC_SHORTCUT=1` 再跑（Windows 同步指向并重读确认，Mac 写 `Fuyu.app.new` 再替换）。

## 代码规模规则（全局）

单文件物理行数上限（`pnpm check:size` 检查）：

| 文件类型 | 上限 |
|---|---|
| `.ts` / `.tsx` / `.mjs` / `.ps1` / `.cmd` | 400 行 |
| `.css` | 500 行 |
| `.rs` | 生产代码 800 行；内联测试 150 行（超出移到同目录 `tests.rs`，不设上限） |

- 豁免：`src/desktop/ui/i18n/locales/*.ts`、`src/desktop/ui/i18n/sections/**/*.ts`、`src/desktop/ui/i18n/types.ts`、锁文件、二进制资源、生成产物、`vendor/`。
- 存量白名单 `scripts/check/file-size-allowlist.json` **只减不增**：变短同步改小，降到上限以下或移走必须删条目；不往超限文件加新功能。
- 一文件一职责，不新建 `helpers.ts`、`common.rs`、`misc.css` 等杂物文件。

## 对外契约（不得随意变更）

纯重构中一律不得改变以下标识；确实需要变更时，须在同一提交同步改前后端、提供旧数据迁移或兼容读取，并在提交说明写明：

- `localStorage` key（`fuyu-*`，清单见 [docs/architecture/contracts.md](docs/architecture/contracts.md)）及数据格式
- Tauri 命令名、参数名与事件名
- 窗口 label 与 `?window=` 值（清单见 `docs/architecture/contracts/app-system.md`，搜「窗口 label：」）
- 应用标识 `com.tixxin.fuyu`、开机自启注册表值 `Fuyu`、凭据管理器条目、数据目录文件名（如 `agent-status.json`）
- 更新端点与 `latest.json` 格式
- 旧名（FocuSD / fly-island）兼容代码（清单与删除时间见 `docs/architecture/contracts/renames.md`，到期前不删；新代码和文档只用新名）

## 重构约定

- **搬迁和改写分开提交**（`refactor(<范围>): ...`）：搬迁零行为变化，不顺手改名、改格式、改逻辑或改 CSS class；不顺手升依赖或整仓格式化。
- 跨多提交的大重构先在 `docs/architecture/` 写分步计划；目录或模块变化同步更新目录地图（`docs/architecture/src-map.md`、`src-tauri-map.md`）和 `docs/architecture/overview.md`，分层或顶层目录变了再改对应 `AGENTS.md`。

## 常用命令

完整脚本清单见 `package.json` 与 [docs/architecture/workflow.md](docs/architecture/workflow.md)，只列易忘项：

| 用途 | 命令 |
|---|---|
| 定向测试（用户点名才跑） | `pnpm test:changed [--dry-run]` |
| 推前全套验证 / 合入 | `pnpm mq:verify [<提交>] [--only …] [--pages …]`；`pnpm mq:pending` / `mq:land --yes --body <文件>` / `mq:wait` / `mq:sync` / `mq:try` / `mq:commit-part` |
| 重任务排队 / 清缓存 | `pnpm heavy [--label <名>] -- <命令>`；`pnpm prune:target [--dry-run]` |
| 全量检查 / 回归页 | `pnpm check`（含颜色、动效、CSS 括号、密钥字段、行数、Rust 生成类型、任务、单测）；`pnpm test:regression [词] [--update-snapshots]` |
| 生成产物维护 | 改设置项后 `pnpm settings:index`；改 `#[host_service]` 后 `pnpm gen:rust-types`；改 README SVG 用 `pnpm readme:assets`（改 `scripts/readme/assets.mjs`） |
| 任务、issue、进度 | `pnpm tasks` / `pnpm task:claim` / `pnpm issue [<编号>]` / `pnpm progress [--no-github]` |
| 调试与打包发布 | `pnpm lab`（实验台）；`pnpm logo`（水母预览）；`pnpm build:exe`；`pnpm msix`；`pnpm release:version <版本>`（四处同改，勿手改）；`pnpm release` |

若沙箱禁止派生子进程，`node --test` 加 `--test-isolation=none`（`release-manifest.test.mjs` 仍会因拦截 `spawnSync` 失败，如实说明）。若 `vite build` 清理临时目录报 Access is denied，把 `TEMP` / `TMP` 指到 `node_modules/.cache/` 重试。

## 项目概览

浮屿 / Fuyu（仓库 `TixXin/fuyu`）是 Windows 优先、适配 macOS 的悬浮岛效率工具，有两个并行发布、互不影响的桌面版：正式版 Fuyu（`src/desktop/`，Tauri 2）和纯 Rust 新版 Fuyu Next（`src/fuyu/`，GPUI，功能全是第 4 版插件）。文档没写明时讲的是正式版，哪份讲哪个版本见 `docs/README.md`。

正式版技术栈：React 19、TypeScript（strict）、Vite 7、lucide-react、dompurify、Rust 2021（`windows` crate）、pnpm、`node:test`。岛、设置、剪贴板、侧边翼、桌面组件、截图、插件窗口等都由 `?window=` 分发；灵动岛可以在设置里关掉，后台在 `fuyu-kernel` 里照常运行。详见 `docs/architecture/overview.md`。

## 目录总览

```text
src/fuyu/           # 纯 Rust 新版 Fuyu Next（src/fuyu/AGENTS.md）：app/ 主程序、sdk/ 插件开发包、plugins/ 官方插件
src/desktop/ui/     # 正式版 React 界面（src/desktop/ui/AGENTS.md）
src/desktop/tauri/  # 正式版 Tauri / Rust（src/desktop/tauri/AGENTS.md）：src/、crates/、examples/、capabilities/、tauri.conf.json
src/website/        # 官网（独立 Vite 项目，不在 workspace，不进发布产物）
src/mobile/         # 手机 App（React Native + Expo，不在 workspace）
src/video/ src/bot/ # 宣传视频与 QQ 机器人插件，不进发布产物
tests/          # unit/、scripts/（node:test *.test.mjs）；regression/（*.html + *.tsx）
vendor/         # 第三方代码（cordis/），豁免行数与无注释规则
packages/       # plugin-base（禁 import src/）与插件开发工具，不进发布产物
plugins/        # v3/official/ 官方插件 + 冻结的第 2 版市场，不进发布产物
scripts/        # 顶层不放文件：检查（check/）、构建（build/）、回归页与 test:changed（regression/）、发布（release/）、合并队列（mq/）、门禁（gate/）、git 钩子（githooks/：pre-push、pre-commit 拒不写文件名的 main 提交、commit-msg 拒 Claude 署名行）等
docs/           # 文档与任务（docs/README.md、docs/tasks/）
```

细节见 `docs/architecture/overview.md`「仓库目录」。注意：被 `include_str!` 编入 Rust 的文件改动按 Rust 验证，除了模块旁的（`src/desktop/tauri/crates/fuyu-kernel/src/agent_status/hooks/`、`src/desktop/tauri/src/qq_notifications/`），还有 `src/desktop/ui/features/builtins.json`、`packages/plugin-base/src/client/shims/*.js`、`packages/vscode-extension/package.json`。

## 文档

- 中文文档用 UTF-8；根 `README.md` 为简体中文，外语版在 `docs/readme/README.<语言>.md`（改 README 先改中英，相对路径按 `docs/readme/` 写）。
- 文档按 [docs/README.md](docs/README.md) 归位：设计放 `docs/design/`，功能放 `docs/features/`，架构放 `overview.md` / `data-storage.md` / `contracts/`（索引 `contracts.md`）；功能平台状态变更须在**同一提交**更新 [docs/architecture/platforms.md](docs/architecture/platforms.md)。
- **调研与交付物进 `docs/`**：联网调研、竞品对比写 `docs/research/<领域>/<主题>.md`（领域和规则见 `docs/research/README.md`）；排查、方案、预览页按 `docs/README.md` 用英文小写短横线放进对应目录，同主题更新原文件。本仓库不用 `ai-guide/`。
- **任务流程**（细则见 `docs/tasks/README.md`）：查任务用 `pnpm tasks next|show`，看整体进度用 `pnpm progress`；认领用 `pnpm task:claim <编号> --as <会话> --scope <路径>`；新任务先 `gh issue create` 再 `pnpm tasks add --issue <N>`；有 issue 的动手前先回复、合入后回复并 `gh issue close`；`pnpm tasks done <编号> --commit "<标题>"` 与功能改动同提交；停下用 `pnpm tasks note` 交接。
- **会话间消息**（ListAgents / SendMessage）：仅用于告知与协商接口，长命令放后台以便及时读消息，等其他会话用 `notify_when_idle`。
- **开子会话**（`start_session`，用户定，全貌见 `docs/architecture/workflow/sidebar-sessions-plan.md`）：先 `list_sessions` 看有没有会话已在做同一件事，有就转给它；`title` 直接写「编号 中文主题」或「[分类] 中文主题」（分类只用 `scripts/gate/sessionStart.mjs` 里那一组，hook 会拦），侧栏显示的就是它，自动命名不会改掉；本会话在侧栏置顶时（`get_session self` 的 `pinned`，如总管、推手），开完马上 `detach_session` 移到顶层，免得它每个回合都叫醒你、挤在置顶区；没置顶的会话开的照常挂成子会话。要两个以上会话的大事，开一个 `[任务] <主题>` 统筹会话，先出计划等用户点头，它开的会话挂在它下面。简报里写明：做完只给派它的会话发一条消息（提交号、要用户看的东西）。

## Skill 编写规范

改 `.claude/skills/*/SKILL.md` 或任意 `AGENTS.md` 前先加载 `fuyu-skill-writing` skill。自生成 skill 只留关键步骤、触发条件、核心命令和陷阱，不写工作日志；修改根 `AGENTS.md` 前检查 `wc -c AGENTS.md`，控制在 24 KiB 内避免被代理截断。
