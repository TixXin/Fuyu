import { invoke } from "@tauri-apps/api/core";
import type { NoticePause } from "./noticePause.ts";

let reported: string | null = null;

export function reportNoticePause(pause: NoticePause | null) {
  const text = JSON.stringify(pause);
  if (text === reported) return;
  reported = text;
  void invoke<void>("set_notice_pause", { pause }).catch((error: unknown) => {
    reported = null;
    console.error("Failed to report the notice pause", error);
  });
}
