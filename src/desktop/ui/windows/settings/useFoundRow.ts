import { useEffect, type RefObject } from "react";
import type { SettingsCategory } from "./categories";
import { useTranslation } from "../../i18n";
import { parentTitles } from "./searchNeeds";
import { normalizeSearchText } from "./settingsSearch";

export type FoundRow = { page: SettingsCategory; title: string; at: number };

const FOUND_CLASS = "settings-row--found";
const MARK_MS = 1_900;
const LOOK_EVERY_MS = 50;
const LOOK_TRIES = 40;
const PARENT_AFTER = 8;
const FRESH_MS = 4_000;

export function useFoundRow(found: FoundRow | null, category: SettingsCategory, panel: RefObject<HTMLElement | null>) {
  const s = useTranslation().settings;
  useEffect(() => {
    if (!found?.title || found.page !== category || Date.now() - found.at > FRESH_MS) return;
    const wanted = normalizeSearchText(found.title);
    const parents = parentTitles(s, found.page, found.title).map(normalizeSearchText);
    let tries = 0;
    let opened = 0;
    let timer: number | undefined;
    let marked: HTMLElement | undefined;
    const rowNamed = (title: string) =>
      [...(panel.current?.querySelectorAll<HTMLElement>(".settings-row") ?? [])].find(
        (candidate) => normalizeSearchText(candidate.querySelector(".settings-row__title")?.textContent ?? "") === title,
      );
    const look = () => {
      const row = rowNamed(wanted) ?? (tries >= PARENT_AFTER ? parents.map(rowNamed).find(Boolean) : undefined);
      if (!row) {
        if (++tries >= LOOK_TRIES) return;
        const tab = panel.current?.querySelectorAll<HTMLElement>("[data-search-tab]")[opened];
        if (tab) {
          opened += 1;
          tab.click();
        }
        timer = window.setTimeout(look, LOOK_EVERY_MS);
        return;
      }
      marked = row;
      for (let fold = row.closest("details"); fold; fold = fold.parentElement?.closest("details") ?? null) fold.open = true;
      row.classList.remove(FOUND_CLASS);
      void row.offsetWidth;
      row.classList.add(FOUND_CLASS);
      const box = panel.current;
      if (box && box.scrollHeight > box.clientHeight + 1) {
        const offset = row.getBoundingClientRect().top - box.getBoundingClientRect().top;
        box.scrollTo({ top: box.scrollTop + offset - (box.clientHeight - row.offsetHeight) / 2 });
      } else {
        row.scrollIntoView({ block: "center" });
      }
      timer = window.setTimeout(() => row.classList.remove(FOUND_CLASS), MARK_MS);
    };
    look();
    return () => {
      window.clearTimeout(timer);
      marked?.classList.remove(FOUND_CLASS);
    };
  }, [found, category, panel, s]);
}
