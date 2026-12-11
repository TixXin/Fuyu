# 精简仓库根目录、`scripts/` 顶层归零：可行性排查

> 2026-12-10，只读排查，没有改任何代码。基线 `main` = `4c5272a80`，本机没推的提交 0 个，开着的 PR 0 个。

## 结论

**能做，三步都是机械改动，但都不是「只挪文件」**：每一步都有几处不改就会静默失效或只在某些机器上挂的地方，必须和搬迁放在同一个提交里。按 AGENTS.md「搬迁和改写分开」的要求，这些地方属于「为了零行为变化必须跟着改的路径」，可以和搬迁同提交；真正改行为的（受保护路径要不要扩、删死文件）另开提交。

| 步骤 | 改动量 | 风险 | 最大的坑 |
|---|---|---|---|
| 1. `dist/` → `src/desktop/ui/dist` | 约 8 个文件 | 中 | 四处递归扫 `src/desktop/ui` 的检查和测试会扫进构建产物，**CI 上过、本机和 winrel 上挂**（CI 先 check 后 build，本机常有旧产物） |
| 2. `.githooks/` → `scripts/githooks/` | 约 12 个文件 + 每台机器一次性操作 | 中 | 提交落地那一刻起，所有工作区的钩子**静默失效**（`core.hooksPath` 指向不存在的目录时 git 不报错）；winrel 上配的是**绝对路径** `E:\Projects\fuyu\.githooks`，现有判断逻辑认不出要迁 |
| 3. `scripts/` 顶层 38 个文件归零 | 约 120 个文件 | **最高** | `scripts/heavy/remote.mjs` 的正则只认 `scripts/run-regression.mjs`、`scripts/test-changed.mjs` 这两个字面路径，挪进子目录后回归页和 `test:changed --plan` **静默改在本机跑**（违反「测试一律转远程」）；`heavy/gate.mjs` 同理；另外改动面大、过去 7 天有 50 个提交碰过这些文件，和在飞的会话冲突概率高 |

建议顺序：**1 → 2 → 3**，每步单独一批推（不和别的提交攒在一起），第 3 步挑没人在改 `scripts/` 的时段做。

## 现状盘点

- `scripts/` 顶层受版本管理的文件 39 个（另有一个未跟踪的 `.DS_Store`，删掉即可）：12 个 `check-*.mjs`、7 个 `*-allowlist.json`、`app-dirs.mjs`、4 个 `build-*.mjs`，以及 `agent-harness-gate.mjs`、`agent-prices.mjs`、`dev-integrity.mjs`、`downloads.mjs`、`install-git-hooks.mjs`、`land-check.mjs`、`machine-name.mjs`、`prune-build-cache.mjs`、`regression-contrast.mjs`、`run-regression.mjs`、`settings-search-index.mjs`、`signing-dir.mjs`、`stop-running-island.mjs`、`test-changed.mjs`、`verify-first-run-notifications.ps1`。
- 按文件名在全仓库搜到的引用：约 400 行、185 个文件。其中文档 88 个（44 个在 `docs/tasks/0-archive/`、`docs/architecture/history/`、`docs/releases/`，建议不改，理由见「需要拍板」第 8 条），代码、测试、配置和脚本自身 97 个。
- `.githooks/` 三个钩子（`commit-msg`、`pre-commit`、`pre-push`），模式都是 `100755`，内容只调 `node scripts/mq/mq.mjs check-*`，不引用自身位置。
- 根 `dist/` 是 `pnpm build`（`vite build --config src/desktop/ui/vite.config.ts`，Vite 根目录是仓库根，`outDir` 用默认值 `dist`）的产物。

## 和其他会话没提交的改动撞不撞

排查时 `git status` 里有 45 个别的会话的改动（含 6 个已暂存的新文件）。和三步要改的文件对比：

| 撞的文件 | 哪一步 | 怎么办 |
|---|---|---|
| `docs/architecture/contracts.md` | 3 | 「改名兼容（D17）」表里写着 `scripts/signing-dir.mjs`、`scripts/build-exe.mjs`、`scripts/stop-running-island.mjs` 三处位置，要改成新路径。等那个会话提交后再做，或用 `pnpm mq:commit-part` |
| `docs/tasks/E/E113.6.md` | 3 | 只是正文提到 `scripts/app-dirs.mjs`，任务文件可以不改 |

其余（mobile-bridge、plugin-services、plugin_kernel 的 Rust、手机端）不相交。另外：

