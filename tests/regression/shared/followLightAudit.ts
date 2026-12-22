import { DEFAULT_SETTINGS } from "../../../src/desktop/ui/lib/settings/settings";
import type { IslandSettings } from "../../../src/desktop/ui/lib/settings/types";

export function followLightAudit(look: Partial<IslandSettings> = {}) {
  const html = document.documentElement;
  const observer = new MutationObserver(() => {
    if (!html.classList.contains("island-light")) return;
    observer.disconnect();
    localStorage.setItem(
      "fuyu-settings",
      JSON.stringify({ ...DEFAULT_SETTINGS, islandMotion: "none", islandBackgroundColor: "#f2f2f5", appearanceMode: "classic", ...look }),
    );
    window.dispatchEvent(new StorageEvent("storage", { key: "fuyu-settings" }));
  });
  observer.observe(html, { attributes: true, attributeFilter: ["class"] });
}
