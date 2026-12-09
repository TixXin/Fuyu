import { useEffect, useRef, useState } from "react";
import { Check, ChevronDown, PanelsTopLeft } from "lucide-react";
import { useTranslation } from "../../../i18n";
import { DEFAULT_SETTINGS_LAYOUT, SETTINGS_LAYOUTS, type SettingsLayout } from "./storage";
import "./LayoutSwitch.css";

export function LayoutSwitch({ layout, onChange }: { layout: SettingsLayout; onChange: (layout: SettingsLayout) => void }) {
  const text = useTranslation().settings.islandFirst.layout;
  const [open, setOpen] = useState(false);
  const box = useRef<HTMLDivElement>(null);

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
        aria-label={text.menu}
        aria-haspopup="menu"
        aria-expanded={open}
        onClick={() => setOpen((value) => !value)}
      >
        <PanelsTopLeft size={13} strokeWidth={2} aria-hidden="true" />
        <span>{text.menu}</span>
        <ChevronDown size={12} aria-hidden="true" />
      </button>
      {open && (
        <div className="layout-switch__list" role="menu" aria-label={text.menu}>
          <p className="layout-switch__hint">{text.menuHint}</p>
          {SETTINGS_LAYOUTS.map((item) => (
            <button
              key={item}
              className={`layout-switch__item${item === layout ? " layout-switch__item--on" : ""}`}
              type="button"
              role="menuitemradio"
              aria-checked={item === layout}
              data-layout={item}
              onClick={() => {
                setOpen(false);
                onChange(item);
              }}
            >
              <span className="layout-switch__check" aria-hidden="true">{item === layout && <Check size={14} strokeWidth={2.4} />}</span>
              <span className="layout-switch__text">
                <strong>
                  {text.names[item]}
                  {item === DEFAULT_SETTINGS_LAYOUT && <em>{text.defaultMark}</em>}
                </strong>
                <small>{text.ideas[item]}</small>
              </span>
            </button>
          ))}
        </div>
      )}
    </div>
  );
}