- **索引里有别人暂存的文件**（`A` 状态 6 个）。三步的提交都必须用 `git commit -- <文件>` 指名，绝不能裸 `git commit`。
- 过去 7 天有 50 个提交碰过 `scripts/` 顶层文件（`mq`、`release`、`heavy` 相关最多）。第 3 步做之前在会话间通知一声「暂停改 `scripts/` 顶层」，做完马上推。git 的改名检测能让别的分支上的小改动跟过去，但正在写、还没提交的改动会落到旧路径上。
- 本地另外几个分支（`fuyu/busy-hawking-e96744`、`fuyu/settings-trial-layouts`）各碰了一个相关文件，影响很小。

## 第 1 步：`dist/` → `src/desktop/ui/dist`

### 要改的文件

| 文件 | 改什么 |
|---|---|
| `src/desktop/ui/vite.config.ts` | `build` 里加 `outDir`。Vite 的根是 `process.cwd()`（仓库根），写相对路径 `"src/desktop/ui/dist"` 能用，但更稳的是 `fileURLToPath(new URL("./dist", import.meta.url))`，不依赖从哪儿启动。`outDir` 仍在 Vite 根里面，`emptyOutDir` 默认还是清空，行为不变 |
| `src/desktop/tauri/tauri.conf.json:10` | `frontendDist` 从 `../../../dist` 改成 `../ui/dist`。这个文件被 `include_str!("../../tauri.conf.json")` 编进 Rust，又匹配 CI 的 `MACOS_RUST_FILE_RE`，所以会触发 Windows 和 macOS 两条 Rust 任务 |
| `eslint.config.js:68` | `ignores` 加 `src/desktop/ui/dist/**`（现在只有根 `dist/**`，不加的话 `pnpm lint` 会去 lint 压缩过的产物） |
| `.github/workflows/ci.yml:172、177、178、218` | 注释和两处占位目录 `mkdir -p dist` 改成 `src/desktop/ui/dist` |
| `.github/workflows/node-compat.yml:254` | 同上 |
| `scripts/check-colors.mjs:74`、`scripts/check-motion.mjs:89` | 递归扫 `src/desktop/ui` 的 `.css`，只跳过 `node_modules` 和别的应用目录，**不跳过 `dist`**。本机跑过 `pnpm build` 后，打包好的 CSS 会被当成源码，深色颜色字面量和写死动效值一下多出几百条，`pnpm check` 挂。要加上跳过 `dist` |
| `tests/unit/island/reduced-motion.test.mjs:12-15` | 同样递归收 `src/desktop/ui` 下全部 `.css`，不跳过 `dist`，要加 |
| `tests/regression/plugin/builtins-off.tsx:34` | `import.meta.glob("/src/**/*.css")` 会把 `src/desktop/ui/dist/assets/*.css` 也收进来；打包 CSS 里有所有功能的类名，`classDomains` 只保留独占的类名，结果每个类名都不再独占，这页的「关掉内置功能后不留残余」检查会**静默变弱或直接挂**。glob 加一项 `"!/src/desktop/ui/dist/**"` |

**不用改**：

- `.gitignore`：第 11 行的 `dist` 没加 `/`，任何深度都忽略，新位置天然被忽略。方案里列了它，其实不用动；也别改成 `/dist`，那样会放出 `src/website/dist`、插件目录里的 `dist`。
- `check-a11y`、`check-i18n`、`check-css-syntax`、`check-file-size`、`check-plugins`：都已经按目录名跳过 `dist`。
- `tsc -p src/desktop/ui`（`include: ["."]`）：没开 `allowJs`，产物是 `.js` / `.css`，不会被收进来。
- `tests/unit/settings/feature-boundaries.test.mjs`：会扫到产物的 `.js`，但产物路径不在任何功能目录下，不影响结果，只是慢一点（`src/website/dist` 现在就是这样）。
- `scripts/plugins-v3/build-builtins.mjs`：产物写在 `src/desktop/tauri/target/plugins-v3/builtins`，和 `dist` 无关。
- `scripts/release/`、`scripts/msix/`、`scripts/heavy/`：没有写死 `dist`。

### 编 Rust 时缺 `dist` 会不会挂

按本机 `tauri-codegen 2.7.6` 的源码（`context.rs` 第 176-189 行）：没开 `custom-protocol` 的调试构建只要配了 `devUrl` 就不读 `frontendDist`，路径不存在也不报错；本仓库的 `Cargo.toml` 和脚本都没开 `custom-protocol`。实地看了 winrel 的远程槽位：`wt/1` 有旧的根 `dist`，`wt/2`、`wt/3` 和 4 个 `wt-light` 都没有，`cargo test` 照样在跑。所以 `cargo test` / `clippy` 在缺产物的工作区里不会因这一步挂，CI 的占位目录是保险，照改即可。真正需要产物的只有 `tauri build`，它的 `beforeBuildCommand` 会先 `pnpm build`。

### 仓库外

