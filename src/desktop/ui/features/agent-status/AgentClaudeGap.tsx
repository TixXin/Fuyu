import { useState } from "react";
import { Check, Copy, RotateCcw } from "lucide-react";
import { SettingsLinkButton } from "../../components/settings/SettingsLinkButton";
import { useFlash } from "../../components/settings/useFlash";
import { useTranslation } from "../../i18n";
import { CLAUDE_LOGIN_COMMAND, type ClaudeGap } from "./claudeGap";

export function AgentClaudeGap({ gap, onRecheck }: { gap: ClaudeGap; onRecheck: () => Promise<number | null> }) {
  const t = useTranslation();
  const text = t.settings.agent.claudeGap;
  const [copied, flashCopied] = useFlash<boolean>();
  const [wait, flashWait] = useFlash<number>();
  const [checking, setChecking] = useState(false);
  const reason = gap.reason === "failed" && gap.error ? t.claudeUsage.errors[gap.error] : text.reasons[gap.reason];
  const copy = () => void navigator.clipboard.writeText(CLAUDE_LOGIN_COMMAND).then(() => flashCopied(true), () => flashCopied(false));
  const recheck = () => {
    setChecking(true);
    void onRecheck().then(flashWait).finally(() => setChecking(false));
  };

  return (
    <div className="agent-stage__gap" role="status" data-reason={gap.reason}>
      <p className="agent-stage__status">{text.line(reason)}</p>
      <span className="agent-stage__command">
        {gap.reason === "signIn" && (
          <>
            <code>{CLAUDE_LOGIN_COMMAND}</code>
            <SettingsLinkButton onClick={copy}>
              {copied ? <Check size={12} strokeWidth={2.6} aria-hidden="true" /> : <Copy size={12} strokeWidth={2.4} aria-hidden="true" />} {copied === null ? text.copy : copied ? text.copied : text.copyFailed}
            </SettingsLinkButton>
          </>
        )}
        <SettingsLinkButton disabled={checking} onClick={recheck}>
          <RotateCcw size={12} strokeWidth={2.4} aria-hidden="true" /> {checking ? text.checking : wait ? text.wait(wait) : text.recheck}
        </SettingsLinkButton>
      </span>
    </div>
  );
}
