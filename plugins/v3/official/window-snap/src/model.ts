import type { ManagedRect, ManagedWindow, ManagedWindowList, SnapLayout } from "@fuyu/plugin-services";

export const LAYOUTS: readonly SnapLayout[] = [
  "left-half",
  "right-half",
  "top-half",
  "bottom-half",
  "top-left",
  "top-right",
  "bottom-left",
  "bottom-right",
  "maximize",
  "center",
];

export type DisplayMove = "next-display" | "previous-display";
export type SnapCommand = SnapLayout | DisplayMove;

export const COMMANDS: readonly SnapCommand[] = [...LAYOUTS, "next-display", "previous-display"];

export const KEYBINDINGS: Record<SnapCommand, string> = {
  "left-half": "Ctrl+Alt+Left",
  "right-half": "Ctrl+Alt+Right",
  "top-half": "Ctrl+Alt+Up",
  "bottom-half": "Ctrl+Alt+Down",
  "top-left": "Ctrl+Alt+U",
  "top-right": "Ctrl+Alt+I",
  "bottom-left": "Ctrl+Alt+J",
  "bottom-right": "Ctrl+Alt+M",
  maximize: "Ctrl+Alt+Enter",
  center: "Ctrl+Alt+C",
  "next-display": "Ctrl+Alt+Shift+Right",
  "previous-display": "Ctrl+Alt+Shift+Left",
};

const TOLERANCE = 2;

export type SnapPlan = { id: string; layout: SnapLayout; display: "current" | "next" | "previous" };

const rect = (x: number, y: number, width: number, height: number): ManagedRect => ({ x, y, width, height });

export function snapRect(work: ManagedRect, layout: SnapLayout, current: ManagedRect): ManagedRect {
  const halfWidth = Math.floor(work.width / 2);
  const halfHeight = Math.floor(work.height / 2);
  const left = rect(work.x, work.y, halfWidth, work.height);
  const right = rect(work.x + halfWidth, work.y, work.width - halfWidth, work.height);
  const top = { y: work.y, height: halfHeight };
  const bottom = { y: work.y + halfHeight, height: work.height - halfHeight };
  switch (layout) {
    case "left-half":
      return left;
    case "right-half":
      return right;
    case "top-half":
      return rect(work.x, top.y, work.width, top.height);
    case "bottom-half":
      return rect(work.x, bottom.y, work.width, bottom.height);
    case "top-left":
      return rect(left.x, top.y, left.width, top.height);
    case "top-right":
      return rect(right.x, top.y, right.width, top.height);
    case "bottom-left":
      return rect(left.x, bottom.y, left.width, bottom.height);
    case "bottom-right":
      return rect(right.x, bottom.y, right.width, bottom.height);
    case "maximize":
      return { ...work };
    case "center": {
      const width = Math.round(Math.max(1, Math.min(current.width, work.width)));
      const height = Math.round(Math.max(1, Math.min(current.height, work.height)));
      return rect(Math.round(work.x + (work.width - width) / 2), Math.round(work.y + (work.height - height) / 2), width, height);
    }
  }
}

const same = (a: ManagedRect, b: ManagedRect) =>
  Math.abs(a.x - b.x) <= TOLERANCE && Math.abs(a.y - b.y) <= TOLERANCE && Math.abs(a.width - b.width) <= TOLERANCE && Math.abs(a.height - b.height) <= TOLERANCE;

export function detectLayout(window: ManagedWindow, work: ManagedRect): SnapLayout | null {
  if (window.maximized) return "maximize";
  return LAYOUTS.filter((layout) => layout !== "center").find((layout) => same(snapRect(work, layout, window.rect), window.rect)) ?? null;
}

export function frontWindow(list: ManagedWindowList): ManagedWindow | null {
  return list.windows.find((window) => window.focused && !window.minimized) ?? null;
}

export function planSnap(list: ManagedWindowList, command: SnapCommand): SnapPlan | "no-window" | "one-display" {
  const window = frontWindow(list);
  if (!window) return "no-window";
  if (command !== "next-display" && command !== "previous-display") return { id: window.id, layout: command, display: "current" };
  if (list.displays.length < 2) return "one-display";
  const work = list.displays.find((display) => display.id === window.display)?.workArea;
  const layout = (work && detectLayout(window, work)) || "center";
  return { id: window.id, layout, display: command === "next-display" ? "next" : "previous" };
}
