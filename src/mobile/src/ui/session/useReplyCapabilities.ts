import { useCallback, useEffect, useRef, useState } from "react";
import { connection, errorCode } from "../../core/connection.ts";
import type { PromptCaps } from "../../core/promptOptions.ts";
import { markSessionLocked } from "../../core/sendQueue.ts";
import { isScreenLockedCaps, isUnlockSensitiveCaps, type ReplyCapabilities } from "./replyState.ts";

export type SessionCaps = PromptCaps & ReplyCapabilities & { canSendPrompt: boolean; needsUnlock: boolean };

export function useReplyCapabilities(input: {
  online: boolean;
  desktopId: string | null;
  epoch: number;
  provider: string;
  sessionId: string;
  working: boolean;
}) {
  const { online, desktopId, epoch, provider, sessionId, working } = input;
  const [caps, setCaps] = useState<SessionCaps | null>(null);
  const [capsError, setCapsError] = useState<string | null>(null);
  const [checking, setChecking] = useState(false);
  const ticketRef = useRef(0);

  const load = useCallback(async (manual: boolean) => {
    const client = connection.rpcFor(desktopId);
    if (!online || !client || !desktopId) return;
    const ticket = ++ticketRef.current;
    if (manual) setChecking(true);
    try {
      const result = await client.request<SessionCaps>("control.capabilities", { provider, sessionId });
      if (ticket !== ticketRef.current) return;
      setCaps(result);
      setCapsError(null);
      markSessionLocked(desktopId, provider, sessionId, isScreenLockedCaps(result), isUnlockSensitiveCaps(result));
    } catch (failure) {
      if (ticket !== ticketRef.current) return;
      setCaps(null);
      setCapsError(errorCode(failure));
    } finally {
      if (manual && ticket === ticketRef.current) setChecking(false);
    }
  }, [online, desktopId, provider, sessionId]);

  useEffect(() => {
    setCaps(null);
    setCapsError(null);
  }, [desktopId, provider, sessionId]);

  useEffect(() => {
    if (!online || !desktopId) return undefined;
    void load(false);
    const client = connection.rpcFor(desktopId);
    const offLock = client?.on("desktop.lock", () => void load(false));
    const offAgents = client?.on("agents.changed", () => void load(false));
    return () => {
      offLock?.();
      offAgents?.();
    };
  }, [online, desktopId, epoch, working, load]);

  const recheck = useCallback(() => load(true), [load]);
  return { caps, capsError, checking, recheck };
}
