type ShortcutAction = "region" | "copy" | "text" | "translate" | "long" | "record" | "fullscreen" | "last" | "delayed" | "pins";

export type SettingsScreenshotText = {
  whileCapturingTitle: string;
  guides: string;
  guidesHint: string;
  shortcutPanel: string;
  shortcutPanelHint: string;
  shortcutPanelStates: Record<"open" | "collapsed" | "off", string>;
  shortcutCorner: string;
  shortcutCornerHint: string;
  shortcutCorners: Record<"bl" | "br" | "tl" | "tr", string>;
  delaySeconds: string;
  delaySecondsHint: string;
  delaySecondsOption: (seconds: number) => string;
  shortcutsTitle: string;
  actions: Record<ShortcutAction, string>;
  actionHints: Record<ShortcutAction, string>;
  shortcutsHint: string;
  shortcutsHintMac: string;
  shortcutOff: string;
  textHintMac: string;
  regionHintMac: string;
  recordHintMac: string;
  shortcutInvalidMac: string;
  setShortcut: string;
  turnOffShortcut: (action: string) => string;
  shortcutProblem: Record<"invalid" | "duplicate", string>;
  printScreen: string;
  printScreenHint: string;
  afterTitle: string;
  saveFolder: string;
  saveFolderHint: string;
  saveFolderHintMac: string;
  saveFolderPlaceholder: string;
  afterSelect: string;
  afterSelectHint: string;
  afterSelects: Record<"toolbar" | "copy" | "save" | "both", string>;
  fileName: string;
  fileNameHint: string;
  saveFormat: string;
  saveFormatHint: string;
  saveFormats: Record<"png" | "jpeg" | "webp", string>;
  cardSeconds: string;
  cardSecondsHint: string;
  cardSecondsOption: (seconds: number) => string;
  historyDays: string;
  historyDaysHint: string;
  historyDaysOption: (days: number) => string;
  historyClearAsk: string;
  historyClear: string;
  historyKeep: string;
  historyClearFailed: string;
  historyText: string;
  historyTextHint: string;
  restorePins: string;
  restorePinsHint: string;
  agentSource: string;
  agentSourceHint: string;
  readTitle: string;
  readLanguages: string;
  readLanguagesHint: string;
  readLanguagesStatus: (names: string[], english: string | false | null) => string;
  readLanguagesNone: string;
  readOpenLanguages: string;
  askTitle: string;
  askAi: string;
  askAiHint: string;
  recordTitle: string;
  recordFps: string;
  recordFpsHint: string;
  recordFpsOption: (fps: number) => string;
  recordQuality: string;
  recordQualityHint: string;
  recordQualities: Record<"standard" | "high", string>;
  recordSystemAudio: string;
  recordSystemAudioHint: string;
  recordMicrophone: string;
  recordMicrophoneHint: string;
  recordMicrophoneHintMac: string;
  recordFormat: string;
  recordFormatHint: string;
  recordFormatHintMac: string;
  recordFormats: Record<"mp4" | "gif", string>;
  recordOwnWindows: string;
  recordOwnWindowsHint: string;
  recordOwnWindowsHintMac: string;
};

