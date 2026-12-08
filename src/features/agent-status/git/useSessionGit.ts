import { useEffect, useState } from "react";
import { pruneExpiredMap, setBoundedMap, touchBoundedMap } from "../../../lib/boundedCache";
import { useVisibilityInterval } from "../../../lib/useVisibilityInterval";
import { getAgentSessionGitState, type AgentGitState } from "./api";

const SHARE_MS = 4_000;
const PENDING_MS = 60_000;
const SHOWN_MS = 300_000;
const SHARED_LIMIT = 64;

type Shared = { at: number; since: number; promise: Promise<AgentGitState | null> };
const shared = new Map<string, Shared>();

function load(cwd: string, since: number) {
  const now = Date.now();
  const known = touchBoundedMap(shared, cwd);
  if (known && known.since >= since && now - known.at < SHARE_MS) return known.promise;
  pruneExpiredMap(shared, (entry) => now - entry.at >= SHARE_MS);
  const promise = getAgentSessionGitState(cwd, since).then((state) => state ?? null, () => null);
  setBoundedMap(shared, cwd, { at: now, since, promise }, SHARED_LIMIT);
  return promise;
}

export function useSessionGit(cwd: string | null, since: number) {
  const [state, setState] = useState<AgentGitState | null>(null);
  const [tick, setTick] = useState(0);

  useEffect(() => {
    if (!cwd) {
      setState(null);
      return;
    }
    let live = true;
    void load(cwd, since).then((next) => {
      if (live) setState(next);
    });
    return () => {
      live = false;
    };
  }, [cwd, since, tick]);

  const delay = !cwd || !state ? null : state.pullRequest?.checks === "pending" ? PENDING_MS : SHOWN_MS;
  useVisibilityInterval(() => setTick((count) => count + 1), delay);
  return state;
}
