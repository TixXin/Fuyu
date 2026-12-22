import { useEffect } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { isMacOS } from "../../lib/platform";
import { isImeKey } from "../../lib/imeKey";

const HOME_SEARCH_INPUT = "input[data-home-search]";
const SEARCH_INPUT = ".settings-sidebar__search input, input[data-settings-search]";
const MODAL_DIALOG = "[role='dialog'][aria-modal='true']";

export function useSettingsWindowKeys() {
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (isImeKey(event) || event.defaultPrevented) return;
      const failed = (error: unknown) => console.error("Settings window key failed", error);
      if (event.key === "Escape") {
        if (event.metaKey || event.ctrlKey || event.altKey || event.shiftKey || event.repeat) return;
        if (document.querySelector(MODAL_DIALOG)) return;
        event.preventDefault();
        void getCurrentWindow().close().catch(failed);
        return;
      }
      const primary = isMacOS ? event.metaKey && !event.ctrlKey : event.ctrlKey && !event.metaKey;
      if (!primary || event.altKey || event.shiftKey) return;
      const key = event.key.toLowerCase();
      if (isMacOS && key === "w") {
        event.preventDefault();
        void getCurrentWindow().close().catch(failed);
      } else if (isMacOS && key === "m") {
        event.preventDefault();
        void getCurrentWindow().minimize().catch(failed);
      } else if (key === "f" || key === "k") {
        if (document.querySelector(MODAL_DIALOG)) return;
        const search = document.querySelector<HTMLInputElement>(HOME_SEARCH_INPUT) ?? document.querySelector<HTMLInputElement>(SEARCH_INPUT);
        if (!search) return;
        event.preventDefault();
        search.focus();
        search.select();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, []);
}
