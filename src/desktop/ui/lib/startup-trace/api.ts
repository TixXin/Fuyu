import { invoke, isTauri } from "@tauri-apps/api/core";
import type { StartupTraceBuffer } from "../startupTrace";

export function getStartupTraceEnabled(): Promise<boolean> {
  if (!isTauri()) return Promise.resolve(false);
  return invoke<boolean>("get_startup_trace_enabled");
}

export function setStartupTraceEnabled(enabled: boolean): Promise<boolean> {
  if (!isTauri()) return Promise.resolve(enabled);
  return invoke<boolean>("set_startup_trace_enabled", { enabled });
}

export function notifyIslandFirstFrame(): void {
  if (!isTauri()) return;
  void invoke<void>("notify_island_first_frame").catch(() => undefined);
}

export function recordFrontendStartupTrace(payload: StartupTraceBuffer): Promise<void> {
  if (!isTauri()) return Promise.resolve();
  return invoke<void>("record_frontend_startup_trace", { payload });
}
