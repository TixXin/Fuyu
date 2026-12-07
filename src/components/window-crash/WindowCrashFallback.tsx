import { useEffect, useRef, useState } from "react";
import { Check, Copy, ExternalLink, FileText, Power, RotateCw } from "lucide-react";
import { useLocale, useTranslation } from "../../i18n";
import "./WindowCrashFallback.css";

export type WindowCrashVariant = "island" | "window";

export type WindowCrashActions = {
  reload: () => void;
  autoReload: () => void;
  restart: () => void;
  openLog: () => void;
  close: () => void;
  copySummary?: () => Promise<boolean> | boolean;
  reportIssue?: (locale: "zh-CN" | "en", message: string) => void;
};

type WindowCrashFallbackProps = {
  variant: WindowCrashVariant;
  retried: boolean;
  dev: boolean;
  message: string;
  retryAfterMs?: number;
  actions: WindowCrashActions;
};

export function WindowCrashFallback({ variant, retried, dev, message, retryAfterMs, actions }: WindowCrashFallbackProps) {
  const { locale } = useLocale();
  const t = useTranslation();
  const text = t.common.crash;
  const [busy, setBusy] = useState<"reload" | "restart" | null>(null);
  const [copied, setCopied] = useState(false);
  const copyTimer = useRef<number | null>(null);
  const { autoReload } = actions;

  useEffect(() => () => {
    if (copyTimer.current !== null) window.clearTimeout(copyTimer.current);
  }, []);

  useEffect(() => {
    if (variant !== "island" || retryAfterMs === undefined) return;
    const timer = window.setTimeout(autoReload, retryAfterMs);
    return () => window.clearTimeout(timer);
  }, [variant, retryAfterMs, autoReload]);

  const handleCopy = () => {
    if (!actions.copySummary) return;
    void Promise.resolve(actions.copySummary()).then((ok) => {
      if (!ok) return;
      setCopied(true);
      if (copyTimer.current !== null) window.clearTimeout(copyTimer.current);
      copyTimer.current = window.setTimeout(() => setCopied(false), 1800);
    });
  };

  const restarts = retried && !dev;
  const run = () => {
    setBusy(restarts ? "restart" : "reload");
    if (restarts) actions.restart();
    else actions.reload();
  };
  const primaryLabel = busy === "restart" ? text.restarting : busy === "reload" ? text.reloading : restarts ? text.restart : text.reload;
  const primary = (
    <button type="button" className="window-crash__button window-crash__button--primary" disabled={busy !== null} onClick={run}>
      {restarts ? <Power size={12} strokeWidth={2.4} aria-hidden="true" /> : <RotateCw size={12} strokeWidth={2.4} aria-hidden="true" />}
      {primaryLabel}
    </button>
  );

  if (variant === "island") {
    return (
      <div className="window-crash window-crash--island" role="alert">
        <div className="window-crash__pill" title={message || undefined}>
          <span className="window-crash__text">{dev ? text.devHint : retried ? text.islandRetried : text.island}</span>
          {primary}
          <button type="button" className="window-crash__button window-crash__button--icon" aria-label={text.openLog} title={text.openLog} onClick={actions.openLog}>
            <FileText size={13} strokeWidth={2.2} aria-hidden="true" />
          </button>
        </div>
      </div>
    );
  }

  return (
    <div className="window-crash window-crash--window" role="alert">
      <div className="window-crash__card">
        <p className="window-crash__title">{text.window}</p>
        <p className="window-crash__detail">{dev ? text.devHint : retried ? text.detailRetried : text.detail}</p>
        {message && <code className="window-crash__error">{message}</code>}
        {(actions.copySummary || actions.reportIssue) && (
          <div className="window-crash__diag">
            {actions.copySummary && (
              <button type="button" className="window-crash__button window-crash__button--diag" data-action="copy-summary" onClick={handleCopy}>
                {copied ? <Check size={12} strokeWidth={2.2} aria-hidden="true" /> : <Copy size={12} strokeWidth={2.2} aria-hidden="true" />}
                {copied ? text.copied : text.copySummary}
              </button>
            )}
            {actions.reportIssue && (
              <button type="button" className="window-crash__button window-crash__button--diag" data-action="report-issue" onClick={() => actions.reportIssue?.(locale, message)}>
                <ExternalLink size={12} strokeWidth={2.2} aria-hidden="true" />
                {text.reportIssue}
              </button>
            )}
          </div>
        )}
        <div className="window-crash__actions">
          <button type="button" className="window-crash__button window-crash__button--link" onClick={actions.openLog}>
            <FileText size={12} strokeWidth={2.2} aria-hidden="true" />
            {text.openLog}
          </button>
          <button type="button" className="window-crash__button" onClick={actions.close}>
            {t.common.close}
          </button>
          {primary}
        </div>
      </div>
    </div>
  );
}
