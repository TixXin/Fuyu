import type { ListView, ViewListItem } from "@fuyu/plugin-services";
import { ViewDetailBody } from "./ViewDetailBody";
import { ViewIcon } from "./ViewIcon";
import { textOf, type ViewGroup, type ViewLocale } from "./viewModel.ts";

type Props = {
  view: ListView;
  groups: readonly ViewGroup[];
  selected: number;
  plugin: string;
  locale: ViewLocale;
  onSelect: (index: number) => void;
  onRun: (index: number) => void;
};

export function ViewList({ view, groups, selected, plugin, locale, onSelect, onRun }: Props) {
  const current = groups.flatMap((group) => group.rows)[selected];
  const detail = view.showDetail && current?.kind === "list" ? current.item.detail : undefined;
  return (
    <div className={`search-view__split${view.showDetail ? " search-view__split--detail" : ""}`}>
      <ul className="search-panel__list search-view__list" role="listbox" id="search-view-items">
        {groups.map((group) => (
          <li key={group.key} className="search-view__group" role="presentation">
            {group.title && <div className="search-panel__heading search-view__heading">{group.title}</div>}
            <ul className="search-view__rows" role="presentation">
              {group.rows.map((row, offset) => {
                const index = group.start + offset;
                const item = row.item as ViewListItem;
                return (
                  <li
                    key={item.id}
                    id={`search-view-item-${index}`}
                    className={`search-panel__row${index === selected ? " search-panel__row--selected" : ""}`}
                    role="option"
                    aria-selected={index === selected}
                    onMouseMove={() => index !== selected && onSelect(index)}
                    onMouseDown={(event) => event.preventDefault()}
                    onClick={() => onRun(index)}
                  >
                    <ViewIcon icon={item.icon} plugin={plugin} fallback="zap" />
                    <span className="search-panel__text">
                      <span className="search-panel__title">{textOf(item.title, locale)}</span>
                      {item.subtitle !== undefined && <span className="search-panel__subtitle">{textOf(item.subtitle, locale)}</span>}
                    </span>
                    {item.accessories?.map((accessory, accessoryIndex) => (
                      <span
                        key={accessoryIndex}
                        className={`search-view__accessory search-view__tone--${accessory.tone ?? "default"}`}
                        title={textOf(accessory.tooltip, locale) || undefined}
                      >
                        {accessory.icon && <ViewIcon icon={accessory.icon} plugin={plugin} />}
                        {accessory.text !== undefined && <span className="search-view__accessory-text">{textOf(accessory.text, locale)}</span>}
                      </span>
                    ))}
                  </li>
                );
              })}
            </ul>
          </li>
        ))}
      </ul>
      {view.showDetail && (
        <div className="search-view__side">
          {detail ? <ViewDetailBody markdown={detail.markdown} metadata={detail.metadata} plugin={plugin} locale={locale} /> : null}
        </div>
      )}
    </div>
  );
}
