import { useRef } from "react";
import {
  Binary,
  Braces,
  CalendarClock,
  CodeXml,
  Coins,
  FilePlus2,
  FileUp,
  FileWarning,
  Languages,
  Link,
  ListPlus,
  Search,
  SearchCode,
  Sparkles,
  SquareTerminal,
  type LucideIcon,
} from "lucide-react";
import type { ActionEntry } from "@fuyu/plugin-services";
import { SettingsGroup } from "../../../components/settings/SettingsGroup";
import { SettingsInfoHint } from "../../../components/settings/SettingsInfoHint";
import { useErrorText, useLocale, useTranslation } from "../../../i18n";
import { keyText } from "../../../lib/shortcut/shortcut";
import { ActionRow } from "./ActionRow";
import { ActionSchedulesSection } from "./ActionSchedulesSection";
import { isLocalId, textOf } from "./draft.ts";
import { hostAway, stateUnreadable } from "./hostAway.ts";
import { officialSample, SAMPLE_KEYS, type SampleKey } from "./officialActions.ts";
import { TEMPLATE_KEYS, type TemplateKey } from "./templates.ts";
import type { ActionListState } from "./useActionList.ts";

const TEMPLATE_ICONS: Record<TemplateKey, LucideIcon> = { search: Search, format: Braces, ai: Sparkles, command: SquareTerminal, blank: FilePlus2 };
const SAMPLE_ICONS: Record<SampleKey, LucideIcon> = {
  "github-search": SearchCode,
  "bing-search": Search,
  timestamp: CalendarClock,
  "json-format": Braces,
  base64: Binary,
  "url-codec": Link,
  "summarize-todo": ListPlus,
  "translate-copy": Languages,
  vscode: CodeXml,
  "exchange-rate": Coins,
};

export function ActionListView({
  list,
  onCreate,
  onOpen,
  onImportFiles,
  imported,
  importFailure,
}: {
  list: ActionListState;
  onCreate: (key: TemplateKey | SampleKey) => void;
  onOpen: (entry: ActionEntry, trial: boolean) => void;
  onImportFiles: (files: File[]) => void;
  imported: ActionEntry | null;
  importFailure: unknown;
}) {
  const t = useTranslation().settings.actions;
  const errorText = useErrorText();
  const { locale } = useLocale();
  const lang = locale === "en" ? "en" : "zh-CN";
  const fileInput = useRef<HTMLInputElement>(null);
  const entries = list.entries ?? [];
  const mine = entries.filter((entry) => isLocalId(entry.id));
  const market = entries.filter((entry) => !isLocalId(entry.id) && !entry.imported);
  const importedOthers = entries.filter((entry) => !isLocalId(entry.id) && entry.imported);
  const row = (entry: ActionEntry) => (
    <ActionRow key={entry.id} entry={entry} command={entry.command ? list.commands.get(entry.command) ?? null : null} onOpen={(trial) => onOpen(entry, trial)} />
  );

  return (
    <div className="actions-page" data-actions-view="list">
      <div className="actions-import-bar">
        <button className="actions-btn" type="button" data-action="import-file" onClick={() => fileInput.current?.click()}>
          <FileUp size={14} strokeWidth={2} aria-hidden="true" />
          {t.share.importFile}
        </button>
        <SettingsInfoHint content={t.share.importHint} />
        <input
          ref={fileInput}
          type="file"
          accept=".fuyuaction,.json,application/json"
          hidden
          onChange={(event) => {
            onImportFiles([...(event.target.files ?? [])]);
            event.target.value = "";
          }}
        />
      </div>
      {imported ? (
        <p className="actions-page__notice" role="status" data-imported={imported.id}>
          {t.share.imported(textOf(imported.doc.title, lang) || imported.id)}
        </p>
      ) : null}
      {importFailure ? (
        <p className="actions-page__error" role="alert">
          {errorText(importFailure)}
        </p>
      ) : null}
      <SettingsGroup title={t.newTitle} hint={keyText(t.hint)} plain>
        <div className="actions-templates" role="list">
          {TEMPLATE_KEYS.map((key) => {
            const Icon = TEMPLATE_ICONS[key];
            return (
              <button key={key} className="actions-template" type="button" role="listitem" data-template={key} onClick={() => onCreate(key)}>
                <Icon size={18} strokeWidth={1.9} aria-hidden="true" />
                <span className="actions-template__title">{t.templates[key].title}</span>
                <span className="actions-template__caption">{t.templates[key].hint}</span>
              </button>
            );
          })}
        </div>
      </SettingsGroup>
      <SettingsGroup title={t.samplesTitle} footer={t.samplesHint} plain>
        <div className="actions-templates" role="list">
          {SAMPLE_KEYS.map((key) => {
            const Icon = SAMPLE_ICONS[key];
            const doc = officialSample(key);
            const hint = textOf(doc.description, lang);
            return (
              <button key={key} className="actions-template" type="button" role="listitem" data-sample={key} title={hint} onClick={() => onCreate(key)}>
                <Icon size={18} strokeWidth={1.9} aria-hidden="true" />
                <span className="actions-template__title">{textOf(doc.title, lang)}</span>
                <span className="actions-template__caption actions-template__caption--clamp">{hint}</span>
              </button>
            );
          })}
        </div>
      </SettingsGroup>
      {list.failure && !list.entries ? (
        <p className="actions-page__error" role="alert">
          {hostAway(list.failure) ? t.hostOff : stateUnreadable(list.failure) ? t.stateUnreadable : t.loadFailed(errorText(list.failure))}
        </p>
      ) : null}
      <SettingsGroup title={t.mineTitle}>
        {list.entries && mine.length === 0 ? <p className="actions-page__empty">{t.empty}</p> : mine.map(row)}
      </SettingsGroup>
      {importedOthers.length > 0 ? <SettingsGroup title={t.share.importedTitle}>{importedOthers.map(row)}</SettingsGroup> : null}
      {market.length > 0 ? <SettingsGroup title={t.marketTitle}>{market.map(row)}</SettingsGroup> : null}
      <ActionSchedulesSection entries={entries} quiet={Boolean(list.failure && !list.entries)} />
      {list.broken.length > 0 ? (
        <SettingsGroup title={t.brokenTitle} footer={t.brokenHint}>
          {list.broken.map((item) => (
            <div key={item.file} className="actions-broken" data-broken={item.file}>
              <FileWarning size={16} strokeWidth={1.9} aria-hidden="true" />
              <div className="actions-broken__text">
                <span className="actions-broken__file">{item.file}</span>
                {item.errors.slice(0, 3).map((error, index) => (
                  <span key={index} className="actions-broken__error">
                    {error.path ? `${error.path}: ` : ""}
                    {error.message}
                  </span>
                ))}
              </div>
            </div>
          ))}
        </SettingsGroup>
      ) : null}
    </div>
  );
}
