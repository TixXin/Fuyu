import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { copiedCommunityImage, keepCommunityBlob } from "./communityCopy.ts";
import { communityUrl, loadCommunityImage, type CommunityGroup, type CommunityList } from "./communityGroups.ts";

type Shown = { src: string | null; savedAt: number | null };

function lastImage(group: CommunityGroup): Shown {
  const copy = copiedCommunityImage(group);
  return { src: copy?.data ?? null, savedAt: copy?.savedAt ?? null };
}

export function useCommunityImages(list: CommunityList | null, copied = false) {
  const [shown, setShown] = useState<Record<string, Shown>>({});
  const local = copied || list?.source === "api";
  const made = useRef(new Set<string>());
  const alive = useRef(false);

  const urlOf = useCallback((image: Blob) => {
    const url = URL.createObjectURL(image);
    made.current.add(url);
    return url;
  }, []);

  useLayoutEffect(() => {
    const next: Record<string, Shown> = {};
    for (const group of list?.groups ?? []) {
      const image = group.qr ? list?.images[group.qr] : undefined;
      if (group.qr && (image || local)) next[group.qr] = image ? { src: urlOf(image), savedAt: null } : lastImage(group);
    }
    setShown(next);
  }, [list, local, urlOf]);

  useEffect(() => {
    const urls = made.current;
    alive.current = true;
    return () => {
      alive.current = false;
      for (const url of urls) URL.revokeObjectURL(url);
      urls.clear();
    };
  }, []);

  const srcOf = useCallback(
    (group: CommunityGroup) => {
      if (!list || !group.qr) return null;
      const known = shown[group.qr];
      if (known) return known.src;
      return local ? null : communityUrl(list.source, group.qr);
    },
    [list, local, shown],
  );

  const savedAtOf = useCallback((group: CommunityGroup) => (group.qr && shown[group.qr]?.savedAt) || null, [shown]);

  const load = useCallback(
    async (group: CommunityGroup, file: string) => {
      const image = copied || list?.source === "site" ? null : await loadCommunityImage((url, init) => fetch(url, init), file);
      if (image) void keepCommunityBlob(group, image);
      if (!alive.current) return;
      const next = image ? { src: urlOf(image), savedAt: null } : lastImage(group);
      if (next.src) setShown((value) => ({ ...value, [file]: next }));
    },
    [copied, list, urlOf],
  );

  const fail = useCallback(
    (group: CommunityGroup) => {
      const file = group.qr;
      if (!file) return;
      const tried = Boolean(shown[file]?.src);
      setShown((value) => ({ ...value, [file]: { src: null, savedAt: null } }));
      if (!tried) void load(group, file);
    },
    [load, shown],
  );

  const retry = useCallback(
    (group: CommunityGroup) => {
      const file = group.qr;
      if (!file) return;
      if (local) void load(group, file);
      else setShown(({ [file]: _dropped, ...rest }) => rest);
    },
    [load, local],
  );

  const slow = useCallback((group: CommunityGroup) => void (group.qr && load(group, group.qr)), [load]);

  return { srcOf, savedAtOf, fail, retry, slow };
}
