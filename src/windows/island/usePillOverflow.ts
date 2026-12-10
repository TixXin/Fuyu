import { useLayoutEffect, useRef, useState, type RefObject } from "react";
import { collapsedFit } from "./collapsedFitStore";
import { fitPill, fitTriPill, pillWidestWidth } from "./collapsedOverflow";
import { BAR_UNIT, boxWidth, createUnitWidthTracker, flexBoxes, isMoreChip, isOpenButton, measureBarUnits, MORE_CHIP_WIDTH, px, seedUnitWidths, useOverflowHold, type CollapsedOverflowState, type OverflowUnit, type UnitWidthTracker } from "./useCollapsedOverflow";

export const PILL_TEXT_FLOOR = 160;

const PILL_HOLD_ID = "overflow:hold:pill";
const NONE: CollapsedOverflowState = { fitting: false, shelved: new Set(), moved: new Set(), chip: null, wing: null };

function inFlow(element: Element) {
  if (element.getClientRects().length === 0) return false;
  const position = getComputedStyle(element).position;
  return position !== "absolute" && position !== "fixed";
}

const SKIP_CONTENT = ".island__center-slot";
const ATOMIC = "svg, img, canvas, video";

function contentSpan(element: Element, scale: number): { left: number; right: number } {
  if (element.matches(SKIP_CONTENT) || element.getClientRects().length === 0) return { left: Infinity, right: -Infinity };
  const box = element.getBoundingClientRect();
  if (element.matches(ATOMIC)) return { left: box.left / scale, right: box.right / scale };
  let left = Infinity;
  let right = -Infinity;
  let text = false;
  for (const child of element.childNodes) {
    if (child instanceof Element) {
      const span = contentSpan(child, scale);
      left = Math.min(left, span.left);
      right = Math.max(right, span.right);
    } else if (child.nodeType === Node.TEXT_NODE && child.textContent?.trim()) {
      text = true;
      const range = document.createRange();
      range.selectNodeContents(child);
      const rect = range.getBoundingClientRect();
      left = Math.min(left, rect.left / scale);
      right = Math.max(right, rect.right / scale);
    }
  }
  if (text && element.scrollWidth > element.clientWidth + 1) {
    left = Math.min(left, box.left / scale);
    right = Math.max(right, box.left / scale + element.scrollWidth);
  }
  if (right === -Infinity && element.childElementCount === 0 && box.width > 0) {
    left = box.left / scale;
    right = box.right / scale;
  }
  return { left, right };
}

function contentWidth(open: HTMLElement, pad: number) {
  const scale = open.offsetWidth > 0 ? open.getBoundingClientRect().width / open.offsetWidth : 1;
  const safe = scale > 0.01 ? scale : 1;
  const start = open.getBoundingClientRect().left / safe + pad;
  const centered = open.querySelector(".island__lyric--center") !== null;
  let left = Infinity;
  let right = -Infinity;
  for (const child of open.children) {
    const span = contentSpan(child, safe);
    left = Math.min(left, span.left);
    right = Math.max(right, span.right);
  }
  if (right === -Infinity) return 0;
  return Math.max(0, Math.ceil(right - (centered ? Math.max(start, left) : start)));
}

