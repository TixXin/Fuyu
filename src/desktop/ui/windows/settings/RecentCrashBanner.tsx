import { useEffect, useRef, useState } from "react";
import { AlertTriangle, Check, Copy, ExternalLink, X } from "lucide-react";
import { SettingsLinkButton } from "../../components/settings/SettingsLinkButton";
import { useLocale, useTranslation } from "../../i18n";
import { copyDiagnosticSummary, openDiagnosticIssue } from "../../lib/crash-report/crashReporter";
import { shouldShowRecentCrashNotice } from "../../lib/crash-report/diagnostics";
import { loadCrashNoticeAckAt, saveCrashNoticeAckAt } from "../../lib/crash-report/storage";
import { readCrashLogsHome, type CrashLogsHome } from "./api";
import { crashLogFileName } from "./sections/crashLogsModel";
import "./RecentCrashBanner.css";

type RecentCrashBannerProps = {
  initialHome?: CrashLogsHome | null;
  onCopySummary?: () => Promise<boolean>;
  onReportIssue?: (locale: "zh-CN" | "en") => void;
};

export function RecentCrashBanner({ initialHome, onCopySummary, onReportIssue }: RecentCrashBannerProps) {
  const { locale } = useLocale();
  const text = useTranslation().settings.generalLogs;
  const [home, setHome] = useState<CrashLogsHome | null>(initialHome ?? null);
  const [ackAt, setAckAt] = useState<number | null>(() => loadCrashNoticeAckAt());
  const [copyState, setCopyState] = useState<"idle" | "copied" | "failed">("idle");
  const timerRef = useRef<number | null>(null);

  useEffect(() => () => {
    if (timerRef.current !== null) window.clearTimeout(timerRef.current);
  }, []);

  useEffect(() => {
    if (initialHome !== undefined) {
      setHome(initialHome);
      return;
    }
    let cancelled = false;
    void readCrashLogsHome()
      .then((current) => {
        if (!cancelled && current) setHome(current);
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
    };
  }, [initialHome]);

  const latestAt = home?.newCrash?.atMs ?? null;
  if (!shouldShowRecentCrashNotice(latestAt, ackAt) || latestAt === null) {
    return null;
  }

  const fileName = crashLogFileName(home?.newCrash?.log);
  const handleCopy = () => {
    const run = onCopySummary ?? copyDiagnosticSummary;
    void run().then((ok) => {
      setCopyState(ok ? "copied" : "failed");
      if (timerRef.current !== null) window.clearTimeout(timerRef.current);
      timerRef.current = window.setTimeout(() => setCopyState("idle"), 2000);
    });
  };

  const handleReport = () => {
    if (onReportIssue) onReportIssue(locale);
    else void openDiagnosticIssue(locale);
  };

  const handleDismiss = () => {
    saveCrashNoticeAckAt(latestAt);
    setAckAt(latestAt);
  };

  const copyLabel = copyState === "copied" ? text.copied : copyState === "failed" ? text.copyFailed : text.copySummary;

  return (
    <div className="recent-crash-banner" role="status" data-recent-crash-banner>
      <AlertTriangle className="recent-crash-banner__icon" size={15} strokeWidth={2.2} aria-hidden="true" />
      <div className="recent-crash-banner__main">
        <p className="recent-crash-banner__title">{text.recentNotice.title}</p>
        <p className="recent-crash-banner__body">{text.recentNotice.body(fileName)}</p>
        <div className="recent-crash-banner__actions">
          <SettingsLinkButton onClick={handleCopy}>
            {copyState === "copied" ? (
              <Check size={13} strokeWidth={2.2} aria-hidden="true" />
            ) : (
              <Copy size={13} strokeWidth={2.2} aria-hidden="true" />
            )}
            {copyLabel}
          </SettingsLinkButton>
          <SettingsLinkButton onClick={handleReport}>
            <ExternalLink size={13} strokeWidth={2.2} aria-hidden="true" />
            {text.reportIssue}
          </SettingsLinkButton>
        </div>
      </div>
      <button
        type="button"
        className="recent-crash-banner__dismiss"
        data-action="recent-crash-dismiss"
        aria-label={text.recentNotice.dismiss}
        title={text.recentNotice.dismiss}
        onClick={handleDismiss}
      >
        <X size={14} strokeWidth={2.2} aria-hidden="true" />
      </button>
    </div>
  );
}
