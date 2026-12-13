import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { askV1, textActionsV1, type TextActionInfo } from "@fuyu/plugin-services";
import { useLocale, useTranslation } from "../../../i18n";
import { islandNoticesV1 } from "../../../lib/island-notices/service";
import {
  onDroppedContent,
  onDroppedFilesRequest,
  setHasPluginFileHandlers,
  type DroppedHtmlPayload,
} from "../../plugin-kernel/shellFiles.ts";
import { windowServices } from "../../plugin-kernel/services";
import { classifyShellPaths, listenShellFiles, syncShellIntegration, takePendingShellFiles } from "./api.ts";
import { buildContentDropActions, payloadTextOf, type ContentDropAction } from "./contentDrop.ts";
import { callArgs, collectHandlers, offerTitle, registeredExtensions, type Offer } from "./fileHandlers.ts";
import {
  contentDropNotice,
  failedNotice,
  noHandlerNotice,
  pickNotice,
  SHELF_ACTION_ID,
  SHELL_NOTICE_OWNER,
  unreadableNotice,
} from "./notices.ts";
import { planBatch, type ShellBatch } from "./plan.ts";
import { runPluginCommand, useCommandItems } from "./useCommandItems.ts";
import { useShellIntegrationEnabled } from "./useShellIntegrationEnabled.ts";

const notices = windowServices.get(islandNoticesV1);
const textActionsClient = windowServices.get(textActionsV1);
const askClient = windowServices.get(askV1);
const SYNC_DELAY_MS = 1500;
const HOST_WAIT_MS = 12_000;

type QueuedBatch = ShellBatch & {
  saveToShelf?: (() => void) | null;
};

