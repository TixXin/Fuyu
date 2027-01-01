import type { TuckMode } from "../../../lib/settings/tuckMode";
import type { CollapseMode, ExpandStartPage, HoverPreviewEmptyAction, HoverPreviewLayout, HoverPreviewSource, IslandHover, IslandMotion, PageSwitchEffect, PageSwitchIndicator, PageSwitchSpeed, PanelWheelSwitchModifiers, TuckHintStyle, TuckStyle, WidgetEntrance } from "../../../lib/settings/types";

type TuckModeStatus = TuckMode | "nothing";

export type TuckHold = "todo" | "agent" | "music" | "messages";

export type SettingsExpandText = {
  title: string;
  trigger: string;
  click: string;
  hover: string;
  preview: string;
  edgePush: string;
  previewAutoExpand: string;
  previewAutoExpandHint: string;
  previewAutoExpandOff: string;
  previewSources: string;
  previewSourcesHint: string;
  previewSourceNames: Record<HoverPreviewSource, string>;
  previewMoveUp: string;
  previewMoveDown: string;
  previewEmptyAction: string;
  previewEmptyActionHint: string;
  previewEmptyActions: Record<HoverPreviewEmptyAction, string>;
  previewLayout: string;
  previewLayoutHint: string;
  previewLayouts: Record<HoverPreviewLayout, string>;
  previewRotate: string;
  previewRotateHint: string;
  previewChipContext: string;
  previewChipContextHint: string;
  clickCollapseOnLeave: string;
  clickCollapseOnLeaveHint: string;
  collapseMode: string;
  collapseModeHint: string;
  collapseModeOptions: Record<CollapseMode, string>;
  collapseModeFollowGlobal: string;
  pageCollapseModes: string;
  pageCollapseModesHint: string;
  pageCollapseModesCount: (count: number) => string;
  hoverDelay: string;
  hoverCollapseDelay: string;
  hoverSwitchPage: string;
  hoverSwitchPageHint: string;
  hoverSwitchDelay: string;
  wheelSwitchPage: string;
  wheelSwitchPageHint: string;
  panelWheelSwitch: string;
  panelWheelSwitchHint: string;
  panelWheelSwitchOptions: Record<PanelWheelSwitchModifiers, string>;
  panelWheelSwitchMacAlt: string;
  panelWheelSwitchMacCtrl: string;
  expandStartPage: string;
  expandStartPageHint: string;
  expandStartPageOptions: Record<ExpandStartPage, string>;
  expandStartPageId: string;
  tuckTitle: string;
  revealTitle: string;
  holdMusic: string;
  holdMusicElsewhere: string;
  revealOnMessage: string;
  tuckedHover: string;
  tuckedHoverReveal: string;
  tuckedHoverExpand: string;
  tuckStyle: string;
  tuckStyleHint: string;
  tuckStyleEdge: string;
  tuckStyleLine: string;
  tuckStyleHidden: string;
  tuckHint: string;
  tuckHintHint: string;
  tuckHintNone: string;
  tuckHintDot: string;
  tuckHintGlow: string;
  tuckHintColor: string;
  tuckHintColorContrast: string;
  tuckHintColorIsland: string;
  tuckHintColorCustom: string;
  tuckHintCustomColor: string;
  tuckHintBreathe: string;
  tuckHintBreatheHint: string;
  motion: string;
  motionHint: string;
  motionUnified: string;
  motionPop: string;
  motionLively: string;
  motionSpring: string;
  motionSnappy: string;
  motionSoft: string;
  motionUnfold: string;
  motionGrow: string;
  motionSmooth: string;
  motionFast: string;
  motionBouncy: string;
  motionNone: string;
  motionPlay: string;
  motionCurve: string;
  motionSpeed: string;
  motionSpeedHint: string;
  bounce: string;
  bounceHint: string;
  bounceSubtle: string;
  bounceRegular: string;
  bounceBouncy: string;
  widgetEntrance: string;
  widgetEntranceHint: string;
  widgetEntrances: Record<WidgetEntrance, string>;
  widgetData: string;
  widgetDataHint: string;
  noticePulse: string;
  noticePulseHint: string;
  switchTitle: string;
  switchPanel: string;
  switchPanelHint: string;
  switchSettings: string;
  switchSettingsHint: string;
  switchEffects: Record<PageSwitchEffect, string>;
  switchIndicator: string;
  switchIndicatorHint: string;
  switchIndicators: Record<PageSwitchIndicator, string>;
  switchSpeed: string;
  switchSpeeds: Record<PageSwitchSpeed, string>;
  switchDirectional: string;
  switchDirectionalHint: string;
  switchTry: string;
  hoverEffect: string;
  hoverMotionHint: string;
  hoverBounce: string;
  hoverNear: string;
  hoverSubtle: string;
  hoverBold: string;
  hoverDrop: string;
  hoverTouch: string;
  hoverNone: string;
  hoverHaptic: string;
  hoverHapticHint: string;
  hoverHapticStrength: string;
  hoverHapticStrengthHint: string;
  hoverHapticLight: string;
  hoverHapticMedium: string;
  hoverHapticStrong: string;
  clickHint: string;
  hoverHint: string;
  previewHint: string;
  edgePushHint: string;
  instant: string;
  pageKeys: string;
  pageKeysHint: string;
  pageKeysOpen: string;
  alertsTitle: string;
  tuckLookTitle: string;
  tuckLipHeight: string;
  tuckLipHeightHint: string;
  tuckLipWidth: string;
  tuckLipWidthHint: string;
  tuckLipWidthFull: string;
  tuckedHoverDelay: string;
  tuckedHoverDelayHint: string;
  pixels: (value: number) => string;
  tuckWhenTitle: string;
  tuckMode: string;
  tuckModeHint: string;
  tuckModes: Record<TuckMode, string>;
  tuckModeStatus: Record<TuckModeStatus, string>;
  tuckScenesToo: string;
  tuckPreviewLabel: string;
  tuckTry: string;
  tuckTryHint: string;
  tuckStyleHints: Record<TuckStyle, string>;
  tuckHintStyleHints: Record<TuckHintStyle, string>;
  tuckHintColorHint: string;
  holds: string;
  holdsHint: string;
  holdChips: Record<TuckHold, string>;
  motionHints: Record<IslandMotion, string>;
  hoverHints: Record<IslandHover, string>;
};

