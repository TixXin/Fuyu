import { act } from "react";
import { createRoot } from "react-dom/client";
import { mockIPC } from "@tauri-apps/api/mocks";
import "../../../src/desktop/ui/styles/tokens.css";
import { I18nProvider } from "../../../src/desktop/ui/i18n";
import { useMail, type MailController } from "../../../src/desktop/ui/features/messages/mail/MailPanel";
import type { MailMessage } from "../../../src/desktop/ui/features/messages/mail/api";
import { until } from "../shared/pollUntil";

Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: true });
const letters: MailMessage[] = ["7:1", "7:2"].map((id) => ({ id, sender: "同事", subject: `周报 ${id}`, receivedAt: 1, unread: true }) as MailMessage);
const box = { revision: 1, email: "demo@qq.com", configured: true, enabled: true, syncing: false, status: "connected", unreadCount: 2, items: letters, lastSyncedAt: 1, error: null };
const prepared = new Map<string, () => void>();
mockIPC((command, payload) => {
  const args = (payload ?? {}) as Record<string, unknown>;
  if (command === "get_qq_mail_state") return [box];
  if (command === "read_qq_mail") return { id: args.messageId, content: "正文", contentType: "text/plain", attachments: [] };
  if (command === "get_qq_mail_reply") return new Promise((done) => { prepared.set(String(args.messageId), () => done({ to: "team@example.com", subject: `Re: ${String(args.messageId)}` })); });
  return null;
}, { shouldMockEvents: true });

let mail: MailController;
function Page() {
  mail = useMail(false);
  return <p>{mail.compose ? `正在写：${mail.compose.draft.subject}` : mail.selectedMail ? `正在读：${mail.selectedMail.subject}` : "邮件列表"}</p>;
}

const results = document.getElementById("results")!;
const messages: string[] = [];
function check(condition: unknown, label: string) {
  if (!condition) throw new Error(label);
  messages.push(`PASS ${label}`);
}
const page = document.getElementById("page")!;
const shown = () => page.textContent ?? "";
const read = (letter: MailMessage) => act(async () => { await mail.readMail(letter, "demo@qq.com"); });
const reply = () => act(async () => { void mail.startReply(); });
const ready = (id: string) => act(async () => { prepared.get(id)!(); await new Promise((done) => setTimeout(done, 50)); });

try {
  await act(async () => { createRoot(page).render(<I18nProvider><Page /></I18nProvider>); });
  await until(() => mail.mailboxes.length === 1);
  await read(letters[0]);
  await reply();
  await act(async () => { mail.closeReader(); });
  await ready("7:1");
  check(shown() === "邮件列表", "回复还在准备时返回列表，准备好后不会突然跳进写信页");

  await read(letters[0]);
  await reply();
  await read(letters[1]);
  await ready("7:1");
  check(shown() === "正在读：周报 7:2", "回复还在准备时换看另一封，不会跳去回上一封");

  await reply();
  await ready("7:2");
  check(shown() === "正在写：Re: 7:2", "留在那封信上时照常打开回复");
  await act(async () => { mail.closeCompose(); mail.closeReader(); });
  results.textContent = `${messages.join("\n")}\n\n全部 ${messages.length} 项检查通过。`;
  results.dataset.result = "passed";
} catch (error) {
  results.textContent = `${messages.join("\n")}\nFAIL ${String(error)}`;
  results.dataset.result = "failed";
}
