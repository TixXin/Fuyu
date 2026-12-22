export const FRESH_PANEL_CLICK_MS = 350;

export function pressedAsPanelOpened(shownAt: number | null, pressedAt: number | null, guardMs = FRESH_PANEL_CLICK_MS): boolean {
  if (shownAt === null || pressedAt === null) return false;
  const since = pressedAt - shownAt;
  return since >= 0 && since < guardMs;
}

export function panelShownSince(panel: Element | null, now: () => number, onShown: (at: number) => void): () => void {
  if (!panel || typeof MutationObserver === "undefined") return () => {};
  const observer = new MutationObserver(() => {
    if (panel.getAttribute("aria-hidden") === "false") onShown(now());
  });
  observer.observe(panel, { attributes: true, attributeFilter: ["aria-hidden"] });
  if (panel.getAttribute("aria-hidden") === "false") onShown(now());
  return () => observer.disconnect();
}
