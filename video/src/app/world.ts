import { AGENTS } from "../../../src/desktop/ui/features/agent-status/agents";
import type { AgentSessionSummary, AgentStatusSnapshot, AgentUsage } from "../../../src/desktop/ui/features/agent-status/api";
import type { AgentApprovalRequest } from "../../../src/desktop/ui/features/agent-status/approvals/api";
import type { CalendarEvent } from "../../../src/desktop/ui/features/calendar/api";
import type { ClipboardHistoryItem } from "../../../src/desktop/ui/features/clipboard/api";
import type { MediaState } from "../../../src/desktop/ui/features/media/api";
import type { Lyrics } from "../../../src/desktop/ui/features/media/lyrics/api";
import type { MailContent, MailSnapshot } from "../../../src/desktop/ui/features/messages/mail/api";
import type { QQNotificationSnapshot } from "../../../src/desktop/ui/features/messages/qq-notifications/api";
import type { ReminderSnapshot } from "../../../src/desktop/ui/features/messages/wechat/api";
import type { BuiltinPlugin } from "../../../src/desktop/ui/features/plugin-kernel/api";
import type { TodosData } from "../../../src/desktop/ui/features/todos/api";

export type MarketPlugin = {
  id: string;
  name: Record<string, string>;
  description: Record<string, string>;
  version: string;
  author: string;
  publisher: string | null;
  categories: string[];
  runtime: string;
  apiVersion: number;
  minAppVersion: string | null;
  homepage: string;
  permissions: string[];
  download: { url: string; sha256: string; size: number };
  repo: string | null;
  installedVersion: string | null;
  incompatible: string | null;
  revoked: string | null;
  signedBy: string | null;
  signingKeyChanged: boolean;
  verified?: { via: "github" };
};

export type MarketSnapshot = {
  indexUrl: string;
  nodeAvailable: boolean;
  powershellAvailable: boolean;
  trustedPublishers: string[];
  officialPublisher: string;
  plugins: MarketPlugin[];
};

export type PluginViewsSnapshot = {
  views: unknown[];
  status: unknown[];
  statusItems: unknown[];
};

export type World = {
  todos: TodosData;
  todosRevision: number;
  media: MediaState;
  audioPeak: () => number;
  lyrics: Record<string, Lyrics>;
  clipboard: ClipboardHistoryItem[];
  sessions: AgentSessionSummary[];
  agentStatus: AgentStatusSnapshot;
  usage: AgentUsage | null;
  codexUsage: AgentUsage | null;
  builtins: BuiltinPlugin[] | null;
  approvals: AgentApprovalRequest[];
  qq: QQNotificationSnapshot;
  wechat: ReminderSnapshot;
  mail: MailSnapshot;
  mailBodies: Record<string, MailContent>;
  calendar: CalendarEvent[];
  translations: Record<string, string>;
  settings: Record<string, unknown>;
  initialPage: string | null;
  plugins: PluginViewsSnapshot;
  wallpaper: string | null;
  market: MarketSnapshot | null;
  calls: { command: string; args: Record<string, unknown> }[];
};

export const SILENT_MEDIA: MediaState = {
  available: false, audioActive: false, audioPeak: 0, playbackStatus: "unavailable",
  title: null, artist: null, album: null, thumbnail: null, positionMs: 0, durationMs: 0,
  canSeek: false, canNext: false, canPrevious: false, shuffleActive: null, canShuffle: false,
  repeatMode: "unknown", canRepeat: false, volume: -1, sourceApp: null, activeSessionId: null,
  sessions: [], updatedAt: 0,
};

export function createWorld(): World {
  return {
    todos: { date: "", todos: [], scheduled: [], archives: [], dailyNote: "", activeTodoId: null },
    todosRevision: 1,
    media: SILENT_MEDIA,
    audioPeak: () => 0,
    lyrics: {},
    clipboard: [],
    sessions: [],
    agentStatus: {
      ...Object.fromEntries(Object.keys(AGENTS).map((agent) => [agent, { phase: "idle", updatedAt: 0 }])),
      updatedAt: 0, statusPath: "",
    } as AgentStatusSnapshot,
    usage: null,
    codexUsage: null,
    builtins: null,
    approvals: [],
    qq: { revision: 1, enabled: true, status: "listening", items: [], error: null },
    wechat: {
      revision: 1, enabled: true, status: "listening", pending: false, lastAttentionAt: null, error: null,
      message: null, items: [], exposeUi: false, exposeStatus: null, hideTaskbarButton: false,
    },
    mail: {
      revision: 1, email: "hello@fuyu.ing", configured: true, enabled: true, syncing: false,
      status: "connected", unreadCount: 0, items: [], lastSyncedAt: null, error: null,
    },
    mailBodies: {},
    calendar: [],
    translations: {},
    settings: {},
    initialPage: null,
    plugins: { views: [], status: [], statusItems: [] },
    wallpaper: null,
    market: null,
    calls: [],
  };
}
