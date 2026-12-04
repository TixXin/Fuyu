import type { Context } from "@fuyu/plugin-base";
import { systemContextV1, type ServiceClient } from "@fuyu/plugin-services";
import type { AwayReason } from "./model.ts";

export const WAKE_GAP_MS = 15_000;
export const WAKE_WAIT_MS = 5_000;
const GAP_KEEP_MS = 60_000;
const BACK_CHECK_MS = 3_000;
const PROBE_AFTER_MS = [2_000, 30_000];

export type Beat = { at: number; left: number };

export class Heartbeat {
  private last: Beat | null = null;
  private gap: { from: Beat; to: number } | null = null;

  beat(at: number, left: number) {
    if (this.last && at - this.last.at > WAKE_GAP_MS) this.gap = { from: this.last, to: at };
    this.last = { at, left };
  }

  reset() {
    this.last = null;
    this.gap = null;
  }

  sleptFrom(now: number): Beat | null {
    if (this.last && now - this.last.at > WAKE_GAP_MS) return this.last;
    if (this.gap && now - this.gap.to <= GAP_KEEP_MS) return this.gap.from;
    return null;
  }
}

export type AwayHandlers = {
  away(reason: AwayReason, from: Beat | null): void;
  back(): void;
  availability(available: boolean): void;
};

export function watchAway(ctx: Context, heart: Heartbeat, handlers: AwayHandlers) {
  let client: ServiceClient<typeof systemContextV1> | null = null;
  try {
    client = ctx.services.get(systemContextV1);
  } catch {
    client = null;
  }
  let offs: (() => Promise<void>)[] = [];
  let locked = false;
  let available: boolean | null = client ? null : false;

  function learn(next: boolean) {
    if (available === next) return;
    available = next;
    handlers.availability(next);
  }

  function probe(attempt: number) {
    ctx.setTimeout(() => {
      if (!client || available !== null) return;
      client.snapshot().then(
        (snapshot) => {
          if (typeof snapshot?.locked === "boolean") locked = snapshot.locked;
          learn(true);
        },
        () => (attempt + 1 < PROBE_AFTER_MS.length ? probe(attempt + 1) : learn(false)),
      );
    }, PROBE_AFTER_MS[attempt]);
  }

  function onLock({ locked: now }: { locked: boolean }) {
    learn(true);
    locked = now;
    if (now) handlers.away("lock", null);
    else handlers.back();
  }

  function onSleep({ asleep }: { asleep: boolean }) {
    learn(true);
    if (asleep) {
      handlers.away("sleep", null);
      return;
    }
    handlers.away("sleep", heart.sleptFrom(Date.now()));
    ctx.setTimeout(() => {
      if (!locked) handlers.back();
    }, BACK_CHECK_MS);
  }

  function setWatching(on: boolean) {
    if (!client || on === offs.length > 0) return;
    if (!on) {
      for (const off of offs) void Promise.resolve().then(off).catch(() => {});
      offs = [];
      return;
    }
    try {
      offs = [client.on("lock", onLock), client.on("sleep", onSleep)];
    } catch {
      offs = [];
      learn(false);
    }
  }

  if (client) probe(0);
  return { setWatching, available: () => available };
}
