export type SettingsLayoutText = {
  collapsedScale: string;
  expandedScale: string;
  showCollapsedText: string;
  collapsedOverflowMore: string;
  collapsedOverflowMoreHint: string;
  notchWingMax: string;
  notchWingMaxHint: string;
  notchTextTitle: string;
  notchTextHint: string;
  notchTextKinds: Record<"todos" | "lyrics" | "agent" | "meeting", string>;
  notchTextModes: Record<"panel" | "row" | "flash" | "off", string>;
  textOrderTitle: string;
  lyricsNeedIsland: string;
  textOrderHint: string;
  textOrderShow: (name: string) => string;
  textOrderUp: (name: string) => string;
  textOrderDown: (name: string) => string;
  showIdleTodoCount: string;
  title: string;
  sizeTitle: string;
  collapsedSizeTitle: string;
  expandedSizeTitle: string;
  cornersTitle: string;
  form: string;
  formOptions: Record<"auto" | "top" | "pill" | "notch" | "indicator", string>;
  formHint: string;
  formHintMac: string;
  formOffTopHint: string;
  dragTitle: string;
  dragGrid: string;
  dragGridHint: string;
  opacity: string;
  opacityHint: string;
  islandOpacity: string;
  islandOpacityHint: string;
  marginY: string;
  topFilletRadius: string;
  islandCornerRadius: string;
  islandCornerShape: string;
  cornerShapeSquircle: string;
  cornerShapeRound: string;
  maxPanelHeight: string;
  panelWidth: string;
  collapsedWidthExtra: string;
  collapsedWidthHint: string;
  collapsedWidthMode: string;
  collapsedWidthModeHint: string;
  collapsedWidthModeNotchHint: string;
  collapsedWidthModeOptions: Record<"auto" | "fixed" | "strip", string>;
  collapsedFixedWidth: string;
  collapsedFixedWidthHint: string;
  collapsedStripPercent: string;
  collapsedStripPercentHint: string;
  collapsedStripWideWarning: string;
  collapsedHeightPreset: string;
  collapsedHeightPresetHint: string;
  collapsedHeightPresetOptions: Record<"compact" | "standard" | "tall", string>;
  collapsedEdgeResize: string;
  collapsedEdgeResizeOptions: Record<"alt" | "hold" | "hover" | "off", string>;
  collapsedEdgeResizeAltMac: string;
  collapsedEdgeResizeHint: string;
  collapsedEdgeResizeHintMac: string;
  collapsedResizeBadge: string;
  collapsedResizeBadgeHint: string;
  panelSizeHint: string;
  sharePageSize: string;
  sharePageSizeHint: string;
  ownPageSizes: (count: number) => string;
  pageSizes: string;
  pageSizesHint: string;
  pageSizesReset: string;
  pageSizeReset: string;
  pageSizeValue: (width: number, height: number) => string;
  launchAtStartup: string;
  launchAtStartupMac: string;
  trayIcon: string;
  trayIconMac: string;
  trayIconHiddenHint: string;
  trayIconHiddenHintMac: string;
  trayCard: string;
  trayCardMac: string;
  trayCardHint: string;
  trayCardHintMac: string;
  trayCardOffHint: string;
  trayCardOffHintMac: string;
  trayPluginCard: (name: string) => string;
  trayPluginCardHint: string;
  trayCardLayouts: Record<"entry" | "status" | "compact", { label: string; hint: string }>;
  showTitle: string;
  displayTitle: string;
  notchOther: string;
  minimizeAction: string;
  minimizeToTray: string;
  minimizeToMenuBar: string;
  minimizeToTop: string;
  autoTuckSeconds: string;
  autoTuckRetract: string;
  autoTuckRetractDelay: string;
  minimizeHint: string;
  minimizeHintMac: string;
  seconds: (value: number) => string;
  minutes: (value: number) => string;
  resetToDefault: string;
};

