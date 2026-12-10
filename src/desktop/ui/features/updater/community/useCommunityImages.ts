import { useCallback, useState } from "react";
import { communityUrl, imageSourcesFrom, type CommunityGroup, type CommunitySource } from "./communityGroups.ts";

export function useCommunityImages(source: CommunitySource | null) {
  const [tries, setTries] = useState<Record<string, number>>({});

  const srcOf = useCallback(
    (group: CommunityGroup) => {
      if (!source || !group.qr) return null;
      const candidate = imageSourcesFrom(source)[tries[group.id] ?? 0];
      return candidate ? communityUrl(candidate, group.qr) : null;
    },
    [source, tries],
  );

  const fail = useCallback((group: CommunityGroup) => setTries((value) => ({ ...value, [group.id]: (value[group.id] ?? 0) + 1 })), []);
  const retry = useCallback((group: CommunityGroup) => setTries((value) => ({ ...value, [group.id]: 0 })), []);

  return { srcOf, fail, retry };
}
