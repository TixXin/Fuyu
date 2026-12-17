import { router } from "expo-router";
import { useEffect, useMemo, useRef, type ReactNode } from "react";
import { editsKey, retainEdits, type EditsHolder } from "./editsStore.ts";
import type { Message } from "./MessageView.tsx";
import { editsForEntry, SESSION_EDITS_ENABLED, shouldShowEditsEntry } from "./sessionEdits.ts";
import { SessionEditsButton } from "./SessionEditsButton.tsx";

type Options = {
  desktopId: string | null;
  provider: string;
  sessionId: string;
  title: string;
  messages: Message[] | null;
  canLoadEarlier: boolean;
  earlierLimited: boolean;
  loadingEarlier: boolean;
  loadEarlier: () => void;
};

export function useSessionEdits({ desktopId, provider, sessionId, title, messages, canLoadEarlier, earlierLimited, loadingEarlier, loadEarlier }: Options): { headerButton: ReactNode } {
  const key = editsKey(desktopId, provider, sessionId);
  const all = useMemo(() => editsForEntry(messages), [messages]);

  const holder = useRef<EditsHolder | null>(null);

  useEffect(() => {
    if (!SESSION_EDITS_ENABLED) return undefined;
    const retained = retainEdits(key);
    holder.current = retained;
    return () => {
      retained.release();
      if (holder.current === retained) holder.current = null;
    };
  }, [key]);

  useEffect(() => {
    if (!SESSION_EDITS_ENABLED) return;
    holder.current?.publish({ messages, canLoadEarlier, earlierLimited, loadingEarlier, loadEarlier });
  }, [key, messages, canLoadEarlier, earlierLimited, loadingEarlier, loadEarlier]);

  if (!desktopId || !all || !shouldShowEditsEntry(all)) return { headerButton: null };
  return {
    headerButton: (
      <SessionEditsButton
        count={all.files.length}
        onPress={() => router.push({ pathname: "/session-changes", params: { desktopId, provider, sessionId, title } })}
      />
    ),
  };
}
