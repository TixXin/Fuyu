import { useEffect, useState } from "react";
import { useLocale } from "../../i18n";
import { changelogBetween } from "./marketAutoUpdated";
import { marketClient } from "./pluginMarketActions";

export function useUpdateNotes(name: string, from: string | null | undefined, to: string): { loading: boolean; body: string | null } | null {
  const { locale } = useLocale();
  const [notes, setNotes] = useState<{ key: string; body: string | null } | null>(null);
  const key = from ? `${name}@${from}->${to}:${locale}` : null;
  useEffect(() => {
    if (!key || !from) return;
    let live = true;
    void marketClient
      .details({ name, locale })
      .then((details) => live && setNotes({ key, body: changelogBetween(details.changelog, from, to) }))
      .catch(() => live && setNotes({ key, body: null }));
    return () => {
      live = false;
    };
  }, [from, key, locale, name, to]);
  if (!key) return null;
  return notes?.key === key ? { loading: false, body: notes.body } : { loading: true, body: null };
}
