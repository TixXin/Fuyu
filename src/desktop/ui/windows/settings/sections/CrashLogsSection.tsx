import { useEffect, useRef, useState } from "react";
import { Check, Copy, ExternalLink, FileText, FolderOpen } from "lucide-react";
import { SettingsFootnote } from "../../../components/settings/SettingsFootnote";
import { SettingsGroup } from "../../../components/settings/SettingsGroup";
import { SettingsLinkButton } from "../../../components/settings/SettingsLinkButton";
import { SettingsRow } from "../../../components/settings/SettingsRow";
import { useLocale, useTranslation } from "../../../i18n";
import { copyDiagnosticSummary, openDiagnosticIssue } from "../../../lib/crash-report/crashReporter";
import { isMacOS } from "../../../lib/platform";
import { readCrashLogsHome, revealCrashLogPath, type CrashLogsHome } from "../api";
import { crashLogTarget } from "./crashLogsModel";
import "./CrashLogsSection.css";

export function CrashLogsSection() {
  const { locale } = useLocale();
  const text = useTranslation().settings.generalLogs;
  const [info, setInfo] = useState<CrashLogsHome | null>(null);
  const [copyState, setCopyState] = useState<"idle" | "copied" | "failed">("idle");
  const timerRef = useRef<number | null>(null);

  useEffect(() => () => {
    if (timerRef.current !== null) window.clearTimeout(timerRef.current);
  }, []);

  useEffect(() => {
    let cancelled = false;
    void readCrashLogsHome()
      .then((current) => {
        if (!cancelled && current) setInfo(current);
      })
      .catch((error: unknown) => console.error("Failed to read crash log info", error));
    return () => {
      cancelled = true;
    };
  }, []);

  if (!info) return null;
  const target = crashLogTarget(info.home, info.crashLog);
  const actionLabel = target.hasLog
    ? (isMacOS ? text.locateMac : text.locate)
    : (isMacOS ? text.openDirMac : text.openDir);

  const handleCopy = () => {
    void copyDiagnosticSummary().then((ok) => {
      setCopyState(ok ? "copied" : "failed");
      if (timerRef.current !== null) window.clearTimeout(timerRef.current);
      timerRef.current = window.setTimeout(() => setCopyState("idle"), 2000);
    });
  };

  const copyLabel = copyState === "copied" ? text.copied : copyState === "failed" ? text.copyFailed : text.copySummary;

  return (
    <SettingsGroup footer={<SettingsFootnote text={text.privacy} />}>
      <SettingsRow
        title={text.title}
        hint={text.hint}
        description={<span data-search="off">{target.fileName ? text.latest(target.fileName) : text.none}</span>}
        control={
          <div className="crash-logs-actions">
            <SettingsLinkButton onClick={handleCopy}>
              {copyState === "copied" ? (
                <Check size={13} strokeWidth={2.2} aria-hidden="true" />
              ) : (
                <Copy size={13} strokeWidth={2.2} aria-hidden="true" />
              )}
              {copyLabel}
            </SettingsLinkButton>
            <SettingsLinkButton onClick={() => void openDiagnosticIssue(locale)}>
              <ExternalLink size={13} strokeWidth={2.2} aria-hidden="true" />
              {text.reportIssue}
            </SettingsLinkButton>
            <SettingsLinkButton onClick={() => void revealCrashLogPath(target.path)}>
              {target.hasLog ? (
                <FileText size={13} strokeWidth={2.2} aria-hidden="true" />
              ) : (
                <FolderOpen size={13} strokeWidth={2.2} aria-hidden="true" />
              )}
              {actionLabel}
            </SettingsLinkButton>
          </div>
        }
      />
    </SettingsGroup>
  );
}
