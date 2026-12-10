import { useTranslation } from "../../i18n";
import { SPLIT_MODES, type SplitMode, type SplitResult } from "./splitText";
import "./ClipboardQueue.css";

const SHOWN = 50;

export function ClipboardSplitPage({ mode, result, onMode, onAdd }: {
  mode: SplitMode;
  result: SplitResult;
  onMode: (mode: SplitMode) => void;
  onAdd: () => void;
}) {
  const text = useTranslation().clipboard.popup.queue;
  const { parts, more, error } = result;
  const status = error ? text.badRegex : parts.length === 0 ? text.none : more > 0 ? `${text.parts(parts.length + more)} · ${text.more(more)}` : text.parts(parts.length);
  return (
    <div className="clipboard-split">
      <div className="clipboard-split__modes" role="group" aria-label={text.splitTitle}>
        {SPLIT_MODES.map((option) => (
          <button key={option} type="button" tabIndex={-1} className="clipboard-split__mode" aria-pressed={option === mode} onClick={() => onMode(option)}>
            {text.modes[option]}
          </button>
        ))}
      </div>
      <span className={`clipboard-split__status${error ? " clipboard-split__status--error" : ""}`} role="status">{status}</span>
      {parts.length > 0 && (
        <ol className="clipboard-split__parts">
          {parts.slice(0, SHOWN).map((part, index) => <li key={index}>{part}</li>)}
          {parts.length > SHOWN && <li>…</li>}
        </ol>
      )}
      <div className="clipboard-split__foot">
        <span><kbd>Tab</kbd> {text.nextMode}</span>
        <button type="button" tabIndex={-1} className="clipboard-queue__button clipboard-split__add" disabled={parts.length === 0} onClick={onAdd}>
          <kbd>↵</kbd>{text.addParts(parts.length)}
        </button>
      </div>
    </div>
  );
}