- 每个工作区里会留下一份**过期的根 `dist/`**（被忽略，不会被删）：本机主工作区、`../Fuyu-verify`、`../Fuyu-release`、`.claude/worktrees/*`、Orca 工作区，winrel 的 `E:\Projects\fuyu` 及其 release / verify 工作区、`C:\fuyu-runner\wt\1`。不影响构建，但会误导人；推完后手动删。
- 新位置第一次出现时 `build.rs` 的 `rerun-if-changed` 换了路径，各处 Rust 会多一次增量重编，正常。

### 验证（AGENTS.md 验证表：Tauri 配置 + 前端 + 受保护路径 `.github`）

1. `pnpm test:changed`。
2. 推之前 `pnpm mq:verify`（改了桌面配置和 `.github`，按规则要先验）。
3. 专门补一条：在**已经有新产物**的工作区里跑 `pnpm build` 后再跑 `pnpm check` 和 `pnpm test:regression builtins-off`，确认上面四处跳过生效（CI 先 check 后 build，覆盖不到这种顺序）。
4. `Manual check:` Mac 上 `pnpm build:exe` 出的 `Fuyu.app` 能正常显示界面（`frontendDist` 指对了）；Windows 上 `pnpm tauri dev` 能起。

## 第 2 步：`.githooks/` → `scripts/githooks/`

### 要改的文件

| 文件 | 改什么 |
|---|---|
| `.githooks/{commit-msg,pre-commit,pre-push}` | `git mv` 到 `scripts/githooks/`（`git mv` 保留 `100755`） |
| `.gitattributes:1` | `.githooks/* text eol=lf` 改成 `scripts/githooks/* text eol=lf`。**必须同提交**：Windows 上 `core.autocrlf` 会把钩子转成 CRLF，`#!/usr/bin/env sh` 行带 `\r` 就跑不起来 |
| `scripts/install-git-hooks.mjs` | 挪到 `scripts/githooks/install-git-hooks.mjs`（git 只执行钩子同名文件，放同目录无副作用）。第 45 行回退仓库根从 `".."` 改成 `"..", ".."`；第 5 行 `HOOKS_PATH` 改成 `scripts/githooks`；**第 9 行 `hooksPathAction` 要重写**，见下 |
| `package.json:8` | `prepare` 改成新路径 |
| `tests/scripts/mq/install-git-hooks.test.mjs` | import 路径；断言改成新值，并补「旧的相对 `.githooks`、旧的绝对 `E:\…\.githooks` 都会被改到新路径」的用例 |
| `tests/scripts/mq/mq-commit-part.test.mjs:12` | `COMMIT_MSG_HOOK` 指向新位置（第 27-47、304 行在临时仓库里建的 `.githooks` 是夹具，可以不改） |
| `AGENTS.md:116` | 目录总览里的 `.githooks/` 一行（改前加载 `fuyu-skill-writing`） |
| `docs/architecture/overview.md:103-106` | `.githooks/` 一节 |
| `docs/architecture/workflow.md:13`、`workflow/land.md:5`、`workflow/external-pr.md:7` | 提到 `.githooks/pre-push` 等 |
| `.github/CONTRIBUTING.md:19、54` | 中英文各一处；在 `.github/` 下，属于受保护路径，这一批会被 autoland 要求审 diff |

`hooksPathAction` 现在的判断是「值的最后一段等于 `HOOKS_PATH` 就保留」。新值 `scripts/githooks` 有两段，最后一段是 `githooks`，原逻辑永远对不上；而旧值 `.githooks` 会落到 `foreign` 分支，只打一句警告不改。要改成三种情况：值（去掉末尾斜杠、统一斜杠后）以 `scripts/githooks` 结尾就保留；最后一段是 `.githooks`（含绝对路径）就改成新值；其余照旧算 `foreign`。这是让迁移能发生的最小改动，算在搬迁提交里，提交说明写清。

### 仓库外：钩子的空窗期

