import type { ClientEntry, DormantSlotEntry } from "@fuyu/plugin-base/client";

export const CLIENT_HOLD_MS = 20_000;

const NOT_COMING_BACK: ReadonlySet<string> = new Set(["disabled", "failed", "stopped", "safe-mode", "bisect", "auto-disabled", "restricted"]);

export interface HeldPluginState {
  id?: unknown;
  state?: unknown;
  tier?: unknown;
  heldClients?: unknown;
}

const heldBack = ({ tier, heldClients }: HeldPluginState) => tier === "restricted" || (Array.isArray(heldClients) && heldClients.length > 0);

export interface OwnedSlotPoint {
  readonly owner?: string;
}

export interface ClientHold<P extends OwnedSlotPoint> {
  reconnected(clients: readonly ClientEntry[], slotPoints: Readonly<Record<string, P>>): void;
  plugins(list: readonly HeldPluginState[], complete: boolean): boolean;
  with(clients: readonly ClientEntry[], dormant: readonly DormantSlotEntry[]): ClientEntry[];
  slotPoints(current: Readonly<Record<string, P>>): Record<string, P>;
}

export interface ClientHoldOptions {
  onExpire: () => void;
  holdMs?: number;
  waitWhileLoading?: boolean;
  schedule?: (run: () => void, ms: number) => () => void;
}

const later = (run: () => void, ms: number) => {
  const timer = setTimeout(run, ms);
  return () => clearTimeout(timer);
};

export function createClientHold<P extends OwnedSlotPoint = OwnedSlotPoint>({ onExpire, holdMs = CLIENT_HOLD_MS, waitWhileLoading = false, schedule = later }: ClientHoldOptions): ClientHold<P> {
  let held: ClientEntry[] = [];
  let points: Record<string, P> = {};
  let cancel: (() => void) | null = null;
  let loading: ReadonlySet<unknown> = new Set();
  const keep = (next: ClientEntry[]) => {
    held = next;
    if (held.length > 0) return;
    points = {};
    cancel?.();
    cancel = null;
  };
  const heldPoints = (current: Readonly<Record<string, P>>) => {
    const owners = new Set(held.map((entry) => entry.plugin));
    return { ...Object.fromEntries(Object.entries(points).filter(([, point]) => point.owner !== undefined && owners.has(point.owner))), ...current };
  };
  const arm = () => {
    cancel?.();
    cancel = held.length === 0 ? null : schedule(() => {
      cancel = null;
      const before = held.length;
      keep(waitWhileLoading ? held.filter(({ plugin }) => loading.has(plugin)) : []);
      if (held.length > 0) arm();
      if (held.length !== before) onExpire();
    }, holdMs);
  };
  return {
    reconnected(clients, slotPoints) {
      const known = new Set(clients.map((entry) => entry.id));
      points = heldPoints(slotPoints);
      held = [...clients, ...held.filter((entry) => !known.has(entry.id))];
      arm();
    },
    plugins(list, complete) {
      loading = new Set(list.filter(({ state }) => state === "loading").map(({ id }) => id));
      if (held.length === 0) return false;
      const before = held.length;
      const listed = new Map(list.map((item) => [item.id, item]));
      keep(held.filter(({ plugin }) => {
        const item = listed.get(plugin);
        return item === undefined ? !complete : !NOT_COMING_BACK.has(String(item.state)) && !heldBack(item);
      }));
      return held.length !== before;
    },
    with(clients, dormant) {
      if (held.length === 0) return [...clients];
      const listed = new Set(clients.map((entry) => `${entry.plugin}\n${entry.window}`));
      const asleep = new Set(dormant.map((entry) => entry.plugin));
      keep(held.filter((entry) => !listed.has(`${entry.plugin}\n${entry.window}`) && !asleep.has(entry.plugin)));
      return [...clients, ...held];
    },
    slotPoints: heldPoints,
  };
}
