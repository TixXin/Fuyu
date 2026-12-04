import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { RefreshCw, RotateCcw, Trash2, X } from "lucide-react";
import { useErrorText, useTranslation } from "../../i18n";
import { visibilityInterval } from "../../lib/useVisibilityInterval";
import type { InstalledEntry } from "./pluginEntries";
import { devLogClock, type DevLogLine, type DevPluginTools } from "./pluginDevLog.ts";
import { PluginLogo } from "./PluginLogo";
import { PluginMarketDialog } from "./PluginMarketDialog";
import "./PluginDevLog.css";

const REFRESH_MS = 2000;

export function PluginDevLogModal({ entry, tools, onReload, onClose }: { entry: InstalledEntry; tools: DevPluginTools; onReload: () => void; onClose: () => void }) {
  const text = useTranslation().settings.pluginHost.page.devTools;
  const errorText = useErrorText();
  const [lines, setLines] = useState<DevLogLine[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const list = useRef<HTMLOListElement>(null);
  const pinned = useRef(true);

  const read = useCallback(() => {
    void tools
      .read(entry.id)
      .then((next) => {
        setLines(next);
        setError(null);
      })
      .catch((failure: unknown) => setError(`${text.failed}: ${errorText(failure)}`));
  }, [entry.id, errorText, text.failed, tools]);

  useEffect(() => {
    read();
    return visibilityInterval(read, REFRESH_MS);
  }, [read]);

  useLayoutEffect(() => {
    const element = list.current;
    if (element && pinned.current) element.scrollTop = element.scrollHeight;
  }, [lines]);

  const clear = () => {
    void tools
      .clear(entry.id)
      .then(() => setLines([]))
      .catch((failure: unknown) => setError(errorText(failure)));
  };

  return (
    <PluginMarketDialog label={text.title(entry.title)} size="wide" onClose={onClose} data={{ "data-dev-log": entry.id }}>
      <div className="plugin-dialog__head">
        <PluginLogo sources={entry.icons} title={entry.title} />
        <div className="plugin-dialog__heading">
          <span className="plugin-dialog__title market-dialog__title">{text.title(entry.title)}</span>
          <span className="plugin-dialog__sub">{text.sub}</span>
        </div>
        <div className="plugin-dialog__head-actions">
          <button className="plugin-icon-btn" type="button" aria-label={text.close} title={text.close} onClick={onClose}>
            <X size={15} strokeWidth={2.2} aria-hidden="true" />
          </button>
        </div>
      </div>
      <div className="plugin-dialog__body plugin-devlog__body">
        {error ? <p className="plugin-callout plugin-callout--bad" role="alert">{error}</p> : null}
        {lines && lines.length === 0 ? <p className="plugin-devlog__empty" data-dev-log-empty>{text.empty}</p> : null}
        {lines && lines.length > 0 ? (
          <ol
            ref={list}
            className="plugin-devlog__list market-mono"
            onScroll={(event) => {
              const element = event.currentTarget;
              pinned.current = element.scrollHeight - element.scrollTop - element.clientHeight < 24;
            }}
          >
            {lines.map((line, index) => (
              <li key={`${line.at}-${index}`} className={`plugin-devlog__line plugin-devlog__line--${line.level}`} data-level={line.level} data-kind={line.kind}>
                <span className="plugin-devlog__time">{devLogClock(line.at)}</span>
                <span className="plugin-devlog__tag">{line.kind === "log" ? line.level : line.kind}</span>
                <span className="plugin-devlog__text">{line.window ? <span className="plugin-devlog__window">({line.window}) </span> : null}{line.text}</span>
              </li>
            ))}
          </ol>
        ) : null}
      </div>
      <div className="plugin-dialog__foot">
        <button className="plugin-btn" type="button" data-action="dev-log-clear" disabled={!lines || lines.length === 0} onClick={clear}>
          <Trash2 size={13} strokeWidth={2.2} aria-hidden="true" />
          {text.clear}
        </button>
        <button className="plugin-btn" type="button" data-action="dev-log-refresh" onClick={read}>
          <RefreshCw size={13} strokeWidth={2.2} aria-hidden="true" />
          {text.refresh}
        </button>
        <span className="plugin-dialog__grow" />
        <button className="plugin-btn plugin-btn--primary" type="button" data-action="dev-log-reload" title={text.reloadTitle} onClick={onReload}>
          <RotateCcw size={13} strokeWidth={2.2} aria-hidden="true" />
          {text.reload}
        </button>
      </div>
    </PluginMarketDialog>
  );
}
