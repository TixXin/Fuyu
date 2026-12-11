import type { Context } from "@fuyu/plugin-base";
import type { PairRequest } from "../../../../../packages/mobile-client/src/index.mjs";
import { currentLocale } from "./locale.ts";
import { TEXT } from "./text.ts";

export const PAIR_REQUEST_WAIT_MS = 60_000;
export const PAIR_ACTIVITY = "pair-request";
const ALLOW = "allow";
const DENY = "deny";

export interface PairRequestView {
  name: string;
  code: string;
  expiresAt: number;
}

export interface PairPrompt {
  ask(request: PairRequest): Promise<boolean>;
  answer(allow: boolean): boolean;
  view(): PairRequestView | null;
}

type Pending = PairRequestView & { settle(allow: boolean): void };

function quietly(run: () => unknown) {
  try {
    void Promise.resolve(run()).catch(() => undefined);
  } catch {
    return;
  }
}

export function createPairPrompt(ctx: Context, changed: () => void): PairPrompt {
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

  const show = async (request: PairRequest) => {
    const copy = TEXT[currentLocale()];
    try {
      await ctx.activities.start(PAIR_ACTIVITY, {
        title: copy.requestTitle(request.name).slice(0, 120),
        body: copy.requestBody(request.code),
        state: "waiting",
        icon: "bell",
        buttons: [
          { id: ALLOW, label: copy.requestAllow },
          { id: DENY, label: copy.requestDeny },
        ],
      });
    } catch {
      quietly(() => ctx.settings.open());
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
    answer,
    view: () => (pending ? { name: pending.name, code: pending.code, expiresAt: pending.expiresAt } : null),
  };
}
