import { useEffect, useRef, useState } from "react";
import { Check, ChevronDown, PanelsTopLeft } from "lucide-react";
import { pickLocale } from "@fuyu/plugin-base/protocol";
import { settingsLayouts } from "../../../features/plugin-kernel/settingsSlots";
import { useSlotEntries } from "../../../features/plugin-kernel/useSlotEntries";
import { useLocale, useTranslation } from "../../../i18n";
import { layoutIdOf } from "../layoutModel";
import { DEFAULT_SETTINGS_LAYOUT, isBuiltinSettingsLayout, type SettingsLayout } from "./storage";
import "./LayoutSwitch.css";

export function LayoutSwitch({
  layout,
  safeMode = false,
  onChange,
}: {
  layout: SettingsLayout;
  safeMode?: boolean;
  onChange: (layout: SettingsLayout) => void;
}) {
  const { locale } = useLocale();
  const text = useTranslation().settings.islandFirst.layout;
  const entries = useSlotEntries(settingsLayouts);
  const [open, setOpen] = useState(false);
  const box = useRef<HTMLDivElement>(null);

  const items = entries
    .filter((entry) => !safeMode || !entry.external)
    .map((entry) => {
      const id = layoutIdOf(entry);
      const builtin = !entry.external && isBuiltinSettingsLayout(id);
      const name = builtin ? text.names[id] : pickLocale(entry.title, locale) || entry.id;
      const idea = builtin ? text.ideas[id] : pickLocale(entry.description, locale) || entry.owner;
      return { id, name, idea, external: entry.external };
    });

  const current = items.find((item) => item.id === layout)?.name;

  useEffect(() => {
    if (!open) return;
    const away = (event: PointerEvent) => {
      if (!(event.target instanceof Node && box.current?.contains(event.target))) setOpen(false);
    };
    const escape = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      event.preventDefault();
      event.stopPropagation();
      setOpen(false);
    };
    window.addEventListener("pointerdown", away, true);
    window.addEventListener("keydown", escape, true);
    return () => {
      window.removeEventListener("pointerdown", away, true);
      window.removeEventListener("keydown", escape, true);
    };
  }, [open]);

  return (
    <div className="layout-switch" ref={box}>
      <button
        className="layout-switch__button"
        type="button"
        aria-label={current ? `${text.menu} · ${current}` : text.menu}
        aria-haspopup="menu"
        aria-expanded={open}
        onClick={() => setOpen((value) => !value)}
      >
        <PanelsTopLeft size={13} strokeWidth={2} aria-hidden="true" />
        <span>{current ?? text.menu}</span>
        <ChevronDown size={12} aria-hidden="true" />
      </button>
      {open && (
        <div className="layout-switch__list" role="menu" aria-label={text.menu}>
          <p className="layout-switch__caption">{text.menuHint}</p>
          {items.map((item) => (
            <button
              key={item.id}
              className={`layout-switch__item${item.id === layout ? " layout-switch__item--on" : ""}`}
              type="button"
              role="menuitemradio"
              aria-checked={item.id === layout}
              data-layout={item.id}
              onClick={() => {
                setOpen(false);
                onChange(item.id);
              }}
            >
              <span className="layout-switch__check" aria-hidden="true">{item.id === layout && <Check size={14} strokeWidth={2.4} />}</span>
              <span className="layout-switch__text">
                <strong>
                  {item.name}
                  {item.id === DEFAULT_SETTINGS_LAYOUT && <em>{text.defaultMark}</em>}
                  {item.external && <em>{text.pluginMark}</em>}
                </strong>
                <small>{item.idea}</small>
              </span>
            </button>
          ))}
        </div>
      )}
    </div>
  );
}