export const zhCN: SettingsScreenshotText = {
  whileCapturingTitle: "截图时",
  guides: "显示辅助线",
  guidesHint: "虚线贯穿整个屏幕，方便对齐边缘：一横一竖跟着鼠标（选好区域后隐藏），选区的四条边也各延长一条。",
  shortcutPanel: "快捷键说明",
  shortcutPanelHint: "截图时在屏幕一角列出截图能用的快捷键。截图时按 ? 收起或展开，碰到选区或鼠标时自动变淡；截出来的图里不会有它。",
  shortcutPanelStates: { open: "展开", collapsed: "收起成小按钮", off: "不显示" },
  shortcutCorner: "快捷键说明的位置",
  shortcutCornerHint: "截图时拖动说明的标题栏，松手后吸附到最近的角，这里会跟着变。",
  shortcutCorners: { bl: "左下角", br: "右下角", tl: "左上角", tr: "右上角" },
  delaySeconds: "延时截图时长",
  delaySecondsHint: "按延时截图快捷键时等待的秒数，方便打开下拉菜单或悬停提示后再冻结屏幕。也可以在岛上剪刀按钮或托盘卡片右键临时选 3 / 5 / 10 秒。",
  delaySecondsOption: (seconds) => `${seconds} 秒`,
  shortcutsTitle: "快捷键",
  actions: {
    region: "截图",
    copy: "截图并复制",
    text: "截图并识别文字",
    translate: "截图并翻译",
    long: "长截图",
    record: "录屏",
    fullscreen: "截取整个屏幕",
    last: "截上次的区域",
    delayed: "延时截图",
    pins: "隐藏或显示所有贴图",
  },
  actionHints: {
    region: "屏幕定格后，单击选中鼠标下的窗口或控件（滚轮切换到外层或内层），或拖动选择区域；工具栏里可以画矩形、箭头、文字、马赛克等标注（Ctrl+Z 撤销）；Enter 复制，Ctrl+S 保存，T 贴到屏幕上，Esc 取消；放大镜下按 C 复制颜色。",
    copy: "单击选中窗口或控件，或拖动选择区域，松开鼠标就复制，不出工具栏。",
    text: "选好区域就用 Windows 自带的文字识别读出文字并复制，浮屿上显示识别结果，点它在翻译里打开。",
    translate: "选好区域就识别文字，交给快捷翻译，浮屿上显示译文。需要打开翻译功能。",
    long: "选好要滚动的区域（网页、聊天记录、文档），浮屿在区域中间往下滚，逐屏拼成一张长图并复制；滚到底、高度到 2 万像素或按 Esc 时结束。固定在顶部和底部的栏只留一份。",
    record: "选好区域、窗口或整个屏幕（按 F），3 秒后开始录成 MP4，带系统声音；浮屿上显示时长，可以暂停，再按一次快捷键停止。录好的视频在「视频」下的「浮屿录屏」文件夹，浮屿自己不会被录进去。",
    fullscreen: "选中鼠标所在的显示器，按 Enter 复制。",
    last: "直接框好上一次截图的区域（同一块显示器、分辨率没变时），之后和普通截图一样：出工具栏，或按「选好区域后」直接复制、保存。还没截过时就自己拖。",
    delayed: "按设置的延时倒计时后再冻结屏幕，期间不会打断菜单或悬停提示；倒计时中再按一次可取消。",
    pins: "在任何地方都能用。不设的话，在贴图或浮屿上按 T 也能隐藏或显示。",
  },
  shortcutsHint: "点按钮后按下新的组合键；Esc 放弃。Ctrl+Shift+数字时，右侧小键盘的数字也可以（要开着 NumLock）。",
  shortcutsHintMac: "点按钮后按下新的组合键；Esc 放弃。",
  shortcutOff: "未设置",
  textHintMac: "选好区域就用 macOS 自带的文字识别读出文字并复制，浮屿上显示识别结果，点它在翻译里打开。",
  regionHintMac: "屏幕定格后，单击选中鼠标下的窗口或控件（滚轮切换到外层或内层），或拖动选择区域；工具栏里可以画矩形、箭头、文字、马赛克等标注（⌘Z 撤销）；↩ 复制，⌘S 保存，T 贴到屏幕上，Esc 取消；放大镜下按 C 复制颜色。",
  recordHintMac: "选好区域、窗口或整个屏幕（按 F），3 秒后开始录成 MP4，带系统声音；浮屿上显示时长，可以暂停，再按一次快捷键停止。录好的视频在「影片」下的「浮屿录屏」文件夹，浮屿自己的窗口不会被录进去。第一次录要在系统设置里允许屏幕录制。",
  shortcutInvalidMac: "这个组合键用不了：要带 ⌃、⌥、⇧ 或 ⌘，再加一个字母、数字或功能键。",
  setShortcut: "设置",
  turnOffShortcut: (action) => `关闭「${action}」的快捷键`,
  shortcutProblem: {
    invalid: "这个组合键用不了：要带 Ctrl、Alt、Shift 或 Win，再加一个字母、数字或功能键。",
    duplicate: "和上面另一项用了同一个组合键，这一项没有生效。",
  },
  printScreen: "按 PrintScreen 截图",
  printScreenHint: "单独按 PrintScreen 时打开浮屿的截图，不再交给系统截图工具。Alt+PrintScreen 等组合键不受影响。",
  afterTitle: "截完之后",
  saveFolder: "保存位置",
  saveFolderHint: "Ctrl+S 和贴图的「保存」放到这里，文件名带时间。要写完整路径，例如 D:\\截图；留空就是「图片 › 浮屿截图」。",
  saveFolderHintMac: "⌘S 和贴图的「保存」放到这里，文件名带时间。要写完整路径，例如 /Users/你的用户名/Desktop/截图；留空就是「图片 › 浮屿截图」。",
  saveFolderPlaceholder: "图片 › 浮屿截图",
  afterSelect: "选好区域后",
  afterSelectHint: "普通截图（截图快捷键、托盘、岛上的剪刀）选好区域后做什么。选复制或保存时不出标注工具栏，要标注就改回「出工具栏」；其他截图快捷键不受影响。",
  afterSelects: { toolbar: "出工具栏", copy: "直接复制", save: "直接保存", both: "复制并保存" },
  fileName: "文件名",
  fileNameHint: "保存时的文件名，可以用 {date} 日期、{time} 时间、{app} 截图时前台的应用、{title} 窗口标题；留空就是 Fuyu_{date}_{time}。贴图保存时没有应用和标题。重名时自动加 _2、_3。",
  saveFormat: "保存格式",
  saveFormatHint: "保存到文件时用的格式。复制、贴图和截图历史始终是 PNG。",
  saveFormats: { png: "PNG（无损）", jpeg: "JPEG（体积小，透明处填白）", webp: "WebP（无损）" },
  cardSeconds: "岛上的截图卡片",
  cardSecondsHint: "复制或保存后，浮屿顶部显示缩略图：可以拖到别的应用、放进文件中转、发给 Agent。鼠标停在上面时不会收起。",
  cardSecondsOption: (seconds) => (seconds === 0 ? "不显示" : `显示 ${seconds} 秒`),
  historyDays: "截图历史保留",
  historyDaysHint: "复制、保存、贴图过的截图留在浮屿的「截图」页，可以再复制、贴到屏幕上或拖出去；最多 100 张，超过天数的自动删掉。选「不保留」后只进剪贴板或保存位置，不写历史和文字索引，复制后也没有预览卡片；剪贴板历史按它自己的设置记录。",
  historyDaysOption: (days) => (days === 0 ? "不保留" : `${days} 天`),
  historyClearAsk: "已有的截图历史要一起删掉吗？保留的话会一直留着，直到你手动删除。",
  historyClear: "删除历史",
  historyKeep: "保留",
  historyClearFailed: "有些截图没删掉，可以到「截图」页再删。",
  historyText: "识别历史截图里的文字",
  historyTextHint: "存进历史后在本机识字，「截图」页能按图里的文字搜；文字只存在本机，跟着截图一起删。",
  restorePins: "重启后恢复贴图",
  restorePinsHint: "退出时开着的贴图下次启动回到原来的位置，缩放和透明度不变。图存在家目录的 screenshot-pins 里，关掉后一并删除。",
  agentSource: "发给 Agent 时附上来源",
  agentSourceHint: "截图时前台的应用、窗口标题和浏览器网址，和截图路径一起贴给 Agent。",
  readTitle: "识别文字",
  readLanguages: "识别语言",
  readLanguagesHint: "识别文字用的是 Windows 自带的文字识别，能认哪些语言看 Windows 装了哪些。",
  readLanguagesStatus: (names, english) => {
    const installed = `现在装了：${names.join("、")}。`;
    if (english === false) return `${installed}没有英语，所以认英文会把单词拆开、漏词。到 Windows 设置的「时间和语言 → 语言和区域」添加「英语（美国）」，不用设成显示语言；装好后回到这里会看到它，整行的英文就交给它认，浮屿不用重启。`;
    return english ? `${installed}整行的英文交给「${english}」认，带中文的行不变。` : installed;
  },
  readLanguagesNone: "现在一种也没装，所以截图里的字都认不出来。到 Windows 设置的「时间和语言 → 语言和区域」添加要认的语言，装好后回到这里会看到它，浮屿不用重启。",
  readOpenLanguages: "打开语言设置",
  askTitle: "截图问 AI",
  askAi: "选区工具栏显示「问 AI」",
  askAiHint: "点了才发：用「设置 → AI 服务」里配的模型回答，可以追问、复制、存为待办。模型没标「能看图」时只发本机识别出的文字；能看图时发选区截图，第一次发到云端服务前会先问你。",
  recordTitle: "录屏",
  recordFps: "帧率",
  recordFpsHint: "60 帧更流畅，文件大一些。GIF 固定 15 帧。",
  recordFpsOption: (fps) => `${fps} 帧/秒`,
  recordQuality: "画质",
  recordQualityHint: "高画质的码率是标准的两倍，文字和细线更清楚，文件也大一倍。",
  recordQualities: { standard: "标准", high: "高" },
  recordSystemAudio: "录系统声音",
  recordSystemAudioHint: "电脑里正在播放的声音。GIF 没有声音。",
  recordMicrophone: "录麦克风",
  recordMicrophoneHint: "用系统默认的麦克风。打开时 Windows 会在任务栏显示麦克风正在使用。",
  recordMicrophoneHintMac: "用系统默认的麦克风，第一次会请求麦克风权限。录的时候菜单栏会亮起橙色圆点。",
  recordFormat: "默认格式",
  recordFormatHint: "录屏时选区之前按 G 可以临时换成另一种。视频放在「视频 › 浮屿录屏」。",
  recordFormatHintMac: "录屏时选区之前按 G 可以临时换成另一种。视频放在「影片 › 浮屿录屏」。",
  recordFormats: { mp4: "MP4 视频", gif: "GIF 动图" },
  recordOwnWindows: "录制浮屿自己的窗口",
  recordOwnWindowsHint: "把剪贴板、快捷翻译、设置和岛也录进视频里。默认关，只录贴图。",
  recordOwnWindowsHintMac: "把浮屿的窗口（岛、剪贴板、设置、贴图等）也录进视频里。默认关，这时贴图也不会录进去。",
};

