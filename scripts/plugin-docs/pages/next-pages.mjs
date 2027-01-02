import { nodesReference } from "./next-nodes.mjs";
import { serviceReference } from "./next-reference.mjs";

const RUST = "src/fuyu/sdk/GUIDE.md";
const NODE = "src/fuyu/sdk/node/GUIDE.md";
const OWN = "docs/plugins/next/";
export const NEXT_BILINGUAL = [NODE];

export const NEXT_GROUPS = [
  { key: "start", title: "开始" },
  { key: "basics", title: "核心概念" },
  { key: "ui", title: "做界面" },
  { key: "system", title: "用系统能力" },
  { key: "tools", title: "测试和排错" },
  { key: "publish", title: "发布和迁移" },
  { key: "reference", title: "接口参考" },
];

const rust = (...titles) => titles.map((at) => ({ from: RUST, at, heading: true }));
const node = (...titles) => titles.map((at) => ({ from: NODE, at, heading: true }));
const own = (file) => [{ from: `${OWN}${file}`, mixed: file === "dialog.md" }];

const DEPENDENCIES = "服务和它的类型放在单独的包里，用到哪个加哪个。用 `fuyu plugin new` 直接建的项目从 GitHub 取，和 `fuyu-plugin` 写法一样：\n\n```toml\n[dependencies]\nfuyu-system-base = { git = \"https://github.com/TixXin/fuyu\" }\n```\n\n下文写 `path = \"<sdk>/…\"` 的地方，是给用本地源码的人看的。每个服务在哪个包，见[接口参考](/docs/next/rust/ref-fuyu/)。";

const ENGLISH = ["A normal window can", "`hide_from_capture` keeps"];

const REFERENCE = [
  ["ref-fuyu", "fuyu", "浮屿的服务", "岛、窗口、命令、设置、插件之间互相调用"],
  ["ref-agents", "agents", "AI 和翻译的服务", "看和控制 AI 会话，提问，翻译"],
  ["ref-text", "text", "剪贴板和输入的服务", "剪贴板、选中的文字、打字、快捷键"],
  ["ref-files", "files", "文件和数据库的服务", "文件、SQLite、选择框、钥匙串"],
  ["ref-net", "net", "联网的服务", "请求、下载、WebSocket、局域网"],
  ["ref-machine", "machine", "定时和电脑状态的服务", "定时、电源、占用率、运行程序、别的窗口"],
  ["ref-media", "media", "屏幕、声音和媒体的服务", "截图、识字、音量、正在播放"],
  ["ref-life", "life", "日程、消息和搜索的服务", "待办、日历、计时、消息、搜索"],
];

