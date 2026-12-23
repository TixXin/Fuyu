export type ScreenshotText = {
  toolbar: string;
  copy: string;
  save: string;
  saveMac: string;
  pin: string;
  saveFolderName: string;
  recordFolderName: string;
  recordGifHint: string;
  saved: (path: string) => string;
  cancel: string;
  copyColorHint: string;
  measureHint: string;
  ruler: (length: number, dx: number, dy: number) => string;
  colorCopied: (hex: string) => string;
  escapeConfirm: (saveKey: string) => string;
  selectHint: string;
  sizeEdit: string;
  afterHints: Record<"copy" | "save" | "both", string>;
  lastMissingHint: string;
  sizeWidth: string;
  sizeHeight: string;
  quickHints: Record<"copy" | "text" | "translate" | "long" | "record", string>;
  longShot: string;
  recordArea: string;
  windowShadow: string;
  showKeys: string;
  long: {
    title: string;
    height: (px: number) => string;
    width: (px: number) => string;
    horizontal: string;
    vertical: string;
    scrollingSideways: string;
    frames: (count: number) => string;
    size: (width: number, height: number) => string;
    states: Record<"ready" | "scrolling" | "paused" | "end" | "fast" | "full", string>;
    start: string;
    pause: string;
    resume: string;
    cancel: string;
    save: string;
    saveMac: string;
    done: string;
    keys: string;
  };
  readText: string;
  inPlace: {
    labels: Record<"idle" | "busy" | "shown" | "partial" | "original", string>;
    translating: string;
    nothing: string;
    notConfigured: string;
    partial: (count: number, reason: string) => string;
  };
  beautify: {
    button: string;
    title: string;
    enabled: string;
    background: string;
    backgrounds: Record<"transparent" | "white" | "light" | "dark" | "sunset" | "ocean" | "grape" | "forest", string>;
    padding: string;
    radius: string;
    shadow: string;
    ratio: string;
    free: string;
    windowShadowNote: string;
  };
  textCopied: (line: string) => string;
  textCopiedWeakEnglish: string;
  undelivered: Record<"copy" | "save" | "copyAfterSave" | "text", (kept: boolean) => string>;
  noText: string;
  noTextLanguage: string;
  translateOff: string;
  shelfOff: string;
  redact: string;
  redacting: string;
  redacted: (count: number) => string;
  nothingToRedact: string;
  tools: Record<"rect" | "ellipse" | "line" | "arrow" | "pen" | "highlighter" | "text" | "mosaic" | "blur" | "spotlight" | "magnify" | "number", string>;
  toolWithKey: (name: string, key: string) => string;
  undo: string;
  undoMac: string;
  redo: string;
  redoMac: string;
  sizes: Record<0 | 1 | 2, string>;
  color: (hex: string) => string;
  customColor: string;
  fill: Record<"none" | "soft" | "solid", string>;
  textBox: string;
  textPlaceholder: string;
  deleteAnnotation: string;
  sheet: {
    title: string;
    collapse: string;
    expand: string;
    dragHint: string;
    sections: Record<"pick" | "finish" | "tools" | "record", string>;
    words: Record<"drag" | "click" | "wheel" | "hold", string>;
    rows: Record<
      | "selectArea" | "pickWindow" | "layer" | "copyColor" | "measure" | "cancel" | "copy" | "save" | "pin" | "undoRedo" | "deleteMark" | "wholeScreen" | "gif" | "collapse"
      | "rect" | "ellipse" | "line" | "arrow" | "pen" | "highlighter" | "text" | "mosaic" | "blur" | "spotlight" | "magnify" | "number",
      string
    >;
  };
  qr: { title: string; button: (count: number) => string; link: string; text: string; open: string; copy: string; copied: string };
  ask: {
    button: string;
    title: string;
    close: string;
    checking: string;
    reading: string;
    consentTitle: (service: string) => string;
    consentBody: string;
    consentAllow: string;
    consentTextOnly: string;
    nothing: string;
    unreadable: string;
    notConfigured: string;
    aiOff: string;
    openSettings: string;
    sentImage: string;
    sentText: (count: number) => string;
    placeholder: string;
    followUp: string;
    defaultQuestion: string;
    presets: Record<"table" | "latex", { label: string; question: string }>;
    thinking: string;
    send: string;
    copy: string;
    copied: string;
    saveTodo: string;
    savedTodo: string;
    todosOff: string;
  };
  pinMenu: {
    copy: string;
    save: string;
    actualSize: string;
    clickThrough: string;
    hideAll: string;
    close: string;
    closeAll: string;
    annotate: string;
    readText: string;
    turnLeft: string;
    turnRight: string;
    flipX: string;
    flipY: string;
    beautify: string;
    collapse: string;
    expand: string;
  };
  pinAnnotate: { done: string; cancel: string };
  pinText: { reading: string; copied: string; empty: string };
  pinCopied: string;
  recording: {
    countdown: (seconds: number) => string;
    running: (time: string) => string;
    paused: (time: string) => string;
    withoutMicrophone: (status: string) => string;
    pause: string;
    resume: string;
    stop: string;
    cancel: string;
    saved: (time: string) => string;
    savedEarly: { diskFull: (time: string) => string; displayChanged: (time: string) => string };
    copyFile: string;
    copied: string;
    preview: string;
    previewTitle: string;
    play: string;
    startPoint: string;
    endPoint: string;
    setStart: string;
    setEnd: string;
    clipDuration: (duration: string) => string;
    saveMp4: string;
    exportGif: string;
    exporting: string;
    exportedReused: string;
    exportedTrimmed: (format: string) => string;
    discard: string;
    discarded: string;
    loadingPreview: string;
    reveal: string;
    shelve: string;
    shelved: string;
    close: string;
  };
  delay: {
    countdown: (seconds: number) => string;
    cancel: string;
    menu: string;
    option: (seconds: number) => string;
    buttonHint: string;
  };
  card: {
    copied: string;
    saved: string;
    dragHint: string;
    shelf: string;
    shelved: string;
    sendToAgent: string;
    noAgent: string;
    agentNotFound: string;
    close: string;
    instruction: string;
    instructionHint: string;
    sendNow: string;
    source: string;
  };
  history: {
    title: string;
    empty: string;
    emptyHint: string;
    copyHint: string;
    copyLabel: (when: string) => string;
    copied: string;
    copy: string;
    pin: string;
    remove: string;
    today: string;
    yesterday: string;
    date: (year: number | null, month: number, day: number) => string;
    dayCount: (count: number) => string;
    tab: string;
    search: string;
    clearSearch: string;
    noMatch: (query: string) => string;
  };
};

