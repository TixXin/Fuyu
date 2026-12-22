import { useEffect, useState } from "react";
import { useLocale } from "../../i18n";
import { getMediaSourceApp, type MediaSourceApp, type MediaState } from "./api";
import { lacksName, sourceLabel } from "./sourceLabel.ts";

const UNKNOWN: MediaSourceApp = { icon: null, name: null };
const apps = new Map<string, Promise<MediaSourceApp>>();
const appNames = new Map<string, Promise<string | null>>();

function sourceApp(source: string): Promise<MediaSourceApp> {
  let request = apps.get(source);
  if (!request) {
    request = getMediaSourceApp(source).then((app) => ({ icon: app?.icon ?? null, name: app?.name ?? null }), () => UNKNOWN);
    apps.set(source, request);
  }
  return request;
}

function sourceName(source: string): Promise<string | null> {
  let request = appNames.get(source);
  if (!request) {
    request = getMediaSourceApp(source, false).then((app) => app?.name ?? null, () => null);
    appNames.set(source, request);
  }
  return request;
}

export function useSourceNames(sources: readonly { id: string; label: string }[]) {
  const { locale } = useLocale();
  const [names, setNames] = useState<Record<string, string | null>>({});
  const ids = sources.filter(lacksName).map((source) => source.id).join("\n");

  useEffect(() => {
    let cancelled = false;
    for (const id of ids.split("\n").filter(Boolean)) {
      void sourceName(id).then((name) => {
        if (!cancelled) setNames((current) => ((current[id] ?? null) === name ? current : { ...current, [id]: name }));
      });
    }
    return () => {
      cancelled = true;
    };
  }, [ids]);

  return (source: { id: string; label: string }) =>
    sourceLabel({ sourceApp: source.id, activeSessionId: source.id, sessions: [source] }, names[source.id] ?? null, locale) ?? source.label;
}

export function useMediaSource(state: MediaState, enabled = true) {
  const source = enabled ? state.sourceApp : null;
  const { locale } = useLocale();
  const [found, setFound] = useState<{ source: string; app: MediaSourceApp } | null>(null);

  useEffect(() => {
    if (!source) return;
    let cancelled = false;
    void sourceApp(source).then((app) => {
      if (!cancelled) setFound({ source, app });
    });
    return () => {
      cancelled = true;
    };
  }, [source]);

  const app = source && found?.source === source ? found.app : UNKNOWN;
  return { label: enabled ? sourceLabel(state, app.name, locale) : null, icon: app.icon };
}
