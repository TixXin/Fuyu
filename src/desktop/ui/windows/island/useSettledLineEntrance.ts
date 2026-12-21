import { useLayoutEffect, type RefObject } from "react";

const LINES = ".island__active-task, .island__agent-session";
const SETTLED = "data-line-settled";
const visited = new WeakSet<Element>();
let last: string | null = null;

function identity(line: Element) {
  return `${line.className}\n${line.textContent ?? ""}`;
}

function enter(line: Element) {
  if (visited.has(line)) return;
  visited.add(line);
  const shown = identity(line);
  if (shown === last) line.setAttribute(SETTLED, "");
  else last = shown;
}

function visit(node: Node) {
  if (!(node instanceof Element)) return;
  if (node.matches(LINES)) enter(node);
  for (const line of node.querySelectorAll(LINES)) enter(line);
}

function retext(node: Node) {
  const line = (node instanceof Element ? node : node.parentElement)?.closest(LINES);
  if (line && visited.has(line)) last = identity(line);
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
