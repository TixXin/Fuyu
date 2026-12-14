---
status: implemented
last_reviewed: 2026-12-10
---

# `src/` 分桌面端、手机端、官网的目录调整计划

> 状态：**已完成**（2026-12-10 起草并做完；正文里的旧路径是搬迁前的，用户定目录）。手机远控 App（E113.6，[#1844](https://github.com/TixXin/Fuyu/issues/1844)）要有自己的源码目录，借这个机会把仓库里的几个「应用」都收进 `src/`。每一步是一个**纯搬迁**提交（`refactor(layout): move ... into src/...`），搬迁和改写分开，不改标识、不改行为。

## 目标结构

```text
src/
├── desktop/
│   ├── ui/          现在的 src/（React 界面，跑在 WebView 里，含 AGENTS.md）
│   └── tauri/       现在的 src-tauri/（Rust 后端、tauri.conf.json、capabilities、crates，含 AGENTS.md）
├── mobile/          新的 Expo 手机 App（E113.6）
├── website/         现在的 website/（官网，独立 Vite 项目）
├── video/           现在的 video/（宣传视频，第 5 步）
└── bot/             现在的 bot/（QQ 机器人插件，第 5 步）
packages/            两端共用的包（mobile-client、mobile-relay、插件 SDK），不动
plugins/ scripts/ tests/ docs/ vendor/   不动
index.html  vite.config.ts  tsconfig.json  package.json   留在根目录，只改里面的路径
```

- `src/mobile/` 的内部结构见 E113.6 任务文件；它只依赖 `packages/mobile-client`，不 import `src/desktop/`。
- 根目录的 `index.html`、`vite.config.ts`、`tsconfig.json`、`tsconfig.node.json` 起初不挪，第 6 步按用户要求（根目录尽量少文件）挪进 `src/desktop/ui/`；`eslint.config.js` 要管整个仓库，留在根目录。
- 对外契约（`localStorage` key、Tauri 命令和事件、窗口 label、应用标识、更新端点）一个都不变，只变仓库路径。

## 影响面（2026-12-10 清点）

| 类别 | 引用 `src/…` | 引用 `src-tauri` | 说明 |
|---|---|---|---|
| 测试 | 约 590 个文件相对 import | 40 个 | 回归页、单测、脚本测试；快照里带路径的要一字不变 |
| 脚本 | 16 个 | 43 个 | 见下面「按路径读文件的脚本」 |
| CI | — | 5 个工作流 | `ci.yml`、`node-compat.yml`、三个发版工作流；`--manifest-path`、`rust-cache` 的 `workspaces` |
| 包 | `plugin-cli` 预览样式、`create-plugin` 模板 | `plugin-base` 协议测试 | `create-plugin/template/AGENTS.md` 发给插件作者，路径写法一起改 |
| 根配置 | `tsconfig.json`、`eslint.config.js`、`vite.config.ts`、`index.html` | `.gitignore`（`target`、`gen`、`tauri.release.conf.json`） | |
| Rust 内嵌 | — | `include_str!` 指向 `src/features/builtins.json` 和 `packages/plugin-base/.../shims/*.js` | 相对层数会变 |
| 规则与文档 | 根 / `src` / `src-tauri` 三份 `AGENTS.md`、4 个 skill、约 400 篇文档 | 约 417 篇文档 | 目录地图 `src-map.md`、`src-tauri-map.md`、`overview.md` |
| 仓库外 | — | `~/.fuyu-dispatch/coordinator-handbook.md`、代理记忆里的 `src-tauri/target/agents` | 不进提交，搬完手动改 |

**按路径读文件的脚本**（搬了不改就挂，不是只改文档就行）：

- 门禁与合入：`scripts/gate/rules.mjs`（受保护路径清单）、`scripts/ci/scope.mjs`、`scripts/mq/*`、`scripts/mq/postmergeRuntimeChecks.mjs`。
- 重任务：`scripts/heavy/queue.mjs` 的 `DEFAULT_CARGO_TARGET_DIR = "src-tauri/target/agents"`、`scripts/heavy/gate.mjs` 的提示文案；winrel 远程那边按同一相对路径找缓存。
- 检查：`scripts/check/check-file-size.mjs` 的 `SCAN_ROOTS`、`check-i18n.mjs`、`check-plugins.mjs`，以及 `color-literal-allowlist.json`、`motion-literal-allowlist.json`、`i18n-allowlist.json`、`file-size-allowlist.json` 里的路径。
- 测试选择：`scripts/regression/coverageSelect.mjs`、`builtins-off-pages.mjs`（`test:changed` 靠它们按路径挑测试）。
- 发版与打包：`scripts/release/*`（`since.mjs`、`open-pr.mjs` 等 8 个）、`scripts/msix/*`、`scripts/macos/*`、`scripts/vite/*`、`scripts/perf/*`、`scripts/plugins-v3/*`（含 `sign-revoked.mjs`）。
- 调度与任务：`scripts/orchestrator/lease.mjs`、`scripts/tasks/taskDirty.mjs`、`scripts/build/settings-search-index.mjs`。

## 前提

1. **工作区干净**：搬哪个目录，两台机器（本机和 winrel）上都不能有别的会话在这个目录里的未提交改动。2026-12-10 清点时 `src/` 里就有 17 个文件正被别的会话改着。`git mv` 会把未提交的改动一起挪走，但那些会话手上的路径全失效，收不了尾。
2. **先合完一批**：通知推手把当前这批 PR 合完，本机和 winrel 都 `mq:sync` 到合入后的 `main`，再动手。
3. **暂停自动派活**：两台的自动驾驶按 `fuyu-autopilot` 的方式先停，搬完、合入、两台都同步后再恢复。
4. **用户的 `pnpm tauri dev`**：搬 `src-tauri` 那一步要先停掉，合入后重启。
5. **和 [dir-split-plan](../dir-split-plan.md) 错开**：两份计划都整目录挪文件，同时做冲突会叠加。先做这份，再按新路径做目录拆分，并同步改那份计划里的路径。

## 步骤

每一步单独一个提交、单独过 CI 和 `pnpm mq:verify`（改了受保护路径和 Rust，按规则必须先验证），合入后再做下一步。

### 第 0 步：先建 `src/mobile/`（不搬任何东西，E113.6 开工时做）

- `pnpm-workspace.yaml` 加 `src/mobile`；根 `tsconfig.json` 的 `exclude` 加 `src/mobile`（`src/website` 第 1 步已排除）。根 `eslint.config.js` 的规则能直接用于官网，手机端（React Native）不一定，不合适时再在 `ignores` 里排除 `src/mobile`。
- `check-file-size.mjs` 的扫描范围已经包含 `src`，手机端照样受 400 行上限约束；不写注释的规则同样适用。
- 颜色、动效、多语言、无障碍四项检查是桌面端界面的规则，第 1 步已通过 `scripts/check/app-dirs.mjs` 的 `OTHER_APP_DIRS` 跳过 `src/website` 和 `src/mobile`，这一步不用再改。
- 这一步不碰别人的文件，可以随时做。

### 第 1 步：`website/` → `src/website/`（已完成：8db4b11dd 拆文件，bc042cbbe 搬迁）

- 只有 3 篇文档、1 个 skill、根 `AGENTS.md` 的目录总览引用它，脚本、测试、CI 都没有。
- 它仍是独立 Vite 项目，不进 workspace；`node_modules`、`dist` 已被 `.gitignore`，搬之前删掉重装即可（7 MB）。
- **官网也守仓库规则**（用户定，2026-12-10）：不写注释、单文件行数上限（`.ts`/`.tsx` 400 行、`.css` 500 行）。现有代码没有注释（`vite-env.d.ts` 的 `/// <reference>` 属于允许的工具指令），但有 6 个文件超限：

  | 文件 | 行数 | 上限 |
  |---|---|---|
  | `website/src/components/sandbox/IslandSandbox.css` | 1572 | 500 |
  | `website/src/components/Sections.css` | 947 | 500 |
  | `website/src/components/sandbox/IslandSandbox.tsx` | 761 | 400 |
  | `website/src/components/sandbox/SandboxPanelsPrimary.tsx` | 436 | 400 |
  | `website/src/data/siteData.ts` | 422 | 400 |
  | `website/src/components/sandbox/SandboxPanelsUtility.tsx` | 410 | 400 |

- 行数白名单只减不增，不能靠加白名单条目过检查，所以这一步拆成两个提交：
  1. **先拆文件**（`refactor(website): split oversized files`）：还在 `website/` 里时按职责拆开，页面渲染一字不变（拆前拆后各截一次首页和沙盒，逐像素比对）。
  2. **再搬**（`refactor(layout): move website into src/website`）：纯搬迁，搬完 `check:size` 直接是 0。
- 根 `AGENTS.md`「不写注释」本来就覆盖整个 `src/`，搬进来自动适用，不用加条目；只把目录总览里的 `website/` 改成新位置。
- 搬完的实际改动：官网 `vite.config.ts`、`tsconfig.json` 里指向 `../src/assets`、`../docs` 的相对路径；根 `tsconfig.json` 排除 `src/website`（官网有自己的 tsconfig）；新增 `scripts/check/app-dirs.mjs`（`DESKTOP_UI_DIR`、`OTHER_APP_DIRS`），颜色、动效、多语言、无障碍四项检查从它读扫描范围；`src/AGENTS.md` 写明官网和手机端不守前端细则。官网照样过根目录的 eslint、行数和 CSS 语法检查。搬迁前后构建产物逐字节一致。
- 官网有约 12 处无障碍问题（只有图标的按钮、滑块缺 `aria-label`），补上会改页面 DOM，不放进纯搬迁，作为后续单独修复。

### 第 2 步：`src/*` → `src/desktop/ui/`（已完成：b3c2a9cc9）

- `git mv` 搬全部内容，包括 `src/AGENTS.md`。
- 改写：测试的相对 import（约 590 个文件）、`index.html` 的两个入口脚本、`vite.config.ts` 里 i18n 的路径匹配、`tsconfig.json` 的 `include`（改成 `src/desktop/ui`，`exclude` 随之去掉）、`scripts/check/app-dirs.mjs` 的 `DESKTOP_UI_DIR`（改成 `src/desktop/ui`）、`eslint.config.js` 里所有 `src/**` glob、上面列的脚本和白名单、`plugin-cli` 的预览样式路径、文档。
- Rust 的 `include_str!("../../../src/features/builtins.json")` 要改成 `.../src/desktop/ui/features/builtins.json`，所以这一步也要按 Rust 验证。
- 回归页快照必须一字不变。
- 搬完的实际改动：路径按旧位置解析后改写（含正则里转义的 `src\/`、`join(root, "src", …)` 分段拼的路径、不带扩展名的 import）；门禁 `src-rules` 和发布说明的「用户可见」前缀收窄到 `src/desktop/ui/`；`plugin_kernel` 开发态读 `CARGO_MANIFEST_DIR/../src/desktop/ui/features`。`eslint.config.js` 的 `src/**` 通配不收窄，官网照样守这些 lint 规则。

### 第 3 步：`src-tauri/` → `src/desktop/tauri/`（已完成：fa87d7187）

- 先把共用编译缓存挪过去，免得从头编译：本机 `mv src-tauri/target src/desktop/tauri/target`（同一块盘，瞬间完成，`agents` 子目录 17 GB），winrel 上也执行同样的命令。然后再 `git mv` 源码。
- 改写：`tauri.conf.json` 的 `frontendDist`（`../dist` → `../../../dist`）和其他相对路径；所有 `--manifest-path src-tauri/Cargo.toml`；CI 的 `rust-cache` `workspaces`；`.gitignore`；`scripts/heavy/queue.mjs` 的默认缓存目录；`scripts/gate/rules.mjs` 的受保护路径；Rust 里 `include_str!` 指向 `packages/…` 的层数；`src-tauri/AGENTS.md` 及根 `AGENTS.md` 里「Rust 构建」那一条。
- Tauri CLI 会自己往下找 `tauri.conf.json`，`pnpm tauri dev/build` 的命令本身不用改；改完在本机实际跑一次 `pnpm heavy -- pnpm tauri build` 确认。
- 发版工作树 `../Fuyu-release`、验证工作树 `../Fuyu-verify` 都是 detached 的，切到新提交即可；里面旧的 `src-tauri/target` 也照上面的办法挪。
- 搬完的实际改动：本机整个目录一次 `mv`（缓存、`gen`、发版覆盖配置一起走），`git add` 认出 1109 个改名；目录外引用按上一步的办法改写，`join(…, "src-tauri", …)` 拆成三段，`src-tauri-map.md`、门禁 `src-tauri-rules` 这类名字和日志、密钥识别里的示例路径不动。Rust 里按 `CARGO_MANIFEST_DIR` 拼的路径（插件宿主、内置功能目录、开发态宿主根、生成类型目录）多退两层。CI 分流的「跑回归页」前缀从 `src/` 收窄到 `src/desktop/ui/`，只改 Rust 时不跑回归页，和搬迁前一样；行数检查的扫描根去掉被 `src` 包含的三项。
- 过渡期：根 `.gitignore` 加 `/src-tauri/`，拉到新提交的工作区里留下的旧缓存不会变成未跟踪文件；远程执行机的 `info/exclude` 同时写新旧两处缓存和新的 `gen`，因为执行机会对整个工作区 `git add -A` 生成补丁。winrel 执行机各槽位的缓存没有挪：槽位轮流跑新旧提交，各留一份，新布局第一次在每个槽位从头编译一次。Windows 主工作区 `E:\Projects\fuyu` 拉到新提交后再挪 `src-tauri\target`（第 4 步）。

### 第 4 步：收尾

- 更新 `AGENTS.md`（根、`src/desktop/ui`、`src/desktop/tauri`）里的路径和「规则按目录就近生效」一节，改前加载 `fuyu-skill-writing`；根文件保持在 24 KiB 以内。
- 更新目录地图 `src-map.md`、`src-tauri-map.md` 和 `overview.md`「仓库目录」。
- 仓库外：`~/.fuyu-dispatch/coordinator-handbook.md`、代理记忆里写着 `src-tauri/target/agents` 的条目。
- 两台恢复自动派活，通知各会话新路径。
- 已做：三份 `AGENTS.md`、`src-map.md`、`overview.md`「仓库目录」、`workflow/gate.md` 的路径和说法；本机在线的会话已通知。没做：仓库外的手册和代理记忆、Windows 主工作区 `E:\Projects\fuyu` 拉到新提交后挪 `src-tauri\target`、两台恢复自动派活（派活是 12-07 因别的事停的，恢复由用户定）。

### 第 5 步：`video/`、`bot/` → `src/video/`、`src/bot/`

- 用户 2026-12-10 加的一步：这两个也是能单独跑的应用。`plugins/`（旧版岛按 `main/plugins/…` 的地址读冻结的第 2 版市场，挪了旧用户的插件市场就坏）、`packages/`、`scripts/`、`tests/`、`vendor/` 仍不挪。
- 先修两处第 2 步漏改的路径（视频渲染器关帧探针的判断、读岛屿音效的目录），再把超过 500 行的两份视频 CSS 在规则边界切开（进了 `src/` 就受行数检查），最后整个目录 `mv`，连没进仓库的 `node_modules`、`out`、`.browser` 一起走。
- 改写：两个目录里指向外面的相对路径多退一层（视频的 `package.json` 脚本、`tsconfig.json`、`vite.config.ts` 的 `fs.allow`、渲染器按 `..` 拼的路径）；目录外的 `video/…`、`bot/…` 加上 `src/`；Vite 监听忽略、门禁 `fuyu-video` 那一行、`scripts/check/app-dirs.mjs` 的独立应用清单一起改。CI 分流不受影响：这两处改动和搬迁前一样只跑前端检查。
- 过渡期：根 `.gitignore` 加 `/video/`、`/bot/`，别的工作区拉到新提交后留在旧位置的渲染产物和依赖不会变成未跟踪文件；Windows 主工作区拉到新提交后把 `video\out`、`video\node_modules`、`video\.browser` 挪进 `src\video\`。

### 第 6 步：桌面端的前端配置 → `src/desktop/ui/`

- 用户 2026-12-10 加的一步，为了根目录少文件：`index.html`、`vite.config.ts`、`tsconfig.json`、`tsconfig.node.json` 挪进 `src/desktop/ui/`。同一批还把 `CONTRIBUTING.md` 挪到 `.github/`、`CODE_SIGNING_POLICY.md` 挪到 `docs/`，`LESSONS.md`、`IMPOSSIBLE.md` 也挪到 `docs/`（浮汐夜审先找 `docs/`，找不到再读根目录，两边先后合入都不断）。
- Vite 的根目录仍是仓库根：回归页（`/tests/regression/*.html`）、`pnpm dev` 后手动打开回归页、代码里以 `/src/` 开头的 glob、Tauri 的 `devUrl` 和 `frontendDist`、构建产物 `dist/` 都依赖它，改了牵扯太大。配置里加两件事代替根目录的 `index.html`：开发服务器把 `/`、`/index.html` 转到 `src/desktop/ui/index.html`；构建以它为入口，产出的页面仍写成 `dist/index.html`。
- 改写：`package.json` 的 `dev`、`build`、`preview`、`check` 指向新的配置和 `tsconfig`；回归页的 Vite 服务器原来靠根目录自动找到配置，现在显式传 `configFile`；`tests/tsconfig.json` 的 `extends`、`.gitignore` 里 `tsc -b` 可能留下的 `vite.config.js`、CI 分流和覆盖率表里的 `index.html` 一起改。
- 本机：`pnpm tauri dev` 和别的会话开着的 `pnpm dev` 要在拉到新提交后重启一次；根目录留下的 `tsconfig*.tsbuildinfo` 是旧缓存，可以删。

## 验证

每一步都跑：`pnpm mq:verify`（`pnpm verify`、全量回归页、`build:exe`、try CI），另跑 `pnpm check:doc-links`。第 3 步加跑 `pnpm heavy -- pnpm tauri build`，并在两台真机上启动打包产物，确认岛、设置、插件宿主都正常。

## 不做

- 不改任何对外契约，不顺手改名、改格式、改逻辑。
- 不挪 `packages/`、`plugins/`、`tests/`、`scripts/`、`vendor/`：它们服务所有端，不属于某一个应用；`plugins/` 还有旧版岛读的冻结市场文件。
- 不调整 Cargo workspace 的组织方式：仍以 `src/desktop/tauri/Cargo.toml` 为根，`crates/` 跟着一起挪。
