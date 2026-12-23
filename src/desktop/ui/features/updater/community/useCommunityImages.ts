import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { communityUrl, loadCommunityImage, type CommunityGroup, type CommunityList } from "./communityGroups.ts";

export function useCommunityImages(list: CommunityList | null) {
  const [shown, setShown] = useState<Record<string, string | null>>({});
  const made = useRef(new Set<string>());
  const alive = useRef(false);

  const urlOf = useCallback((image: Blob) => {
    const url = URL.createObjectURL(image);
    made.current.add(url);
    return url;
  }, []);

  useLayoutEffect(() => {
    setShown(Object.fromEntries(Object.entries(list?.images ?? {}).map(([file, image]) => [file, urlOf(image)])));
  }, [list, urlOf]);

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
      if (known !== undefined) return known;
      return list.source === "api" ? null : communityUrl(list.source, group.qr);
    },
    [list, shown],
  );

  const load = useCallback(
    async (file: string) => {
      if (list?.source === "site") return;
      const image = await loadCommunityImage((url, init) => fetch(url, init), file);
      if (image && alive.current) setShown((value) => ({ ...value, [file]: urlOf(image) }));
    },
    [list, urlOf],
  );

  const fail = useCallback(
    (group: CommunityGroup) => {
      const file = group.qr;
      if (!file) return;
      const tried = Boolean(shown[file]);
      setShown((value) => ({ ...value, [file]: null }));
      if (!tried) void load(file);
    },
    [load, shown],
  );

  const retry = useCallback(
    (group: CommunityGroup) => {
      const file = group.qr;
      if (!file) return;
      if (list?.source === "api") void load(file);
      else setShown(({ [file]: _dropped, ...rest }) => rest);
    },
    [list, load],
  );

  const slow = useCallback((group: CommunityGroup) => void (group.qr && load(group.qr)), [load]);

  return { srcOf, fail, retry, slow };
}
