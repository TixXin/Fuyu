import { File, Paths } from "expo-file-system";
import type { OutboxEntry } from "./outbox.ts";

const FILE_NAME = "fuyu-outbox.json";

function outboxFile(): File {
  return new File(Paths.document, FILE_NAME);
}

export async function readOutbox(): Promise<unknown> {
  try {
    const file = outboxFile();
    return file.exists ? JSON.parse(await file.text()) : [];
  } catch {
    return [];
  }
}

export function writeOutbox(entries: OutboxEntry[]): void {
  try {
    const file = outboxFile();
    if (!entries.length) {
      if (file.exists) file.delete();
      return;
    }
    if (!file.exists) file.create();
    file.write(JSON.stringify(entries));
  } catch {
    return;
  }
}
