import { experimentalServices, looseNotes, seamsPage, serviceGroupPage, servicesOverview, slotsOverview } from "./v3-reference.mjs";
import { SERVICE_GROUPS } from "./v3-words.mjs";

const DIR = "docs/plugins/";
const API = `${DIR}services-and-slots.md`;
const CLI = `${DIR}cli.md`;
const PACKAGE = `${DIR}package.md`;

export const V3_GROUPS = [
  { key: "start", title: "开始" },
  { key: "ui", title: "做界面" },
  { key: "ability", title: "用浮屿的能力" },
  { key: "tools", title: "开发工具" },
  { key: "publish", title: "上架" },
  { key: "reference", title: "接口参考" },
  { key: "updates", title: "更新和迁移" },
];

const at = (file, ...titles) => titles.map((title) => ({ from: file, at: title, heading: true }));
const file = (name, options = {}) => [{ from: `${DIR}${name}`, ...options }];

const PAGES = [
  ["", "start", "Fuyu 插件", "用 TypeScript 和 React 给正式版浮屿写插件：它由什么组成，从哪开始，想做的事查哪一篇。", file("README.md", { without: ["读哪一篇", "想了解内部设计"] })],
  ["first-plugin", "start", "从零做一个插件", "跟着做一个「喝水」插件：后台逻辑、岛上一页、清单，大约 15 分钟。", file("first-plugin.md")],
  ["package", "start", "清单", "`package.json` 里 `fuyu` 下的每个字段，什么时候启动、什么时候卸载。", [{ from: PACKAGE, at: "清单" }]],

  ["slots", "ui", "插槽总览", "界面能放在哪：20 个位置，各自最多放几个、能写哪些字段。", (read) => [{ text: slotsOverview(read(API)), source: API }]],
  ["island-page", "ui", "岛上的一页和按钮", "在岛上加一页、页头按钮、面板组件和侧边翼按钮。", at(API, "插件的岛页面（island.page/v1）", "展开岛页头的按钮（island.header/v1）", "面板里的组件（island.widget/v1）", "侧边翼快捷条的按钮（side-dock.action/v1）", "打开自己的岛页面、收起岛（ctx.island）")],
  ["island-notices", "ui", "提醒、横条和浮层", "在收起的岛上和岛下面显示提醒、整行内容和浮层。", at(API, "刘海提醒（island.alert/v1）", "收起条通知横条（island.notice/v1）", "收起条上的整行（island.line/v1）", "贴边竖条（island.side/v1）", "岛上的浮层（island.overlay/v1）", "受控岛体贡献（island.surface/v1）")],
  ["windows-tray", "ui", "独立窗口和托盘卡片", "开自己的窗口，把状态放进托盘。", at(API, "独立窗口（ctx.windows）", "托盘卡片（ctx.tray，tray-menu.card/v1）")],
  ["ui-kit", "ui", "界面组件和主题", "现成的按钮、弹层、表单控件，以及深浅色都对的颜色变量。", at(API, "界面组件（fuyu-plugin/ui）", "插槽主题变量（SLOT_THEME）", "插件 CSS 的作用域", "插槽组件拿到的 props（XxxSlotProps）", "插槽内快捷键（ctx.keys）")],
  ["view-protocol", "ui", "声明式界面", "不写 React，用一份数据画出岛、搜索、手机和小组件上的界面。", file("view-protocol.md")],

  ["settings", "ability", "设置", "用一份 schema 生成设置表单，提示用户还差哪一步。", at(API, "设置表单（fuyu.config）能写什么", "打开自己的设置（ctx.settings.open()）")],
  ["storage", "ability", "保存数据和密钥", "少量数据跟着用户换电脑，密钥存进系统凭据。", (read) => [{ text: `## 保存数据\n\n${looseNotes(read(API))}`, source: API }, ...at(API, "存密钥（secrets/v1）")]],
  ["locale", "ability", "中英文", "跟着浮屿的界面语言显示文字。", [{ from: API, at: "界面语言（ctx.locale）" }]],
  ["activities", "ability", "显示进行中的事", "把下载、构建这类有进度的事放到岛上。", [{ from: API, at: "在岛上显示进行中的事（ctx.activities）" }]],
  ["mcp", "ability", "给 AI 代理提供工具", "让 Claude Code 这类代理调用插件的功能。", [{ from: API, at: "给 AI 代理提供工具（ctx.mcp）" }]],
  ["accounts", "ability", "登录账号", "用系统浏览器登录网站，以用户的身份发请求。", [{ from: API, at: "登录账号（accounts/v1）" }]],
  ["file-handlers", "ability", "处理文件", "接收拖进岛里和「打开方式」送来的文件。", file("file-handlers.md")],
  ["extensions", "ability", "和别的插件配合", "把内容交给别的插件，开放自己的扩展点和插槽。", at(API, "语义载荷总线与跨插件分发（intents/v1）", "一等扩展点与声明式贡献（ctx.extensions、fuyu.extensionPoints、fuyu.contributes）", "动态界面插槽（fuyu.slotPoints、ctx.slots.define）", "外观状态、心情与统一音效总线（appearance/v1、sound/v1）")],

  ["cli", "tools", "命令行", "`fuyu-plugin` 怎么运行、源码怎么放。", [{ from: CLI, rest: true, without: ["待补"] }]],
  ["cli-build", "tools", "构建、检查和预览", "`build`、`pack`、`check`、`icon`、`shots`、`preview`、`review`。", at(CLI, "build", "pack", "check", "icon", "shots", "preview", "review")],
  ["cli-dev", "tools", "联调命令", "`dev`、`logs`、`stats`、`call`、`trigger` 等连着浮屿用的命令。", at(CLI, "dev", "logs", "stats", "diag", "data", "call", "emit", "trigger", "reload", "dev-mcp", "test")],
  ["debugging", "tools", "调试插件", "看日志、打断点、找出慢在哪，以及常见问题。", file("debugging.md")],
  ["testing", "tools", "测试插件", "在内存里的真宿主上跑插件，假网络、假时钟、假服务。", file("testing.md")],
  ["screenshots", "tools", "截图和封面", "用示例数据截出插件真实的界面。", file("screenshots.md", { without: ["给官方插件加截图"] })],
  ["ci", "tools", "自动检查和代码规则", "推到 GitHub 后自动检查，以及 ESLint 规则。", file("ci.md", { without: ["官方插件与模板门禁（check:plugins）"] })],

  ["publish", "publish", "发布", "签名、提交到官方市场、发新版本，或自己分发。", file("publish.md", { without: ["待补"] })],
  ["cli-publish", "publish", "签名和发布命令", "`keygen`、`sign`、`publish`、`upgrade`。", at(CLI, "密钥", "publish", "upgrade")],
  ["market-rules", "publish", "市场规则", "名字、开源、签名、所有权转移、下架和申诉。", file("market-rules.md")],
  ["review", "publish", "审核看什么", "绿、黄、红三档，冷静期，提交前自查。", file("review.md")],
  ["actions", "publish", "上架一个动作", "不写代码的动作怎么提交和更新。", file("actions.md")],
  ["team-source", "publish", "团队源", "团队自己分发插件，不经过官方市场。", file("team-source.md")],
  ["official-quality", "publish", "官方插件标准", "官方插件的要求。第三方不强制，照着做会更好用。", file("official-quality.md")],

  ["services", "reference", "服务总览", "怎么调用服务，按用途找到想要的那一个。", (read, urlOf) => [{ text: servicesOverview(read(API), urlOf), source: API }]],
  ...SERVICE_GROUPS.map((group) => [group.slug, "reference", group.title, group.summary, (read) => [{ text: serviceGroupPage(read(API), group), source: API }]]),
  ["seams", "reference", "扩展内置功能", "给翻译、歌词、日历、搜索等内置功能多加一个来源或动作。", (read) => [{ text: seamsPage(read(API)), source: API }]],
  ["experimental", "reference", "实验接口", "还可能改的接口，市场不收用到它们的插件。", (read) => [{ text: experimentalServices(read(API)), source: API }]],
  ["package-file", "reference", "安装包和平台差异", "`.fuyu` 里有什么，三种装法，Windows 和 macOS 的区别。", at(PACKAGE, ".fuyu 安装包", "三种装法", "跨平台与 macOS 差异")],
  ["errors", "reference", "报错编号", "`check` 报的每个编号是什么意思、怎么改。", file("errors.md")],
  ["versions", "reference", "接口从哪版开始有", "写 `engines.fuyu` 下限时照着查。", [{ from: API, at: "各接口从哪版浮屿开始有" }]],

  ["changelog", "updates", "SDK 更新日志", "`fuyu-plugin` 和 `create-fuyu-plugin` 每版的变化。", file("changelog.md")],
  ["migrate-from-v2", "updates", "从 2026-11 前的插件迁移", "用 `fuyu-plugin.json` 的旧插件怎么改写。", file("migrate-from-v2.md")],
  ["ideas", "updates", "想要的插件", "用户提过、适合做成插件的题目。", file("ideas.md")],
];

export const V3_ALIASES = { [API]: "v3/services", [CLI]: "v3/cli", [PACKAGE]: "v3/package" };

export function v3Pages(read) {
  const urlOf = (slug) => `/docs/v3/${slug}/`;
  return PAGES.map(([slug, group, title, summary, parts]) => ({
    slug: slug ? `v3/${slug}` : "v3", edition: "v3", lang: null, group, title, summary,
    parts: typeof parts === "function" ? parts(read, urlOf) : parts,
  }));
}