- `core.hooksPath` 存在**主仓库共享的 `.git/config`** 里（本机 `.githooks`，相对路径；本机全局 `~/.gitconfig` 还有一个 `~/.config/git/hooks`，被仓库的本地配置盖住）。本机所有工作树共用这一份：主工作区、`Fuyu-claude-fix`、`Fuyu-release`、`Fuyu-verify`、4 个 `.claude/worktrees/*`、Orca 的 `fb-80-getwindowsubclass`。
- **空窗期一**：第 2 步提交的那一刻，主工作区里已经没有 `.githooks/` 了，这个提交本身的 `pre-commit`、`commit-msg` 都不会跑（要自己确认提交说明没有署名行、写了文件名）；之后本机所有提交和推送都没有钩子，直到有人跑一次 `pnpm install`（`prepare`）或手动改配置。`mq:sync` 只在锁文件变了才 `pnpm install`，所以**不会自动修好**。
- **空窗期二**：改成新值后，停在旧提交的工作树（没合 `main` 的分支、旧的 detached 工作区）里没有 `scripts/githooks/`，钩子同样静默失效，直到它们更新到新提交。`Fuyu-verify` 每次验证都会切到新提交，`Fuyu-release` 发版前也会，影响不大。
- **winrel**：Windows 主工作区 `E:\Projects\fuyu` 的 `core.hooksPath` 是**绝对路径** `E:\Projects\fuyu\.githooks`（实地查的），它的 `Fuyu-release`、`fuyu-verify` 共用这一份；远程跑重任务的 `C:\fuyu-runner\repo` 是相对的 `.githooks`（那边不提交，不要紧）。
- 兜底：服务端 GitHub 规则集仍拒绝直推 `main`，钩子只是本地护栏；但「拒署名行」「main 上提交必须写文件名」只有钩子管。
- `~/.fuyu-dispatch/coordinator-handbook.md` 第 19 行的禁区路径列着 `.githooks/`（Orca 自动驾驶已退役，文件还在），顺手改掉或标注。
- `.claude/settings.json` 和 `.agents/hooks.json` 只调 `scripts/gate/`、`scripts/heavy/`，不受影响。

建议做法：提交后**立刻**在本机跑一次 `node scripts/githooks/install-git-hooks.mjs`（新逻辑会把旧值迁过去），推完后 winrel 的推手同步 `main` 后也跑一次；提交正文写 `Manual check: 两台主工作区 git config core.hooksPath 是 scripts/githooks，带署名行的提交被拒`。

### 验证（AGENTS.md 验证表：脚本 + 受保护路径 `.github`）

1. `pnpm test:changed`（会选中 `install-git-hooks`、`mq-commit-part` 等测试）。
2. 在草稿目录建临时仓库，分别把 `core.hooksPath` 设成 `.githooks`、绝对路径 `…/.githooks`、`scripts/githooks`、别的路径，跑安装脚本看结果是改、改、保留、警告。
3. 本机迁完后实际试：带 `Co-Authored-By: Claude` 的提交被拒；在 `main` 上裸 `git commit` 被拒。

## 第 3 步：`scripts/` 顶层归零

### 建议的去向（不改文件名）

| 去向 | 文件 | 说明 |
|---|---|---|
| `scripts/check/`（新建，20 个） | 12 个 `check-*.mjs`、7 个 `*-allowlist.json`、`app-dirs.mjs` | 对上 `tests/scripts/check/` |
| `scripts/build/`（新建，11 个） | `build-app-macos`、`build-dirs`、`build-exe`、`build-load`、`prune-build-cache`、`signing-dir`、`stop-running-island`、`dev-integrity`、`settings-search-index`、`agent-prices`、`verify-first-run-notifications.ps1` | 对上 `tests/scripts/build/`；`dev-integrity` 的测试现在在 `tests/scripts/mq/`，见「需要拍板」第 1 条 |
| `scripts/regression/`（已有） | `run-regression`、`regression-contrast`、`test-changed` | 对上 `tests/scripts/regression/` |
| `scripts/mq/`（已有） | `land-check`、`machine-name` | 对上 `tests/scripts/mq/`；进了受保护路径，见第 4 条 |
| `scripts/release/`（已有） | `downloads` | 见第 2 条 |
| `scripts/gate/`（已有） | `agent-harness-gate` | 没人调用的空壳，见第 3 条 |

目标目录里没有重名文件。

### 脚本内部回退到仓库根的地方（挪深一层就多退一级）

| 文件:行 | 现在 | 改成 |
|---|---|---|
| `check-a11y.mjs:181` | `join(dirname(fileURLToPath(import.meta.url)), "..")` | 再加一个 `".."` |
| `check-colors.mjs:95`、`check-css-syntax.mjs:121`、`check-file-size.mjs:147`、`check-i18n.mjs:301`、`check-motion.mjs:110`、`check-plugins.mjs:325`、`check-secret-fields.mjs:266` | 同上 | 同上 |
| `check-plugins.mjs:4` | `import … from "../packages/plugin-base/src/tokens.mjs"` | `../../packages/…` |
| `run-regression.mjs:365`、`settings-search-index.mjs:182`、`stop-running-island.mjs:124`、`test-changed.mjs:14` | `path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..")` | `"..", ".."` |
| `agent-prices.mjs:4` | `new URL("../src/desktop/tauri/src/agent_status/cost/prices.json", import.meta.url)` | `../../src/…` |
| `verify-first-run-notifications.ps1:8` | `Split-Path -Parent $PSScriptRoot` | 套两层 `Split-Path -Parent` |
| `install-git-hooks.mjs:45` | `".."` | 第 2 步已处理 |

