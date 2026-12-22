import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { openUrl, revealItemInDir } from "@tauri-apps/plugin-opener";
import type { DiagnosticSummary } from "./diagnostics";

export type FrontendErrorKind = "render" | "uncaught" | "startup" | "error" | "rejection" | "slot" | "island-frames";

type DataHome = { home: string; crashLog?: string | null };

export function reportFrontendError(kind: FrontendErrorKind, message: string, stack: string | null) {
  return invoke<void>("report_frontend_error", { kind, message, stack });
}

export function closeCurrentWindow() {
  if (new URLSearchParams(window.location.search).get("window") === "plugin-window") return invoke<void>("close_plugin_window");
  return getCurrentWindow().close();
}

export function restartApp() {
  return invoke<void>("tray_menu_action", { action: "restart", arg: null });
}

export async function revealCrashLog() {
  const info = await invoke<DataHome>("get_data_home");
  return revealItemInDir(info.crashLog?.trim() || info.home);
}

export function collectDiagnosticSummary() {
  return invoke<DiagnosticSummary>("collect_diagnostic_summary");
}

export function writeDiagnosticClipboard(text: string) {
  return invoke<void>("write_diagnostic_clipboard", { text });
}

export function openExternalUrl(url: string) {
  return openUrl(url);
}
