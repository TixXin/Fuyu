export const FIRST_COMMIT = "8f14bbcc16193c55ed1cf2fce209610ad2aab1fe";

export const STATUS_LINE = "还没有能装的版本，旧版照常用";

export const MODULES = [
  { key: "shell", name: "外壳和岛", paths: ["app/shell"], scopes: ["shell", "shell-core", "shell-ui", "shell-settings", "shell-native"] },
  { key: "system", name: "系统能力", paths: ["app/system"], scopes: ["system"] },
  { key: "kernel", name: "插件内核", paths: ["app/kernel"], scopes: ["kernel"] },
  { key: "sdk", name: "插件开发包", paths: ["sdk"], scopes: ["sdk", "contracts", "cli"] },
  { key: "kit", name: "界面组件库", paths: ["app/kit"], scopes: ["kit"] },
  { key: "sandbox", name: "插件进程", paths: ["app/sandbox"], scopes: ["sandbox"] },
  { key: "plugins", name: "插件", paths: ["plugins"], scopes: ["plugins"] },
  { key: "relay", name: "AI 钩子", paths: ["sdk/relay", "app/system/relay"], scopes: ["relay"] },
  { key: "entry", name: "程序入口", paths: ["app/fuyu"], scopes: ["entry", "fuyu"] },
  { key: "migrate", name: "旧数据迁移", paths: ["app/migrate"], scopes: ["migrate"] },
  { key: "render", name: "界面渲染", paths: ["app/render"], scopes: ["render"] },
  { key: "market", name: "插件市场", paths: ["app/market"], scopes: ["market"] },
  { key: "packaging", name: "打包", paths: ["app/packaging"], scopes: ["packaging"] },
];

export const OTHER = { key: "other", name: "其他" };

export const PLUGINS = {
  "system-indicators": { name: "系统提示", step: "M1" },
  "github-issues": { name: "GitHub 问题", step: "M1" },
  timer: { name: "计时", step: "M1" },
  "clipboard-history": { name: "剪贴板历史", step: "M2" },
  "agent-claude": { name: "Claude Code", step: "M2" },
  "agent-approval": { name: "审批和提问", step: "M2" },
  agents: { name: "AI 会话", step: "M2" },
  "agent-notices": { name: "会话提醒", step: "M2" },
  "agent-codex": { name: "Codex", step: "M3" },
  terminals: { name: "终端和编辑器", step: "M3" },
  "agent-usage": { name: "AI 额度", step: "M3" },
  "keep-awake": { name: "防睡眠", step: "M3" },
  todos: { name: "待办", step: "M3" },
  notes: { name: "每日笔记", step: "M3" },
  calendar: { name: "日历", step: "M3" },
  search: { name: "搜索", step: "M3" },
  "file-shelf": { name: "文件中转", step: "M3" },
  "ai-services": { name: "AI 服务", step: "M3" },
  translation: { name: "快捷翻译", step: "M3" },
  screenshot: { name: "截图", step: "M3" },
  pins: { name: "贴图", step: "M3" },
  music: { name: "音乐", step: "M3" },
  lyrics: { name: "歌词", step: "M3" },
  messages: { name: "消息", step: "M3" },
};

export const M0 = {
  1: "插件界面画上岛",
  2: "补齐界面库缺的 9 样",
  3: "多屏选区和标注",
  4: "显卡断开后恢复",
  5: "空闲时的 CPU",
  6: "40 个插件的内存",
  7: "AI 记录解析速度",
  8: "插件用标准库",
  9: "读出旧版数据",
  10: "AI 钩子换成一条命令",
  11: "升级和退回旧版",
  12: "读旧版存的密码",
};

export const STEPS = [
  { key: "M0", name: "试难点" },
  { key: "M1", name: "走通主线" },
  { key: "M2", name: "最难的几个" },
  { key: "M3", name: "日常功能", batches: [2] },
  { key: "M4", name: "补齐功能", batches: [3, 4] },
  { key: "M5", name: "预览版" },
  { key: "M6", name: "正式换代" },
];
