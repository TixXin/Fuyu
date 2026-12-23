import { useRef, type RefObject } from "react";
import { useTranslation } from "../../../i18n";
import { featureOf, pluginOf, type SettingsCategory } from "../categories";
import { pageTitle } from "../island-first/pageTitle";
import { pageWidthOf } from "../pageWidth";
import { useBuiltinSettingsLayout } from "../slots/builtinLayoutContext";
import { useFoundRow } from "../useFoundRow";
import { shownStackPages } from "./stackPages";
import { useStackPosition } from "./useStackPosition";
import "./SettingsPageStack.css";

export function SettingsPageStack({ pages, active, scroller, onSelect }: {
  pages: readonly SettingsCategory[];
  active: SettingsCategory;
  scroller: RefObject<HTMLElement | null>;
  onSelect: (page: SettingsCategory) => void;
}) {
  const s = useTranslation().settings;
  const builtin = useBuiltinSettingsLayout();
  const section = useRef<HTMLElement | null>(null);
  const shown = shownStackPages(pages.filter(builtin.available), (page) => builtin.hidden.has(page), (page) => featureOf(page) ?? pluginOf(page));
  const list = shown.includes(active) ? shown : [active];
  const many = list.length > 1;
  const key = list.join("|");
  const further = list.indexOf(active) > 0;
  useStackPosition({ page: active, further, pages: key, rowFound: builtin.found?.page === active, section, scroller });
  useFoundRow(builtin.found, active, section);
  return (
    <div className="settings-stack" data-stack-pages={key}>
      {builtin.banners}
      {many ? (
        <nav className="settings-stack__jump" aria-label={s.layoutNav.onThisPage}>
          <span>{s.layoutNav.onThisPage}</span>
          {list.map((page) => (
            <button key={page} type="button" data-stack-jump={page} aria-current={page === active ? "true" : undefined} onClick={() => onSelect(page)}>
              {pageTitle(s.categories, page)}
            </button>
          ))}
        </nav>
      ) : null}
      {list.map((page) => (
        <section
          key={page}
          className="settings-stack__page"
          data-stack-page={page}
          data-page-width={pageWidthOf(page)}
          ref={page === active ? section : undefined}
        >
          {many ? <h2 className="settings-stack__title">{pageTitle(s.categories, page)}</h2> : null}
          <div className="editor-panel settings-stack__panel">{builtin.renderPage(page)}</div>
        </section>
      ))}
    </div>
  );
}
