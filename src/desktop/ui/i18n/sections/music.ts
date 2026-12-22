export type MusicText = {
  playerLabel: string;
  openPage: string;
  controlFailed: string;
  controlUnsure: string;
  noMedia: string;
  lyricsLabel: string;
  progress: (played: string, length: string) => string;
  alignToLine: (line: string) => string;
  estimate: { timed: string; unsure: string; inflink: string };
  lyricsChineseHint: { text: string; label: string };
  lyricsStatus: {
    notFound: string;
    failed: string;
    retrying: string;
    searching: string;
    retry: string;
    retryLabel: string;
  };
  lyricsOffset: {
    label: string;
    sourceLabel: (source: string | null) => string;
    scopeSong: string;
    scopeSource: string;
    switchToSource: (source: string | null) => string;
    switchToSong: string;
    earlier: string;
    later: string;
    reset: (seconds: number) => string;
  };
  unknownArtist: string;
  previous: string;
  previousTrack: string;
  play: string;
  pause: string;
  next: string;
  nextTrack: string;
  shuffle: string;
  repeatOne: string;
  repeatAll: string;
  repeatOff: string;
  seek: string;
  settingsTitle: string;
  settingsHint: string;
  openSettings: string;
  closeSettings: string;
  reorderSource: string;
  moveSourceUp: (name: string) => string;
  moveSourceDown: (name: string) => string;
  removeSource: string;
  removeLiveSourceNote: string;
  noSources: string;
  customPlayer: {
    add: string;
    placeholder: string;
    submit: string;
    cancel: string;
    running: string;
  };
  viewMenu: {
    label: string;
    short: string;
    displayGroup: string;
    onIsland: string;
    taskbar: string;
    karaoke: string;
    coverColor: string;
    introGroup: string;
    intro: Record<"todo" | "song" | "note", string>;
  };
};

export const zhCN: MusicText = {
  playerLabel: "音乐播放器",
  openPage: "打开音乐",
  controlFailed: "控制失败",
  controlUnsure: "认不准是哪个播放器在出声，这里不控制它",
  noMedia: "暂无媒体",
  lyricsLabel: "歌词",
  progress: (played, length) => `已播放 ${played}，共 ${length}`,
  alignToLine: (line) => `从这一句对齐歌词：${line}`,
  estimate: {
    timed: "播放器不报告进度，歌词按切歌时间估算；拖了进度就点正在唱的那句对齐",
    unsure: "岛屿没看到这首歌开头，歌词可能没对齐：点正在唱的那句",
    inflink: "装 InfLink-rs 精确同步",
  },
  lyricsChineseHint: { text: "没找到歌词 · 试试中文歌词来源", label: "这首歌没找到歌词。打开设置，开启「也查酷狗、QQ 音乐和网易云」" },
  lyricsStatus: {
    notFound: "未找到歌词",
    failed: "歌词查询失败",
    retrying: "歌词查询失败，稍后自动重试",
    searching: "正在查找歌词…",
    retry: "重新查找",
    retryLabel: "重新查找这首歌的歌词",
  },
  lyricsOffset: {
    label: "这首歌的歌词快慢",
    sourceLabel: (source) => (source ? `${source} 的歌词偏移` : "当前播放器的歌词偏移"),
    scopeSong: "单曲",
    scopeSource: "此源",
    switchToSource: (source) => (source ? `切换为按 ${source} 记住偏移` : "切换为按播放器记住偏移"),
    switchToSong: "切换为只调这首歌",
    earlier: "歌词提前 0.5 秒",
    later: "歌词推后 0.5 秒",
    reset: (seconds) => (seconds === 0 ? "没有调整" : `已${seconds > 0 ? "推后" : "提前"} ${Math.abs(seconds)} 秒，点击恢复`),
  },
  unknownArtist: "未知艺术家",
  previous: "上一首",
  previousTrack: "上一首",
  play: "播放",
  pause: "暂停",
  next: "下一首",
  nextTrack: "下一首",
  shuffle: "随机播放",
  repeatOne: "单曲循环",
  repeatAll: "列表循环",
  repeatOff: "关闭循环",
  seek: "调整进度",
  settingsTitle: "来源优先级",
  settingsHint: "拖动排序，岛会优先跟随靠前且正在播放的来源。",
  openSettings: "来源设置",
  closeSettings: "返回播放器",
  reorderSource: "调整来源顺序",
  moveSourceUp: (name) => `上移「${name}」`,
  moveSourceDown: (name) => `下移「${name}」`,
  removeSource: "移除来源",
  removeLiveSourceNote: "该播放器仍在运行，已重新排到末尾；退出播放器后才会真正消失。",
  noSources: "尚未检测到音频来源。",
  customPlayer: {
    add: "添加音乐软件",
    placeholder: "输入进程名，如 xtMusic.exe",
    submit: "添加",
    cancel: "取消",
    running: "正在运行：",
  },
  viewMenu: {
    label: "歌词显示与样式",
    short: "歌词",
    displayGroup: "歌词显示",
    onIsland: "收起的岛显示歌词",
    taskbar: "任务栏歌词",
    karaoke: "逐字卡拉 OK",
    coverColor: "跟随封面配色",
    introGroup: "间奏时显示",
    intro: { todo: "当前待办", song: "歌名与歌手", note: "音符图标" },
  },
};

