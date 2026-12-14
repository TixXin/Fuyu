import { useCallback, useEffect, useRef, useState } from "react";
import { connection, errorCode } from "../../core/connection.ts";
import { catchUp, fetchEarlier, lastSeq, mergeMessages, PAGE_LIMIT, type SyncTail, type TailRequest } from "../../core/transcriptSync.ts";
import type { Message } from "./MessageView.tsx";
import { applyStreamEvent, isStreamEvent, reconcileStreamDraft, type StreamDraft } from "./transcriptStream.ts";

type Appended = { provider: string; sessionId: string; messages: Message[] };

export type Transcript = {
  messages: Message[] | null;
  problem: string | null;
  canLoadEarlier: boolean;
  earlierLimited: boolean;
  loadingEarlier: boolean;
  loadEarlier: () => void;
  streamDraft: StreamDraft | null;
  streamedIds: ReadonlySet<string>;
  clearStreamDraft: () => void;
};

export function useTranscript(desktopId: string | null, provider: string, sessionId: string, online: boolean, pagedHistory = false): Transcript {
  const [messages, setMessages] = useState<Message[] | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [olderExist, setOlderExist] = useState(false);
  const [widened, setWidened] = useState(false);
  const [loadingEarlier, setLoadingEarlier] = useState(false);
  const [streamDraft, setStreamDraft] = useState<StreamDraft | null>(null);
  const [streamedIds, setStreamedIds] = useState<Set<string>>(() => new Set());
  const seen = useRef<Message[] | null>(null);
  seen.current = messages;
  const draftRef = useRef<StreamDraft | null>(null);
  draftRef.current = streamDraft;
  const sessionEpoch = useRef(0);

  const commitMessages = useCallback((incoming: Message[], reset = false) => {
    const next = mergeMessages(reset ? null : seen.current, incoming);
    seen.current = next;
    setMessages(next);
    const currentDraft = draftRef.current;
    if (currentDraft) {
      const reconciled = reconcileStreamDraft(currentDraft, next);
      if (reconciled.draft !== currentDraft) {
        draftRef.current = reconciled.draft;
        setStreamDraft(reconciled.draft);
      }
      if (reconciled.replacedIds.length > 0) {
        setStreamedIds((prev) => {
          const updated = new Set(prev);
          for (const id of reconciled.replacedIds) updated.add(id);
          return updated;
        });
      }
    }
  }, []);

  const clearStreamDraft = useCallback(() => {
    if (draftRef.current === null) return;
    draftRef.current = null;
    setStreamDraft(null);
  }, []);

  useEffect(() => {
    sessionEpoch.current += 1;
    setLoadingEarlier(false);
    setMessages(null);
    seen.current = null;
    setProblem(null);
    setOlderExist(false);
    setWidened(false);
    draftRef.current = null;
    setStreamDraft(null);
    setStreamedIds(new Set());
  }, [desktopId, provider, sessionId]);

  useEffect(() => {
    const client = connection.rpcFor(desktopId);
    if (!online || !client) {
      clearStreamDraft();
      return undefined;
    }
    let alive = true;
    const ref = { provider, sessionId };
    const request: TailRequest<Message> = (params) => client.request<SyncTail<Message>>("transcript.tail", params);
    const off = client.on("transcript.appended", (data) => {
      const event = data as Appended;
      if (event.provider === provider && event.sessionId === sessionId) commitMessages(event.messages, false);
    });
    const offStream = client.on("transcript.stream", (data) => {
      if (!isStreamEvent(data)) return;
      if (data.provider !== provider || data.sessionId !== sessionId) return;
      const next = applyStreamEvent(draftRef.current, data, lastSeq(seen.current));
      const reconciled = next && seen.current ? reconcileStreamDraft(next, seen.current) : { draft: next, replacedIds: [] };
      draftRef.current = reconciled.draft;
      setStreamDraft(reconciled.draft);
      if (reconciled.replacedIds.length > 0) {
        setStreamedIds((prev) => {
          const updated = new Set(prev);
          for (const id of reconciled.replacedIds) updated.add(id);
          return updated;
        });
      }
    });
    void (async () => {
      try {
        setProblem(null);
        const after = lastSeq(seen.current);
        let result = await catchUp(request, ref, after);
        const reset = !result.complete;
        if (reset) result = await catchUp(request, ref, null);
        if (!alive) return;
        commitMessages(result.messages, reset);
        if (after === null || reset) {
          setOlderExist(result.hasMore);
          setWidened(false);
        }
        setProblem(null);
        await client.request("transcript.subscribe", result.cursor ? { ...ref, cursor: result.cursor } : ref);
      } catch (failure) {
        if (!alive) return;
        setProblem(errorCode(failure));
      }
    })();
    return () => {
      alive = false;
      off();
      offStream();
      clearStreamDraft();
      void client.request("transcript.unsubscribe", ref).catch(() => undefined);
    };
  }, [online, desktopId, provider, sessionId, commitMessages, clearStreamDraft]);

  const loadEarlier = useCallback(() => {
    const client = connection.rpcFor(desktopId);
    if (!client || loadingEarlier || (!pagedHistory && widened)) return;
    setLoadingEarlier(true);
    const epoch = sessionEpoch.current;
    if (pagedHistory) {
      const request: TailRequest<Message> = (params) => client.request<SyncTail<Message>>("transcript.tail", params);
      fetchEarlier(request, { provider, sessionId }, seen.current)
        .then((page) => {
          if (sessionEpoch.current !== epoch) return;
          if (page.messages.length > 0) commitMessages(page.messages, false);
          setOlderExist(page.hasMore);
        })
        .catch(() => undefined)
        .finally(() => {
          if (sessionEpoch.current === epoch) setLoadingEarlier(false);
        });
      return;
    }
    client
      .request<SyncTail<Message>>("transcript.tail", { provider, sessionId, limit: PAGE_LIMIT })
      .then((tail) => {
        if (sessionEpoch.current !== epoch) return;
        commitMessages(tail.messages, false);
        setOlderExist(Boolean(tail.hasMore));
        setWidened(true);
      })
      .catch(() => undefined)
      .finally(() => {
        if (sessionEpoch.current === epoch) setLoadingEarlier(false);
      });
  }, [desktopId, provider, sessionId, widened, loadingEarlier, pagedHistory, commitMessages]);

  return {
    messages,
    problem,
    canLoadEarlier: pagedHistory ? olderExist : olderExist && !widened,
    earlierLimited: !pagedHistory && olderExist && widened,
    loadingEarlier,
    loadEarlier,
    streamDraft,
    streamedIds,
    clearStreamDraft,
  };
}
