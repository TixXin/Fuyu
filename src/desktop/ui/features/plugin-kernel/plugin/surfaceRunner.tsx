import { useEffect, useMemo, useState, useSyncExternalStore } from "react";
import { commandsV1, islandSurfaceV1, type IslandSurfaceSnapshot } from "@fuyu/plugin-services";
import { surfacePolicyOf } from "../../../lib/plugin-surface-prefs/prefs";
import { rememberSurfacePlugin } from "../../../lib/plugin-surface-prefs/storage";
import { notifyPluginSurfacePrefsChanged, usePluginSurfacePrefs } from "../../../lib/plugin-surface-prefs/usePluginSurfacePrefs";
import {
  SURFACE_LINE_ITEM,
  mapSurfaceSnapshot,
  type ActivePluginSurfaceLine,
  type SurfaceActionBinding,
} from "../islandSurfaceBridge";
import { windowServices } from "../services";
import { defineSlot } from "../slots";
import { useIslandAction, useIslandContributions } from "../useIslandContributions";
import { useSlotEntries } from "../useSlotEntries";
import "./surfaceRunner.css";

const OWNER = "plugin-kernel";
const pageSlot = defineSlot("island.page/v1");
const lineSlot = defineSlot("island.line/v1");

let currentLine: ActivePluginSurfaceLine | null = null;
const lineListeners = new Set<() => void>();

function setActiveSurfaceLine(next: ActivePluginSurfaceLine | null) {
  if (
    currentLine?.plugin === next?.plugin &&
    currentLine?.text === next?.text &&
    currentLine?.icon === next?.icon &&
    currentLine?.command === next?.command
  ) {
    return;
  }
  currentLine = next;
  for (const listener of [...lineListeners]) listener();
}

function subscribeLine(listener: () => void) {
  lineListeners.add(listener);
  return () => lineListeners.delete(listener);
}

function readLine() {
  return currentLine;
}

function SurfaceLineView() {
  const line = useSyncExternalStore(subscribeLine, readLine, readLine);
  if (!line) return null;
  return (
    <span className="plugin-surface-line" data-plugin={line.plugin} data-icon={line.icon || undefined}>
      <span className="plugin-surface-line__text">{line.text}</span>
    </span>
  );
}

lineSlot.add({ id: SURFACE_LINE_ITEM, component: SurfaceLineView });

function ActionBinder({ id, binding }: { id: string; binding: SurfaceActionBinding }) {
  useIslandAction(id, () => {
    void windowServices
      .get(commandsV1)
      .run({ plugin: binding.plugin, command: binding.command })
      .catch((error: unknown) => console.error(`Failed to run surface command ${binding.plugin}:${binding.command}`, error));
  });
  return null;
}

export function IslandSurfaceRunner() {
  const prefs = usePluginSurfacePrefs();
  const [snapshot, setSnapshot] = useState<IslandSurfaceSnapshot | null>(null);
  const [now, setNow] = useState(() => Date.now());
  const pages = useSlotEntries(pageSlot);

  const pagesByPlugin = useMemo(() => {
    const map = new Map<string, string>();
    for (const entry of pages) {
      if (entry.external && entry.owner && !map.has(entry.owner)) map.set(entry.owner, entry.id);
    }
    return map;
  }, [pages]);

  useEffect(() => {
    const surface = windowServices.get(islandSurfaceV1);
    let cancelled = false;
    const applySnapshot = (next: IslandSurfaceSnapshot) => {
      if (cancelled) return;
      let remembered = false;
      for (const item of next.plugins) {
        if (rememberSurfacePlugin(item.plugin)) remembered = true;
      }
      if (remembered) notifyPluginSurfacePrefsChanged();
      setNow(Date.now());
      setSnapshot(next);
    };
    const off = surface.on("changed", applySnapshot);
    const sync = () => {
      void surface.snapshot().then(applySnapshot, () => undefined);
    };
    sync();
    const offServices = windowServices.watch(sync);
    return () => {
      cancelled = true;
      off();
      offServices();
    };
  }, []);

  useEffect(() => {
    const surface = windowServices.get(islandSurfaceV1);
    const policy = surfacePolicyOf(prefs);
    const push = () => {
      void surface.setPolicy(policy).catch(() => undefined);
    };
    push();
    return windowServices.watch(push);
  }, [prefs]);

  const mapped = useMemo(
    () => mapSurfaceSnapshot(snapshot, prefs, { now, pagesByPlugin }),
    [snapshot, prefs, pagesByPlugin, now],
  );

  useEffect(() => {
    setActiveSurfaceLine(mapped.activeLine);
    return () => setActiveSurfaceLine(null);
  }, [mapped.activeLine]);

  useEffect(() => {
    if (mapped.nextExpiryAt === null) return;
    const wait = Math.max(25, mapped.nextExpiryAt - Date.now() + 25);
    const timer = window.setTimeout(() => setNow(Date.now()), wait);
    return () => window.clearTimeout(timer);
  }, [mapped.nextExpiryAt]);

  useIslandContributions(OWNER, "plugin-kernel.surface", mapped.contributions);

  return (
    <>
      {Object.entries(mapped.actions).map(([id, binding]) => (
        <ActionBinder key={id} id={id} binding={binding} />
      ))}
    </>
  );
}
