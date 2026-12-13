import { useSyncExternalStore } from "react";
import { getUpdateState, reminderVersion, subscribeToUpdate } from "./updaterController";

export function useUpdateReminder() {
  return useSyncExternalStore(subscribeToUpdate, () => reminderVersion(getUpdateState()));
}