export const en: MusicText = {
  playerLabel: "Music player",
  openPage: "Open music",
  controlFailed: "Control failed",
  controlUnsure: "Can't tell which player this is, so Fuyu won't control it",
  noMedia: "No media",
  lyricsLabel: "Lyrics",
  progress: (played, length) => `${played} of ${length}`,
  alignToLine: (line) => `Align the lyrics to this line: ${line}`,
  estimate: {
    timed: "The player reports no position, so the lyrics are timed from the song change; after seeking, pick the line being sung",
    unsure: "The island missed the start of this song, so the lyrics may be off: pick the line being sung",
    inflink: "Install InfLink-rs for exact sync",
  },
  lyricsChineseHint: { text: "No lyrics · try Chinese sources", label: "No lyrics found for this song. Open settings to also ask Kugou, QQ Music and NetEase" },
  lyricsStatus: {
    notFound: "No lyrics found",
    failed: "Lyrics lookup failed",
    retrying: "Lookup failed, retrying soon",
    searching: "Searching lyrics…",
    retry: "Retry",
    retryLabel: "Search lyrics for this song again",
  },
  lyricsOffset: {
    label: "Lyrics timing for this song",
    sourceLabel: (source) => (source ? `Lyrics offset for ${source}` : "Lyrics offset for this player"),
    scopeSong: "Song",
    scopeSource: "App",
    switchToSource: (source) => (source ? `Switch to remembering offset for ${source}` : "Switch to remembering offset for this player"),
    switchToSong: "Switch to this song only",
    earlier: "Lyrics 0.5 s earlier",
    later: "Lyrics 0.5 s later",
    reset: (seconds) => (seconds === 0 ? "Not moved" : `Moved ${Math.abs(seconds)} s ${seconds > 0 ? "later" : "earlier"}; click to reset`),
  },
  unknownArtist: "Unknown artist",
  previous: "Previous",
  previousTrack: "Previous track",
  play: "Play",
  pause: "Pause",
  next: "Next",
  nextTrack: "Next track",
  shuffle: "Shuffle",
  repeatOne: "Repeat one",
  repeatAll: "Repeat all",
  repeatOff: "Repeat off",
  seek: "Seek",
  settingsTitle: "Source priority",
  settingsHint: "Drag to reorder. The island follows the highest source that is playing.",
  openSettings: "Source settings",
  closeSettings: "Back to player",
  reorderSource: "Reorder source",
  moveSourceUp: (name) => `Move ${name} up`,
  moveSourceDown: (name) => `Move ${name} down`,
  removeSource: "Remove source",
  removeLiveSourceNote: "That player is still running, so it was added back at the end. It disappears once it quits.",
  noSources: "No audio sources detected yet.",
  customPlayer: {
    add: "Add music app",
    placeholder: "Process name, e.g. xtMusic.exe",
    submit: "Add",
    cancel: "Cancel",
    running: "Running:",
  },
  viewMenu: {
    label: "Lyrics display and style",
    short: "Lyrics",
    displayGroup: "Lyrics display",
    onIsland: "Collapsed bar lyrics",
    taskbar: "Taskbar lyrics",
    karaoke: "Word-by-word karaoke",
    coverColor: "Match cover accent",
    introGroup: "During intro",
    intro: { todo: "Active task", song: "Song title", note: "Music note" },
  },
};
