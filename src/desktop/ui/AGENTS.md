# 前端规则（src/desktop/ui/）

适用于 `src/desktop/ui/` 下的桌面端界面代码，在根目录 [AGENTS.md](../../../AGENTS.md) 的基础上补充前端细则。各文件从旧位置迁到新位置的映射见 [docs/architecture/history/migration-map.md](../../../docs/architecture/history/migration-map.md)。

## 目标结构

```text
src/desktop/ui/
├── main.tsx        # 唯一入口：按 ?window= 动态加载 windows/ 下对应的根组件，每个窗口只加载自己的代码（不要改回静态导入）；每个窗口的内容都包在同一个错误边界里（components/window-crash/），新窗口不用另加
├── windows/        # 每个 Tauri 窗口一个目录，只负责组合与窗口级行为
├── features/       # 业务领域，每个领域自包含
├── components/     # 与领域无关的通用 UI
├── lib/            # 有副作用的通用基础设施，例如 localStorage 安全读写
├── utils/          # 无副作用的纯函数（文本测量、颜色、日期、数值）
├── i18n/           # 类型化多语言字典与 Provider，文案按分区放在 sections/
├── styles/         # 全局 CSS：变量、基础样式、字体
└── assets/         # 品牌图标、字体及其许可证
```

每个窗口、功能和通用目录各放什么、入口文件在哪，在 [docs/architecture/src-map.md](../../../docs/architecture/src-map.md)。那份是用来查的：动一个目录前搜它那一行（`grep -n "<目录名>/" docs/architecture/src-map.md`），不用整份读；新增、移动、删除目录或目录职责变了，在同一提交里改它。几条不查地图也要守的：

- 岛的外壳（`windows/island/`）不 import 功能（`plugin-kernel` 除外，边界测试查）：功能的界面在 `features/<领域>/plugin/` 里注册插槽项，接线写进它的 runner，影响岛形状的往贡献表里交（规则见 `docs/architecture/plugins/v3-boundary.md`「岛的贡献表」）。
- 功能的设置页和注册写在功能里（`features/<领域>/plugin/settings.tsx`），不加进 `windows/settings/`；设置页都用 `components/settings/` 的分组列表（组、行、开关行、滑块行等）。设置行说明遵循 `docs/design/settings-row-hints.md`：静态补充说明传 `hint`（标题旁 `ⓘ` 悬浮气泡），复读标题的说明直接删，`description` 仅限动态状态、报错、权限或风险提示。
- 新的岛屿设置（`fuyu-settings`）加在 `lib/settings/` 里按用途分的文件（范围、首次启动值、按领域读取，文件名见地图 `lib/` 那一行），`settings.ts` 只做入口。

单个 feature 目录的标准组成（按需创建，不需要的文件不建）：

```text
features/<领域>/
├── <Name>Panel.tsx / <Name>.tsx   # 组件，每个文件一个主组件
├── use<Name>.ts                   # 领域状态与副作用 hook
├── api.ts                         # 本领域全部 invoke / listen 的类型化封装、事件名常量、与 Rust 对应的类型
├── storage.ts                     # 本领域的 localStorage key 与 load / save / normalize
├── types.ts                       # 本领域共享类型（类型较少时可省略，直接写在使用处）
├── <纯逻辑>.ts                     # 可单测的纯函数，例如 markdown.ts、shortcut.ts
├── host/                          # 内置插件的宿主部分（插件平台第 3 版，跑在 Node 里）：入口登记在 src/desktop/ui/features/builtins.json；可以 import 本领域的纯函数，不能 import 浏览器的东西和 @tauri-apps/api（pnpm lint 会拦，规则在 eslint.config.js），数据写 ctx.dataDir；规则见 docs/architecture/plugins/v3-builtins.md「内置插件的宿主部分怎么写」
├── plugin/                        # 内置插件的窗口部分（由 windows/ 和 main.tsx 的 glob 收集，按拥有者挂在插槽与窗口服务表上，插件关闭时一并撤除）：owner.ts（插件 id 常量）、island.tsx（岛页面、页头按钮、收起条、刘海提醒）、runners.tsx（不画界面的岛接线与贡献上报）、settings.tsx（设置分类、分节、快捷键分节与设置窗口 runner）、services.ts（窗口服务注册）
└── <Name>.css                     # 与组件同名的样式文件
```

`features/messages/` 下的 `mail/MailPanel.tsx`、`qq-notifications/QQNotifications.tsx`、`wechat/WeChatReminders.tsx`采用的就是"领域 hook + 面板 + 控件"的组织方式，invoke 调用和存储 key 在各自的 `api.ts` 与 `storage.ts`，可作为样板。

## 分层与依赖方向

```text
main.tsx → windows/ → features/ → components/、lib/、utils/、i18n/、styles/
```

