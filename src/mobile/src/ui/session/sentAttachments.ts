import { isImageAttachment, type AttachmentKind, type DraftAttachment } from "../../core/sessionAttachments.ts";

export type SentAttachmentDisplay = {
  name: string;
  kind: AttachmentKind;
  previewUri?: string;
};

export type SentAttachmentRecord = {
  text: string;
  items: SentAttachmentDisplay[];
  claim?: string;
};

const MAX_RECORDS_PER_SESSION = 40;
const MAX_SESSIONS = 30;
const MANAGED_ATTACHMENT_PATH =
  /^(?:[A-Za-z]:)?(?:[\\/][^\\/\r\n]+)*[\\/](?:session-attachments|fuyu-fake-desktop-attachments)[\\/]s-[0-9a-f]{32}[\\/]([0-9A-Za-z._-]+)$/i;

export function createSentAttachmentStore() {
  const bySession = new Map<string, SentAttachmentRecord[]>();

  return {
    record(sessionKey: string, promptText: string, drafts: readonly DraftAttachment[]): void {
      if (!sessionKey || !drafts.length) return;
      const items: SentAttachmentDisplay[] = drafts.map((draft) => ({
        name: draft.name,
        kind: draft.kind,
        ...(draft.kind === "image" && draft.uri ? { previewUri: draft.uri } : {}),
      }));
      const list = bySession.get(sessionKey) ?? [];
      list.push({ text: promptText.trim(), items });
      while (list.length > MAX_RECORDS_PER_SESSION) list.shift();
      bySession.delete(sessionKey);
      bySession.set(sessionKey, list);
      while (bySession.size > MAX_SESSIONS) {
        const oldest = bySession.keys().next().value;
        if (oldest === undefined) break;
        bySession.delete(oldest);
      }
    },

    list(sessionKey: string | undefined): readonly SentAttachmentRecord[] {
      if (!sessionKey) return [];
      return bySession.get(sessionKey) ?? [];
    },

    dropDesktop(desktopId: string): void {
      const prefix = `${desktopId}:`;
      for (const key of [...bySession.keys()]) {
        if (key.startsWith(prefix)) bySession.delete(key);
      }
    },

    clear(): void {
      bySession.clear();
    },
  };
}

export const sentAttachments = createSentAttachmentStore();

function fitsLeaves(entry: SentAttachmentRecord, body: string, leaves: readonly string[]): boolean {
  if (entry.text !== body || entry.items.length !== leaves.length) return false;
  return entry.items.every((item, index) => (item.kind === "image") === isImageAttachment(undefined, leaves[index], leaves[index]));
}

function claimRecord(
  records: readonly SentAttachmentRecord[],
  body: string,
  leaves: readonly string[],
): SentAttachmentRecord | undefined {
  const key = leaves.join("|");
  const candidates = records.filter((entry) => fitsLeaves(entry, body, leaves));
  const held = candidates.find((entry) => entry.claim === key);
  if (held) return held;
  const keys = [...new Set([...candidates.flatMap((entry) => (entry.claim ? [entry.claim] : [])), key])].sort();
  const offset = candidates.length - keys.length;
  candidates.forEach((entry, index) => {
    const slot = index - offset;
    if (slot >= 0) entry.claim = keys[slot];
    else delete entry.claim;
  });
  return candidates.find((entry) => entry.claim === key);
}

export function parseUserMessageAttachments(
  rawText: string,
  records: readonly SentAttachmentRecord[] = [],
): { text: string; attachments: SentAttachmentDisplay[] } {
  const lines = rawText.replace(/\r\n?/g, "\n").split("\n");
  const tailLeaves: string[] = [];
  let cut = lines.length;
  while (cut > 0) {
    const line = lines[cut - 1].trim();
    if (!line) {
      if (tailLeaves.length > 0) break;
      cut -= 1;
      continue;
    }
    const match = MANAGED_ATTACHMENT_PATH.exec(line);
    if (!match) break;
    tailLeaves.unshift(match[1]);
    cut -= 1;
  }

  if (!tailLeaves.length) {
    return { text: rawText, attachments: [] };
  }

  const body = lines.slice(0, cut).join("\n").trim();
  const matched = claimRecord(records, body, tailLeaves);

  if (matched) {
    return {
      text: body,
      attachments: matched.items.map((item) => ({ ...item })),
    };
  }

  return {
    text: body,
    attachments: tailLeaves.map((leaf) => ({
      name: leaf,
      kind: isImageAttachment(undefined, leaf, leaf) ? "image" : "file",
    })),
  };
}
