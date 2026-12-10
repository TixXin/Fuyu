# 让 AI 服务不跟着翻译的开关停：拆出常驻的服务提供者（方案）

> 日期：2026-12-07。任务 [C213](/docs/tasks/0-archive/C/C213.md)，issue [#1593](https://github.com/TixXin/fuyu/issues/1593)，前序方案 [ai-services-settings-plan.md](/docs/architecture/history/ai-services-settings-plan.md)（C211 第 3 步）。
> 状态：**已落地（2026-12-07）**：用户把决定交给总管会话，「要用户（或总管）定的问题」5 条全部按推荐定——1 选 A（`kind: "builtin"`，默认常开、概览和插件页不放开关，不改 `packages/plugin-base`，保留第三方 `replaces` 单服务让位/接回）；2 id 与目录用 `ai-services`（`src/desktop/ui/features/ai-services/`）；3 Rust `src/desktop/tauri/src/translation/` 这次不拆目录；4 实现在 C219（#1608）和 E95（#1566）之后分两步落地：步骤 1–2 由 [C221](/docs/tasks/0-archive/C/C221.md)（#1625，PR #1645）完成，步骤 3–4 由 [C232](/docs/tasks/0-archive/C/C232.md)（#1670）完成；5 `useQuickTranslation.ts` 已在 C221 切到 `translator/v1`。下面的正文是定之前写的，行号是 2026-12-07 本地 `main` 上的。
> 依据：读 2026-12-07 本地 `main` 代码（含 C212 `16d982c03` 与 C218 `6476d23f6` 改动），核对 `src/desktop/ui/features/builtins.json`、`src/desktop/ui/features/translation/`、`src/desktop/tauri/src/translation/`、`src/desktop/tauri/src/plugin_kernel/builtins.rs`、`packages/plugin-base/src/host/`、`packages/plugin-base/src/client/window-services.mjs`、`src/desktop/ui/features/plugin-kernel/`、`src/desktop/ui/windows/settings/`、`plugins/v3/official/ecdict/`、`tests/unit/tools/translation-host.test.mjs`、`tests/unit/plugin/builtins-off.test.mjs`、`tests/regression/plugin/builtins-off.tsx` 与 `docs/architecture/plugins/`。没读到、没在真机确认的地方集中在最后一节。

## 结论

1. **拆成两个内置插件**：保留 `translation`（只管快捷翻译窗口、岛内翻译页、翻译小组件、划词翻译热键和「设置 › 翻译」页，不再提供 `ai/v1` 和 `translator/v1`），新增内置插件 **`ai-services`**（目录 `src/desktop/ui/features/ai-services/`，`provides: ["ai/v1", "translator/v1"]`，`background: []`），一并承接 `translator.engines` 扩展点接缝和「设置 › AI 服务」页。
2. **`ai/v1`、`translator/v1` 和 `translator.engines` 必须一起搬**：剪贴板 AI 改写与快捷动作 AI 步骤调 `translator/v1.rewrite`，划词翻译与截图翻译调 `translator/v1.translate`，设置页服务商下拉框调 `translator/v1.engines`，`@fuyu/ecdict` 等词典插件注入 `translator.engines`。三者共用同一份引擎表、凭据与错误映射，不能只搬 `ai/v1`。
3. **推荐 `ai-services` 用 `kind: "builtin"`（默认常开、概览里不放开关），而不是 `kind: "essential"`**（做法 1）。理由：
   - 读 `packages/plugin-base/src/host/builtins.mjs:92-109` 与 `services.mjs:132-165` 证实：**`kind: "essential"` 会把 `provides` 锁进 `essentialServices`，强制拒绝任何第三方插件通过 `replaces` 替换它（抛 `reserved`）**。目前全仓只有 `updater`（`market/v1`）是 `essential`，保护的是安装/更新/撤回安全边界。
   - `search`、`actions`、`messages` 都是先例：同为 `kind: "builtin"`、默认常开、概览里没有用户开关、能被第三方通过 `replaces` 单服务接管，也接受 `builtins-off` 三层守门与 `minimal` 安全模式约束。
   - 选做法 1 **零改动开源基座 `packages/plugin-base`（`tauri-cordis`）**；第三方插件声明 `replaces: ["translator/v1"]` 时，`ai-services` 自动只让出 `translator/v1`、`ai/v1` 照常运行，第三方停用或出错时自动接回，比以前「关掉整个 `translation` 才能替换」更干净。
4. **Rust 模块 `src/desktop/tauri/src/translation/` 这次不拆目录**：Rust 侧 9 个 AI/翻译请求命令和 5 个 `#[host_service]` 方法本来就不检查 `translation::is_enabled()`，`ai-services` 也没有 Rust 后台线程；不拆目录既能 100% 实现功能目标，又避免和正在改 `src/desktop/tauri/src/translation/` 的 C219、E95 撞车。
5. **前端共用存储和类型上提到 `src/desktop/ui/lib/ai-services/`**（纯读写 `fuyu-translation-settings`，不调 IPC），避免 `features/translation` 和 `features/ai-services` 跨 feature import，同时彻底解开 `builtins-off` 按目录记账的冲突（`translation/api.ts` 只留窗口和热键命令，`ai-services/api.ts` 承接密钥、地址、本机模型与 AI 请求命令）。
6. **对外契约几乎零破坏**：插件看到的服务名（`ai/v1`、`translator/v1`）、扩展点名（`translator.engines`）、`localStorage` key（`fuyu-translation-settings`，含 C218 的 `reasoningEfforts`）、凭据服务名（`com.tixxin.fuyu.translation`）、全部 Tauri 命令名和 `#[host_service]` 方法名、`fuyu-settings-focus` 全部保持不变；仅 `builtins.json` 新增 `ai-services` 条目，服务提供者 id 由 `translation` 变为 `ai-services`。

## 现状：现在服务怎么注册、为什么关掉翻译一切都停

### 四层注册现状

```mermaid
flowchart LR
  Manifest["src/desktop/ui/features/builtins.json<br/>translation (builtin)<br/>provides: translator/v1, ai/v1"]
  Manifest --> RustBg["Rust 开关表 builtins.rs<br/>仅管 background: shortcuts, window"]
  Manifest --> Host["宿主 Node<br/>features/translation/host/index.mjs<br/>提供 translator/v1 + ai/v1 + translator.engines"]
  Manifest --> Window["窗口 Webview<br/>features/translation/plugin/services.ts<br/>windowServices.provide(..., owner: translation)"]
  RustBg -.->|"builtin-plugins-changed"| Window
  RustBg -.->|"写 plugins.yml disabled: true"| Host
  Host -->|"#[host_service] translator.*"| RustSvc["Rust 命令与服务<br/>src/desktop/tauri/src/translation/<br/>(不检查 translation 开关)"]
  Window -->|"invoke translate_text / ask_ai / ..."| RustSvc
```

| 层 | 现状文件与关键行 | 翻译关闭时会发生什么 |
|---|---|---|
| 内置清单 | `src/desktop/ui/features/builtins.json:10`（共 28 项，仅 `updater` 为 `essential`） | `translation` 同时声明 `background: ["shortcuts", "window"]` 和 `provides: ["translator/v1", "ai/v1"]` |
| 宿主侧（Node） | `src/desktop/ui/features/translation/host/index.mjs:44-123` | 写入 `plugins.yml` 的 `disabled: true` 后，Cordis 停掉整个 `translation` 插件：`translator/v1`、`ai/v1` 和 `translator.engines` 一并撤除，进行中的请求被取消并报 `peer-gone`，后续调用报 `not-ready`。**注意：该文件里一行翻译窗口/热键代码都没有，100% 是服务提供者。** |
| 窗口侧（Webview） | `src/desktop/ui/features/translation/plugin/services.ts:35-105`、`src/desktop/ui/windowServicesMap.ts:1-65` | 在 `main`、`side`、`settings`、`screenshot`、`clipboard`、`translation` 六类窗口加载，注册时写死 `{ owner: "translation" }`。`src/desktop/ui/features/plugin-kernel/services.ts:12` 订阅 Rust 开关表并调 `setDisabledOwners`；`translation` 一关，本地提供者被跳过，转发到同样已停掉的宿主，统一得到 `not-ready` |
| Rust 侧 | `src/desktop/tauri/src/translation/mod.rs`、`background.rs`、`ask.rs`、`rewrite.rs`、`address.rs`、`local_models.rs`、`provider.rs` | `background.rs:147-154` 只登记 `shortcuts` 和 `window` 两个后台；全模块里只有 `capture_and_emit_selection`（`mod.rs:57`）和 `open_translator`（`mod.rs:353`）检查 `is_enabled()`。全部 9 个 AI/密钥/翻译命令和 5 个 `#[host_service]` 本来就不受翻译开关限制 |

### C212 的临时状态与 `builtins-off` 为什么拦着不让画服务组

C212（`16d982c03`）已经把设置页拆成常驻的「设置 › AI 服务」（分类 id `aiServices`，放「AI Agent」组第一个），但翻译关着时 `AiServicesSettingsPage.tsx:29-46` 仍不得不顶部显示「快捷翻译关着」卡片、隐藏 `<DefaultService />`、置灰「岛上快问」和「划词动作条」两个开关，原因有两层：

1. **运行时服务确实停了**：服务提供者还是 `translation`，翻译关着时 `translator.engines()` 拿不到引擎列表，快问、划词、截图问 AI、剪贴板改写、笔记生成标题、快捷动作 AI 步骤全部报 `not-ready`。
2. **`builtins-off` 窗口层按目录记账**：`tests/regression/plugin/builtins-off.tsx:33-37` 通过 `src/desktop/ui/features/plugin-kernel/featureDomains.ts:24-68` 扫描所有 `src/**/api.ts` 和 `src/**/*.css`，把每个独占命令、事件和 CSS class 记到对应 `src/desktop/ui/features/<root>/` 的内置插件名下。只要 `has_translation_secret`、`save_translation_custom_address`、`TranslationSettingsSection.css` 还留在 `src/desktop/ui/features/translation/` 里，翻译关着时「AI 服务」页哪怕渲染它们，`builtins-off.html?only=translation` 也会判成「翻译插件关着还有残留」。

### 当前受影响的调用方与「翻译插件关着」提示

| 调用方 | 调的服务 / 命令 | 翻译关着时的现状 |
|---|---|---|
| 「设置 › AI 服务」`src/desktop/ui/features/translation/AiServicesSettingsPage.tsx:29-46` | `useTranslatorEngines` → `translator/v1.engines`、密钥与地址命令 | 顶部显示 `aiOffTitle`（快捷翻译关着）卡片，隐藏 `<DefaultService />`，置灰快问/划词开关 |
| 岛上快问 `src/desktop/ui/features/ask/conversation.ts:48`、`src/desktop/ui/i18n/sections/ai.ts:87` | `ai/v1.status`、`ai/v1.ask` | 显示 `ai.ask.aiOff`：「快捷翻译插件关着，快问要用它的模型」 |
| 划词动作条 `src/desktop/ui/features/text-actions/actions.ts:59`、`src/desktop/ui/i18n/sections/ai.ts:115` | `ai/v1.status`、`ai/v1.ask`、`translator/v1.translate` | 隐藏翻译动作，显示 `ai.actions.translationOff`：「快捷翻译插件关着，这个动作要用它的模型」 |
| 截图问 AI `src/desktop/ui/windows/screenshot/ScreenshotAskPanel.tsx:21,82`、`src/desktop/ui/i18n/sections/screenshot.ts:361` | `ai/v1.status`、`ai/v1.ask` | 显示 `screenshot.ask.aiOff`：「翻译插件关着，打开后才能问。」 |
| 截图识字后翻译 `src/desktop/ui/features/screenshot/useScreenshotText.ts:41,67`、`src/desktop/ui/i18n/sections/screenshot.ts:264` | `translator/v1.translate` | 显示 `screenshot.translateOff`：「快捷翻译已关闭，打开后才能翻译截图」 |
| 剪贴板 AI 改写 `src/desktop/ui/features/clipboard/ClipboardAiList.tsx:52-57`、`src/desktop/ui/i18n/sections/clipboardActions.ts:108` | `translator/v1.rewrite` | 显示 `clipboard.popup.actions.aiOff`：「快捷翻译已关闭，打开后才能用 AI 改写。」 |
| 笔记生成标题 `src/desktop/ui/features/todos/island/TodoIslandNotes.tsx:34` | `ai/v1.ask` | 把 `not-ready` 合并进「请先在设置 → AI 服务里配置」 |
| 快捷动作 AI 步骤 `src/desktop/ui/features/actions/host/steps.mjs:42,136-143` | `ai/v1.status`、`translator/v1.rewrite`（宿主） | `not-ready` 回 `unavailable`；`!status.ready` 回 `ai-not-set`，英文原话仍写 `"turn on Quick translation and choose a model..."` |
| 官方插件 `@fuyu/ecdict` `plugins/v3/official/ecdict/src/host.ts:5,17` | `inject: ["translator.engines"]` | 翻译关着时一直停在 `waiting`（等待 `translator.engines`） |
| 截图原位翻译 `src/desktop/ui/windows/screenshot/useInPlaceTranslation.ts:5-33` | 直接调 `has_translation_secret`、`translate_text` | 绕过服务，不受开关影响（但 import 路径落在 `features/translation/`） |

## 核心设计：拆成常驻服务提供者的做法

### 1. 拆成哪两个内置插件

在 `src/desktop/ui/features/builtins.json` 中拆成两项（总数 28 → 29）：

```json
{ "id": "ai-services", "kind": "builtin", "root": "ai-services", "host": "host/index.mjs", "background": [], "provides": ["ai/v1", "translator/v1"] },
{ "id": "translation", "kind": "builtin", "root": "translation", "host": "host/index.mjs", "background": ["shortcuts", "window"] }
```

| 插件 id | 职责 | `root` | `background` | `provides` | 扩展点 |
|---|---|---|---|---|---|
| `ai-services`（新增） | AI 服务商与模型配置页（「设置 › AI 服务」）、密钥/自定义地址/本机模型管理、窗口与宿主两侧的 `ai/v1` 和 `translator/v1` 实现、`translator.engines` 引擎注册表、向 Rust 同步用户默认配置 | `ai-services` | `[]` | `["ai/v1", "translator/v1"]` | `translator.engines`（`ctx.translatorEngines`） |
| `translation`（保留） | 独立翻译窗口、岛内翻译页、翻译桌面小组件、划词快捷翻译热键与岛上 peek 行、「设置 › 翻译」页与快捷键分节 | `translation` | `["shortcuts", "window"]` | 无（省略） | 无 |

说明：

- **为什么 id 选 `ai-services`（备选 `ai`）**：和设置页名称「AI 服务」/`aiServices` 一致，语义明确指向底层服务与模型配置，避免和 `agents`（AI 代理）、`ask`（岛上快问）混淆。
- **为什么必须独立目录 `src/desktop/ui/features/ai-services/`**：
  1. `packages/plugin-base/src/host/builtins.mjs:88-90` 按 `root` 挂载 `builtin/<id>`，两个内置插件不应共享同一个 `root`。
  2. `src/desktop/ui/features/plugin-kernel/featureDomains.ts:51-54` 通过 `builtins.find((plugin) => plugin.root === root)` 判定 `api.ts` 和 `.css` 归属；共用 `root` 会让 `builtins-off` 把整个目录错记到第一个插件上。分目录后，`translation` 关闭时 `ai-services` 的命令和样式完全独立，不再误报残留。
- **`translation/host/index.mjs` 的去留**：按 `tests/unit/plugin/builtin-switches.test.mjs:34` 要求每个内置插件都有宿主入口，保留 `src/desktop/ui/features/translation/host/index.mjs` 为两行空壳（`export const name = "translation"; export function apply() {}`），与 `voice-input`、`session-ring`、`theme-market`、`center-pattern` 一致。

### 2. `ai-services` 能不能关、第三方怎么替换 `translator/v1`（三种方案对比）

这是本方案最关键的设计分岔。读 `packages/plugin-base` 代码核实到一条强约束：

- `packages/plugin-base/src/host/builtins.mjs:92-109`：凡是 `kind === "essential"` 的内置插件，其 `provides` 全部进入 `essentialServices`；第三方插件清单的 `replaces` 里一旦出现其中的服务，会被剥离并记警告。
- `packages/plugin-base/src/host/services.mjs:132-165`：第三方插件尝试提供 `essentialServices` 里的服务直接抛 `code: "reserved"`；自动让位逻辑（`yielding`）也只对 `kind === "builtin"` 生效。
- `docs/architecture/plugins/v3-everything-plugin.md:409` 也写明：必需插件提供的服务第三方不能提供也不能替换。
- 同时，`packages/plugin-base/test/replaces.test.mjs` 和 `packages/plugin-base/src/client/window-services.mjs:30-39` **已经完整实现了 `kind: "builtin"` 的单服务自动让位**：第三方声明 `replaces: ["translator/v1"]` 并运行起来时，内置插件**无需关闭**，宿主自动只让出 `translator/v1`（`ai/v1` 照常提供），窗口侧 `replacedOnHost` 自动同步让位转发给宿主；第三方停用、出错、二分排查或进安全模式时，内置提供者自动接回。

由此对比三种做法：

| 维度 | 做法 1：`ai-services` 为 `kind: "builtin"`（默认开、概览无开关）（推荐） | 做法 2：`ai-services` 为 `kind: "essential"` + 扩充 `plugin-base` 增加可替换声明 | 做法 3：`ai-services` 为 `kind: "essential"`，不改基座，取消第三方整体替换 `translator/v1` |
|---|---|---|---|
| 关掉翻译时 AI 功能能否继续用 | **能**，`translation` 和 `ai-services` 开关完全独立 | **能** | **能** |
| 用户平时会误关 `ai-services` 吗 | **不会**：「设置 › 概览」和「设置 › 插件」都不给它放开关（和 `search`、`actions`、`messages` 同一模式） | 不会（Rust 拒绝关闭） | 不会（Rust 拒绝关闭） |
| 第三方通过 `translator.engines` 加引擎（如 `@fuyu/ecdict`） | **完全兼容**，零改动 | 完全兼容 | 完全兼容 |
| 第三方整体替换 `translator/v1`（如 `replaces: ["translator/v1"]`） | **完全保留且更好用**：单服务自动让位，不牵连 `ai/v1`，失败自动接回 | 保留，但要改基座逻辑 | **破坏**：第三方再也不能提供/替换 `translator/v1`，现有测试和契约要删 |
| 是否改动开源基座 `packages/plugin-base`（`tauri-cordis`） | **零改动** | **必须改**（清单格式、`builtins.mjs`、`services.mjs`、类型与文档，需先单独合入） | 零改动 |
| 安全模式 `minimal` 行为 | 只留 `updater`（最小恢复集），符合 `minimal` 定义 | 多带一个 `ai-services` | 多带一个 `ai-services` |
| `builtins-off` 三层守门 | 纳入检查（`?only=ai-services` 保证手动关掉时也零残留） | 跳过 | 跳过 |
| 「AI 服务」页与各功能 `not-ready` 兜底 | 去掉「快捷翻译关着」卡片；仅在 `ai-services` 自身被手动关闭时显示恢复卡片；各功能把 `not-ready` 文案改指「AI 服务不可用」 | 去掉关着卡片；各功能仍需保留宿主未就绪/异常时的 `not-ready` 兜底 | 同做法 2 |

**推荐做法 1（`kind: "builtin"`、默认常开、概览无开关）**。

理由很直接：

1. **与仓库现有先例完全一致**：`search`（`search/v1`）、`actions`（`actions/v1`）、`messages`（`messages/v1`）、`device-events`（`system-context/v1`）都是全岛共用基础服务、概览里没有总开关，但它们全都是 `kind: "builtin"`；全仓只有 `updater`（`market/v1`）是 `essential`，因为 `market/v1` 涉及安装包校验、更新与撤回的安全边界。AI 服务不是安全自愈边界，没必要打破 `essential` 的单一含义。
2. **保护已有插件生态与测试契约**：当初专门把 `ai/v1` 和 `translator/v1` 拆成两个服务（`contracts.md:505`、`tests/unit/tools/translation-host.test.mjs:140`），就是为了「让替换 `translator/v1` 的第三方插件不用多实现 `ask`」。做法 1 完美兑现这个设计：第三方写 `replaces: ["translator/v1"]` 时，`ai-services` 照常提供 `ai/v1`，只让出 `translator/v1`，且出问题自动接回。
3. **零基座改动、可测试关闭隔离**：不动 `packages/plugin-base`（不需要走公共定义先行合入、不需要发新版 `tauri-cordis`），也保留了高级用户在 `plugins.yml` 手动禁用 AI 服务（纯离线零 AI）和 `builtins-off?only=ai-services` 验证零残留的能力。

> 关于 `tests/unit/tools/translation-host.test.mjs` 的两个开关测试：
> - 原用例「turning the translation plugin off fails its waiting calls...」（234 行）和「when the built-in translation plugin is disabled, another plugin can replace translator/v1」（316 行），迁到 `tests/unit/tools/ai-services-host.test.mjs`（或保留文件名更新断言），把被测插件 id 从 `"translation"` 改为 `"ai-services"`，同时**新增两条关键断言**：
>   1. 关掉 `translation` 插件后，`ai-services` 仍为 `running`，`translator/v1`、`ai/v1` 和 `translator.engines` 全部正常可用；
>   2. 第三方插件声明 `replaces: ["translator/v1"]` 启动后，`ai-services` 保持 `running`、`translator/v1` 自动让给第三方、`ai/v1` 仍由 `ai-services` 提供；第三方停用后 `translator/v1` 自动回到 `ai-services`。

### 3. 前端代码与目录怎么拆（严守 feature 边界与 `builtins-off`）

`tests/unit/settings/feature-boundaries.test.mjs` 禁止 `src/desktop/ui/features/A` import `src/desktop/ui/features/B`（白名单已清零，不得新增）。两边共同需要读写 `fuyu-translation-settings` 和识别服务商 id，因此把**纯存储与类型层**上提到 `src/desktop/ui/lib/ai-services/`，各自功能代码彻底隔离：

| 目录 | 放什么 | 不放什么 |
|---|---|---|
| **`src/desktop/ui/lib/ai-services/`**（新增共用层） | - `providers.ts`（`TRANSLATION_PROVIDERS`、`DEFAULT_PROVIDER_MODELS`、`isBuiltinTranslationProvider`、`isLoopbackCustomBaseUrl`、`translationEngines` 窗口引擎表；引擎注册表纯逻辑 `engines.mjs` 也可放在这里或留在 `features/ai-services/host/` 由两者共享——注意 `eslint.config.js:50` 禁止 `host/` import `**/lib/*`，所以 **`engines.mjs` 留在 `src/desktop/ui/features/ai-services/host/engines.mjs` 或独立纯模块路径，不在 `src/desktop/ui/lib/` 下**，见下方说明！）<br>- `storage.ts`（原 `features/translation/storage.ts` 全文，含 C218 的 `reasoningEfforts` 与旧字段迁移，**key `fuyu-translation-settings` 不变**）<br>- `useTranslationSettings.ts`（纯 `localStorage` 读写与跨窗口同步，**去掉 `saveTranslationCustomAddress` 的 `invoke` 副作用**） | 不含任何 `invoke` / `listen`、不含 CSS、不依赖 `features/` |
| **`src/desktop/ui/features/ai-services/`**（新增内置插件） | - `api.ts`：承接 9 个 AI/密钥/模型命令（`has_translation_secret`、`save_translation_secret`、`delete_translation_secret`、`save_translation_custom_address`、`detect_local_models`、`translate_text`、`rewrite_text`、`ask_ai`、`ai_status`）<br>- `host/index.mjs`、`host/engines.mjs`（及 `.d.mts`）：从 `features/translation/host/` 搬来，`name = "ai-services"`<br>- `plugin/owner.ts`（`OWNER = "ai-services"`）<br>- `plugin/services.ts`：从 `features/translation/plugin/services.ts` 搬来，注册窗口侧 `translator/v1` 与 `ai/v1`（`{ owner: OWNER }`）<br>- `plugin/settings.tsx`：注册 `addSettingsCategory("aiServices", ...)`<br>- `plugin/runners.tsx`：挂一个轻量岛 runner `AiServicesSyncRunner`（`owner: OWNER`），负责把 `customBaseUrl`（以及 E95 新增的默认服务商/模型/看图/思考深度）同步给 Rust，确保不打开设置窗也会同步<br>- `AiServicesSettingsPage.tsx`、`AiServiceGroup.tsx`、`LocalModelDetect.tsx`、`AiPluginRow.tsx`、`useTranslatorEngines.ts`、`useAiServiceSync.ts`、`AiServiceGroup.css`（搬自 `TranslationSettingsSection.css`） | 不含翻译窗口、热键、翻译面板、岛上翻译页 |
| **`src/desktop/ui/features/translation/`**（保留，瘦身） | - `api.ts`：只留 8 个翻译窗口/剪贴板/热键命令与 3 个事件常量（`TRANSLATION_WINDOW_OPENED_EVENT`、`TRANSLATION_SELECTION_EVENT`、`TRANSLATION_ISLAND_SHORTCUT_EVENT`）<br>- `host/index.mjs`：空壳 `export const name = "translation"; export function apply() {}`<br>- `plugin/`：`owner.ts`（`"translation"`）、`island.tsx`、`islandState.ts`、`line.tsx`、`page.ts`、`runners.tsx`、`settings.tsx`（只留 `translation` 页、快捷键分节、快捷键引用、快捷键占用上报）、`widget.tsx`、`widgets.ts`、`translateWidget.tsx`、`translateWidget.css`<br>- 面板与设置：`TranslationPanel.tsx`、`TranslationPanel.css`、`TranslationSettingsPage.tsx`、`TranslationSettingsSection.tsx`、`AiServiceLinkRow.tsx`、`TranslationShortcutGroup.tsx`、`TranslationShortcutRows.tsx`、`useAutoTranslate.ts`、`useIslandTranslation.ts`、`useQuickTranslation.ts`、`useTranslationEnabled.ts`、`useTranslationIslandShortcut.ts`、`useTranslationRequest.ts` | 不再调用任何 AI/密钥/翻译请求 Tauri 命令；不再提供 `ai/v1` / `translator/v1` |

#### 三个容易踩的边界细节（提前解决）

1. **`engines.mjs` 的放置位置与 `eslint.config.js` 规则**：
   - `eslint.config.js:50` 禁止 `src/desktop/ui/features/*/host/` import `**/lib/*`！
   - 如果 `src/desktop/ui/lib/ai-services/providers.ts` 需要 `createEngineRegistry` / `translationEngines`，不能让 `features/ai-services/host/index.mjs` 去 import `src/desktop/ui/lib/`，也不能让 `src/desktop/ui/lib/` 去 import `features/ai-services/host/`（`feature-boundaries.test.mjs:71` 禁止 `src/desktop/ui/lib/` import `features/`）。
   - **解法**：`src/desktop/ui/utils/ai-engines.mjs`（或把 `engines.mjs` 留在 `src/desktop/ui/features/ai-services/host/engines.mjs`，`src/desktop/ui/lib/ai-services/storage.ts` 的 `isTranslationProvider` 改用纯规则校验或把非内置引擎 id 校验收口到 `ai-services`）。检查 `src/desktop/ui/features/translation/storage.ts:46,118` 发现，`storage.ts` 里调用 `isTranslationProvider(value)` 是为了在 `localStorage` 里保留插件引擎 id（如 `"ecdict"`），实际上任意合法的引擎 id（非空小写标识，如 `/^[a-z0-9][a-z0-9.-]{0,63}$/`）都可接受，或在 `src/desktop/ui/utils/` 放纯函数（注意 `src/desktop/ui/AGENTS.md:50` `utils/` 只放纯函数、不含全局可变注册表，`createEngineRegistry` 本身是纯工厂函数！），然后窗口侧单例 `translationEngines` 留在 `src/desktop/ui/features/ai-services/providers.ts`，`src/desktop/ui/lib/ai-services/` 只保留纯常量与 `storage.ts`（`TRANSLATION_PROVIDERS`、`DEFAULT_PROVIDER_MODELS`、`isBuiltinTranslationProvider`、`isLoopbackCustomBaseUrl`、`storage.ts`、`useTranslationSettings.ts`）——**彻底零跨层、零 lint 冲突**。
2. **`src/desktop/ui/features/translation/useQuickTranslation.ts` 改走 `translator/v1`**：
   - 现状 `useQuickTranslation.ts:3` 直接 import 了 `./api` 里的 `hasTranslationSecret` 和 `translateText`（绕过了 `translator/v1`，导致划词快捷翻译不支持 `@fuyu/ecdict` 或第三方翻译插件，也把两个 AI 命令绑死在 `translation/api.ts` 里）。
   - 拆完后，`useQuickTranslation.ts` 改为通过 `windowServices.get(translatorV1)` 调 `translator.engines()` + `translator.translate(...)`（和 `useTranslationRequest.ts` 一模一样，且因为窗口侧 `ai-services/plugin/services.ts` 已经按 C218 传入 `reasoningEffortFor(...)`，思考深度行为完全保留，还顺带支持了插件引擎）。
3. **`src/desktop/ui/features/translation/AiServiceLinkRow.tsx` 和 `TranslationPanel.tsx` / `TranslationWindow.tsx` 读引擎状态**：
   - `AiServiceLinkRow.tsx` 只需要显示当前服务商名称、模型名和是否已配置密钥；直接调 `windowServices.get(translatorV1).engines()` 加 `src/desktop/ui/lib/ai-services/providers.ts` 即可（约 25 行，不 import `features/ai-services`）。
   - `src/desktop/ui/windows/translation/TranslationWindow.tsx` 和 `src/desktop/ui/windows/screenshot/useInPlaceTranslation.ts` 位于 `windows/` 层，按 `src/desktop/ui/AGENTS.md:46` 可以合法 import `src/desktop/ui/features/ai-services/` 和 `src/desktop/ui/lib/ai-services/`。
   - `src/desktop/ui/windowServicesMap.ts`：所有原先含 `"translation"` 的窗口列表（`ALL_SERVICE_FEATURES`、`SETTINGS_SERVICE_FEATURES`、`SCREENSHOT_SERVICE_FEATURES`、`CLIPBOARD_SERVICE_FEATURES`、`TRANSLATION_SERVICE_FEATURES`）把 `"translation"` 换成 `"ai-services"`。

### 4. Rust 模块 `src/desktop/tauri/src/translation/` 要不要跟着拆

**推荐：这次不拆 `src/desktop/tauri/src/translation/` 目录。**

理由：

1. **功能上不需要拆**：
   - 读 `src/desktop/tauri/src/translation/mod.rs`、`background.rs`、`ask.rs`、`rewrite.rs`、`address.rs`、`local_models.rs` 证实：Rust 侧只有 `shortcuts` 和 `window` 两个后台登记在 `translation` 插件名下；9 个 AI/密钥/翻译 Tauri 命令和 5 个 `#[host_service]` 方法都不检查 `translation::is_enabled()`。
   - `ai-services` 的 `background` 是 `[]`，不需要在 Rust 里登记任何新后台。
   - 唯一要改的 Rust 代码是 `src/desktop/tauri/src/plugin_kernel/builtins_tests.rs:54-56`（把内置插件数量 28 → 29，名单加入 `"ai-services"`）。注意：修改 `src/desktop/ui/features/builtins.json` 会经 `include_str!` 编入二进制，按 `src/desktop/tauri/AGENTS.md:100` 仍需跑完整 Rust 验证与 Windows try CI。
2. **避免与并发任务冲突**：
   - `c211-ai` 的 C219 正在改 `src/desktop/tauri/src/translation/provider.rs` 和 `address.rs`；
   - Windows `win-agy-3` 的 E95 即将改 `src/desktop/tauri/src/translation/ask.rs`、`mod.rs`、`rewrite.rs`、`provider.rs`、`address.rs`（可能新增存默认服务商/模型的子模块）。
   - 此时拆目录会制造大规模合并冲突，却不带来任何用户可感知收益。
3. **未来可单独纯重构**：
   - 若后续（E95 合入后）想让 Rust 模块名和前端目录对齐，可另开纯搬迁提交 `refactor(translation): split ai_services Rust module`：把 `provider.rs`、`address.rs`、`request.rs`、`stream.rs`、`ask.rs`、`rewrite.rs`、`local_models.rs` 及密钥/翻译函数搬到 `src/desktop/tauri/src/ai_services/`，`src/desktop/tauri/src/translation/` 只留 `background.rs`、`hotkey*.rs`、`placement*.rs`、`selection.rs` 和窗口命令；所有 Tauri 命令名、`#[host_service("translator.*")]` 方法名和凭据服务名 `com.tixxin.fuyu.translation` 保持原样。

### 5. 做完后「AI 服务」页归属与各处「翻译插件关着」提示怎么收

#### 「AI 服务」设置页

- 注册移到 `src/desktop/ui/features/ai-services/plugin/settings.tsx`（继续不传 `owner`，保持页面常驻）。
- `AiServicesSettingsPage.tsx`：
  - **去掉「快捷翻译关着」卡片**（`settings.translation.aiOffTitle` / `aiOffHint` 改名或删掉）。
  - 翻译关闭时：「AI 服务」页完全正常显示，不置灰，服务商、本机模型、自定义接口、模型、思考深度、看图、密钥和「岛上快问」「划词动作条」两个开关全部直接可用。
  - 若采用推荐的做法 1（`ai-services` 为 `kind: "builtin"`）：仅当 `isBuiltinEnabled(plugins, "ai-services", true) === false`（例如手动在 `plugins.yml` 停用了 `ai-services` 或 `builtins-off?only=ai-services`）时，才在顶部显示「AI 服务已关闭」恢复卡片（点击就地调用 `switchBuiltinPlugin("ai-services", true)`）、隐藏 `<DefaultService />` 并置灰两个开关；平时用户永远看不到这张卡片。
  - 若采用做法 2/3（`essential`）：直接移除卡片与 `SettingsDisabledArea`。
- `src/desktop/ui/windows/settings/pluginDisplay.ts:11`：新增 `"ai-services": "aiServices"`，顺手把 `ask` 和 `"text-actions"` 的跳转页从 `"translation"` 修正为 `"aiServices"`（C212 已把它们的开关搬去了 `aiServices`）。

#### 各处提示与插件描述收口清单

| 文件与 key | 现状 | 改后（中 / 英） |
|---|---|---|
| `src/desktop/ui/i18n/sections/settings/translation.ts`（`aiOffTitle` / `aiOffHint`） | 快捷翻译关着 / AI 服务现在由快捷翻译提供… | 做法 1 改为「AI 服务已关闭 / 打开后才能选服务、填密钥，以及使用依赖 AI 的功能。」/ "AI services is off / Turn it on to pick a service, enter keys and use features that rely on AI."（做法 2/3 直接删掉） |
| `src/desktop/ui/i18n/sections/ai.ts`（`ask.aiOff`） | 快捷翻译插件关着，快问要用它的模型 | 「AI 服务当前不可用，请检查是否已启用」/ "AI services is unavailable; check that it is turned on" |
| `src/desktop/ui/i18n/sections/ai.ts`（`actions.translationOff`） | 快捷翻译插件关着，这个动作要用它的模型 | 「AI 服务当前不可用」/ "AI services is unavailable" |
| `src/desktop/ui/i18n/sections/screenshot.ts`（`ask.aiOff`） | 翻译插件关着，打开后才能问。 | 「AI 服务当前不可用。」/ "AI services is unavailable." |
| `src/desktop/ui/i18n/sections/screenshot.ts`（`translateOff`） | 快捷翻译已关闭，打开后才能翻译截图 | 「AI 服务当前不可用，暂时无法翻译截图」/ "AI services is unavailable, so screenshots can't be translated right now" |
| `src/desktop/ui/i18n/sections/clipboardActions.ts`（`aiOff`） | 快捷翻译已关闭，打开后才能用 AI 改写。 | 「AI 服务当前不可用，暂时无法用 AI 改写。」/ "AI services is unavailable, so AI rewrite can't run right now." |
| `src/desktop/ui/features/actions/host/steps.mjs:138` | `AI is not set up: turn on Quick translation and choose a model in Settings > AI services`（C219 改后的文案） | `AI is not set up: choose a model in Settings > AI services` |
| `src/desktop/ui/i18n/sections/settings/pluginHost.ts`（`builtinNames`、`builtinSummaries`） | 无 `ai-services`；`translation` 写「划词翻译、独立翻译窗与 AI 改写，提供 translator/v1 服务」 | 新增 `ai-services`：「AI 服务」/ "AI services"，摘要「模型配置、密钥管理与 AI、翻译底层服务，提供 ai/v1 和 translator/v1 服务」；`translation` 摘要改为「划词翻译、独立翻译窗与岛内翻译页」 |
| `src/desktop/ui/windows/settings/pluginServiceStatus.ts:18` | `translation: ["translator/v1", "ai/v1"]` | 删 `translation`，新增 `"ai-services": ["ai/v1", "translator/v1"]` |
| `src/desktop/ui/features/todos/island/TodoIslandNotes.tsx:34` | `not-ready` 合并到「请先在设置 → AI 服务里配置」 | 保持不变（核对文案已指「AI 服务」） |

> 说明：各功能里的 `code === "not-ready"` 分支**不删除代码逻辑**，只改文案。即使在做法 2/3 下，安全模式、宿主未启动或第三方替换插件故障时仍可能出现 `not-ready`，保留分支能防止露出原始英文错误。

## 对外契约与兼容性

对照 `docs/architecture/contracts.md` 与 `docs/architecture/plugins/v3-progress.md` / `v3-workflow.md` 逐项核对：

### 保持 100% 不变的契约

- **服务名与定义**：`ai/v1`、`translator/v1` 的方法名、参数、返回结构、事件（`changed`）、错误码全部不变（`@fuyu/plugin-services` 零破坏）。
- **扩展点接缝**：`translator.engines`（宿主 `ctx.translatorEngines.register`）和 `packages/plugin-base/src/protocol.mjs:28` 的 `EXTENSION_POINTS` 全部不变；`@fuyu/ecdict` 等官方/第三方插件无需改代码、无需发新版本。
- **`localStorage` key 与数据格式**：`fuyu-translation-settings` 的 key 名与全部字段不变（含 C218 新增的 `reasoningEfforts` 及旧 `reasoningEffort` 迁移逻辑）；`fuyu-settings-focus` 不变；设置备份 `BACKUP_KEYS` 与跨设备同步 `src/desktop/tauri/src/sync/settings_whitelist.json` 的 `translationProvider` 可选组不变。
- **系统凭据**：服务名 `com.tixxin.fuyu.translation`、各服务商账户名与 `custom-address` 不变，升级不丢密钥、不触发 macOS 钥匙串重新授权。
- **Tauri 命令与 `#[host_service]` 方法名**：9 个 AI/翻译请求命令、8 个翻译窗口/热键命令、3 个翻译事件名、5 个 `#[host_service("translator.*")]` 方法名全部不变；`packages/plugin-services/src/generated/rust.d.mts` 不变。

### 变更的契约（须同步更新 `contracts.md` 与对外文档）

| 契约项 | 变化 | 升级 / 降级兼容性 |
|---|---|---|
| `src/desktop/ui/features/builtins.json`（内置插件清单） | 28 → 29 项：新增 `ai-services`（`kind: "builtin"`，`root: "ai-services"`，`host: "host/index.mjs"`，`background: []`，`provides: ["ai/v1", "translator/v1"]`）；`translation` 去掉 `provides` | **向前兼容**：老用户若曾关掉 `translation`（`plugins.yml` 有 `- id: translation / disabled: true`），升级后 `translation` 仍关着、新插件 `ai-services` 默认开启——正好自动生效，无需迁移。<br>**向后兼容（降回旧版）**：老版本读到 `plugins.yml` 里若没有 `ai-services` 条目则无任何影响；即便有，`builtins.mjs:135-140` 的 `leftoverSwitch` 会忽略它并仅记一条警告，不报错。 |
| 宿主状态中 `ai/v1`、`translator/v1` 的提供者插件 id | `host.services()` 的 `plugin` 字段由 `"translation"` 变为 `"ai-services"` | 第三方插件只按服务名 `ctx.services.get(aiV1)` / `ctx.services.get(translatorV1)` 与 `inject: ["translator.engines"]` 依赖，不硬编码提供者 id；文档中提及「由内置插件 `translation` 提供」之处同步更新为 `ai-services` |

### 插件平台流程核对（按 `docs/architecture/plugins/v3-progress.md`）

- **是否修改公共基座（`packages/plugin-base`、`packages/plugin-services`、`src/desktop/tauri/crates/plugin-base`）**：选推荐的做法 1 时**不修改**任何基座代码和协议定义，无需走 `v3-workflow.md`「改公共定义先单独合入」流程，也不需要发新 npm 包（只改给插件作者看的文档）。若改选做法 2，则必须先单开一个基座任务合入 `packages/plugin-base` 改动。
- **同步更新的文档**：
  - `docs/architecture/contracts.md`（内置插件清单数量与提供者、`ai/v1` / `translator/v1` 所属）
  - `docs/architecture/plugins/v3-services.md`（`ai/v1`、`translator/v1` 的提供者改为 `ai-services`；替换说明更新为 `replaces: ["translator/v1"]` 单服务让位）
  - `docs/plugins/services-and-slots.md`（同上）
  - `docs/architecture/src-map.md`（新增 `src/desktop/ui/features/ai-services/`、`src/desktop/ui/lib/ai-services/`，更新 `src/desktop/ui/features/translation/` 职责）
  - `docs/features/translation.md`、`docs/features/ask.md`、`docs/features/text-actions.md`、`docs/features/screenshot.md`（说明关掉快捷翻译不影响 AI 服务及其他 AI 功能）
  - `docs/architecture/ai-services-settings-plan.md`（头部状态备注 C213 已落地）

## 与并发和关联任务的配合（不碰它们的文件）

| 任务 | 负责会话 / 状态 | 与 C213 的关系 | 协同约定 |
|---|---|---|---|
| **C212**（#1592） | `c211-ai`，已提交在本地 `main`（`16d982c03`） | 前置任务，建好了「AI 服务」设置页和跳转 | C213 直接接管 `AiServicesSettingsPage`、`AiServiceGroup`、`LocalModelDetect`、`AiPluginRow` 并拆掉其中的 `translation` 依赖 |
| **C218**（#1607） | `c211-ai`，已提交在本地 `main`（`6476d23f6`） | 在 `storage.ts`、`AiServiceGroup.tsx`、`plugin/services.ts`、`useQuickTranslation.ts`、`useInPlaceTranslation.ts` 加上了按 `<provider>:<model>` 存储的 `reasoningEfforts` 和测试失败提示 | C213 搬迁 `storage.ts`、`AiServiceGroup.tsx`、`services.ts` 时原样保留全部 C218 逻辑、单测和回归测试 `settings-reasoning-effort.ts`；`useQuickTranslation.ts` 切到 `translator/v1` 后经 `ai-services/plugin/services.ts` 继续带 `reasoningEffort` |
| **C219**（#1608） | `c211-ai`，进行中 | 把界面外残余的「翻译设置」改指「设置 › AI 服务」，正在改 `v3-services.md`、`services-and-slots.md`、`docs/features/`、`steps.mjs`、`provider.rs`、`address.rs` | **C213 实现任务排在 C219 合入之后**，避免在同一批文档和 `steps.mjs` 上撞车 |
| **E95**（#1566） | `win-agy-3`（Windows），进行中 | 让插件宿主不传 `engine` 时读用户选的服务商和模型，而不是写死的 `deepseek`；将改前端同步代码（原 `useTranslationSettings.ts` + `api.ts`）、宿主 `host/index.mjs` 和 Rust `src/desktop/tauri/src/translation/` | 1. C213 **不拆 Rust 目录**，与 E95 的 Rust 改动零冲突。<br>2. **最佳排期**：等 E95 合入后再动 C213 的代码搬迁，一次性把 E95 新增的同步命令与宿主默认读取一起搬进 `src/desktop/ui/features/ai-services/`（同步逻辑放进 `useAiServiceSync.ts` + `plugin/runners.tsx`）。<br>3. 若 C213 先于 E95 启动：先把步骤 1–2（搬迁与拆分 `ai-services`）合入并通知 `win-agy-3` 在 `src/desktop/ui/features/ai-services/` 上做 E95；C213 预留好 `useAiServiceSync.ts` 与 `plugin/runners.tsx`，E95 只需在那里追加同步字段 |
| **C214**（#1594） | 待做，第一版不做（依赖 E95） | 按用途覆盖默认模型（翻译 / 问答与改写 / 看图） | C213 完成后，C214 直接落在 `src/desktop/ui/features/ai-services/` 与 `src/desktop/ui/lib/ai-services/storage.ts`，不再侵入 `translation/` |

## 分步实现计划与每步验收

严格遵守仓库「**搬迁和改写分开提交**」和「每完成一个可验证功能单元即提交」的约定，分成 4 步（对应 1 个实现任务，4 个小提交；也可以步骤 1–3 合一个任务，步骤 4 文档收尾）：

### 第 1 步：纯搬迁共用层 `src/desktop/ui/lib/ai-services/`（零行为变化）

提交前缀：`refactor(translation): lift shared AI service settings and providers into lib/ai-services`

- 移动并整理：
  - `src/desktop/ui/features/translation/storage.ts` → `src/desktop/ui/lib/ai-services/storage.ts`（原样保留 C218 `reasoningEfforts` 与迁移逻辑）
  - `src/desktop/ui/features/translation/useTranslationSettings.ts` → 拆出纯读写版到 `src/desktop/ui/lib/ai-services/useTranslationSettings.ts`；自定义地址（及若 E95 已合入，其默认服务商/模型）同步副作用抽到 `src/desktop/ui/features/translation/useAiServiceSync.ts`（本步先由原处继续调用，保持零行为变化）
  - 纯常量与纯校验函数（`TRANSLATION_PROVIDERS`、`DEFAULT_PROVIDER_MODELS`、`isBuiltinTranslationProvider`、`isLoopbackCustomBaseUrl`）上提到 `src/desktop/ui/lib/ai-services/providers.ts`；`createEngineRegistry` 纯工厂函数移到 `src/desktop/ui/utils/aiEngines.mjs`（配 `.d.mts`）
- 同步更新 `src/desktop/ui/windows/translation/`、`src/desktop/ui/windows/screenshot/`、`src/desktop/ui/windows/tray-menu/`、`tests/unit/tools/translation.test.mjs`、`tests/unit/screenshot/screenshot-ask.test.mjs`、`tests/unit/settings/sync-settings-whitelist.test.mjs`、`tests/regression/island/shortcut-taken.tsx` 的 import 路径。
- **验收**：
  - `pnpm test:changed` 全过（含 `feature-boundaries.test.mjs`、`translation.test.mjs`、`screenshot-ask.test.mjs`、`sync-settings-whitelist.test.mjs`）。
  - 零行为变化，`scripts/feature-boundary-allowlist.json` 保持为空。

### 第 2 步：新增内置插件 `ai-services` 并搬迁宿主与窗口服务

提交前缀：`feat(ai-services): split ai/v1 and translator/v1 into a dedicated ai-services built-in plugin`

- 清单与宿主：
  - `src/desktop/ui/features/builtins.json`：新增 `ai-services`（`kind: "builtin"`，`root: "ai-services"`，`host: "host/index.mjs"`，`background: []`，`provides: ["ai/v1", "translator/v1"]`）；`translation` 去掉 `provides`。
  - 搬迁 `src/desktop/ui/features/translation/host/index.mjs` → `src/desktop/ui/features/ai-services/host/index.mjs`（`name = "ai-services"`，继续提供 `ai/v1`、`translator/v1`、`translator.engines`）；`src/desktop/ui/features/translation/host/index.mjs` 改成空壳。
  - `src/desktop/tauri/src/plugin_kernel/builtins_tests.rs`：28 → 29，清单加 `"ai-services"`。
- 窗口服务、IPC 与设置页搬迁：
  - 新建 `src/desktop/ui/features/ai-services/api.ts`（9 个 AI/密钥/翻译请求命令，以及若 E95 已合入的新命令）；`src/desktop/ui/features/translation/api.ts` 删掉这 9 个命令，只留 8 个翻译窗口/热键命令与 3 个事件。
  - 搬迁 `plugin/services.ts`（`OWNER = "ai-services"`）、`AiServicesSettingsPage.tsx`、`AiServiceGroup.tsx`、`LocalModelDetect.tsx`、`AiPluginRow.tsx`、`useTranslatorEngines.ts`、`useAiServiceSync.ts`、`TranslationSettingsSection.css` → `src/desktop/ui/features/ai-services/`。
  - 新建 `src/desktop/ui/features/ai-services/plugin/settings.tsx`（注册 `aiServices` 页）与 `plugin/runners.tsx`（启动时同步 `customBaseUrl` 及 E95 默认选择到 Rust，归属 `"ai-services"`）；`src/desktop/ui/features/translation/plugin/settings.tsx` 删除 `aiServices` 注册。
  - `src/desktop/ui/windowServicesMap.ts`：`"translation"` → `"ai-services"`。
  - `src/desktop/ui/features/translation/useQuickTranslation.ts` 改走 `windowServices.get(translatorV1)`；`src/desktop/ui/features/translation/AiServiceLinkRow.tsx` 改走 `windowServices.get(translatorV1)` + `src/desktop/ui/lib/ai-services/providers.ts`。
  - `src/desktop/ui/windows/screenshot/useInPlaceTranslation.ts` 的 `api` import 改指 `src/desktop/ui/features/ai-services/api`。
  - `src/desktop/ui/windows/settings/pluginServiceStatus.ts`（`BUILTIN_PROVIDES`）、`src/desktop/ui/windows/settings/pluginDisplay.ts`（`BUILTIN_PAGES` 加 `ai-services`，并修正 `ask` / `text-actions` → `aiServices`）、`src/desktop/ui/i18n/sections/settings/pluginHost.ts`（中英文 `builtinNames` 与 `builtinSummaries`）。
- **验收**：
  - `pnpm test:changed` 通过，特别是：
    - `tests/unit/plugin/builtin-switches.test.mjs`（29 个内置插件、仅 `updater` 为 `essential`、双语名称齐全）
    - `tests/unit/plugin/builtins-off.test.mjs`（`translation` 和 `ai-services` 各自关闭均零残留）
    - `tests/unit/tools/translation-host.test.mjs`（拆/更名为 `ai-services-host.test.mjs` 或同步断言：关掉 `translation` 时 `ai/v1`、`translator/v1`、`translator.engines` 全部正常；第三方 `replaces: ["translator/v1"]` 自动让位且不影响 `ai/v1`，停用后自动接回）
    - `tests/unit/settings/feature-boundaries.test.mjs`（零跨 feature 引用）
    - `tests/regression/plugin/builtins-off.html?only=translation` 与 `builtins-off.html?only=ai-services` 全绿
    - `pnpm heavy -- cargo test --manifest-path src/desktop/tauri/Cargo.toml plugin_kernel::` 全绿（因改了 `builtins.json`）

### 第 3 步：移除「快捷翻译关着」卡片与收口各功能文案及测试

提交前缀：`feat(settings): keep AI services usable when Quick translation is off and update AI-off copy`

- `src/desktop/ui/features/ai-services/AiServicesSettingsPage.tsx`：去掉对 `translation` 开关的依赖；翻译关着时页面保持完整可用不置灰；仅当 `ai-services` 自身关闭时才显示「AI 服务已关闭」恢复卡片。
- 按上文清单更新 `src/desktop/ui/i18n/sections/`（`settings/translation.ts`、`ai.ts`、`screenshot.ts`、`clipboardActions.ts`）和 `src/desktop/ui/features/actions/host/steps.mjs:138`。
- 如需更新设置搜索索引，运行 `pnpm settings:index` 并检查无多余 `since: "next"` 标记。
- 更新回归页与测试：
  - `tests/regression/settings/settings-feature-off.tsx`：把原「关掉翻译后 AI 服务页置灰、出现快捷翻译关着卡片」断言改为「**关掉翻译后，侧栏不列翻译但 AI 服务页仍在，无置灰、无快捷翻译关着卡片，默认服务组与思考深度/密钥控件全部可操作**」；另补测「关掉 `ai-services` 时显示 AI 服务已关闭卡片，点开后恢复」。
  - `tests/regression/agent/ask-panel.tsx`、`text-actions.tsx`、`screenshot-ask.tsx`、`clipboard-popup.tsx`（若快照或断言含旧文案，同步更新并按 `fuyu-testing` 核对）。
  - `tests/regression/timings.json`（如需要加入 `builtins-off.html?only=ai-services`）。
- **验收**：
  - `pnpm test:changed` 通过；推 PR 前由总管跑完整 `pnpm mq:verify`（含全量 `pnpm check`、`pnpm build`、`pnpm test:regression`、`cargo test`、`pnpm build:exe`、Windows try CI）。

### 第 4 步：更新架构、插件与功能文档

提交前缀：`docs(ai-services): document ai-services built-in provider and service decoupling`

- 更新 `docs/architecture/contracts.md`、`docs/architecture/src-map.md`、`docs/architecture/plugins/v3-services.md`、`docs/plugins/services-and-slots.md`、`docs/features/translation.md`、`docs/features/ask.md`、`docs/features/text-actions.md`、`docs/features/screenshot.md`、`docs/architecture/ai-services-settings-plan.md`。
- **验收**：`pnpm check:doc-links` 与 `pnpm check:tasks` 通过。

### 真机实测清单（实现合入后在 Mac 与 Windows 开发版核对）

1. 在「设置 › 概览」关闭「快捷翻译」：
   - 翻译窗口快捷键、划词翻译快捷键、岛上翻译页和翻译顶栏按钮全部撤除；
   - 打开「设置 › AI 服务」：页面正常可编辑、无「快捷翻译关着」卡片、服务商下拉框正常列出各家与已装的 `@fuyu/ecdict`、测试连接成功；
   - 依次测试岛上快问、划词动作条（含「翻译」「解释」「总结」「改写」）、截图问 AI、截图识字后翻译、剪贴板 AI 改写、笔记生成标题、带 AI 步骤的快捷动作：全部正常工作；
   - 已安装的 `@fuyu/ecdict` 保持运行（不再停在等待 `translator.engines`）。
2. 老版本升级兼容：用一份 `plugins.yml` 里已写 `- id: translation / disabled: true` 且已保存密钥和 `reasoningEfforts` 的旧数据启动新版本，确认翻译保持关闭、AI 服务默认开启、密钥/模型/思考深度全部原样保留，macOS 不弹新的钥匙串授权。
3. 重新打开「快捷翻译」：翻译窗口、岛内翻译页、划词翻译和翻译页的「翻译用的 AI 服务」链接行全部恢复正常。

## 要用户（或总管）定的问题

1. **新内置插件的 `kind` 与第三方替换策略**：
   - 选项 A（**推荐**）：`kind: "builtin"`（默认常开，概览和插件页都不给用户放开关，和 `search` / `actions` / `messages` 一致）。零改动 `packages/plugin-base`，完全保留第三方通过 `replaces: ["translator/v1"]` 单服务替换且自动让位/接回的能力。
   - 选项 B：`kind: "essential"` + 改动开源基座 `packages/plugin-base` 增加单服务可替换声明。
   - 选项 C：`kind: "essential"`，不改基座，放弃第三方整体替换 `translator/v1`（只留 `translator.engines` 加引擎）。
2. **新内置插件 id 与目录名**：推荐 `ai-services`（目录 `src/desktop/ui/features/ai-services/`），备选 `ai`。同意用 `ai-services` 吗？
3. **Rust 模块 `src/desktop/tauri/src/translation/` 这次是否不拆目录**：推荐这次先不拆（功能零影响、避免和 C219 / E95 冲突），等 E95 合入后有需要再单独纯搬迁。同意吗？
4. **实现排期**：推荐等 C219 和 E95 合入后再开实现任务（一次把 E95 的宿主默认服务同步一起搬进 `src/desktop/ui/features/ai-services/`）；如果急着先做，也可以先落步骤 1–2 再让 E95 在 `src/desktop/ui/features/ai-services/` 上收尾。按哪种排？
5. **`useQuickTranslation.ts`（划词快捷翻译）是否顺手切到 `translator/v1`**：推荐切（既解耦 `translation/api.ts` 对 `translate_text`/`has_translation_secret` 的直接调用、让 `builtins-off` 记账彻底干净，又顺带让划词快捷翻译支持 `@fuyu/ecdict` 和第三方翻译插件）。同意吗？

## 没读到、没确认的

- **E95（Windows `win-agy-3`）的最终具体实现**尚未落地到本地 `main`，本方案对 E95 改动文件的判断基于 [E95.md](/docs/tasks/0-archive/E/E95.md) 的描述和现有代码结构；动手实现 C213 时需按 E95 实际合入的命令名和同步字段调整 `useAiServiceSync.ts` 与 `ai-services/host/index.mjs`。
- **`useQuickTranslation.ts` 切到 `translator/v1` 后**，当用户选了自定义引擎（如 `@fuyu/ecdict`）时，`translator.engines()` 里的 `hasSecret` 对离线词典为 `true`，但当前 `useQuickTranslation.ts` 里「没配密钥时写 `saveTranslationHandoff(text, "")` 并提示去配密钥」的交互需要在实现时用单测和真机验证一次，确保没有边界差异。
- **`tests/regression/shared/settingsMocks.ts` 与 `builtinsOffMocks.ts`**：`builtinsOffMocks.ts:17` 当前写死了 `id === "updater" ? "essential" : "builtin"`，若选做法 1 无需改这一行（只需确认新增的 `ai-services` 在 mock 列表里默认开启且 `settingsMocks.ts` 覆盖相关命令）；若选做法 2/3 则需把写死的 `id === "updater"` 改为读 `catalog` 的 `kind`。
- **外部/开发中的第三方 `translator/v1` 替换插件**：目前官方插件目录 `plugins/v3/official/` 下只有 `@fuyu/ecdict` 用了 `translator.engines`，没有官方插件写 `replaces: ["translator/v1"]`；自动让位与窗口侧 `replacedOnHost` 的行为依据读 `packages/plugin-base/src/host/services.mjs`、`packages/plugin-base/test/replaces.test.mjs` 和 `packages/plugin-base/src/client/window-services.mjs` 得出，没有在真岛上装一个真实第三方替换插件实测过。
- **本机未运行真岛验证**：按派活要求未触碰开发版浮屿，所有行号与行为均来自 2026-12-07 本地 `main` 源码核对。
