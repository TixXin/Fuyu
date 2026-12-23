export type SettingsCollapsedItemsText = {
  title: string;
  hint: string;
  reset: string;
  previewLabel: string;
  previewHint: string;
  more: (count: number) => string;
  styleOf: (name: string) => string;
  onIsland: string;
  adjust: string;
  lanes: SettingsCollapsedLanesText;
  place: {
    left: (position: number) => string;
    center: (position: number) => string;
    right: (position: number) => string;
    panel: string;
    hidden: string;
    text: string;
    absent: string;
  };
  item: {
    center: string;
    todoCount: string;
    statusLight: string;
    clock: string;
    unread: string;
    mail: string;
    update: string;
    deviceUse: string;
    capsLock: string;
    shelf: string;
    music: string;
    sessionCount: string;
    usage: (agent: string) => string;
  };
  rules: {
    title: string;
    centerConflict: string;
    centerConflictHint: string;
    centerConflictOptions: Record<"hide" | "left" | "right" | "coexist", string>;
    textAlign: string;
    textAlignHint: string;
    textAlignOptions: Record<"left" | "center", string>;
    showQuietButton: string;
    showQuietButtonHint: string;
    sizeNotch: string;
    sizeNotchHint: string;
    openSizes: string;
  };
  arrange: {
    title: string;
    wingAlign: string;
    wingAlignHint: string;
    wingAlignOptions: Record<"in" | "out" | "center", string>;
    toCenter: string;
    toCenterHint: string;
    toCenterAction: string;
  };
};

export type LaneName = "left" | "center" | "right" | "shelf" | "off";

export type SettingsCollapsedLanesText = {
  keys: string;
  onBar: string;
  name: Record<LaneName, string>;
  laneHint: Record<Exclude<LaneName, "off">, string>;
  notchHint: Record<"left" | "center" | "right", string>;
  notchCaption: string;
  mirrorLive: string;
  mirrorAway: string;
  mirrorSide: string;
  mirrorMiss: Record<"silent" | "away" | "big", string>;
  offDrop: string;
  allOn: string;
  dropHere: string;
  denyCenter: string;
  fold: string;
  spilled: string;
  seen: Record<"empty" | "left" | "right", string>;
  seenTitle: Record<"empty" | "left" | "right", string>;
  at: (lane: string, position: number) => string;
  chip: (name: string, lane: string) => string;
  remove: (name: string) => string;
  removeTitle: string;
  restore: (name: string) => string;
  restoreTitle: (lane: string) => string;
  placeIn: (lane: string) => string;
  style: string;
  takeOff: string;
  removed: (name: string) => string;
  placed: (name: string, where: string) => string;
  restored: (name: string, lane: string) => string;
  picked: (name: string, where: string) => string;
  unmoved: string;
  cancelled: string;
  undo: string;
  undone: string;
  resetDone: string;
  styles: string;
  notOn: string;
  showEmpty: (count: number) => string;
  hideEmpty: string;
};

