import { useTranslation } from "../../../i18n";
import type { SettingsCategory } from "../categories";
import { pageLabel } from "../island-first/pageTitle";
import { columnsPlaceOf } from "./columnsNav";

export interface ColumnsHit {
  readonly page: SettingsCategory;
  readonly title: string;
  readonly group?: string;
  readonly description?: string;
}

const MAX_SHOWN = 60;

export function ColumnsResults({ hits, onOpen }: { hits: readonly ColumnsHit[]; onOpen: (page: SettingsCategory, title: string) => void }) {
  const s = useTranslation().settings;
  const text = s.layoutNav;
  const pathOf = (page: SettingsCategory) => {
    const place = columnsPlaceOf(page);
    return place ? `${text.columns.areas[place.area.id]} › ${text.columns.leaves[place.leaf.id]}` : pageLabel(s.categories, page);
  };
  const groups: { path: string; items: ColumnsHit[] }[] = [];
  for (const hit of hits.slice(0, MAX_SHOWN)) {
    const path = pathOf(hit.page);
    const last = groups.find((group) => group.path === path);
    if (last) last.items.push(hit);
    else groups.push({ path, items: [hit] });
  }
  return (
    <section className="cols-results" aria-live="polite">
      <p className="cols-results__count">{hits.length === 0 ? s.categories.search.empty : text.results(hits.length)}</p>
      {groups.map((group) => (
        <div key={group.path} className="cols-results__group">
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
