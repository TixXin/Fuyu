# Fuyu 插件概览

> 这一套文档只讲 **Fuyu**（正式版，Tauri + WebView）的第 3 版插件，用 TypeScript 和 React 写。给 **Fuyu Next**（纯 Rust + GPUI）写第 4 版插件，看[另一套文档](next/README.md)。两边的插件不通用。

## 插件是什么样的

- **只有一种插件：完整插件。** 插件跑在浮屿里，和浮屿同权：能读你的待办、剪贴板，能读写文件、运行程序。没有通用的权限表；少数高风险能力（审批裁决、系统控制、模拟键盘输入这类）要在 `fuyu.permissions` 里声明，并由用户在插件详情里授权。第三方插件联网只放行 `fuyu.network` 声明的域名；读写文件和运行程序不受限制。
- **用 TypeScript 或 JavaScript 写。** 后台逻辑在浮屿启动的一个 Node 进程（宿主）里运行，可以用 Node 的接口；界面用 React 写，放进岛屿、设置窗口上预留的位置（插槽）。插件经 `ctx` 用浮屿提供的服务，也可以提供服务、替换内置功能。
- **清单就是 `package.json`**，浮屿的字段放在 `fuyu` 下。安装包是 `.fuyu` 文件，内容是 zip，双击打开安装确认。
- **市场从源码构建。** 作者把一个提交号交给官方市场 [`TixXin/fuyu-plugins`](https://github.com/TixXin/fuyu-plugins)，市场按这个提交的源码构建出 `.fuyu`，用户装的就是市场构建的包。每个版本都要维护者批准才上架，上架 3 天后才自动更新到用户那里。

这套插件平台的底座单独开源了：[tauri-cordis](https://github.com/TixXin/tauri-cordis)（MIT）。想在自己的 Tauri 应用里做同样的插件体系，或者想看宿主、服务、插槽是怎么实现的，去那边看。

插件读写文件和运行程序拦不住，所以**市场的审核仍是主要防线**，签名、冷静期、撤销都是辅助。每一项管得住什么、管不住什么，见[市场规则](market-rules.md#每项保护管什么不管什么)。

## 开始写

```bash
npm create fuyu-plugin@latest
```

脚手架（npm 上的 `create-fuyu-plugin`）从五个模板里选一个（岛上页面、统一搜索里的命令视图、搜索来源、剪贴板动作、桌面组件）生成 TypeScript 项目，命令行 `fuyu-plugin`（npm 上的 `fuyu-plugin`）负责开发联调、构建、打包、检查和签名。开发时在插件文件夹里跑 `fuyu-plugin dev`，它把插件登记进正在运行的浮屿，改了自动重新构建，见[命令行](cli.md)。第一次写，跟着[从零做一个插件](first-plugin.md)做一遍；想让 AI 代写，浮屿 设置 → 关于 → 插件系统 里能复制一段提示词。

## 想做什么

| 想做什么 | 看哪一篇 |
|---|---|
| 在岛上加一页，或在收起条上放一个读数 | [服务、接缝与插槽参考](services-and-slots.md#插件的岛页面islandpagev1) |
| 让用户改设置 | [设置表单](services-and-slots.md#四打开自己的设置ctxsettingsopen) |
| 记住数据、存密钥 | [存密钥](services-and-slots.md#存密钥secretsv1) |
| 读待办、剪贴板、AI 会话 | [公开服务](services-and-slots.md) |
| 往搜索、翻译、歌词里加一个来源 | [扩展接缝](services-and-slots.md#二9-个扩展接缝seam多加一个来源--引擎--动作) |
| 插件没启动、点了没反应 | [调试插件](debugging.md) |
| 发给别人用 | [发布](publish.md) |

## 读哪一篇

| 文档 | 内容 |
|---|---|
| [从零做一个插件](first-plugin.md) | 教程：建项目，写宿主部分和岛上的一页，改清单，自查；也讲怎么让 AI 代写 |
| [清单和安装包](package.md) | `package.json` 的字段、`.fuyu` 包里有什么、有哪些限制、三种装法，以及[跨平台与 macOS 差异](package.md#跨平台与-macos-差异) |
| [文件处理器](file-handlers.md) | `fuyu.fileHandlers`：让插件处理拖进岛的文件和系统「打开方式」、右键菜单送来的文件；命令怎么收参数、浮屿写了哪些注册项、怎么清掉 |
| [命令行](cli.md) | `fuyu-plugin`：源码怎么放、开发联调（`dev`）、构建、打包、检查、图标、截图、市场预览、比较版本、签名 |
| [报错编号](errors.md) | `check` 等命令报的每个编号（`[engines]`、`listing:readme` 等）是什么意思、怎么改，编号的规则 |
| [调试插件](debugging.md) | 改了自动重新加载、终端里看日志和状态、`logs`、用 Chrome 或 VS Code 打断点、界面在浏览器里调、常见问题 |
| [测试插件](testing.md) | `fuyu-plugin test` 和 `fuyu-plugin/testing`：在内存里的真宿主上跑插件，假网络、假时钟、假服务，常用断言 |
| [截图和封面](screenshots.md) | `fuyu-plugin shots`：示例数据怎么写，岛上页面和收起条怎么截，封面怎么合成 |
| [服务、接缝与插槽参考](services-and-slots.md) | 公开服务、扩展接缝与界面插槽的完整参考 |
| [声明式跨端表面协议](view-protocol.md) | `fuyu-view/v1`（`fuyu-plugin/view`）：7 种声明式原语、5 端能力矩阵、透明降级规则与多表面预览 |
| [发布](publish.md) | 签名、提交文件、市场怎么构建和上架、手动分发 |
| [团队源](team-source.md) | 团队自己签名发布插件、不经过官方市场：用户怎么加、索引怎么做和签名、同名、钉住、撤销和移除的规则 |
| [自动检查和代码规则](ci.md) | 模板自带的 GitHub Actions 工作流（检查、打包、试跑上架），`fuyu-plugin/eslint` 的规则和审核共用一份名单 |
| [市场规则](market-rules.md) | 上架即同意：代码、名字、开源、作者签名、换人换密钥、所有权转移、下架和撤销、报告安全问题 |
| [审核看什么](review.md) | 绿、黄、红三档各自的条件，维护者批准，冷静期，提交前自查 |
| [上架一个动作](actions.md) | 不写代码的动作（`.fuyu-action.json`）怎么提交到市场、分档、冷静期、更新和撤销 |
| [从旧版插件迁移](migrate-from-v2.md) | 2026-11 下线的旧版插件要改什么 |
| [官方插件标准](official-quality.md) | 官方插件上架前要做到的：设置齐全、岛上默认克制、中英文和两个平台、名字统一、图标风格 |
| [SDK 更新日志](changelog.md) | npm 包 `fuyu-plugin`、`create-fuyu-plugin` 每个版本的变化 |
| [想要的插件](ideas.md) | 用户提过、适合交给插件做的题目，标了用到哪块和难度；想做哪个先在市场仓库开 issue 说一声 |

还没有的：从类型声明生成的参考。

这套文档也在官网上：<https://fuyu.tix.xin/zh/docs/>，先选 Fuyu 还是 Fuyu Next。官网的页面由 `scripts/plugin-docs/pages/build.mjs` 从这里、两份 SDK 指南和服务契约生成，做法见[插件开发文档怎么组织](../research/plugin/plugin-developer-docs.md)。另有一个只放第 3 版的网站：<https://tixxin.github.io/Fuyu/>（VitePress）。`main` 上 `docs/plugins/` 一有改动，工作流 [`plugin-docs.yml`](../../.github/workflows/plugin-docs.yml) 就重新构建并发到 GitHub Pages。在浮屿仓库里运行 `node scripts/plugin-docs/site.mjs dev` 边改边看，`build` 生成到 `docs/plugins/.vitepress/dist/`，`preview` 看生成的结果。指向仓库里别处的链接在网站上换成 GitHub 地址。

## 想了解内部设计

- [方案：万物皆插件](../architecture/plugins/v3-everything-plugin.md)：为什么这样设计、用户定下的决定和细则。
- [包格式](../architecture/plugins/v3-package.md)：清单和包的完整规则、错误码、摘要和签名格式。
- [市场](../architecture/plugins/v3-market.md)：市场索引、撤销名单、冷静期和作者密钥固定的判断规则。
- 审核分析器：[`packages/plugin-review`](../../packages/plugin-review/README.md)。
- 编译在浮屿里、能单独开关的内置插件：[v3-builtins.md](../architecture/plugins/v3-builtins.md)。
