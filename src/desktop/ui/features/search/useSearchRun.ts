import { useCallback, useState } from "react";
import type { SearchLocale } from "@fuyu/plugin-services";
import { useErrorText, useTranslation } from "../../i18n";
import { openablePage } from "./islandPages.ts";
import { recordUse, type SearchEntry, type UsageMap } from "./match.ts";
import { loadSearchUsage, saveSearchUsage } from "./storage.ts";
import { searchClient } from "./useSearchResults.ts";

type RunOptions = {
  locale: SearchLocale;
  collapse: () => void;
  openPage: (page: string) => void;
  reset: () => void;
  ownerOf: (source: string) => string | null;
};

export function useSearchRun({ locale, collapse, openPage, reset, ownerOf }: RunOptions) {
  const t = useTranslation().search;
  const errorText = useErrorText();
  const [usage, setUsage] = useState<UsageMap>(loadSearchUsage);
  const [message, setMessage] = useState<string | null>(null);
  const [running, setRunning] = useState(false);

  const remember = useCallback(
    (entry: Pick<SearchEntry, "source" | "id">) => {
      const next = recordUse(usage, entry, Date.now());
      setUsage(next);
      saveSearchUsage(next);
    },
    [usage],
  );

  const run = useCallback(
    async (entry: Pick<SearchEntry, "source" | "id" | "title">, text: string) => {
      if (running) return;
      setRunning(true);
      setMessage(null);
      try {
        const result = await searchClient.run({ source: entry.source, id: entry.id, title: entry.title, text, locale });
        remember(entry);
        if (result.copy) await navigator.clipboard.writeText(result.copy).catch(() => undefined);
        const page = openablePage(result.page, ownerOf(entry.source));
        if (page) {
          reset();
          openPage(page);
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
    [collapse, errorText, locale, openPage, ownerOf, remember, reset, running, t],
  );

  return { run, remember, usage, message, setMessage };
}
