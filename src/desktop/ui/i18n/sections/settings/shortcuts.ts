export type SettingsShortcutsText = {
  globalHint: string;
  openTranslation: string;
  featureTitle: string;
  allShortcuts: string;
  openFeaturePage: string;
  featureOff: (feature: string) => string;
  turnOn: string;
  finderTitle: string;
  finderDescription: string;
  finderIdle: string;
  finderPress: string;
  finderFree: (shortcut: string) => string;
  finderUsed: (shortcut: string, owner: string, page: string) => string;
  finderConflict: (shortcut: string, owners: string) => string;
  finderOpen: string;
  conflictsTitle: string;
  conflictsHint: string;
  conflictUsedBy: (owners: string) => string;
  conflictSeparator: string;
  duplicate: (shortcut: string, owner: string) => string;
  duplicateFixed: (shortcut: string, owner: string) => string;
  approvalTitle: string;
  approvalHint: string;
  islandTitle: string;
  collapse: string;
  moveIsland: string;
  longPressDrag: string;
  inputTitle: string;
  translate: string;
  newLine: string;
  pasteClipboard: string;
  clipboardWindowTitle: string;
  clipboardPreview: string;
  clipboardSnippetsTab: string;
  clipboardPlainPaste: string;
  clipboardAiRewrite: string;
  clipboardQuickPick: string;
  taken: (shortcut: string, owner: string) => string;
  reset: (shortcut: string) => string;
  pluginTitle: string;
  pluginHint: string;
  pluginNone: string;
  pluginNotSet: string;
  pluginOff: string;
  pluginRecord: string;
  pluginPressKeys: string;
  pluginTurnOff: string;
  pluginClear: string;
  todoQuickAdd: string;
  todoQuickAddHint: (suggested: string) => string;
  calendarJoinMeeting: string;
  calendarJoinMeetingHint: (suggested: string) => string;
  shortcutInvalid: string;
  takenElsewhere: (shortcut: string) => string;
  takenByFuyu: Record<"release" | "development", (shortcut: string) => string>;
  restartFuyu: string;
  shortcutInvalidMac: string;
  islandLayerTitle: string;
  islandExpandToggle: string;
  islandExpandHint: string;
  islandLayerToggle: string;
  islandLayerHint: string;
  islandLayerHintMac: string;
  islandLayerOff: string;
  islandLayerSet: string;
  islandLayerTurnOff: string;
};

