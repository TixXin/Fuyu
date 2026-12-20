import { File, Paths } from "expo-file-system";
import { useCallback, useEffect, useMemo, useSyncExternalStore } from "react";
import { Platform } from "react-native";
import type { Lang } from "../i18n/format.ts";
import { isDemoMode, onDemoModeChange } from "./demoGuard.ts";
import {
  addQuickReply,
  createQuickRepliesStore,
  moveQuickReply,
  QUICK_REPLIES_FILE,
  QUICK_REPLIES_WEB_KEY,
  removeQuickReply,
  resolveQuickReplies,
  updateQuickReply,
  type QuickRepliesBackend,
  type QuickReplyMutationResult,
} from "./quickReplies.ts";

function createId(): string {
  const bytes = globalThis.crypto.getRandomValues(new Uint8Array(6));
  const token = Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
  return `qr-${token}`;
}

function docFile(): File {
  return new File(Paths.document, QUICK_REPLIES_FILE);
}

const backend: QuickRepliesBackend = Platform.OS === "web"
  ? {
      async read() {
        return globalThis.localStorage?.getItem(QUICK_REPLIES_WEB_KEY) ?? null;
      },
      async write(content) {
        globalThis.localStorage?.setItem(QUICK_REPLIES_WEB_KEY, content);
      },
      async remove() {
        globalThis.localStorage?.removeItem(QUICK_REPLIES_WEB_KEY);
      },
    }
  : {
      async read() {
        try {
          const file = docFile();
          return file.exists ? await file.text() : null;
        } catch {
          return null;
        }
      },
      async write(content) {
        const file = docFile();
        if (!file.exists) file.create({ intermediates: true, overwrite: true });
        await file.write(content);
      },
      async remove() {
        try {
          const file = docFile();
          if (file.exists) file.delete();
        } catch {
          return;
        }
      },
    };

export const quickRepliesStore = createQuickRepliesStore({
  backend,
  isDemo: isDemoMode,
  onDemoChange: onDemoModeChange,
});

export function useQuickReplies(lang: Lang) {
  const snap = useSyncExternalStore(quickRepliesStore.subscribe, quickRepliesStore.snapshot, quickRepliesStore.snapshot);

  useEffect(() => {
    if (!snap.loaded) void quickRepliesStore.load();
  }, [snap.loaded]);

  const items = useMemo(() => resolveQuickReplies(snap.custom, lang), [snap.custom, lang]);
  const isCustomized = snap.custom !== null;

  const add = useCallback(
    (rawText: string): QuickReplyMutationResult => {
      const result = addQuickReply(items, rawText, createId);
      if (result.ok) void quickRepliesStore.save(result.items);
      return result;
    },
    [items],
  );

  const update = useCallback(
    (id: string, rawText: string): QuickReplyMutationResult => {
      const result = updateQuickReply(items, id, rawText);
      if (result.ok) void quickRepliesStore.save(result.items);
      return result;
    },
    [items],
  );

  const remove = useCallback(
    (id: string) => {
      void quickRepliesStore.save(removeQuickReply(items, id));
    },
    [items],
  );

  const move = useCallback(
    (id: string, direction: "up" | "down") => {
      void quickRepliesStore.save(moveQuickReply(items, id, direction));
    },
    [items],
  );

  const reset = useCallback(() => {
    void quickRepliesStore.reset();
  }, []);

  return {
    loaded: snap.loaded,
    items,
    isCustomized,
    add,
    update,
    remove,
    move,
    reset,
  };
}
