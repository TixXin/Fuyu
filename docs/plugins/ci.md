# 自动检查和代码规则

`create-fuyu-plugin` 新建的项目带两样东西，让问题在推上去之前、而不是提交上架之后才冒出来：

- `.github/workflows/ci.yml`：在 GitHub Actions 上跑类型检查、代码规则、测试和 `check`，推版本标签时打包并试跑上架；
- `eslint.config.mjs` 里的 `fuyu-plugin/eslint`：插件代码的规则，名单和[审核](review.md)的扫描是同一份。

## 工作流

每次开 PR、推送到 `main`，在最新的 Node LTS 上：

```bash
npm ci                 # 照 package-lock.json 装，和市场构建一样
npm run typecheck
npm run lint
npm test --if-present
npm run check          # 会被市场拦的东西，不运行插件
```

`npm ci` 要锁文件：`npm install` 之后把 `package-lock.json` 一起提交（市场构建本来也要它，见[发布](publish.md#上架之前)）。

推一个 `v<版本号>` 的标签（如 `v0.2.0`），在上面这些都过了之后再做三件事：

1. 核对标签和 `package.json` 的 `version` 一致，不一致就停；
2. `npm run package` 打出 `build/<作用域>-<名字>-<版本>.fuyu`，作为这次运行的构件上传，在 Actions 那次运行的页面上下载，可以先手动装上试；
3. `fuyu-plugin publish --dry-run`：跑一遍 `check --market`，核对这个提交在 GitHub 上、市场里还没有这个版本、插件在仓库里的位置没变，打出要提交的文件和 PR 标题，什么都不改。

工作流里**不放任何密钥**。`publish` 要用作者私钥签名，这里用 `fuyu-plugin keygen` 为这次运行临时生成一把，用完即弃，所以试跑的输出里公钥不是你的、老插件还会多一条「新密钥」的提醒，这两处不用管。真正上架仍在自己电脑上用自己的密钥跑 `fuyu-plugin publish`（见[一条命令上架](publish.md#一条命令上架)）。`.fuyu` 构件也不签名；要带作者签名的包，在本机 `fuyu-plugin pack --sign`。读市场仓库用的是 Actions 自带的 `GITHUB_TOKEN`，权限只有 `contents: read`。

从浮屿源码仓库里建的项目（依赖是 `file:` 指向本机的路径，CI 装不上）不带这个工作流。老项目要加，把新项目里的 `.github/workflows/ci.yml` 复制过去；`package.json` 里要有 `typecheck`、`lint`、`check`、`package` 这几个脚本。

## 代码规则

插件随时会被关掉、重新加载，它加的东西要跟着它一起走。`fuyu-plugin/eslint` 把这些规则做成 ESLint 插件，新项目的 `eslint.config.mjs`：

```js
import tseslint from "typescript-eslint";
import fuyu from "fuyu-plugin/eslint";

export default tseslint.config(
  { ignores: ["build/**", "dist/**", "node_modules/**"] },
  { files: ["**/*.{ts,tsx,mts,js,jsx,mjs}"], extends: [tseslint.configs.recommended] },
  ...fuyu.configs.recommended,
);
```

ESLint 本身仍是你项目的开发依赖，`fuyu-plugin` 不依赖它。老项目把 `eslint.config.mjs` 换成上面这样，就能跟着 SDK 拿到新规则，不用再自己抄一份 `no-restricted-*`。

`configs.recommended` 里有两段：前三条规则管插件代码，报错，`tests/`、`test/` 和 `*.test.*`、`*.spec.*` 不管（测试不在插件里运行）；`review-sensitive` 管所有文件，只警告。某一处确实需要，就在那一行上面写 `// eslint-disable-next-line fuyu/<规则> -- 原因`。

### no-unmanaged-timer

不用裸的 `setTimeout`、`setInterval`、`setImmediate`（包括 `window.`、`globalThis.`、`self.` 上的）。插件停了它们还在跑。宿主部分用 `ctx.setTimeout`、`ctx.setInterval`、`ctx.sleep`，随插件一起停；窗口要定时更新，由宿主用 `ctx.host` 推过去。只在类型里出现的（`ReturnType<typeof setTimeout>`）和自己声明的同名变量不算。

### no-unmanaged-listener

不用 `addEventListener`（全局的和任何对象上的）。插件停了监听还在。改用 `ctx.host.on`、服务的 `on()`，或者 React 的 `onClick` 这类属性。

### no-injected-style

不自己往页面里加样式：`document.createElement("style" | "link")`、`document.head`、`adoptedStyleSheets`、`insertRule`、`new CSSStyleSheet()`。`import "./styles.css"`，构建会在插件运行时加上、停下时拿掉。

### review-sensitive

[审核](review.md#黄档)会标黄、要维护者读过才批的写法，写代码时就提醒你：`eval` 和把字符串当代码的 `setTimeout("…")`、`new Function`、导入 `child_process` 或 `vm`、`process.binding` / `process.dlopen`、用户主目录和临时目录（`homedir()`、`tmpdir()`、`userInfo()`、`process.env.HOME` 这类）、参数不是字面量的 `import()` 和 `require()`。插件确实要用就留着，在上架的 PR 里说明为什么。每条警告末尾的 `(review:sensitive, <种类>)` 就是 `fuyu-plugin check` 和审核报告里的编号和种类。

审核还会看字符串里的绝对路径、`..`、浮屿的数据目录、拼出来的网址和混淆迹象，这些不进代码规则，`npm run check` 会报。

## 规则和审核用同一份名单

什么算违规写在一处：浮屿仓库的 `packages/plugin-review/src/rules.mjs`。审核扫描（`fuyu-plugin check`、`fuyu-plugin review`、市场 CI）和 `fuyu-plugin/eslint` 都从这里取名单和说法，改一处两边一起变，不会出现「本地 lint 过了、审核却标黄」的情况。

## 官方插件与模板门禁（`check:plugins`）

在浮屿仓库内开发官方插件（`plugins/v3/official/*`）或改动脚手架模板（`packages/create-plugin/template`）时，`pnpm check` 会自动运行 `pnpm run check:plugins`（`scripts/check/check-plugins.mjs`），在静态阶段拦住深浅色主题和多语言退化；第三方插件同样建议照这份清单自查：

| 检查项 | 规则与报错原因 |
|---|---|
| **令牌契约同步** | `@fuyu/plugin-base/tokens`（`tokens.mjs`）、`client/tokens.css`、宿主 `PluginSlot.css` 与 `shots/harness.mjs` 声明的 36 个 `--fuyu-plugin-*` 令牌和 `.plugin-slot` `color-scheme` 必须完全一致 |
| **样式必须使用设计令牌** | 有窗口界面的插件样式表必须消费至少一个 `--fuyu-plugin-*` 变量（见[插槽主题变量](services-and-slots.md#插槽主题变量slot_theme)） |
| **禁止裸色值与假双色** | 禁止在 `light-dark()` 或 `.island-light` / `[data-theme="light"]` 覆盖之外写 `#hex`、`rgb()`、`hsl()`、`white`、`black`；禁止两端完全相同的 `light-dark(a, a)`；禁止 `var(--fuyu-plugin-*, <硬编码单色>)` 回退 |
| **禁止依赖宿主私有变量与系统主题** | 样式表只允许引用 `--fuyu-plugin-*` 和本插件自己定义的 `--*` 局部变量；禁止 `@media (prefers-color-scheme: ...)`、`color-scheme: light dark`，以及只写 `color-scheme: dark` 却不配浅色覆盖 |
| **中英文元数据齐全** | `package.json` 的 `fuyu.displayName` 与 `fuyu.description` 必须同时具备非空的 `zh-CN` 和 `en` |
| **响应浮屿界面语言** | 有窗口界面的插件源码必须读取 `ctx.locale`（或 `usePluginLocale` / `createPluginLocaleClient`）；禁止直接读取 `localStorage["fuyu-locale"]`，禁止在模块顶层用 `navigator.language` 冻结静态文案对象 |
