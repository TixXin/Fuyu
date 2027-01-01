import { writeLlmsFiles } from "../../../scripts/plugin-docs/llms.mjs";
import { GITHUB, docHref, pluginDocFiles } from "../../../scripts/plugins-v3/sdk-docs.mjs";

const pages = new Set(pluginDocFiles());
const kept = (name) => pages.has(name);

function rewriteLinks(md) {
  md.core.ruler.push("fuyu-plugin-doc-links", (state) => {
    for (const token of state.tokens) {
      for (const child of token.children ?? []) {
        if (child.type !== "link_open") continue;
        const href = child.attrGet("href");
        if (!href) continue;
        const next = docHref(href, kept).replace(/^README\.md(?=#|$)/, "index.md");
        if (next !== href) child.attrSet("href", next);
      }
    }
  });
}

export const githubSlug = (text) => text.toLowerCase().replace(/[^\p{L}\p{M}\p{N}\p{Pc} -]/gu, "").replace(/ /g, "-");

const page = (text, file) => ({ text, link: `/${file}` });

export default {
  lang: "zh-CN",
  title: "浮屿插件",
  description: "给浮屿写插件（Fuyu 正式版，Tauri + WebView）：教程、命令行、服务和插槽参考、上架规则",
  base: process.env.FUYU_PLUGIN_DOCS_BASE ?? "/",
  cleanUrls: true,
  lastUpdated: false,
  rewrites: { "README.md": "index.md" },
  srcExclude: ["**/.vitepress/**"],
  markdown: { config: rewriteLinks, anchor: { slugify: githubSlug } },
  buildEnd: (site) => writeLlmsFiles(site.outDir, { ...site.site, sidebar: site.site.themeConfig.sidebar }),
  themeConfig: {
    nav: [
      { text: "从零做一个插件", link: "/first-plugin" },
      { text: "服务和插槽", link: "/services-and-slots" },
      { text: "命令行", link: "/cli" },
      { text: "插件市场", link: "https://github.com/TixXin/fuyu-plugins" },
      { text: "Fuyu Next 插件文档", link: "https://fuyu.tix.xin/zh/docs/next/" },
    ],
    sidebar: [
      { text: "开始", items: [page("Fuyu 插件概览", ""), page("从零做一个插件", "first-plugin")] },
      { text: "参考", items: [page("清单和安装包", "package"), page("文件处理器", "file-handlers"), page("命令行", "cli"), page("报错编号", "errors"), page("调试插件", "debugging"), page("测试插件", "testing"), page("服务、接缝与插槽", "services-and-slots"), page("声明式表面协议", "view-protocol"), page("截图、封面和示例数据", "screenshots")] },
      { text: "上架", items: [page("发布", "publish"), page("自动检查和代码规则", "ci"), page("市场规则", "market-rules"), page("审核看什么", "review"), page("官方插件标准", "official-quality"), page("上架一个动作", "actions"), page("团队源", "team-source")] },
      { text: "其他", items: [page("想要的插件", "ideas"), page("从旧版插件迁移", "migrate-from-v2"), page("SDK 更新日志", "changelog")] },
    ],
    outline: { level: [2, 3], label: "本页" },
    search: {
      provider: "local",
      options: {
        translations: {
          button: { buttonText: "搜索", buttonAriaLabel: "搜索文档" },
          modal: { displayDetails: "显示详细列表", resetButtonTitle: "清除", backButtonTitle: "关闭", noResultsText: "没有找到", footer: { selectText: "打开", navigateText: "切换", closeText: "关闭" } },
        },
      },
    },
    socialLinks: [{ icon: "github", link: GITHUB }],
    editLink: { pattern: `${GITHUB}/edit/main/docs/plugins/:path`, text: "在 GitHub 上改这一页" },
    docFooter: { prev: "上一篇", next: "下一篇" },
    darkModeSwitchLabel: "外观",
    returnToTopLabel: "回到顶部",
    sidebarMenuLabel: "目录",
    langMenuLabel: "语言",
    notFound: { title: "没有这一页", quote: "可能改名或挪走了，从目录或搜索里找找。", linkLabel: "回到首页", linkText: "回到首页" },
    footer: { message: "文档和代码一起在 TixXin/fuyu 仓库里维护", copyright: "MIT" },
  },
};