export const zhCN: SettingsExpandText = {
  title: "展开",
  trigger: "展开方式",
  click: "点击",
  hover: "鼠标悬停",
  preview: "悬停预览",
  edgePush: "推屏幕边缘",
  previewAutoExpand: "预览时继续停留自动展开",
  previewAutoExpandHint: "默认关闭；开启后，鼠标继续停在预览卡上满设定时间后自动展开完整面板",
  previewAutoExpandOff: "关闭",
  previewSources: "预览显示内容",
  previewSourcesHint: "勾选参与悬停预览的卡片，并用上下按钮调整优先顺序",
  previewSourceNames: {
    agent: "AI 代理",
    music: "正在播放",
    meeting: "日程与会议",
    todo: "待办任务",
    unread: "未读消息",
    timer: "计时器",
    clock: "时间与日期",
  },
  previewMoveUp: "上移",
  previewMoveDown: "下移",
  previewEmptyAction: "没有活跃内容时",
  previewEmptyActionHint: "勾选的卡片都没有活跃数据时，悬停预览显示什么",
  previewEmptyActions: {
    summary: "今日概览",
    clock: "显示时间",
    hide: "不弹出预览",
  },
  previewLayout: "预览布局",
  previewLayoutHint: "单卡更紧凑；双卡并排可在有多个活跃项时一次看两条",
  previewLayouts: {
    single: "单卡",
    dual: "双卡并排",
  },
  previewRotate: "多卡自动轮播",
  previewRotateHint: "有多个预览项时每隔几秒自动切换；鼠标停在预览卡上时自动暂停",
  previewChipContext: "悬停芯片显示详情",
  previewChipContextHint: "鼠标停在收起的岛上的图标或插件（如 CPU、天气、Agent 计数）时，在预览区直接显示其详情，不再弹出遮挡气泡",
  clickCollapseOnLeave: "鼠标移开后自动收起",
  clickCollapseOnLeaveHint: "点开面板看完后，鼠标移出就自动收起，不用再点外部",
  collapseMode: "收起方式",
  collapseModeHint: "控制展开后的岛什么时候自动收起；选「点岛外才收起」时，悬停展开后没点过岛的，鼠标离开仍会收起；选「只点收起按钮或快捷键」时，展开后的页头右上角会显示收起按钮，按 Esc 或展开快捷键也能收起",
  collapseModeOptions: {
    leave: "鼠标离开就收起",
    outside: "点岛外才收起",
    manual: "只点收起按钮或快捷键",
  },
  collapseModeFollowGlobal: "跟随全局",
  pageCollapseModes: "按页面单独设置",
  pageCollapseModesHint: "为单个岛页覆盖上面的收起方式，未单独设置的页面跟随全局",
  pageCollapseModesCount: (count) => (count === 0 ? "全部跟随全局" : `已单独设置 ${count} 页`),
  hoverDelay: "悬停多久后展开",
  hoverCollapseDelay: "鼠标移开后收起前等待",
  hoverSwitchPage: "悬停切换页面",
  hoverSwitchPageHint: "鼠标停在展开后顶部的页面图标上，就切到那一页，不用点击；划过的图标不会切换",
  hoverSwitchDelay: "悬停多久后切换",
  wheelSwitchPage: "页头滚轮切页",
  wheelSwitchPageHint: "在展开面板顶部的图标栏上滚动滚轮切换上一页 / 下一页，不影响内容区自己的滚动",
  panelWheelSwitch: "修饰键 + 滚轮切页",
  panelWheelSwitchHint: "在展开面板任意位置按住选定修饰键并滚动滚轮切换上一页 / 下一页；不按修饰键时照常滚动内容或调节音乐进度条",
  panelWheelSwitchOptions: { off: "关闭", Alt: "Alt", Ctrl: "Ctrl", Shift: "Shift" },
  panelWheelSwitchMacAlt: "⌥ Option",
  panelWheelSwitchMacCtrl: "⌘ / Ctrl",
  expandStartPage: "展开时先显示",
  expandStartPageHint: "悬停、点击或快捷键展开面板时先进哪一页。「当前活动」按收起栏正在显示的内容选页面，例如正在执行的 Agent、正在播放的音乐、快开始的会议，没有时看有没有未读消息，再没有就回到首页。有待处理的紧急提醒（如 Agent 待批准）时总是先打开它",
  expandStartPageOptions: { home: "首页", last: "上次停留的页面", fixed: "指定页面", active: "当前活动" },
  expandStartPageId: "指定的页面",
  tuckTitle: "贴边隐藏",
  revealTitle: "露出",
  holdMusic: "音乐播放中不收起",
  holdMusicElsewhere: "播放音乐时岛一直留在屏幕上。和「岛 → 展开与贴边 → 贴边隐藏」里的是同一个开关，打开了自动收起才起作用。",
  revealOnMessage: "有新消息时露出",
  tuckedHover: "鼠标移到隐藏的岛上",
  tuckedHoverReveal: "只露出岛",
  tuckedHoverExpand: "展开面板",
  tuckStyle: "露出样式",
  tuckStyleHint: "顶边和底边贴边隐藏后露出多少",
  tuckStyleEdge: "标准露边",
  tuckStyleLine: "极简细线",
  tuckStyleHidden: "贴边隐身",
  tuckHint: "隐身记号",
  tuckHintHint: "隐身提示：贴边隐身时在屏幕边缘留个小记号，表示岛还在运行，不挡鼠标",
  tuckHintNone: "无",
  tuckHintDot: "小圆点",
  tuckHintGlow: "光晕",
  tuckHintColor: "记号颜色",
  tuckHintColorContrast: "白色描边",
  tuckHintColorIsland: "跟随岛色",
  tuckHintColorCustom: "自选",
  tuckHintCustomColor: "自选颜色",
  tuckHintBreathe: "记号呼吸",
  tuckHintBreatheHint: "提示呼吸：记号慢慢明暗变化；系统开了减少动画时一直常亮",
  motion: "开合动画",
  motionHint: "鼠标移到格子上就演一次，点一下选用",
  motionUnified: "一体弹",
  motionPop: "弹开",
  motionLively: "灵动",
  motionSpring: "弹性",
  motionSnappy: "利落",
  motionSoft: "柔弹",
  motionUnfold: "先横后竖",
  motionGrow: "生长",
  motionSmooth: "平滑",
  motionFast: "快速",
  motionBouncy: "Q 弹",
  motionNone: "无动画",
  motionPlay: "播放一次",
  motionCurve: "动画曲线",
  motionSpeed: "动画速度",
  motionSpeedHint: "对所有开合动画生效；系统开启「减少动画」时不生效",
  bounce: "弹开的回弹",
  bounceHint: "弹动幅度：到位时冲过头多少；悬停效果「碰到弹一下」也跟着变",
  bounceSubtle: "轻微",
  bounceRegular: "常规",
  bounceBouncy: "弹动",
  widgetEntrance: "小组件出场动效",
  widgetEntranceHint: "面板展开时首页的小组件怎么出现；轮播每次换一种，下次展开时生效",
  widgetEntrances: {
    shuffle: "轮播",
    fade: "整体淡入",
    spread: "跟着面板撑开",
    curtain: "幕布",
    wave: "光波",
    ripple: "涟漪",
    skeleton: "骨架扫光",
    trace: "描边点亮",
    glow: "逐个通电",
    drop: "落位",
    bubble: "水母吐泡泡",
    focus: "对焦",
    flip: "翻牌",
  },
  widgetData: "数据动效",
  widgetDataHint: "小组件出现时，圆环扫出来、数字跳到位、进度条灌满、格子一波波亮起",
  noticePulse: "新通知光效",
  noticePulseHint: "新通知到达时，收起的岛边缘按来源颜色描边闪两下，上下边扫过一道光波纹。通知上的按钮优先响应点击、不会误展开岛（操作防误触），这一项一直开着，不受这个开关影响",
  switchTitle: "切换动效",
  switchPanel: "面板换页",
  switchPanelHint: "点页签、箭头，按 ← → 或左右滑动换页时；面板刚展开时由开合动画负责，不播",
  switchSettings: "设置窗口换页",
  switchSettingsHint: "点侧栏、点上面的标签换页时；从搜索结果跳过去不播",
  switchEffects: {
    carousel: "轮播",
    fade: "淡入",
    ripple: "涟漪",
    wipe: "幕布",
    sheen: "光扫",
    pixel: "像素溶解",
    none: "无",
  },
  switchIndicator: "标签和侧栏的高亮",
  switchIndicatorHint: "换页时设置窗口里标签的下划线、侧栏的高亮块怎么挪过去",
  switchIndicators: {
    stretch: "伸缩",
    slide: "滑动",
    jump: "直接跳",
  },
  switchSpeed: "速度",
  switchSpeeds: {
    fast: "快",
    normal: "标准",
    slow: "慢",
  },
  switchDirectional: "跟着方向",
  switchDirectionalHint: "往后翻从后面来、往前翻从前面来，涟漪从点的地方扩散；关掉时都从中间开始",
  switchTry: "试一下",
  hoverEffect: "悬停效果",
  hoverMotionHint: "鼠标靠近收起的岛时它怎么变；移到格子上就演一次",
  hoverBounce: "碰到弹一下",
  hoverNear: "靠近就鼓",
  hoverSubtle: "轻轻鼓起",
  hoverBold: "明显变胖",
  hoverDrop: "只往下鼓",
  hoverTouch: "碰到才鼓",
  hoverNone: "不变化",
  hoverHaptic: "鼠标进岛时触控板轻震",
  hoverHapticHint: "鼠标从外面移进收起的岛时轻震一下；展开后在面板里移动不震，短时间内来回划过不连震",
  hoverHapticStrength: "震动强度",
  hoverHapticStrengthHint: "切换档位时立刻轻震一次以供对比",
  hoverHapticLight: "轻",
  hoverHapticMedium: "中",
  hoverHapticStrong: "重",
  clickHint: "点一下岛才展开",
  hoverHint: "鼠标移上去就展开，移开收起",
  previewHint: "悬停先出轻量预览卡，点击或向下滚动再展开",
  edgePushHint: "抵住屏幕顶/底边持续推挤或轻碰两次才展开，避免误触标签栏；仍可直接点击",
  instant: "立即",
  pageKeys: "页面切换快捷键",
  pageKeysHint: "数字键切页、上一页和下一页，在「快捷键 › 岛上」里改。",
  pageKeysOpen: "去设置",
  alertsTitle: "在岛上提示",
  tuckLookTitle: "隐藏后的样子",
  tuckLipHeight: "露出高度",
  tuckLipHeightHint: "露出的那一条有多高；点上面的样式会回到那一档的高度",
  tuckLipWidth: "露出宽度",
  tuckLipWidthHint: "调窄后只在中间露一小段，两侧的点击直接给下面的窗口，比如浏览器的标签页；贴左右侧边和有刘海时不变",
  tuckLipWidthFull: "和岛一样宽",
  tuckedHoverDelay: "停多久才露出",
  tuckedHoverDelayHint: "鼠标在隐藏的岛上停够这么久才滑出来，快速擦过不会弹出",
  pixels: (value) => `${value} 像素`,
  tuckWhenTitle: "什么时候收起",
  tuckMode: "自动贴边隐藏",
  tuckModeHint: "「只在这些时候」平时不收，只在选中的情况里贴边；「闲着就收」是一段时间没有操作就贴边。",
  tuckModes: { never: "从不", scenes: "只在这些时候", idle: "闲着就收" },
  tuckModeStatus: {
    never: "岛一直留在屏幕上。手动贴边不受影响。",
    scenes: "平时是胶囊。下面的情况出现时贴到屏幕边，离开就恢复。",
    idle: "一段时间没有操作就贴到屏幕边，只露出一条边。",
    nothing: "下面还没有会生效的情况，岛现在不会自己贴边。",
  },
  tuckScenesToo: "这些时候也收",
  tuckPreviewLabel: "屏幕顶边，按下面的设置画",
  tuckTry: "试一下",
  tuckTryHint: "演鼠标碰到顶边、岛滑出来再收回去，只在这里演",
  tuckStyleHints: {
    edge: "露出 10 像素的一条边，鼠标碰到就滑出来",
    line: "只露一条 4 像素的细线",
    hidden: "完全不露；鼠标推到屏幕边缘照常唤醒",
  },
  tuckHintStyleHints: {
    none: "什么都不留",
    dot: "屏幕边下方一个小圆点",
    glow: "贴着屏幕边的一道短光",
  },
  tuckHintColorHint: "提示颜色：白色描边、跟随岛色，或点彩色那格自选颜色",
  holds: "这些时候不收起",
  holdsHint: "有正在进行的待办、Agent 在等你、音乐播放中、有未读消息时，岛一直留在屏幕上；音乐这项和「音乐」页里的是同一个开关",
  holdChips: { todo: "待办", agent: "Agent", music: "音乐", messages: "消息" },
  motionHints: {
    unified: "默认。宽、高、圆角跟着同一根弹簧一起张开，冲过头一点再回来；内容从顶上由小放大，收起时轻轻一收就停",
    pop: "一下子张开，宽和高都冲过头一点再回来，收起时不回弹",
    lively: "快速冲出去、微微回一下，内容由模糊变清楚",
    spring: "和官网上的岛一样的弹簧",
    snappy: "很快到位，几乎不晃",
    soft: "柔和的弹簧，几乎不弹",
    unfold: "先横着拉开，再往下落",
    grow: "内容从岛里长出来",
    smooth: "平滑展开，不回弹",
    fast: "最快到位，不回弹",
    bouncy: "到位后弹几下",
    none: "直接切换，没有动画",
  },
  hoverHints: {
    bounce: "默认。碰到岛就变宽一点、轻轻弹一下",
    near: "鼠标靠近就慢慢鼓起，越近越胖",
    subtle: "和「靠近就鼓」一样，幅度小一半",
    bold: "鼓得更大、更慢",
    drop: "只往下鼓，几乎不变宽",
    touch: "碰到岛才鼓起来",
    none: "不变化",
  },
};

