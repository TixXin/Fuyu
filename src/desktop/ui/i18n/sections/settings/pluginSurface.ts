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
  heading: "岛面显示权限",
  hint: "控制这个插件能否在灵动岛收起条、刘海呼吸灯、悬浮预览卡和贴边探出中展示状态。第三方优先级始终低于系统硬件与紧急提醒。",
  surfaceLabel: "收起条、进度环与悬浮预览卡",
  surfaceHint: "允许插件在收起条主行、进度环与悬浮预览卡中展示简洁状态。",
  surfaceAria: (name) => `允许 ${name} 在收起条、进度环与悬浮预览卡中显示`,
  glowLabel: "刘海呼吸灯",
  glowHint: "允许插件使用宿主预设语义色点亮刘海呼吸灯。",
  glowAria: (name) => `允许 ${name} 点亮刘海呼吸灯`,
  revealLabel: "自动探出与防收起",
  revealHint: "允许插件在贴边收起时短暂探出岛屿（每插件 30 秒冷静期，单次最多 10 秒）。默认关闭。",
  revealAria: (name) => `允许 ${name} 自动探出灵动岛`,
  revealDisabledNote: "已关闭全局插件自动探出开关。",
};

export const en: SettingsPluginSurfaceText = {
  heading: "Island surface permissions",
  hint: "Control whether this plugin may contribute to the collapsed bar, notch glow, hover preview card, or edge reveal. Third-party priority is always capped below system hardware and urgent alerts.",
  surfaceLabel: "Collapsed line, progress ring & hover card",
  surfaceHint: "Let this plugin show status text on the collapsed bar, a progress ring, and a hover preview card.",
  surfaceAria: (name) => `Allow ${name} to show on the collapsed bar, progress ring, and hover card`,
  glowLabel: "Notch glow",
  glowHint: "Let this plugin light the notch rim using preset semantic tones.",
  glowAria: (name) => `Allow ${name} to light the notch glow`,
  revealLabel: "Auto-reveal & brief hold",
  revealHint: "Let this plugin temporarily peek out a tucked island (30s cooldown per plugin, up to 10s hold). Off by default.",
  revealAria: (name) => `Allow ${name} to auto-reveal the island`,
  revealDisabledNote: "Global plugin auto-reveal is switched off.",
};
