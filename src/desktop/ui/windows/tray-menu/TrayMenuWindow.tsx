import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { disabledBuiltinIds } from "../../features/plugin-kernel/builtinSwitches";
import { useBuiltinPlugins } from "../../features/plugin-kernel/useBuiltinPlugins";
import { useSystemDark } from "../../lib/theme/useResolvedTheme";
import { useWindowAccent } from "../../lib/theme/useWindowAccent";
import { useWindowSkin } from "../../lib/theme/useWindowSkin";
import { shownStatus } from "./builtinEntries";
import { getIslandMenuRows, getTrayMenuState, hasIslandNotch, listenTrayMenuOpen, listenTrayMenuState, trayMenuAction, type IslandMenuRow, type TrayMenuAction, type TrayMenuState } from "./api";
import { IslandMenuCard } from "./IslandMenuCard";
import { useIslandMenuHandlers } from "./useIslandMenuHandlers";
import { islandMenuLight } from "./trayCard";
import { TrayMenuCard } from "./TrayMenuCard";
import { shownTrayCards } from "./pluginCards";
import "./pluginTray";
import { loadTrayMenuLayout } from "./storage";
import type { TrayCardHandlers } from "./types";
import { useTrayMenuPrefs } from "./useTrayMenuPrefs";
import { useTrayMenuSize } from "./useTrayMenuSize";
import { useTrayMenuStatus } from "./useTrayMenuStatus";
import { useTrayShortcuts } from "./useTrayShortcuts";
import "./TrayMenuWindow.css";

function send(action: TrayMenuAction, arg?: string) {
  void trayMenuAction(action, arg).catch((error: unknown) => console.error(`Tray card action ${action} failed`, error));
}

export function TrayMenuWindow() {
  const systemDark = useSystemDark();
  const cardRef = useRef<HTMLDivElement>(null);
  const [state, setState] = useState<TrayMenuState | null>(null);
  const [islandRows, setIslandRows] = useState<IslandMenuRow[] | null>(null);
  const [notch, setNotch] = useState(false);
  const [opened, setOpened] = useState(0);
  const [settled, setSettled] = useState(0);
  const ready = useRef(false);
  const { layout, settings, cardIds, dnd, autostart, reload, toggleDnd, toggleAutostart } = useTrayMenuPrefs();
  useWindowAccent(settings);
  useWindowSkin(settings);
  const { shortcuts, refresh: refreshShortcuts } = useTrayShortcuts();
  const { status, refresh, media, join } = useTrayMenuStatus();
  const statusLayout = layout === "status";
  const plugins = useBuiltinPlugins();
  const off = useMemo(() => new Set(disabledBuiltinIds(plugins)), [plugins]);
  const systemLight = !systemDark;
  const islandLight = useMemo(() => islandMenuLight(settings, systemDark, notch), [notch, settings, systemDark]);
  const activeLight = islandRows ? islandLight : systemLight;

  useEffect(() => {
    if (statusLayout) void refresh();
  }, [refresh, statusLayout]);

  useEffect(() => {
    document.documentElement.classList.toggle("island-light", activeLight);
  }, [activeLight]);

  const open = useCallback(async (rows?: IslandMenuRow[] | null) => {
    if (rows !== undefined) setIslandRows(rows);
    const pending = Promise.all([
      getTrayMenuState().catch((error: unknown) => {
        console.error("Failed to read the tray card state", error);
        return null;
      }),
      reload(),
      refreshShortcuts(),
      loadTrayMenuLayout() === "status" ? refresh() : null,
      rows === undefined ? getIslandMenuRows().then(setIslandRows, (error: unknown) => console.error("Failed to read the island menu", error)) : null,
      hasIslandNotch().then(setNotch),
    ]);
    const stale = ready.current;
    if (stale) setOpened((count) => count + 1);
    const [next] = await pending;
    if (next) {
      ready.current = true;
      setState(next);
    }
    if (stale) setSettled((count) => count + 1);
    else setOpened((count) => count + 1);
  }, [refresh, refreshShortcuts, reload]);

  useEffect(() => {
    let cancelled = false;
    const stops: (() => void)[] = [];
    const keep = (stop: () => void) => (cancelled ? stop() : stops.push(stop));
    void listenTrayMenuOpen((rows) => void open(rows))
      .then(keep)
      .catch((error: unknown) => console.error("Failed to listen for tray menu open", error));
    void listenTrayMenuState(setState)
      .then(keep)
      .catch((error: unknown) => console.error("Failed to listen for tray menu state", error));
    void open();
    return () => {
      cancelled = true;
      stops.forEach((stop) => stop());
    };
  }, [open]);

  useTrayMenuSize(cardRef, opened, settled);

  const handlers = useMemo<TrayCardHandlers>(() => ({
    onAction: (action, arg) => {
      if (action === "toggle_island") setState((current) => current && { ...current, islandVisible: !current.islandVisible, islandBehind: false });
      if (action === "raise_island") setState((current) => current && { ...current, islandBehind: false });
      if (action === "toggle_clipboard_pause") setState((current) => current && { ...current, clipboardPaused: !current.clipboardPaused });
      send(action, arg);
    },
    onDnd: toggleDnd,
    onAutostart: () => void toggleAutostart(),
    onPlayPause: () => void media("media_play_pause"),
    onNext: () => void media("media_next"),
    onJoin: () => {
      void join();
      send("close");
    },
    onOpenPluginSettings: () => {
      send("open_settings", "pluginSettings");
    },
  }), [join, media, toggleAutostart, toggleDnd]);

  const islandHandlers = useIslandMenuHandlers(setIslandRows);

  if (!state) return null;
  if (islandRows) {
    return (
      <div className="tray-menu-window">
        <IslandMenuCard ref={cardRef} rows={islandRows} light={islandLight} mac={state.platform === "macos"} handlers={islandHandlers} />
      </div>
    );
  }
  const live = statusLayout ? shownStatus(status, off) : { media: null, meeting: null, agents: null, now: status.now };
  return (
    <div className="tray-menu-window">
      <TrayMenuCard ref={cardRef} layout={layout} light={systemLight} data={{ state, shortcuts, off, cards: shownTrayCards(state.cards, cardIds), dnd, autostart, ...live }} handlers={handlers} />
    </div>
  );
}