export function useShellOpen() {
  const text = useTranslation().island.shellOpen;
  const { locale } = useLocale();
  const items = useCommandItems();
  const [enabled] = useShellIntegrationEnabled();
  const [waited, setWaited] = useState(false);
  const [queue, setQueue] = useState<QueuedBatch[]>([]);
  const entries = useMemo(() => (items ? collectHandlers(items) : waited ? [] : null), [items, waited]);
  const extensions = useMemo(() => registeredExtensions(entries ?? []), [entries]);
  const extensionKey = extensions.join(",");
  const loaded = items !== null;
  const shown = useRef<Offer[]>([]);
  const shownDirectories = useRef<string[]>([]);
  const pendingShelfSave = useRef<(() => void) | null>(null);
  const shownContentActions = useRef<ContentDropAction[]>([]);
  const sourceOfNotice = useRef<ShellBatch["source"]>("open-with");
  const latest = useRef({ text, locale, items: items ?? [] });
  latest.current = { text, locale, items: items ?? [] };

  useEffect(() => {
    setHasPluginFileHandlers((entries?.length ?? 0) > 0);
    return () => setHasPluginFileHandlers(false);
  }, [entries]);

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

  const handleContentDrop = useCallback((payload: DroppedHtmlPayload) => {
    void (async () => {
      const { text: currentText, locale: currentLocale, items: currentItems } = latest.current;
      const shortLocale = currentLocale.toLowerCase().startsWith("en") ? "en" : "zh";
      let pluginTextActions: TextActionInfo[] = [];
      const payloadText = payloadTextOf(payload);
      if (payloadText && (payload.kind === "text" || payload.kind === "url")) {
        try {
          const result = await textActionsClient.actions({ text: payloadText, locale: shortLocale });
          pluginTextActions = result.actions ?? [];
        } catch {
          pluginTextActions = [];
        }
      }
      const actions = buildContentDropActions(payload, {
        commands: currentItems,
        pluginTextActions,
        copy: currentText,
        locale: currentLocale,
      });
      if (actions.length === 0) return;
      shown.current = [];
      pendingShelfSave.current = null;
      shownContentActions.current = actions;
      void notices.notify(contentDropNotice(payload, actions, currentText)).catch((error: unknown) =>
        console.error("Could not show the dropped content notice", error),
      );
    })();
  }, []);

  useEffect(() => {
    drain();
    let cancelled = false;
    let stop: (() => void) | null = null;
    void listenShellFiles(drain)
      .then((unlisten) => (cancelled ? unlisten() : (stop = unlisten)))
      .catch((error: unknown) => console.error("Failed to listen for files opened from the system", error));
    const offDrop = onDroppedFilesRequest((request) => {
      void classifyShellPaths(request.paths)
        .catch(() => ({ files: request.paths, directories: [] as string[], rejected: 0 }))
        .then((classified) => {
          if (cancelled) return;
          setQueue((current) => [
            ...current,
            {
              files: classified.files,
              directories: classified.directories,
              source: "drop",
              rejected: classified.rejected,
              canSaveToShelf: request.saveToShelf !== null,
              saveToShelf: request.saveToShelf,
            },
          ]);
        });
    });
    const offContent = onDroppedContent(handleContentDrop);
    return () => {
      cancelled = true;
      stop?.();
      offDrop();
      offContent();
    };
  }, [drain, handleContentDrop]);

  const run = useCallback(async (offer: Offer, source: ShellBatch["source"], directories: readonly string[]) => {
    for (const call of offer.calls) {
      try {
        await runPluginCommand(offer.entry.pluginId, offer.entry.commandId, callArgs(call, source, directories));
      } catch (error) {
        const reason = error instanceof Error ? error.message : String(error);
        const { text: current, locale: language } = latest.current;
        void notices.notify(failedNotice(offerTitle(offer, language), reason, current)).catch(() => undefined);
        return;
      }
    }
  }, []);

  const runContentAction = useCallback(async (action: ContentDropAction) => {
    try {
      if (action.kind === "open-text-actions") {
        await textActionsClient.open({ text: action.text });
      } else if (action.kind === "open-ask") {
        await askClient.open({ text: action.text });
      } else if (action.kind === "text-action") {
        const shortLocale = latest.current.locale.toLowerCase().startsWith("en") ? "en" : "zh";
        await textActionsClient.run({ id: action.actionId, text: action.text, locale: shortLocale });
      } else {
        await runPluginCommand(action.pluginId, action.commandId, action.args);
      }
    } catch (error) {
      const reason = error instanceof Error ? error.message : String(error);
      void notices.notify(failedNotice(action.title, reason, latest.current.text)).catch(() => undefined);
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
      if (plan.kind === "unreadable") {
        if (batch.source === "drop" && batch.saveToShelf) batch.saveToShelf();
        else show(unreadableNotice(current));
      } else if (plan.kind === "none") {
        if (batch.source === "drop" && batch.saveToShelf) batch.saveToShelf();
        else if (batch.source !== "drop") show(noHandlerNotice(plan.count, current));
      } else if (plan.kind === "run") {
        void run(plan.offer, batch.source, plan.directories);
      } else {
        shownContentActions.current = [];
        shown.current = plan.offers;
        shownDirectories.current = plan.directories;
        pendingShelfSave.current = plan.canSaveToShelf ? (batch.saveToShelf ?? null) : null;
        show(pickNotice(plan.offers, plan.files, current, language, { includeShelf: plan.canSaveToShelf }));
        sourceOfNotice.current = batch.source;
      }
    }
  }, [entries, queue, run]);

  useEffect(() => {
    const off = notices.on("action", ({ pluginId, action }) => {
      if (pluginId !== SHELL_NOTICE_OWNER) return;
      if (action === SHELF_ACTION_ID) {
        const save = pendingShelfSave.current;
        pendingShelfSave.current = null;
        save?.();
        return;
      }
      const offer = shown.current.find((item) => item.key === action);
      if (offer) {
        pendingShelfSave.current = null;
        void run(offer, sourceOfNotice.current, shownDirectories.current);
        return;
      }
      const contentAction = shownContentActions.current.find((item) => item.id === action);
      if (contentAction) {
        void runContentAction(contentAction);
      }
    });
    return () => void off();
  }, [run, runContentAction]);
}
