export type SettingsAppearanceText = {
  font: string;
  fontLabel: string;
  fontGroupTitle: string;
  fontStyle: string;
  fontSize: string;
  fontSizeHint: string;
  systemFont: string;
  pixelFont: string;
  roundedFont: string;
  serifFont: string;
  monoFont: string;
  customFonts: {
    importRow: string;
    importHint: string;
    importAction: string;
    importing: string;
    openFolder: string;
    openFolderMac: string;
    imported: (name: string) => string;
    use: string;
    inUse: string;
    remove: string;
    removeConfirm: string;
    confirmRemove: (name: string) => string;
    tooLarge: (name: string) => string;
    unsupportedFormat: (name: string) => string;
    footer: string;
    installedRow: string;
    installedHint: string;
    installedPick: string;
    installedLoading: string;
    installedEmpty: string;
  };
  title: string;
  classic: string;
  liquidGlass: string;
  uiSkin: string;
  uiSkinHint: string;
  uiSkins: Record<"default" | "onyx", string>;
  glassStrength: string;
  styleTitle: string;
  opacityTitle: string;
  opacityFillHint: string;
  opacityWholeHint: string;
  idleDim: {
    title: string;
    enable: string;
    enableHint: string;
    seconds: string;
    opacity: string;
  };
  panelFade: {
    title: string;
    enable: string;
    enableHint: string;
    reset: string;
    preset: string;
    presets: Record<"subtle" | "medium" | "airy" | "custom", string>;
    start: string;
    end: string;
    floor: string;
    floorGlass: string;
    curve: string;
    curves: Record<"linear" | "easeIn" | "easeOut" | "smooth", string>;
    direction: string;
    directions: Record<"auto" | "down" | "up", string>;
    tint: string;
    tints: Record<"follow" | "custom", string>;
    tintDark: string;
    tintLight: string;
    tintDarkAria: string;
    tintLightAria: string;
    scope: string;
    scopes: Record<"expanded" | "expandedAndCollapsed" | "all", string>;
    previewLabel: string;
  };
  glass: {
    title: string;
    refractionTitle: string;
    detailsTitle: string;
    reset: string;
    look: string;
    looks: { clear: string; tinted: string; flow: string; material: string; mica: string; custom: string };
    style: string;
    styles: { static: string; flow: string; aurora: string; shader: string };
    shaderHint: string;
    styleHints: { static: string; flow: string; aurora: string };
    colorNow: string;
    colorSource: string;
    colorSources: { accent: string; cover: string; custom: string };
    coverHint: string;
    color: (index: number) => string;
    colorStrength: string;
    flowSpeed: string;
    still: string;
    blobScale: string;
    flowWhen: string;
    flowWhens: { always: string; expanded: string };
    pauseHint: string;
    rim: string;
    rimWidth: string;
    sheen: string;
    specular: string;
    specularHint: string;
    morph: string;
    morphs: { smooth: string; soft: string; liquid: string };
    contrastGuard: string;
    contrastGuardHint: string;
    contrastGuardOff: string;
    backdrop: string;
    backdrops: { none: string; wallpaper: string; native: string };
    backdropHint: string;
    nativeHintWindows: string;
    nativeHintMac: string;
    fallbackShown: { wallpaper: string; css: string };
    fallbackReasons: { unsupported: string; "no-d3d": string; remote: string; failed: string; "transparency-off": string; "no-wallpaper": string };
    blur: string;
    saturation: string;
    noise: string;
  };
  preview: {
    label: string;
    collapsed: string;
    expanded: string;
    spotHint: string;
    spots: Record<"light" | "left" | "text" | "right" | "notch" | "bar" | "leftDock" | "rightDock" | "tabs" | "panel", string>;
    sessions: {
      needs: { project: string; title: string };
      yourTurn: { project: string; title: string };
      done: { project: string; title: string };
    };
  };
};

