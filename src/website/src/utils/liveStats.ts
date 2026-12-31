import { useEffect, useState } from "react";

export interface LiveSiteStats {
  version: string;
  stars: number;
  downloads: number;
  updates: number;
  releaseCount: number;
  online: number | null;
  winDirectUrl: string;
  macDirectUrl: string;
  macIntelUrl: string;
}

export const FALLBACK_STATS: LiveSiteStats = {
  version: "0.3.16",
  stars: 585,
  downloads: 4619,
  updates: 33613,
  releaseCount: 78,
  online: null,
  winDirectUrl: "https://fuyu.tix.xin/files/3e22543c68de01a4/Fuyu_0.3.16_x64-setup.exe",
  macDirectUrl: "https://fuyu.tix.xin/files/2085bfcfcc674901/Fuyu_0.3.16_aarch64.dmg",
  macIntelUrl: "",
};

interface RawStatsJson {
  stars?: number;
  downloads?: number;
  updates?: number;
  byTag?: Record<string, number>;
}

interface RawGithubRelease {
  tag_name?: string;
  assets?: Array<{ name?: string; browser_download_url?: string }>;
}

function parseLatestStableTag(byTag?: Record<string, number>): string | null {
  if (!byTag) return null;
  for (const tag of Object.keys(byTag)) {
    if (/^v\d+\.\d+\.\d+$/.test(tag)) return tag.replace(/^v/, "");
  }
  return null;
}

async function fetchStatsJson(): Promise<RawStatsJson | null> {
  const endpoints = ["/data/stats.json", "https://fuyu.tix.xin/data/stats.json"];
  for (const url of endpoints) {
    try {
      const res = await fetch(url, { cache: "no-cache" });
      if (!res.ok) continue;
      const ct = res.headers.get("content-type") || "";
      if (!ct.includes("json")) continue;
      const data = (await res.json()) as RawStatsJson;
      if (typeof data.downloads === "number") return data;
    } catch {
    }
  }
  return null;
}

async function fetchLatestReleaseAssets(): Promise<{
  version?: string;
  winUrl?: string;
  macUrl?: string;
  macIntelUrl?: string;
} | null> {
  try {
    const res = await fetch("https://api.github.com/repos/TixXin/fuyu/releases/latest", {
      headers: { Accept: "application/vnd.github+json" },
    });
    if (!res.ok) return null;
    const data = (await res.json()) as RawGithubRelease;
    const assets = data.assets || [];
    const win = assets.find((a) => a.name?.endsWith("_x64-setup.exe"))?.browser_download_url;
    const mac = assets.find((a) => a.name?.endsWith("_aarch64.dmg"))?.browser_download_url;
    const macIntel = assets.find((a) => a.name?.endsWith("_x64.dmg"))?.browser_download_url;
    return {
      version: data.tag_name?.replace(/^v/, ""),
      winUrl: win,
      macUrl: mac,
      macIntelUrl: macIntel,
    };
  } catch {
    return null;
  }
}

async function pingPulseOnline(): Promise<number | null> {
  if (typeof window === "undefined") return null;
  if (!window.location.hostname.endsWith("fuyu.tix.xin")) return null;
  try {
    const key = "fuyu-site-pulse-id";
    let id = window.sessionStorage.getItem(key);
    if (!id) {
      id = Array.from(crypto.getRandomValues(new Uint8Array(10)), (n) => (n % 36).toString(36)).join("");
      window.sessionStorage.setItem(key, id);
    }
    const res = await fetch("/api/pulse", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ id, visit: true }),
    });
    if (!res.ok) return null;
    const data = (await res.json()) as { online?: number };
    return typeof data.online === "number" && data.online > 0 ? data.online : null;
  } catch {
    return null;
  }
}

export function useLiveSiteStats(): LiveSiteStats {
  const [stats, setStats] = useState<LiveSiteStats>(FALLBACK_STATS);

  useEffect(() => {
    let active = true;
    void (async () => {
      const [rawStats, ghRelease, online] = await Promise.all([
        fetchStatsJson(),
        fetchLatestReleaseAssets(),
        pingPulseOnline(),
      ]);
      if (!active) return;

      const byTagKeys = rawStats?.byTag
        ? Object.keys(rawStats.byTag).filter((k) => k.startsWith("v"))
        : [];
      const detectedVersion =
        ghRelease?.version || parseLatestStableTag(rawStats?.byTag) || FALLBACK_STATS.version;

      setStats({
        version: detectedVersion,
        stars: typeof rawStats?.stars === "number" ? rawStats.stars : FALLBACK_STATS.stars,
        downloads:
          typeof rawStats?.downloads === "number" ? rawStats.downloads : FALLBACK_STATS.downloads,
        updates: typeof rawStats?.updates === "number" ? rawStats.updates : FALLBACK_STATS.updates,
        releaseCount: byTagKeys.length > 0 ? byTagKeys.length : FALLBACK_STATS.releaseCount,
        online,
        winDirectUrl: ghRelease?.winUrl || FALLBACK_STATS.winDirectUrl,
        macDirectUrl: ghRelease?.macUrl || FALLBACK_STATS.macDirectUrl,
        macIntelUrl: ghRelease?.macIntelUrl || "",
      });
    })();

    return () => {
      active = false;
    };
  }, []);

  return stats;
}

export function useAnimatedNumber(target: number, durationMs = 1100): number {
  const [value, setValue] = useState(target);

  useEffect(() => {
    if (typeof window === "undefined") return;
    if (window.matchMedia("(prefers-reduced-motion: reduce)").matches) {
      setValue(target);
      return;
    }
    let frameId = 0;
    const startVal = Math.max(0, Math.round(target * 0.72));
    const startTime = performance.now();

    const tick = (now: number) => {
      const progress = Math.min(1, (now - startTime) / durationMs);
      const eased = 1 - Math.pow(1 - progress, 3);
      setValue(Math.round(startVal + (target - startVal) * eased));
      if (progress < 1) {
        frameId = window.requestAnimationFrame(tick);
      }
    };

    frameId = window.requestAnimationFrame(tick);
    return () => window.cancelAnimationFrame(frameId);
  }, [target, durationMs]);

  return value;
}
