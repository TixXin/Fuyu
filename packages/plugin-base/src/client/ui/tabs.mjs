import { createElement, useId } from "react";
import { SIZES, classes, pick } from "./names.mjs";

const STEPS = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 };

export function Tabs({ value, tabs = [], onChange, ariaLabel, size, className, panelClassName }) {
  const id = useId();
  const usable = tabs.filter((tab) => !tab.disabled);
  const current = usable.some((tab) => tab.value === value) ? value : usable[0]?.value;
  const tabId = (index) => `${id}-tab-${index}`;
  const panelId = `${id}-panel`;
  const hasPanels = tabs.some((tab) => tab.panel !== undefined);
  const selected = tabs.findIndex((tab) => tab.value === value);
  const move = (event, from) => {
    const at = usable.findIndex((tab) => tab.value === from);
    let next = null;
    if (Object.hasOwn(STEPS, event.key)) next = usable[(at + STEPS[event.key] + usable.length) % usable.length];
    else if (event.key === "Home") next = usable[0];
    else if (event.key === "End") next = usable[usable.length - 1];
    if (!next) return;
    event.preventDefault();
    if (next.value !== value) onChange?.(next.value);
    event.currentTarget.parentElement?.children[tabs.indexOf(next)]?.focus();
  };
  const list = createElement(
    "div",
    { role: "tablist", "aria-label": ariaLabel || undefined, className: classes("fuyu-ui-tabs__list", `fuyu-ui-tabs__list--${pick(size, SIZES, "md")}`) },
    tabs.map((tab, index) => {
      const on = tab.value === value;
      return createElement(
        "button",
        {
          key: tab.value,
          id: tabId(index),
          type: "button",
          role: "tab",
          "aria-selected": on ? "true" : "false",
          "aria-controls": hasPanels && on ? panelId : undefined,
          "aria-label": tab.ariaLabel || undefined,
          tabIndex: tab.value === current ? 0 : -1,
          disabled: Boolean(tab.disabled),
          className: classes("fuyu-ui-tabs__tab", on && "fuyu-ui-tabs__tab--on"),
          onClick: () => on || onChange?.(tab.value),
          onKeyDown: (event) => move(event, tab.value),
        },
        tab.icon ? createElement("span", { className: "fuyu-ui-tabs__icon", "aria-hidden": "true" }, tab.icon) : null,
        tab.label === undefined || tab.label === null ? null : createElement("span", { className: "fuyu-ui-tabs__text" }, tab.label),
      );
    }),
  );
  const panel =
    hasPanels && selected >= 0
      ? createElement("div", { id: panelId, role: "tabpanel", "aria-labelledby": tabId(selected), tabIndex: 0, className: classes("fuyu-ui-tabs__panel", panelClassName) }, tabs[selected].panel)
      : null;
  return createElement("div", { className: classes("fuyu-ui-tabs", className) }, list, panel);
}
