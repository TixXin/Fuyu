import { ShieldAlert, ShieldCheck } from "lucide-react";
import { useLocale, useTranslation } from "../../../i18n";
import type { ActionCheck, ActionProblem } from "./validator.ts";

export function ActionSummaryPanel({ check, other, stepProblems }: { check: ActionCheck | null; other: readonly ActionProblem[]; stepProblems: number }) {
  const t = useTranslation().settings.actions;
  const { locale } = useLocale();
  const lang = locale === "en" ? "en" : "zh-CN";
  const total = other.length + stepProblems;

  if (!check || !check.ok || total > 0) {
    return (
      <section className="actions-summary actions-summary--invalid" data-summary="invalid" aria-live="polite">
        <div className="actions-summary__head">
          <ShieldAlert size={16} strokeWidth={2} aria-hidden="true" />
          <span className="actions-summary__title">{t.summaryProblems(Math.max(total, 1))}</span>
        </div>
        {other.length > 0 ? (
          <ul className="actions-summary__list">
            {other.map((problem, at) => (
              <li key={at}>
                {problem.path ? <code>{problem.path}</code> : null} {problem.message}
              </li>
            ))}
          </ul>
        ) : null}
        {stepProblems > 0 ? <p className="actions-summary__caption">{t.summaryStepProblems}</p> : null}
      </section>
    );
  }

  const { summary } = check;
  return (
    <section className={`actions-summary actions-summary--${summary.risk}`} data-summary={summary.risk} aria-live="polite">
      <div className="actions-summary__head">
        <ShieldCheck size={16} strokeWidth={2} aria-hidden="true" />
        <span className="actions-summary__title">{t.summaryTitle}</span>
        <span className={`actions-tag actions-tag--${summary.risk}`}>{t.summaryRisk(t.risk[summary.risk])}</span>
      </div>
      <ul className="actions-summary__list">
        {summary.sentences.map((sentence, at) => (
          <li key={at}>{sentence[lang]}</li>
        ))}
      </ul>
      {summary.commands.length > 0 ? (
        <pre className="actions-summary__commands">{summary.commands.map((command) => command.line).join("\n")}</pre>
      ) : null}
      {check.warnings.length > 0 ? (
        <div className="actions-summary__warnings">
          <span className="actions-summary__caption">{t.summaryWarnings}</span>
          <ul className="actions-summary__list">
            {check.warnings.map((problem, at) => (
              <li key={at}>
                {problem.path ? <code>{problem.path}</code> : null} {problem.message}
              </li>
            ))}
          </ul>
        </div>
      ) : null}
    </section>
  );
}
