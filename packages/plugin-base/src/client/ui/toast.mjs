import { createElement, useCallback, useEffect, useRef, useState } from "react";
import { classes, pick } from "./names.mjs";
import { FuyuPortal } from "./portal.mjs";

const TONES = ["info", "success", "warning", "danger"];
const DEFAULT_DURATION = 4000;
const CLOSE = { zh: "关闭", en: "Close" };

function closeLabel(node) {
  const lang = (node?.ownerDocument ?? globalThis.document)?.documentElement?.lang ?? "";
  return lang.toLowerCase().startsWith("zh") ? CLOSE.zh : CLOSE.en;
}

export function Toast({ open = true, message, description, tone, duration = DEFAULT_DURATION, action, onClose, className }) {
  const [held, setHeld] = useState(false);
  const [node, setNode] = useState(null);
  const latest = useRef(onClose);
  latest.current = onClose;
  useEffect(() => {
    if (!open || held || !(duration > 0)) return undefined;
    const timer = setTimeout(() => latest.current?.(), duration);
    return () => clearTimeout(timer);
  }, [open, held, duration]);
  if (!open) return null;
  const kind = pick(tone, TONES, "info");
  const urgent = kind === "danger" || kind === "warning";
  return createElement(
    FuyuPortal,
    { layer: "toast" },
    createElement(
      "div",
      {
        ref: setNode,
        role: urgent ? "alert" : "status",
        "aria-live": urgent ? "assertive" : "polite",
        className: classes("fuyu-ui-layer", "fuyu-ui-toast", `fuyu-ui-toast--${kind}`, className),
        onPointerEnter: () => setHeld(true),
        onPointerLeave: () => setHeld(false),
        onFocus: () => setHeld(true),
        onBlur: (event) => event.currentTarget.contains(event.relatedTarget) || setHeld(false),
      },
      createElement("span", { className: "fuyu-ui-toast__mark", "aria-hidden": "true" }),
      createElement(
        "span",
        { className: "fuyu-ui-toast__text" },
        createElement("span", { className: "fuyu-ui-toast__message" }, message),
        description ? createElement("span", { className: "fuyu-ui-toast__description" }, description) : null,
      ),
      action
        ? createElement(
            "button",
            {
              type: "button",
              className: "fuyu-ui-toast__action",
              onClick: () => {
                action.onClick?.();
                latest.current?.();
              },
            },
            action.label,
          )
        : null,
      onClose
        ? createElement(
            "button",
            { type: "button", className: "fuyu-ui-toast__close", "aria-label": closeLabel(node), title: closeLabel(node), onClick: () => latest.current?.() },
            createElement("span", { "aria-hidden": "true" }, "×"),
          )
        : null,
    ),
  );
}

export function useToast() {
  const [list, setList] = useState([]);
  const seq = useRef(0);
  const dismiss = useCallback((id) => setList((items) => items.filter((item) => item.id !== id)), []);
  const show = useCallback((message, options = {}) => {
    seq.current += 1;
    const id = seq.current;
    setList((items) => [...items, { ...options, message, id }]);
    return id;
  }, []);
  const toasts = list.map(({ id, onClose, ...rest }) =>
    createElement(Toast, {
      key: id,
      ...rest,
      onClose: () => {
        dismiss(id);
        onClose?.();
      },
    }),
  );
  return { show, dismiss, toasts };
}
