import type { IntegrationHealth, IntegrationHealthStatus } from "../../../lib/integration-health/health";
import type { MailSnapshot } from "./api";

export type MailAccountSettings = { email: string; host: string; enabled: boolean };

export const MAX_MAIL_ACCOUNTS = 5;

function account(value: unknown): MailAccountSettings | null {
  if (!value || typeof value !== "object") return null;
  const { email, host, enabled } = value as Record<string, unknown>;
  if (typeof email !== "string" || !email.trim() || typeof enabled !== "boolean") return null;
  return { email: email.trim().toLowerCase(), host: typeof host === "string" ? host.trim() : "", enabled };
}

export function normalizeMailAccounts(stored: unknown): MailAccountSettings[] {
  if (!stored || typeof stored !== "object") return [];
  const list = (stored as { accounts?: unknown }).accounts;
  const candidates = Array.isArray(list) ? list : [stored];
  const seen = new Set<string>();
  const accounts: MailAccountSettings[] = [];
  for (const candidate of candidates) {
    const next = account(candidate);
    if (!next || seen.has(next.email)) continue;
    seen.add(next.email);
    accounts.push(next);
    if (accounts.length === MAX_MAIL_ACCOUNTS) break;
  }
  return accounts;
}

export function isRemovedMailbox(snapshot: MailSnapshot) {
  return !snapshot.configured && snapshot.status === "disconnected";
}

export function upsertMailbox(snapshots: MailSnapshot[], next: MailSnapshot): MailSnapshot[] {
  if (!next.email) return snapshots;
  const index = snapshots.findIndex((snapshot) => snapshot.email === next.email);
  if (isRemovedMailbox(next)) return index < 0 ? snapshots : snapshots.filter((_, i) => i !== index);
  if (index < 0) return [...snapshots, next];
  return snapshots.map((snapshot, i) => (i === index ? next : snapshot));
}

export function orderMailboxes(snapshots: MailSnapshot[], saved: MailAccountSettings[]): MailSnapshot[] {
  const rank = (email: string | null) => {
    const index = saved.findIndex((entry) => entry.email === email);
    return index < 0 ? saved.length : index;
  };
  return snapshots
    .map((snapshot, index) => ({ snapshot, index }))
    .sort((a, b) => rank(a.snapshot.email) - rank(b.snapshot.email) || a.index - b.index)
    .map(({ snapshot }) => snapshot);
}

export function rememberMailbox(saved: MailAccountSettings[], next: MailSnapshot, typedHost = ""): MailAccountSettings[] {
  if (!next.email) return saved;
  const others = saved.filter((entry) => entry.email !== next.email);
  if (isRemovedMailbox(next)) return others;
  if (!next.configured) return saved;
  const index = saved.findIndex((entry) => entry.email === next.email);
  const host = typedHost.trim() || (index < 0 ? "" : saved[index].host);
  const entry = { email: next.email, host, enabled: next.enabled };
  return index < 0 ? [...saved, entry] : saved.map((old, i) => (i === index ? entry : old));
}

export function totalUnread(snapshots: MailSnapshot[]) {
  return snapshots.reduce((sum, snapshot) => sum + (snapshot.enabled ? snapshot.unreadCount ?? 0 : 0), 0);
}

function fallbackMailStatus(code: string | null, status: MailSnapshot["status"]): IntegrationHealthStatus {
  if (status === "authRequired") return "authFailed";
  if (code === "mail.rateLimited") return "rateLimited";
  if (code === "mail.imapRefused" || code === "mail.smtpRefused" || code === "mail.codeMissing" || code === "mail.readCode" || code === "mail.needCode") return "authFailed";
  if (code === "mail.address" || code === "mail.imapServer" || code === "mail.connect" || code === "mail.connectAndEnable") return "configError";
  return "networkFailed";
}

export function mailboxHealth(mailbox: MailSnapshot): IntegrationHealth | null {
  if (mailbox.health && (mailbox.health.status !== "ok" || mailbox.status === "connected")) {
    return mailbox.health;
  }
  if (mailbox.status === "connected") {
    return { status: "ok", lastSuccessAt: mailbox.lastSyncedAt, consecutiveFailures: 0 };
  }
  if (mailbox.status === "authRequired" || mailbox.status === "error") {
    const code = mailbox.error && typeof mailbox.error === "object" ? mailbox.error.code : null;
    return {
      status: fallbackMailStatus(code, mailbox.status),
      lastSuccessAt: mailbox.lastSyncedAt,
      consecutiveFailures: 1,
      errorCode: code,
    };
  }
  return null;
}
