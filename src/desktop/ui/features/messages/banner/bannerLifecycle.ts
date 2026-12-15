import type { BannerMotionMode, BannerShellPhase } from "../../../lib/theme/bannerMotion.ts";
import { addBannerMessage, bannerKey, sameBannerActions, type BannerMessage, type BannerState } from "./bannerMessages.ts";

export type BannerPhase = "entering" | "open" | "closing";

export type BannerLifecycleState<T extends BannerMessage = BannerMessage> = {
  banner: BannerState<T> | null;
  phase: BannerPhase | null;
  shellPhase: BannerShellPhase;
  instance: number;
  seenKey: string | null;
};

export type BannerLifecycleAction<T extends BannerMessage = BannerMessage> =
  | { type: "receive"; message: T; motionMode: BannerMotionMode }
  | { type: "enterDone"; instance: number }
  | { type: "close" }
  | { type: "closeDone"; instance: number }
  | { type: "shell"; shellPhase: BannerShellPhase }
  | { type: "disable" }
  | { type: "motionMode"; motionMode: BannerMotionMode };

export function initialBannerLifecycle<T extends BannerMessage>(): BannerLifecycleState<T> {
  return { banner: null, phase: null, shellPhase: "idle", instance: 0, seenKey: null };
}

export function bannerLifecycleReducer<T extends BannerMessage>(
  state: BannerLifecycleState<T>,
  action: BannerLifecycleAction<T>,
): BannerLifecycleState<T> {
  switch (action.type) {
    case "receive": {
      const key = bannerKey(action.message);
      if (key !== state.seenKey) {
        if (!state.banner || state.phase === "closing") {
          return {
            banner: addBannerMessage(null, action.message),
            phase: "entering",
            shellPhase: action.motionMode === "linked" ? "bulge" : "idle",
            instance: state.instance + 1,
            seenKey: key,
          };
        }
        return {
          ...state,
          banner: addBannerMessage(state.banner, action.message),
          seenKey: key,
        };
      }
      if (
        state.banner
        && state.phase !== "closing"
        && bannerKey(state.banner.message) === key
        && !sameBannerActions(state.banner.message.actions, action.message.actions)
      ) {
        return { ...state, banner: addBannerMessage(state.banner, action.message) };
      }
      return state;
    }
    case "enterDone": {
      if (state.phase !== "entering" || state.instance !== action.instance) return state;
      return { ...state, phase: "open" };
    }
    case "close": {
      if (!state.banner || state.phase === "closing") return state;
      return {
        ...state,
        phase: "closing",
        shellPhase: state.shellPhase === "bulge" ? "settle" : state.shellPhase,
      };
    }
    case "closeDone": {
      if (state.phase !== "closing" || state.instance !== action.instance) return state;
      return { ...state, banner: null, phase: null };
    }
    case "shell": {
      if (state.shellPhase === action.shellPhase) return state;
      return { ...state, shellPhase: action.shellPhase };
    }
    case "disable": {
      if (!state.banner && state.phase === null && state.shellPhase === "idle") return state;
      return { ...state, banner: null, phase: null, shellPhase: "idle" };
    }
    case "motionMode": {
      if (action.motionMode !== "fade" || state.shellPhase === "idle") return state;
      return { ...state, shellPhase: "idle" };
    }
  }
}
