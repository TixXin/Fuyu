import type { CSSProperties } from "react";
import type { GridView, ViewGridItem } from "@fuyu/plugin-services";
import { ViewIcon } from "./ViewIcon";
import { aspectRatio, DEFAULT_GRID_COLUMNS, safeColor, textOf, type ViewGroup, type ViewLocale } from "./viewModel.ts";

type Props = {
  view: GridView;
  groups: readonly ViewGroup[];
  selected: number;
  plugin: string;
  locale: ViewLocale;
  onSelect: (index: number) => void;
  onRun: (index: number) => void;
};

function Content({ item, plugin }: { item: ViewGridItem; plugin: string }) {
  const content = item.content;
  if (content && typeof content === "object" && "color" in content) {
    const color = safeColor(content.color);
    return <span className="search-view__swatch" style={color ? ({ "--search-view-swatch": color } as CSSProperties) : undefined} aria-hidden="true" />;
  }
  return <ViewIcon icon={content} plugin={plugin} fallback="zap" />;
}

export function ViewGrid({ view, groups, selected, plugin, locale, onSelect, onRun }: Props) {
  const style = { "--search-view-columns": view.columns ?? DEFAULT_GRID_COLUMNS, "--search-view-aspect": aspectRatio(view.aspect) } as CSSProperties;
  return (
    <div className="search-view__grid-scroll" style={style}>
      {groups.map((group) => (
        <section key={group.key} className="search-view__group">
          {group.title && <div className="search-panel__heading search-view__heading">{group.title}</div>}
          <ul className="search-view__grid" role="listbox">
            {group.rows.map((row, offset) => {
              const index = group.start + offset;
              const item = row.item as ViewGridItem;
              const title = textOf(item.title, locale);
              return (
                <li
                  key={item.id}
                  className={`search-view__cell${index === selected ? " search-view__cell--selected" : ""}`}
                  role="option"
                  aria-selected={index === selected}
                  aria-label={title || item.id}
                  onMouseMove={() => index !== selected && onSelect(index)}
                  onMouseDown={(event) => event.preventDefault()}
                  onClick={() => onRun(index)}
                >
                  <span className="search-view__cell-content">
                    <Content item={item} plugin={plugin} />
                  </span>
                  {title && <span className="search-view__cell-title">{title}</span>}
                  {item.subtitle !== undefined && <span className="search-view__cell-subtitle">{textOf(item.subtitle, locale)}</span>}
                </li>
              );
            })}
          </ul>
        </section>
      ))}
    </div>
  );
}
