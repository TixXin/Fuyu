export type ClipboardWriters = {
  isTauri: () => boolean;
  writeNative: (text: string) => Promise<void>;
  writeBrowser?: (text: string) => Promise<void>;
};

async function fallbackBrowserWrite(
  text: string,
  writeBrowser?: (text: string) => Promise<void>,
): Promise<boolean> {
  if (!writeBrowser) return false;
  try {
    await writeBrowser(text);
    return true;
  } catch {
    return false;
  }
}

export async function writeClipboardText(text: string, writers: ClipboardWriters): Promise<boolean> {
  if (writers.isTauri()) {
    try {
      await writers.writeNative(text);
      return true;
    } catch {
      return fallbackBrowserWrite(text, writers.writeBrowser);
    }
  }
  return fallbackBrowserWrite(text, writers.writeBrowser);
}
