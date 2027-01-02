const services = (group, guide, rows) => rows.map(([id, title, summary, page]) => ({ id, title, summary, group, guide: { ...(page ?? guide) } }));
const both = (slug, title) => ({ rust: slug, node: slug, title });

const DESKTOP = both("desktop", "窗口和输入");
const MACHINE = both("machine", "声音和电脑状态");
const FILES = both("files", "文件和系统打开方式");
const DATA = { rust: "data", title: "保存数据" };
const AGENTS = both("agents", "AI 会话");
const SHARED = both("shared", "计时、日程和消息");
const NET = both("network", "联网");

export const SERVICES = [
  ...services("fuyu", {}, [
    ["island/v1", "岛和插件窗口", "打开或收起岛，打开设置，开关自己的窗口，管理自己的桌面组件", both("windows", "自己的窗口")],
    ["commands/v1", "插件命令", "列出和执行已开启插件的命令", both("commands", "命令和快捷键")],
    ["intents/v1", "在插件间递东西", "找出能接收某种内容的插件，把内容交过去", { rust: "commands", title: "命令和快捷键" }],
    ["services/v1", "查服务在不在", "查某个服务现在有没有插件提供", both("services", "调用服务")],
    ["own-settings/v1", "改自己的设置", "插件整批改自己的设置项", both("settings", "插件设置")],
    ["notifications/v1", "岛上通知", "发一条带按钮的通知，收关闭和点击"],
    ["backup/v1", "主程序备份", "列出、新建和恢复浮屿的备份"],
    ["sync.data/v1", "跨电脑同步", "让插件自己的数据跟着用户换电脑"],
    ["legacy/v1", "旧版数据", "读旧版浮屿留下的数据，搬密钥和设置"],
  ]),
  ...services("agents", AGENTS, [
    ["agents/v1", "会话列表", "看有哪些 AI 会话，打开其中一个"],
    ["agents.approvals/v1", "待审批", "列出等用户回答的请求，代为答复"],
    ["agents.control/v1", "控制会话", "发消息、打断、新建、归档会话"],
    ["agents.transcript/v1", "会话内容", "分页读对话，收实时片段，取工具输出"],
    ["agents.harness/v1", "接入一家 AI 代理", "把某家代理的会话和审批报给浮屿"],
    ["agent-usage/v1", "用量", "看各家套餐用了多少，上报用量"],
    ["terminals/v1", "跳到终端", "把会话所在的终端拉到前面，替用户打字"],
    ["keep-awake/v1", "防休眠", "看防休眠状态，手机远控时保持唤醒"],
    ["relay/v1", "代理钩子转发", "接收 AI 代理钩子发来的请求并答复"],
    ["ai/v1", "问 AI", "用用户在设置里配好的模型提问，边答边收"],
    ["ask/v1", "快问", "打开岛上的快问页"],
    ["translator/v1", "翻译和改写", "翻译、改写文字，列出可用引擎"],
    ["translator.engines/v1", "增加翻译引擎", "登记自己的翻译引擎"],
    ["translation/v1", "显示译文", "把译文放到岛上"],
  ]),
  ...services("text", DESKTOP, [
    ["clipboard/v1", "系统剪贴板", "读写剪贴板，监听变化，临时借用再还原", {}],
    ["clipboard-history/v1", "剪贴板历史", "查、改、删复制过的记录", {}],
    ["snippets/v1", "常用语和书签", "查找和保存常用语、书签", {}],
    ["selection/v1", "选中的文字", "读用户在别的程序里选中的文字"],
    ["paste/v1", "粘贴", "粘贴到用户刚才所在的程序或指定窗口"],
    ["keyboard/v1", "打字和按键", "在用户操作之后往当前窗口打字、按键"],
    ["hotkey/v1", "全局快捷键", "登记快捷键，查冲突，录键"],
    ["pointer-monitor/v1", "鼠标热区", "监听鼠标进出屏幕某块区域"],
    ["accessibility/v1", "焦点控件", "看键盘焦点在哪种控件上"],
    ["text/v1", "拼音和解析", "取拼音、转简体、解析 TOML 和 HTML", {}],
    ["charset/v1", "旧编码", "把旧编码的字节转成文字", {}],
  ]),
  ...services("files", FILES, [
    ["fs/v1", "文件和文件夹", "读写、移动、复制、删到回收站，取常用目录"],
    ["scan/v1", "扫描目录和大日志", "分批列目录，按行读大文件，从上次的位置接着读", DATA],
    ["blob/v1", "大块数据", "大图、大文件交给主程序拿着，分段读写", DATA],
    ["db/v1", "SQLite 数据库", "打开数据库，查询，执行，事务", DATA],
    ["archive/v1", "打压缩包", "把文件打成压缩包"],
    ["dialog/v1", "文件选择框", "让用户选文件、文件夹和保存位置"],
    ["drag/v1", "拖出文件", "把文件拖到别的程序里"],
    ["file-shelf/v1", "文件中转", "看暂存的文件，加新的"],
    ["shell-integration/v1", "打开网址和文件", "交给系统打开，在文件夹里显示，登记打开方式"],
    ["volumes/v1", "U 盘和移动硬盘", "列出外接磁盘，弹出"],
    ["secrets/v1", "密码和令牌", "存进系统钥匙串或凭据管理器", {}],
    ["crypto/v1", "加密和签名", "摘要、签名、加解密，私钥留在主程序里", DATA],
  ]),
  ...services("net", NET, [
    ["net/v1", "网络请求和下载", "发请求、下载文件、看网络状态，自动用系统代理"],
    ["http-server/v1", "本机小服务", "接收这台电脑上别的程序发来的请求"],
    ["ipc/v1", "本机管道和域套接字", "连本机命名管道或 Unix 域套接字"],
    ["links/v1", "WebSocket", "连出去或等别人连进来，收发文字和字节"],
    ["lan/v1", "局域网发现", "在局域网里报出自己，发现别的设备"],
    ["sockets/v1", "谁在监听端口", "查本机哪个程序占着端口"],
    ["tcp/v1", "TCP 连接", "直连明文 TCP"],
    ["tls/v1", "TLS 连接", "加密的长连接"],
  ]),
  ...services("machine", MACHINE, [
    ["timer/v1", "定时", "到点叫醒、隔一段时间叫醒、读当前时间和时区", both("time", "时间和定时")],
    ["power/v1", "睡眠、锁屏和电源", "锁屏、睡眠、空闲时长、是否插电"],
    ["sysinfo/v1", "处理器、内存和网速", "占用率、磁盘、电池、最占资源的程序"],
    ["device/v1", "摄像头、麦克风和外设", "谁在用摄像头麦克风，大写键，外设电量"],
    ["process/v1", "运行程序", "运行一次或保持运行，读写输入输出"],
    ["apps/v1", "程序", "前台是哪个，装了哪些，启动或唤起", DESKTOP],
    ["windows/v1", "别的程序的窗口", "列出、聚焦、移动、最小化", DESKTOP],
    ["appearance/v1", "系统外观", "深浅色、强调色、语言", FILES],
    ["notify/v1", "系统通知", "发系统通知，看勿扰和角标", FILES],
    ["os-permission/v1", "系统授权", "查系统授权了什么，打开授权页", {}],
  ]),
  ...services("media", MACHINE, [
    ["screen/v1", "显示器和截图", "列显示器，调亮度，截图，取色"],
    ["screen-pick/v1", "让用户选区", "冻住屏幕让用户框一块", {}],
    ["screen-record/v1", "录屏", "把屏幕区域或单个窗口录成 MP4 临时句柄，可选带系统声音"],
    ["pin-window/v1", "贴图窗口", "把图片贴在屏幕上", {}],
    ["screenshots/v1", "交给截图插件", "把一张图当成截图处理", {}],
    ["screenshot.actions/v1", "截图上的按钮", "给截图加自己的操作", {}],
    ["pins/v1", "交给贴图插件", "请贴图插件贴一张图", {}],
    ["image/v1", "处理图片", "读信息，缩放裁剪，取程序图标", {}],
    ["ocr/v1", "认图里的字", "识别文字和二维码"],
    ["audio/v1", "声音和音量", "放提示音，读写音量，切换输出设备"],
    ["audio-record/v1", "麦克风录音", "录一段 16 kHz 单声道 WAV 到临时音频句柄"],
    ["media-session/v1", "系统播放器", "读和控制电脑上所有播放器", {}],
    ["media/v1", "正在播放", "当前歌曲、播放控制、封面", {}],
    ["lyrics/v1", "歌词", "查歌词，跟着当前歌曲更新", {}],
    ["lyrics.source/v1", "增加歌词来源", "登记自己的歌词来源", {}],
  ]),
  ...services("life", SHARED, [
    ["todos/v1", "待办", "查、加、改、删待办", {}],
    ["notes/v1", "每日笔记", "读写某一天的笔记", {}],
    ["calendar/v1", "日历", "读用户的日程", {}],
    ["calendar.source/v1", "增加日历来源", "把别处的日程加进日历", {}],
    ["holidays/v1", "节假日", "查中国大陆的节假日和调休", {}],
    ["timers/v1", "计时器", "共享的倒计时和秒表"],
    ["pomodoro/v1", "番茄钟", "只读番茄钟的状态和当天汇总"],
    ["countdowns/v1", "倒数日", "只读用户的倒数日和纪念日"],
    ["world-clocks/v1", "世界时钟", "只读用户选的城市"],
    ["messages/v1", "消息", "看最近消息，发一条进消息页"],
    ["search/v1", "统一搜索", "打开搜索，查各个来源"],
    ["search.source/v1", "增加搜索来源", "让自己的内容能被搜到", {}],
  ]),
];

