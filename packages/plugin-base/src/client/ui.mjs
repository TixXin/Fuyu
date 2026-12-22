import { createElement, useId } from "react";
import { SIZES, classes, pick } from "./ui/names.mjs";

export { Dialog } from "./ui/dialog.mjs";
export { Checkbox, Slider, Textarea } from "./ui/fields.mjs";
export { Menu } from "./ui/menu.mjs";
export { Popover } from "./ui/popover.mjs";
export { FuyuPortal, installPortal } from "./ui/portal.mjs";
export { Tabs } from "./ui/tabs.mjs";
export { Toast, useToast } from "./ui/toast.mjs";
export { HostCallError } from "./connection.mjs";
export { usePluginLocale } from "./react.mjs";

const VARIANTS = ["primary", "secondary", "ghost", "danger"];

export function Button({ variant, size, icon, disabled = false, type = "button", title, ariaLabel, pressed, onClick, className, children }) {
  return createElement(
    "button",
    {
      type,
      title,
      disabled,
      onClick,
      "aria-label": ariaLabel || undefined,
      "aria-pressed": typeof pressed === "boolean" ? String(pressed) : undefined,
      className: classes("fuyu-ui-button", `fuyu-ui-button--${pick(variant, VARIANTS, "secondary")}`, `fuyu-ui-button--${pick(size, SIZES, "md")}`, className),
    },
    icon ? createElement("span", { className: "fuyu-ui-button__icon", "aria-hidden": "true" }, icon) : null,
    children === undefined || children === null ? null : createElement("span", { className: "fuyu-ui-button__text" }, children),
  );
}

export function ListRow({ title, subtitle, icon, trailing, selected = false, disabled = false, onClick, className }) {
  const body = [
    icon ? createElement("span", { key: "icon", className: "fuyu-ui-row__icon", "aria-hidden": "true" }, icon) : null,
    createElement(
      "span",
      { key: "text", className: "fuyu-ui-row__text" },
      createElement("span", { className: "fuyu-ui-row__title" }, title),
      subtitle ? createElement("span", { className: "fuyu-ui-row__subtitle" }, subtitle) : null,
    ),
    trailing ? createElement("span", { key: "trailing", className: "fuyu-ui-row__trailing" }, trailing) : null,
  ];
  const names = classes("fuyu-ui-row", selected && "fuyu-ui-row--selected", onClick && "fuyu-ui-row--action", className);
  if (!onClick) return createElement("div", { className: names, "aria-disabled": disabled || undefined }, ...body);
  return createElement("button", { type: "button", className: names, disabled, onClick, "aria-current": selected ? "true" : undefined }, ...body);
}

export function Switch({ checked, onChange, label, disabled = false, className }) {
  return createElement(
    "button",
    {
      type: "button",
      role: "switch",
      "aria-checked": checked ? "true" : "false",
      disabled,
      className: classes("fuyu-ui-switch", checked && "fuyu-ui-switch--on", className),
      onClick: () => onChange?.(!checked),
    },
    createElement("span", { className: "fuyu-ui-switch__track", "aria-hidden": "true" }, createElement("span", { className: "fuyu-ui-switch__knob" })),
    label ? createElement("span", { className: "fuyu-ui-switch__label" }, label) : null,
  );
}

export function TextInput({ value, onChange, onSubmit, onCompositionStart, onCompositionEnd, label, ariaLabel, placeholder, type = "text", disabled = false, autoFocus = false, className }) {
  const id = useId();
  const input = createElement("input", {
    id,
    type: pick(type, ["text", "search", "password", "url", "email"], "text"),
    value: value ?? "",
    placeholder,
    disabled,
    autoFocus,
    className: "fuyu-ui-input",
    "aria-label": ariaLabel || undefined,
    onChange: (event) => onChange?.(event.target.value, { composing: Boolean(event.nativeEvent.isComposing) }),
    onCompositionStart: () => onCompositionStart?.(),
    onCompositionEnd: (event) => onCompositionEnd?.(event.currentTarget.value),
    onKeyDown: (event) => {
      if (event.key === "Enter" && !event.nativeEvent.isComposing) onSubmit?.(event.currentTarget.value);
    },
  });
  if (!label) return createElement("span", { className: classes("fuyu-ui-field", className) }, input);
  return createElement("span", { className: classes("fuyu-ui-field", className) }, createElement("label", { className: "fuyu-ui-field__label", htmlFor: id }, label), input);
}

