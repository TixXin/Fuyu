const HEADER_SELECTOR = ".island__header";
const HEADER_CONTROL_SELECTOR =
  "button:not(.island__collapse-target), a, input, select, textarea, [role='button'], [role='menuitem'], [role='tab'], [aria-haspopup], [data-contextmenu]";

export type ContextMenuElement = {
  closest: (selector: string) => unknown;
};

export function contextMenuElement(target: EventTarget | null): ContextMenuElement | null {
  if (!target || typeof target !== "object") return null;
  if ("closest" in target && typeof target.closest === "function") {
    return target as ContextMenuElement;
  }
  if ("parentElement" in target && target.parentElement && typeof target.parentElement === "object") {
    const parent = target.parentElement;
    if ("closest" in parent && typeof parent.closest === "function") {
      return parent as ContextMenuElement;
    }
  }
  return null;
}

export function shouldOpenResizeContextMenu(target: EventTarget | null, defaultPrevented: boolean) {
  if (defaultPrevented) return false;
  const element = contextMenuElement(target);
  if (!element?.closest(HEADER_SELECTOR)) return false;
  return !element.closest(HEADER_CONTROL_SELECTOR);
}