export const zhCN: ScreenshotText = {
  toolbar: "截图工具栏",
  copy: "复制（Enter）",
  save: "保存（Ctrl+S）",
  saveMac: "保存（⌘S）",
  pin: "贴到屏幕上（T）",
  saveFolderName: "浮屿截图",
  recordFolderName: "浮屿录屏",
  recordGifHint: "录成 GIF（不带声音）：拖动选择区域，或单击选中窗口，按 F 录整个屏幕；按 G 改回 MP4 · 右键或 Esc 退出",
  saved: (path) => `已保存到 ${path}`,
  cancel: "取消（Esc）",
  copyColorHint: "按 C 复制颜色",
  measureHint: "按住 M 测量距离",
  ruler: (length, dx, dy) => `${length} px（横 ${dx}，竖 ${dy}）`,
  colorCopied: (hex) => `已复制 ${hex}`,
  escapeConfirm: (saveKey) => `还有没保存的标注：再按 Esc 放弃，${saveKey} 保存`,
  selectHint: "单击选中窗口或控件，拖动选择区域（按住 Shift 拉正方形）· 滚轮切换层级 · 右键或 Esc 退出",
  sizeEdit: "点一下输入宽高；拖角时按住 Shift 保持比例",
  afterHints: {
    copy: "拖动选择区域或单击选中窗口，松开就复制 · 右键或 Esc 退出",
    save: "拖动选择区域或单击选中窗口，松开就保存 · 右键或 Esc 退出",
    both: "拖动选择区域或单击选中窗口，松开就复制并保存 · 右键或 Esc 退出",
  },
  lastMissingHint: "这块屏幕上还没有上次的区域：拖动选择区域或单击选中窗口 · 右键或 Esc 退出",
  sizeWidth: "宽（像素）",
  sizeHeight: "高（像素）",
  quickHints: {
    copy: "单击选中窗口或控件，或拖动选择区域，选好就复制 · 右键或 Esc 退出",
    text: "单击选中窗口或控件，或拖动选择区域，选好就识别文字并复制 · 右键或 Esc 退出",
    translate: "单击选中窗口或控件，或拖动选择区域，选好就识别文字并翻译 · 右键或 Esc 退出",
    long: "选好要滚动的区域，浮屿往下滚并拼成长图，旁边的控制条可以暂停、完成或取消 · 右键或 Esc 退出",
    record: "拖动选择要录的区域，或单击选中窗口，按 F 录整个屏幕，按 G 改录 GIF；3 秒后开始，再按 Ctrl+Shift+6 停止 · 右键或 Esc 退出",
  },
  readText: "识别文字",
  inPlace: {
    labels: { idle: "原位翻译（只发识别出的文字）", busy: "正在翻译…", shown: "显示原图对照", partial: "再译没译出来的几段", original: "显示译文" },
    translating: "正在识别文字并翻译…",
    nothing: "选区里没认出文字",
    notConfigured: "还没配好 AI 服务，先去「设置 → AI 服务」",
    partial: (count, reason) => `有 ${count} 段没译出来，先保留原文，再点一次翻译只补这几段。原因：${reason}`,
  },
  beautify: {
    button: "美化（加背景、边距、圆角和阴影）",
    title: "美化",
    enabled: "复制、保存和贴图时加上",
    background: "背景",
    backgrounds: { transparent: "透明", white: "白色", light: "浅灰", dark: "深色", sunset: "晚霞", ocean: "海洋", grape: "葡萄", forest: "森林" },
    padding: "边距",
    radius: "圆角",
    shadow: "阴影",
    ratio: "比例",
    free: "自由",
    windowShadowNote: "开着窗口阴影时只加背景和边距",
  },
  textCopied: (line) => `已复制识别的文字：${line}`,
  textCopiedWeakEnglish: "已复制。英文可能认错：Windows 没装英语的文字识别，解决办法在设置的「截图」里",
  undelivered: {
    copy: (kept) => `截图没复制上，剪贴板可能正被别的程序占着；${kept ? "图在截图历史里" : "请再截一次"}`,
    save: (kept) => `长截图没保存成，请检查保存位置和磁盘空间${kept ? "；图在截图历史里" : ""}`,
    copyAfterSave: () => "截图已保存，但没复制上",
    text: () => "认出的文字没复制上，剪贴板可能正被别的程序占着；点这里查看",
  },
  noText: "截图里没有识别到文字",
  noTextLanguage: "认不了字：Windows 没装文字识别的语言，解决办法在设置的「截图」里",
  translateOff: "AI 服务当前不可用，暂时无法翻译截图",
  shelfOff: "文件中转已关闭",
  longShot: "长截图（自动往下滚动拼接，也可以自己滚）",
  recordArea: "录屏（3 秒后开始录这个区域，标注不会录进去）",
  windowShadow: "导出透明背景与窗口阴影（PNG）",
  showKeys: "快捷键（?）",
  long: {
    title: "长截图",
    height: (px) => `高 ${px.toLocaleString()} px`,
    width: (px) => `宽 ${px.toLocaleString()} px`,
    horizontal: "改成横向拼接（H），开始前可以切换",
    vertical: "改回竖向拼接（H）",
    scrollingSideways: "正在往右滚动拼接……",
    frames: (count) => `${count} 屏`,
    size: (width, height) => `${width} × ${height.toLocaleString()}`,
    states: {
      ready: "按空格或 ▶ 开始自动滚动，也可以自己在框里滚",
      scrolling: "正在往下滚动拼接……",
      paused: "已暂停。可以自己在框里滚动，浮屿照样拼上",
      end: "到底了，点 ✓ 复制",
      fast: "这一下滚太多，接不上了。往回滚一点就好",
      full: "已到 2 万像素上限",
    },
    start: "开始自动滚动（空格）",
    pause: "暂停自动滚动（空格）",
    resume: "继续自动滚动（空格）",
    cancel: "取消（Esc）",
    save: "保存（Ctrl+S）",
    saveMac: "保存（⌘S）",
    done: "完成并复制（Enter）",
    keys: "空格 开始 / 暂停 · H 横向 / 竖向 · Enter 完成 · Esc 取消",
  },
  redact: "自动打码（邮箱、手机号、IP、密钥）",
  redacting: "正在找要打码的内容…",
  redacted: (count) => `打了 ${count} 处码；点一处可以取消`,
  nothingToRedact: "没找到邮箱、手机号、IP 或密钥",
  tools: {
    rect: "矩形",
    ellipse: "椭圆",
    line: "直线（按住 Shift 吸附角度）",
    arrow: "箭头",
    pen: "画笔",
    highlighter: "荧光笔",
    text: "文字",
    mosaic: "马赛克",
    blur: "模糊",
    spotlight: "聚光灯（框外压暗）",
    magnify: "放大镜（框里放大两倍）",
    number: "序号",
  },
  toolWithKey: (name, key) => `${name}（${key}）`,
  undo: "撤销（Ctrl+Z）",
  undoMac: "撤销（⌘Z）",
  redo: "重做（Ctrl+Y）",
  redoMac: "重做（⇧⌘Z）",
  sizes: { 0: "细", 1: "中", 2: "粗" },
  color: (hex) => `颜色 ${hex}`,
  customColor: "自选颜色",
  fill: { none: "不填充（点一下改成半透明填充）", soft: "半透明填充（点一下改成实心）", solid: "实心填充（点一下改成不填充）" },
  textBox: "文字加底色",
  textPlaceholder: "输入文字",
  deleteAnnotation: "删除这个标注（Delete）",
  sheet: {
    title: "快捷键",
    collapse: "收起（?）",
    expand: "展开快捷键说明（?）",
    dragHint: "拖动标题栏换到别的角",
    sections: { pick: "选区", finish: "截完", tools: "标注工具", record: "录屏" },
    words: { drag: "拖动", click: "单击", wheel: "滚轮", hold: "按住" },
    rows: {
      selectArea: "选区域", pickWindow: "选窗口 / 控件", layer: "换外层 / 内层", copyColor: "复制颜色", measure: "测量距离", cancel: "取消",
      copy: "复制", save: "保存", pin: "贴到屏幕", undoRedo: "撤销 / 重做", deleteMark: "删除选中标注", wholeScreen: "整个屏幕", gif: "MP4 / GIF", collapse: "收起说明",
      rect: "矩形", ellipse: "椭圆", line: "直线", arrow: "箭头", pen: "画笔", highlighter: "荧光笔", text: "文字", mosaic: "马赛克", blur: "模糊", spotlight: "聚光灯", magnify: "放大镜", number: "序号",
    },
  },
  qr: {
    title: "选区里的二维码",
    button: (count) => (count > 1 ? `识别到 ${count} 个二维码` : "识别到二维码"),
    link: "网址",
    text: "文本",
    open: "打开链接",
    copy: "复制",
    copied: "已复制二维码内容",
  },
  ask: {
    button: "问 AI",
    title: "问 AI",
    close: "关闭",
    checking: "正在看模型配置…",
    reading: "正在识别截图里的文字…",
    consentTitle: (service) => `把这张截图发给 ${service}？`,
    consentBody: "这个模型标了「能看图」，选区截图（连同标注）会发到它的服务器上。同一个服务只问这一次。",
    consentAllow: "发送截图",
    consentTextOnly: "只发文字",
    nothing: "截图里没认出文字，「AI 服务」里的模型又没标「能看图」，所以什么都没发。换一个能看图的模型并勾上「这个模型能看图」就能直接问图。",
    unreadable: "没能识别截图里的文字",
    notConfigured: "还没配置模型，先在「设置 → AI 服务」里选服务、填密钥。",
    aiOff: "AI 服务当前不可用。",
    openSettings: "去 AI 服务设置",
    sentImage: "会附上选区截图",
    sentText: (count) => `会附上本机识别出的 ${count} 字`,
    placeholder: "问点什么，回车发送；不填就问「这是什么」",
    followUp: "接着问…",
    defaultQuestion: "这张截图里是什么？讲一下要点。",
    presets: {
      table: { label: "转成表格", question: "把截图里的表格转成 Markdown 表格，表头照原样，只输出表格。" },
      latex: { label: "转成 LaTeX", question: "把截图里的公式转成 LaTeX，只输出 LaTeX 代码，不要解释。" },
    },
    thinking: "正在想…",
    send: "发送",
    copy: "复制",
    copied: "已复制",
    saveTodo: "存为待办",
    savedTodo: "已存为待办",
    todosOff: "待办插件关着",
  },
  pinMenu: {
    copy: "复制",
    save: "保存",
    actualSize: "原始大小",
    clickThrough: "鼠标穿透（隐藏再显示贴图后恢复）",
    hideAll: "隐藏所有贴图（T）",
    close: "关闭（Esc）",
    closeAll: "关闭所有贴图",
    annotate: "标注（空格）",
    readText: "识别文字并复制（O）",
    turnLeft: "向左转 90°（1）",
    turnRight: "向右转 90°（2）",
    flipX: "水平翻转（3）",
    flipY: "垂直翻转（4）",
    beautify: "按美化样式加背景",
    collapse: "缩成小图标（双击 / M）",
    expand: "还原（双击 / M）",
  },
  pinAnnotate: { done: "完成标注（Enter）", cancel: "放弃这次标注（Esc）" },
  pinText: { reading: "正在识别文字…", copied: "已复制识别出的文字", empty: "没有识别到文字" },
  pinCopied: "已复制",
  recording: {
    countdown: (seconds) => `${seconds} 秒后开始录屏`,
    running: (time) => `录屏中 ${time}`,
    paused: (time) => `已暂停 ${time}`,
    withoutMicrophone: (status) => `${status} · 麦克风不可用`,
    pause: "暂停",
    resume: "继续",
    stop: "停止并保存（Ctrl+Shift+6）",
    cancel: "取消",
    saved: (time) => `录屏已保存 · ${time}`,
    savedEarly: {
      diskFull: (time) => `磁盘快满，已提前保存 · ${time}`,
      displayChanged: (time) => `屏幕有变动，已提前保存 · ${time}`,
    },
    copyFile: "复制文件",
    copied: "已复制到剪贴板",
    preview: "预览与剪切",
    previewTitle: "录屏预览",
    play: "播放",
    startPoint: "起点",
    endPoint: "终点",
    setStart: "设为起点",
    setEnd: "设为终点",
    clipDuration: (duration) => `已选 ${duration}`,
    saveMp4: "另存 MP4",
    exportGif: "导出 GIF",
    exporting: "正在导出…",
    exportedReused: "已直接另存（未重编）",
    exportedTrimmed: (format) => `已导出 ${format}`,
    discard: "放弃并清理",
    discarded: "已放弃并清理缓存",
    loadingPreview: "正在加载预览…",
    reveal: "在文件夹中显示",
    shelve: "放进文件中转",
    shelved: "已放进文件中转",
    close: "关闭",
  },
  delay: {
    countdown: (seconds) => `${seconds} 秒后截图`,
    cancel: "取消延时截图",
    menu: "延时截图",
    option: (seconds) => `${seconds} 秒后截图`,
    buttonHint: "截图（右键可选延时）",
  },
  card: {
    copied: "截图已复制",
    saved: "截图已保存",
    dragHint: "拖到别处，作为文件放下",
    shelf: "放进文件中转",
    shelved: "已放进文件中转",
    sendToAgent: "发给 Agent",
    noAgent: "没有正在运行的 Agent 会话",
    agentNotFound: "找不到这个会话的窗口",
    close: "关闭",
    instruction: "给 Agent 的一句话",
    instructionHint: "写一句话，回车发送（可不写）",
    sendNow: "发送",
    source: "来源：",
  },
  history: {
    title: "截图历史",
    empty: "还没有截图",
    emptyHint: "复制、保存或贴到屏幕上的截图会留在这里。",
    copyHint: "点一下复制，拖出去当文件用",
    copyLabel: (when) => `复制 ${when} 的截图`,
    copied: "已复制",
    copy: "复制",
    pin: "贴到屏幕上",
    remove: "删除",
    today: "今天",
    yesterday: "昨天",
    date: (year, month, day) => `${year ? `${year}年` : ""}${month}月${day}日`,
    dayCount: (count) => `${count} 张`,
    tab: "截图",
    search: "搜图里的文字",
    clearSearch: "清除搜索",
    noMatch: (query) => `没有截图里有「${query}」`,
  },
};

