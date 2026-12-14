import type { AgentSessionEntry, MobileApprovalItem, ToolEdit } from "../client.ts";
import type { Lang } from "../../i18n/format.ts";

export const DEMO_DESKTOP_ID = "demo:local";

export type DemoLang = Lang;

export type RpcEndpoint = {
  readonly connected: boolean;
  request<T = unknown>(method: string, params?: Record<string, unknown>, options?: { timeoutMs?: number }): Promise<T>;
  on(event: string, listener: (data: unknown) => void): () => void;
  onClose(listener: (error: Error) => void): () => void;
  close(): void;
};

export type DemoBlock =
  | { kind: "text"; text: string }
  | { kind: "thinking"; summary: string }
  | { kind: "toolUse"; callId?: string; name: string; input?: string; edit?: ToolEdit }
  | { kind: "toolResult"; callId?: string; name?: string; output: string; isError: boolean; truncated: boolean; exitCode?: number; durationMs?: number; added?: number; removed?: number }
  | { kind: "approval"; text: string }
  | { kind: "error"; message: string };

export type DemoMessage = {
  id: string;
  seq: number;
  role: "user" | "assistant";
  blocks: DemoBlock[];
  model?: string;
  timestamp: number;
};

export type DemoTodo = {
  id: string;
  title: string;
  completed: boolean;
  createdAt: number;
  project?: string;
  deadline?: string;
};

export type DemoClip = {
  id: string;
  text: string;
  truncated: boolean;
  copiedAt: number;
  favorite: boolean;
  kind: "text" | "image";
  image?: { width: number; height: number; bytes: number };
};

export type DemoFile = {
  id: string;
  name: string;
  isDir: boolean;
  size: number;
  missing: boolean;
  content?: string;
};

export type DemoActionItem = {
  id: string;
  title: { "zh-CN": string; en: string };
  risk: "low" | "high";
  output: string;
};

export type DemoTrack = {
  title: string;
  artist: string;
  sourceApp: string;
};

export type DemoWindowItem = {
  windowId: number;
  app: string;
  title: string;
  focused: boolean;
  minimized: boolean;
  restricted: boolean;
  width: number;
  height: number;
};

export type DemoDesktopNode = {
  ref: string;
  role: string;
  name: string;
  value?: string;
  box: { x: number; y: number; w: number; h: number };
  actions: ("press" | "focus" | "setValue")[];
  enabled: boolean;
};

export type DemoFixtures = {
  desktopName: string;
  phoneName: string;
  sessions: AgentSessionEntry[];
  approvals: MobileApprovalItem[];
  transcripts: Record<string, DemoMessage[]>;
  toolOutputs: Record<string, string>;
  todosToday: DemoTodo[];
  todosTomorrow: DemoTodo[];
  todosYesterday: DemoTodo[];
  clips: DemoClip[];
  files: DemoFile[];
  tracks: DemoTrack[];
  actions: DemoActionItem[];
  windows: DemoWindowItem[];
  windowNodes: Record<number, DemoDesktopNode[]>;
  weatherTitle: string;
  weatherItems: { id: string; title: string; caption?: string; action?: { method: string; label: string } }[];
  auditDevices: [string, string];
  replyChunks: (prompt: string) => string[];
  approvalNote: (decision: string, toolName: string, message?: string) => string;
  afterApprovalsReply: string;
  stopNote: string;
};

export function demoError(code: string, message = code): Error {
  return Object.assign(new Error(message), { code });
}

export function localDay(at: number): string {
  const date = new Date(at);
  return new Date(at - date.getTimezoneOffset() * 60_000).toISOString().slice(0, 10);
}
