import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { APP_QUIT_CONFIRM_EVENT, clampQuitConfirmDuration } from "./timing.ts";

export { APP_QUIT_CONFIRM_EVENT, DEFAULT_QUIT_CONFIRM_MS, clampQuitConfirmDuration } from "./timing.ts";

export function listenQuitConfirm(handler: (durationMs: number) => void): Promise<UnlistenFn> {
  return listen<number>(APP_QUIT_CONFIRM_EVENT, ({ payload }) => {
    handler(clampQuitConfirmDuration(payload));
  });
}