按 `process.cwd()` 找根的（`check-doc-index:6`、`check-doc-links:5`、`check-doc-age`、`check-release-notes:109/124`、`machine-name:29`、`build-dirs:6`）不受影响，前提是照旧从仓库根启动（`pnpm` 和 CI 都是）。

### 脚本内部的相对 import 和路径字符串

- 白名单路径（全部要加 `check` 一级）：`check-a11y:182`、`check-colors:96`、`check-i18n:302`、`check-motion:111`、`check-secret-fields:267`（及 `:279` 的报错文案）、`check-file-size:6` 的 `ALLOWLIST_PATH`。
- `build-app-macos:7`、`build-exe:8`：`./plugins-v3/…` → `../plugins-v3/…`（同目录的 `./build-dirs` 等不变）。
- `land-check:5-9`：`./build-*` → `../build/…`，`./prune-build-cache` → `../build/…`，`./check-release-notes` → `../check/…`，`./release/versions` → `../release/versions`。
- `settings-search-index:5-8`：`./release/*` → `../release/*`，`./run-regression` → `../regression/run-regression`。
- `run-regression:8-14`：`./regression/x.mjs` → `./x.mjs`（`:7` 的 `./regression-contrast` 挪完正好同目录）。
- `test-changed:7-12`：`./check-file-size` → `../check/…`，`./heavy/*` → `../heavy/*`，`./regression/*` → `./*`；`:237`、`:257` 的 `spawnSync` 参数里写死的 `scripts/check-file-size.mjs`、`scripts/test-changed.mjs`。
- `agent-harness-gate:2`：`./gate/gate.mjs` → `./gate.mjs`。
- 三份白名单 JSON 的 `description` 里写着 `node scripts/check-*.mjs --update`，文案跟着改。

### 引用它们的其他脚本（门禁、合入、重任务、发版）

| 文件:行 | 改什么 | 不改的后果 |
|---|---|---|
| **`scripts/heavy/remote.mjs:23`** | `TEST_SCRIPTS` 正则要求 `scripts/` 后面**紧跟** `run-regression.mjs` / `test-changed.mjs --plan` | **静默**：回归页和 `test:changed` 的测试计划不再转 winrel，在本机跑 |
| **`scripts/heavy/gate.mjs:143-144`** | `endsWith("scripts/run-regression.mjs")`、`endsWith("scripts/test-changed.mjs")` | **静默**：会话直接敲 `node …/run-regression.mjs` 不再被拦 |
| `scripts/heavy/heavy.mjs:6-8`、`remote.mjs:9` | `../build-dirs` 等 → `../build/…` | 起不来（会马上发现） |
| **`scripts/mq/settings.mjs:5`** | `CHECK_COMMAND = "node scripts/land-check.mjs --light"` | `pre-push` 的检查找不到文件，**所有人推不上去** |
| `scripts/mq/postmergeCheck.mjs:3、85、88、93、105、122` | import 和 5 处白名单路径 | 合入后检查报错 |
| `scripts/mq/postmergeRuntimeChecks.mjs:7` | `../check-plugins` → `../check/…` | 起不来 |
| `scripts/mq/{github,land,try,verifyCi,wait}.mjs` | `../machine-name` → `./machine-name` | 起不来 |
| `scripts/tasks/tasks.mjs:11` | `../machine-name` → `../mq/machine-name` | 起不来 |
| `scripts/tasks/taskDirty.mjs:21-22` | 热点文件清单里的两份白名单路径 | **静默**：停下时不再提醒这两份没提交 |
| `scripts/ci/scope.mjs:62-63` | `REGRESSION_EXACT_FILES` 里两项；`run-regression` 挪进 `scripts/regression/` 后已被前缀覆盖，`settings-search-index` 要改成 `scripts/build/…` | **静默**：改设置索引脚本的 PR 不再跑回归页 |
| `scripts/release/{mac-local,notify,post-publish,prebuild,prefetch,release-signing,release}.mjs` | `../build-exe`、`../build-dirs`、`../signing-dir` → `../build/…` | 起不来 |
| `scripts/macos/{dev-signing,self-signed-cert}.mjs`、`scripts/plugins/{package-signing,plugin-signing}.mjs` | `../signing-dir` → `../build/…` | 起不来 |
| `scripts/msix/package.mjs:7` | `../build-dirs` | 起不来 |
| `scripts/island-lab/server.mjs:7` | `../stop-running-island` | 起不来 |
| `scripts/plugins-v3/gen-rust-types.mjs:7` | `../check-secret-fields` | 起不来 |
| `scripts/regression/matrix.mjs:1` | `../regression-contrast` → `./regression-contrast` | 起不来 |

