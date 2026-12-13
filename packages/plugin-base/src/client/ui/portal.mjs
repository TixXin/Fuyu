import { Fragment, createElement, useEffect, useLayoutEffect, useRef, useState } from "react";
import { SLOT_THEME, SLOT_THEME_SET } from "../../tokens.mjs";
import { classes } from "./names.mjs";

const GAP = 6;
const MARGIN = 8;
const OPAQUE = 0.85;
const REGION = "fuyu-ui-toast-region";
const PORTAL_ANCESTOR_CLASSES = [
  "island-light",
  "island-dark",
  "settings-stage",
  "plugin-window-stage",
  "plugin-try",
  "side-dock",
  "side-dock-root",
];
const CUSTOM_VAR_DECL = /(--[A-Za-z0-9_-]+)\s*:/g;
let renderPortal = null;

export function installPortal(createPortal) {
  renderPortal = typeof createPortal === "function" ? createPortal : null;
}

const FOCUSABLE = 'a[href], button:not([disabled]), input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])';

function solidFill(start) {
  for (let node = start; node && node.nodeType === 1; node = node.parentElement) {
    const match = /^rgba?\(([^)]+)\)$/.exec(getComputedStyle(node).backgroundColor);
    if (!match) continue;
    const [red, green, blue, alpha = 1] = match[1].split(/[\s,/]+/).filter(Boolean).map(Number);
    if (alpha >= OPAQUE) return `rgb(${red}, ${green}, ${blue})`;
  }
  return null;
}

function zoomOf(start) {
  for (let node = start; node && node.nodeType === 1; node = node.parentElement) {
    if (node.getClientRects().length > 0) return typeof node.currentCSSZoom === "number" ? node.currentCSSZoom : 1;
  }
  return 1;
}

function collectCustomVarNames(anchor, plugin) {
  const names = new Set();
  const slotRoot = anchor.closest(".plugin-slot");
  for (let node = anchor.parentElement; node && node.nodeType === 1; node = node.parentElement) {
    for (let i = 0; i < node.style.length; i += 1) {
      const prop = node.style[i];
      if (prop.startsWith("--") && !SLOT_THEME_SET.has(prop)) names.add(prop);
    }
    if (node === slotRoot) break;
  }
  const doc = anchor.ownerDocument;
  for (const styleEl of doc.querySelectorAll("style")) {
    const owner = styleEl.getAttribute("data-fuyu-plugin");
    if (owner !== null) {
      if (!plugin || owner !== plugin) continue;
    } else {
      const text = styleEl.textContent ?? "";
      if (plugin && !text.includes(plugin) && !text.includes(".plugin-slot")) continue;
      if (!plugin && !text.includes(".plugin-slot")) continue;
    }
    const text = styleEl.textContent ?? "";
    for (const match of text.matchAll(CUSTOM_VAR_DECL)) {
      const prop = match[1];
      if (!SLOT_THEME_SET.has(prop) && !prop.startsWith("--fuyu-ui-") && !prop.startsWith("--motion-")) names.add(prop);
    }
  }
  return names;
}

function readCustomProp(anchor, computed, name) {
  const direct = computed.getPropertyValue(name).trim();
  if (direct) return direct;
  const slotRoot = anchor.closest(".plugin-slot");
  for (let node = anchor.parentElement; node && node.nodeType === 1; node = node.parentElement) {
    const inline = node.style?.getPropertyValue?.(name)?.trim();
    if (inline) return inline;
    const inherited = getComputedStyle(node).getPropertyValue(name).trim();
    if (inherited) return inherited;
    if (node === slotRoot) break;
  }
  return "";
}

function themeOf(anchor, plugin) {
  const computed = getComputedStyle(anchor);
  const style = { colorScheme: computed.colorScheme || undefined };
  for (const name of SLOT_THEME) {
    const value = readCustomProp(anchor, computed, name);
    if (value) style[name] = value;
  }
  for (const name of collectCustomVarNames(anchor, plugin)) {
    const value = readCustomProp(anchor, computed, name);
    if (value) style[name] = value;
  }
  const fill = solidFill(anchor.parentElement);
  if (fill) style["--fuyu-ui-layer-fill"] = fill;
  const zoom = zoomOf(anchor.parentElement);
  if (zoom !== 1) style.zoom = String(zoom);
  return style;
}

