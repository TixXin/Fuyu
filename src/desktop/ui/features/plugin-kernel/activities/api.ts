import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export const LOCAL_API_ACTIVITIES_EVENT = "local-api-activities";

export function getLocalApiActivities() {
  return invoke<unknown>("get_local_api_activities");
}

export function pressLocalApiActivity(sender: string, id: string, button: string) {
  return invoke<void>("press_local_api_activity", { sender, id, button });
}

export function listenLocalApiActivities(handler: (payload: unknown) => void): Promise<UnlistenFn> {
  return listen<unknown>(LOCAL_API_ACTIVITIES_EVENT, (event) => handler(event.payload));
}