export const zhCN: SettingsLayoutText = {
  collapsedScale: "收起的岛大小",
  expandedScale: "展开面板大小",
  showCollapsedText: "在收起的岛上显示文字",
  collapsedOverflowMore: "放不下的项目收进「+N」",
  collapsedOverflowMoreHint: "贴合刘海时两侧位置有限：按下面清单的顺序先放，放不下的收进「+N」，停在或点它查看。关掉后放不下的项目不显示。",
  notchWingMax: "刘海两侧最宽",
  notchWingMaxHint: "贴合刘海时每一侧最多占多宽。每侧至少放得下两项，放不下时自动变宽（自动最宽 170）；手动调宽可拉到显示器放得下为止，调宽能多放几个项目，也会盖住更多菜单栏。",
  notchTextTitle: "刘海屏上的文字",
  notchTextHint: "刘海挡住了中间，文字放不进收起的岛。每类文字选一个去处；消息和长提示仍然优先占刘海下面那一行。",
  notchTextKinds: { todos: "待办", lyrics: "歌词", agent: "Agent 标题", meeting: "会议" },
  notchTextModes: { panel: "收进「+N」小面板", row: "刘海下常驻一行", flash: "有变化时出现 4 秒", off: "不显示" },
  textOrderTitle: "文字的先后",
  lyricsNeedIsland: "「音乐 → 岛上显示」里还没开「在收起的岛上显示当前歌词」，这里开着也不会显示。",
  textOrderHint: "收起的岛中间同时有几样文字时，显示排在前面的那一样。消息、翻译、截图识字这类临时提示总在最前。Agent 跑完一轮、出错或等你回答时临时排到第二位。歌词排在 Agent 前面时，没找到歌词的歌显示「歌名 - 歌手」。",
  textOrderShow: (name) => `在收起的岛上显示${name}`,
  textOrderUp: (name) => `把${name}往前移`,
  textOrderDown: (name) => `把${name}往后移`,
  showIdleTodoCount: "空闲时显示剩余待办数",
  title: "尺寸与位置",
  sizeTitle: "尺寸",
  collapsedSizeTitle: "收起的岛",
  expandedSizeTitle: "展开的面板",
  cornersTitle: "圆角",
  form: "岛的形态",
  formOptions: { auto: "自动", top: "贴顶", pill: "悬空药丸", notch: "刘海", indicator: "指示条" },
  formHint: "药丸离顶 10px，带投影；刘海是顶部正中 240×32 的黑色刘海，收起时两边放图标，选它时岛会回到屏幕正中；指示条平时只留 112×6 的细长条不挡点击，来消息或鼠标悬停时展开。",
  formHintMac: "自动：有刘海的屏幕用刘海，其他屏幕贴顶。药丸从菜单栏下沿离开 10px；刘海在有刘海的屏幕上贴合刘海，选它时岛会回到屏幕正中；指示条平时只留细长条，来消息或悬停时展开。有刘海时选贴顶、药丸或指示条，岛会让到菜单栏下面。",
  formOffTopHint: "吸在底边或侧边时不生效，回到顶边后照这里的形态。",
  dragTitle: "拖动",
  dragGrid: "拖动时显示中线辅助线",
  dragGridHint: "拖岛时在当前屏幕上画出横竖两条中线，把屏幕分成四格。贴着上下左右四条边的正中时会轻轻吸住，方便居中放下，这一点不受开关影响。",
  opacity: "底色不透明度",
  opacityHint: "只调整岛底色的浓淡，文字和图标保持不透明。",
  islandOpacity: "整体不透明度",
  islandOpacityHint: "连同文字、图标和展开面板一起调整整个岛的不透明度。",
  marginY: "顶部距离",
  topFilletRadius: "贴边圆角",
  islandCornerRadius: "岛的圆角",
  islandCornerShape: "圆角样式",
  cornerShapeSquircle: "方圆",
  cornerShapeRound: "圆角",
  maxPanelHeight: "面板高度",
  panelWidth: "面板宽度",
  collapsedWidthExtra: "宽度微调",
  collapsedWidthHint: "在随内容变化的宽度上加宽或收窄，最宽到显示器放得下为止。也可以把鼠标移到收起的岛的左右边缘，出现提示线后拖动来调。",
  collapsedWidthMode: "收起的岛宽度",
  collapsedWidthModeHint: "自适应：随文字和图标多少伸缩；固定宽度：锁定像素宽，切内容不跳宽；顶部长条：按当前显示器宽度占比铺开，搭配悬空药丸即为顶部悬浮长条。",
  collapsedWidthModeNotchHint: "刘海或任务栏模式下宽度受硬件/任务栏约束，此项暂不生效。",
  collapsedWidthModeOptions: { auto: "自适应", fixed: "固定宽度", strip: "顶部长条" },
  collapsedFixedWidth: "固定宽度",
  collapsedFixedWidthHint: "把收起的岛固定成这个宽度，换到更窄的显示器时会自动缩到放得下。",
  collapsedStripPercent: "顶部长条屏宽占比",
  collapsedStripPercentHint: "按当前显示器工作区宽度的百分比展开；默认 85% 居中留白以避开最大化窗口四角按钮。",
  collapsedStripWideWarning: "接近满宽时可能遮挡最大化窗口顶角按钮，建议配合悬空、贴边隐藏或快捷键使用。",
  collapsedHeightPreset: "收起的岛厚度",
  collapsedHeightPresetHint: "调整收起的岛的基准高度；顶部长条形态下用「紧凑」更不易遮挡应用标题栏。",
  collapsedHeightPresetOptions: { compact: "紧凑 30px", standard: "标准 38px", tall: "宽松 44px" },
  collapsedEdgeResize: "边缘拖动调宽",
  collapsedEdgeResizeOptions: { alt: "按住 Alt", hold: "长按", hover: "悬停", off: "关闭" },
  collapsedEdgeResizeAltMac: "按住 ⌥",
  collapsedEdgeResizeHint: "收起的岛左右边缘的提示线什么时候出现。按住 Alt：按住 Alt 再把鼠标移到边缘才出现；长按：在边缘按住不动一会儿就开始调宽；悬停：鼠标移到边缘就出现；关闭：不出现，也不能拖。宽度也能用上面的滑块，或右键收起的岛选「调整大小」来调。",
  collapsedEdgeResizeHintMac: "收起的岛左右边缘的提示线什么时候出现。按住 ⌥：按住 Option 再把鼠标移到边缘才出现；长按：在边缘按住不动一会儿就开始调宽；悬停：鼠标移到边缘就出现；关闭：不出现，也不能拖。宽度也能用上面的滑块，或右键收起的岛选「调整大小」来调。",
  collapsedResizeBadge: "拖动时显示宽度",
  collapsedResizeBadgeHint: "拖收起的岛的边缘时，在下方显示「宽度 +N」和档位名。",
  panelSizeHint: "所有页面默认都用这个宽度和基础高度（AI Agent、剪贴板、待办、日历及部分官方插件页会在此高度上按内容默认更高）。首页也跟着变：组件固定两行，面板更宽时多显示几列，窄到放不下 6 列时组件整体缩小。在岛上改过尺寸的页面记着自己的尺寸，不跟这两项，见下面。",
  sharePageSize: "所有页面跟随首页尺寸",
  sharePageSizeHint: "打开后，首页、内置页和插件页共用一个宽和高：用下面的滑块调，或在岛上拖任何一页的边，所有页面一起变，以前单独调过的页也一样，不用一页页调。弹出的提醒和侧边翼有自己的尺寸，不跟着变。关闭后，各页恢复原先保存的尺寸。",
  ownPageSizes: (count) => `有 ${count} 个页面单独调过尺寸，不跟这里变。想一起调，打开上面的「所有页面跟随首页尺寸」。`,
  pageSizes: "各页面的尺寸",
  pageSizesHint: "在岛上改过尺寸的页面记着自己的尺寸，不跟上面的面板宽度和高度，都列在下面；恢复后回到默认。没有列出页面时，所有页面都用默认尺寸。",
  pageSizesReset: "全部恢复默认",
  pageSizeReset: "恢复默认",
  pageSizeValue: (width, height) => `${width} × ${height} px`,
  launchAtStartup: "开机自启动",
  launchAtStartupMac: "登录时打开",
  trayIcon: "在托盘显示图标",
  trayIconMac: "在菜单栏显示图标",
  trayIconHiddenHint: "图标隐藏后，从开始菜单或桌面快捷方式再次打开浮屿，会弹出这一页。",
  trayIconHiddenHintMac: "图标隐藏后，从「应用程序」文件夹、启动台或 Spotlight 再次打开浮屿，会弹出这一页。",
  trayCard: "托盘卡片样式",
  trayCardMac: "菜单栏卡片样式",
  trayCardHint: "点托盘图标（左键或右键）弹出的卡片。",
  trayCardHintMac: "点菜单栏图标（含按住 Control 点按或右键）弹出的卡片。",
  trayCardOffHint: "托盘图标隐藏时用不到卡片。",
  trayCardOffHintMac: "菜单栏图标隐藏时用不到卡片。",
  trayPluginCard: (name) => `托盘显示「${name}」的卡片`,
  trayPluginCardHint: "这个插件放在托盘卡片里的状态卡片，默认不显示。",
  trayCardLayouts: {
    entry: { label: "入口型", hint: "常用功能一眼都在" },
    status: { label: "状态型", hint: "看歌、会议和 Agent" },
    compact: { label: "精简型", hint: "最小最快" },
  },
  showTitle: "在岛上显示名字",
  displayTitle: "显示内容",
  notchOther: "刘海效果（岛现在不在有刘海的屏幕上）",
  minimizeAction: "最小化按钮",
  minimizeToTray: "托盘",
  minimizeToMenuBar: "菜单栏",
  minimizeToTop: "贴边隐藏",
  autoTuckSeconds: "闲置多久后隐藏",
  autoTuckRetract: "鼠标移开后再次隐藏",
  autoTuckRetractDelay: "再次隐藏前等待",
  minimizeHint: "点岛上的最小化按钮时，隐藏到托盘还是贴到屏幕顶部。",
  minimizeHintMac: "点岛上的最小化按钮时，隐藏到菜单栏还是贴到屏幕顶部。",
  seconds: (value) => `${value} 秒`,
  minutes: (value) => `${value} 分钟`,
  resetToDefault: "恢复默认值",
};

