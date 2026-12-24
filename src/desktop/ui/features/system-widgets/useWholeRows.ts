import { useLayoutEffect, type RefObject } from "react";

function fitWholeRows(root: HTMLElement, list: HTMLElement) {
  const rows = [...list.children].filter((row): row is HTMLElement => row instanceof HTMLElement);
  if (rows.length === 0) return;
  const others = [...root.children].filter((child): child is HTMLElement => child instanceof HTMLElement && child !== list);
  const gap = parseFloat(getComputedStyle(root).rowGap) || 0;
  const room = root.clientHeight - others.reduce((used, child) => used + child.offsetHeight + gap, 0);
  const top = rows[0].offsetTop;
  const bottoms = rows.map((row) => row.offsetTop + row.offsetHeight - top);
  const fitting = bottoms.filter((bottom) => bottom <= room + 0.5);
  list.style.maxHeight = fitting.length === rows.length ? "" : `${fitting[fitting.length - 1] ?? 0}px`;
}

export function useWholeRows(root: RefObject<HTMLElement | null>, list: RefObject<HTMLElement | null>) {
  useLayoutEffect(() => {
    if (root.current && list.current) fitWholeRows(root.current, list.current);
  });
  useLayoutEffect(() => {
    const element = root.current;
    if (!element) return;
    const observer = new ResizeObserver(() => {
      if (list.current) fitWholeRows(element, list.current);
    });
    observer.observe(element);
    return () => observer.disconnect();
  }, [root, list]);
}