export const NODE_GROUPS = [
  { key: "layout", title: "排版和文字", page: "view" },
  { key: "button", title: "按钮和弹出", page: "view" },
  { key: "input", title: "输入和选择", page: "view-input" },
  { key: "list", title: "列表和表格", page: "view-input" },
  { key: "picture", title: "图片和长内容", page: "view-media" },
  { key: "chart", title: "数字、图表和画布", page: "view-media" },
];

const node = (group, title, about) => ({ group, title, about });

export const NODES = {
  stack: node("layout", "排版容器", "横排或竖排，能加间距、边距、底色、标题和折叠"),
  text: node("layout", "文字", "一段字，能混排加粗、颜色和链接"),
  "time-text": node("layout", "时间", "倒计时、过了多久、几点几分，浮屿自己走字"),
  icon: node("layout", "图标", "线条图标、表情或包里的图"),
  badge: node("layout", "角标", "一小块标签、数字或圆点"),
  empty: node("layout", "空状态", "没内容、正在加载、没取到时的整块提示"),
  tabs: node("layout", "标签条", "在几块内容之间切换"),
  button: node("button", "按钮", "点一下交回一个动作，能要求点两次确认"),
  menu: node("button", "菜单", "点开一列操作，能分组、带子菜单"),
  popover: node("button", "弹层", "点或悬停时，在旁边弹出一块自己的内容"),
  toast: node("button", "提示条", "页面底部的一句话，能带撤销"),
  toggle: node("input", "开关", "开或关"),
  choice: node("input", "单选和多选", "几个选项全摆出来"),
  select: node("input", "下拉", "选项多时收起来，能搜索"),
  slider: node("input", "滑条", "拖着选一个数"),
  input: node("input", "单行输入", "文字、密码、数字或时间"),
  textarea: node("input", "多行输入", "一段话，能收贴进来的图片"),
  form: node("input", "表单", "一行一个设置，控件现成"),
  list: node("list", "列表", "几万行也不卡，能分组、选中、拖动，也能排成宫格和瀑布流"),
  table: node("list", "表格", "分列对齐，能排序、改列宽"),
  timeline: node("list", "时间线", "按时间排下来的事"),
  calendar: node("list", "月历", "一个月的格子，能标记和点选"),
  image: node("picture", "图片", "包里、数据目录或内存里的图"),
  viewer: node("picture", "看图框", "能缩放、拖动，能在图上盖字"),
  sprite: node("picture", "雪碧图", "一张大图里的逐帧小动画"),
  code: node("picture", "代码", "带高亮和复制按钮"),
  diff: node("picture", "代码改动", "改前改后对照"),
  markdown: node("picture", "Markdown", "排好版的长文，能边写边显示"),
  chat: node("picture", "对话", "一问一答，能接着往后写"),
  "timed-text": node("picture", "跟着时间走的文字", "歌词、字幕，浮屿跟着进度点亮"),
  metric: node("chart", "大数字", "一个主要读数，带单位和涨跌"),
  progress: node("chart", "进度", "条、环或小格子"),
  chart: node("chart", "图表", "折线、面积、柱、迷你线、格子和占比"),
  waveform: node("chart", "波形", "声音的起伏"),
  canvas: node("chart", "画布", "按坐标画线、形状、字和图，能点能拖"),
  preview: node("chart", "缩小预览", "把一段界面缩小当成图放进来"),
};