不用改：`heavy/browsers.mjs:7`、`heavy/resources.mjs:16、34、43` 按文件名匹配，换目录照样认；`gate/rules.mjs:49` 按 `scripts/release/` 前缀匹配（见第 2 条）；`.claude/settings.json`、`.agents/hooks.json` 只调 `gate/`、`heavy/`；autoland 的 launchd plist（`~/Library/LaunchAgents/com.tixxin.fuyu.autoland.plist`）只调 `scripts/mq/mq.mjs`，不受影响。

**受保护路径**（`scripts/mq/autolandPlan.mjs:2` 的 `PROTECTED = /^(\.github\/|scripts\/(mq|heavy|release|gate)\/)|…capabilities\//`）：这一步自己就碰了 `.github/`、`mq/`、`heavy/`、`release/`、`gate/`，整批要审 diff 并先 `mq:verify`。挪进去以后，`land-check`、`machine-name`、`downloads`、`agent-harness-gate` 以后每次改都会被当成受保护路径。

### 配置和入口

- `package.json`：20 行（第 10、13、29-36、38-40、44-45、49-52、55 行），第 8 行 `prepare` 归第 2 步。
- `.github/workflows/ci.yml:91、94`：`node scripts/check-doc-links.mjs`、`check-doc-index.mjs`。改 `ci.yml` 会触发全量 CI（`FULL_CI_FILES`）。
- `src/desktop/tauri/tauri.conf.json:7`、`tauri.macos.conf.json:4`：`beforeDevCommand` 里的 `node scripts/stop-running-island.mjs`。属于 Tauri 配置，按验证表要 `cargo test` + `build:exe`，并触发两条 Rust CI。

### 测试（约 40 个文件）

- 只改 import 路径（`../../../scripts/x.mjs` → `../../../scripts/<目录>/x.mjs`；测试文件自己不挪，层数不变）：
  - `tests/scripts/build/`：`build-app-macos`、`build-load`、`prune-build-cache`、`signing-dir`、`stop-running-island`
  - `tests/scripts/check/`：11 个 `check-*.test.mjs`
  - `tests/scripts/mq/`：`dev-integrity`、`install-git-hooks`（第 2 步）、`land-check`、`machine-name`、`mq-verify`（import `run-regression`）
  - `tests/scripts/plugin/plugins-v3-release-resources`（import `build-app-macos`、`build-exe`）
  - `tests/scripts/regression/`：`regression-contrast`、`regression-matrix`、`regression-shards`、`regression-snapshots`、`run-regression`、`test-changed`
  - `tests/unit/plugin/plugin-slot-theme`、`tests/unit/settings/settings-search`
- 夹具里的路径**必须**跟着改（它们测的就是按路径分流，不改会出现「测试过、真路径没覆盖」）：`heavy-gate.test.mjs:56-57、103-105`，`heavy-remote.test.mjs:36、39、53`，`heavy-resources.test.mjs:18、27-44`，`heavy-browsers.test.mjs:26-30、85`，`heavy-run.test.mjs:42`，`ci-scope.test.mjs:120`，`check-file-size.test.mjs:81-82`（`ALLOWLIST_PATH` 变了），`test-changed.test.mjs:177`。
- 读真实文件的：`ci-timeouts.test.mjs:72` 读 `scripts/test-changed.mjs`；`tests/unit/settings/feature-boundaries.test.mjs:8、64` 读 `scripts/feature-boundary-allowlist.json`。
- 可以不改（虚构夹具）：`mq-verify-scope.test.mjs:25、75`、`check-release-notes.test.mjs:24`。
- **别改**：`tests/regression/agent/agent-sessions-showcase.tsx`、它的快照 `tests/regression/snapshots/agent/agent-sessions.html`、`tests/unit/agent/agent-session-row-text.test.mjs` 里的 `node scripts/run-regression.mjs agent-sessions` 是假的工具调用参数，改了要重出快照，和搬迁无关。
- 文案：`tests/regression/README.md:20`、`tests/regression/contrast-allowlist.json:2`。
- `pnpm test:changed`：按 import 关系选测试，import 改对了就能选中；回归页覆盖率表（`fuyu-regression-coverage.json`）只记 `src/` 下的源码，不受影响。这一步会选中大半个 `tests/scripts/`，照规矩转 winrel 跑。

### 白名单

- 7 份 `*-allowlist.json` 里**没有**按 `scripts/` 路径记的条目（`file-size-allowlist.json` 现在实际为空），挪的是白名单文件自己。
- `run-regression.mjs` 正好 400 行（`.mjs` 上限），改 import 不改行数；别在这一步顺手加行。

### 规则文件和文档

