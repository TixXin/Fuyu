import { useCallback, useEffect, useMemo, useRef } from "react";
import type { IslandContribution } from "../../plugin-kernel/islandContributions";
import { defineSlot } from "../../plugin-kernel/slots";
import { useIslandContributions } from "../../plugin-kernel/useIslandContributions";
import { matchesClipboardShortcut } from "../shortcut";
import { useClipboardCopyCard } from "../useClipboardCopyCard";
import { useClipboardHistory } from "../useClipboardHistory";
import { clipboardIsland } from "./islandState";
import { OWNER } from "./owner.ts";

type RunnerProps = {
  mode: string;
  page: string;
  quiet: boolean;
  openIslandPage: (page: "clipboard") => void;
  collapseIsland: () => void;
  ignoreShortcuts?: boolean;
};

const runnerSlot = defineSlot<RunnerProps>("island.runner/v1");

const ignore = () => undefined;

function useToggle({ mode, page, openIslandPage, collapseIsland }: RunnerProps) {
  const toggledAt = useRef(0);
  return useCallback(() => {
    const now = Date.now();
    if (now - toggledAt.current < 250) return;
    toggledAt.current = now;
    if (mode === "expanded" && page === "clipboard") collapseIsland();
    else openIslandPage("clipboard");
  }, [collapseIsland, mode, openIslandPage, page]);
}

function useShortcutKey(enabled: boolean, shortcut: string, toggle: () => void) {
  useEffect(() => {
    if (!enabled) return;
    const handleKeyDown = (event: KeyboardEvent) => {
      if (!matchesClipboardShortcut(event, shortcut)) return;
      event.preventDefault();
      toggle();
    };
    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [enabled, shortcut, toggle]);
}

function ClipboardRunner(props: RunnerProps) {
  const toggle = useToggle(props);
  const clipboard = useClipboardHistory(props.ignoreShortcuts ? ignore : toggle);
  const copyCard = useClipboardCopyCard(!props.quiet);
  const { settings } = clipboard.clipboardHistory;
  useShortcutKey(!props.ignoreShortcuts && settings.enabled && settings.shortcutEnabled, settings.shortcut, toggle);
  const { openIslandPage } = props;
  const openPage = useCallback(() => openIslandPage("clipboard"), [openIslandPage]);
  clipboardIsland.useProvide(useMemo(() => ({ clipboard, copyCard, openPage }), [clipboard, copyCard, openPage]));
  const list: IslandContribution[] = copyCard.current ? [{ kind: "notice", item: "copy" }] : [];
  useIslandContributions(OWNER, "clipboard.island", list);
  return null;
}

runnerSlot.add({ id: "clipboard.runner", component: ClipboardRunner }, OWNER);
