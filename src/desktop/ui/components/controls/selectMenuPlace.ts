const EDGE = 8;
const MENU_GAP = 6;

type Box = { left: number; right: number; top: number; bottom: number };

export function selectMenuPlace(menu: { left: number; right: number; height: number }, trigger: Box, area: Box) {
  const overLeft = area.left + EDGE - menu.left;
  const overRight = menu.right - (area.right - EDGE);
  const shift = menu.left < area.left ? overLeft : menu.right > area.right ? -Math.min(overRight, menu.left - area.left - EDGE) : 0;
  const below = trigger.bottom + MENU_GAP + menu.height;
  const above = trigger.top - MENU_GAP - menu.height;
  return { shift, up: below > area.bottom && above >= area.top };
}

export function visibleArea(element: HTMLElement): Box {
  const area = { left: 0, right: window.innerWidth, top: 0, bottom: window.innerHeight };
  for (let parent = element.parentElement; parent && parent !== document.body; parent = parent.parentElement) {
    const { overflowX, overflowY } = getComputedStyle(parent);
    if (overflowX === "visible" && overflowY === "visible") continue;
    const box = parent.getBoundingClientRect();
    if (overflowX !== "visible") {
      area.left = Math.max(area.left, box.left);
      area.right = Math.min(area.right, box.right);
    }
    if (overflowY !== "visible") {
      area.top = Math.max(area.top, box.top);
      area.bottom = Math.min(area.bottom, box.bottom);
    }
  }
  return area;
}

export function placeSelectMenu(menu: HTMLElement, trigger: HTMLElement) {
  const box = menu.getBoundingClientRect();
  const { shift, up } = selectMenuPlace(box, trigger.getBoundingClientRect(), visibleArea(menu));
  const zoom = menu.offsetWidth > 0 ? box.width / menu.offsetWidth : 1;
  if (Math.abs(shift) >= 1) menu.style.translate = `${shift / (zoom || 1)}px 0`;
  if (up) menu.dataset.side = "up";
}
