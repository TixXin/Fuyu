import { useCallback, useEffect, useRef, useState } from "react";
import { connection, errorCode } from "../../core/connection.ts";
import { isDemoMode } from "../../core/demoGuard.ts";
import { localCache } from "../../core/localCache.ts";
import { resolveCacheBannerTime } from "../../core/localCacheFormat.ts";
import { catchUp, fetchEarlier, lastSeq, mergeMessages, PAGE_LIMIT, type SyncTail, type TailRequest } from "../../core/transcriptSync.ts";
import type { Message } from "./MessageView.tsx";
import { applyStreamEvent, isStreamEvent, reconcileStreamDraft, type StreamDraft } from "./transcriptStream.ts";

type Appended = { provider: string; sessionId: string; messages: Message[] };

const SAVE_DEBOUNCE_MS = 400;

export type Transcript = {
  messages: Message[] | null;
  problem: string | null;
  cachedSyncedAt: number | null;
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
  const [cachedAt, setCachedAt] = useState<number | null>(null);
  const [lastSyncedAt, setLastSyncedAt] = useState<number | null>(null);
  const [olderExist, setOlderExist] = useState(false);
  const [widened, setWidened] = useState(false);
  const [loadingEarlier, setLoadingEarlier] = useState(false);
  const [streamDraft, setStreamDraft] = useState<StreamDraft | null>(null);
  const [streamedIds, setStreamedIds] = useState<Set<string>>(() => new Set());
  const seen = useRef<Message[] | null>(null);
  seen.current = messages;
  const olderRef = useRef(false);
  olderRef.current = olderExist;
  const liveSynced = useRef(false);
  const onlineRef = useRef(online);
  onlineRef.current = online;
  const draftRef = useRef<StreamDraft | null>(null);
  draftRef.current = streamDraft;
  const sessionEpoch = useRef(0);
  const saveTimer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const pendingSave = useRef<(() => void) | null>(null);

  const flushPendingSave = useCallback(() => {
    if (saveTimer.current) {
      clearTimeout(saveTimer.current);
      saveTimer.current = null;
    }
    const run = pendingSave.current;
    pendingSave.current = null;
    run?.();
  }, []);

  const scheduleSave = useCallback(
    (targetDesktopId: string | null, nextMessages: Message[], hasMore: boolean, immediate: boolean) => {
      if (!targetDesktopId || !provider || !sessionId || isDemoMode()) return;
      const run = () => {
        void localCache.saveTranscript(targetDesktopId, provider, sessionId, nextMessages, hasMore);
      };
      if (saveTimer.current) {
        clearTimeout(saveTimer.current);
        saveTimer.current = null;
      }
      if (immediate) {
        pendingSave.current = null;
        run();
        return;
      }
      pendingSave.current = run;
      saveTimer.current = setTimeout(() => {
        saveTimer.current = null;
        pendingSave.current = null;
        run();
      }, SAVE_DEBOUNCE_MS);
    },
    [provider, sessionId],
  );

  const commitMessages = useCallback((incoming: Message[], reset = false): Message[] => {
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
    return next;
  }, []);

  const clearStreamDraft = useCallback(() => {
    if (draftRef.current === null) return;
    draftRef.current = null;
    setStreamDraft(null);
  }, []);

  useEffect(() => {
    flushPendingSave();
    sessionEpoch.current += 1;
    const epoch = sessionEpoch.current;
    liveSynced.current = false;
    setLoadingEarlier(false);
    setMessages(null);
    seen.current = null;
    setProblem(null);
    setCachedAt(null);
    setLastSyncedAt(null);
    setOlderExist(false);
    setWidened(false);
    draftRef.current = null;
    setStreamDraft(null);
    setStreamedIds(new Set());
    if (!desktopId || !provider || !sessionId || isDemoMode()) return undefined;
    void localCache.readTranscript<Message>(desktopId, provider, sessionId).then((snap) => {
      if (sessionEpoch.current !== epoch || liveSynced.current || isDemoMode() || !snap || snap.messages.length === 0) return;
      seen.current = snap.messages;
      setMessages(snap.messages);
      setOlderExist(snap.hasMore);
      setCachedAt(snap.syncedAt);
    });
    return () => {
      flushPendingSave();
    };
  }, [desktopId, provider, sessionId, flushPendingSave]);

  useEffect(() => {
    return localCache.onCleared(() => {
      if (onlineRef.current && liveSynced.current) return;
      liveSynced.current = false;
      seen.current = null;
      setMessages(null);
      setCachedAt(null);
      setLastSyncedAt(null);
    });
  }, []);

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
      if (event.provider !== provider || event.sessionId !== sessionId) return;
      const next = commitMessages(event.messages, false);
      setLastSyncedAt(Date.now());
      scheduleSave(desktopId, next, olderRef.current, false);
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
        const fromDiskCache = !liveSynced.current;
        const after = fromDiskCache ? null : lastSeq(seen.current);
        let result = await catchUp(request, ref, after);
        const reset = fromDiskCache || !result.complete;
        if (!result.complete && !fromDiskCache) result = await catchUp(request, ref, null);
        if (!alive) return;
        liveSynced.current = true;
        const next = commitMessages(result.messages, reset);
        const nextOlder = after === null || reset ? result.hasMore : olderRef.current;
        if (after === null || reset) {
          setOlderExist(result.hasMore);
          setWidened(false);
        }
        setCachedAt(null);
        setLastSyncedAt(Date.now());
        setProblem(null);
        scheduleSave(desktopId, next, nextOlder, true);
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
      flushPendingSave();
      void client.request("transcript.unsubscribe", ref).catch(() => undefined);
    };
  }, [online, desktopId, provider, sessionId, commitMessages, clearStreamDraft, scheduleSave, flushPendingSave]);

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
          const next = page.messages.length > 0 ? commitMessages(page.messages, false) : seen.current ?? [];
          setOlderExist(page.hasMore);
          scheduleSave(desktopId, next, page.hasMore, false);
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
        const next = commitMessages(tail.messages, false);
        const more = Boolean(tail.hasMore);
        setOlderExist(more);
        setWidened(true);
        scheduleSave(desktopId, next, more, false);
      })
      .catch(() => undefined)
      .finally(() => {
        if (sessionEpoch.current === epoch) setLoadingEarlier(false);
      });
  }, [desktopId, provider, sessionId, widened, loadingEarlier, pagedHistory, commitMessages, scheduleSave]);

  return {
    messages,
    problem,
    cachedSyncedAt: resolveCacheBannerTime({ online, cachedAt, lastSyncedAt, isDemo: isDemoMode() }),
    canLoadEarlier: online && (pagedHistory ? olderExist : olderExist && !widened),
    earlierLimited: online && !pagedHistory && olderExist && widened,
    loadingEarlier,
    loadEarlier,
    streamDraft,
    streamedIds,
    clearStreamDraft,
  };
}
