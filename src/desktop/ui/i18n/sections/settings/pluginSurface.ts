export type SettingsPluginSurfaceText = {
  heading: string;
  hint: string;
  surfaceLabel: string;
  surfaceHint: string;
  surfaceAria: (name: string) => string;
  glowLabel: string;
  glowHint: string;
  glowAria: (name: string) => string;
  revealLabel: string;
  revealHint: string;
  revealAria: (name: string) => string;
  revealDisabledNote: string;
};

export const zhCN: SettingsPluginSurfaceText = {
  heading: "在岛上显示",
  hint: "决定这个插件能不能在岛上显示它的状态。系统提醒和紧急提醒永远排在插件前面。",
  surfaceLabel: "收起的岛和悬停预览",
  surfaceHint: "在收起的岛上显示一行字和进度环，鼠标停上去时显示预览。",
  surfaceAria: (name) => `允许 ${name} 在收起的岛和悬停预览里显示`,
  glowLabel: "刘海呼吸灯",
  glowHint: "让刘海边缘亮起来，颜色由浮屿定。",
  glowAria: (name) => `允许 ${name} 点亮刘海呼吸灯`,
  revealLabel: "自己探出来",
  revealHint: "岛贴边藏起来时，插件可以让它探出来一会儿：每次最多 10 秒，两次至少隔 30 秒。默认关闭。",
  revealAria: (name) => `允许 ${name} 让岛自己探出来`,
  revealDisabledNote: "所有插件的自动探出都关着。",
};

export const en: SettingsPluginSurfaceText = {
  heading: "Show on the island",
  hint: "Choose whether this plugin can show its status on the island. System and urgent alerts always come first.",
  surfaceLabel: "Collapsed bar and hover preview",
  surfaceHint: "A line of text and a progress ring on the collapsed bar, and a preview when you hover.",
  surfaceAria: (name) => `Allow ${name} to show on the collapsed bar and in the hover preview`,
  glowLabel: "Notch glow",
  glowHint: "Light up the edge of the notch, in colors Fuyu picks.",
  glowAria: (name) => `Allow ${name} to light the notch glow`,
  revealLabel: "Peek out by itself",
  revealHint: "When the island is tucked away, the plugin can bring it out for up to 10 seconds, at most once every 30 seconds. Off by default.",
  revealAria: (name) => `Allow ${name} to bring out the island`,
  revealDisabledNote: "Peeking out is off for all plugins.",
};
