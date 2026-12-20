export type SettingsColorsText = {
  title: string;
  taskText: string;
  pulse: string;
  islandBackground: string;
  pulseBrightness: string;
  modeTitle: string;
  mode: string;
  modeHint: string;
  modeHintMac: string;
  modes: Record<"dark" | "light" | "system", string>;
  editing: string;
  editingHint: string;
  resetSet: string;
  stayDark: string;
  stayDarkHint: string;
  stayDarkNow: string;
  stayDarkSurfaces: Record<"collapsed" | "panel" | "windows", string>;
  accent: string;
  accentHint: string;
  accentHintMac: string;
  accentSystem: string;
  accentModes: Record<"default" | "windows" | "pick", string>;
  accentColor: string;
  ink: string;
  inkHint: string;
  inkModes: Record<"auto" | "custom", string>;
  inkColor: string;
  inkReset: string;
  inkLowContrast: (ratio: string) => string;
  builtinTitle: string;
  builtin: string;
  builtinHint: string;
  builtinNames: Record<"default" | "swissChalk" | "arcticFrost" | "warmPaper" | "midnightIndigo" | "retroPixel" | "liquidAurora" | "monoTerminal" | "amberVinyl" | "sakuraCloud" | "mossForest" | "micaStudio" | "onyx", string>;
  builtinHints: Record<"default" | "swissChalk" | "arcticFrost" | "warmPaper" | "midnightIndigo" | "retroPixel" | "liquidAurora" | "monoTerminal" | "amberVinyl" | "sakuraCloud" | "mossForest" | "micaStudio" | "onyx", string>;
  builtinGlassHints: Record<"clear" | "tinted" | "flow" | "material" | "mica", string>;
  builtinCustom: string;
  builtinCustomHint: string;
  builtinMore: (count: number) => string;
  builtinLess: string;
};

export const zhCN: SettingsColorsText = {
  title: "颜色",
  taskText: "任务/待办字样",
  pulse: "亮点颜色",
  islandBackground: "岛的底色",
  pulseBrightness: "亮点亮度",
  modeTitle: "浅色和深色",
  mode: "深浅模式",
  modeHint: "深色、浅色各有一套颜色；跟随系统按 Windows 的深色 / 浅色模式在两套之间自动切换。",
  modeHintMac: "深色、浅色各有一套颜色；跟随系统按 macOS 的深色 / 浅色外观在两套之间自动切换。",
  modes: { dark: "深色", light: "浅色", system: "跟随系统" },
  editing: "调整哪一套",
  editingHint: "下面的颜色改的是这一套，预览也显示这一套。",
  resetSet: "恢复这套的默认颜色",
  accent: "强调色",
  accentHint: "焦点框、当前页的图标、链接用的颜色。跟随 Windows 用「设置 → 个性化 → 颜色」里的主题色。",
  accentHintMac: "焦点框、当前页的图标、链接用的颜色。跟随系统用「系统设置 → 外观」里的强调色。",
  accentSystem: "跟随系统",
  accentModes: { default: "默认", windows: "跟随 Windows", pick: "自选" },
  accentColor: "强调色颜色",
  ink: "岛上文字",
  inkHint: "自动按底色的深浅取黑字或白字。自选只改岛上的普通文字，强调色和状态颜色不变。",
  inkModes: { auto: "自动", custom: "自选" },
  inkColor: "文字颜色",
  inkReset: "恢复默认",
  inkLowContrast: (ratio) => `和底色的对比度只有 ${ratio}:1，小字可能看不清。`,
  builtinTitle: "主题",
  builtin: "内置主题",
  builtinHint: "前十三套是风格各异的完整主题，同时调好材质、深浅配色、字体、圆角与透明度（跟随系统时保持自动切换）。后面五套液态玻璃只换材质，颜色与圆角不变。之后还可以在下面继续微调。",
  builtinNames: {
    default: "曜石默认",
    swissChalk: "素灰陶瓷",
    arcticFrost: "透冰磨砂",
    warmPaper: "暖纸书页",
    midnightIndigo: "午夜星蓝",
    retroPixel: "复古像素",
    liquidAurora: "流彩极光",
    monoTerminal: "极客终端",
    amberVinyl: "黑胶琥珀",
    sakuraCloud: "樱雾云朵",
    mossForest: "松林苔藓",
    micaStudio: "云母浅霜",
    onyx: "曜石",
  },
  builtinHints: {
    default: "装机纯黑基准，简洁无干扰",
    swissChalk: "哑光工业灰，方正边角配橙点",
    arcticFrost: "清冷静态磨砂玻璃与冰晶边",
    warmPaper: "衬线米纸与浓咖，暖墨护眼",
    midnightIndigo: "圆润字体与大圆角深海蓝",
    retroPixel: "像素字体、纯圆角与荧光绿",
    liquidAurora: "流动极光玻璃、油膜边与扫光",
    monoTerminal: "等宽代码字，锐利顶角终端风",
    amberVinyl: "封面取色磨砂、胶片噪点与衬线",
    sakuraCloud: "超大柔角与圆润字，粉紫慢流动",
    mossForest: "低饱和松绿与抹茶，久看护眼",
    micaStudio: "重模糊低饱和原生云母质感",
    onyx: "近黑底、玻璃细边、按状态着色的卡片",
  },
  builtinGlassHints: { clear: "液态玻璃，几乎全透", tinted: "液态玻璃，带一层着色", flow: "液态玻璃，颜色缓缓流动", material: "液态玻璃，中等模糊", mica: "液态玻璃，重模糊" },
  builtinCustom: "自定义",
  builtinCustomHint: "当前组合不属于上面任一套",
  builtinMore: (count) => `再看 ${count} 套`,
  builtinLess: "收起",
  stayDark: "保持深色",
  stayDarkHint: "深浅模式是浅色时，选中的部分仍然用深色那一套。独立窗口指翻译和剪贴板窗口，设置窗口跟随深浅模式。",
  stayDarkNow: "现在是深色，换成浅色后才看得出区别。",
  stayDarkSurfaces: { collapsed: "收起的岛", panel: "面板", windows: "独立窗口" },
};

