import { ArrowLeft, Copy, Save } from "lucide-react";
import type { ActionEntry } from "@fuyu/plugin-services";
import { SettingsInlineConfirm } from "../../../components/settings/SettingsInlineConfirm";
import { useErrorText, useLocale, useTranslation } from "../../../i18n";
import { ActionBasics } from "./ActionBasics";
import { ActionJsonEditor } from "./ActionJsonEditor";
import { ActionGlyph } from "./ActionRow";
import { ActionSecrets } from "./ActionSecrets";
import { ActionSteps } from "./ActionSteps";
import { ActionSummaryPanel } from "./ActionSummaryPanel";
import { ActionTrialRun } from "./ActionTrialRun";
import { copyAsLocal, groupProblems, inputOf, isLocalId, textOf, toDraft, type DraftDoc } from "./draft.ts";
import { useActionDraft, type DraftMode } from "./useActionDraft.ts";

const MODES: readonly DraftMode[] = ["form", "json"];

export function ActionEditor({
  initial,
  isNew,
  entry,
  focusTrial,
  onClose,
  onOpen,
}: {
  initial: DraftDoc;
  isNew: boolean;
  entry: ActionEntry | null;
  focusTrial: boolean;
  onClose: () => void;
  onOpen: (doc: DraftDoc, isNew: boolean) => void;
}) {
  const t = useTranslation().settings.actions;
  const errorText = useErrorText();
  const { locale } = useLocale();
  const lang = locale === "en" ? "en" : "zh-CN";
  const draft = useActionDraft(initial, isNew);
  const readOnly = !isLocalId(initial.id);
  const failedProblems = draft.save.phase === "failed" ? draft.save.problems : [];
  const problems = draft.check && !draft.check.ok ? draft.check.errors : failedProblems;
  const grouped = groupProblems(problems);
  const stepProblems = [...grouped.steps.values()].reduce((sum, list) => sum + list.length, 0);
  const valid = draft.check?.ok === true;
  const canSave = !readOnly && valid && draft.dirty && draft.save.phase !== "saving";
  const formDoc = draft.mode === "form" ? draft.doc : draft.value ? toDraft(draft.value) : draft.doc;
  const title = textOf(formDoc.title, lang) || t.templates.blank.title;
  const secrets = entry?.summary.secrets ?? [];

  const prepare = async () => {
    if (readOnly || (!draft.dirty && entry)) return true;
    if (!valid) return false;
    return (await draft.persist()) !== null;
  };
  const blocked = !valid ? t.saveFirst : readOnly && !entry ? t.saveFirst : null;
  const saveLabel = draft.save.phase === "saving" ? t.saving : draft.save.phase === "saved" && !draft.dirty ? t.saved : t.save;

  return (
    <div className="actions-page actions-editor" data-actions-view="editor" data-read-only={readOnly ? "true" : "false"}>
      <div className="actions-editor__bar">
        {draft.dirty && !isNew ? (
          <SettingsInlineConfirm confirmLabel={t.discard} hint={t.unsaved} tone="accent" onConfirm={onClose}>
            <ArrowLeft size={14} strokeWidth={2.2} aria-hidden="true" />
            {t.back}
          </SettingsInlineConfirm>
        ) : (
          <button className="actions-btn actions-btn--ghost" type="button" data-action="back" onClick={onClose}>
            <ArrowLeft size={14} strokeWidth={2.2} aria-hidden="true" />
            {t.back}
          </button>
        )}
        <span className="actions-editor__name">
          <ActionGlyph icon={formDoc.icon} />
          <span className="actions-editor__title">{title}</span>
          {readOnly ? <span className="actions-tag">{t.readOnly}</span> : null}
        </span>
        <span className="actions-editor__tools">
          <span className="actions-segment" role="group" aria-label={`${t.modeForm} / ${t.modeJson}`}>
            {MODES.map((mode) => (
              <button key={mode} className={draft.mode === mode ? "actions-segment__item actions-segment__item--active" : "actions-segment__item"} type="button" aria-pressed={draft.mode === mode} data-mode={mode} onClick={() => draft.setMode(mode)}>
                {mode === "form" ? t.modeForm : t.modeJson}
              </button>
            ))}
          </span>
          {readOnly ? (
            <button className="actions-btn actions-btn--primary" type="button" data-action="copy" onClick={() => onOpen(copyAsLocal(formDoc, lang, t.copySuffix), true)}>
              <Copy size={13} strokeWidth={2.2} aria-hidden="true" />
              {t.copyToEdit}
            </button>
          ) : (
            <button className="actions-btn actions-btn--primary" type="button" data-action="save" disabled={!canSave} onClick={() => void draft.persist()}>
              <Save size={13} strokeWidth={2.2} aria-hidden="true" />
              {saveLabel}
            </button>
          )}
        </span>
      </div>
      {readOnly ? <p className="actions-page__notice">{t.readOnlyHint}</p> : null}
      {draft.save.phase === "failed" ? (
        <p className="actions-page__error" role="alert">
          {t.saveFailed(errorText(draft.save.failure))}
        </p>
      ) : null}
      <ActionSummaryPanel check={draft.check} other={grouped.other} stepProblems={stepProblems} />
      {draft.mode === "json" ? (
        <ActionJsonEditor text={draft.jsonText} error={draft.jsonError} readOnly={readOnly} onChange={draft.editJson} />
      ) : (
        <>
          <ActionBasics doc={draft.doc} problems={grouped.other} readOnly={readOnly} update={draft.update} />
          <ActionSteps doc={draft.doc} problems={grouped} readOnly={readOnly} update={draft.update} />
        </>
      )}
      {secrets.length > 0 ? <ActionSecrets actionId={initial.id} names={secrets} /> : null}
      <ActionTrialRun actionId={initial.id} steps={formDoc.steps} needsInput={inputOf(formDoc) === "text"} blocked={blocked} focus={focusTrial} prepare={prepare} />
    </div>
  );
}