- 只能向右（向下）依赖，下层不得 import 上层。`components/`、`utils/` 不得依赖任何 feature。
- `utils/` 只放纯函数，不依赖 React、Tauri、DOM 和 `localStorage`。
- feature 之间不直接 import：共享的类型、函数和样式上提到 `lib/`、`components/`、`utils/`，运行时要调别的功能走服务（插件平台第 3 版，见 `docs/architecture/history/v3-phase3-plan.md`「关键设计」第 4 条）。`tests/unit/settings/feature-boundaries.test.mjs` 检查 feature 之间、`lib/`、`components/`、`utils/` 到 feature 的 import，以及 feature 到 `windows/` 的 import；`scripts/check/feature-boundary-allowlist.json` 已清零，不得新增白名单记录。
- `windows/` 负责组合 feature、处理窗口级状态（折叠/展开、尺寸、面板切换），不写领域逻辑。

## 边界收口

- **IPC**：`invoke`、`listen` 只出现在各目录的 `api.ts` 中。组件和 hook 调用 `api.ts` 导出的类型化函数，不直接写命令名字符串。
  - `api.ts` 中与 Rust 结构对应的类型，尽量和 Rust 结构同名，不写注释标明对应关系。
  - 事件名定义为常量，与 Rust 侧常量保持一致。
  - `listen` 返回的取消函数必须在组件卸载时调用，并处理"Promise 尚未 resolve 就已卸载"的情况。
- **持久化**：`localStorage` 只在各目录的 `storage.ts` 中读写，统一通过 `lib/` 中的安全读写函数完成。`src/desktop/ui/i18n/index.ts` 中的语言偏好属于存量例外，已有测试覆盖。
  - load 函数必须容错：JSON 解析失败、字段缺失、旧格式数据都要回退到默认值，不能抛出异常。
  - key 名和数据格式属于对外契约，见根目录规则。格式需要演进时，在 normalize 中兼容旧数据。

## 文件与命名

- 组件文件用 `PascalCase.tsx`，hook 用 `useXxx.ts`，其他模块用 `camelCase.ts`，目录用 `kebab-case`。
- 一个 `.tsx` 文件只导出一个主组件；仅被它使用、且不超过约 50 行的小子组件可以放在同一文件。
- 不含 JSX 的逻辑不放进 `.tsx` 文件。
- 统一使用具名导出；`App` 根组件等存量的默认导出在迁移时一并改为具名导出。
- 行数上限见根目录规则。另外有两条软性上限，代码评审时检查：单个组件函数不超过 200 行，单个 hook 不超过 150 行。

## 组件与状态

- 单个组件的 `useState` 超过 8 个时，把相关状态抽成自定义 hook 或改用 `useReducer`。
- 一个 `useEffect` 只做一件事。订阅、定时器、监听器必须返回清理函数。
- 能由现有状态计算出来的值，直接计算或用 `useMemo`，不要用 effect 把一个 state 同步到另一个 state。
- 状态共享按以下顺序选择：props 下传 → 提升到共同父级的 hook → React Context。Context 只用于语言、主题这类全局低频数据。不引入第三方状态管理库。
- 主窗口在展开时有性能约束（见 `docs/investigations/performance/expansion-performance.md`）。高频更新的状态（音频电平、计时器等）应放在叶子组件或独立 hook 中，避免带动整个窗口重渲染。
- 类型禁止使用 `any`；外部数据先当作 `unknown`，经过校验或 normalize 后再使用。

## 样式

- 组件的样式放在同目录、同名的 `.css` 文件中，由组件自己 `import`。
- 全局样式只放在 `styles/` 下：`tokens.css`（CSS 变量：颜色、圆角、间距、字号）、`base.css`（重置与基础元素）、`fonts.css`。
- class 名使用领域前缀（如 `todo-`、`media-`、`clipboard-`、`mail-`），新增 class 不得与已有 class 冲突。搬迁时保持原 class 名不变。
- 颜色、圆角、间距优先使用 CSS 变量，不新增散落的硬编码值。
- 岛屿有深色和浅色（`.island-light`，在 `tokens.css`）。文字、底色、边框的颜色不写死：中性色写 `rgba(var(--overlay-rgb, 255, 255, 255), a)`，状态色写 `var(--error-text, 原值)`、`--warning-text`、`--mint-text`、`--info-text`，深色岛保持原值，浅色岛用 `tokens.css` 里的值；只适合某一种底色的颜色写在 `.island-light` 规则里。`pnpm check:colors` 拦新增的写死颜色；`pnpm test:regression` 把每个回归页切成浅色岛量文字对比度（`scripts/regression/regression-contrast.mjs`），确有理由的例外记在 `tests/regression/contrast-allowlist.json`。
- 保持现有视觉语言：悬浮岛、紧凑面板、透明背景、清晰的控件状态。界面方向以 `docs/design/README.md` 为准；展开面板与侧边抽屉页面一律不显示原生滚动条，根容器用 `height: 100%; min-height: 0; overflow: hidden;` 配合固定顶栏与弹性内容区合理排布，详见 `docs/design/panel-layout.md`；给岛内面板加或改视图 / 布局 / 排序 / 显示方式切换控件前先加载 `fuyu-view-controls` skill（规范本体见 `docs/design/view-controls.md`）。
- 图标使用 lucide-react，不手写图标库已有的 SVG。
- 无障碍：能用键盘到达的控件要有 `:focus-visible` 样式（鼠标操作时 `base.css` 会隐藏按钮的焦点框）；只有图标的按钮写 `aria-label`。新的 `animation` 要在同一个文件里加 `@media (prefers-reduced-motion: reduce)` 停掉或改成不动的形式（`tests/unit/island/reduced-motion.test.mjs` 会检查）；`transition` 已由 `base.css` 统一处理。曲线、时长档位和减少动画的目标见 `docs/design/motion.md`，加或改动画前加载 `fuyu-motion` skill。

