import { useId, useState } from "react";
import { Workflow } from "lucide-react";
import type { ActionEntry, CommandItem } from "@fuyu/plugin-services";
import { SettingsInlineConfirm } from "../../../components/settings/SettingsInlineConfirm";
import { SettingsSwitch } from "../../../components/settings/SettingsSwitch";
import { useFlash } from "../../../components/settings/useFlash";
import { useErrorText, useLocale, useTranslation } from "../../../i18n";
import { revealActionFile, saveActionFile } from "../api.ts";
import { actionFileText, exportFileName, shareLinkOf } from "../share.ts";
import { ActionShortcut } from "./ActionShortcut";
import { isLocalId, textOf } from "./draft.ts";
import { actionsClient } from "./useActionList.ts";

export function ActionGlyph({ icon }: { icon: unknown }) {
  if (typeof icon === "string" && icon.startsWith("emoji:")) return <span className="actions-glyph actions-glyph--text">{icon.slice(6)}</span>;
  if (typeof icon === "string" && icon.startsWith("text:")) return <span className="actions-glyph actions-glyph--text">{icon.slice(5)}</span>;
  return (
    <span className="actions-glyph">
      <Workflow size={16} strokeWidth={1.9} aria-hidden="true" />
    </span>
  );
}

export function ActionRow({ entry, command, onOpen }: { entry: ActionEntry; command: CommandItem | null; onOpen: (trial: boolean) => void }) {
  const t = useTranslation().settings.actions;
  const errorText = useErrorText();
  const { locale } = useLocale();
  const lang = locale === "en" ? "en" : "zh-CN";
  const switchId = useId();
  const [done, flashDone] = useFlash<"file" | "link">();
  const [error, setError] = useState<string | null>(null);
  const title = textOf(entry.doc.title, lang) || entry.id;
  const description = textOf(entry.doc.description, lang);
  const local = isLocalId(entry.id);
  const fail = (failure: unknown) => setError(errorText(failure));

  const exportFile = () => {
    setError(null);
    void saveActionFile(exportFileName(textOf(entry.doc.title, lang), entry.id), actionFileText(entry.doc))
      .then((path) => {
        flashDone("file");
        void revealActionFile(path).catch(() => undefined);
      })
      .catch(fail);
  };

  const copyLink = () => {
    setError(null);
    void shareLinkOf(entry.doc)
      .then((link) => {
        if (!link) return setError(t.share.linkTooLong);
        return navigator.clipboard.writeText(link).then(() => flashDone("link"));
      })
      .catch(fail);
  };

  return (
    <div className="actions-row" data-action-id={entry.id} data-enabled={entry.enabled ? "true" : "false"}>
      <div className="actions-row__main">
        <ActionGlyph icon={entry.doc.icon} />
        <div className="actions-row__text">
          <span className="actions-row__title">{title}</span>
          {description ? <span className="actions-row__description">{description}</span> : null}
          <span className="actions-row__tags">
            <span className={`actions-tag actions-tag--${entry.summary.risk}`} data-risk={entry.summary.risk}>
              {t.risk[entry.summary.risk]}
            </span>
            {entry.summary.surfaces
              .filter((surface): surface is keyof typeof t.surfaces => surface in t.surfaces)
              .map((surface) => (
                <span key={surface} className="actions-tag">
                  {t.surfaces[surface]}
                </span>
              ))}
            {entry.imported ? (
              <span className="actions-tag actions-tag--warn" data-unreviewed="true" title={t.share.unreviewedHint}>
                {t.share.unreviewed}
              </span>
            ) : null}
            {!local ? <span className="actions-tag">{t.readOnly}</span> : null}
            {!entry.available ? <span className="actions-tag actions-tag--warn">{t.unavailable}</span> : null}
            {entry.missingSecrets.length > 0 ? <span className="actions-tag actions-tag--warn">{t.missingSecrets(entry.missingSecrets.join(", "))}</span> : null}
          </span>
        </div>
        <SettingsSwitch
          id={switchId}
          checked={entry.enabled}
          disabled={!entry.available}
          ariaLabel={t.enable(title)}
          onChange={(enabled) => {
            setError(null);
            void actionsClient.setEnabled({ id: entry.id, enabled }).catch(fail);
          }}
        />
      </div>
      <div className="actions-row__buttons">
        <ActionShortcut entry={entry} command={command} />
        <button className="actions-btn actions-btn--sm" type="button" data-action="run" disabled={!entry.available} onClick={() => onOpen(true)}>
          {t.run}
        </button>
        <button className="actions-btn actions-btn--sm" type="button" data-action="edit" onClick={() => onOpen(false)}>
          {local ? t.edit : t.view}
        </button>
        <button className="actions-btn actions-btn--sm actions-btn--ghost" type="button" data-action="export" onClick={exportFile}>
          {done === "file" ? t.share.exportedFile : t.share.exportFile}
        </button>
        <button className="actions-btn actions-btn--sm actions-btn--ghost" type="button" data-action="link" onClick={copyLink}>
          {done === "link" ? t.share.linkCopied : t.share.copyLink}
        </button>
        <SettingsInlineConfirm confirmLabel={t.removeConfirm} hint={t.removeHint} onConfirm={() => void actionsClient.remove({ id: entry.id }).catch(fail)}>
          {t.remove}
        </SettingsInlineConfirm>
      </div>
      {error ? (
        <p className="actions-row__error" role="alert">
          {error}
        </p>
      ) : null}
    </div>
  );
}
