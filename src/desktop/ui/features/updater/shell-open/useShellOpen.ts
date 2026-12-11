import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useLocale, useTranslation } from "../../../i18n";
import { islandNoticesV1 } from "../../../lib/island-notices/service";
import { onDroppedFiles } from "../../plugin-kernel/shellFiles.ts";
import { windowServices } from "../../plugin-kernel/services";
import { listenShellFiles, syncShellIntegration, takePendingShellFiles } from "./api.ts";
import { callArgs, collectHandlers, offerTitle, registeredExtensions, type Offer } from "./fileHandlers.ts";
import { failedNotice, noHandlerNotice, pickNotice, SHELL_NOTICE_OWNER, unreadableNotice } from "./notices.ts";
import { planBatch, type ShellBatch } from "./plan.ts";
import { runPluginCommand, useCommandItems } from "./useCommandItems.ts";
import { useShellIntegrationEnabled } from "./useShellIntegrationEnabled.ts";

const notices = windowServices.get(islandNoticesV1);
const SYNC_DELAY_MS = 1500;
const HOST_WAIT_MS = 12_000;

export function useShellOpen() {
  const text = useTranslation().island.shellOpen;
  const { locale } = useLocale();
  const items = useCommandItems();
  const [enabled] = useShellIntegrationEnabled();
  const [waited, setWaited] = useState(false);
  const [queue, setQueue] = useState<ShellBatch[]>([]);
  const entries = useMemo(() => (items ? collectHandlers(items) : waited ? [] : null), [items, waited]);
  const extensions = useMemo(() => registeredExtensions(entries ?? []), [entries]);
  const extensionKey = extensions.join(",");
  const loaded = items !== null;
  const shown = useRef<Offer[]>([]);
  const sourceOfNotice = useRef<ShellBatch["source"]>("open-with");
  const latest = useRef({ text, locale });
  latest.current = { text, locale };

  useEffect(() => {
    const timer = setTimeout(() => setWaited(true), HOST_WAIT_MS);
    return () => clearTimeout(timer);
  }, []);

  useEffect(() => {
    if (!loaded) return;
    const timer = setTimeout(() => {
      void syncShellIntegration({ enabled, extensions: extensionKey ? extensionKey.split(",") : [], menuLabel: text.menuLabel }).catch((error: unknown) =>
        console.error("Failed to update the system context menu entries", error),
      );
    }, SYNC_DELAY_MS);
    return () => clearTimeout(timer);
  }, [enabled, extensionKey, loaded, text.menuLabel]);

  const drain = useCallback(() => {
    void takePendingShellFiles()
      .then((batches) => {
        if (batches.length > 0) setQueue((current) => [...current, ...batches]);
      })
      .catch((error: unknown) => console.error("Failed to read the files opened from the system", error));
  }, []);

  useEffect(() => {
    drain();
    let cancelled = false;
    let stop: (() => void) | null = null;
    void listenShellFiles(drain)
      .then((unlisten) => (cancelled ? unlisten() : (stop = unlisten)))
      .catch((error: unknown) => console.error("Failed to listen for files opened from the system", error));
    const offDrop = onDroppedFiles((files) => setQueue((current) => [...current, { files, source: "drop", rejected: 0 }]));
    return () => {
      cancelled = true;
      stop?.();
      offDrop();
    };
  }, [drain]);

  const run = useCallback(async (offer: Offer, source: ShellBatch["source"]) => {
    for (const call of offer.calls) {
      try {
        await runPluginCommand(offer.entry.pluginId, offer.entry.commandId, callArgs(call, source));
      } catch (error) {
        const reason = error instanceof Error ? error.message : String(error);
        const { text: current, locale: language } = latest.current;
        void notices.notify(failedNotice(offerTitle(offer, language), reason, current)).catch(() => undefined);
        return;
      }
    }
  }, []);

  useEffect(() => {
    if (entries === null || queue.length === 0) return;
    const batches = queue;
    setQueue([]);
    for (const batch of batches) {
      const plan = planBatch(entries, batch);
      const { text: current, locale: language } = latest.current;
      const show = (notice: Parameters<typeof notices.notify>[0]) => void notices.notify(notice).catch((error: unknown) => console.error("Could not show the file handler notice", error));
      if (plan.kind === "unreadable") show(unreadableNotice(current));
      else if (plan.kind === "none") {
        if (batch.source !== "drop") show(noHandlerNotice(plan.count, current));
      } else if (plan.kind === "run") void run(plan.offer, batch.source);
      else {
        shown.current = plan.offers;
        show(pickNotice(plan.offers, plan.files, current, language));
        sourceOfNotice.current = batch.source;
      }
    }
  }, [entries, queue, run]);

  useEffect(() => {
    const off = notices.on("action", ({ pluginId, action }) => {
      if (pluginId !== SHELL_NOTICE_OWNER) return;
      const offer = shown.current.find((item) => item.key === action);
      if (offer) void run(offer, sourceOfNotice.current);
    });
    return () => void off();
  }, [run]);
}
