import { openUrl } from "@tauri-apps/plugin-opener";

export function openResultLink(url: string) {
  if (/^https?:\/\//i.test(url.trim())) void openUrl(url.trim()).catch((error: unknown) => console.error("Failed to open the link", error));
}
