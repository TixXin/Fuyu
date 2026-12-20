import { planWakePackets, type NetworkType } from "./client.ts";
import { hasWakeTargets } from "./keepAwakeState.ts";
import type { PairedDesktop } from "./pairStore.ts";
import { fuyuPush, type WakePacketTarget } from "./pushNative.ts";

export type WakeAvailability =
  | { mode: "hidden" }
  | { mode: "cellular" }
  | { mode: "needs-rebuild" }
  | { mode: "ready" };

export type WakeUiStatus = "idle" | "waking" | "timeout" | "failed";

export const IOS_WAKE_ON_LAN_MULTICAST_ENTITLED = false;
export const WAKE_POLL_DELAYS_MS = [2000, 3000, 4000, 5000, 6000] as const;

export function resolveWakeAvailability(input: {
  paired: PairedDesktop | null | undefined;
  network: NetworkType;
  online: boolean;
  connecting: boolean;
  nativeAvailable: boolean;
  demo: boolean;
  platformOs?: string;
  iosMulticastEntitled?: boolean;
}): WakeAvailability {
  if (input.demo || input.online || input.connecting) return { mode: "hidden" };
  const iosAllowed = input.iosMulticastEntitled ?? IOS_WAKE_ON_LAN_MULTICAST_ENTITLED;
  if (input.platformOs === "ios" && !iosAllowed) return { mode: "hidden" };
  if (!hasWakeTargets(input.paired)) return { mode: "hidden" };
  if (input.network === "cellular") return { mode: "cellular" };
  if (!input.nativeAvailable) return { mode: "needs-rebuild" };
  return { mode: "ready" };
}

export function nativeWakeSupported(): boolean {
  return typeof fuyuPush?.sendWakePacket === "function";
}

export async function sendWakeForDesktop(
  paired: PairedDesktop | null | undefined,
  sender?: (targets: WakePacketTarget[]) => Promise<{ sent: number; failed: number }>,
): Promise<{ ok: boolean; sent: number; failed: number }> {
  const packets = planWakePackets(paired?.wake);
  if (!packets.length) return { ok: false, sent: 0, failed: 0 };
  const fn = sender ?? fuyuPush?.sendWakePacket;
  if (typeof fn !== "function") return { ok: false, sent: 0, failed: packets.length };
  try {
    const result = await fn(packets);
    const sent = typeof result?.sent === "number" ? result.sent : 0;
    const failed = typeof result?.failed === "number" ? result.failed : 0;
    return { ok: sent > 0, sent, failed };
  } catch {
    return { ok: false, sent: 0, failed: packets.length };
  }
}

export function createWakePoller(options: {
  reconnect: () => void;
  onTimeout: () => void;
  schedule?: (run: () => void, ms: number) => () => void;
  delaysMs?: readonly number[];
}) {
  const schedule = options.schedule ?? ((run, ms) => {
    const timer = setTimeout(run, ms);
    return () => clearTimeout(timer);
  });
  const delays = options.delaysMs ?? WAKE_POLL_DELAYS_MS;
  let cancel: (() => void) | null = null;
  let stopped = true;

  function stop(): void {
    stopped = true;
    cancel?.();
    cancel = null;
  }

  function step(index: number): void {
    if (stopped) return;
    if (index >= delays.length) {
      stop();
      options.onTimeout();
      return;
    }
    cancel = schedule(() => {
      cancel = null;
      if (stopped) return;
      options.reconnect();
      step(index + 1);
    }, delays[index]);
  }

  return {
    start(): void {
      stop();
      stopped = false;
      options.reconnect();
      step(0);
    },
    stop,
    isRunning: () => !stopped,
  };
}
