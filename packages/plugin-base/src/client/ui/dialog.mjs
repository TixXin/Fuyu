import { createElement, useEffect, useId, useRef, useState } from "react";
import { classes, pick } from "./names.mjs";
import { FuyuPortal, focusInto, focusablesIn } from "./portal.mjs";

export function Dialog({ open, onClose, title, description, children, actions, ariaLabel, dismissible = true, size, className }) {
  const id = useId();
  const panelRef = useRef(null);
  const [panel, setPanel] = useState(null);
  const attach = useRef((node) => {
    panelRef.current = node;
    setPanel(node);
  }).current;
  const latest = useRef(onClose);
  latest.current = onClose;
  useEffect(() => {
    if (!panel) return undefined;
    const previous = panel.ownerDocument.activeElement;
    const preferred = panel.querySelector("[autofocus], [data-autofocus]");
    if (preferred) preferred.focus({ preventScroll: true });
    else focusInto(panel);
    return () => {
      if (previous && typeof previous.focus === "function" && previous.isConnected) previous.focus({ preventScroll: true });
    };
  }, [panel]);
  if (!open) return null;
  const dismiss = () => dismissible && latest.current?.();
  const onKeyDown = (event) => {
    if (event.key === "Escape") {
      event.stopPropagation();
      dismiss();
      return;
    }
    if (event.key !== "Tab") return;
    const list = focusablesIn(panelRef.current);
    if (list.length === 0) {
      event.preventDefault();
      return;
    }
    const first = list[0];
    const last = list[list.length - 1];
    const active = panelRef.current.ownerDocument.activeElement;
    if (event.shiftKey && (active === first || active === panelRef.current)) {
      event.preventDefault();
      last.focus();
    } else if (!event.shiftKey && active === last) {
      event.preventDefault();
      first.focus();
    }
  };
  const titleId = title ? `${id}-title` : undefined;
  const descriptionId = description ? `${id}-description` : undefined;
  return createElement(
    FuyuPortal,
    null,
    createElement(
      "div",
      {
        className: "fuyu-ui-dialog-backdrop",
        onPointerDown: (event) => event.target === event.currentTarget && dismiss(),
      },
      createElement(
        "div",
        {
          ref: attach,
          role: "dialog",
          "aria-modal": "true",
          "aria-labelledby": titleId,
          "aria-label": titleId ? undefined : ariaLabel || undefined,
          "aria-describedby": descriptionId,
          tabIndex: -1,
          className: classes("fuyu-ui-layer", "fuyu-ui-dialog", `fuyu-ui-dialog--${pick(size, ["sm", "md"], "md")}`, className),
          onKeyDown,
        },
        title ? createElement("h2", { id: titleId, className: "fuyu-ui-dialog__title" }, title) : null,
        description ? createElement("p", { id: descriptionId, className: "fuyu-ui-dialog__description" }, description) : null,
        children === undefined || children === null ? null : createElement("div", { className: "fuyu-ui-dialog__body" }, children),
        actions ? createElement("div", { className: "fuyu-ui-dialog__actions" }, actions) : null,
      ),
    ),
  );
}
