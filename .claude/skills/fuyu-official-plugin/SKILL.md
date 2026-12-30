---
name: fuyu-official-plugin
description: >
  ALWAYS invoke BEFORE creating, editing, testing, or debugging an official v3 plugin under
  plugins/v3/official/ (including a small fix, UI tweak, setting addition, or screenshot refresh).
  Do NOT edit files in plugins/v3/official/ without loading this skill first. Do NOT invoke for
  built-in features under src/desktop/ui/features/, the Rust plugins of Fuyu Next under
  src/fuyu/plugins/ (fuyu-next), frozen v2 market files under plugins/packages/, or
  plugin host/SDK work under packages/.
  触发：开发官方插件、改天气插件、完善插件、加个官方插件、插件在 dev 没更新、热重载官方插件、插件截图、官方插件发版准备、上架官方插件、自动上架插件。
---

# 开发与调试官方插件（`plugins/v3/official/`）

做完的标准：代码在用户的 DEV 岛上已切到 `source: dev` 实时热重载生效，通过插件自检与官方插件套件测试，源码目录无构建残留，版本/文档/截图同步更新，升了版本号的写进汇报，合入后由推手上架。质量标准见 `docs/plugins/official-quality.md`，平台服务与插槽见 `docs/plugins/services-and-slots.md`。

## 第一步：开工即挂进 DEV 岛持续热重载（用户定）

`pnpm tauri dev` 只监听 `src/desktop/ui/features/` 下的内置插件；官方市场插件若在 DEV 岛装过市场版，`plugins.yml` 里是 `source: market`，直接改仓库源码不会生效。

开工修改 `plugins/v3/official/<名>/` 时，立即在后台启动常驻热重载（daemon 模式，不要在提交前杀掉，留给用户实时预览）：

```bash
pnpm plugin:dev <名>
```

- 自动定位本机活跃的 `com.tixxin.fuyu.lane-*/plugins-v3`（也支持 `--lane <n>` 或 `--dir <路径>`），把 `plugins.yml` 切到 `source: dev` 并持续监听 `src/` 和 `package.json` 自动重编，DEV 宿主检测到产物更新后自动热重载。
- 产物默认写到 `node_modules/.cache/fuyu-plugin-dev/<名>`，不往源码目录写 `build/` 或 `dist/`；`--out` 别指到系统临时目录，macOS 会清掉三天没碰的文件，开发版里这个插件就会报「there is no package.json」启动失败。
- 仅切一次不常驻时加 `--once`；要切回已安装的市场版加 `--market`；移除登记加 `--clean`。

## 必须守的边界与常见坑

- **源码目录禁留 `dist/` 和 `build/`**：`tests/unit/plugin/official-plugins-v3.test.mjs` 会直接断言它们不存在。调试构建一律经 `pnpm plugin:dev` 或 `--out <源码目录以外的目录>`。
- **样式主题与颜色**：颜色只用 `--fuyu-plugin-*` 变量或 `light-dark(#hex, #hex)`；`light-dark()` 内不要写 `rgba()` / `hsl()`（官方插件 CSS 校验按无嵌套括号剥离 `light-dark(...)`，带括号会误报硬编码颜色）；禁止裸 `#hex`、`rgb()`、`hsl()`。
- **面板布局与无滚动条**（`docs/design/panel-layout.md`）：岛页根容器须 `box-sizing: border-box; height: 100%; min-height: 0; overflow: hidden;` 撑满面板，顶栏 `flex: none`，主列表 `flex: 1; min-height: 0; overflow-y: auto; overscroll-behavior: contain;`（禁止写死主列表 `max-height` 造成双重滚动），宽面板多区块优先横排；岛内 CSS 禁止 `scrollbar-width: thin|auto`、`scrollbar-color` 与可见 `::-webkit-scrollbar`（滚动区成对写 `scrollbar-width: none` + `::-webkit-scrollbar { display: none; }`，`pnpm run check:plugins` 强制拦）。
- **宿主与窗口限制**：
  - 联网经 `ctx.http.fetch`（声明 `http` 为可选或必需注入，并在 `fuyu.network` 列出全部域名），加 `AbortSignal.timeout(...)` 防断网挂死。
  - 定时在宿主侧用 `ctx.setTimeout` / `ctx.setInterval`，禁用全局 `setTimeout`、`setInterval`、`addEventListener`（插件 `eslint.config.mjs` 用 `@fuyu/plugin-cli/eslint` 的 `recommended` 拦截，和第三方模板同一份）；**窗口侧没有 `ctx.setTimeout`**（调用会抛 `cannot get property "setTimeout" without inject`），窗口侧 React 钩子里若必须延时防抖，用 `eslint-disable-next-line fuyu/no-unmanaged-timer -- <原因>` 调浏览器 `setTimeout` 并在 `useEffect` 清理里 `clearTimeout`。`fuyu/review-sensitive` 警告（`child_process`、`homedir()` 等，审核会标黄）确实要留的，同样写 `eslint-disable-next-line fuyu/review-sensitive -- <原因>`，官方插件 lint 保持 0 警告。
  - **绝不把 Cordis `ctx` 当 React prop 传给子组件**：`ctx` 是 Proxy，React 开发态读 `prop.$$typeof` 会抛 `cannot get property "$$typeof" without inject` 把设置页/岛页直接弄崩；只传纯数据和回调函数。
  - 密钥存 `secrets/v1`，绝不写进 `config.json`。
