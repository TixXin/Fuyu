# 插件开发文档怎么组织

> 日期：2026-12-30。问题：用户两次说插件开发文档太乱，Tauri 版和 Rust 版没有区分清楚，要求看别的软件和开源项目怎么做，再重新设计。范围：直接读 VS Code、Raycast、Zed、Obsidian、Figma、Chrome 扩展、JetBrains、Home Assistant、Grafana、Tauri 十家的插件文档；Next.js、Vue、Angular、React Router、Python、Docusaurus 的多版本做法；Stripe、Cloudflare Workers、Playwright、Extism、Slint 的多语言做法；Diátaxis、Google 风格指南、llms.txt。只读线上页面和目录源文件，没有逐个点过交互。

## 结论

1. **两个版本当成两个产品，不做成一个文档里的两个版本。** 入口先让读者选，之后目录、搜索、上下篇都只在一套里。Next.js（App / Pages 两棵树）、Tauri（v1、v2 两个站）、Vue（2、3 两个站）都这样分。
2. **地址里写明是哪一套**，例如 `/docs/v3/cli/`、`/docs/next/rust/time/`。链接发出去就知道讲的是谁。
3. **Fuyu Next 的 Rust 和 Node 用一个全局开关**，切换后留在同一篇，正文只剩当前语言的写法。
4. **目录按「开始 → 概念 → 做界面 → 用能力 → 开发测试 → 发布 → 接口参考 → 迁移」排**，教程、操作、参考分开放。
5. **接口参考从源码生成**，每个服务用同一个模板。手抄的参考一定会过时：我们旧的一篇把横幅上限写成 8 条，实际是 50 条。
6. **维护者的事不进作者文档**：任务编号、「仓内」、源码行号、排查口吻的话都拿掉。

## 我们原来乱在哪

| 问题 | 例子 |
|---|---|
| 两种语言写在同一段里 | Fuyu Next 的指南有约 70 处「Rust 写…，Node 写…」 |
| 像排查笔记，不像文档 | 7 篇里有 355 个源码行号链接，还有「没查到主程序展示入口」 |
| 真正的用法没上官网 | 两份 SDK 指南共 320 KB，只在源码里 |
| 一页塞下所有东西 | 「服务、接缝与插槽参考」187 KB，54 个服务挤在一张表里 |
| 混着内部信息 | 正文里有五十多处任务编号、「用户定」「仓内」 |
| 同一件事两处说法不同 | 横幅上限，旧文写 8 条，指南写 50 条 |

## 别人怎么做

### 分流和目录

