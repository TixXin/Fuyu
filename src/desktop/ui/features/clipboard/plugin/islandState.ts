import { createRunnerStore } from "../../plugin-kernel/runnerStore";
import type { ClipboardRecent } from "../recent/api";
import type { ClipboardCopyCardState } from "../useClipboardCopyCard";
import type { useClipboardHistory } from "../useClipboardHistory";

export type ClipboardIsland = {
  clipboard: ReturnType<typeof useClipboardHistory>;
  copyCard: ClipboardCopyCardState;
  openPage: () => void;
};

export const clipboardIsland = createRunnerStore<ClipboardIsland | null>(null);

export type ClipboardDesktop = {
  recent: ClipboardRecent;
  copy: (id: string) => Promise<boolean>;
  openPage: () => void;
};

export const clipboardDesktop = createRunnerStore<ClipboardDesktop | null>(null);
