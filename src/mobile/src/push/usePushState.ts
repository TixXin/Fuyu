import { useSyncExternalStore } from "react";
import { pushController } from "./index.ts";
import type { PushState } from "./controller.ts";

export function usePushState(): PushState {
  return useSyncExternalStore(pushController.subscribe, pushController.getState, pushController.getState);
}