export const zhCN: SettingsShortcutsText = {
  globalHint: "全局快捷键，在任何程序里都能按。点击按钮后按下新的组合键或 F1–F12 / PrintScreen 等功能键，按 Esc 取消。",
  openTranslation: "打开快捷翻译",
  featureTitle: "快捷键",
  allShortcuts: "全部快捷键 ›",
  openFeaturePage: "设置页 ›",
  featureOff: (feature) => `${feature}已关闭，开启后这些快捷键才会生效。`,
  turnOn: "开启",
  finderTitle: "按键查询",
  finderDescription: "按下一组组合键，看看浮屿里是谁在用它。",
  finderIdle: "点击后按键",
  finderPress: "请按组合键…",
  finderFree: (shortcut) => `浮屿没有用到 ${shortcut}，可以拿来设置。`,
  finderUsed: (shortcut, owner, page) => `${shortcut} 已用于「${owner}」（${page}）。`,
  finderConflict: (shortcut, owners) => `${shortcut} 存在冲突，同时用于：${owners}。`,
  finderOpen: "前往",
  conflictsTitle: "快捷键冲突",
  conflictsHint: "同一组合键被多处使用，按下去时只有一处生效，建议改掉其中一项。",
  conflictUsedBy: (owners) => `同时用于：${owners}`,
  conflictSeparator: "、",
  duplicate: (shortcut, owner) => `${shortcut} 与「${owner}」冲突，请换一个组合键。`,
  duplicateFixed: (shortcut, owner) => `${shortcut} 与「${owner}」冲突，卡片显示时会失效，请先修改「${owner}」的快捷键。`,
  approvalTitle: "AI Agent 审批卡片",
  approvalHint: "只在审批卡片显示时占用，卡片关闭就释放，不能修改。",
  islandTitle: "岛上操作",
  collapse: "收起展开的岛",
  moveIsland: "移动岛",
  longPressDrag: "拖动岛或面板顶部",
  inputTitle: "翻译输入框",
  translate: "翻译",
  newLine: "换行",
  pasteClipboard: "填入剪贴板（独立窗口）",
  clipboardWindowTitle: "剪贴板独立窗口",
  clipboardPreview: "空格大图 / 全文预览",
  clipboardSnippetsTab: "切换历史与常用语",
  clipboardPlainPaste: "粘贴为纯文本",
  clipboardAiRewrite: "AI 改写或总结",
  clipboardQuickPick: "快速粘贴第 1–9 条",
  taken: (shortcut, owner) => `${shortcut} 已被「${owner}」使用，请换一个。`,
  reset: (shortcut) => `恢复默认（${shortcut}）`,
  pluginTitle: "插件快捷键",
  pluginHint: "已开启的插件的命令。可以改成别的组合键、关闭，或者恢复插件自带的快捷键；没有快捷键的命令也可以设一个。",
  pluginNone: "已开启的插件都没有命令。",
  pluginNotSet: "未设置",
  pluginOff: "已关闭",
  pluginRecord: "设置快捷键",
  pluginPressKeys: "请按组合键…",
  pluginTurnOff: "关闭这个快捷键",
  pluginClear: "清除快捷键",
  todoQuickAdd: "快速添加待办",
  todoQuickAddHint: (suggested) => `在任何地方按下都会展开岛并把光标放进待办输入框（推荐 ${suggested}）；回车添加或按 Esc 后自动收起并回到刚才的窗口。`,
  calendarJoinMeeting: "一键加入当前会议",
  calendarJoinMeetingHint: (suggested) => `当前有即将开始或正在进行的会议且含会议链接时，不展开岛即可直接打开链接入会（推荐 ${suggested}）；没有会议时不打扰。`,
  shortcutInvalid: "这个快捷键用不了，请改用带修饰键的组合或 F1–F24 / PrintScreen 等功能键。",
  takenElsewhere: (shortcut) => `${shortcut} 被别的程序或系统占用了，查不出是哪个程序。换一个组合键吧。`,
  takenByFuyu: {
    release: (shortcut) => `正式版浮屿也开着，${shortcut} 被它先占了。退出它后重启浮屿，或换一个组合键。`,
    development: (shortcut) => `开发版浮屿也开着，${shortcut} 被它先占了。退出它后重启浮屿，或换一个组合键。`,
  },
  restartFuyu: "重启浮屿",
  shortcutInvalidMac: "这个快捷键在 Mac 上用不了，换一个带 Control、Option 或 Command 的组合。",
  islandLayerTitle: "岛",
  islandExpandToggle: "展开 / 收起面板",
  islandExpandHint: "在任何程序里按下可展开岛的面板，已展开时再按一次收起；默认不设。",
  islandLayerToggle: "切换岛的上下层",
  islandLayerHint: "按一次，岛退到所有窗口下面，不再挡住浏览器标签页、工具栏；再按一次回到最前。默认不设；退下去前岛上会提示一下，托盘卡片里也能叫回最前。只改前后层，位置和贴边不变；重启浮屿后回到最前。如果只想避开某几个软件，也可以在「系统与数据 › 全屏和游戏 › 按应用」里给它们设为「贴边隐藏」。",
  islandLayerHintMac: "按一次，岛退到所有窗口下面，不再挡住菜单栏和窗口顶部；再按一次回到最前。默认不设；退下去前岛上会提示一下，菜单栏图标的卡片里也能叫回最前。只改前后层，位置和贴边不变；重启浮屿后回到最前。如果只想避开某几个软件，也可以在「系统与数据 › 全屏和游戏 › 按应用」里给它们设为「贴边隐藏」。",
  islandLayerOff: "未设置",
  islandLayerSet: "设置快捷键",
  islandLayerTurnOff: "关掉这个快捷键",
};

