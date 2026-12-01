import { useEffect, useId, useRef, type KeyboardEvent } from "react";
import { ShieldAlert, Store } from "lucide-react";
import { useErrorText, useLocale, useTranslation } from "../../../i18n";
import { ActionGlyph } from "./ActionRow";
import { ActionSummaryPanel } from "./ActionSummaryPanel";
import { isLocalId, textOf } from "./draft.ts";
import type { ImportOffer } from "./importOffer.ts";
import "./ActionImport.css";

export function ActionImportDialog({
  offer,
  busy,
  failure,
  onAccept,
  onDismiss,
}: {
  offer: ImportOffer;
  busy: boolean;
  failure: unknown;
  onAccept: () => void;
  onDismiss: () => void;
}) {
  const t = useTranslation().settings.actions;
  const errorText = useErrorText();
  const { locale } = useLocale();
  const lang = locale === "en" ? "en" : "zh-CN";
  const titleId = useId();
  const cancelRef = useRef<HTMLButtonElement>(null);

  useEffect(() => cancelRef.current?.focus(), [offer]);

  const close = () => {
    if (!busy) onDismiss();
  };
  const keys = (event: KeyboardEvent) => {
    if (event.key === "Escape") {
      event.stopPropagation();
      close();
    }
  };

  if (offer.kind === "install") {
    return (
      <div className="actions-import__backdrop" onMouseDown={(event) => event.target === event.currentTarget && close()}>
        <div className="actions-import" role="dialog" aria-modal="true" aria-labelledby={titleId} data-import="install" onKeyDown={keys}>
          <div className="actions-import__head">
            <span className="actions-glyph">
              <Store size={16} strokeWidth={1.9} aria-hidden="true" />
            </span>
            <div className="actions-import__heading">
              <span id={titleId} className="actions-import__title">
                {t.share.marketTitle}
              </span>
              <code className="actions-import__id">{offer.id}</code>
            </div>
          </div>
          <p className="actions-import__text">{t.share.marketBody(offer.id)}</p>
          <div className="actions-import__buttons">
            <button ref={cancelRef} className="actions-btn" type="button" data-action="dismiss" onClick={close}>
              {t.share.gotIt}
            </button>
          </div>
        </div>
      </div>
    );
  }

  const { check, doc, replaces } = offer;
  const title = doc ? textOf(doc.title, lang) || String(doc.id) : t.share.invalidTitle;
  const source = offer.fileName ? t.share.fromFile(offer.fileName) : t.share.fromLink;
  const replacedTitle = replaces ? textOf(replaces.doc.title, lang) || replaces.id : null;

  return (
    <div className="actions-import__backdrop" onMouseDown={(event) => event.target === event.currentTarget && close()}>
      <div className="actions-import" role="dialog" aria-modal="true" aria-labelledby={titleId} data-import={check.ok ? "ready" : "invalid"} data-from={offer.from} onKeyDown={keys}>
        <div className="actions-import__head">
          {doc ? <ActionGlyph icon={doc.icon} /> : <ShieldAlert className="actions-import__bad" size={18} strokeWidth={1.9} aria-hidden="true" />}
          <div className="actions-import__heading">
            <span className="actions-import__kicker">{t.share.dialogTitle}</span>
            <span id={titleId} className="actions-import__title">
              {title}
            </span>
            <span className="actions-import__source">
              {doc ? <code className="actions-import__id">{String(doc.id)}</code> : null}
              <span>{source}</span>
            </span>
          </div>
        </div>
        <div className="actions-import__body">
          {check.ok ? (
            <p className="actions-import__warning" role="note" data-warning="unreviewed">
              <ShieldAlert size={15} strokeWidth={2} aria-hidden="true" />
              <span>{t.share.warning}</span>
            </p>
          ) : null}
          {replacedTitle ? <p className="actions-import__text" data-replaces={replaces?.id}>{t.share.replaces(replacedTitle)}</p> : null}
          {doc && !isLocalId(String(doc.id)) ? <p className="actions-import__text">{t.share.readOnlyNote}</p> : null}
          <ActionSummaryPanel check={check} other={check.ok ? [] : check.errors} stepProblems={0} />
          {failure ? (
            <p className="actions-page__error" role="alert">
              {errorText(failure)}
            </p>
          ) : null}
        </div>
        <div className="actions-import__buttons">
          <button ref={cancelRef} className="actions-btn actions-btn--ghost" type="button" data-action="cancel" disabled={busy} onClick={close}>
            {t.share.cancel}
          </button>
          {check.ok ? (
            <button className="actions-btn actions-btn--primary" type="button" data-action="import" disabled={busy} onClick={onAccept}>
              {busy ? t.share.importing : t.share.confirm}
            </button>
          ) : null}
        </div>
      </div>
    </div>
  );
}