const shared = [
  { slug: "start", group: "start", title: "十分钟写出第一个插件", summary: "装好工具，建一个计数插件，看到它在岛上跑起来，再打成安装包。", parts: { rust: own("start-rust.md"), node: own("start-node.md") } },
  { slug: "project", group: "start", title: "项目和清单", summary: "文件夹里有什么，清单要填哪些字段，怎么选模板。", parts: { rust: [...rust("文件夹里有什么"), { from: RUST, at: "选一个起点", heading: true, drop: ["要写 Node 插件"] }, ...rust("清单")], node: [{ from: NODE, at: "声明入口" }] } },
  { slug: "cli", group: "start", title: "命令行", summary: "新建、检查、边改边看、打包、签名，一共就这几条命令。", parts: { rust: own("cli.md"), node: own("cli.md") } },

  { slug: "model", group: "basics", title: "状态、界面和动作", summary: "插件怎么运转：状态变了就重画，用户点一下就是一个动作。", parts: { rust: [{ from: RUST, at: "模型：状态 → 界面 → 动作" }], node: [{ from: NODE, at: "写状态和界面", without: ["画界面的四种办法"] }, ...node("双击一行")] } },
  { slug: "services", group: "basics", rename: { "两种插件能用什么": "怎么调用" }, title: "调用服务", summary: "读文件、联网、发通知都是调服务。也讲怎么订阅变化，怎么给别的插件提供服务。", parts: { rust: [{ text: DEPENDENCIES }, { from: RUST, at: "系统服务和插件间调用", drop: ["下表按当前源码核对", "| 服务 | Rust 插件", "| `pointer-monitor/v1` | 支持", "Node 用 `cx.service(CommandsV1)"] }], node: [{ from: NODE, at: "调用和订阅" }] } },
  { slug: "text", group: "basics", title: "中英文文案", summary: "界面上的字放哪、怎么取、数字怎么填进去。", parts: { rust: [{ from: RUST, at: "文案" }], node: own("text-node.md") } },

  { slug: "ui-ways", group: "ui", title: "画界面的四种办法", summary: "填内容、组件、原生页面、网页窗口：各自谁来画、能放哪、占多少内存，怎么选。", parts: { rust: own("drawing.md"), node: own("drawing.md") } },
  { slug: "places", group: "ui", title: "把内容放在哪", summary: "岛页、收起条、横幅、浮条、托盘、侧边翼：每个位置能放什么、最多几个。", parts: { rust: [{ from: RUST, at: "放在哪：页、收起条、横幅、首页组件" }], node: [...own("places-node.md"), ...node("投递和回执", "侧翼快捷按钮", "收起条正中和引导步骤")] } },
  { slug: "view", group: "ui", title: "排版、文字和按钮", summary: "最常用的组件：横竖排、文字、图标、按钮、菜单和弹层。", parts: { rust: [{ from: RUST, at: "界面节点", without: ["画界面的四种办法"] }], node: own("view-node.md") } },
  { slug: "view-input", group: "ui", title: "输入、表单和列表", summary: "输入框、开关、下拉、表单、长列表、表格、时间线和月历。", parts: { rust: rust("输入和选择", "表单", "列表", "表格", "时间线", "月历"), node: own("view-input-node.md") } },
  { slug: "view-media", group: "ui", title: "图片、图表和画布", summary: "图片、二维码、代码、Markdown、对话、图表、歌词，还有按坐标画的画布。", parts: { rust: rust("图片", "网址图片和二维码", "雪碧图", "看图框", "代码、改动、Markdown", "对话", "画布", "图表", "波形", "带时间的文字", "缩小预览"), node: own("view-media-node.md") } },
  { slug: "style", group: "ui", title: "自己的颜色和动效", summary: "换颜色、铺渐变底、整页配色，进场、离场和呼吸。", parts: { rust: rust("自己的颜色", "整块的底和整页配色", "进场、离场和呼吸"), node: own("style-node.md") } },
  { slug: "widgets", group: "ui", title: "首页和桌面组件", summary: "用户能摆在首页和桌面上的小卡片，每张可以单独设置。", parts: { rust: [{ from: RUST, at: "首页组件" }], node: node("桌面组件整张收文件", "插件自己把组件放上桌面、拿下来", "每张组件卡单独设置") } },
  { slug: "windows", group: "ui", title: "自己的窗口", summary: "五种窗口怎么选、怎么开、怎么改，哪些时候开不了。", rename: { "窗口种类和平台": "尺寸、位置和平台差别" }, parts: { rust: [...own("windows.md"), { from: RUST, at: "自己的窗口", intro: true, drop: ["用 `FUYU plugin docs island` 查", "把下面的字段", "```toml"] }, ...rust("一份声明开两扇窗", "只改第二扇窗", "后台开不抢焦点的小窗", "窗口种类和平台", "什么时候算生效", "点 Mac 菜单栏项目打开弹窗"), { from: RUST, at: "不让截屏、录屏和投屏拍到", heading: true, drop: ENGLISH }], node: [...own("windows.md"), { text: "## 一份声明开两扇窗" }, { from: NODE, at: "自己的窗口" }] } },
  { slug: "web-page", group: "ui", title: "用网页画窗口", summary: "一扇窗口直接显示包里的 HTML：怎么写清单、怎么和插件说话、有哪些限制。", parts: { rust: [{ from: RUST, at: "用自己的网页画窗口", drop: ENGLISH }], node: [{ from: NODE, at: "用自己的网页画窗口" }] } },
  { slug: "native-page", group: "ui", title: "用原生页面画窗口（试用）", summary: "用 TSX 写页面，由系统控件画，内存约是网页的一半。", parts: { rust: [{ from: RUST, at: "用原生页面画窗口", drop: ENGLISH }], node: [{ from: NODE, at: "用原生页面画窗口" }] } },
  { slug: "settings", group: "ui", title: "插件设置", summary: "在清单里写设置项，浮屿自动画出设置页。需要时再自己画一块。", parts: { rust: [{ from: RUST, at: "设置" }, { from: RUST, at: "自画设置块", heading: true, drop: ["[离屏示例]"] }], node: [...own("settings-node.md"), ...node("插件改自己的设置", "自画设置块")] } },

  { slug: "commands", group: "system", title: "命令和快捷键", summary: "登记命令和全局快捷键，拿选中的文字，接链接和文件，把内容递给别的插件。", parts: { rust: [{ from: RUST, at: "命令和快捷键" }], node: own("commands-node.md") } },
  { slug: "data", group: "system", title: "保存数据", summary: "小状态自动保存，大数据放文件或 SQLite，密钥放系统钥匙串。", parts: { rust: [{ from: RUST, at: "保存数据和设置" }, ...rust("SQLite DbV1", "从上次的位置读大日志 ScanV1::stream_lines", "摘要、签消息和随机字节")], node: [...own("data-node.md"), ...node("从上次的位置读大日志")] } },
  { slug: "time", group: "system", title: "时间和定时", summary: "到点提醒、每隔一段时间醒一次、跨时区和改系统时间。", parts: { rust: [{ from: RUST, at: "时间和定时" }], node: [...own("time-node.md"), ...node("窗口可见时每秒读一次")] } },
  { slug: "files", group: "system", title: "文件和系统打开方式", summary: "选文件、拖文件、复制搬移、登记打开方式、系统通知和外观。", parts: { rust: [...own("dialog.md"), ...rust("用按钮打开系统文件选择框", "把文件拖出去 DragV1", "复制和跨盘搬移文件", "U 盘和移动硬盘 VolumesV1", "打开网址和文件 ShellIntegrationV1", "登记链接和文件的打开方式", "系统通知", "系统外观")], node: [...own("dialog.md"), ...node("用按钮打开系统文件选择框", "把文件拖出去", "拖入文件", "复制和跨盘搬移文件", "弹出外部磁盘")] } },
  { slug: "network", group: "system", title: "联网", summary: "发请求、下载、开本机小服务、WebSocket 和局域网发现。", parts: { rust: [{ from: RUST, at: "联网" }], node: [...own("network-node.md"), ...node("本机小服务和网页钩子", "查看本机监听端口", "连本机命名管道和域套接字", "WebSocket 与局域网设备发现")] } },
  { slug: "desktop", group: "system", title: "窗口和输入", summary: "别的程序的窗口、选中的文字、粘贴、打字、鼠标热区。", parts: { rust: rust("别的程序的窗口 WindowsV1", "前台程序和焦点控件 AppsV1、AccessibilityV1", "带文件打开，唤起收进托盘的软件", "查看一个程序的信息", "选中的文字 SelectionV1", "粘贴、向指定窗口粘贴和打断 PasteV1", "逐字打字和发按键 KeyboardV1", "鼠标热区 PointerMonitorV1", "全局快捷键 HotkeyV1"), node: node("别的程序的窗口、带文件打开和唤起", "鼠标热区和划词", "打字、按键和向指定窗口粘贴") } },
  { slug: "machine", group: "system", title: "声音和电脑状态", summary: "音量、截图、外设电量、运行程序、锁屏睡眠、处理器和内存。", parts: { rust: rust("音量和声音 AudioV1", "显示器、亮度、截图 ScreenV1", "单个窗口和识别语言", "录屏 ScreenRecordV1", "摄像头麦克风、大写键 DeviceV1", "一直开着的程序 ProcessV1", "睡眠、锁屏、键鼠空闲和电源 PowerV1", "处理器、内存、显卡、网速 SysinfoV1"), node: node("放声音和 Windows N / KN 版", "列出和切换音频输出设备", "单个窗口截图和识别语言", "录屏", "启动外部程序", "键鼠空闲与锁屏睡眠", "蓝牙外设电量与电池剩余时间") } },
  { slug: "agents", group: "system", title: "AI 会话", summary: "读会话的实时内容和工具输出，新建会话，接入一家新的 AI 代理。", parts: { rust: rust("AI 会话流、工具输出和新建会话", "接一家 AI 代理"), node: node("带参信号与 AI 会话实时流") } },
  { slug: "shared", group: "system", title: "计时、日程和消息", summary: "用浮屿里已有的计时器、番茄钟、倒数日、消息和通知。", parts: { rust: rust("计时、番茄钟、倒数日和世界时钟", "通知和消息"), node: node("计时、番茄钟、倒数日与世界时钟") } },

  { slug: "test", group: "tools", title: "写测试", summary: "用假主程序跑插件：点按钮、拨时间、假装联网，不用开浮屿。", parts: { rust: [{ from: RUST, at: "测试" }], node: [{ from: NODE, at: "测试和打包" }] } },
  { slug: "troubleshoot", group: "tools", title: "出错了怎么办", summary: "常见的报错和原因。", parts: { rust: [{ from: RUST, at: "出错了怎么办" }, ...rust("大小")], node: own("troubleshoot-node.md") } },
  { slug: "limits", group: "tools", title: "现在还做不到的", summary: "写之前先看一眼，免得白做。", parts: { rust: [{ from: RUST, at: "现在还没有的" }] } },

  { slug: "publish", group: "publish", title: "打包和发布", summary: "打出安装包，签名，以及市场会检查什么。", parts: { rust: own("publish.md"), node: own("publish.md") } },
  { slug: "from-v3", group: "publish", title: "从 Fuyu 的插件搬过来", summary: "把 Tauri 版的第 3 版插件改写成 Fuyu Next 插件。", parts: { rust: own("from-v3.md"), node: own("from-v3.md") } },
  { slug: "ref-view", group: "reference", title: "界面组件", summary: "全部 36 种组件，加上收起条、横幅这些内容：怎么写，有哪些字段。", parts: { rust: [{ text: () => nodesReference("rust") }], node: [{ text: () => nodesReference("node") }] } },
  ...REFERENCE.map(([slug, group, title, summary]) => ({ slug, group: "reference", title, summary, parts: { rust: [{ text: () => serviceReference("rust", group) }], node: [{ text: () => serviceReference("node", group) }] } })),
  { slug: "runtime", group: "reference", title: "运行时接口", summary: "只有自己写宿主或调试开发包时才用得到。", parts: { node: [{ from: NODE, at: "SDK 的宿主接口" }] } },
];

const pageFor = (page, lang) => ({
  slug: `next/${lang}/${page.slug}`, edition: "next", lang, group: page.group, title: page.title, summary: page.summary, rename: page.rename,
  parts: page.parts[lang].map((part) => (typeof part.text === "function" ? { text: part.text() } : part)),
});

export const NEXT_ALIASES = { [RUST]: "next/rust/start", [NODE]: "next/node/start" };

export function nextPages() {
  const home = { slug: "next", edition: "next", lang: null, group: null, title: "Fuyu Next 插件", summary: "纯 Rust + GPUI 的新版浮屿怎么写插件：先选语言，再跟着做。", parts: own("README.md") };
  return [home, ...["rust", "node"].flatMap((lang) => shared.filter((page) => page.parts[lang]).map((page) => pageFor(page, lang)))];
}