## 多语言

- 所有用户可见文案，包括 `aria-label` 和 `title`，都通过 `useTranslation()` 取得，不硬编码。
- 新增文案只改对应分区文件 `i18n/sections/<分区>.ts`（设置页文案在 `i18n/sections/settings/<子分区>.ts`）：同一个文件里有类型、`zhCN` 和 `en` 三处，由类型检查保证没有遗漏。只有新增整个分区时才需要改 `i18n/types.ts` 和 `locales/*.ts` 这几个汇总文件。
- 岛窗口只加载核心文案 `i18n/locales/core-zh-CN.ts`、`core-en.ts`：`t.settings` 在岛上只有 `coreSettings` 列的几个分区，别的在运行时是 `undefined`，而类型检查照样通过。岛上会跑的代码（`features/*/island/`、`plugin/runners.tsx`、岛上的面板）用已有的核心分区，或把分区加进两份 `coreSettings`。
- 用户输入的内容（待办、笔记、预设名、消息原文）保持原样，不翻译。原生命令的错误用 `useErrorText()`（`src/desktop/ui/i18n`）转成文字：带 code 的按界面语言显示（`sections/errors.ts`，D15），外部服务的原话和还没迁移的字符串原样显示；不要 `String(error)`。没有 React 的地方（日志）用 `utils/error.ts` 的 `getErrorMessage`，得到英文。

## 测试

这一节只记写法约束；要不要写测试、断言写成什么样、快照和失败怎么判断，先加载 `fuyu-testing` skill。

- 纯逻辑写在不含 JSX 的 `.ts` 文件中，由 `tests/unit/*.test.mjs` 用 `node:test` 覆盖。
- Node 直接加载 `.ts` 源码，所以被测模块必须满足：
  - 运行时的相对导入写完整的 `.ts` 扩展名（纯类型导入用 `import type`，可以不写扩展名）；
  - 只使用可擦除的 TS 语法，不用 `enum`、`namespace`、构造函数参数属性。
- `tests/unit/release/updater-controller.test.mjs` 和 `tests/unit/island/island-automation.test.mjs` 用 `vm` 加载源码，并按 import 路径注入 mock。修改这些被测模块的 import 时，必须同步更新测试里的 mock 表。
- 移动被测模块时，同步更新 `tests/` 中的导入路径，并确认测试通过。
- 浏览器回归页 `tests/regression/*.html` 用于检查界面和数据兼容性：`pnpm test:regression` 自动跑全部页面（新增页面时把它和启动检查的查询参数加进 `scripts/regression/run-regression.mjs` 的 `PAGES`，结果写成 `<html data-test-result>` 或 `#results` 中的 PASS / FAIL 行）；也可以在 `pnpm dev` 启动后打开 `/tests/regression/<name>.html` 手动查看。设置窗口在 Tauri 之外打开会是空白，看设置页用 `settings.html`（`?page=<分类>` 直接打开某一页）。设置页的 mock 在 `tests/regression/shared/settingsMocks.ts`，`settings.html`、`settings-search.html`、`settings-search-index.html` 和 `settings-feature-off.html` 共用。设置窗口的搜索按设置行查找，行来自 `src/desktop/ui/windows/settings/searchIndex.json`：新增、删除或改名设置项（`SettingsRow` 及开关、滑块、数字行）后运行 `pnpm settings:index` 重新生成并一起提交，脚本会对照上一个发版 tag 自动为新增顶层行标记 `since: "next"` 写进 `whatsNewIndex.json`（无需手写 `since`；纯改名或不想标 NEW 时写 `since="off"`，需要强制标缩进子项时写 `since="next"`）；不是设置的行（插件、主机、预设这类数据，空列表的说明）给 `SettingsRow` 传 `searchable={false}`。回归页不经过 `main.tsx`，新增回归页时要自己导入 `src/desktop/ui/styles/tokens.css`，否则组件样式中的变量无法解析。回归页的 `.tsx` 由 `tests/tsconfig.json` 做严格类型检查（`pnpm check` 中的 `check:tests-types`），修改组件属性或 `api.ts` 类型时要同步更新回归页中的 mock。

## 新增 Tauri 命令清单

1. Rust 侧实现命令，加进所在模块的 `tauri_commands!`（由 `lib.rs` 的 `collect_commands!` 汇总，见 `src/desktop/tauri/AGENTS.md`「lib.rs 与模块组织」）。
2. 在对应 feature 的 `api.ts` 中添加类型化封装和返回类型。
3. 如果用到插件或核心权限，更新 `src/desktop/tauri/capabilities/default.json`。
4. 运行 `pnpm build` 和 Rust 侧要求的验证。