export const en: SettingsScreenshotText = {
  whileCapturingTitle: "While capturing",
  guides: "Show guide lines",
  guidesHint: "Dashed lines across the screen for lining up edges: one each way through the pointer (hidden once a region is chosen), and one along each edge of the selection.",
  shortcutPanel: "Shortcut cheat sheet",
  shortcutPanelHint: "Lists the screenshot keys in a corner of the screen while capturing. Press ? to collapse or expand it; it fades when the selection or the pointer reaches it, and it never appears in the capture.",
  shortcutPanelStates: { open: "Expanded", collapsed: "Collapsed to a button", off: "Hidden" },
  shortcutCorner: "Cheat sheet position",
  shortcutCornerHint: "While capturing, drag the cheat sheet by its title; it snaps to the nearest corner and this follows.",
  shortcutCorners: { bl: "Bottom left", br: "Bottom right", tl: "Top left", tr: "Top right" },
  delaySeconds: "Delayed screenshot timer",
  delaySecondsHint: "How many seconds to wait before freezing the screen when using the delayed shortcut, so menus or tooltips can open first. Right-click the scissors button on the island or the tray card to pick 3, 5 or 10 s.",
  delaySecondsOption: (seconds) => `${seconds} s`,
  shortcutsTitle: "Shortcuts",
  actions: {
    region: "Screenshot",
    copy: "Screenshot and copy",
    text: "Screenshot and read text",
    translate: "Screenshot and translate",
    long: "Long screenshot",
    record: "Screen recording",
    fullscreen: "Whole screen",
    last: "Last region again",
    delayed: "Delayed screenshot",
    pins: "Hide or show all pins",
  },
  actionHints: {
    region: "The screen freezes; click the window or control under the pointer (scroll to step out or in) or drag a region. The toolbar draws rectangles, arrows, text, mosaic and more (Ctrl+Z undoes). Enter copies, Ctrl+S saves, T pins it to the screen, Esc cancels; under the magnifier, C copies the colour.",
    copy: "Click a window or control or drag a region; it is copied as soon as you let go, without the toolbar.",
    text: "Once a region is chosen, Windows' own text recognition reads it and the text is copied; the island shows it, and a click opens it in the translator.",
    translate: "Once a region is chosen its text is read and handed to quick translation; the island shows the translation. Needs translation turned on.",
    long: "Choose the area that scrolls (a web page, a chat, a document); Fuyu scrolls it from the middle and stitches one tall picture, then copies it. It stops at the end, at 20,000 px or on Esc. Bars fixed to the top and bottom appear once.",
    record: "Choose an area, a window or the whole screen (press F); recording to MP4 with system sound starts after 3 seconds. The island shows the time and can pause; press the shortcut again to stop. Videos go to the Fuyu Recordings folder under Videos, and Fuyu itself is left out of them.",
    fullscreen: "Selects the monitor under the pointer; Enter copies it.",
    last: "Selects the region of your last screenshot (on the same monitor at the same resolution), then works like a plain screenshot: the toolbar, or copy or save as set in After choosing a region. Before your first screenshot you drag one yourself.",
    delayed: "Counts down before freezing the screen without disturbing menus or tooltips; press again to cancel.",
    pins: "Works anywhere. Without it, T on a pin or the island hides or shows them too.",
  },
  shortcutsHint: "Click a button, then press the new keys; Esc gives up. With Ctrl+Shift+digit, the numpad digit works too (with NumLock on).",
  shortcutsHintMac: "Click a button, then press the new keys; Esc gives up.",
  shortcutOff: "Not set",
  textHintMac: "Once a region is chosen, macOS's own text recognition reads it and the text is copied; the island shows it, and a click opens it in the translator.",
  regionHintMac: "The screen freezes; click the window or control under the pointer (scroll to step out or in) or drag a region. The toolbar draws rectangles, arrows, text, mosaic and more (⌘Z undoes). Return copies, ⌘S saves, T pins it to the screen, Esc cancels; under the magnifier, C copies the colour.",
  recordHintMac: "Choose an area, a window or the whole screen (press F); recording to MP4 with system sound starts after 3 seconds. The island shows the time and can pause; press the shortcut again to stop. Videos go to the Fuyu Recordings folder under Movies, and Fuyu's own windows are left out. The first recording needs Screen Recording permission in System Settings.",
  shortcutInvalidMac: "These keys can't be used: add ⌃, ⌥, ⇧ or ⌘ to a letter, digit or function key.",
  setShortcut: "Set",
  turnOffShortcut: (action) => `Turn off the shortcut for ${action}`,
  shortcutProblem: {
    invalid: "These keys can't be used: add Ctrl, Alt, Shift or Win to a letter, digit or function key.",
    duplicate: "Another row above uses the same keys, so this one is not active.",
  },
  printScreen: "Screenshot with PrintScreen",
  printScreenHint: "PrintScreen on its own opens Fuyu's screenshot instead of the Windows snipping tool. Alt+PrintScreen and other combinations are left alone.",
  afterTitle: "After capturing",
  saveFolder: "Save to",
  saveFolderHint: "Where Ctrl+S and a pin's Save put files, named by the time. Use a full path such as D:\\Screenshots; empty means Pictures › Fuyu Screenshots.",
  saveFolderHintMac: "Where ⌘S and a pin's Save put files, named by the time. Use a full path such as /Users/your-name/Desktop/Screenshots; empty means Pictures › Fuyu Screenshots.",
  saveFolderPlaceholder: "Pictures › Fuyu Screenshots",
  afterSelect: "After choosing a region",
  afterSelectHint: "What a plain screenshot (its shortcut, the tray or the island's scissors) does once the region is chosen. Copy or save skips the annotation toolbar; switch back to Show the toolbar to annotate. Other screenshot shortcuts are not affected.",
  afterSelects: { toolbar: "Show the toolbar", copy: "Copy", save: "Save", both: "Copy and save" },
  fileName: "File name",
  fileNameHint: "The name for saved files. Use {date}, {time}, {app} (the app in front when you took it) and {title} (its window title); empty means Fuyu_{date}_{time}. Pins have no app or title. Names already taken get _2, _3.",
  saveFormat: "Save as",
  saveFormatHint: "The file format for saved screenshots. Copies, pins and the screenshot history stay PNG.",
  saveFormats: { png: "PNG (lossless)", jpeg: "JPEG (smaller, transparent parts turn white)", webp: "WebP (lossless)" },
  cardSeconds: "Screenshot card on the island",
  cardSecondsHint: "After a copy or save, the island shows a thumbnail you can drag into another app, put on the file shelf or send to an agent. It stays while the pointer is on it.",
  cardSecondsOption: (seconds) => (seconds === 0 ? "Don't show" : `Show for ${seconds} s`),
  historyDays: "Keep screenshot history for",
  historyDaysHint: "Screenshots you copied, saved or pinned stay on the island's Screenshots page to copy, pin or drag out again; up to 100, older ones are deleted. With \"Don't keep\", screenshots only go to the clipboard or your save folder: no history, no text index, and no preview card after copying. Clipboard history follows its own settings.",
  historyDaysOption: (days) => (days === 0 ? "Don't keep" : days === 1 ? "1 day" : `${days} days`),
  historyClearAsk: "Delete the screenshot history you already have? Kept items stay until you delete them.",
  historyClear: "Delete history",
  historyKeep: "Keep",
  historyClearFailed: "Some screenshots could not be deleted. Remove them on the Screenshots page.",
  historyText: "Read text in history screenshots",
  historyTextHint: "Reads the text on this computer after a screenshot is kept, so the Screenshots page can search it. The text stays local and goes when the screenshot does.",
  restorePins: "Bring pins back after a restart",
  restorePinsHint: "Pins still open when Fuyu quits come back at the same place, size and opacity. They are kept in screenshot-pins in the home folder and deleted when this is turned off.",
  agentSource: "Say where a screenshot came from",
  agentSourceHint: "When sending to an agent, also paste the app, window title and browser address that were in front when you took it.",
  readTitle: "Reading text",
  readLanguages: "Recognition languages",
  readLanguagesHint: "Text is read by Windows' own text recognition, in the languages Windows has installed.",
  readLanguagesStatus: (names, english) => {
    const installed = `Installed now: ${names.join(", ")}.`;
    if (english === false) return `${installed} English is not among them, so English comes out with split and missing words. In Windows Settings, under Time & language, Language & region, add English (United States); it does not have to be the display language. Once it shows up here, whole lines of English are read with it, with no restart.`;
    return english ? `${installed} Whole lines of English are read with ${english}; lines with Chinese are unchanged.` : installed;
  },
  readLanguagesNone: "None is installed now, so no text in screenshots can be read. In Windows Settings, under Time & language, Language & region, add the languages you want to read. Once they show up here, they work with no restart.",
  readOpenLanguages: "Open language settings",
  askTitle: "Ask AI about a screenshot",
  askAi: "Show Ask AI on the selection toolbar",
  askAiHint: "Nothing is sent until you click it. The model set in Settings > AI services answers, and you can follow up, copy or save a to-do. If that model is not marked as able to see pictures, only the text read on this computer is sent; if it is, the selected area is sent, and you are asked first the first time it would go to a cloud service.",
  recordTitle: "Screen recording",
  recordFps: "Frame rate",
  recordFpsHint: "60 is smoother and makes bigger files. GIFs are always 15.",
  recordFpsOption: (fps) => `${fps} fps`,
  recordQuality: "Quality",
  recordQualityHint: "High uses twice the bitrate of standard: sharper text and thin lines, files twice as big.",
  recordQualities: { standard: "Standard", high: "High" },
  recordSystemAudio: "Record system sound",
  recordSystemAudioHint: "What the computer is playing. GIFs have no sound.",
  recordMicrophone: "Record the microphone",
  recordMicrophoneHint: "Uses the default microphone. Windows shows that the microphone is in use while it is on.",
  recordMicrophoneHintMac: "Uses the default microphone and asks for microphone access the first time. The menu bar shows an orange dot while it records.",
  recordFormat: "Default format",
  recordFormatHint: "Press G before choosing the area to switch for one recording. Videos go to Videos › Fuyu Recordings.",
  recordFormatHintMac: "Press G before choosing the area to switch for one recording. Videos go to Movies › Fuyu Recordings.",
  recordFormats: { mp4: "MP4 video", gif: "GIF animation" },
  recordOwnWindows: "Record Fuyu's own windows",
  recordOwnWindowsHint: "Include the clipboard, translator, Settings and the island in recordings. Off by default, when only pins appear.",
  recordOwnWindowsHintMac: "Include Fuyu's windows (the island, clipboard, Settings, pins and the rest) in recordings. Off by default, and then pins are left out too.",
};
