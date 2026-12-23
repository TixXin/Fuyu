import type { CalendarEvent, CalendarSnapshot } from "../../../src/desktop/ui/features/calendar/api";
import type { ClipboardHistorySnapshot } from "../../../src/desktop/ui/features/clipboard/api";
import type { FileShelfItem } from "../../../src/desktop/ui/features/file-shelf/api";
import type { FileShelfController } from "../../../src/desktop/ui/features/file-shelf/useFileShelf";
import type { MediaState } from "../../../src/desktop/ui/features/media/api";
import { DEFAULT_MEDIA_STATE } from "../../../src/desktop/ui/features/media/mediaState";
import type { TodoItem, TodoPageProps } from "../../../src/desktop/ui/features/todos/types";
import type { MailSnapshot } from "../../../src/desktop/ui/features/messages/mail/api";
import type { ImSourceId, ImSourceSnapshot } from "../../../src/desktop/ui/features/messages/im-sources/imSourcesState";

export const noop = () => {};
const THUMB = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

const todo = (id: string, title: string, completed = false, project?: string): TodoItem => ({
  id,
  title,
  completed,
  createdAt: 0,
  ...(project ? { project } : {}),
});

export const TODO_PROPS: TodoPageProps = {
  todos: [
    todo("t1", "整理曜石主题岛内各页配色与描边", false, "浮屿"),
    todo("t2", "核对浅色与液态玻璃对比度", false, "设计"),
    todo("t3", "补齐回归页与快照", true, "浮屿"),
  ],
  dailyNote: "",
  draft: "",
  activeTodoId: "t1",
  currentDate: "2026-12-20",
  pageMode: "today",
  archives: [],
  selectedArchive: null,
  saveState: "idle",
  enableTodoReorder: true,
  scrollStartRows: 5,
  draftDate: null,
  scheduledTodos: [{ id: "s1", title: "周会评审", date: "2026-12-21", createdAt: 0 }],
  projects: ["浮屿", "设计"],
  canCreateProject: true,
  onDraftChange: noop,
  onDraftDateChange: noop,
  onAddTodo: () => true,
  onCreateProject: () => undefined,
  onShowUpcoming: noop,
  onDeleteScheduledTodo: noop,
  onTagScheduledTodo: noop,
  onToggleTodo: noop,
  onUpdateTodo: noop,
  onTagTodo: noop,
  onStartTodo: noop,
  onDeleteTodo: noop,
  onReorderTodo: noop,
  onSaveToday: noop,
  onShowArchive: noop,
  onShowDaily: noop,
  onShowToday: noop,
  onDailyNoteChange: noop,
  onSelectArchive: noop,
};

const fixedTime = (dayOffset: number, hours: number, minutes = 0) => new Date(2026, 11, 20 + dayOffset, hours, minutes, 0, 0).getTime();
export const FIXED_NOW = fixedTime(0, 10, 5);

const calEvent = (title: string, startMs: number, endMs: number, fields: Partial<CalendarEvent> = {}): CalendarEvent => ({
  uid: title,
  title,
  startMs,
  endMs,
  allDay: false,
  location: null,
  meetingLink: null,
  calendar: "工作",
  ...fields,
});

export const CALENDAR_SNAPSHOT: CalendarSnapshot = {
  events: [
    calEvent("曜石界面评审", fixedTime(0, 10), fixedTime(0, 11), { location: "会议室 A", meetingLink: "https://vc.feishu.cn/j/123" }),
    calEvent("版本同步会", fixedTime(1, 15), fixedTime(1, 15, 30)),
  ],
  problems: [],
  fetchedAt: FIXED_NOW,
  fromMs: new Date(2026, 10, 1).getTime(),
  toMs: new Date(2027, 1, 1).getTime(),
  sourceCount: 1,
};

export const MEDIA_STATE: MediaState = {
  ...DEFAULT_MEDIA_STATE,
  available: true,
  title: "曜石夜曲",
  artist: "浮屿电台",
  album: "Onyx",
  durationMs: 240_000,
  positionMs: 65_000,
  updatedAt: FIXED_NOW,
  playbackStatus: "paused",
};

export function createBatch2Data(now: number) {
  const clipboard: ClipboardHistorySnapshot = {
    settings: { shortcutEnabled: true, shortcut: "Ctrl+Shift+W" } as ClipboardHistorySnapshot["settings"],
    items: [
      { id: "c1", hash: "", createdAt: now, copiedAt: now - 15_000, kind: "text", favorite: true, preview: "pnpm test:regression onyx-pages", source: { path: "/usr/bin/term", name: "Terminal" } },
      { id: "c2", hash: "", createdAt: now, copiedAt: now - 120_000, kind: "text", favorite: false, preview: "#935de4 曜石状态色样例", source: { path: "/usr/bin/code", name: "VS Code" } },
    ],
  };

  const shelfItems: FileShelfItem[] = [
    { id: "f1", path: "/work/onyx-spec.fig", name: "onyx-spec.fig", isDir: false, size: 12_400_000, addedAt: now, pinned: true, missing: false, unreachable: false },
    { id: "f2", path: "/work/release-notes.md", name: "release-notes.md", isDir: false, size: 24_000, addedAt: now, pinned: false, missing: false, unreachable: false },
  ];

  const shelf: FileShelfController = {
    items: shelfItems,
    error: null,
    busy: false,
    notice: null,
    leftOut: [], recentDrop: null,
    refresh: async () => {},
    addPaths: async () => {},
    startDrag: async () => {},
    isDraggingOut: () => false,
    remove: async () => {},
    togglePin: async () => {},
    clear: async () => {},
    copy: async () => true,
    open: async () => {},
    reveal: async () => {},
    convertImage: async () => true,
    packZip: async () => true,
    quickLook: async () => "ok",
    share: async () => "ok",
  };

  const shots = [
    { path: "/shots/a.png", takenAt: now - 15_000, thumbnail: THUMB, width: 1600, height: 1000, words: null },
    { path: "/shots/b.png", takenAt: now - 60_000, thumbnail: null, width: 0, height: 0, words: null },
  ];

  const mailbox: MailSnapshot = {
    revision: 1,
    email: "demo@qq.com",
    configured: true,
    enabled: true,
    syncing: false,
    status: "connected",
    unreadCount: 1,
    lastSyncedAt: now,
    error: null,
    items: [
      { id: "1:1", uid: 1, sender: "GitHub", subject: "您的验证码是 849201", receivedAt: now - 15_000, unread: true },
    ],
  };

  const qqSnapshot = {
    revision: 1,
    enabled: true,
    status: "listening",
    error: null,
    items: [
      { id: "qq:1", title: "设计讨论组", body: "曜石各页面配色和圆角已核对完毕", createdAt: now - 15_000 },
    ],
  };

  const wechatSnapshot = {
    revision: 1,
    enabled: true,
    status: "listening",
    pending: false,
    lastAttentionAt: null,
    error: null,
    message: null,
    items: [],
  };

  const imSnapshot = (source: ImSourceId): ImSourceSnapshot => ({
    source,
    revision: 1,
    enabled: false,
    installed: false,
    status: "disabled",
    items: [],
    error: null,
  });

  return { clipboard, shelf, shots, mailbox, qqSnapshot, wechatSnapshot, imSnapshot };
}
