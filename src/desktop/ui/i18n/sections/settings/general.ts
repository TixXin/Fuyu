export type SettingsGeneralLogsText = {
  title: string;
  none: string;
  latest: (fileName: string) => string;
  locate: string;
  locateMac: string;
  openDir: string;
  openDirMac: string;
  copySummary: string;
  copied: string;
  copyFailed: string;
  reportIssue: string;
  recentNotice: {
    title: string;
    body: (fileName: string | null) => string;
    dismiss: string;
  };
  hint: string;
  privacy: string;
  graphics: {
    compatTitle: string;
    compatHint: string;
    autoNotice: (reason: string | null) => string;
    restartNeeded: string;
    restartNow: string;
    clearCacheTitle: string;
    clearCacheHint: string;
    clearCacheAction: string;
    footnote: string;
  };
};

export const zhCN: SettingsGeneralLogsText = {
  title: "崩溃诊断日志",
  none: "当前暂无崩溃记录",
  latest: (fileName) => `最新记录：${fileName}`,
  locate: "定位最新日志",
  locateMac: "在访达中定位",
  openDir: "打开日志目录",
  openDirMac: "在访达中打开",
  copySummary: "复制诊断摘要",
  copied: "已复制摘要",
  copyFailed: "复制失败",
  reportIssue: "去 GitHub 反馈",
  recentNotice: {
    title: "检测到新的崩溃或异常日志",
    body: (fileName) => fileName
      ? `最新记录在 ${fileName}。可以一键复制诊断摘要（已去掉隐私）或去 GitHub 反馈（不会自动上传任何数据）。`
      : "可以一键复制诊断摘要（已去掉隐私）或去 GitHub 反馈（不会自动上传任何数据）。",
    dismiss: "忽略此次提醒",
  },
  hint: "原生闪退、WebView 崩溃、前端异常或插件宿主退出时，脱敏记录会自动写入数据文件夹下的 crash.log、webview-crashes.log、frontend-errors.log 与 plugin-host-errors.log（各保留最近 64 KB）。诊断摘要会自动替换用户路径并隐藏密钥与邮箱。",
  privacy: "日志只存在本机，只在你点击时复制摘要或打开 GitHub 反馈页，不会自动上传。",
  graphics: {
    compatTitle: "画面花屏或黑屏时试试",
    compatHint: "不用显卡画界面，改由处理器来画（WARP 软渲染）。显卡驱动或虚拟显示软件让岛不显示、设置窗口黑屏时打开，平时不用开。也可以用 --software-rendering 启动参数临时启用。",
    autoNotice: (reason) => reason
      ? `检测到显卡渲染进程反复崩溃（${reason}），已自动切换为兼容软渲染。更新驱动或排查冲突显示软件后可尝试关闭并重启。`
      : "检测到显卡渲染进程反复崩溃，已自动切换为兼容软渲染。更新驱动或排查冲突显示软件后可尝试关闭并重启。",
    restartNeeded: "渲染模式已保存，重启浮屿后生效。",
    restartNow: "立即重启",
    clearCacheTitle: "清理画面缓存",
    clearCacheHint: "仅删除着色器与 GPU 缓存并重启，不清除本地设置和待办数据。",
    clearCacheAction: "清理并重启",
    footnote: "显卡 1 分钟内连续出错 3 次时，浮屿会自己打开上面这一项并重启。",
  },
};

export const en: SettingsGeneralLogsText = {
  title: "Crash logs",
  none: "No crash records yet",
  latest: (fileName) => `Latest: ${fileName}`,
  locate: "Locate latest log",
  locateMac: "Reveal in Finder",
  openDir: "Open log folder",
  openDirMac: "Open in Finder",
  copySummary: "Copy summary",
  copied: "Copied",
  copyFailed: "Copy failed",
  reportIssue: "Report on GitHub",
  recentNotice: {
    title: "New crash or error log detected",
    body: (fileName) => fileName
      ? `Latest record in ${fileName}. Copy a sanitized diagnostic summary or open a prefilled GitHub issue (nothing is uploaded automatically).`
      : "Copy a sanitized diagnostic summary or open a prefilled GitHub issue (nothing is uploaded automatically).",
    dismiss: "Dismiss notice",
  },
  hint: "Native crashes, WebView exits, frontend errors, and plugin host exits are recorded to crash.log, webview-crashes.log, frontend-errors.log, and plugin-host-errors.log in the data folder (capped at 64 KB each). Diagnostic summaries replace home paths and redact tokens and emails.",
  privacy: "Logs stay on this computer. The summary is only copied or put into a GitHub report when you click; nothing is uploaded automatically.",
  graphics: {
    compatTitle: "Try this if the screen is garbled or black",
    compatHint: "Draws the interface with the processor (WARP software rendering) instead of the graphics card. Helps recover from blank islands or black screens caused by GPU drivers or virtual display software. You can also launch with --software-rendering to turn it on once.",
    autoNotice: (reason) => reason
      ? `Switched to compatibility rendering automatically after repeated GPU crashes (${reason}). Turn off and restart after updating your graphics driver.`
      : "Switched to compatibility rendering automatically after repeated GPU crashes. Turn off and restart after updating your graphics driver.",
    restartNeeded: "Rendering mode saved. Restart Fuyu to apply.",
    restartNow: "Restart now",
    clearCacheTitle: "Clear the graphics cache",
    clearCacheHint: "Removes only GPU shader caches and restarts; keeps settings, todos, and local data intact.",
    clearCacheAction: "Clear & restart",
    footnote: "If the graphics card fails 3 times within a minute, Fuyu turns on the switch above and restarts by itself.",
  },
};
