import { useEffect, useMemo, useState } from "react";
import { getAppVersion } from "../../features/updater/api";
import { BUNDLED_RELEASES } from "../../features/updater/bundledReleases";
import { historyNoteLines } from "../../features/updater/releaseHistory";
import type { ReleaseNoteLine } from "../../features/updater/releaseNotes";
import { isMacOS, useUnsupportedFeatures } from "../../lib/platform";
import { BUILTIN_CATEGORIES, type SettingsCategory } from "../../features/plugin-kernel/settingsCategories";
import whatsNewIndex from "../settings/whatsNewIndex.json";
import { resolveGuideSpan, settingsInSpan } from "./whatsNewSpan";

export type GuideRelease = { version: string; date: string | null; lines: ReleaseNoteLine[] };

export type GuideNewSetting = { page: SettingsCategory; since: string; group: string; title: string };

export type ReleaseGuideData = {
  version: string;
  date: string | null;
  floor: string | null;
  releases: GuideRelease[];
  newSettings: GuideNewSetting[];
  loading: boolean;
};

type IndexEntry = { page: SettingsCategory; since: string } & Record<"zh-CN" | "en", { group: string; title: string }>;

const INDEX_ENTRIES = whatsNewIndex.entries as readonly IndexEntry[];

type Loaded = { version: string; floor: string | null; releases: GuideRelease[] };

const EMPTY: Loaded = { version: "", floor: null, releases: [] };

function pageAvailable(page: string, unsupported: ReturnType<typeof useUnsupportedFeatures>) {
  const builtin = BUILTIN_CATEGORIES.find((category) => category.id === page);
  if (!builtin) return false;
  return !("available" in builtin) || builtin.available({ unsupported, mac: isMacOS });
}

export function useReleaseGuideData(locale: "zh-CN" | "en", fromVersion: string | null): ReleaseGuideData {
  const [loaded, setLoaded] = useState<{ data: Loaded; loading: boolean }>({ data: EMPTY, loading: true });
  const unsupported = useUnsupportedFeatures();

  useEffect(() => {
    let cancelled = false;
    void getAppVersion()
      .catch(() => "")
      .then(async (appVersion) => {
        const span = resolveGuideSpan(BUNDLED_RELEASES, fromVersion, appVersion || null);
        const version = appVersion || span.releases[0]?.version || "";
        const releases = await Promise.all(
          span.releases.map(async (entry) => ({
            version: entry.version,
            date: entry.date,
            lines: await entry.load().then((raw) => historyNoteLines(raw, locale), () => [] as ReleaseNoteLine[]),
          })),
        );
        if (!cancelled) setLoaded({ data: { version, floor: span.floor, releases }, loading: false });
      })
      .catch((error: unknown) => {
        console.error("Failed to load release guide data", error);
        if (!cancelled) setLoaded((current) => ({ ...current, loading: false }));
      });
    return () => {
      cancelled = true;
    };
  }, [fromVersion, locale]);

  const { version, floor, releases } = loaded.data;
  const newSettings = useMemo(
    () => (version
      ? settingsInSpan(INDEX_ENTRIES, floor, version)
          .filter((entry) => pageAvailable(entry.page, unsupported))
          .map((entry) => ({ page: entry.page, since: entry.since, group: entry[locale].group, title: entry[locale].title }))
      : []),
    [floor, locale, unsupported, version],
  );
  return { version, date: releases[0]?.date ?? null, floor, releases, newSettings, loading: loaded.loading };
}
