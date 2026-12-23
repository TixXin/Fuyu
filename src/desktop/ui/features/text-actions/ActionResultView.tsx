import { Copy } from "lucide-react";
import { AiSourceBadge } from "../../components/ai-source/AiSourceBadge";
import { Markdown } from "../../components/markdown/Markdown";
import { useErrorText, useTranslation } from "../../i18n";
import { openResultLink } from "./api.ts";
import type { ActionResult } from "./useTextActionRun.ts";

const MARKDOWN_OPTIONS = { breaks: true, autolink: true } as const;

export function ActionResultView({ result, label, copy, openTranslationSettings }: {
  result: ActionResult;
  label: string;
  copy: (text: string) => void;
  openTranslationSettings: () => void;
}) {
  const t = useTranslation().ai;
  const errorText = useErrorText();
  const failure = result.state === "failed" ? result.failure : null;
  return (
    <section className="text-actions__result" data-state={result.state} aria-label={t.actions.result}>
      <header className="text-actions__result-head">
        <span className="text-actions__result-label">{label}</span>
        {result.local !== null && <AiSourceBadge local={result.local} />}
        {result.state === "done" && result.text && (
          <button type="button" className="text-actions__copy" onClick={() => copy(result.text)}>
            <Copy size={12} strokeWidth={1.9} absoluteStrokeWidth aria-hidden="true" />
            <span>{t.actions.copy}</span>
          </button>
        )}
      </header>
      {result.text && (
        <div className="text-actions__answer" aria-busy={result.state === "running"}>
          {result.markdown ? <Markdown text={result.text} onOpenLink={openResultLink} options={MARKDOWN_OPTIONS} /> : <p className="text-actions__plain">{result.text}</p>}
        </div>
      )}
      {result.state === "running" && !result.text && <p className="text-actions__working" role="status">{t.actions.working}</p>}
      {failure && (
        failure.kind === "notConfigured" ? (
          <div className="text-actions__failure text-actions__failure--setup" role="alert">
            <span>{t.ask.notConfigured}</span>
            <button type="button" className="text-actions__link" onClick={openTranslationSettings}>{t.ask.openSettings}</button>
          </div>
        ) : (
          <div className="text-actions__failure" role="alert">{failure.kind === "off" ? t.actions.translationOff : errorText(failure.error)}</div>
        )
      )}
    </section>
  );
}
