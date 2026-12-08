import { useCallback, useState } from "react";
import type { SearchLocale } from "@fuyu/plugin-services";
import { useErrorText, useTranslation } from "../../i18n";
import { recordUse, type SearchEntry, type UsageMap } from "./match.ts";
import { loadSearchUsage, saveSearchUsage } from "./storage.ts";
import { searchClient } from "./useSearchResults.ts";

const OPENABLE_PAGES = new Set(["todo", "calendar", "music", "clipboard", "shelf", "screenshots", "timer", "qq", "agents", "translation"]);

type RunOptions = {
  locale: SearchLocale;
  collapse: () => void;
  openPage: (page: string) => void;
  reset: () => void;
};

export function useSearchRun({ locale, collapse, openPage, reset }: RunOptions) {
  const t = useTranslation().search;
  const errorText = useErrorText();
  const [usage, setUsage] = useState<UsageMap>(loadSearchUsage);
  const [message, setMessage] = useState<string | null>(null);
  const [running, setRunning] = useState(false);

  const run = useCallback(
    async (entry: Pick<SearchEntry, "source" | "id">, text: string) => {
      if (running) return;
      setRunning(true);
      setMessage(null);
      try {
        const result = await searchClient.run({ source: entry.source, id: entry.id, text, locale });
        const next = recordUse(usage, entry, Date.now());
        setUsage(next);
        saveSearchUsage(next);
        if (result.copy) await navigator.clipboard.writeText(result.copy).catch(() => undefined);
        if (result.page && OPENABLE_PAGES.has(result.page)) {
          reset();
          openPage(result.page);
        } else if (result.keepOpen) {
          setMessage(result.message ?? (result.copy ? t.copied : null));
        } else {
          reset();
          collapse();
        }
      } catch (error) {
        setMessage(t.failed(errorText(error)));
      } finally {
        setRunning(false);
      }
    },
    [collapse, errorText, locale, openPage, reset, running, t, usage],
  );

  return { run, usage, message, setMessage };
}
