import { router } from "expo-router";
import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { connection } from "../../core/connection.ts";
import { normalizeGitStatus, shouldShowChangesEntry, supportsGitChanges, type SessionGitStatus } from "../../core/sessionGit.ts";
import { SessionChangesButton } from "./SessionChangesButton.tsx";

type Options = {
  desktopId: string | null;
  online: boolean;
  about: { methods?: string[] } | null | undefined;
  provider: string;
  sessionId: string;
  title: string;
  working: boolean;
};

export function useSessionChanges({ desktopId, online, about, provider, sessionId, title, working }: Options): { headerButton: ReactNode } {
  const supported = supportsGitChanges(about);
  const [status, setStatus] = useState<SessionGitStatus | null>(null);
  const prevWorking = useRef(working);
  const seqRef = useRef(0);

  const load = useCallback(async () => {
    if (!online || !desktopId || !supported || !provider || !sessionId) return;
    const client = connection.rpcFor(desktopId);
    if (!client) return;
    const seq = ++seqRef.current;
    try {
      const raw = await client.request("git.status", { provider, sessionId });
      if (seqRef.current !== seq) return;
      setStatus(normalizeGitStatus(raw));
    } catch {
      if (seqRef.current !== seq) return;
    }
  }, [online, desktopId, supported, provider, sessionId]);

  useEffect(() => {
    seqRef.current += 1;
    setStatus(null);
  }, [desktopId, provider, sessionId, supported]);

  useEffect(() => {
    if (!online || !desktopId || !supported) return undefined;
    void load();
    const client = connection.rpcFor(desktopId);
    if (!client) return undefined;
    let timer: ReturnType<typeof setTimeout> | null = null;
    const scheduleReload = () => {
      if (timer) clearTimeout(timer);
      timer = setTimeout(() => {
        timer = null;
        void load();
      }, 650);
    };
    const offAgents = client.on("agents.changed", scheduleReload);
    const offAppended = client.on("transcript.appended", (data: unknown) => {
      const event = data as { provider?: string; sessionId?: string } | null;
      if (event?.provider === provider && event?.sessionId === sessionId) scheduleReload();
    });
    return () => {
      if (timer) clearTimeout(timer);
      offAgents();
      offAppended();
    };
  }, [online, desktopId, supported, provider, sessionId, load]);

  useEffect(() => {
    const wasWorking = prevWorking.current;
    prevWorking.current = working;
    if (wasWorking && !working && online && desktopId && supported) {
      void load();
    }
  }, [working, online, desktopId, supported, load]);

  if (!shouldShowChangesEntry(about, status) || !status || !desktopId) {
    return { headerButton: null };
  }

  return {
    headerButton: (
      <SessionChangesButton
        count={status.totalFiles}
        added={status.totalAdded}
        removed={status.totalRemoved}
        onPress={() =>
          router.push({
            pathname: "/session-changes",
            params: { desktopId, provider, sessionId, title },
          })
        }
      />
    ),
  };
}
