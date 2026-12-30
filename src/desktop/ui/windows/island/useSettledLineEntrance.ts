import { useLayoutEffect, type RefObject } from "react";

const LINES = ".island__active-task, .island__agent-session, .island-meeting";
const SETTLED = "data-line-settled";
const RECENT_SETTLED_MS = 2000;
const RECENT_LIMIT = 8;
const visited = new WeakSet<Element>();
const recent = new Map<string, number>();
let last: string | null = null;

function identity(line: Element) {
  const text = (line.textContent ?? "").trim();
  return text ? `${line.className}\n${text}` : "";
}

function remember(shown: string, now: number) {
  recent.delete(shown);
  recent.set(shown, now);
  while (recent.size > RECENT_LIMIT) {
    const oldest = recent.keys().next().value;
    if (oldest === undefined) break;
    recent.delete(oldest);
  }
}

function prune(now: number) {
  for (const [key, at] of recent) {
    if (now - at > RECENT_SETTLED_MS) recent.delete(key);
  }
}

function enter(line: Element) {
  if (visited.has(line)) return;
  visited.add(line);
  const shown = identity(line);
  if (!shown) {
    line.setAttribute(SETTLED, "");
    return;
  }
  const now = performance.now();
  prune(now);
  if (shown === last || recent.has(shown)) {
    line.setAttribute(SETTLED, "");
  }
  last = shown;
  remember(shown, now);
}

function visit(node: Node) {
  if (!(node instanceof Element)) return;
  if (node.matches(LINES)) enter(node);
  for (const line of node.querySelectorAll(LINES)) enter(line);
}

function retext(node: Node) {
  const line = (node instanceof Element ? node : node.parentElement)?.closest(LINES);
  if (!line || !visited.has(line)) return;
  const shown = identity(line);
  if (!shown) return;
  last = shown;
  remember(shown, performance.now());
}

export function useSettledLineEntrance(barRef: RefObject<HTMLElement | null>) {
  useLayoutEffect(() => {
    const bar = barRef.current;
    if (!bar || typeof MutationObserver === "undefined") return;
    visit(bar);
    const observer = new MutationObserver((records) => {
      for (const record of records) {
        if (record.type === "characterData") retext(record.target);
        else {
          for (const node of record.addedNodes) visit(node);
          if (record.target !== bar) retext(record.target);
        }
      }
    });
    observer.observe(bar, { childList: true, subtree: true, characterData: true });
    return () => observer.disconnect();
  }, [barRef]);
}