- **默认克制与老数据兼容**：新增提醒、收起条展示或额外外连（如 AQI）对新装默认关；升级时无损迁移老版 `config.json` 与 `cache.json`，不覆盖老用户已开启的项；设置即改即生效，不放保存按钮。
- **双语、窄面板与刘海**：全部用户文案含简体中文和英文；有收起条的插件注意窄空间与 `.island__notch-wing`（刘海两翼自动收敛，避免被挤进 `+N`）。
- **代码规模与无注释**：遵守根 `AGENTS.md`（`.ts/.tsx/.mjs` ≤ 400 行，`.css` ≤ 500 行，源码与测试不写注释）。

## 改完后的核对与交付

1. **版本与文档**：功能改动升次版本、修 bug 升修订号（`package.json`），同步更新 `CHANGELOG.md`（中英）和 `README.md`（中英，含新增设置、插槽和联网说明）。
2. **截图刷新**：若岛页或收起条视觉有变化，更新 `shots/sample.ts` 后在仓库根运行并目视检查生成的 PNG：
   ```bash
   node packages/plugin-cli/bin/fuyu-plugin.mjs shots plugins/v3/official/<名> --no-cover
   ```
3. **验证命令**（开发中和提交前不跑，推手上架市场前跑，全过再上架）。改了权限、注入或 `package.json` 清单的，先 `grep -rln <插件名> tests/unit/plugin/`：那里有写死期望列表的测试，`test:changed` 不一定挑得到，要一起改、一起跑。
   - 插件目录内：`pnpm typecheck && pnpm lint`（0 错误、0 警告；本机配了远程机器时门禁拦本机 lint 和 tsc，在插件目录写成 `node ../../../../scripts/heavy/heavy.mjs -- pnpm lint`，插件的 `package.json` 没有 `heavy` 脚本）
   - 严格上架校验（插件目录内）：`node ../../../../packages/plugin-cli/bin/fuyu-plugin.mjs check --official --market --strict`（0 错误、0 告警）
   - 仓库根单测与行数：`pnpm heavy -- node --test tests/unit/plugin/official-plugins-v3.test.mjs tests/unit/plugin/plugin-cli-lint.test.mjs <该插件单测>` + `pnpm check:size`
   - 一个 ESLint 进程跨多个插件目录（如在仓库根 `eslint plugins/v3/official`）会报 `tsconfigRootDir` 冲突，以各插件目录内的 `pnpm lint` 为准。
4. **确认 DEV 岛热重载输出**：核对后台 `pnpm plugin:dev <名>` 最近一次重编无报错，告知用户 DEV 岛已实时生效。
5. **合入 `main` 后由推手上架市场（用户定）**：干活的会话提交后就停，在汇报里写明哪个插件升到了哪个版本。改动合入 `TixXin/fuyu` `main` 后，推手不用再问用户，直接运行：
   ```bash
   pnpm plugin:publish-official --yes
   ```
   脚本会对比 `origin/main` 与 `TixXin/fuyu-plugins`，自动在临时目录补齐/追加 `plugins/v3/fuyu/<名>.json`（有 `packages/` 变动时同步更新 `market/v3/tools.json`）、开上架 PR，然后在前台等必需检查（几分钟）通过后直接合并：GitHub 的自动合并在这个仓库上没触发过，只开着当兜底，所以别把命令放后台就结束回合。合入后由 `fuyu-plugins` 的 `Publish v3` 自动打包、签名并更新 `index.v3.json`。
   - 检查挂了脚本以退出码 1 打出 PR 地址：修好 PR 分支后重跑同一条命令，它认出已开的上架 PR 会接着等检查再合。PR 在等的时候改了 `fuyu-plugins` 的规则集（如审批数），也重跑一次：改设置不会唤醒 GitHub 的自动合并。
   - 还是合不了（环境限制 `gh pr merge`）就把 PR 地址附在汇报里请用户点合并。
