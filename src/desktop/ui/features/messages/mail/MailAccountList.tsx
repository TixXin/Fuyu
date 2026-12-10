import { useState } from "react";
import { KeyRound, Pause, Play, RotateCw, Unplug } from "lucide-react";
import { IntegrationHealthBadge } from "../../../components/settings/IntegrationHealthBadge";
import { useErrorText, useTranslation } from "../../../i18n";
import type { MailSnapshot } from "./api";
import { mailboxHealth } from "./mailAccounts";
import "./MailSettings.css";
import { isMacOS } from "../../../lib/platform";

export function MailAccountList({ mailboxes, hosts, busy, onSetEnabled, onReauthorize, onRetry, onDisconnect }: {
  mailboxes: MailSnapshot[];
  hosts: Record<string, string>;
  busy: boolean;
  onSetEnabled: (email: string, enabled: boolean) => void;
  onReauthorize: (email: string) => void;
  onRetry?: (email: string) => void;
  onDisconnect: (email: string) => void;
}) {
  const t = useTranslation();
  const healthText = t.settings.integrationHealth;
  const errorText = useErrorText();
  const [confirming, setConfirming] = useState<string | null>(null);
  if (mailboxes.length === 0) return <p className="mail-settings__empty">{t.mail.noMailbox}</p>;

  return (
    <ul className="mail-settings__list" aria-label={t.mail.accounts}>
      {mailboxes.map((mailbox) => {
        if (!mailbox.email) return null;
        const email = mailbox.email;
        const needsCode = mailbox.status === "authRequired";
        const health = mailboxHealth(mailbox);
        const canRetry = Boolean(onRetry && mailbox.configured && mailbox.enabled && !needsCode && (mailbox.status === "error" || (health && health.status !== "ok")));
        const unread = mailbox.enabled && mailbox.unreadCount ? ` · ${t.mail.unread(mailbox.unreadCount)}` : "";
        const host = hosts[email] || t.mail.defaultHost;
        return (
          <li className="mail-settings__account" key={email}>
            <span className="message-status" data-state={mailbox.status} role="status" aria-label={t.mail.status[mailbox.status]} />
            <span className="mail-settings__address">
              <span className="mail-settings__address-line">
                <strong>{email}</strong>
                <IntegrationHealthBadge health={health} showOk />
              </span>
              <small>{t.mail.status[mailbox.status]}{unread} · {host}</small>
              {mailbox.error && <small className="mail-settings__account-error">{errorText(mailbox.error)}</small>}
            </span>
            <span className="mail-settings__actions">
              {canRetry && (
                <button className="mail-settings__button" type="button" disabled={busy || mailbox.syncing} aria-label={`${healthText.retry} · ${email}`} onClick={() => onRetry?.(email)}>
                  <RotateCw size={13} strokeWidth={2} aria-hidden="true" />{mailbox.syncing ? healthText.retrying : healthText.retry}
                </button>
              )}
              {needsCode ? (
                <button className="mail-settings__button mail-settings__button--primary" type="button" disabled={busy} onClick={() => onReauthorize(email)}>
                  <KeyRound size={13} strokeWidth={2} aria-hidden="true" />{t.mail.reauthorize}
                </button>
              ) : mailbox.configured && (
                <button className="mail-settings__button" type="button" disabled={busy} aria-label={`${mailbox.enabled ? t.mail.pause : t.mail.resume} · ${email}`} onClick={() => onSetEnabled(email, !mailbox.enabled)}>
                  {mailbox.enabled ? <Pause size={13} strokeWidth={2} aria-hidden="true" /> : <Play size={13} strokeWidth={2} aria-hidden="true" />}
                  {mailbox.enabled ? t.mail.pauseShort : t.mail.resumeShort}
                </button>
              )}
              {confirming === email ? (
                <>
                  <button className="mail-settings__button mail-settings__button--danger" type="button" disabled={busy} aria-label={`${t.mail.confirmDisconnect} · ${email}`} onClick={() => { setConfirming(null); onDisconnect(email); }}>
                    <Unplug size={13} strokeWidth={2} aria-hidden="true" />{t.mail.confirmDisconnect}
                  </button>
                  <button className="mail-settings__button" type="button" onClick={() => setConfirming(null)}>{t.mail.cancel}</button>
                </>
              ) : (
                <button className="mail-settings__button" type="button" disabled={busy} aria-label={`${t.mail.disconnectLabel} · ${email}`} onClick={() => setConfirming(email)}>
                  <Unplug size={13} strokeWidth={2} aria-hidden="true" />{t.mail.disconnectShort}
                </button>
              )}
            </span>
            {confirming === email && <small className="mail-settings__confirm" role="alert">{isMacOS ? t.mail.confirmDisconnectHintMac : t.mail.confirmDisconnectHint}</small>}
          </li>
        );
      })}
    </ul>
  );
}