export const zhCN: SettingsCollapsedItemsText = {
  title: "收起的岛上的项目",
  hint: "摘要文字左右两侧的图标。没有内容时（比如没有新邮件）项目不显示，但位置保留。插件的状态项和用量环也在这里统一排列；消息预览、音量和设备提醒这类临时内容不在这里。放进「小面板」的项目收在「+N」里：不占岛上的位置，停在或点「+N」查看。",
  reset: "恢复默认",
  previewLabel: "收起的岛预览",
  previewHint: "点一项，下面定位到它；也可以直接拖",
  more: (count) => `+${count}`,
  styleOf: (name) => `样式：${name}`,
  onIsland: "在岛上",
  adjust: "调整",
  lanes: {
    keys: "拖动换位置 · 空格拿起后用方向键 · 右键有菜单",
    onBar: "在收起的岛上",
    name: { left: "左侧", center: "中间", right: "右侧", shelf: "小面板", off: "可以放上去" },
    laneHint: { left: "摘要左边", center: "无摘要时居中显示", right: "摘要右边", shelf: "一直收在「+N」里，点开才看到，不占条上的位置" },
    offDrop: "松手就拿下来",
    allOn: "都放上去了",
    dropHere: "拖到这里",
    notchHint: { left: "刘海左边", center: "刘海右边最前", right: "刘海右边" },
    notchCaption: "现在是刘海模式：中间被摄像头挡住，不显示文字。每侧至少放两项，一侧不够时靠刘海的项目换到这一侧",
    mirrorLive: "这是岛上现在的样子。点一项，下面定位到它；也可以直接拖",
    mirrorAway: "岛现在展开着，或者藏到屏幕边上了，这是它上一次收起时的样子",
    mirrorSide: "岛贴在屏幕侧边，这时显示的是侧边栏，收起的岛上的项目不在上面",
    mirrorMiss: {
      silent: "没收到岛的画面（岛没在运行，或是旧版本），这里是示意图，可能和岛上不一样",
      away: "岛现在展开着，或者藏到屏幕边上了，等它收起来再画；这里先是示意图",
      big: "岛现在的样子太复杂，没法照原样画，这里是示意图",
    },
    denyCenter: "中间只放中心图案和剩余待办数",
    fold: "放不下，后面的收进 +N",
    spilled: "刘海旁放不下，收进了 +N",
    seen: { empty: "暂无内容", left: "在左侧", right: "在右侧" },
    seenTitle: {
      empty: "现在没有内容，岛上不显示，有内容时才出现在这个位置",
      left: "刘海左边不到两项，这一项换到了刘海左边显示",
      right: "刘海右边不到两项，这一项换到了刘海右边显示",
    },
    at: (lane, position) => `${lane}第 ${position} 个`,
    chip: (name, lane) => `${name}，${lane}`,
    remove: (name) => `把${name}拿下来`,
    removeTitle: "拿下来",
    restore: (name) => `把${name}放上去`,
    restoreTitle: (lane) => `放回${lane}`,
    placeIn: (lane) => `放在${lane}`,
    style: "样式…",
    takeOff: "拿下来",
    removed: (name) => `已拿下「${name}」`,
    placed: (name, where) => `「${name}」放在${where}`,
    restored: (name, lane) => `「${name}」放回${lane}`,
    picked: (name, where) => `已拿起「${name}」，现在在${where}。方向键移动，回车放下，Esc 取消`,
    unmoved: "已放下，位置没变",
    cancelled: "已取消，回到原位",
    undo: "撤销",
    undone: "已撤销",
    resetDone: "已恢复默认排列",
    styles: "样式",
    notOn: "没放上去",
    showEmpty: (count) => `另有 ${count} 个项目现在没内容，点开看`,
    hideEmpty: "收起现在没内容的项目",
  },
  place: {
    left: (position) => `左侧第 ${position} 个`,
    center: (position) => `中间第 ${position} 个`,
    right: (position) => `右侧第 ${position} 个`,
    panel: "在「+N」小面板里",
    hidden: "不显示",
    text: "文字位",
    absent: "没在岛上",
  },
  item: {
    center: "中心图案",
    todoCount: "剩余待办数",
    statusLight: "浮屿水母",
    clock: "时钟",
    unread: "未读消息",
    mail: "新邮件提醒",
    update: "更新提醒",
    deviceUse: "摄像头 / 麦克风",
    capsLock: "大写锁定",
    shelf: "文件中转数量",
    music: "音乐",
    sessionCount: "会话数 / 会话环",
    usage: (agent) => `用量环 · ${agent}`,
  },
  rules: {
    title: "尺寸与细节",
    centerConflict: "有摘要文字时，居中项目",
    centerConflictHint: "收起的岛中间出现待办、Agent、歌词、会议或岛的名字时，中间那一栏的项目怎么让位；消息预览和强提醒仍优先完整显示。「宽条共存」时中间项目留在正中，文字挪到左边；收起的岛不够宽时改成退到右侧。",
    centerConflictOptions: { hide: "暂时隐藏", left: "退到左侧", right: "退到右侧", coexist: "宽条共存" },
    textAlign: "摘要文字对齐",
    textAlignHint: "控制待办、Agent、会议、歌词与岛的名字在中间文字区的对齐方式。",
    textAlignOptions: { left: "靠左", center: "居中" },
    showQuietButton: "显示右侧快速收起圆点",
    showQuietButtonHint: "没有会话数时在收起的岛上最右侧显示贴边收起小圆点。关掉后，仅保留中间项目时左右完全对称。",
    sizeNotch: "大小、宽度和厚度",
    sizeNotchHint: "贴着刘海时，岛的宽和高跟着刘海走；每侧最多多宽在「显示与刘海」里调。",
    openSizes: "去调大小",
  },
  arrange: {
    title: "岛的形态与排布",
    wingAlign: "两侧内容对齐",
    wingAlignHint: "刘海挡住了正中间，项目分在刘海两侧。贴紧刘海：两侧都挨着刘海，左右对称；靠外：两侧各自贴着岛的外边；各自居中：在每一侧的空位里居中。",
    wingAlignOptions: { in: "贴紧刘海", out: "靠外", center: "各自居中" },
    toCenter: "想让项目在正中间",
    toCenterHint: "刘海挡住了正中间，「中间」的项目会排在刘海右边最前。把岛放到菜单栏下方，时钟这类项目就能在屏幕正中。",
    toCenterAction: "改成菜单栏下 · 贴顶",
  },
};

