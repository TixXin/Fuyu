import { Fragment, createElement, useCallback, useEffect, useId, useRef, useState } from "react";
import { classes } from "./names.mjs";
import { placementOf } from "./popover.mjs";
import { FuyuPortal, layerStyle, triggerControl, useAnchoredPosition, useOutsidePress, useTriggerAria } from "./portal.mjs";

const ROLES = { checkbox: "menuitemcheckbox", radio: "menuitemradio" };
const CHECK = "M3.5 8.5l3 3 6-7";

function itemsOf(layer) {
  return layer ? [...layer.querySelectorAll('[data-fuyu-menu-item]:not([disabled])')] : [];
}

function textOf(item) {
  return typeof item.label === "string" ? item.label : typeof item.ariaLabel === "string" ? item.ariaLabel : "";
}

function check() {
  return createElement("svg", { viewBox: "0 0 16 16", width: 14, height: 14, fill: "none", stroke: "currentColor", strokeWidth: 1.8, strokeLinecap: "round", strokeLinejoin: "round" }, createElement("path", { d: CHECK }));
}

function MenuItem({ item, onPick }) {
  const role = ROLES[item.kind] ?? "menuitem";
  const checkable = role !== "menuitem";
  return createElement(
    "button",
    {
      type: "button",
      role,
      tabIndex: -1,
      disabled: Boolean(item.disabled),
      "aria-checked": checkable ? (item.checked ? "true" : "false") : undefined,
      "aria-label": item.ariaLabel || undefined,
      "data-fuyu-menu-item": "",
      "data-text": textOf(item).toLocaleLowerCase(),
      className: classes("fuyu-ui-menu__item", item.danger && "fuyu-ui-menu__item--danger"),
      onClick: () => onPick(item),
    },
    checkable ? createElement("span", { className: "fuyu-ui-menu__check", "aria-hidden": "true" }, item.checked ? check() : null) : null,
    item.icon ? createElement("span", { className: "fuyu-ui-menu__icon", "aria-hidden": "true" }, item.icon) : null,
    createElement("span", { className: "fuyu-ui-menu__label" }, item.label),
    item.hint ? createElement("span", { className: "fuyu-ui-menu__hint" }, item.hint) : null,
  );
}

function entry(item, index, onPick) {
  if (item.type === "separator") return createElement("div", { key: `separator-${index}`, role: "separator", className: "fuyu-ui-menu__separator" });
  if (item.type === "label") return createElement("div", { key: `label-${index}`, role: "presentation", className: "fuyu-ui-menu__group" }, item.label);
  return createElement(MenuItem, { key: item.id ?? index, item, onPick });
}

export function Menu({ trigger, items = [], onSelect, placement, ariaLabel, className }) {
  const [open, setOpen] = useState(false);
  const [from, setFrom] = useState("first");
  const id = useId();
  const triggerRef = useRef(null);
  const layerRef = useRef(null);
  const [layer, setLayer] = useState(null);
  const attach = useCallback((node) => {
    layerRef.current = node;
    setLayer(node);
  }, []);
  const position = useAnchoredPosition(open, triggerRef, layer, placementOf(placement));
  useTriggerAria(triggerRef, { open, controls: id, haspopup: "menu" });
  useOutsidePress(open, [triggerRef, layerRef], () => setOpen(false));
  const placed = Boolean(position);
  useEffect(() => {
    if (!open || !layer || !placed) return;
    const list = itemsOf(layer);
    const checked = list.find((node) => node.getAttribute("aria-checked") === "true");
    (from === "last" ? list[list.length - 1] : checked ?? list[0])?.focus({ preventScroll: true });
  }, [open, layer, from, placed]);
  const show = (start) => {
    setFrom(start);
    setOpen(true);
  };
  const close = () => {
    setOpen(false);
    triggerControl(triggerRef.current)?.focus({ preventScroll: true });
  };
  const pick = (item) => {
    close();
    onSelect?.(item.id, item);
  };
  const onKeyDown = (event) => {
    const list = itemsOf(layer);
    const at = list.indexOf(event.target);
    let next = null;
    if (event.key === "ArrowDown") next = list[(at + 1) % list.length];
    else if (event.key === "ArrowUp") next = list[(at - 1 + list.length) % list.length];
    else if (event.key === "Home") next = list[0];
    else if (event.key === "End") next = list[list.length - 1];
    else if (event.key === "Escape" || event.key === "Tab") {
      event.preventDefault();
      event.stopPropagation();
      close();
      return;
    } else if (event.key.length === 1 && /\S/.test(event.key)) {
      const key = event.key.toLocaleLowerCase();
      const order = [...list.slice(at + 1), ...list.slice(0, at + 1)];
      next = order.find((node) => node.dataset.text?.startsWith(key)) ?? null;
    }
    if (!next) return;
    event.preventDefault();
    next.focus({ preventScroll: true });
  };
  return createElement(
    Fragment,
    null,
    createElement(
      "span",
      {
        ref: triggerRef,
        className: "fuyu-ui-trigger",
        onClick: () => (open ? setOpen(false) : show("first")),
        onKeyDown: (event) => {
          if (event.key === "ArrowDown" || event.key === "ArrowUp") {
            event.preventDefault();
            show(event.key === "ArrowUp" ? "last" : "first");
          }
        },
      },
      trigger,
    ),
    open
      ? createElement(
          FuyuPortal,
          null,
          createElement(
            "div",
            {
              ref: attach,
              id,
              role: "menu",
              "aria-label": ariaLabel || undefined,
              "aria-orientation": "vertical",
              "data-side": position?.side,
              className: classes("fuyu-ui-layer", "fuyu-ui-menu", className),
              style: layerStyle(position),
              onKeyDown,
            },
            items.map((item, index) => entry(item, index, pick)),
          ),
        )
      : null,
  );
}
