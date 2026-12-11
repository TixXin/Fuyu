import { useCallback, useEffect, useRef, useState } from "react";
import { connection, errorCode } from "../../core/connection.ts";
import { catchUp, lastSeq, mergeMessages, PAGE_LIMIT, type SyncTail, type TailRequest } from "../../core/transcriptSync.ts";
import type { Message } from "./MessageView.tsx";

type Appended = { provider: string; sessionId: string; messages: Message[] };

export type Transcript = {
  messages: Message[] | null;
  problem: string | null;
  canLoadEarlier: boolean;
  loadingEarlier: boolean;
  loadEarlier: () => void;
};

export function useTranscript(desktopId: string | null, provider: string, sessionId: string, online: boolean): Transcript {
  const [messages, setMessages] = useState<Message[] | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [olderExist, setOlderExist] = useState(false);
  const [widened, setWidened] = useState(false);
  const [loadingEarlier, setLoadingEarlier] = useState(false);
  const seen = useRef<Message[] | null>(null);
  seen.current = messages;

  useEffect(() => {
    const client = connection.rpcFor(desktopId);
    if (!online || !client) return undefined;
    let alive = true;
    const ref = { provider, sessionId };
    const request: TailRequest<Message> = (params) => client.request<SyncTail<Message>>("transcript.tail", params);
    const off = client.on("transcript.appended", (data) => {
      const event = data as Appended;
      if (event.provider === provider && event.sessionId === sessionId) setMessages((current) => mergeMessages(current, event.messages));
    });
    void (async () => {
      try {
        const after = lastSeq(seen.current);
        let result = await catchUp(request, ref, after);
        const reset = !result.complete;
        if (reset) result = await catchUp(request, ref, null);
        if (!alive) return;
        setMessages((current) => mergeMessages(reset ? null : current, result.messages));
        if (after === null || reset) {
          setOlderExist(result.hasMore);
          setWidened(false);
        }
        setProblem(null);
        await client.request("transcript.subscribe", result.cursor ? { ...ref, cursor: result.cursor } : ref);
      } catch (failure) {
        if (!alive) return;
        setProblem(errorCode(failure));
        setMessages((current) => current ?? []);
      }
    })();
    return () => {
      alive = false;
      off();
      void client.request("transcript.unsubscribe", ref).catch(() => undefined);
    };
  }, [online, desktopId, provider, sessionId]);

  const loadEarlier = useCallback(() => {
    const client = connection.rpcFor(desktopId);
    if (!client || widened || loadingEarlier) return;
    setLoadingEarlier(true);
    client
      .request<SyncTail<Message>>("transcript.tail", { provider, sessionId, limit: PAGE_LIMIT })
      .then((tail) => {
        setMessages((current) => mergeMessages(current, tail.messages));
        setWidened(true);
      })
      .catch(() => undefined)
      .finally(() => setLoadingEarlier(false));
  }, [desktopId, provider, sessionId, widened, loadingEarlier]);

  return { messages, problem, canLoadEarlier: olderExist && !widened, loadingEarlier, loadEarlier };
}
