import { useEffect, useState } from "react";
import { useVisibilityInterval } from "../../../lib/useVisibilityInterval";
import { getAgentSessionGitState, type AgentGitState } from "./api";

const SHARE_MS = 4_000;
const PENDING_MS = 60_000;
const SHOWN_MS = 300_000;

type Shared = { at: number; since: number; promise: Promise<AgentGitState | null> };
const shared = new Map<string, Shared>();

function load(cwd: string, since: number) {
  const known = shared.get(cwd);
  if (known && known.since >= since && Date.now() - known.at < SHARE_MS) return known.promise;
  const promise = getAgentSessionGitState(cwd, since).then((state) => state ?? null, () => null);
  shared.set(cwd, { at: Date.now(), since, promise });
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