function measureBar(bar: HTMLElement, cap: number | undefined, hasSubstantiveCenter: boolean) {
  const style = getComputedStyle(bar);
  const gap = px(style.columnGap);
  const padLeft = px(style.paddingLeft);
  const padRight = px(style.paddingRight);
  const centerSlot = bar.querySelector<HTMLElement>(":scope > .island__center-slot");
  const children = [...bar.children].filter((child) => child !== centerSlot && (child.hasAttribute(BAR_UNIT) || inFlow(child)));
  const open = children.find(isOpenButton);
  const openIndex = open ? children.indexOf(open) : -1;
  const openStyle = open ? getComputedStyle(open) : null;
  const openPad = openStyle ? px(openStyle.paddingLeft) + px(openStyle.paddingRight) : 0;
  const text = open instanceof HTMLElement && open.textContent?.trim() ? Math.min(PILL_TEXT_FLOOR, contentWidth(open, openStyle ? px(openStyle.paddingLeft) : 0)) : 0;
  const base = padLeft + padRight + openPad + text;
  const cost = (boxes: readonly Element[]) => boxes.reduce((total, box) => {
    const width = boxWidth(box);
    return width > 0 ? total + width + gap : total;
  }, 0);
  const rest = children.filter((child) => !isOpenButton(child));
  const chips = rest.filter(isMoreChip);
  const chipWidth = chips.reduce((max, chip) => Math.max(max, boxWidth(chip)), MORE_CHIP_WIDTH);
  const leftFixed = openIndex >= 0
    ? padLeft + cost(flexBoxes(children.slice(0, openIndex).filter((child) => !child.hasAttribute(BAR_UNIT) && !isMoreChip(child))))
    : padLeft;
  const rightFixed = openIndex >= 0
    ? padRight + cost(flexBoxes(children.slice(openIndex + 1).filter((child) => !child.hasAttribute(BAR_UNIT) && !isMoreChip(child))))
    : padRight;
  const centerWidth = centerSlot ? boxWidth(centerSlot) : 0;
  const leftUsed = openIndex >= 0 ? padLeft + cost(flexBoxes(children.slice(0, openIndex))) : padLeft;
  const rightUsed = openIndex >= 0
    ? padRight + cost(flexBoxes(children.slice(openIndex + 1))) + chips.reduce((total, chip) => total + Math.max(MORE_CHIP_WIDTH, boxWidth(chip)) + gap, 0)
    : padRight;
  const need = centerWidth > 0 && text === 0 && hasSubstantiveCenter
    ? centerWidth + 2 * Math.max(leftUsed, rightUsed)
    : base + cost(flexBoxes(rest)) + chips.reduce((total, chip) => total + Math.max(MORE_CHIP_WIDTH, boxWidth(chip)) + gap, 0);
  return {
    gap,
    centerSlot,
    width: bar.clientWidth,
    widest: pillWidestWidth(bar.clientWidth, bar.offsetWidth, cap),
    chipWidth,
    fixedLeft: leftFixed,
    fixedRight: rightFixed,
    need,
    reserved: base + cost(flexBoxes(rest.filter((child) => !child.hasAttribute(BAR_UNIT) && !isMoreChip(child)))),
  };
}

export type PillZones = {
  left: readonly OverflowUnit[];
  center: readonly OverflowUnit[];
  right: readonly OverflowUnit[];
};

export type PillUnitsInput = readonly OverflowUnit[] | PillZones;

function toPillZones(input: PillUnitsInput): PillZones {
  return Array.isArray(input) ? { left: [], center: [], right: input } : (input as PillZones);
}

const sameSet = (a: ReadonlySet<string>, b: ReadonlySet<string>) => a.size === b.size && [...a].every((id) => b.has(id));

