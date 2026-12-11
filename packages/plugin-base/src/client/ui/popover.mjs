import { Fragment, createElement, useCallback, useEffect, useId, useRef, useState } from "react";
import { classes } from "./names.mjs";
import { FuyuPortal, focusInto, focusablesIn, layerStyle, triggerControl, useAnchoredPosition, useControlled, useOutsidePress, useTriggerAria } from "./portal.mjs";

const PLACEMENTS = ["bottom-start", "bottom", "bottom-end", "top-start", "top", "top-end"];

export function placementOf(value) {
  return PLACEMENTS.includes(value) ? value : "bottom-start";
}

export function Popover({ trigger, children, open, defaultOpen = false, onOpenChange, placement, ariaLabel, className }) {
  const [isOpen, setOpen] = useControlled(open, defaultOpen, onOpenChange);
  const id = useId();
  const triggerRef = useRef(null);
  const layerRef = useRef(null);
  const [layer, setLayer] = useState(null);
  const position = useAnchoredPosition(isOpen, triggerRef, layer, placementOf(placement));
  useTriggerAria(triggerRef, { open: isOpen, controls: id, haspopup: "dialog" });
  useOutsidePress(isOpen, [triggerRef, layerRef], () => setOpen(false));
  const placed = Boolean(position);
  useEffect(() => {
    if (isOpen && layer && placed && !layer.contains(layer.ownerDocument.activeElement)) focusInto(layer);
  }, [isOpen, layer, placed]);
  const close = () => {
    setOpen(false);
    triggerControl(triggerRef.current)?.focus({ preventScroll: true });
  };
  const onKeyDown = (event) => {
    if (event.key === "Escape") {
      event.stopPropagation();
      close();
      return;
    }
    if (event.key !== "Tab") return;
    const list = focusablesIn(layer);
    const edge = event.shiftKey ? list[0] : list[list.length - 1];
    if (list.length === 0 || event.target === edge) {
      event.preventDefault();
      close();
    }
  };
  const attach = useCallback((node) => {
    layerRef.current = node;
    setLayer(node);
  }, []);
  return createElement(
    Fragment,
    null,
    createElement(
      "span",
      {
        ref: triggerRef,
        className: "fuyu-ui-trigger",
        onClick: () => setOpen(!isOpen),
        onKeyDown: (event) => {
          if (event.key === "Escape" && isOpen) {
            event.stopPropagation();
            setOpen(false);
          }
        },
      },
      trigger,
    ),
    isOpen
      ? createElement(
          FuyuPortal,
          null,
          createElement(
            "div",
            {
              ref: attach,
              id,
              role: "dialog",
              "aria-label": ariaLabel || undefined,
              tabIndex: -1,
              "data-side": position?.side,
              className: classes("fuyu-ui-layer", "fuyu-ui-popover", className),
              style: layerStyle(position),
              onKeyDown,
            },
            children,
          ),
        )
      : null,
  );
}