- `AGENTS.md:5`（`scripts/app-dirs.mjs`）、`:65`（`scripts/file-size-allowlist.json`）；`src/desktop/ui/AGENTS.md:51、87、108`；`src/desktop/tauri/AGENTS.md:53`。改前加载 `fuyu-skill-writing`。
- `docs/architecture/overview.md:97-101` 的 `scripts/` 一节要重写（现在写着「根目录放开发流程脚本」），按「目录变化同步更新目录地图」的要求同提交。
- 正在用的文档 44 个，提到 1-13 处不等，按提到次数：`src-layout-plan.md`(13)、`old-names-cleanup.md`(6)、`workflow/rust-build.md`(6)、`contracts.md`(5)、`release-pipeline.md`(4)、`windows-build-env.md`(4)、`v3-secrets.md`(4)、`dir-split-plan.md`(4)，其余 1-3 处。会让 `pnpm check:doc-links` 挂的**只有** `docs/research/agent/project-skills.md:35、58` 两个指向 `scripts/agent-harness-gate.mjs` 的 Markdown 链接，必须同提交改；其余都在反引号里，不改不会挂，但会过时。
- `docs/plugins/ci.md:75` 是对外文档（官网插件开发文档也显示），提到 `scripts/check-plugins.mjs`，要改。
- `.claude/skills/*` 和本机记忆文件里没有这些路径（`pnpm check:*` 等命令名不变）。

### 完整性自检

做完后用下面的命令确认旧路径只剩归档文档：

```bash
git grep -nE "scripts/(a11y-allowlist|agent-harness-gate|agent-prices|app-dirs|build-app-macos|build-dirs|build-exe|build-load|check-[a-z-]+|color-literal-allowlist|dev-integrity|downloads|feature-boundary-allowlist|file-size-allowlist|i18n-allowlist|install-git-hooks|land-check|machine-name|motion-literal-allowlist|prune-build-cache|regression-contrast|run-regression|secret-fields-allowlist|settings-search-index|signing-dir|stop-running-island|test-changed|verify-first-run-notifications)\.(mjs|json|ps1)" -- . ':!docs/tasks/0-archive' ':!docs/architecture/history' ':!docs/releases'
```

再查一遍相对 import：`git grep -nE "from \"\.\./(build-|check-|machine-name|signing-dir|prune-build|stop-running|regression-contrast|run-regression|test-changed)" -- scripts tests` 应该没有结果。

### 验证（AGENTS.md 验证表：脚本 + Tauri 配置 + 受保护路径）

1. `pnpm test:changed`。
2. `pnpm mq:verify` 全套（碰了 Rust 配置、`.github`、`scripts/mq|heavy|release|gate`）。
3. 补几条 CI 覆盖不到的实测：
   - `pnpm heavy -- node scripts/regression/run-regression.mjs settings` 输出里能看到转到 winrel；直接敲 `node scripts/regression/run-regression.mjs settings` 被 `heavy/gate.mjs` 拦下。
   - `git push --dry-run` 走一遍 `pre-push`，确认 `CHECK_COMMAND` 能跑。
   - Mac 和 winrel 各 `pnpm tauri dev` 一次（`beforeDevCommand`）。
   - `pnpm settings:index`、`pnpm prune:target --dry-run`、`pnpm dls`、`node scripts/build/agent-prices.mjs`（只看能启动、写对位置后 `git diff` 应为空或只有价格变化）。
   - winrel 上 `powershell -File scripts/build/verify-first-run-notifications.ps1` 能找到仓库根（看前几行输出）。
4. 提交正文写 `Manual check:` 列上面几条。

## `include_str!` 和对外契约

- 编进 Rust 的仓库外文件（`packages/vscode-extension/*`、`packages/plugin-base/src/client/shims/*`、`src/desktop/ui/features/builtins.json`、`src/desktop/tauri/tauri.conf.json`、`capabilities/default.json`）**一个都不挪**。第 1、3 步会改 `tauri.conf.json` 的内容，它被 `include_str!` 读，所以按 Rust 改动验证。
- AGENTS.md「对外契约」：`localStorage` key、Tauri 命令和事件、窗口 label、应用标识、注册表值、数据目录文件名、更新端点都不碰。`tauri.conf.json` 只改 `frontendDist` 和 `beforeDevCommand`，不动 `identifier`、`version`、更新端点。
- 改名兼容（D17）：`signing-dir.mjs`（旧签名目录、`FOCUSD_SIGNING_CONFIG`）、`build-exe.mjs`（旧名桌面快捷方式）、`stop-running-island.mjs`（`FOCUSD_DEV_LANE` 等）里的兼容代码要**原样**跟着挪，不能借机删；`contracts.md` 表里的位置改成新路径。

## 仓库外要同步的东西（汇总）