export const zhCN: SettingsAppearanceText = {
  font: "字体",
  fontLabel: "字体",
  fontGroupTitle: "字体",
  fontStyle: "字体样式",
  fontSize: "字体大小",
  fontSizeHint: "按比例调整岛与设置页的文字大小。",
  systemFont: "默认",
  pixelFont: "像素",
  roundedFont: "圆润",
  serifFont: "衬线",
  monoFont: "等宽",
  customFonts: {
    importRow: "导入的字体",
    importHint: "导入字体文件后马上能用；文件丢了会换回默认字体。",
    importAction: "导入字体",
    importing: "导入中…",
    openFolder: "打开文件夹",
    openFolderMac: "在访达中显示",
    imported: (name) => `已导入并切换字体「${name}」`,
    use: "使用",
    inUse: "使用中",
    remove: "删除",
    removeConfirm: "确认删除",
    confirmRemove: (name) => `确定删除字体「${name}」吗？`,
    tooLarge: (name) => `字体文件太大或为空：${name}（最大 32 MB）`,
    unsupportedFormat: (name) => `不支持的字体格式：${name}（支持 TTF、OTF、WOFF、WOFF2）`,
    footer: "支持导入 .ttf、.otf、.woff、.woff2 格式字体文件（单个不超过 32 MB），保存在浮屿数据目录的 fonts 文件夹内。",
    installedRow: "电脑上的字体",
    installedHint: "直接用这台电脑已经安装的字体显示岛和设置页，不用导入文件。换到没装这个字体的电脑上会回退默认字体。",
    installedPick: "选择字体…",
    installedLoading: "正在读取字体…",
    installedEmpty: "没有读到已安装的字体",
  },
  title: "外观模式",
  classic: "经典",
  liquidGlass: "液态玻璃",
  uiSkin: "界面风格",
  uiSkinHint: "曜石为近黑底、玻璃细边、按状态着色的卡片风格，可与任意配色搭配。",
  uiSkins: { default: "标准", onyx: "曜石" },
  glassStrength: "玻璃强度",
  styleTitle: "质感与形状",
  opacityTitle: "透明度",
  opacityFillHint: "只淡底色，字和图标照常",
  opacityWholeHint: "连字、图标和面板一起淡",
  idleDim: {
    title: "闲置变淡",
    enable: "闲置时自动变淡",
    enableHint: "收起状态下长时间无操作时自动让整个岛变淡，变淡期间点它会点到下面的窗口；光标靠近或有新提醒时立即恢复。",
    seconds: "闲置多久后变淡",
    opacity: "变淡后的不透明度",
  },
  panelFade: {
    title: "面板渐隐",
    enable: "开启面板渐隐",
    enableHint: "靠近贴边的一侧实心，往外逐渐透出背景。经典外观背后没有模糊，透得越多越能看到壁纸纹理",
    reset: "恢复默认",
    preset: "档位",
    presets: { subtle: "轻", medium: "中", airy: "通透", custom: "自定义" },
    start: "渐隐起点",
    end: "渐隐终点",
    floor: "经典底部不透明度",
    floorGlass: "液态玻璃底部不透明度",
    curve: "过渡曲线",
    curves: { linear: "线性", easeIn: "缓入", easeOut: "缓出", smooth: "平滑" },
    direction: "渐隐方向",
    directions: { auto: "自动", down: "向下", up: "向上" },
    tint: "淡出底色",
    tints: { follow: "跟随主题", custom: "自定义" },
    tintDark: "深色",
    tintLight: "浅色",
    tintDarkAria: "深色自定义底色",
    tintLightAria: "浅色自定义底色",
    scope: "作用范围",
    scopes: { expanded: "仅展开面板", expandedAndCollapsed: "含收起条", all: "含侧边翼" },
    previewLabel: "面板渐隐实时预览",
  },
  glass: {
    title: "液态玻璃",
    refractionTitle: "背景折射与色彩",
    detailsTitle: "流光与高光细节",
    reset: "恢复液态玻璃默认",
    look: "预设",
    looks: { clear: "iOS 26 透明", tinted: "iOS 26 着色", flow: "流彩毛玻璃", material: "iOS 18 毛玻璃", mica: "Win11 Mica", custom: "自定义" },
    style: "风格",
    styles: { static: "静态", flow: "慢流动", aurora: "极光", shader: "着色器（实验）" },
    shaderHint: "用 WebGL 画流体，效果最细，但显卡一直在工作；不支持时自动换回慢流动。",
    styleHints: { static: "颜色铺好就不动，最省电。", flow: "几团颜色慢慢漂。", aurora: "一条条光带缓缓摆动。" },
    colorNow: "现在取到的颜色；选「自定义」后可以改",
    colorSource: "颜色来源",
    colorSources: { accent: "主题色", cover: "跟封面", custom: "自定义" },
    coverHint: "放歌时跟着封面换色，没在放时用主题色。",
    color: (index) => `颜色 ${index}`,
    colorStrength: "色彩浓度",
    flowSpeed: "流动速度",
    still: "静止",
    blobScale: "色块大小",
    flowWhen: "收起时流动",
    flowWhens: { always: "一直", expanded: "只在展开时" },
    pauseHint: "收到边缘、游戏免打扰、隐藏和系统减少动态效果时一律停下。",
    rim: "油膜边",
    rimWidth: "边宽",
    sheen: "扫光",
    specular: "镜面高光",
    specularHint: "高光跟着鼠标走。",
    morph: "展开收起",
    morphs: { smooth: "平滑", soft: "轻弹", liquid: "液体" },
    contrastGuard: "文字保护",
    contrastGuardHint: "自动压暗或提亮色块，让文字始终看得清。",
    contrastGuardOff: "关掉后，颜色亮的地方文字可能看不清。",
    backdrop: "玻璃背后",
    backdrops: { none: "无", wallpaper: "只透壁纸", native: "透出窗口" },
    backdropHint: "只透出岛正后方的壁纸并磨砂，背后的窗口不显示，比透出窗口省电；「玻璃强度」决定盖在上面的底色有多浓。系统关掉「透明效果」或读不到壁纸时用纯色玻璃。",
    nativeHintWindows: "实时磨砂岛正后方的窗口与桌面，只在岛露出来时采集，全屏游戏和贴边隐藏时停下；采不到时退回只透壁纸，再不行用纯色玻璃。为了不采到自己，岛不进桌面复制：OBS「显示器采集」的 DXGI 方式等录屏、直播、远程软件看不到岛，需要时切到「只透壁纸」。",
    nativeHintMac: "由 macOS 原生玻璃实时磨砂岛正后方的窗口与桌面（macOS 26 用系统液态玻璃，旧版用毛玻璃）；刘海形态收起时保持纯黑，开启系统「降低透明度」时自动退回纯色玻璃。",
    fallbackShown: { wallpaper: "现在只透出壁纸：", css: "现在用纯色玻璃：" },
    fallbackReasons: { unsupported: "这个系统透不出窗口。", "no-d3d": "显卡不支持 Direct3D 11。", remote: "远程桌面里采不到画面。", failed: "连续几次采集失败。", "transparency-off": "系统关掉了透明效果。", "no-wallpaper": "读不到桌面壁纸。" },
    blur: "模糊",
    saturation: "饱和度",
    noise: "噪点",
  },
  preview: {
    label: "按当前设置画出的岛",
    collapsed: "收起",
    expanded: "展开",
    spotHint: "点哪一块，就去改哪一块",
    spots: {
      light: "状态灯的颜色",
      left: "左边显示什么",
      text: "中间的文字",
      right: "右边显示什么",
      notch: "刘海的外框和内圈",
      bar: "收起时的位置和大小",
      leftDock: "左侧边翼",
      rightDock: "右侧边翼",
      tabs: "页签的名称、图标和顺序",
      panel: "面板的大小",
    },
    sessions: {
      needs: { project: "Fuyu", title: "设置页切换动画" },
      yourTurn: { project: "notes", title: "整理周报大纲" },
      done: { project: "api-server", title: "修复登录超时" },
    },
  },
};

