import { useCallback, useEffect, useState } from "react";
import { keepCommunityCopy, readCommunityCopy } from "./communityCopy.ts";
import { loadCommunityList, type CommunityList, type Fetcher } from "./communityGroups.ts";

export type CommunityState = { status: "loading" } | { status: "failed" } | { status: "ready"; list: CommunityList; savedAt: number | null };

const fetcher: Fetcher = (url, init) => fetch(url, init);

function lastRead(): CommunityState {
  const copy = readCommunityCopy();
  if (!copy || copy.groups.length === 0) return { status: "failed" };
  return { status: "ready", list: { groups: copy.groups, source: "raw", images: {} }, savedAt: copy.savedAt };
}

export function useCommunityList() {
  const [state, setState] = useState<CommunityState>({ status: "loading" });
  const [attempt, setAttempt] = useState(0);

  useEffect(() => {
    let alive = true;
    setState({ status: "loading" });
    void loadCommunityList(fetcher).then((list) => {
      if (!alive) return;
      if (list) void keepCommunityCopy(fetcher, list);
      setState(list ? { status: "ready", list, savedAt: null } : lastRead());
    });
    return () => {
      alive = false;
    };
  }, [attempt]);

  const retry = useCallback(() => setAttempt((value) => value + 1), []);
  return { state, retry };
}
