export const ANNOUNCE_COOLDOWN_MS = 4_000;

export type ConnectionItem = { id: string; name: string; state: string };
export type ApprovalBrief = { key: string; toolName: string };
export type OutboxBrief = { id: string; state: string; problem?: string | null; problemCode?: string };

export type StatusEvent =
  | { kind: "connected"; name: string }
  | { kind: "disconnected"; name: string }
  | { kind: "approvals"; count: number; toolName?: string }
  | { kind: "sendFailed"; reason?: string | null; entryId?: string };

export function createAnnouncementDeduper(cooldownMs = ANNOUNCE_COOLDOWN_MS, now: () => number = () => Date.now()) {
  let lastMessage = "";
  let lastAt = -Infinity;
  return (message: string): boolean => {
    const trimmed = message.trim();
    if (!trimmed) return false;
    const at = now();
    if (trimmed === lastMessage && at - lastAt < cooldownMs) return false;
    lastMessage = trimmed;
    lastAt = at;
    return true;
  };
}

export function createConnectionTracker() {
  let initialized = false;
  let lastDemo = false;
  const states = new Map<string, string>();
  const seenOffline = new Set<string>();

  return {
    reset(): void {
      initialized = false;
      states.clear();
      seenOffline.clear();
    },
    update(input: { loaded: boolean; demo: boolean; active: boolean; computers: readonly ConnectionItem[] }): StatusEvent[] {
      if (!input.loaded) return [];
      if (input.demo !== lastDemo) {
        lastDemo = input.demo;
        initialized = false;
        states.clear();
        seenOffline.clear();
      }
      if (!initialized) {
        initialized = true;
        for (const item of input.computers) {
          states.set(item.id, item.state);
          if (item.state === "offline") seenOffline.add(item.id);
        }
        return [];
      }
      const events: StatusEvent[] = [];
      const currentIds = new Set<string>();
      for (const item of input.computers) {
        currentIds.add(item.id);
        const prev = states.get(item.id);
        if (item.state === "offline") seenOffline.add(item.id);
        if (input.active && prev !== undefined && prev !== item.state) {
          if (item.state === "online" && seenOffline.has(item.id)) {
            seenOffline.delete(item.id);
            events.push({ kind: "connected", name: item.name });
          } else if (prev === "online" && item.state === "offline") {
            events.push({ kind: "disconnected", name: item.name });
          }
        }
        states.set(item.id, item.state);
      }
      for (const id of [...states.keys()]) {
        if (!currentIds.has(id)) {
          states.delete(id);
          seenOffline.delete(id);
        }
      }
      return events;
    },
  };
}

export function createApprovalTracker() {
  let baseline = false;
  const seen = new Set<string>();

  return {
    reset(): void {
      baseline = false;
      seen.clear();
    },
    update(ready: boolean, known: boolean, approvals: readonly ApprovalBrief[]): StatusEvent | null {
      if (!ready) {
        baseline = false;
        seen.clear();
        return null;
      }
      if (!known) return null;
      if (!baseline) {
        baseline = true;
        for (const item of approvals) seen.add(item.key);
        return null;
      }
      const added = approvals.filter((item) => !seen.has(item.key));
      seen.clear();
      for (const item of approvals) seen.add(item.key);
      if (added.length === 0) return null;
      return added.length === 1
        ? { kind: "approvals", count: 1, toolName: added[0].toolName }
        : { kind: "approvals", count: added.length };
    },
  };
}

export function createSendFailureTracker() {
  let initialized = false;
  const failedIds = new Set<string>();

  return {
    update(entries: readonly OutboxBrief[]): StatusEvent | null {
      const nowFailed = entries.filter((entry) => entry.state === "failed");
      if (!initialized) {
        initialized = true;
        for (const entry of nowFailed) failedIds.add(entry.id);
        return null;
      }
      let fresh: OutboxBrief | null = null;
      for (const entry of nowFailed) {
        if (!failedIds.has(entry.id)) {
          fresh ??= entry;
          failedIds.add(entry.id);
        }
      }
      const currentIds = new Set(entries.map((entry) => entry.id));
      for (const id of [...failedIds]) {
        if (!currentIds.has(id)) failedIds.delete(id);
      }
      return fresh ? { kind: "sendFailed", reason: fresh.problem, entryId: fresh.id } : null;
    },
  };
}