export const en: SettingsAppearanceText = {
  font: "Font",
  fontLabel: "Island font",
  fontGroupTitle: "Font",
  fontStyle: "Font style",
  fontSize: "Font size",
  fontSizeHint: "Scales text across the island and settings.",
  systemFont: "System",
  pixelFont: "Pixel",
  roundedFont: "Rounded",
  serifFont: "Serif",
  monoFont: "Mono",
  customFonts: {
    importRow: "Local fonts",
    importHint: "Import a local font file to switch right away; falls back to System if unavailable.",
    importAction: "Import font",
    importing: "Importing…",
    openFolder: "Open folder",
    openFolderMac: "Show in Finder",
    imported: (name) => `Imported and applied “${name}”`,
    use: "Use",
    inUse: "Active",
    remove: "Remove",
    removeConfirm: "Remove",
    confirmRemove: (name) => `Remove local font “${name}”?`,
    tooLarge: (name) => `The font file is empty or too large: ${name} (at most 32 MB).`,
    unsupportedFormat: (name) => `Unsupported font format: ${name} (TTF, OTF, WOFF, WOFF2).`,
    footer: "Supports .ttf, .otf, .woff and .woff2 files (up to 32 MB each), saved in the fonts folder under Fuyu's data directory.",
    installedRow: "Installed fonts",
    installedHint: "Use a font already installed on this computer for the island and settings, without importing a file. On a computer without it, the island falls back to System.",
    installedPick: "Choose a font…",
    installedLoading: "Reading fonts…",
    installedEmpty: "No installed fonts found",
  },
  title: "Appearance",
  classic: "Classic",
  liquidGlass: "Liquid glass",
  uiSkin: "Interface style",
  uiSkinHint: "Onyx uses near-black glass with crisp rims and state-tinted cards; pairs with any palette.",
  uiSkins: { default: "Standard", onyx: "Onyx" },
  glassStrength: "Glass strength",
  styleTitle: "Look and shape",
  opacityTitle: "Transparency",
  opacityFillHint: "Fades only the fill; text and icons stay solid",
  opacityWholeHint: "Fades text, icons and the panel too",
  idleDim: {
    title: "Idle dimming",
    enable: "Dim when idle",
    enableHint: "Dims the collapsed island after a while without activity and lets mouse clicks pass through to windows underneath; restores at once when the pointer comes near or an alert arrives.",
    seconds: "Idle time before dimming",
    opacity: "Dimmed opacity",
  },
  panelFade: {
    title: "Panel fade",
    enable: "Enable panel fade",
    enableHint: "Solid along the docked edge, fading gradually towards transparent. Classic mode has no backdrop blur, so lower opacity reveals more of the wallpaper underneath.",
    reset: "Restore defaults",
    preset: "Strength",
    presets: { subtle: "Subtle", medium: "Medium", airy: "Airy", custom: "Custom" },
    start: "Fade start",
    end: "Fade end",
    floor: "Classic bottom opacity",
    floorGlass: "Liquid glass bottom opacity",
    curve: "Curve",
    curves: { linear: "Linear", easeIn: "Ease in", easeOut: "Ease out", smooth: "Smooth" },
    direction: "Direction",
    directions: { auto: "Auto", down: "Down", up: "Up" },
    tint: "Fade tint",
    tints: { follow: "Follow theme", custom: "Custom" },
    tintDark: "Dark",
    tintLight: "Light",
    tintDarkAria: "Custom dark fade tint",
    tintLightAria: "Custom light fade tint",
    scope: "Applies to",
    scopes: { expanded: "Expanded panel", expandedAndCollapsed: "Plus bar", all: "Plus side dock" },
    previewLabel: "Live panel fade preview",
  },
  glass: {
    title: "Liquid glass",
    refractionTitle: "Refraction and colours",
    detailsTitle: "Flow and highlights",
    reset: "Restore liquid glass defaults",
    look: "Preset",
    looks: { clear: "iOS 26 clear", tinted: "iOS 26 tinted", flow: "Frosted flow", material: "iOS 18 frosted", mica: "Windows 11 Mica", custom: "Custom" },
    style: "Style",
    styles: { static: "Still", flow: "Slow flow", aurora: "Aurora", shader: "Shader (experimental)" },
    shaderHint: "Draws a fluid with WebGL. Finest detail, but keeps the GPU busy; falls back to slow flow when unsupported.",
    styleHints: { static: "Colours stay put. Uses the least power.", flow: "A few blobs of colour drift slowly.", aurora: "Bands of light sway gently." },
    colorNow: "The colours in use now; choose Custom to change them",
    colorSource: "Colours from",
    colorSources: { accent: "Accent", cover: "Album art", custom: "Custom" },
    coverHint: "Follows the album art while music plays, the accent colour otherwise.",
    color: (index) => `Colour ${index}`,
    colorStrength: "Colour strength",
    flowSpeed: "Flow speed",
    still: "Still",
    blobScale: "Blob size",
    flowWhen: "Flow when collapsed",
    flowWhens: { always: "Always", expanded: "Only expanded" },
    pauseHint: "Always stops when tucked, in game mode, hidden, or when the system reduces motion.",
    rim: "Oil-film rim",
    rimWidth: "Rim width",
    sheen: "Sheen",
    specular: "Specular highlight",
    specularHint: "The highlight follows the pointer.",
    morph: "Expand and collapse",
    morphs: { smooth: "Smooth", soft: "Soft bounce", liquid: "Liquid" },
    contrastGuard: "Keep text readable",
    contrastGuardHint: "Darkens or lightens the colours so text always stays readable.",
    contrastGuardOff: "With this off, text may be hard to read over bright colours.",
    backdrop: "Behind the glass",
    backdrops: { none: "None", wallpaper: "Wallpaper only", native: "Live windows" },
    backdropHint: "Shows only the wallpaper right behind the island, frosted; windows behind it are not shown, which saves power over live windows. Glass strength sets how thick the tint over it is. With Transparency effects off or no wallpaper to read, the glass stays solid.",
    nativeHintWindows: "Blurs live windows and the desktop behind the island. Capture runs only while the island is visible and stops for full-screen games and when tucked away; if it cannot capture, it falls back to wallpaper only, then to solid glass. So it does not capture itself, the island is left out of desktop duplication: recording, streaming and remote tools that use it, such as OBS Display Capture in DXGI mode, cannot see the island; switch to Wallpaper only when you need them to.",
    nativeHintMac: "Blurs live windows and the desktop behind the island with native macOS glass (system Liquid Glass on macOS 26, vibrancy on older versions). Stays solid black when collapsed into the notch, and falls back to solid glass when Reduce transparency is on.",
    fallbackShown: { wallpaper: "Showing wallpaper only: ", css: "Showing solid glass: " },
    fallbackReasons: { unsupported: "this system can't show live windows.", "no-d3d": "the graphics card has no Direct3D 11.", remote: "capture isn't available over Remote Desktop.", failed: "capture failed several times in a row.", "transparency-off": "transparency effects are off in system settings.", "no-wallpaper": "the wallpaper can't be read." },
    blur: "Blur",
    saturation: "Saturation",
    noise: "Grain",
  },
  preview: {
    label: "The island with the current settings",
    collapsed: "Collapsed",
    expanded: "Expanded",
    spotHint: "Click a part to change it",
    spots: {
      light: "Status light color",
      left: "What shows on the left",
      text: "The text in the middle",
      right: "What shows on the right",
      notch: "Notch rim and ring",
      bar: "Collapsed position and size",
      leftDock: "Left side dock",
      rightDock: "Right side dock",
      tabs: "Tab names, icons and order",
      panel: "Panel size",
    },
    sessions: {
      needs: { project: "Fuyu", title: "Settings page transition" },
      yourTurn: { project: "notes", title: "Weekly report outline" },
      done: { project: "api-server", title: "Fix the login timeout" },
    },
  },
};
