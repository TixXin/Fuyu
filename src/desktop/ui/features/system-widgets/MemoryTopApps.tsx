import { useCallback, useEffect, useRef, useState } from "react";
import { ArrowLeft, RefreshCw, Sparkles } from "lucide-react";
import { useErrorText, useTranslation } from "../../i18n";
import {
  getTopMemoryApps,
  trimMemoryApps,
  type TopMemoryApp,
  type TopMemoryAppsSnapshot,
} from "./api";
import { formatMemoryBytes } from "./memoryFormat";
import { useWholeRows } from "./useWholeRows";
import "./memoryTopApps.css";

type PendingConfirm = { kind: "all" } | { kind: "app"; key: string; name: string };

export function MemoryTopApps({ onBack }: { onBack?: () => void }) {
  const t = useTranslation().islandWidgets.system.memoryTop;
  const errorText = useErrorText();
  const rootRef = useRef<HTMLDivElement>(null);
  const listRef = useRef<HTMLUListElement>(null);
  useWholeRows(rootRef, listRef);
  const [snapshot, setSnapshot] = useState<TopMemoryAppsSnapshot | null>(null);
  const [loading, setLoading] = useState(true);
  const [pending, setPending] = useState<PendingConfirm | null>(null);
  const [trimming, setTrimming] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(async () => {
    setLoading(true);
    try {
      const next = await getTopMemoryApps();
      setSnapshot(next);
      setError(null);
    } catch (reason) {
      setError(errorText(reason));
    } finally {
      setLoading(false);
    }
  }, [errorText]);

  useEffect(() => {
    void load();
  }, [load]);

  const runTrim = async (target: PendingConfirm) => {
    if (trimming) return;
    setTrimming(true);
    setPending(null);
    setError(null);
    setNotice(null);
    try {
      const result = await trimMemoryApps(target.kind === "app" ? target.key : null);
      setNotice(
        result.freedBytes > 0
          ? t.freed(formatMemoryBytes(result.freedBytes), result.trimmedProcesses)
          : t.compact,
      );
      await load();
    } catch (reason) {
      setError(errorText(reason));
    } finally {
      setTrimming(false);
    }
  };

  const apps: TopMemoryApp[] = snapshot?.apps ?? [];
  const canTrimAny = Boolean(snapshot?.trimSupported && (snapshot.reclaimableCount > 0 || apps.some((app) => app.canTrim)));

  return (
    <div ref={rootRef} className="sys-mem-top" data-memory-top="open">
      <div className="sys-mem-top__bar">
        {onBack ? (
          <button className="sys-mem-top__icon-btn" type="button" data-action="close-memory-top" aria-label={t.back} title={t.back} onClick={onBack}>
            <ArrowLeft size={12} strokeWidth={2.2} aria-hidden="true" />
          </button>
        ) : null}
        <span className="sys-mem-top__title">{t.title}</span>
        <div className="sys-mem-top__bar-actions">
          {snapshot?.trimSupported ? (
            <button
              className="sys-mem-top__btn sys-mem-top__btn--accent"
              type="button"
              data-action="trim-all-memory"
              disabled={trimming || !canTrimAny}
              onClick={() => setPending({ kind: "all" })}
            >
              <Sparkles size={11} strokeWidth={2.2} aria-hidden="true" />
              {trimming ? t.trimming : t.trimAll}
            </button>
          ) : null}
          <button
            className="sys-mem-top__icon-btn"
            type="button"
            data-action="refresh-memory-top"
            aria-label={t.refresh}
            title={t.refresh}
            disabled={loading || trimming}
            onClick={() => void load()}
          >
            <RefreshCw size={11} strokeWidth={2.2} aria-hidden="true" />
          </button>
        </div>
      </div>

      {pending ? (
        <div className="sys-mem-top__confirm" role="alertdialog" data-memory-trim-confirm={pending.kind === "app" ? pending.key : "all"}>
          <span className="sys-mem-top__confirm-text">
            {pending.kind === "all" ? t.confirmAll : t.confirmOne(pending.name)}
          </span>
          <div className="sys-mem-top__confirm-actions">
            <button className="sys-mem-top__btn sys-mem-top__btn--accent" type="button" data-action="confirm-trim-memory" onClick={() => void runTrim(pending)}>
              {t.confirm}
            </button>
            <button className="sys-mem-top__btn" type="button" data-action="cancel-trim-memory" onClick={() => setPending(null)}>
              {t.cancel}
            </button>
          </div>
        </div>
      ) : null}

      {error ? (
        <p className="sys-mem-top__error" role="alert" data-memory-top-error>
          {error}
        </p>
      ) : null}

      {notice ? (
        <p className="sys-mem-top__notice" role="status" data-memory-top-notice>
          {notice}
        </p>
      ) : null}

      {loading && !snapshot ? (
        <p className="sys-mem-top__empty">{t.loading}</p>
      ) : apps.length === 0 ? (
        <p className="sys-mem-top__empty">{t.empty}</p>
      ) : (
        <ul ref={listRef} className="sys-mem-top__list">
          {apps.map((app) => {
            const own = app.protected === "selfApp";
            const name = own ? t.selfName : app.name;
            return (
              <li key={app.key} className="sys-mem-top__row" data-memory-app={app.key} data-memory-protected={app.protected ?? undefined}>
                <span className="sys-mem-top__name" title={own ? t.selfHint : name}>
                  {name}
                  {app.processCount > 1 ? <small>×{app.processCount}</small> : null}
                </span>
                <span className="sys-mem-top__bytes">{formatMemoryBytes(app.memoryBytes)}</span>
                {snapshot?.trimSupported && app.canTrim ? (
                  <button
                    className="sys-mem-top__btn"
                    type="button"
                    data-action="trim-app-memory"
                    disabled={trimming}
                    onClick={() => setPending({ kind: "app", key: app.key, name })}
                  >
                    {t.trimOne}
                  </button>
                ) : app.protected && (own || snapshot?.trimSupported) ? (
                  <span className="sys-mem-top__tag" data-memory-protected-tag={app.protected}>
                    {t.protectedLabels[app.protected]}
                  </span>
                ) : null}
              </li>
            );
          })}
        </ul>
      )}
    </div>
  );
}
