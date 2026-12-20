export type SettingsPluginSurfaceText = {
  heading: string;
  hint: string;
  surfaceLabel: string;
  surfaceHint: string;
  surfaceAria: (name: string) => string;
  glowLabel: string;
  glowHint: string;
  glowAria: (name: string) => string;
  holdLabel: string;
  holdHint: string;
  holdAria: (name: string) => string;
  revealLabel: string;
  revealHint: string;
  revealAria: (name: string) => string;
  elevatedLabel: string;
  elevatedHint: string;
  elevatedAria: (name: string) => string;
  forceRevealLabel: string;
  forceRevealHint: string;
  forceRevealAria: (name: string) => string;
  urgentPageLabel: string;
  urgentPageHint: string;
  urgentPageAria: (name: string) => string;
  statusLabel: string;
  statusHint: string;
  statusAria: (name: string) => string;
  revealDisabledNote: string;
  demotedReason: (count: number) => string;
  restoreLabel: string;
  restoreAria: (name: string) => string;
};

export const zhCN: SettingsPluginSurfaceText = {
  heading: "在岛上显示",
  hint: "决定这个插件能不能在岛上显示它的状态。隐私和系统指示永远排在最前面，全屏勿扰和暂停提醒时会自动静默。",
  surfaceLabel: "收起的岛和悬停预览",
  surfaceHint: "在收起的岛上显示状态行、进度环、横幅和刘海短提示，鼠标停上去时显示预览卡。关闭后，该插件的紧急弹起页面和全岛状态灯也会一并停用。",
  surfaceAria: (name) => `允许 ${name} 在收起的岛和悬停预览里显示`,
  glowLabel: "刘海呼吸灯",
  glowHint: "让刘海边缘亮起来，颜色由浮屿定。",
  glowAria: (name) => `允许 ${name} 点亮刘海呼吸灯`,
  holdLabel: "进行中保持不收起",
  holdHint: "插件正在执行任务时，暂时阻止岛自动贴边收起；任务结束、超时或停用后自动释放。",
  holdAria: (name) => `允许 ${name} 在进行中时保持岛不自动收起`,
  revealLabel: "自己探出来",
  revealHint: "岛贴边藏起来时，插件可以让它探出来一会儿：每次最多 10 秒，10 分钟内最多 3 次，两次至少隔 30 秒。默认关闭。",
  revealAria: (name) => `允许 ${name} 让岛自己探出来`,
  elevatedLabel: "高优先显示",
  elevatedHint: "允许插件使用高于普通进行中状态的排位，以及下垂提示和常显状态行；仍排在隐私与系统指示之后。默认关闭。",
  elevatedAria: (name) => `允许 ${name} 使用高优先岛面显示`,
  forceRevealLabel: "强制探出",
  forceRevealHint: "允许插件绕过收起静默设置主动探出；仍受全屏勿扰、暂停提醒和 10 分钟 3 次额度限制。默认关闭。",
  forceRevealAria: (name) => `允许 ${name} 强制探出灵动岛`,
  urgentPageLabel: "紧急弹起页面",
  urgentPageHint: "允许插件在紧急事件时自动展开它自己的岛页面；不能打开其他插件或系统页面，且受勿扰与注意力额度限制。默认关闭。",
  urgentPageAria: (name) => `允许 ${name} 紧急弹起它的岛页面`,
  statusLabel: "全岛状态灯",
  statusHint: "允许插件参与全岛唯一状态灯仲裁（停用或超时后自动释放）。默认关闭。",
  statusAria: (name) => `允许 ${name} 驱动全岛状态灯`,
  revealDisabledNote: "所有插件的自动探出都关着。",
  demotedReason: (count) => `连续 ${count} 次被你直接关闭，已自动降为背景显示（暂不点亮呼吸灯或探出）。`,
  restoreLabel: "恢复正常",
  restoreAria: (name) => `恢复 ${name} 的正常岛面显示`,
};

export const en: SettingsPluginSurfaceText = {
  heading: "Show on the island",
  hint: "Choose whether this plugin can show its status on the island. Privacy and system indicators always come first, and Do Not Disturb keeps plugins quiet.",
  surfaceLabel: "Collapsed bar and hover preview",
  surfaceHint: "Show a status line, progress ring, banners, and brief notch wings on the collapsed bar, plus a preview card on hover. Turning this off also disables urgent page pop-ups and the island status light for this plugin.",
  surfaceAria: (name) => `Allow ${name} to show on the collapsed bar and in the hover preview`,
  glowLabel: "Notch glow",
  glowHint: "Light up the edge of the notch, in colors Fuyu picks.",
  glowAria: (name) => `Allow ${name} to light the notch glow`,
  holdLabel: "Keep visible while active",
  holdHint: "Pause automatic edge tucking while this plugin has work in progress; released automatically when finished, expired, or stopped.",
  holdAria: (name) => `Allow ${name} to keep the island un-tucked while active`,
  revealLabel: "Peek out by itself",
  revealHint: "When the island is tucked away, the plugin can bring it out for up to 10 seconds, at most 3 times every 10 minutes and 30 seconds apart. Off by default.",
  revealAria: (name) => `Allow ${name} to bring out the island`,
  elevatedLabel: "High-priority placement",
  elevatedHint: "Allow this plugin to rank above regular active items and use drop-down or always-visible lines, still below system privacy indicators. Off by default.",
  elevatedAria: (name) => `Allow ${name} to use high-priority island placement`,
  forceRevealLabel: "Force peek out",
  forceRevealHint: "Allow this plugin to bring out the island even when standard peek is quiet; still respects Do Not Disturb and the 3-per-10-minute budget. Off by default.",
  forceRevealAria: (name) => `Allow ${name} to force the island to peek out`,
  urgentPageLabel: "Urgent page pop-up",
  urgentPageHint: "Allow this plugin to expand its own island page for urgent events; cannot open other plugins' or system pages, and respects Do Not Disturb and attention budget. Off by default.",
  urgentPageAria: (name) => `Allow ${name} to pop up its own island page`,
  statusLabel: "Island status light",
  statusHint: "Allow this plugin to compete for the island's single status light (released automatically when stopped or expired). Off by default.",
  statusAria: (name) => `Allow ${name} to drive the island status light`,
  revealDisabledNote: "Peeking out is off for all plugins.",
  demotedReason: (count) => `Dismissed ${count} times in a row, so it was lowered to background display (no glow or peek).`,
  restoreLabel: "Restore",
  restoreAria: (name) => `Restore normal island display for ${name}`,
};
