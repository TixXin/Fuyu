import { useState } from "react";
import { ShieldAlert, SquareTerminal } from "lucide-react";
import type { ActionConfirmInfo } from "@fuyu/plugin-services";
import { useTranslation } from "../../../i18n";
import { authorLine, textOf, type Lang } from "./runModel.ts";

type ActionConfirmProps = {
  title: string;
  confirm: ActionConfirmInfo;
  lang: Lang;
  onAllow: (always: boolean) => void;
  onCancel: () => void;
};

export function ActionConfirm({ title, confirm, lang, onAllow, onCancel }: ActionConfirmProps) {
  const t = useTranslation().actions;
  const [always, setAlways] = useState(false);
  const high = confirm.risk === "high";
  const heading = t.confirm[confirm.reason](title);
  const Icon = high ? SquareTerminal : ShieldAlert;
  const author = authorLine(confirm, lang, t.confirm);
  return (
    <section className="action-prompt" data-kind="confirm" data-reason={confirm.reason} data-risk={confirm.risk} role="alertdialog" aria-label={heading}>
      <h3 className="action-prompt__title">
        <Icon size={14} strokeWidth={2} aria-hidden="true" />
        <span>{heading}</span>
      </h3>
      <span className="action-prompt__risk">{high ? t.confirm.risk.high : confirm.reason === "typing" ? t.confirm.risk.typing : t.confirm.risk.medium}</span>
      {author && <span className="action-prompt__label" data-by={confirm.by?.plugin}>{author}</span>}
      {confirm.sentences.length > 0 && (
        <div className="action-prompt__block">
          <span className="action-prompt__label">{t.confirm.willDo}</span>
          <ul className="action-prompt__sentences">
            {confirm.sentences.map((sentence, index) => <li key={index}>{textOf(sentence, lang)}</li>)}
          </ul>
        </div>
      )}
      {confirm.commands.length > 0 && (
        <div className="action-prompt__block">
          <span className="action-prompt__label">{t.confirm.commands}</span>
          {confirm.commands.map((line, index) => <code key={index} className="action-prompt__command">{line}</code>)}
        </div>
      )}
      {confirm.typed.length > 0 && (
        <div className="action-prompt__block">
          <span className="action-prompt__label">{t.confirm.typed}</span>
          {confirm.typed.map((line, index) => <code key={index} className="action-prompt__command">{line}</code>)}
        </div>
      )}
      {high && (
        <label className="action-prompt__check action-prompt__always">
          <input type="checkbox" checked={always} onChange={(event) => setAlways(event.target.checked)} />
          <span>{t.confirm.always}</span>
        </label>
      )}
      <div className="action-prompt__buttons">
        <button type="button" className="action-prompt__button" onClick={onCancel}>{t.cancel}</button>
        <button type="button" className="action-prompt__button action-prompt__button--primary" autoFocus onClick={() => onAllow(high && always)}>{t.confirm.allow}</button>
      </div>
    </section>
  );
}