- Zed、Tauri、Home Assistant 在页首就把「用插件的人」「写插件的人」「改主程序的人」分开。[Zed](https://raw.githubusercontent.com/zed-industries/zed/main/docs/src/SUMMARY.md) · [Tauri](https://v2.tauri.app/develop/plugins/) · [Home Assistant](https://developers.home-assistant.io/)
- VS Code、Raycast、Grafana 的侧栏都是先上手，再指南，参考和更新日志靠后。[VS Code](https://raw.githubusercontent.com/microsoft/vscode-docs/main/api/toc.json) · [Raycast](https://raw.githubusercontent.com/raycast/extensions/main/docs/SUMMARY.md) · [Grafana](https://raw.githubusercontent.com/grafana/plugin-tools/main/docusaurus/website/sidebars.ts)
- 发布和审核单独成组，Chrome 甚至另开一个区。[Chrome Web Store](https://developer.chrome.com/docs/webstore) · [Obsidian](https://raw.githubusercontent.com/obsidianmd/obsidian-developer-docs/main/en/Home.md)

### 第一个插件

- 都压在一两页内，一条命令或一个按钮，并写清成功时看到什么。Grafana 是一条 `npx` 命令。[Grafana](https://grafana.com/developers/plugin-tools/) · [Raycast](https://developers.raycast.com/basics/create-your-first-extension)
- Obsidian 的教程页头最好：学到什么、先准备什么、开始前的警告，然后分步。[教程源文件](https://raw.githubusercontent.com/obsidianmd/obsidian-developer-docs/main/en/Plugins/Getting%20started/Build%20a%20plugin.md)
- Zed 缺一个逐步写出来的最小插件，接口参考还要跳到站外，是反例。[Zed](https://zed.dev/docs/extensions/developing-extensions)

### 接口参考

- Raycast 每个函数都是：一句话、签名、例子、参数、返回。[剪贴板](https://developers.raycast.com/api-reference/clipboard)
- Chrome 把权限和「从哪版开始有」标在用它的地方。[storage](https://developer.chrome.com/docs/extensions/reference/api/storage)
- VS Code 把全部接口放在一个约 2.5 MB 的页面里，很难定位，是反例。[API](https://code.visualstudio.com/api/references/vscode-api)

### 两代产品

- Next.js 两棵树各有目录和 llms.txt，迁移指南放在新的那棵。[App Router](https://nextjs.org/docs/app) · [迁移](https://nextjs.org/docs/app/guides/migrating/app-router-migration)
- Chrome 的旧版页面有警告框，直接链到对应的新页面。[MV2](https://developer.chrome.com/docs/extensions/mv2/getstarted)
- 切换时没有对应页，就回到对方的首页，不硬猜。[Docusaurus 源码](https://raw.githubusercontent.com/facebook/docusaurus/main/packages/docusaurus-theme-classic/src/theme/NavbarItem/DocsVersionDropdownNavbarItem.tsx)

### 一套能力、两种语言

| 做法 | 谁在用 | 为什么没选或选了 |
|---|---|---|
| 页内标签，全站同步 | [Cloudflare Workers](https://raw.githubusercontent.com/cloudflare/cloudflare-docs/production/src/content/docs/workers/examples/return-json.mdx) | 要求两种写法逐段对齐。我们的两份指南各自维护，对不齐 |
| 全局开关，只显示一种 | [Vue](https://raw.githubusercontent.com/vuejs/docs/main/.vitepress/theme/components/preferences.ts) | 选了。读者只会用一种语言，另一种一直在眼前就是干扰 |
| 每种语言一个站 | [Playwright](https://raw.githubusercontent.com/microsoft/playwright.dev/main/src/theme/NavbarItem/index.js) | 切换留在同一路径的做法借来了，分站没必要 |

### 给 AI 看的

- Cloudflare、Stripe、Expo 每页都能复制成 Markdown，或在地址后加 `.md`；llms.txt 按产品分开。[llms.txt](https://llmstxt.org/) · [Cloudflare](https://developers.cloudflare.com/llms.txt) · [Stripe](https://docs.stripe.com/payments/quickstart.md)

## 落地

- 页面由 [`scripts/plugin-docs/pages/`](../../../scripts/plugin-docs/pages/build.mjs) 从这些来源生成：`docs/plugins/`、两份 SDK 指南（[Rust](../../../src/fuyu/sdk/GUIDE.md)、[Node](../../../src/fuyu/sdk/node/GUIDE.md)）、服务契约的源码。共 115 页：Fuyu 46 页，Fuyu Next 首页 1 页，Rust 35 页，Node 33 页。
- **改文档改来源，不改官网。** 指南里新增小节会自动进它所在那一章的页面；想让它单独成页或换位置，改 `next-pages.mjs`、`v3-pages.mjs`。新增服务要在 `next-words.mjs` 或 `v3-words.mjs` 里起中文名，漏了测试会失败。
- 指南里照旧可以把两种语言写在一起，生成时只留当前语言。两边都必须知道的事（例如互相调用时的类型对应），用「Node 那边」「到了 Node」这样的说法，就会保留。
- 手写的共用页用 `<!-- only:rust -->` 和 `<!-- only:node -->` 圈出各自的部分。
- 上官网：在官网仓库跑 `pnpm docs:import --update`。旧地址都有跳转。

## 没解决的

- 正文只有中文，英文界面下有一句说明。
- Node 指南比 Rust 指南薄，有几处只能指向 Rust 那一套的同一节（不让截屏拍到、不抢焦点的小窗、改自己的设置、搬移文件）。
- Rust 那边的契约注释大多是英文，参考页照原样显示。
