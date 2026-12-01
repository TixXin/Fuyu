import { currentLocale, onLocaleChange } from "./locale.ts";

const en = {
  title: "To-do digest",
  summary: (open: number, total: number) => (total === 0 ? "No to-dos today" : `${open} of ${total} to-dos still open today`),
  write: "Write digest",
  writing: "Writing…",
  writtenAt: (clock: string) => `Last written at ${clock}`,
  skipped: "Everything is done, so nothing was written. Turn on \"Write a line when everything is done\" to note it anyway.",
  previewTitle: "Preview",
  previewMore: (count: number) => `+${count} more lines`,
  contentTitle: "Content",
  scope: "What to write",
  scopeOpen: "Open only",
  scopeOpenCount: "Open + done count",
  scopeAll: "All",
  format: "Item style",
  formatList: "- List",
  formatCheckbox: "- [ ] Checkbox",
  replace: "Replace today's earlier digest instead of adding another",
  replaceHint: "If you edited the earlier digest in the note, a new one is added below and your edits stay.",
  writeWhenDone: "Write a line when everything is done",
  autoTitle: "Write automatically",
  autoWrite: "Write the digest every day at",
  autoHint: "If Fuyu is not running at that time, it writes when it starts later the same day.",
  noticeTitle: "Notification",
  notify: "Show a notification on the island after writing",
  header: (clock: string) => `[${clock}] To-do digest`,
  headerOpen: (clock: string, open: number) => `[${clock}] To-do digest: ${open} open`,
  headerCount: (clock: string, open: number, done: number) => `[${clock}] To-do digest: ${open} open, ${done} done`,
  allDone: "All to-dos done for today",
  noTodos: "No to-dos today",
  doneSuffix: " (done)",
  notifyTitle: "To-do digest written",
  notifyWritten: (open: number) => (open === 1 ? "Added 1 open to-do to today's note" : `Added ${open} open to-dos to today's note`),
  notifyReplaced: (open: number) => (open === 1 ? "Updated today's digest: 1 open to-do" : `Updated today's digest: ${open} open to-dos`),
  notifyDone: "Wrote to today's note: all to-dos done",
  unavailable: "Can't read today's to-dos right now",
};

const zhCN: typeof en = {
  title: "待办摘要",
  summary: (open: number, total: number) => (total === 0 ? "今天还没有待办" : `今天 ${total} 条待办，还有 ${open} 条没完成`),
  write: "写入摘要",
  writing: "写入中…",
  writtenAt: (clock: string) => `上次写入：${clock}`,
  skipped: "待办都完成了，这次没有写入。想照样记一句，打开「全部完成时也写一句」。",
  previewTitle: "预览",
  previewMore: (count: number) => `还有 ${count} 行`,
  contentTitle: "写入内容",
  scope: "写入范围",
  scopeOpen: "只写未完成",
  scopeOpenCount: "未完成 + 已完成数",
  scopeAll: "全部",
  format: "条目格式",
  formatList: "- 列表",
  formatCheckbox: "- [ ] 复选框",
  replace: "同一天再次写入时替换上一份，不再追加",
  replaceHint: "笔记里的上一份摘要被你改过时，新的一份写在后面，你改的内容不动。",
  writeWhenDone: "全部完成时也写一句",
  autoTitle: "自动写入",
  autoWrite: "每天定时写入，时间",
  autoHint: "到点时浮屿没开着的话，当天晚些时候启动后补写。",
  noticeTitle: "提示",
  notify: "写完在岛上弹出提示",
  header: (clock: string) => `[${clock}] 待办摘要`,
  headerOpen: (clock: string, open: number) => `[${clock}] 待办摘要：未完成 ${open} 条`,
  headerCount: (clock: string, open: number, done: number) => `[${clock}] 待办摘要：未完成 ${open} 条，已完成 ${done} 条`,
  allDone: "今日待办已全部完成",
  noTodos: "今天没有待办",
  doneSuffix: "（已完成）",
  notifyTitle: "待办摘要已写入",
  notifyWritten: (open: number) => `已把 ${open} 条未完成待办写进今日笔记`,
  notifyReplaced: (open: number) => `已更新今日笔记里的摘要：未完成 ${open} 条`,
  notifyDone: "已写进今日笔记：待办全部完成",
  unavailable: "暂时读不到今天的待办",
};

export type DigestText = typeof en;

export const textFor = (locale: "zh-CN" | "en"): DigestText => (locale === "zh-CN" ? zhCN : en);

export let text = textFor(currentLocale());

onLocaleChange(() => {
  text = textFor(currentLocale());
});