export const en: SettingsLayoutText = {
  collapsedScale: "Collapsed island scale",
  expandedScale: "Expanded panel scale",
  showCollapsedText: "Show collapsed island text",
  collapsedOverflowMore: "Put items that do not fit behind +N",
  collapsedOverflowMoreHint: "Beside the notch there is little room: items are placed in the order of the list below, and the rest go behind +N. Hover or click it to see them. When off, items that do not fit are not shown.",
  notchWingMax: "Widest each side of the notch",
  notchWingMaxHint: "How wide each side may grow when the island sits around the notch. Each side always fits two items and widens automatically if needed (up to 170); dragging wider stretches up to what the display fits, fitting more items while covering more of the menu bar.",
  notchTextTitle: "Text around the notch",
  notchTextHint: "The notch covers the middle, so text does not fit on the bar. Pick where each kind goes; messages and long notices still take the row under the notch first.",
  notchTextKinds: { todos: "To-do", lyrics: "Lyrics", agent: "Agent title", meeting: "Meeting" },
  notchTextModes: { panel: "In the +N panel", row: "Always, under the notch", flash: "4 seconds when it changes", off: "Hidden" },
  textOrderTitle: "Text order",
  lyricsNeedIsland: "Show the current line on the collapsed island is off under Music → On the island, so lyrics will not show even with this on.",
  textOrderHint: "When several kinds of text want the middle of the bar, the one higher in this list shows. Messages, translation and screenshot text always come first. An agent that finishes a turn, fails or waits for you moves up to second place for a while. With lyrics above the agent, a song without lyrics shows “title - artist”.",
  textOrderShow: (name) => `Show ${name} on the bar`,
  textOrderUp: (name) => `Move ${name} up`,
  textOrderDown: (name) => `Move ${name} down`,
  showIdleTodoCount: "Show todo count when idle",
  title: "Size & position",
  sizeTitle: "Size",
  collapsedSizeTitle: "Collapsed island",
  expandedSizeTitle: "Expanded panel",
  cornersTitle: "Corners",
  form: "Island form",
  formOptions: { auto: "Auto", top: "Top", pill: "Floating pill", notch: "Notch", indicator: "Indicator" },
  formHint: "The pill floats 10px below the top with a shadow; the notch is a 240×32 black notch at the top centre with icons on both sides when collapsed, and choosing it moves the island back to the centre of the screen; the indicator keeps only a slim 112×6 bar when idle so clicks pass through below, expanding on messages or hover.",
  formHintMac: "Auto uses the notch on screens that have one and Top on other screens. The pill floats 10px below the menu bar; the notch hugs the camera notch on screens that have one, and choosing it moves the island back to the centre of the screen; the indicator keeps only a slim bar when idle, expanding on messages or hover. On a notched screen, Top, Pill and Indicator move below the menu bar.",
  formOffTopHint: "Has no effect while the island is docked to the bottom or a side; it applies again once back at the top.",
  dragTitle: "Dragging",
  dragGrid: "Show centre lines while dragging",
  dragGridHint: "Draws dashed horizontal and vertical centre lines across the current screen while you drag the island, splitting it into quarters. Near the middle of any screen edge the island gently snaps to centre; that works with the lines off too.",
  opacity: "Opacity",
  opacityHint: "Adjusts only the island's background fill while keeping text and icons opaque.",
  islandOpacity: "Island opacity",
  islandOpacityHint: "Dims the entire island, including text, icons and the open panel.",
  marginY: "Top margin",
  topFilletRadius: "Docked corner radius",
  islandCornerRadius: "Island corner radius",
  islandCornerShape: "Corner style",
  cornerShapeSquircle: "Squircle",
  cornerShapeRound: "Round",
  maxPanelHeight: "Panel height",
  panelWidth: "Panel width",
  collapsedWidthExtra: "Width adjustment",
  collapsedWidthHint: "Widens or narrows the width that follows the content, up to what your display fits. Or point at the collapsed island's side until a line shows, then drag it.",
  collapsedWidthMode: "Collapsed island width",
  collapsedWidthModeHint: "Auto follows content; Fixed locks a steady pixel width; Top strip spans a percentage of the display width and pairs with Floating pill as a floating top bar.",
  collapsedWidthModeNotchHint: "Disabled in Notch or Taskbar mode where width is constrained.",
  collapsedWidthModeOptions: { auto: "Auto", fixed: "Fixed width", strip: "Top strip" },
  collapsedFixedWidth: "Fixed width",
  collapsedFixedWidthHint: "Locks the collapsed bar width and clamps automatically on narrower displays.",
  collapsedStripPercent: "Top strip display span",
  collapsedStripPercentHint: "Percentage of the current display's usable width; 85% keeps window corner buttons clear by default.",
  collapsedStripWideWarning: "Near full width may cover corner buttons of maximized windows; consider floating mode, edge tucking or a shortcut.",
  collapsedHeightPreset: "Collapsed island height",
  collapsedHeightPresetHint: "Adjusts the collapsed bar thickness; Compact works well with Top strip to stay clear of title bars.",
  collapsedHeightPresetOptions: { compact: "Compact 30px", standard: "Standard 38px", tall: "Tall 44px" },
  collapsedEdgeResize: "Drag edges to resize",
  collapsedEdgeResizeOptions: { alt: "Hold Alt", hold: "Long press", hover: "Hover", off: "Off" },
  collapsedEdgeResizeAltMac: "Hold ⌥",
  collapsedEdgeResizeHint: "When the line on the collapsed island's left and right edges shows up. Hold Alt: only while you hold Alt and point at an edge. Long press: press and hold still on an edge, then drag. Hover: as soon as you point at an edge. Off: never, and the edges can't be dragged. You can still set the width with the slider above, or right-click the collapsed island and choose Resize.",
  collapsedEdgeResizeHintMac: "When the line on the collapsed island's left and right edges shows up. Hold ⌥: only while you hold Option and point at an edge. Long press: press and hold still on an edge, then drag. Hover: as soon as you point at an edge. Off: never, and the edges can't be dragged. You can still set the width with the slider above, or right-click the collapsed island and choose Resize.",
  collapsedResizeBadge: "Show width while dragging",
  collapsedResizeBadgeHint: "Shows \"Bar width +N\" and the step name below the collapsed island while you drag its edges.",
  panelSizeHint: "Pages use this width and base height by default (AI Agent, Clipboard, To-do, Calendar and some official plugin pages open taller by default relative to this height). The Home page follows too: two rows of widgets, more columns when the panel is wider, and smaller widgets when it is too narrow for 6 columns. Pages resized on the island keep their own size instead, listed below.",
  sharePageSize: "Use the Home size for all pages",
  sharePageSizeHint: "When on, Home, built-in pages and plugin pages share one width and height: use the sliders below or drag the edge of any page on the island, and every page changes together, including pages you resized before. Popups and the side docks keep their own size. Turn this off to restore individual page sizes.",
  ownPageSizes: (count) => `${count} ${count === 1 ? "page has its" : "pages have their"} own size and won't follow this. To change them together, turn on \"Use the Home size for all pages\" above.`,
  pageSizes: "Page sizes",
  pageSizesHint: "Pages resized on the island keep their own size, ignoring the panel width and height above, and are listed below; reset them to go back to the defaults. With none listed, every page uses the defaults.",
  pageSizesReset: "Reset all",
  pageSizeReset: "Reset",
  pageSizeValue: (width, height) => `${width} × ${height} px`,
  launchAtStartup: "Launch at startup",
  launchAtStartupMac: "Open at login",
  trayIcon: "Show icon in the system tray",
  trayIconMac: "Show icon in the menu bar",
  trayIconHiddenHint: "While the icon is hidden, opening Fuyu again from the Start menu or a desktop shortcut brings up this page.",
  trayIconHiddenHintMac: "While the icon is hidden, opening Fuyu again from Applications, Launchpad or Spotlight brings up this page.",
  trayCard: "Tray card style",
  trayCardMac: "Menu bar card style",
  trayCardHint: "The card that opens when you click the tray icon (left or right click).",
  trayCardHintMac: "The card that opens when you click the menu bar icon, including Control-click and right-click.",
  trayCardOffHint: "The card isn't available while the tray icon is hidden.",
  trayCardOffHintMac: "The card isn't available while the menu bar icon is hidden.",
  trayPluginCard: (name) => `Show the ${name} card in the tray`,
  trayPluginCardHint: "A status card this plugin offers for the tray card. Off until you turn it on.",
  trayCardLayouts: {
    entry: { label: "Shortcuts", hint: "Everyday features at a glance" },
    status: { label: "Status", hint: "Music, meetings and agents" },
    compact: { label: "Compact", hint: "Smallest and quickest" },
  },
  showTitle: "Show island name",
  displayTitle: "Display",
  notchOther: "Notch effects (the island is not on a screen with a notch right now)",
  minimizeAction: "Minimize button",
  minimizeToTray: "Tray",
  minimizeToMenuBar: "Menu bar",
  minimizeToTop: "Tuck to edge",
  autoTuckSeconds: "Idle time",
  autoTuckRetract: "Tuck again when the pointer leaves",
  autoTuckRetractDelay: "Wait before tucking again",
  minimizeHint: "Whether the island's minimize button hides it in the tray or tucks it to the top edge.",
  minimizeHintMac: "Whether the island's minimize button hides it in the menu bar or tucks it to the top edge.",
  seconds: (value) => `${value} s`,
  minutes: (value) => `${value} min`,
  resetToDefault: "Reset to default",
};
