import { createElement, useEffect, useId, useRef } from "react";
import { classes } from "./names.mjs";

const TICK = "M3.5 8.5l3 3 6-7";
const DASH = "M4 8h8";

function labelled(id, label, control, className, extra) {
  if (!label) return createElement("span", { className: classes("fuyu-ui-field", className) }, control, extra);
  return createElement("span", { className: classes("fuyu-ui-field", className) }, createElement("label", { className: "fuyu-ui-field__label", htmlFor: id }, label), control, extra);
}

export function Textarea({ value, onChange, onSubmit, label, ariaLabel, placeholder, rows = 3, maxLength, disabled = false, autoFocus = false, className }) {
  const id = useId();
  const control = createElement("textarea", {
    id,
    value: value ?? "",
    rows,
    maxLength,
    placeholder,
    disabled,
    autoFocus,
    className: "fuyu-ui-textarea",
    "aria-label": ariaLabel || undefined,
    onChange: (event) => onChange?.(event.target.value, { composing: Boolean(event.nativeEvent.isComposing) }),
    onKeyDown: (event) => {
      if (event.key === "Enter" && (event.ctrlKey || event.metaKey) && !event.nativeEvent.isComposing) {
        event.preventDefault();
        onSubmit?.(event.currentTarget.value);
      }
    },
  });
  const count = typeof maxLength === "number" ? createElement("span", { className: "fuyu-ui-textarea__count", "aria-hidden": "true" }, `${(value ?? "").length}/${maxLength}`) : null;
  return labelled(id, label, control, className, count);
}

const clamp = (value, min, max) => Math.min(max, Math.max(min, value));

export function Slider({ value, onChange, min = 0, max = 100, step = 1, label, ariaLabel, valueText, showValue = false, disabled = false, className }) {
  const id = useId();
  const number = clamp(Number.isFinite(value) ? value : min, min, max);
  const fill = max > min ? ((number - min) / (max - min)) * 100 : 0;
  const text = valueText ? valueText(number) : undefined;
  const control = createElement("input", {
    id,
    type: "range",
    min,
    max,
    step,
    value: number,
    disabled,
    "aria-label": ariaLabel || undefined,
    "aria-valuetext": text,
    className: "fuyu-ui-slider__control",
    style: { "--fuyu-ui-slider-fill": `${fill}%` },
    onChange: (event) => onChange?.(Number(event.target.value)),
  });
  const shown = showValue ? createElement("output", { className: "fuyu-ui-slider__value", htmlFor: id }, text ?? String(number)) : null;
  return labelled(id, label, createElement("span", { className: "fuyu-ui-slider" }, control, shown), className, null);
}

export function Checkbox({ checked, indeterminate = false, onChange, label, description, ariaLabel, disabled = false, className }) {
  const ref = useRef(null);
  const descriptionId = useId();
  useEffect(() => {
    if (ref.current) ref.current.indeterminate = Boolean(indeterminate);
  }, [indeterminate]);
  const mark = indeterminate ? DASH : checked ? TICK : null;
  return createElement(
    "label",
    { className: classes("fuyu-ui-checkbox", (checked || indeterminate) && "fuyu-ui-checkbox--on", disabled && "fuyu-ui-checkbox--disabled", className) },
    createElement("input", {
      ref,
      type: "checkbox",
      checked: Boolean(checked),
      disabled,
      "aria-label": ariaLabel || undefined,
      "aria-describedby": description ? descriptionId : undefined,
      className: "fuyu-ui-checkbox__input",
      onChange: (event) => onChange?.(event.target.checked),
    }),
    createElement(
      "span",
      { className: "fuyu-ui-checkbox__box", "aria-hidden": "true" },
      mark ? createElement("svg", { viewBox: "0 0 16 16", width: 12, height: 12, fill: "none", stroke: "currentColor", strokeWidth: 2, strokeLinecap: "round", strokeLinejoin: "round" }, createElement("path", { d: mark })) : null,
    ),
    label || description
      ? createElement(
          "span",
          { className: "fuyu-ui-checkbox__text" },
          label ? createElement("span", { className: "fuyu-ui-checkbox__label" }, label) : null,
          description ? createElement("span", { id: descriptionId, className: "fuyu-ui-checkbox__description" }, description) : null,
        )
      : null,
  );
}
