import type { Context } from "@fuyu/plugin-base";

export const WINDOW_ID = "prompter";

const WINDOW_SIZE = { width: 560, height: 300 };

type Windows = Context["windows"];

function windowsOf(ctx: Context): Windows | null {
  try {
    const windows = ctx.windows;
    return windows && typeof windows.create === "function" ? windows : null;
  } catch {
    return null;
  }
}

export interface PopOut {
  available: boolean;
  isOpen(): boolean;
  open(title: string): Promise<void>;
  close(): Promise<void>;
}

export function createPopOut(ctx: Context, onChange: () => void): PopOut {
  const windows = windowsOf(ctx);
  const isOpen = () => windows?.list().some((item) => item.id === WINDOW_ID) ?? false;
  const changing = async (change: () => Promise<unknown>) => {
    const before = isOpen();
    await change();
    if (isOpen() !== before) onChange();
  };

  windows?.onEvent((event) => {
    if (event.windowId === WINDOW_ID && (event.type === "closed" || event.type === "restored")) onChange();
  });

  return {
    available: windows !== null,
    isOpen,
    async open(title) {
      if (!windows) throw new Error("Plugin windows are not available in this version of Fuyu.");
      await changing(() =>
        isOpen()
          ? windows.focus(WINDOW_ID)
          : windows.create({ id: WINDOW_ID, title, kind: "overlay", ...WINDOW_SIZE, alwaysOnTop: true, resizable: true }),
      );
    },
    async close() {
      if (windows && isOpen()) await changing(() => windows.close(WINDOW_ID).catch(() => undefined));
    },
  };
}