export const en: SettingsCollapsedItemsText = {
  title: "Items on the collapsed bar",
  hint: "The icons left and right of the summary. An item with nothing to show (no new mail, say) stays out of sight but keeps its place. Plugin status items and usage rings are arranged here too; passing content such as message previews, volume and device alerts is not. Items in the +N panel take no room on the island and show when you hover or click +N.",
  reset: "Reset to default",
  previewLabel: "Collapsed bar preview",
  previewHint: "Click an item to find it below, or drag it",
  more: (count) => `+${count}`,
  styleOf: (name) => `Style: ${name}`,
  onIsland: "On the island",
  adjust: "Adjust",
  lanes: {
    keys: "Drag to move · Space to pick up, then arrow keys · Right-click for a menu",
    onBar: "On the collapsed bar",
    name: { left: "Left", center: "Middle", right: "Right", shelf: "+N panel", off: "Not on the bar" },
    laneHint: { left: "Left of the summary", center: "Centered when no summary text shows", right: "Right of the summary", shelf: "Always kept behind +N; open it to see them, they take no room on the bar" },
    offDrop: "Drop to take it off",
    allOn: "Everything is on the bar",
    dropHere: "Drag here",
    notchHint: { left: "Left of the notch", center: "First right of the notch", right: "Right of the notch" },
    notchCaption: "Notch mode: the camera covers the middle and no text shows. Each side holds at least two items; a short side takes the ones next to the notch",
    mirrorLive: "This is the island right now. Click an item to find it below, or drag it",
    mirrorAway: "The island is open or tucked away; this is how the bar last looked",
    mirrorSide: "The island sits on a screen edge and shows its side column; the bar items are not on it",
    mirrorMiss: {
      silent: "No picture from the island (not running, or an older version); this is a sketch and may differ",
      away: "The island is open or tucked away; it will be drawn once it is back on the bar. This is a sketch for now",
      big: "The bar is too complex to copy as it is; this is a sketch",
    },
    denyCenter: "Only the center pattern and the todo count go in the middle",
    fold: "No room from here on, these go behind +N",
    spilled: "No room beside the notch, kept behind +N",
    seen: { empty: "Empty now", left: "On the left", right: "On the right" },
    seenTitle: {
      empty: "Nothing to show right now, so it is not on the island; it appears here once it has something",
      left: "The left of the notch had fewer than two items, so this one shows there",
      right: "The right of the notch had fewer than two items, so this one shows there",
    },
    at: (lane, position) => `${lane}, no. ${position}`,
    chip: (name, lane) => `${name}, ${lane}`,
    remove: (name) => `Take ${name} off`,
    removeTitle: "Take off",
    restore: (name) => `Put ${name} on the bar`,
    restoreTitle: (lane) => `Back to ${lane}`,
    placeIn: (lane) => `Put in ${lane}`,
    style: "Style…",
    takeOff: "Take off",
    removed: (name) => `Took “${name}” off`,
    placed: (name, where) => `“${name}” is now ${where}`,
    restored: (name, lane) => `“${name}” is back in ${lane}`,
    picked: (name, where) => `Picked up “${name}”, now ${where}. Arrow keys move it, Enter drops it, Esc cancels`,
    unmoved: "Dropped, nothing moved",
    cancelled: "Cancelled, back where it was",
    undo: "Undo",
    undone: "Undone",
    resetDone: "Back to the default layout",
    styles: "Style",
    notOn: "Not on the bar",
    showEmpty: (count) => `${count} more items have nothing to show now; show them`,
    hideEmpty: "Hide items with nothing to show",
  },
  place: {
    left: (position) => `left, no. ${position}`,
    center: (position) => `middle, no. ${position}`,
    right: (position) => `right, no. ${position}`,
    panel: "behind +N",
    hidden: "hidden",
    text: "text slot",
    absent: "not on the island",
  },
  item: {
    center: "Center pattern",
    todoCount: "Todos left",
    statusLight: "Fuyu jellyfish",
    clock: "Clock",
    unread: "Unread messages",
    mail: "New mail",
    update: "Update available",
    deviceUse: "Camera / microphone",
    capsLock: "Caps Lock",
    shelf: "File shelf count",
    music: "Music",
    sessionCount: "Session count / ring",
    usage: (agent) => `Usage ring · ${agent}`,
  },
  rules: {
    title: "Size & details",
    centerConflict: "When summary text shows",
    centerConflictHint: "How items in the middle lane step aside while a to-do, agent title, lyrics, meeting or island name is showing; passing message previews and alerts still take priority. Coexist keeps the items in the centre and moves the text to the left; when the bar is too narrow they move right instead.",
    centerConflictOptions: { hide: "Hide", left: "Move left", right: "Move right", coexist: "Coexist" },
    textAlign: "Summary text alignment",
    textAlignHint: "Aligns to-do, agent, meeting, lyrics and island name text in the middle summary area.",
    textAlignOptions: { left: "Left", center: "Center" },
    showQuietButton: "Show right-side quick tuck dot",
    showQuietButtonHint: "Shows the small edge-tuck dot on the far right when no session count is shown. Turning it off keeps pure centered layouts visually symmetrical.",
    sizeNotch: "Size, width and height",
    sizeNotchHint: "Around the notch, the island's width and height follow the notch; set how wide each side may grow under Display & notch.",
    openSizes: "Adjust size",
  },
  arrange: {
    title: "Island shape & arrangement",
    wingAlign: "Align items beside the notch",
    wingAlignHint: "The notch covers the middle, so items sit on its two sides. Hug the notch: both sides sit against it, mirrored. Outer edges: each side sits against the island's edge. Centered: each side is centered in its own space.",
    wingAlignOptions: { in: "Hug the notch", out: "Outer edges", center: "Centered" },
    toCenter: "Put items in the middle",
    toCenterHint: "The notch covers the middle, so Middle items go first on its right. Move the island below the menu bar and items such as the clock sit in the centre of the screen.",
    toCenterAction: "Below the menu bar",
  },
};
