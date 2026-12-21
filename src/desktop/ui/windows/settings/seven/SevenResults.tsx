import { useTranslation } from "../../../i18n";
import type { SettingsCategory } from "../categories";
import { pageLabel, pageTitle } from "../island-first/pageTitle";
import { sevenModuleLabel, sevenPlaceOf } from "./sevenNav";
import "./SevenResults.css";

export interface SevenHit {
  readonly page: SettingsCategory;
  readonly title: string;
  readonly group?: string;
  readonly description?: string;
}

export interface SevenExtraPage {
  readonly id: SettingsCategory;
  readonly label: string;
}

const MAX_SHOWN = 60;

export function SevenResults({
  hits,
  extras,
  onOpen,
}: {
  hits: readonly SevenHit[];
  extras: readonly SevenExtraPage[];
  onOpen: (page: SettingsCategory, title: string) => void;
}) {
  const s = useTranslation().settings;
  const text = s.layoutNav;

  const pathOf = (page: SettingsCategory) => {
    const place = sevenPlaceOf(page);
    if (place) {
      const entryName = text.seven.entries[place.entry.id];
      if (place.subPage) return `${entryName} › ${pageTitle(s.categories, page)}`;
      if (place.module) {
        const segmentName = place.segment ? text.seven.segments[place.segment.id] : "";
        return `${entryName} › ${segmentName} › ${sevenModuleLabel(place.module, text)}`;
      }
      if (place.segment) return `${entryName} › ${text.seven.segments[place.segment.id]}`;
      return entryName;
    }
    const extra = extras.find((item) => item.id === page);
    if (extra) return `${text.seven.entries.system} › ${extra.label}`;
    return pageLabel(s.categories, page);
  };

  const groups: { path: string; items: SevenHit[] }[] = [];
  for (const hit of hits.slice(0, MAX_SHOWN)) {
    const path = pathOf(hit.page);
    const existing = groups.find((group) => group.path === path);
    if (existing) existing.items.push(hit);
    else groups.push({ path, items: [hit] });
  }

  return (
    <section className="seven-results" aria-live="polite">
      <p className="seven-results__count">{hits.length === 0 ? s.categories.search.empty : text.results(hits.length)}</p>
      {groups.map((group) => (
        <div key={group.path} className="seven-results__group">
          <h2>{group.path}</h2>
          <ul>
            {group.items.map((hit) => (
              <li key={`${hit.page}/${hit.group ?? ""}/${hit.title}`}>
                <button type="button" data-result-page={hit.page} onClick={() => onOpen(hit.page, hit.title)}>
                  <strong>{hit.title}</strong>
                  {hit.description ? <small>{hit.description}</small> : hit.group ? <small>{hit.group}</small> : null}
                </button>
              </li>
            ))}
          </ul>
        </div>
      ))}
    </section>
  );
}