function ancestorThemeOf(anchor, container) {
  const themeClasses = [];
  for (const name of PORTAL_ANCESTOR_CLASSES) {
    if (anchor.closest(`.${name}`) && !container.closest(`.${name}`)) themeClasses.push(name);
  }
  const anchorTheme = anchor.closest("[data-theme]")?.getAttribute("data-theme") ?? null;
  const containerTheme = container.closest("[data-theme]")?.getAttribute("data-theme") ?? null;
  const dataTheme = anchorTheme && anchorTheme !== containerTheme ? anchorTheme : null;
  return { themeClasses, dataTheme };
}

const sameTheme = (left, right) => Object.keys({ ...left, ...right }).every((key) => left[key] === right[key]);
const sameList = (left, right) => left.length === right.length && left.every((value, index) => value === right[index]);

function regionIn(container) {
  const found = [...container.children].find((child) => child.classList.contains(REGION));
  if (found) return found;
  const region = container.ownerDocument.createElement("div");
  region.className = REGION;
  container.append(region);
  return region;
}

export function FuyuPortal({ children, layer, className }) {
  const anchorRef = useRef(null);
  const [target, setTarget] = useState(null);
  const syncTarget = () => {
    const anchor = anchorRef.current;
    if (!anchor) return;
    const root = anchor.closest("[data-fuyu-overlay-root]") ?? anchor.ownerDocument.body;
    const container = layer === "toast" ? regionIn(root) : root;
    const slot = anchor.closest("[data-slot]")?.getAttribute("data-slot") ?? undefined;
    const plugin = anchor.closest(".plugin-slot[data-plugin]")?.getAttribute("data-plugin") ?? undefined;
    const style = themeOf(anchor, plugin);
    const { themeClasses, dataTheme } = ancestorThemeOf(anchor, container);
    setTarget((previous) => (
      previous
      && previous.container === container
      && previous.slot === slot
      && previous.plugin === plugin
      && previous.dataTheme === dataTheme
      && sameList(previous.themeClasses, themeClasses)
      && sameTheme(previous.style, style)
        ? previous
        : { container, slot, plugin, style, themeClasses, dataTheme }
    ));
  };
  useLayoutEffect(syncTarget);
  useEffect(() => {
    const anchor = anchorRef.current;
    if (!anchor || typeof MutationObserver !== "function") return undefined;
    const observer = new MutationObserver(() => syncTarget());
    for (let node = anchor.parentElement; node && node.nodeType === 1; node = node.parentElement) {
      observer.observe(node, { attributes: true, attributeFilter: ["class", "style", "data-theme"] });
    }
    return () => observer.disconnect();
  }, [layer]);
  useEffect(
    () => () => {
      const region = target?.container;
      if (region?.classList.contains(REGION) && region.childElementCount === 0) region.remove();
    },
    [target?.container],
  );
  const anchor = createElement("span", { ref: anchorRef, hidden: true, "data-fuyu-portal": "" });
  if (!target) return anchor;
  const host = createElement(
    "div",
    {
      className: classes("plugin-slot", "fuyu-ui-portal", layer === "toast" ? "fuyu-ui-portal--toast" : "fuyu-ui-portal--float", className),
      "data-slot": target.slot,
      "data-plugin": target.plugin,
      style: target.style,
    },
    children,
  );
  const content = target.themeClasses.length > 0 || target.dataTheme
    ? createElement(
        "div",
        {
          className: classes("fuyu-ui-portal-theme", ...target.themeClasses),
          "data-theme": target.dataTheme ?? undefined,
          style: { display: "contents" },
        },
        host,
      )
    : host;
  return createElement(Fragment, null, anchor, renderPortal ? renderPortal(content, target.container) : content);
}

export function focusablesIn(element) {
  return element ? [...element.querySelectorAll(FOCUSABLE)].filter((node) => !node.closest("[hidden], [inert]")) : [];
}