export const en: SettingsExpandText = {
  title: "Opening",
  trigger: "Open the island by",
  click: "Click",
  hover: "Hover",
  preview: "Hover preview",
  edgePush: "Push screen edge",
  previewAutoExpand: "Auto-open while hovering preview",
  previewAutoExpandHint: "Off by default; when enabled, resting on the preview card expands the full panel after the chosen time",
  previewAutoExpandOff: "Off",
  previewSources: "Preview content",
  previewSourcesHint: "Choose which cards appear in hover preview and reorder their priority",
  previewSourceNames: {
    agent: "AI Agent",
    music: "Now Playing",
    meeting: "Calendar & meetings",
    todo: "Tasks",
    unread: "Unread messages",
    timer: "Timers",
    clock: "Clock & date",
  },
  previewMoveUp: "Move up",
  previewMoveDown: "Move down",
  previewEmptyAction: "When nothing is active",
  previewEmptyActionHint: "What hover preview shows when none of the selected items are active",
  previewEmptyActions: {
    summary: "Today overview",
    clock: "Clock & date",
    hide: "Stay closed",
  },
  previewLayout: "Preview layout",
  previewLayoutHint: "Single card stays compact; side-by-side shows two cards when multiple items are active",
  previewLayouts: {
    single: "Single card",
    dual: "Side by side",
  },
  previewRotate: "Auto-rotate cards",
  previewRotateHint: "Cycles through multiple preview cards automatically; pauses while hovered",
  previewChipContext: "Preview hovered bar item",
  previewChipContextHint: "Hovering a collapsed bar icon or plugin (CPU, weather, agent badge) shows its details in the preview drawer instead of an overlapping tooltip",
  clickCollapseOnLeave: "Close when pointer leaves",
  clickCollapseOnLeaveHint: "Closes the panel after the pointer leaves, without clicking outside",
  collapseMode: "Close the island by",
  collapseModeHint: "Choose when the open island closes on its own. With When clicking outside, an island opened by hover that you never clicked still closes when the pointer leaves. With Only via button or shortcut, a close button appears at the top-right of the open island, and Esc or the open shortcut still closes it",
  collapseModeOptions: {
    leave: "When pointer leaves",
    outside: "When clicking outside",
    manual: "Only via button or shortcut",
  },
  collapseModeFollowGlobal: "Follow global",
  pageCollapseModes: "Per-page closing",
  pageCollapseModesHint: "Override the closing rule for specific pages; others follow the global setting",
  pageCollapseModesCount: (count) => (count === 0 ? "All follow global" : `${count} ${count === 1 ? "page" : "pages"} customized`),
  hoverDelay: "Hover time before opening",
  hoverCollapseDelay: "Wait before closing after leaving",
  hoverSwitchPage: "Switch pages on hover",
  hoverSwitchPageHint: "Resting the pointer on a page icon at the top of the open island opens that page, no click needed; icons the pointer passes over do not",
  hoverSwitchDelay: "Hover time before switching",
  wheelSwitchPage: "Scroll header to switch pages",
  wheelSwitchPageHint: "Scroll over the top page icon bar of the open panel to switch pages without interfering with page scrolling",
  panelWheelSwitch: "Modifier + wheel to switch pages",
  panelWheelSwitchHint: "Hold the chosen modifier key and scroll anywhere on the open panel to switch pages; scrolling without it keeps normal scrolling and music progress seek",
  panelWheelSwitchOptions: { off: "Off", Alt: "Alt", Ctrl: "Ctrl", Shift: "Shift" },
  panelWheelSwitchMacAlt: "⌥ Option",
  panelWheelSwitchMacCtrl: "⌘ / Ctrl",
  expandStartPage: "Open the panel on",
  expandStartPageHint: "Which page the panel shows first when it opens by hover, click or shortcut. Current activity follows what the collapsed bar is showing, such as a running agent, playing music or an upcoming meeting; then unread messages; otherwise Home. An urgent alert (such as an agent waiting for approval) always opens first",
  expandStartPageOptions: { home: "Home", last: "Last page you were on", fixed: "A chosen page", active: "Current activity" },
  expandStartPageId: "Page to open",
  tuckTitle: "Tuck to edge",
  revealTitle: "Sliding out",
  holdMusic: "Stay out while music plays",
  holdMusicElsewhere: "While music plays, the island stays on screen. It is the same switch as in Island → Opening and tucking → Tucking, and works only when auto tuck is on.",
  revealOnMessage: "Slide out for new messages",
  tuckedHover: "Pointer on a tucked island",
  tuckedHoverReveal: "Slides it out",
  tuckedHoverExpand: "Opens the panel",
  tuckStyle: "Tucked edge",
  tuckStyleHint: "How much shows when tucked at the top or bottom edge",
  tuckStyleEdge: "Standard edge",
  tuckStyleLine: "Thin line",
  tuckStyleHidden: "Hidden",
  tuckHint: "Hidden mark",
  tuckHintHint: "Hidden hint: leaves a tiny mark at the screen edge so you know the island is still running; clicks pass through it",
  tuckHintNone: "None",
  tuckHintDot: "Dot",
  tuckHintGlow: "Glow",
  tuckHintColor: "Mark color",
  tuckHintColorContrast: "White",
  tuckHintColorIsland: "Island",
  tuckHintColorCustom: "Custom",
  tuckHintCustomColor: "Custom color",
  tuckHintBreathe: "Breathing mark",
  tuckHintBreatheHint: "Breathing hint: the mark slowly fades in and out; it stays steady when the system reduces motion",
  motion: "Open and close",
  motionHint: "Point at a tile to play it once, click to use it",
  motionUnified: "Unified",
  motionPop: "Pop",
  motionLively: "Lively",
  motionSpring: "Spring",
  motionSnappy: "Snappy",
  motionSoft: "Soft spring",
  motionUnfold: "Unfold",
  motionGrow: "Grow",
  motionSmooth: "Smooth",
  motionFast: "Fast",
  motionBouncy: "Bouncy",
  motionNone: "None",
  motionPlay: "Play it",
  motionCurve: "Animation curve",
  motionSpeed: "Animation speed",
  motionSpeedHint: "Applies to all open and close presets; ignored when the system reduces motion",
  bounce: "Pop overshoot",
  bounceHint: "Bounce strength: how far it swings past the end; also sets the Bounce hover effect",
  bounceSubtle: "Subtle",
  bounceRegular: "Regular",
  bounceBouncy: "Bouncy",
  widgetEntrance: "Widget entrance",
  widgetEntranceHint: "How the widgets on the Home page appear when the panel opens; Shuffle picks a new one each time. Applies the next time it opens",
  widgetEntrances: {
    shuffle: "Shuffle",
    fade: "Fade in",
    spread: "Spread with the panel",
    curtain: "Curtain",
    wave: "Light wave",
    ripple: "Ripple",
    skeleton: "Skeleton sweep",
    trace: "Outline trace",
    glow: "Switch on",
    drop: "Drop in",
    bubble: "Jellyfish bubbles",
    focus: "Focus pull",
    flip: "Flip",
  },
  widgetData: "Data motion",
  widgetDataHint: "As widgets appear, rings sweep in, numbers count up, bars fill and grids light up in a wave",
  noticePulse: "New notice glow",
  noticePulseHint: "When a new notice arrives, the collapsed island's edge flashes twice in the source's color and a light ripple sweeps along its top and bottom. Buttons on a notice always take the click first instead of expanding the island (accidental-click guard); that stays on and is not affected by this switch",
  switchTitle: "Page transitions",
  switchPanel: "Panel pages",
  switchPanelHint: "When you click a tab or an arrow, press ← → or swipe; not when the panel first opens, the open animation covers that",
  switchSettings: "Settings pages",
  switchSettingsHint: "When you click the sidebar or a tab; jumping from a search result skips it",
  switchEffects: {
    carousel: "Shuffle",
    fade: "Fade",
    ripple: "Ripple",
    wipe: "Curtain",
    sheen: "Sheen",
    pixel: "Pixel dissolve",
    none: "None",
  },
  switchIndicator: "Tab and sidebar highlight",
  switchIndicatorHint: "How the tab underline and the sidebar highlight move over in the settings window",
  switchIndicators: {
    stretch: "Stretch",
    slide: "Slide",
    jump: "Jump",
  },
  switchSpeed: "Speed",
  switchSpeeds: {
    fast: "Fast",
    normal: "Normal",
    slow: "Slow",
  },
  switchDirectional: "Follow direction",
  switchDirectionalHint: "Later pages come in from the far side, earlier ones from the near side, and ripples start where you clicked; off, everything starts from the middle",
  switchTry: "Try it",
  hoverEffect: "Hover effect",
  hoverMotionHint: "How the collapsed island reacts as the pointer comes near; point at a tile to play it",
  hoverBounce: "Bounce",
  hoverNear: "Swell nearby",
  hoverSubtle: "Subtle",
  hoverBold: "Bold",
  hoverDrop: "Drop down",
  hoverTouch: "On touch",
  hoverNone: "None",
  hoverHaptic: "Trackpad haptic on island hover",
  hoverHapticHint: "Gives a subtle trackpad tap when the pointer enters the collapsed island; ignored while expanded or during rapid back-and-forth passes",
  hoverHapticStrength: "Haptic strength",
  hoverHapticStrengthHint: "Plays a sample tap whenever you pick a level",
  hoverHapticLight: "Light",
  hoverHapticMedium: "Medium",
  hoverHapticStrong: "Strong",
  clickHint: "Opens only when you click the island",
  hoverHint: "Opens under the pointer, closes when it leaves",
  previewHint: "Shows a compact preview card on hover; click or scroll down to open",
  edgePushHint: "Opens when pushed against the top or bottom screen edge or tapped twice; avoids browser tab mis-triggers",
  instant: "At once",
  pageKeys: "Page switching keys",
  pageKeysHint: "Number keys, next page and previous page are set under Shortcuts › On the island.",
  pageKeysOpen: "Open",
  alertsTitle: "Shown on the island",
  tuckLookTitle: "When tucked",
  tuckLipHeight: "Strip height",
  tuckLipHeightHint: "How tall the visible strip is. Picking a style above resets it to that style's height.",
  tuckLipWidth: "Strip width",
  tuckLipWidthHint: "A narrower strip shows only in the middle, and clicks on either side go to the window below, such as browser tabs. Side edges and the notch are not affected.",
  tuckLipWidthFull: "Same as the island",
  tuckedHoverDelay: "Hover time before it slides out",
  tuckedHoverDelayHint: "The island slides out only after the pointer rests on it this long, so brushing past the edge doesn't open it.",
  pixels: (value) => `${value} px`,
  tuckWhenTitle: "When to tuck",
  tuckMode: "Tuck automatically",
  tuckModeHint: "“At chosen times” keeps the island out and tucks it only in the cases you pick. “When idle” tucks it after a while without use.",
  tuckModes: { never: "Never", scenes: "At chosen times", idle: "When idle" },
  tuckModeStatus: {
    never: "The island stays on screen. Tucking it by hand still works.",
    scenes: "The island stays out. It tucks to the edge in the cases below and comes back afterwards.",
    idle: "The island tucks to the edge after a while without use and shows only a strip.",
    nothing: "Nothing below applies yet, so the island does not tuck by itself.",
  },
  tuckScenesToo: "Also tuck at these times",
  tuckPreviewLabel: "The top of the screen, drawn with the settings below",
  tuckTry: "Try it",
  tuckTryHint: "Plays the pointer touching the top edge and the island sliding out and back, only here",
  tuckStyleHints: {
    edge: "A 10 px edge shows and slides out under the pointer",
    line: "Only a 4 px line shows",
    hidden: "Nothing shows; pushing the pointer to the screen edge still wakes it",
  },
  tuckHintStyleHints: {
    none: "Leaves nothing",
    dot: "A small dot just below the screen edge",
    glow: "A short glow along the screen edge",
  },
  tuckHintColorHint: "Hint color: white, the island's color, or pick your own with the rainbow swatch",
  holds: "Stay out while",
  holdsHint: "While a todo is in progress, an agent waits for you, music plays or messages are unread, the island stays on screen; Music is the same switch as on the Music page",
  holdChips: { todo: "Todo", agent: "Agent", music: "Music", messages: "Messages" },
  motionHints: {
    unified: "The default. Width, height and corners spring open together on one spring and settle back; content grows from the top, and it closes with one small, quick settle",
    pop: "Springs open, overshoots a little and comes back; closes without a bounce",
    lively: "Shoots out with a slight bounce; the content sharpens from a blur",
    spring: "The same spring as the island on the website",
    snappy: "Gets there fast with barely a wobble",
    soft: "A gentle spring that barely bounces",
    unfold: "Opens sideways first, then down",
    grow: "The content grows out of the island",
    smooth: "Opens smoothly without overshooting",
    fast: "Gets there quickest without overshooting",
    bouncy: "Bounces a few times as it arrives",
    none: "Switches at once, no animation",
  },
  hoverHints: {
    bounce: "The default. Widens a little with a light bounce once the pointer is on it",
    near: "Swells as the pointer gets close, more the nearer it is",
    subtle: "Like Swell nearby, half as much",
    bold: "Swells more and slower",
    drop: "Grows downward and barely wider",
    touch: "Swells only once the pointer is on it",
    none: "Stays still",
  },
};
