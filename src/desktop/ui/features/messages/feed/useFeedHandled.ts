import { useSyncExternalStore } from "react";
import { handledStore } from "./handledStore.ts";

export function useFeedHandled() {
  const handled = useSyncExternalStore(handledStore.subscribe, handledStore.get, handledStore.get);
  return { handled, mark: handledStore.mark };
}