| 地方 | 哪一步 | 动作 |
|---|---|---|
| 本机主工作区及共享它 `.git/config` 的所有工作树 | 2 | 提交后立刻跑新的安装脚本，`core.hooksPath` → `scripts/githooks` |
| winrel `E:\Projects\fuyu`（绝对路径的 `core.hooksPath`）及其 `Fuyu-release`、`fuyu-verify` | 2 | 推手同步后跑一次安装脚本，确认新逻辑认出了绝对路径 |
| winrel `C:\fuyu-runner\repo` | 2 | 可不管（只检出不提交）；下次锁文件变化时 `pnpm install` 会自动迁 |
| 所有工作区的旧根 `dist/` | 1 | 推完后删掉，避免误导 |
| `~/.fuyu-dispatch/coordinator-handbook.md:19` | 2 | 禁区路径里的 `.githooks/` |
| autoland launchd plist、`~/.config/fuyu-heavy/remote.json` | — | 不受影响 |
| `pnpm heavy` 远程同步 | 3 | 不用动：远程按本机提交检出，命令和代码同版本；但 `remote.mjs` 的正则必须同提交改（见上） |
| 别的会话没推的提交、没提交的改动 | 3 | 做之前通知暂停改 `scripts/` 顶层，等 `contracts.md` 那个会话先提交 |

## 建议的执行顺序

1. **第 1 步**（`dist`）：独立、改动小、有 CI 兜底，先做。单独一批推，`mq:verify` 后 land。推完删各处旧 `dist/`。
2. **第 2 步**（钩子）：改动小但要协调两台机器，推之前和两台推手约好，提交后马上重装钩子。单独一批推。
3. **第 3 步**（`scripts/` 归零）：最后做，挑安静时段，先通知其他会话。建议仍是一个提交（`package.json`、`overview.md`、`ci.yml` 每个子目录都要碰，拆开反而三次冲突），用上面的自检命令确认无遗漏。如果想好审，可以拆成「`check/`」「`build/`」「其余并入已有目录」三个纯搬迁提交，但要在同一批里推。
4. 改行为的事（受保护路径要不要加 `scripts/githooks/`、删不删 `agent-harness-gate.mjs`）放在第 3 步之后单独提交。

## 需要用户拍板的点

1. **`dev-integrity.mjs` 放哪**：方案说进 `build/`（开发进程保护），但它的测试在 `tests/scripts/mq/dev-integrity.test.mjs`，`tests/scripts/README.md` 也把它列在 `mq/`。建议进 `build/`，测试原地不动（`README.md` 的约定是「名字对得上」，不强求同名目录），或者把测试一起挪到 `tests/scripts/build/`。
2. **`downloads.mjs` 进 `release/`**：会落进 `gate/rules.mjs:49` 的 `scripts/release/` 规则，以后直接 `node` 跑它会被要求先加载 `fuyu-release` skill（`pnpm dls` 不受影响），也会变成受保护路径。可接受就进 `release/`，不想要这个摩擦就进 `build/`。
3. **`agent-harness-gate.mjs`**：只剩一行转调 `gate/gate.mjs`，`.claude/settings.json` 早已直接登记 `gate/gate.mjs`，全仓库只有文档提到它。建议搬迁时先挪进 `gate/`，再单独一个提交删掉；或者直接删（不算纯搬迁）。
4. **`land-check.mjs`、`machine-name.mjs` 进 `mq/` 后变成受保护路径**：以后改它们，autoland 都要等审 diff、先验证。`land-check` 本来就是合入门禁，进受保护路径合理；`machine-name` 被 `tasks.mjs` 也在用，要不要换个地方（比如留在 `mq/` 但接受受保护）请定。
5. **`scripts/githooks/` 要不要加进受保护路径**：现在 `.githooks/` 不受保护，挪进 `scripts/githooks/` 后也不在正则里。建议加（钩子是本地护栏），但这是改行为，单独提交改 `autolandPlan.mjs:2` 和 AGENTS.md 的受保护路径说明。
6. **安装脚本放哪**：建议 `scripts/githooks/install-git-hooks.mjs`（和钩子一起）；也可以放 `scripts/mq/`（测试已在 `tests/scripts/mq/`），但那样又是受保护路径。
7. **`.gitignore` 不改**：方案里列了它，但现有的 `dist` 已覆盖新位置，建议不动。
8. **归档文档不改**：`docs/tasks/0-archive/`、`docs/architecture/history/`、`docs/releases/` 里 44 个文件提到旧路径，是历史记录（`check:doc-links` 本来就跳过 `0-archive/` 和 `releases/`，`history/` 里也没有指向这些文件的 Markdown 链接），建议保持原样；只改正在用的文档。
9. **第 3 步一个提交还是三个**（见「建议的执行顺序」第 3 条）。
