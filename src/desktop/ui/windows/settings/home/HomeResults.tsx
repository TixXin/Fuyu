import { useState } from "react";
import { SettingsGroup } from "../../../components/settings/SettingsGroup";
import { SettingsLinkButton } from "../../../components/settings/SettingsLinkButton";
import { useTranslation } from "../../../i18n";
import type { IslandSettings } from "../../../lib/settings/types";
import { useChangedSettingsValue } from "../changed/changedContext";
import { fieldAt } from "../changed/settingFields";
import { SettingLine } from "../changed/SettingLine";
import type { SettingsCategory } from "../categories";
import { pagePath } from "../pagePath";
import { unmetNeed } from "../searchNeeds";
import { MAX_HITS_PER_PAGE, type SettingsRowHit } from "../settingsSearch";

const MAX_PAGES = 8;

export function HomeResults({ pages, hits, settings, onChange, onOpenPage, onOpenRow }: {
  pages: readonly SettingsCategory[];
  hits: readonly SettingsRowHit[];
  settings: IslandSettings;
  onChange: (patch: Partial<IslandSettings>) => void;
  onOpenPage: (page: SettingsCategory) => void;
  onOpenRow: (page: SettingsCategory, title: string) => void;
}) {
  const s = useTranslation().settings;
  const text = s.overview.search;
  const { hidden } = useChangedSettingsValue();
  const [open, setOpen] = useState<ReadonlySet<SettingsCategory>>(new Set());
  const noteFor = (page: SettingsCategory, title: string) => {
    if (hidden.has(page)) return text.featureOff;
    const need = unmetNeed(s, page, title, settings);
    if (!need) return undefined;
    return need.choice ? text.needsChoice(need.parent(s), need.choice(s)) : text.needsOn(need.parent(s));
  };
  const groups = [...new Set(hits.map((hit) => hit.page))];
  return (
    <>
      {pages.length > 0 ? (
        <div className="home-results__pages" role="group" aria-label={text.pages}>
          <span>{text.pages}</span>
          {pages.slice(0, MAX_PAGES).map((page) => (
            <button key={page} className="home-results__page" type="button" data-page={page} onClick={() => onOpenPage(page)}>{pagePath(s.categories, page)}</button>
          ))}
        </div>
      ) : null}
      {groups.map((page) => {
        const rows = hits.filter((hit) => hit.page === page);
        const shown = open.has(page) ? rows : rows.slice(0, MAX_HITS_PER_PAGE);
        const rest = rows.length - shown.length;
        return (
          <SettingsGroup
            key={page}
            title={pagePath(s.categories, page)}
            footer={rest > 0 ? <SettingsLinkButton onClick={() => setOpen(new Set([...open, page]))}>{text.more(rest)}</SettingsLinkButton> : undefined}
          >
            {shown.map(({ text: row }) => (
              <SettingLine
                key={`${row.group}/${row.title}`}
                title={row.title}
                detail={row.group}
                field={fieldAt(s, page, row.title)}
                note={noteFor(page, row.title)}
                settings={settings}
                onChange={onChange}
                onLocate={() => onOpenRow(page, row.title)}
              />
            ))}
          </SettingsGroup>
        );
      })}
    </>
  );
}