export const en: ScreenshotText = {
  toolbar: "Screenshot toolbar",
  copy: "Copy (Enter)",
  save: "Save (Ctrl+S)",
  saveMac: "Save (⌘S)",
  pin: "Pin to screen (T)",
  saveFolderName: "Fuyu Screenshots",
  recordFolderName: "Fuyu Recordings",
  recordGifHint: "Recording a GIF (no sound): drag an area, click a window, or press F for the whole screen; G switches back to MP4 · Right-click or Esc to exit",
  saved: (path) => `Saved to ${path}`,
  cancel: "Cancel (Esc)",
  copyColorHint: "Press C to copy the colour",
  measureHint: "Hold M to measure",
  ruler: (length, dx, dy) => `${length} px (${dx} across, ${dy} down)`,
  colorCopied: (hex) => `Copied ${hex}`,
  escapeConfirm: (saveKey) => `Unsaved annotations: press Esc again to discard, ${saveKey} to save`,
  selectHint: "Click a window or control, or drag a region (hold Shift for a square) · Scroll to step out or in · Right-click or Esc to exit",
  sizeEdit: "Click to type the width and height; hold Shift while dragging a corner to keep the shape",
  afterHints: {
    copy: "Drag a region or click a window; it is copied when you let go · Right-click or Esc to exit",
    save: "Drag a region or click a window; it is saved when you let go · Right-click or Esc to exit",
    both: "Drag a region or click a window; it is copied and saved when you let go · Right-click or Esc to exit",
  },
  lastMissingHint: "No last region on this screen yet: drag a region or click a window · Right-click or Esc to exit",
  sizeWidth: "Width (px)",
  sizeHeight: "Height (px)",
  quickHints: {
    copy: "Click a window or control, or drag a region, and it is copied · Right-click or Esc to exit",
    text: "Click a window or control, or drag a region, and its text is read and copied · Right-click or Esc to exit",
    translate: "Click a window or control, or drag a region, and its text is read and translated · Right-click or Esc to exit",
    long: "Choose the area that scrolls; Fuyu scrolls and stitches one tall picture, with a control bar to pause, finish or cancel · Right-click or Esc to exit",
    record: "Drag the area to record, click a window, or press F for the whole screen; G records a GIF instead. Recording starts after 3 seconds, Ctrl+Shift+6 again stops it · Right-click or Esc to exit",
  },
  readText: "Read text",
  inPlace: {
    labels: { idle: "Translate in place (sends only the recognised text)", busy: "Translating…", shown: "Show the original", partial: "Translate the parts that failed", original: "Show the translation" },
    translating: "Reading the text and translating…",
    nothing: "No text found in the selection",
    notConfigured: "No AI service is set up yet; see Settings → AI services",
    partial: (count, reason) => `${count} not translated and left as they were; click translate again to retry only those. Reason: ${reason}`,
  },
  beautify: {
    button: "Beautify (background, padding, corners and shadow)",
    title: "Beautify",
    enabled: "Apply when copying, saving and pinning",
    background: "Background",
    backgrounds: { transparent: "Transparent", white: "White", light: "Light grey", dark: "Dark", sunset: "Sunset", ocean: "Ocean", grape: "Grape", forest: "Forest" },
    padding: "Padding",
    radius: "Corners",
    shadow: "Shadow",
    ratio: "Ratio",
    free: "Free",
    windowShadowNote: "With the window shadow on, only the background and padding are added",
  },
  textCopied: (line) => `Copied the text: ${line}`,
  textCopiedWeakEnglish: "Copied. English may be misread: Windows has no English text recognition. See Settings, Screenshot.",
  undelivered: {
    copy: (kept) => `Screenshot not copied: another program may be using the clipboard. ${kept ? "It is in the screenshot history." : "Please take it again."}`,
    save: (kept) => `Long screenshot not saved: check the save folder and disk space.${kept ? " It is in the screenshot history." : ""}`,
    copyAfterSave: () => "Screenshot saved, but not copied",
    text: () => "Text not copied: another program may be using the clipboard. Click to see it.",
  },
  noText: "No text found in the screenshot",
  noTextLanguage: "Text cannot be read: Windows has no text recognition language. See Settings, Screenshot.",
  translateOff: "AI services is unavailable, so screenshots can't be translated right now",
  shelfOff: "The file shelf is off",
  longShot: "Long screenshot (scrolls and stitches; you can scroll yourself too)",
  recordArea: "Record this area (starts in 3 seconds; marks are not recorded)",
  windowShadow: "Export with transparent background & window shadow (PNG)",
  showKeys: "Shortcuts (?)",
  long: {
    title: "Long screenshot",
    height: (px) => `${px.toLocaleString()} px tall`,
    width: (px) => `${px.toLocaleString()} px wide`,
    horizontal: "Stitch sideways instead (H); switch before it starts",
    vertical: "Back to stitching downwards (H)",
    scrollingSideways: "Scrolling right and stitching…",
    frames: (count) => (count === 1 ? "1 screen" : `${count} screens`),
    size: (width, height) => `${width} × ${height.toLocaleString()}`,
    states: {
      ready: "Press Space or ▶ to start scrolling, or scroll inside the frame yourself",
      scrolling: "Scrolling down and stitching…",
      paused: "Paused. Scroll inside the frame yourself and it keeps stitching",
      end: "Reached the end. Click ✓ to copy",
      fast: "That scroll went too far to join up. Scroll back a little",
      full: "Reached the 20,000 px limit",
    },
    start: "Start auto-scroll (Space)",
    pause: "Pause auto-scroll (Space)",
    resume: "Resume auto-scroll (Space)",
    cancel: "Cancel (Esc)",
    save: "Save (Ctrl+S)",
    saveMac: "Save (⌘S)",
    done: "Done, copy it (Enter)",
    keys: "Space start / pause · H sideways / down · Enter done · Esc cancel",
  },
  redact: "Auto-redact emails, phone numbers, IPs and keys",
  redacting: "Looking for things to redact…",
  redacted: (count) => (count === 1 ? "Redacted 1 spot; click it to undo" : `Redacted ${count} spots; click one to undo it`),
  nothingToRedact: "No emails, phone numbers, IPs or keys found",
  tools: {
    rect: "Rectangle",
    ellipse: "Ellipse",
    line: "Line (hold Shift to snap the angle)",
    arrow: "Arrow",
    pen: "Pen",
    highlighter: "Highlighter",
    text: "Text",
    mosaic: "Mosaic",
    blur: "Blur",
    spotlight: "Spotlight (dims the rest)",
    magnify: "Magnifier (zooms in 2x inside the box)",
    number: "Number",
  },
  toolWithKey: (name, key) => `${name} (${key})`,
  undo: "Undo (Ctrl+Z)",
  undoMac: "Undo (⌘Z)",
  redo: "Redo (Ctrl+Y)",
  redoMac: "Redo (⇧⌘Z)",
  sizes: { 0: "Thin", 1: "Medium", 2: "Thick" },
  color: (hex) => `Colour ${hex}`,
  customColor: "Pick a colour",
  fill: { none: "No fill (click for a see-through fill)", soft: "See-through fill (click for solid)", solid: "Solid fill (click for no fill)" },
  textBox: "Text on a coloured box",
  textPlaceholder: "Type text",
  deleteAnnotation: "Delete this annotation (Delete)",
  sheet: {
    title: "Shortcuts",
    collapse: "Collapse (?)",
    expand: "Show shortcuts (?)",
    dragHint: "Drag the title to another corner",
    sections: { pick: "Select", finish: "Finish", tools: "Annotate", record: "Record" },
    words: { drag: "Drag", click: "Click", wheel: "Wheel", hold: "Hold" },
    rows: {
      selectArea: "Select area", pickWindow: "Pick window", layer: "Outer / inner", copyColor: "Copy colour", measure: "Measure", cancel: "Cancel",
      copy: "Copy", save: "Save", pin: "Pin to screen", undoRedo: "Undo / redo", deleteMark: "Delete mark", wholeScreen: "Whole screen", gif: "MP4 / GIF", collapse: "Hide this",
      rect: "Rectangle", ellipse: "Ellipse", line: "Line", arrow: "Arrow", pen: "Pen", highlighter: "Highlighter", text: "Text", mosaic: "Mosaic", blur: "Blur", spotlight: "Spotlight", magnify: "Magnifier", number: "Number",
    },
  },
  qr: {
    title: "QR codes in the selection",
    button: (count) => (count > 1 ? `${count} QR codes found` : "QR code found"),
    link: "Link",
    text: "Text",
    open: "Open link",
    copy: "Copy",
    copied: "QR code content copied",
  },
  ask: {
    button: "Ask AI",
    title: "Ask AI",
    close: "Close",
    checking: "Checking the model…",
    reading: "Reading the text in the screenshot…",
    consentTitle: (service) => `Send this screenshot to ${service}?`,
    consentBody: "This model is marked as able to see pictures, so the selected area (with your marks) goes to its servers. You are asked once per service.",
    consentAllow: "Send screenshot",
    consentTextOnly: "Text only",
    nothing: "No text was found in the screenshot and the model in AI services is not marked as able to see pictures, so nothing was sent. Pick a model that can see pictures and turn on \"This model can see pictures\" to ask about the picture itself.",
    unreadable: "Could not read the text in the screenshot",
    notConfigured: "No model is set up yet. Pick a service and enter its key in Settings → AI services.",
    aiOff: "AI services is unavailable.",
    openSettings: "Open AI services",
    sentImage: "The selected area goes with your question",
    sentText: (count) => (count === 1 ? "1 character read on this computer goes with your question" : `${count} characters read on this computer go with your question`),
    placeholder: "Ask something and press Enter; leave it empty to ask what this is",
    followUp: "Follow up…",
    defaultQuestion: "What is in this screenshot? Give me the key points.",
    presets: {
      table: { label: "As a table", question: "Turn the table in this screenshot into a Markdown table, keeping the headers as they are. Reply with the table only." },
      latex: { label: "As LaTeX", question: "Turn the formula in this screenshot into LaTeX. Reply with the LaTeX code only, no explanation." },
    },
    thinking: "Thinking…",
    send: "Send",
    copy: "Copy",
    copied: "Copied",
    saveTodo: "Save as to-do",
    savedTodo: "Saved as a to-do",
    todosOff: "The to-do plugin is off",
  },
  pinMenu: {
    copy: "Copy",
    save: "Save",
    actualSize: "Actual size",
    clickThrough: "Click through (until pins are hidden and shown)",
    hideAll: "Hide all pins (T)",
    close: "Close (Esc)",
    closeAll: "Close all pins",
    annotate: "Annotate (Space)",
    readText: "Read text and copy (O)",
    turnLeft: "Turn left 90° (1)",
    turnRight: "Turn right 90° (2)",
    flipX: "Flip horizontally (3)",
    flipY: "Flip vertically (4)",
    beautify: "Add the beautify background",
    collapse: "Shrink to an icon (double-click / M)",
    expand: "Restore (double-click / M)",
  },
  pinAnnotate: { done: "Finish annotating (Enter)", cancel: "Discard these annotations (Esc)" },
  pinText: { reading: "Reading the text…", copied: "Text copied", empty: "No text found" },
  pinCopied: "Copied",
  recording: {
    countdown: (seconds) => `Recording in ${seconds}`,
    running: (time) => `Recording ${time}`,
    paused: (time) => `Paused ${time}`,
    withoutMicrophone: (status) => `${status} · No mic`,
    pause: "Pause",
    resume: "Resume",
    stop: "Stop and save (Ctrl+Shift+6)",
    cancel: "Cancel",
    saved: (time) => `Recording saved · ${time}`,
    savedEarly: {
      diskFull: (time) => `Disk nearly full, saved · ${time}`,
      displayChanged: (time) => `Screen changed, saved · ${time}`,
    },
    copyFile: "Copy file",
    copied: "Copied to clipboard",
    preview: "Preview & trim",
    previewTitle: "Recording preview",
    play: "Play",
    startPoint: "Start",
    endPoint: "End",
    setStart: "Set start",
    setEnd: "Set end",
    clipDuration: (duration) => `Selected ${duration}`,
    saveMp4: "Save MP4",
    exportGif: "Export GIF",
    exporting: "Exporting…",
    exportedReused: "Saved without re-encoding",
    exportedTrimmed: (format) => `Exported ${format}`,
    discard: "Discard & clean",
    discarded: "Discarded and cleaned",
    loadingPreview: "Loading preview…",
    reveal: "Show in folder",
    shelve: "Put on the file shelf",
    shelved: "Put on the file shelf",
    close: "Close",
  },
  delay: {
    countdown: (seconds) => `Screenshot in ${seconds} s`,
    cancel: "Cancel delayed screenshot",
    menu: "Delayed screenshot",
    option: (seconds) => `In ${seconds} s`,
    buttonHint: "Screenshot (right-click for delay)",
  },
  card: {
    copied: "Screenshot copied",
    saved: "Screenshot saved",
    dragHint: "Drag it somewhere to drop it as a file",
    shelf: "Put on the file shelf",
    shelved: "On the file shelf",
    sendToAgent: "Send to an agent",
    noAgent: "No agent session is running",
    agentNotFound: "Could not find this session's window",
    close: "Close",
    instruction: "A note for the agent",
    instructionHint: "Add a note, Enter to send (optional)",
    sendNow: "Send",
    source: "Source: ",
  },
  history: {
    title: "Screenshot history",
    empty: "No screenshots yet",
    emptyHint: "Screenshots you copy, save or pin to the screen stay here.",
    copyHint: "Click to copy, drag out as a file",
    copyLabel: (when) => `Copy the screenshot from ${when}`,
    copied: "Copied",
    copy: "Copy",
    pin: "Pin to screen",
    remove: "Delete",
    today: "Today",
    yesterday: "Yesterday",
    date: (year, month, day) => new Date(year ?? 2000, month - 1, day).toLocaleDateString("en", year ? { year: "numeric", month: "short", day: "numeric" } : { month: "short", day: "numeric" }),
    dayCount: (count) => (count === 1 ? "1 shot" : `${count} shots`),
    tab: "Screenshots",
    search: "Search text in screenshots",
    clearSearch: "Clear search",
    noMatch: (query) => `No screenshot contains “${query}”`,
  },
};
