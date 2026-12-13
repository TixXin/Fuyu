import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { connection } from "../../core/connection.ts";
import {
  classifyToolOutputError,
  interpretToolOutputAnswer,
  supportsToolOutputProvider,
  type ToolOutputAnswer,
  type ToolOutputLink,
  type ToolOutputLoaded,
  type ToolOutputState,
} from "./toolOutput.ts";

export type ToolOutputContextValue = {
  canFetchFull: boolean;
  link: ToolOutputLink;
  getEntry: (callId: string) => ToolOutputState | undefined;
  fetchFull: (callId: string | undefined, options?: { force?: boolean }) => Promise<ToolOutputLoaded | null>;
};

const EMPTY: ToolOutputContextValue = {
  canFetchFull: false,
  link: null,
  getEntry: () => undefined,
  fetchFull: async () => null,
};

const ToolOutputContext = createContext<ToolOutputContextValue>(EMPTY);

type Props = {
  desktopId: string | null;
  provider: string;
  sessionId: string;
  online: boolean;
  link: ToolOutputLink;
  canFetchFull: boolean;
  children: ReactNode;
};

export function ToolOutputProvider({ desktopId, provider, sessionId, online, link, canFetchFull, children }: Props) {
  const [entries, setEntries] = useState<Record<string, ToolOutputState>>({});
  const entriesRef = useRef(entries);
  entriesRef.current = entries;
  const inflightRef = useRef(new Set<string>());
  const generationRef = useRef(0);
  const onlineRef = useRef(online);
  onlineRef.current = online;
  const linkRef = useRef(link);
  linkRef.current = link;

  useEffect(() => {
    generationRef.current += 1;
    inflightRef.current.clear();
    setEntries({});
  }, [desktopId, provider, sessionId]);

  const getEntry = useCallback((callId: string) => entries[callId], [entries]);

  const fetchFull = useCallback(
    async (callId: string | undefined, options?: { force?: boolean }): Promise<ToolOutputLoaded | null> => {
      const key = callId?.trim() ?? "";
      if (!key) return null;
      const existing = entriesRef.current[key];
      if (!options?.force && existing?.status === "loaded") return existing.data;
      if (inflightRef.current.has(key)) return null;
      const generation = generationRef.current;
      const client = connection.rpcFor(desktopId);
      if (!onlineRef.current || !client) {
        setEntries((current) => ({ ...current, [key]: { status: "error", reason: "offline" } }));
        return null;
      }
      inflightRef.current.add(key);
      if (existing?.status !== "loaded") {
        setEntries((current) => ({ ...current, [key]: { status: "loading" } }));
      }
      const requestedLink = linkRef.current;
      try {
        const answer = await client.request<ToolOutputAnswer>("transcript.toolOutput", { provider, sessionId, callId: key });
        if (generation !== generationRef.current) return null;
        const parsed = interpretToolOutputAnswer(answer, provider, linkRef.current ?? requestedLink);
        if (parsed.ok) {
          setEntries((current) => ({ ...current, [key]: { status: "loaded", data: parsed.data } }));
          return parsed.data;
        }
        setEntries((current) => ({ ...current, [key]: { status: "error", reason: parsed.reason } }));
        return null;
      } catch (failure) {
        if (generation !== generationRef.current) return null;
        const reason = classifyToolOutputError(failure, onlineRef.current);
        setEntries((current) => ({
          ...current,
          [key]: existing?.status === "loaded" ? existing : { status: "error", reason },
        }));
        return null;
      } finally {
        inflightRef.current.delete(key);
      }
    },
    [desktopId, provider, sessionId],
  );

  const value = useMemo<ToolOutputContextValue>(
    () => ({ canFetchFull, link, getEntry, fetchFull }),
    [canFetchFull, link, getEntry, fetchFull],
  );

  return <ToolOutputContext.Provider value={value}>{children}</ToolOutputContext.Provider>;
}

export function useToolOutput(): ToolOutputContextValue {
  return useContext(ToolOutputContext);
}

export { supportsToolOutputProvider };
