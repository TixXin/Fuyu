import type { DesktopGateway } from "../../../../../packages/mobile-client/src/index.mjs";

export interface KeepAwakeStatusView {
  active: boolean;
  agentActive?: boolean;
  manualActive?: boolean;
}

export interface KeepAwakeSource {
  keepAwakeStatus?: () => Promise<unknown>;
  on?: (event: "changed", listener: (data: { kind?: string; at?: number }) => void) => () => unknown;
}

const NOT_GRANTED = new Set(["forbidden", "permission-denied", "permission-undeclared", "not-granted"]);

export async function applyKeepAwake(system: { setKeepAwake(params: { active: boolean }): Promise<unknown> }, active: boolean, blocked: (value: boolean) => void): Promise<boolean> {
  try {
    await system.setKeepAwake({ active });
    if (active) blocked(false);
    return true;
  } catch (error) {
    if (active && NOT_GRANTED.has(String((error as { code?: unknown })?.code))) blocked(true);
    return false;
  }
}

export function retryKeepAwakeOnGrants(system: KeepAwakeSource | null | undefined, blocked: () => boolean, retry: () => void): () => unknown {
  if (typeof system?.on !== "function") return () => undefined;
  try {
    return system.on("changed", (data) => {
      if (data?.kind === "grants" && blocked()) retry();
    });
  } catch {
    return () => undefined;
  }
}

export function parseKeepAwakeStatus(value: unknown): KeepAwakeStatusView | null {
  if (!value || typeof value !== "object" || Array.isArray(value)) return null;
  const record = value as Record<string, unknown>;
  if (typeof record.active !== "boolean") return null;
  return {
    active: record.active,
    ...(typeof record.agentActive === "boolean" ? { agentActive: record.agentActive } : {}),
    ...(typeof record.manualActive === "boolean" ? { manualActive: record.manualActive } : {}),
  };
}

export async function readKeepAwakeStatus(system: KeepAwakeSource | null | undefined): Promise<KeepAwakeStatusView | null> {
  if (typeof system?.keepAwakeStatus !== "function") return null;
  try {
    return parseKeepAwakeStatus(await system.keepAwakeStatus());
  } catch {
    return null;
  }
}

export function forwardKeepAwake(system: KeepAwakeSource | null | undefined, gateway: DesktopGateway): () => unknown {
  if (typeof system?.on !== "function") return () => undefined;
  let lastKey = "";
  let stopped = false;
  let pending = false;
  let dirty = false;

  const push = async () => {
    if (stopped) return;
    if (pending) {
      dirty = true;
      return;
    }
    pending = true;
    try {
      do {
        dirty = false;
        const status = await readKeepAwakeStatus(system);
        if (stopped || !status) continue;
        const key = `${status.active ? 1 : 0}:${status.agentActive ? 1 : 0}:${status.manualActive ? 1 : 0}`;
        if (key === lastKey) continue;
        lastKey = key;
        await gateway.emit("desktop.keepAwake", status);
      } while (dirty && !stopped);
    } finally {
      pending = false;
    }
  };

  try {
    const off = system.on("changed", (data) => {
      if (data?.kind === "keepAwake") void push();
    });
    return () => {
      stopped = true;
      return off();
    };
  } catch {
    return () => undefined;
  }
}