export const en: SettingsShortcutsText = {
  globalHint: "Global shortcuts work in any program. Click a button, then press a key combination or a function key (F1–F12, PrintScreen, Pause); Esc cancels.",
  openTranslation: "Open quick translation",
  featureTitle: "Shortcuts",
  allShortcuts: "All shortcuts ›",
  openFeaturePage: "Settings ›",
  featureOff: (feature) => `${feature} is off; its shortcuts work once it is on.`,
  turnOn: "Turn on",
  finderTitle: "Look up keys",
  finderDescription: "Press a key combination to see what in Fuyu uses it.",
  finderIdle: "Click, then press",
  finderPress: "Press keys…",
  finderFree: (shortcut) => `Fuyu does not use ${shortcut}; it is free to set.`,
  finderUsed: (shortcut, owner, page) => `${shortcut} is used by "${owner}" (${page}).`,
  finderConflict: (shortcut, owners) => `${shortcut} has a conflict; it is used by: ${owners}.`,
  finderOpen: "Open",
  conflictsTitle: "Shortcut conflicts",
  conflictsHint: "The same key combination is used in more than one place, so only one can work at a time. Change one of them.",
  conflictUsedBy: (owners) => `Used by: ${owners}`,
  conflictSeparator: ", ",
  duplicate: (shortcut, owner) => `${shortcut} conflicts with "${owner}". Choose another combination.`,
  duplicateFixed: (shortcut, owner) => `${shortcut} conflicts with "${owner}" and will not trigger while a card shows. Change the shortcut in "${owner}".`,
  approvalTitle: "Agent approval card",
  approvalHint: "Held only while an approval card shows and released when it closes; they can't be changed.",
  islandTitle: "On the island",
  collapse: "Collapse the expanded island",
  moveIsland: "Move the island",
  longPressDrag: "Drag the island or the panel top",
  inputTitle: "Translation input",
  translate: "Translate",
  newLine: "New line",
  pasteClipboard: "Fill from the clipboard (window only)",
  clipboardWindowTitle: "Clipboard window",
  clipboardPreview: "Spacebar peek",
  clipboardSnippetsTab: "Switch history and snippets",
  clipboardPlainPaste: "Paste as plain text",
  clipboardAiRewrite: "AI rewrite or summary",
  clipboardQuickPick: "Quick paste entry 1–9",
  taken: (shortcut, owner) => `${shortcut} is already used by "${owner}". Choose another.`,
  reset: (shortcut) => `Reset to default (${shortcut})`,
  pluginTitle: "Plugin shortcuts",
  pluginHint: "Commands of the plugins that are on. Change a shortcut, turn it off, or go back to the plugin's own; commands without one can get one too.",
  pluginNone: "None of the plugins that are on has commands.",
  pluginNotSet: "Not set",
  pluginOff: "Off",
  pluginRecord: "Set shortcut",
  pluginPressKeys: "Press keys…",
  pluginTurnOff: "Turn this shortcut off",
  pluginClear: "Clear the shortcut",
  todoQuickAdd: "Quickly add a todo",
  todoQuickAddHint: (suggested) => `Pressed anywhere, it expands the island with the cursor in the todo box (try ${suggested}); Enter adds the todo and Esc closes the island, returning focus to your previous window.`,
  calendarJoinMeeting: "Join current meeting",
  calendarJoinMeetingHint: (suggested) => `When an upcoming or ongoing meeting has a link, opens it right away without expanding the island (try ${suggested}); does nothing when there is no meeting.`,
  shortcutInvalid: "This shortcut cannot be used; pick a modifier combination or a function key (F1–F24, PrintScreen, Pause).",
  takenElsewhere: (shortcut) => `Another app or the system is using ${shortcut}, and Fuyu can't tell which. Pick another combination.`,
  takenByFuyu: {
    release: (shortcut) => `The installed Fuyu is also running and took ${shortcut} first. Quit it and restart Fuyu, or pick another combination.`,
    development: (shortcut) => `A development build of Fuyu is also running and took ${shortcut} first. Quit it and restart Fuyu, or pick another combination.`,
  },
  restartFuyu: "Restart Fuyu",
  shortcutInvalidMac: "This shortcut cannot be used on a Mac; pick one with Control, Option or Command.",
  islandLayerTitle: "Island",
  islandExpandToggle: "Expand or collapse the panel",
  islandExpandHint: "Pressed anywhere, expands the island panel; press again while open to collapse it. Off by default.",
  islandLayerToggle: "Send the island back / bring it to front",
  islandLayerHint: "Press once to put the island behind every window so it no longer covers browser tabs or toolbars; press again to bring it back to the front. Off by default; the island says so before it goes, and the tray card can bring it back. Only the stacking order changes, not the position or tuck; Fuyu starts in front again after a restart. To tuck only for specific apps instead, add them under Full screen and games → By app and choose Tuck away.",
  islandLayerHintMac: "Press once to put the island behind every window so it no longer covers the menu bar or window tops; press again to bring it back to the front. Off by default; the island says so before it goes, and the menu bar card can bring it back. Only the stacking order changes, not the position or tuck; Fuyu starts in front again after a restart. To tuck only for specific apps instead, add them under Full screen and games → By app and choose Tuck away.",
  islandLayerOff: "Not set",
  islandLayerSet: "Set shortcut",
  islandLayerTurnOff: "Turn off this shortcut",
};
