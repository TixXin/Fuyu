import { useEffect, useMemo, useState, useSyncExternalStore } from "react";
import { clipboardActionsV1, type ClipboardActionEntry, type ClipboardActionWireItem } from "@fuyu/plugin-services";
import { pluginRuntime } from "../plugin-kernel/runtime";
import { windowServices } from "../plugin-kernel/services";
import type { ClipboardHistoryItem } from "./api";
import { getClipboardActions, getClipboardActionsForItem, subscribeClipboardActions, type ClipboardActionIcon, type ClipboardActionSpec } from "./host/actions.mjs";

const host = windowServices.get(clipboardActionsV1);
const ICONS: readonly ClipboardActionIcon[] = ["paste", "plain", "enter", "edit", "wand", "file", "image", "qr", "star", "tag", "snippet", "trash", "pause", "play", "skip", "ai", "key", "eraser"];
const NONE: readonly ClipboardActionEntry[] = [];

export function wireItemOf(item: ClipboardHistoryItem | undefined): ClipboardActionWireItem | null {
  if (!item || item.masked) return null;
  if (item.kind === "image") return item.image ? { id: item.id, kind: "image", preview: item.preview, path: item.image.originalPath } : null;
  if (item.kind === "files") return item.files?.length ? { id: item.id, kind: "files", preview: item.preview, files: item.files } : null;
  if (typeof item.text !== "string") return null;
  return { id: item.id, kind: "text", text: item.text, preview: item.preview, ...(item.truncated ? { truncated: true } : {}) };
}

export function hostActionSpecs(entries: readonly ClipboardActionEntry[], wire: ClipboardActionWireItem, locale: "zh" | "en"): ClipboardActionSpec[] {
  return entries.map((entry) => ({
    id: entry.id,
    label: { zh: entry.label, en: entry.label },
    ...(entry.note ? { note: { zh: entry.note, en: entry.note } } : {}),
    icon: (ICONS as readonly string[]).includes(entry.icon) ? (entry.icon as ClipboardActionIcon) : "wand",
    group: entry.group,
    keywords: entry.keywords,
    order: entry.order,
    run: () => host.run({ id: entry.id, item: wire, locale }),
  }));
}

export function usePopupPluginActions(item: ClipboardHistoryItem | undefined, locale: "zh" | "en", open: boolean): readonly ClipboardActionSpec[] {
  const windowSpecs = useSyncExternalStore(subscribeClipboardActions, getClipboardActions);
  const wire = useMemo(() => wireItemOf(item), [item]);
  const [remote, setRemote] = useState<{ wire: ClipboardActionWireItem | null; entries: readonly ClipboardActionEntry[] }>({ wire: null, entries: NONE });
  useEffect(() => {
    if (!open || !wire) return;
    let alive = true;
    void pluginRuntime("clipboard");
    const load = () => {
      host.actions({ item: wire, locale }).then(
        (answer) => alive && setRemote({ wire, entries: Array.isArray(answer?.actions) ? answer.actions : NONE }),
        () => alive && setRemote({ wire, entries: NONE }),
      );
    };
    load();
    const offWatch = windowServices.watch(load);
    const offChanged = host.on("changed", load);
    return () => {
      alive = false;
      offWatch();
      void offChanged();
    };
  }, [open, wire, locale]);
  return useMemo(() => {
    const local = windowSpecs.length > 0 ? getClipboardActionsForItem(item) : [];
    const fromHost = open && wire && remote.wire === wire ? hostActionSpecs(remote.entries, wire, locale) : [];
    return [...local, ...fromHost];
  }, [windowSpecs, item, open, wire, remote, locale]);
}