export const en: SettingsColorsText = {
  title: "Colors",
  taskText: "Task text",
  pulse: "Accent",
  islandBackground: "Island background",
  pulseBrightness: "Accent brightness",
  modeTitle: "Light and dark",
  mode: "Light or dark",
  modeHint: "Dark and light each have their own colors; System switches between them with Windows' dark or light mode.",
  modeHintMac: "Dark and light each have their own colors; System switches between them with macOS's dark or light appearance.",
  modes: { dark: "Dark", light: "Light", system: "System" },
  editing: "Adjusting",
  editingHint: "The colors below change this set, and the preview shows it.",
  resetSet: "Reset this set's colors",
  accent: "Accent",
  accentHint: "The color of focus rings, the open page's icon and links. Windows uses the accent from Settings > Personalization > Colors.",
  accentHintMac: "The color of focus rings, the open page's icon and links. System uses the accent from System Settings > Appearance.",
  accentSystem: "System",
  accentModes: { default: "Default", windows: "Windows", pick: "Pick" },
  accentColor: "Accent color",
  ink: "Island text",
  inkHint: "Auto picks dark or light text from the island background. A custom color only changes the island's plain text; the accent and status colors stay.",
  inkModes: { auto: "Auto", custom: "Custom" },
  inkColor: "Text color",
  inkReset: "Reset",
  inkLowContrast: (ratio) => `Only ${ratio}:1 against the island background; small text may be hard to read.`,
  builtinTitle: "Themes",
  builtin: "Built-in themes",
  builtinHint: "The first thirteen are complete themes with tuned material, dark & light colors, font, corners and opacity (Follow system stays on). The five liquid glass cards change only the material. You can keep adjusting below.",
  builtinNames: {
    default: "Obsidian",
    swissChalk: "Swiss Chalk",
    arcticFrost: "Arctic Frost",
    warmPaper: "Warm Paper",
    midnightIndigo: "Midnight Indigo",
    retroPixel: "Retro Pixel",
    liquidAurora: "Liquid Aurora",
    monoTerminal: "Mono Terminal",
    amberVinyl: "Amber Vinyl",
    sakuraCloud: "Sakura Cloud",
    mossForest: "Moss Forest",
    micaStudio: "Mica Studio",
    onyx: "Onyx",
  },
  builtinHints: {
    default: "Pure black baseline, blends into bezels",
    swissChalk: "Matte architectural grey, signal orange",
    arcticFrost: "Crisp icy frosted glass with fine rim",
    warmPaper: "Editorial serif on cream and espresso",
    midnightIndigo: "Rounded type with pillowy deep navy",
    retroPixel: "Pixel type, round corners, retro green",
    liquidAurora: "Flowing aurora glass, rim & sheen",
    monoTerminal: "Monospace code type, sharp top edge",
    amberVinyl: "Cover-tinted frosted grain with serif",
    sakuraCloud: "Extra-soft corners, gentle rose drift",
    mossForest: "Calm pine & matcha for long focus",
    micaStudio: "Heavy blur, low-saturation native glass",
    onyx: "Near-black glass with state-tinted cards",
  },
  builtinGlassHints: { clear: "Liquid glass, almost clear", tinted: "Liquid glass with a tint", flow: "Liquid glass, colors drift", material: "Liquid glass, medium blur", mica: "Liquid glass, heavy blur" },
  builtinCustom: "Custom",
  builtinCustomHint: "Your current look, none of the above",
  builtinMore: (count) => `Show ${count} more`,
  builtinLess: "Show less",
  stayDark: "Keep dark",
  stayDarkHint: "With light colors, the selected parts still use the dark set. Other windows are the translation and clipboard windows; the settings window follows the colors.",
  stayDarkNow: "Colors are dark now; this shows once they turn light.",
  stayDarkSurfaces: { collapsed: "Island", panel: "Panel", windows: "Other windows" },
};
