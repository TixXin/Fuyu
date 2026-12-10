export type ActivityState = "running" | "waiting" | "success" | "failed";

export type ActivityButton = { id: string; label: string };

export type LocalApiActivity = {
  id: string;
  source: string;
  sender: string;
  name: string;
  title: string;
  body: string | null;
  progress: number | null;
  state: ActivityState;
  icon: string | null;
  buttons: ActivityButton[];
  updatedAt: number;
};

const STATES: readonly ActivityState[] = ["running", "waiting", "success", "failed"];

function text(value: unknown): string | null {
  return typeof value === "string" && value !== "" ? value : null;
}

function buttons(value: unknown): ActivityButton[] {
  if (!Array.isArray(value)) return [];
  return value.flatMap((item: unknown) => {
    if (!item || typeof item !== "object") return [];
    const { id, label } = item as Record<string, unknown>;
    const button = { id: text(id), label: text(label) };
    return button.id && button.label ? [{ id: button.id, label: button.label }] : [];
  });
}

function activity(value: unknown): LocalApiActivity | null {
  if (!value || typeof value !== "object") return null;
  const raw = value as Record<string, unknown>;
  const id = text(raw.id);
  const source = text(raw.source);
  const sender = text(raw.sender);
  const title = text(raw.title);
  if (!id || !source || !sender || !title) return null;
  const state = STATES.find((item) => item === raw.state) ?? "running";
  const progress = typeof raw.progress === "number" && raw.progress >= 0 && raw.progress <= 1 ? raw.progress : null;
  return {
    id,
    source,
    sender,
    name: text(raw.name) ?? source,
    title,
    body: text(raw.body),
    progress,
    state,
    icon: text(raw.icon),
    buttons: buttons(raw.buttons),
    updatedAt: typeof raw.updatedAt === "number" ? raw.updatedAt : 0,
  };
}

export function normalizeActivities(payload: unknown): LocalApiActivity[] {
  const list = payload && typeof payload === "object" ? (payload as { activities?: unknown }).activities : null;
  if (!Array.isArray(list)) return [];
  return list
    .map(activity)
    .filter((item): item is LocalApiActivity => item !== null)
    .sort((a, b) => b.updatedAt - a.updatedAt);
}

export function isFinished(item: LocalApiActivity): boolean {
  return item.state === "success" || item.state === "failed";
}

export function needsAnswer(item: LocalApiActivity): boolean {
  return !isFinished(item) && (item.state === "waiting" || item.buttons.length > 0);
}

export function lineActivity(list: readonly LocalApiActivity[]): LocalApiActivity | null {
  return list.find((item) => item.state === "waiting") ?? list.find((item) => item.state === "running") ?? list[0] ?? null;
}

export function noticeActivity(list: readonly LocalApiActivity[]): LocalApiActivity | null {
  return list.find(needsAnswer) ?? null;
}

export function percentText(progress: number | null): string | null {
  return progress === null ? null : `${Math.round(progress * 100)}%`;
}

export function pressKey(item: LocalApiActivity): string {
  return `${item.sender}\u0000${item.id}@${item.updatedAt}`;
}