export const CONTENTS = {
  Trail: { title: "收起条", rust: "cx.trail(id, &内容)", node: "cx.trail(id, 内容)", about: "收起的岛上的一项，图标加一小段字、时间或进度" },
  Line: { title: "岛下浮条", rust: "cx.put_line(id, &内容)", node: "cx.line(id, 内容)", about: "岛下面多出的一行字" },
  Hover: { title: "悬停卡", rust: "cx.hover(id, &内容)", node: "cx.hover(id, 内容)", about: "鼠标停在收起的岛上时长出的小卡" },
  Banner: { title: "横幅", rust: "cx.banner(id, &内容)", node: "cx.banner(id, 内容)", about: "从岛里弹出的提醒，能带按钮" },
};

export const COMMON_TYPES = ["Tone", "Size", "Color", "Align", "Fill", "Radius", "Level", "Side", "IconSource", "Span", "Clock", "Amount", "Opt", "Action"];

export const FIELD_WORDS = {
  tone: "语气，决定颜色。", size: "大小档位。", disabled: "点不了。", gap: "里面的间距。", padded: "四周留边距。", align: "怎么对齐。",
  fill: "底：卡片或凹陷。", grow: "占满剩下的地方。", across: "横着排。", bold: "加粗。", selectable: "字能选中复制。", spin: "一直转。",
  blink: "一闪一闪。", busy: "转圈，点不了。", danger: "标成危险操作。", multiple: "能选几个。", cards: "选项画成卡片。", search: "带搜索框。",
  min: "最小值。", max: "最大值。", step: "一格多少。", placeholder: "没填时的灰字。", hint: "小字说明。", radius: "圆角。",
  max_chars: "最多几个字。", options: "有哪些选项。", level: "急不急，决定谁排前面。", on: "点了或改了交回的动作。",
};