export function Select({ value, options = [], onChange, label, ariaLabel, size, disabled = false, className }) {
  const id = useId();
  const control = createElement(
    "span",
    { className: classes("fuyu-ui-select", `fuyu-ui-select--${pick(size, SIZES, "md")}`) },
    createElement(
      "select",
      {
        id,
        value: value ?? "",
        disabled,
        "aria-label": ariaLabel || undefined,
        className: "fuyu-ui-select__control",
        onChange: (event) => onChange?.(event.target.value),
      },
      options.map((option) => createElement("option", { key: option.value, value: option.value, disabled: option.disabled || undefined }, option.label ?? option.value)),
    ),
    createElement("span", { className: "fuyu-ui-select__chevron", "aria-hidden": "true" }),
  );
  if (!label) return createElement("span", { className: classes("fuyu-ui-field", className) }, control);
  return createElement("span", { className: classes("fuyu-ui-field", className) }, createElement("label", { className: "fuyu-ui-field__label", htmlFor: id }, label), control);
}

const STEPS = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 };

export function SegmentedControl({ value, options = [], onChange, ariaLabel, size, disabled = false, className }) {
  const usable = disabled ? [] : options.filter((option) => !option.disabled);
  const current = usable.some((option) => option.value === value) ? value : usable[0]?.value;
  const move = (event, from) => {
    const at = usable.findIndex((option) => option.value === from);
    let next = null;
    if (Object.hasOwn(STEPS, event.key)) next = usable[(at + STEPS[event.key] + usable.length) % usable.length];
    else if (event.key === "Home") next = usable[0];
    else if (event.key === "End") next = usable[usable.length - 1];
    if (!next) return;
    event.preventDefault();
    if (next.value !== value) onChange?.(next.value);
    event.currentTarget.parentElement?.children[options.indexOf(next)]?.focus();
  };
  return createElement(
    "div",
    { role: "radiogroup", "aria-label": ariaLabel || undefined, "aria-disabled": disabled || undefined, className: classes("fuyu-ui-segmented", `fuyu-ui-segmented--${pick(size, SIZES, "md")}`, className) },
    options.map((option) => {
      const checked = option.value === value;
      return createElement(
        "button",
        {
          key: option.value,
          type: "button",
          role: "radio",
          "aria-checked": checked ? "true" : "false",
          "aria-label": option.ariaLabel || undefined,
          tabIndex: option.value === current ? 0 : -1,
          disabled: disabled || Boolean(option.disabled),
          className: classes("fuyu-ui-segmented__item", checked && "fuyu-ui-segmented__item--on"),
          onClick: () => checked || onChange?.(option.value),
          onKeyDown: (event) => move(event, option.value),
        },
        option.icon ? createElement("span", { className: "fuyu-ui-segmented__icon", "aria-hidden": "true" }, option.icon) : null,
        option.label === undefined || option.label === null ? null : createElement("span", { className: "fuyu-ui-segmented__text" }, option.label),
      );
    }),
  );
}

export function EmptyState({ icon, title, description, action, className }) {
  return createElement(
    "div",
    { className: classes("fuyu-ui-empty", className) },
    icon ? createElement("span", { className: "fuyu-ui-empty__icon", "aria-hidden": "true" }, icon) : null,
    createElement("span", { className: "fuyu-ui-empty__title" }, title),
    description ? createElement("span", { className: "fuyu-ui-empty__description" }, description) : null,
    action ? createElement("span", { className: "fuyu-ui-empty__action" }, action) : null,
  );
}

export function Spinner({ label, size, className }) {
  return createElement(
    "span",
    { role: "status", "aria-label": label ?? undefined, className: classes("fuyu-ui-spinner", `fuyu-ui-spinner--${pick(size, SIZES, "md")}`, className) },
    createElement("span", { className: "fuyu-ui-spinner__ring", "aria-hidden": "true" }),
    label ? createElement("span", { className: "fuyu-ui-spinner__label" }, label) : null,
  );
}

const SURFACES = ["card", "glass", "frosted", "outline"];
const PASSED_ON = /^(?:data|aria)-/;

export function Surface({ variant, ariaLabel, id, ref, className, style, children, ...rest }) {
  const passed = Object.fromEntries(Object.entries(rest).filter(([name]) => PASSED_ON.test(name)));
  const label = ariaLabel || passed["aria-label"] || undefined;
  return createElement(
    "div",
    {
      ...passed,
      id,
      ref,
      role: label || passed["aria-labelledby"] ? "group" : undefined,
      "aria-label": label,
      style,
      className: classes("fuyu-ui-surface", `fuyu-ui-surface--${pick(variant, SURFACES, "card")}`, className),
    },
    children,
  );
}

export const UI_COMPONENTS = Object.freeze([
  "Button",
  "ListRow",
  "Switch",
  "TextInput",
  "Select",
  "SegmentedControl",
  "EmptyState",
  "Spinner",
  "Popover",
  "Menu",
  "Dialog",
  "Toast",
  "Tabs",
  "Textarea",
  "Slider",
  "Checkbox",
  "FuyuPortal",
  "Surface",
]);

export const UI_HOOKS = Object.freeze(["useToast", "usePluginLocale"]);

export const UI_ERRORS = Object.freeze(["HostCallError"]);