export function usePillOverflow(enabled: boolean, active: boolean, unitsInput: PillUnitsInput, barRef: RefObject<HTMLElement | null>, { auto, keepChip, hasText = false, cap }: { auto: boolean; keepChip: boolean; hasText?: boolean; cap?: number }): CollapsedOverflowState {
  const zones = toPillZones(unitsInput);
  const [state, setState] = useState(NONE);
  const widthsRef = useRef(new Map<string, number>());
  const trackerRef = useRef<UnitWidthTracker | null>(null);
  if (trackerRef.current === null) trackerRef.current = createUnitWidthTracker();
  const zonesRef = useRef(zones);
  const stateRef = useRef(state);
  useLayoutEffect(() => {
    zonesRef.current = zones;
    stateRef.current = state;
  });
  const signature = [zones.left, zones.center, zones.right].map((group) => group.map((unit) => unit.key).join(",")).join("|");

  useLayoutEffect(() => {
    if (active) return;
    widthsRef.current.clear();
    setState((current) => (current === NONE ? current : NONE));
  }, [active]);

  useLayoutEffect(() => {
    if (!enabled) {
      setState((current) => (current === NONE ? current : NONE));
      return;
    }
    const bar = barRef.current;
    if (!active || !bar) return;
    const tracker = trackerRef.current!;
    let retryTimer: number | undefined;

    const evaluate = () => {
      window.clearTimeout(retryTimer);
      retryTimer = undefined;
      if (bar.clientWidth === 0) return;
      const current = stateRef.current;
      const groups = zonesRef.current;
      const hasSubstantiveCenter = groups.center.some((unit) => !unit.ids.every((id) => id === "center"));
      const measured = measureBar(bar, cap, hasSubstantiveCenter);
      const list = [...groups.left, ...groups.center, ...groups.right];
      const widths = widthsRef.current;
      const known = new Set(list.map((unit) => unit.key));
      for (const key of [...widths.keys()]) if (!known.has(key)) widths.delete(key);
      if (!current.fitting) {
        if (!auto || measured.need <= measured.widest + 1) return;
        seedUnitWidths(bar, list, widths, measured.gap);
      }
      const { retryIn } = measureBarUnits([{ root: bar, gap: measured.gap }], widths, tracker);
      if (retryIn !== null) retryTimer = window.setTimeout(evaluate, Math.ceil(retryIn) + 1);
      const room = current.fitting && collapsedFit.isHeld() ? measured.width : measured.widest;
      const shelved = new Set<string>();
      if (hasSubstantiveCenter && !hasText) {
        const sizes = {
          left: groups.left.map((unit) => widths.get(unit.key) ?? 0),
          center: groups.center.map((unit) => widths.get(unit.key) ?? 0),
          right: groups.right.map((unit) => widths.get(unit.key) ?? 0),
        };
        const checkRoom = (capacity: number) => fitTriPill({
          ...sizes,
          fixedLeft: measured.fixedLeft,
          fixedRight: measured.fixedRight,
          capacity,
          gap: measured.gap,
          chipWidth: measured.chipWidth,
          auto,
          forceChip: keepChip,
        });
        const first = checkRoom(measured.widest);
        if (!current.fitting && !first.left.includes(true) && !first.center.includes(true) && !first.right.includes(true)) return;
        const fit = room === measured.widest ? first : checkRoom(room);
        (["left", "center", "right"] as const).forEach((side) => {
          fit[side].forEach((away, index) => {
            if (away) for (const id of groups[side][index].ids) shelved.add(id);
          });
        });
      } else {
        const linear = [...groups.left, ...groups.right];
        const unitWidths = linear.map((unit) => widths.get(unit.key) ?? 0);
        if (!current.fitting && !fitPill(unitWidths, measured.widest - measured.reserved + 1, measured.gap, measured.chipWidth, { auto, forceChip: keepChip }).away.includes(true)) {
          return;
        }
        const fit = fitPill(unitWidths, room - measured.reserved, measured.gap, measured.chipWidth, { auto, forceChip: keepChip });
        fit.away.forEach((away, index) => {
          if (away) for (const id of linear[index].ids) shelved.add(id);
        });
      }
      const next: CollapsedOverflowState = shelved.size > 0 ? { fitting: true, shelved, moved: NONE.moved, chip: "right", wing: null } : NONE;
      if (next.fitting !== current.fitting || next.chip !== current.chip || !sameSet(next.shelved, current.shelved)) setState(next);
    };

    evaluate();
    if (typeof ResizeObserver === "undefined") return () => window.clearTimeout(retryTimer);
    const observer = new ResizeObserver(evaluate);
    observer.observe(bar);
    for (const node of bar.querySelectorAll(`:scope > *, [${BAR_UNIT}] > *, .island__collapsed-fit-inner`)) observer.observe(node);
    return () => {
      window.clearTimeout(retryTimer);
      observer.disconnect();
    };
  }, [enabled, active, signature, state, barRef, auto, keepChip, hasText, cap]);

  useOverflowHold(state.fitting, PILL_HOLD_ID);
  return state;
}
