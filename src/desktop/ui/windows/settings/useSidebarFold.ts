import { useLayoutEffect, type RefObject } from "react";
import type { SettingsGroup } from "./categories";
import { foldToFit } from "./sidebarFold.ts";

const FOLD_ORDER: readonly SettingsGroup[] = ["extensions", "agents", "features"];

export function useSidebarFold(list: RefObject<HTMLDivElement | null>, layout: string, active: boolean, fold: (groups: SettingsGroup[]) => void) {
  useLayoutEffect(() => {
    const element = list.current;
    if (!active || !element || element.clientHeight === 0) return;
    const groups = [...element.querySelectorAll<HTMLElement>(".settings-sidebar__group")].map((section) => {
      const folder = section.querySelector<HTMLElement>(".settings-sidebar__folder");
      return {
        name: (folder?.dataset.group ?? "") as SettingsGroup,
        open: folder?.getAttribute("aria-expanded") === "true",
        height: section.querySelector<HTMLElement>(".settings-sidebar__children")?.offsetHeight ?? 0,
        holdsActive: folder?.classList.contains("settings-sidebar__folder--holds-active") ?? true,
      };
    });
    const picked = foldToFit(groups, element.scrollHeight - element.clientHeight, FOLD_ORDER);
    if (picked.length > 0) fold(picked);
  }, [list, layout, active, fold]);
}
