import { useState } from "react";
import { formatNumber, formatPlain } from "../format.ts";
import { MAX_PAPER_LENGTH } from "../model.ts";
import { evaluatePaper } from "../paper.ts";
import { text } from "../text.ts";
import { Note, copyText } from "../ui.tsx";
import type { PrefsApi } from "../usePrefs.ts";

const MIN_LINES = 6;

export function PaperPanel({ api }: { api: PrefsApi }) {
  const [copied, setCopied] = useState<number | null>(null);
  const { paper } = api.prefs;
  const { digits } = api.prefs.settings;
  const lines = evaluatePaper(paper);

  const write = (next: string) => {
    setCopied(null);
    api.update({ paper: next });
  };

  const copy = (index: number, value: number) => {
    void copyText(formatPlain(value, digits)).then((done) => setCopied(done ? index : null));
  };

  return (
    <div className="fuyu-calc__panel">
      <div className="fuyu-calc__paper">
        <textarea
          className="fuyu-calc__paper-input"
          value={paper}
          rows={Math.max(MIN_LINES, lines.length)}
          wrap="off"
          maxLength={MAX_PAPER_LENGTH}
          placeholder={text.paper.placeholder}
          spellCheck={false}
          aria-label={text.tabs.paper}
          onChange={(event) => write(event.target.value)}
        />
        <ol className="fuyu-calc__paper-results" onMouseLeave={() => setCopied(null)}>
          {lines.map(({ expr, value }, index) => (
            <li key={index} className="fuyu-calc__paper-line">
              {value !== null ? (
                <button
                  type="button"
                  className={copied === index ? "fuyu-calc__paper-value is-copied" : "fuyu-calc__paper-value"}
                  title={copied === index ? text.copied : `${formatNumber(value, digits)} · ${text.copy}`}
                  aria-label={`${expr} = ${formatNumber(value, digits)} · ${text.copy}`}
                  onClick={() => copy(index, value)}
                >
                  {copied === index ? text.copied : `= ${formatNumber(value, digits)}`}
                </button>
              ) : (
                expr && (
                  <span className="fuyu-calc__paper-pending" title={text.calc.error}>
                    …
                  </span>
                )
              )}
            </li>
          ))}
        </ol>
      </div>
      <div className="fuyu-calc__paper-foot">
        <Note>{text.paper.hint}</Note>
        {paper && (
          <button type="button" className="fuyu-calc__link" onClick={() => write("")}>
            {text.calc.clear}
          </button>
        )}
      </div>
    </div>
  );
}
