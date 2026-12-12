import type { CSSProperties } from "react";
import { Check, Puzzle } from "lucide-react";
import { useTranslation } from "../../../i18n";
import { resizePanelItem, sizeCells, type CustomPanel } from "../../../lib/settings/customPanels";
import type { WidgetLibrary } from "./useWidgetLibrary";

type SizePickerProps = {
  panel: CustomPanel;
  library: WidgetLibrary;
  selected: string | undefined;
  onChange: (panel: CustomPanel) => void;
};

export function SizePicker({ panel, library, selected, onChange }: SizePickerProps) {
  const t = useTranslation();
  const text = t.settings.islandPages.panels;
  const item = panel.items.find((candidate) => candidate.widget === selected);
  if (!item) return null;
  const widget = library.find(item.widget);
  const sizes = widget?.available ? widget.sizes : [];
  const Icon = widget?.icon ?? Puzzle;
  const title = text.sizeOf(widget?.name ?? item.widget);
  const note = sizes.length === 1 ? text.oneSize : sizes.length === 0 ? text.unavailable : null;

  return (
    <section className="size-picker" aria-label={title} data-widget={item.widget}>
      <header className="size-picker__head">
        {title}
        {note ? <span>{note}</span> : null}
      </header>
      <div className="size-picker__cards">
        {sizes.map((size) => {
          const { cols, rows } = sizeCells(size);
          const label = text.sizeCard(t.islandWidgets.sizes[size], cols, rows);
          const shape = { "--cols": cols, "--rows": rows } as CSSProperties;
          return (
            <button key={size} className="size-card" type="button" data-size={size} aria-pressed={size === item.size} aria-label={label} onClick={() => onChange(resizePanelItem(panel, item.widget, size))}>
              <span className="size-card__stage" aria-hidden="true">
                <span className="size-card__shape" style={shape}>
                  <Icon size={rows > 1 || cols > 1 ? 16 : 12} strokeWidth={1.8} />
                </span>
                {size === item.size ? (
                  <span className="size-card__check">
                    <Check size={11} strokeWidth={3} />
                  </span>
                ) : null}
              </span>
              <span className="size-card__label">{label}</span>
            </button>
          );
        })}
      </div>
    </section>
  );
}
