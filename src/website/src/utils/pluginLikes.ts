import { useCallback, useEffect, useState } from "react";

const LIKED_KEY = "fuyu-site-liked-plugins";
const RAW_BASE = import.meta.env.VITE_PLUGIN_LIKES_URL;
const BASE = typeof RAW_BASE === "string" ? RAW_BASE.trim().replace(/\/+$/, "") : "";

export const LIKES_ENABLED = /^https:\/\//.test(BASE);

function readLiked(): string[] {
  try {
    const parsed: unknown = JSON.parse(window.localStorage.getItem(LIKED_KEY) ?? "[]");
    return Array.isArray(parsed) ? parsed.filter((item): item is string => typeof item === "string") : [];
  } catch {
    return [];
  }
}

function writeLiked(names: string[]): void {
  try {
    window.localStorage.setItem(LIKED_KEY, JSON.stringify(names));
  } catch {
  }
}

async function requestJson(url: string, init?: RequestInit): Promise<Record<string, unknown> | null> {
  try {
    const response = await fetch(url, { ...init, headers: { accept: "application/json", "content-type": "application/json" } });
    if (!response.ok) return null;
    return (await response.json()) as Record<string, unknown>;
  } catch {
    return null;
  }
}

export interface PluginLikes {
  enabled: boolean;
  counts: Record<string, number>;
  liked: Set<string>;
  toggle: (name: string) => void;
}

export function usePluginLikes(): PluginLikes {
  const [counts, setCounts] = useState<Record<string, number>>({});
  const [liked, setLiked] = useState<Set<string>>(() => new Set(LIKES_ENABLED ? readLiked() : []));

  useEffect(() => {
    if (!LIKES_ENABLED) return;
    let alive = true;
    void requestJson(BASE).then((body) => {
      const likes = body?.likes;
      if (alive && likes && typeof likes === "object") setCounts(likes as Record<string, number>);
    });
    return () => {
      alive = false;
    };
  }, []);

  const toggle = useCallback(
    (name: string) => {
      if (!LIKES_ENABLED) return;
      const next = new Set(liked);
      const adding = !next.has(name);
      if (adding) next.add(name);
      else next.delete(name);
      setLiked(next);
      writeLiked([...next]);
      setCounts((prev) => ({ ...prev, [name]: Math.max(0, (prev[name] ?? 0) + (adding ? 1 : -1)) }));
      void requestJson(`${BASE}/${encodeURIComponent(name)}`, {
        method: "POST",
        body: JSON.stringify({ liked: adding }),
      }).then((body) => {
        if (typeof body?.likes === "number") setCounts((prev) => ({ ...prev, [name]: body.likes as number }));
      });
    },
    [liked],
  );

  return { enabled: LIKES_ENABLED, counts, liked, toggle };
}
