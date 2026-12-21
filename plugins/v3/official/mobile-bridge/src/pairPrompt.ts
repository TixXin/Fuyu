import type { Context } from "@fuyu/plugin-base";
import type { OutdatedPairRequest, PairRequest } from "../../../../../packages/mobile-client/src/index.mjs";
import { currentLocale } from "./locale.ts";
import { TEXT } from "./text.ts";

export const PAIR_REQUEST_WAIT_MS = 60_000;
export const PAIR_ACTIVITY = "pair-request";
export const PAIR_NOTICE_SOURCE = "@fuyu/mobile-bridge:pair";
const PLUGIN_ID = "@fuyu/mobile-bridge";
const ALLOW = "allow";
const DENY = "deny";

export interface PairRequestView {
  name: string;
  code: string;
  expiresAt: number;
}

export interface PairPrompt {
  ask(request: PairRequest): Promise<boolean>;
  outdated(request: OutdatedPairRequest): void;
  answer(allow: boolean): boolean;
  view(): PairRequestView | null;
}

export interface PairNotices {
  notify(params: { source: string; pluginId: string; title: string; body: string; durationMs: number; actions: string[] }): Promise<unknown>;
  on(event: "action", listener: (event: { pluginId: string; action: string }) => void): unknown;
}

type Pending = PairRequestView & { settle(allow: boolean): void };

const ALLOW_LABELS = new Set(Object.values(TEXT).map((copy) => copy.requestAllow));
const DENY_LABELS = new Set(Object.values(TEXT).map((copy) => copy.requestDeny));

function quietly(run: () => unknown) {
  try {
    void Promise.resolve(run()).catch(() => undefined);
  } catch {
    return;
  }
}

export function createPairPrompt(ctx: Context, changed: () => void, notices: PairNotices | null = null): PairPrompt {
  let pending: Pending | null = null;

  const answer = (allow: boolean) => {
    if (!pending) return false;
    pending.settle(allow);
    return true;
  };

  quietly(() =>
    ctx.activities.onPress(({ id, button }) => {
      if (id === PAIR_ACTIVITY) answer(button === ALLOW);
    }),
  );

  quietly(() =>
    notices?.on("action", ({ pluginId, action }) => {
      if (pluginId !== PLUGIN_ID) return;
      if (ALLOW_LABELS.has(action)) answer(true);
      else if (DENY_LABELS.has(action)) answer(false);
    }),
  );

  const noticeShown = async (title: string, body: string, actions: string[]) => {
    if (!notices) return false;
    try {
      const result = (await notices.notify({ source: PAIR_NOTICE_SOURCE, pluginId: PLUGIN_ID, title, body, durationMs: PAIR_REQUEST_WAIT_MS, actions })) as { shown?: unknown } | null;
      return result?.shown !== false;
    } catch {
      return false;
    }
  };

  const show = async (request: PairRequest) => {
    const copy = TEXT[currentLocale()];
    const title = copy.requestTitle(request.name).slice(0, 120);
    const body = copy.requestBody(request.code);
    if (await noticeShown(title, body, [copy.requestAllow, copy.requestDeny])) return;
    try {
      await ctx.activities.start(PAIR_ACTIVITY, {
        title,
        body,
        state: "waiting",
        icon: "bell",
        buttons: [
          { id: ALLOW, label: copy.requestAllow },
          { id: DENY, label: copy.requestDeny },
        ],
      });
    } catch {
      return;
    }
  };

  return {
    ask(request) {
      if (pending) return Promise.resolve(false);
      return new Promise<boolean>((resolve) => {
        let stopTimer: (() => unknown) | null = null;
        const settle = (allow: boolean) => {
          if (pending?.settle !== settle) return;
          pending = null;
          quietly(() => stopTimer?.());
          quietly(() => ctx.activities.remove(PAIR_ACTIVITY));
          changed();
          resolve(allow);
        };
        pending = { name: request.name, code: request.code, expiresAt: Date.now() + PAIR_REQUEST_WAIT_MS, settle };
        stopTimer = ctx.setTimeout(() => settle(false), PAIR_REQUEST_WAIT_MS);
        // eslint-disable-next-line fuyu/no-unmanaged-listener -- the signal belongs to one pair request and is dropped once the request ends
        request.signal.addEventListener("abort", () => settle(false), { once: true });
        void show(request);
        changed();
      });
    },
    outdated(request) {
      if (!notices) return;
      const copy = TEXT[currentLocale()];
      quietly(() => notices.notify({ source: PAIR_NOTICE_SOURCE, pluginId: PLUGIN_ID, title: copy.outdatedTitle(request.name).slice(0, 120), body: copy.outdatedBody, durationMs: PAIR_REQUEST_WAIT_MS, actions: [] }));
    },
    answer,
    view: () => (pending ? { name: pending.name, code: pending.code, expiresAt: pending.expiresAt } : null),
  };
}