export function focusInto(element, last = false) {
  const list = focusablesIn(element);
  const next = last ? list[list.length - 1] : list[0];
  (next ?? element)?.focus({ preventScroll: true });
}

export function triggerControl(trigger) {
  return trigger?.querySelector(FOCUSABLE) ?? trigger?.firstElementChild ?? null;
}

export function useTriggerAria(triggerRef, { open, controls, haspopup }) {
  useLayoutEffect(() => {
    const control = triggerControl(triggerRef.current);
    if (!control) return;
    control.setAttribute("aria-haspopup", haspopup);
    control.setAttribute("aria-expanded", open ? "true" : "false");
    if (open) control.setAttribute("aria-controls", controls);
    else control.removeAttribute("aria-controls");
  });
}

export function useOutsidePress(open, refs, onDismiss) {
  const latest = useRef(onDismiss);
  latest.current = onDismiss;
  useEffect(() => {
    if (!open) return undefined;
    const doc = refs[0].current?.ownerDocument ?? document;
    const view = doc.defaultView ?? window;
    const inside = (node) => refs.some((ref) => ref.current?.contains(node));
    const down = (event) => inside(event.target) || latest.current("outside");
    const blur = () => latest.current("blur");
    doc.addEventListener("pointerdown", down, true);
    view.addEventListener("blur", blur);
    return () => {
      doc.removeEventListener("pointerdown", down, true);
      view.removeEventListener("blur", blur);
    };
  }, [open]);
}

function place(anchor, layer, placement) {
  const box = anchor.getBoundingClientRect();
  const view = layer.ownerDocument.defaultView;
  const zoom = typeof layer.currentCSSZoom === "number" && layer.currentCSSZoom > 0 ? layer.currentCSSZoom : 1;
  const [side, align = "center"] = placement.split("-");
  const width = layer.offsetWidth * zoom;
  const height = layer.scrollHeight * zoom;
  const below = view.innerHeight - box.bottom - GAP - MARGIN;
  const above = box.top - GAP - MARGIN;
  const up = side === "top" ? !(above < height && below > above) : below < height && above > below;
  const room = Math.max(0, Math.floor(up ? above : below));
  const shown = Math.min(height, room);
  const top = up ? box.top - GAP - shown : box.bottom + GAP;
  const start = align === "end" ? box.right - width : align === "start" ? box.left : box.left + box.width / 2 - width / 2;
  const left = Math.min(Math.max(MARGIN, start), Math.max(MARGIN, view.innerWidth - MARGIN - width));
  return { top: Math.round(top / zoom), left: Math.round(left / zoom), maxHeight: Math.floor(room / zoom), side: up ? "top" : "bottom" };
}

export function useAnchoredPosition(open, anchorRef, layer, placement) {
  const [position, setPosition] = useState(null);
  useLayoutEffect(() => {
    if (!open || !layer || !anchorRef.current) {
      setPosition(null);
      return undefined;
    }
    const update = () => {
      if (!anchorRef.current) return;
      const next = place(anchorRef.current, layer, placement);
      setPosition((previous) => (previous && Object.keys(next).every((key) => previous[key] === next[key]) ? previous : next));
    };
    update();
    const view = layer.ownerDocument.defaultView;
    const observer = typeof ResizeObserver === "function" ? new ResizeObserver(update) : null;
    observer?.observe(layer);
    observer?.observe(anchorRef.current);
    view.addEventListener("resize", update);
    view.addEventListener("scroll", update, true);
    return () => {
      observer?.disconnect();
      view.removeEventListener("resize", update);
      view.removeEventListener("scroll", update, true);
    };
  }, [open, layer, placement]);
  return position;
}

export function layerStyle(position) {
  if (!position) return { top: 0, left: 0, visibility: "hidden" };
  return { top: position.top, left: position.left, maxHeight: position.maxHeight };
}

export function useControlled(open, defaultOpen, onOpenChange) {
  const [inner, setInner] = useState(defaultOpen);
  const controlled = typeof open === "boolean";
  const value = controlled ? open : inner;
  const set = (next) => {
    if (next === value) return;
    if (!controlled) setInner(next);
    onOpenChange?.(next);
  };
  return [value, set];
}
