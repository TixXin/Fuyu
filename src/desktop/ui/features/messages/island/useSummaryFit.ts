import { useLayoutEffect, useState, useSyncExternalStore, type RefObject } from "react";
import { BAR_HEIGHT, fitGrow, INITIAL_FIT, stepFit, summaryGrow, type FitMeasure } from "./summaryFit.ts";

const TEXT = ".island-message-preview__sender, .island-message-preview__body";
const SCROLLER = ".island-message-preview__text, .island-message-preview__body";
const WRAP_CLASS = "island-message-preview--wrap";
const RECHECK_MS = 160;

function readMeasure(row: HTMLElement): FitMeasure {
  let deficit = 0;
  row.querySelectorAll<HTMLElement>(TEXT).forEach((element) => {
    deficit += Math.max(0, element.scrollWidth - element.clientWidth);
  });
  const scroller = row.querySelector<HTMLElement>(SCROLLER);
  const collapsed = row.closest<HTMLElement>(".island__collapsed");
  const bar = collapsed?.clientHeight || Number.parseFloat(getComputedStyle(row).getPropertyValue("--collapsed-island-height")) || BAR_HEIGHT;
  const rowStyle = getComputedStyle(row);
  const padY = (Number.parseFloat(rowStyle.paddingTop) || 0) + (Number.parseFloat(rowStyle.paddingBottom) || 0);
  const chrome = Math.max(0, bar - Math.max(0, row.clientHeight - padY));
  return {
    deficit,
    available: row.clientWidth,
    chrome,
    content: scroller ? scroller.scrollHeight : 0,
  };
}

type FitFlags = { key: string; wrap: boolean; scroll: boolean };

export function useSummaryFit(rowRef: RefObject<HTMLElement | null>, key: string | null, active: boolean) {
  const [flags, setFlags] = useState<FitFlags | null>(null);
  if ((!active || key === null) && flags !== null) setFlags(null);

  useLayoutEffect(() => {
    const row = rowRef.current;
    if (!active || key === null || !row) return;
    let state = INITIAL_FIT;
    let timer = 0;
    let frame = 0;
    let cancelled = false;
    const measure = () => {
      if (cancelled || row.getClientRects().length === 0) return;
      if (state.wrap ? !row.classList.contains(WRAP_CLASS) : row.classList.contains(WRAP_CLASS)) return;
      const next = stepFit(state, readMeasure(row));
      if (next === state) return;
      const changed = next.wrap !== state.wrap || next.scroll !== state.scroll;
      state = next;
      if (changed) {
        setFlags({ key, wrap: state.wrap, scroll: state.scroll });
        window.cancelAnimationFrame(frame);
        frame = window.requestAnimationFrame(measure);
      }
      summaryGrow.set(fitGrow(state));
      window.clearTimeout(timer);
      timer = window.setTimeout(measure, RECHECK_MS);
    };
    measure();
    void document.fonts?.ready.then(() => {
      if (!cancelled) measure();
    });
    const observer = typeof ResizeObserver === "undefined" ? null : new ResizeObserver(measure);
    observer?.observe(row);
    row.querySelectorAll<HTMLElement>(SCROLLER).forEach((element) => observer?.observe(element));
    return () => {
      cancelled = true;
      observer?.disconnect();
      window.cancelAnimationFrame(frame);
      window.clearTimeout(timer);
      summaryGrow.set(null);
    };
  }, [rowRef, key, active]);

  const matched = active && key !== null && flags?.key === key;
  return { wrap: matched && flags.wrap, scroll: matched && flags.scroll };
}

export function useSummaryGrow() {
  return useSyncExternalStore(summaryGrow.subscribe, summaryGrow.get, summaryGrow.get);
}
