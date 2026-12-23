import { useCallback, useEffect, useMemo, useState, useSyncExternalStore } from "react";
import { Blocks, X } from "lucide-react";
import { pluginRuntime } from "../../features/plugin-kernel/runtime";
import { SlotView } from "../../features/plugin-kernel/SlotView";
import { useDeclaredSlotPoints } from "../../features/plugin-kernel/slotPointsRegistry";
import { defineDynamicSlot, defineSlot, windowSlots, type PluginWindowViewMeta, type SlotEntry } from "../../features/plugin-kernel/slots";
import { useSlotEntries } from "../../features/plugin-kernel/useSlotEntries";
import { useTranslation } from "../../i18n";
import { isMacOS } from "../../lib/platform";
import { useWindowAccent } from "../../lib/theme/useWindowAccent";
import { useWindowLight } from "../../lib/theme/useWindowLight";
import { useWindowSkin } from "../../lib/theme/useWindowSkin";
import { closePluginWindow, listenPluginWindowChrome } from "./api";
import { PluginWindowWaiting } from "./PluginWindowWaiting";
import { filterHostedSlotEntries, resolvePluginWindowView, selectPluginWindowClients } from "./resolvePluginWindowView";
import { usePluginWait } from "./usePluginWait";
import "./PluginWindowApp.css";

type WindowKind = "overlay" | "widget";

const pluginWindowRegistry = windowSlots("plugin-window");
const pluginWindowSlot = defineSlot<Record<string, unknown>, PluginWindowViewMeta>("plugin-window.view/v1", pluginWindowRegistry);

function parseOpacity(raw: string | null): number {
  if (!raw) return 1;
  const parsed = Number(raw);
  if (!Number.isFinite(parsed)) return 1;
  return Math.min(1, Math.max(0.15, parsed));
}

function HostedDynamicSlot({
  slotName,
  windowId,
  props,
}: {
  slotName: string;
  windowId: string;
  props: Record<string, unknown>;
}) {
  const handle = useMemo(
    () => defineDynamicSlot<Record<string, unknown>, PluginWindowViewMeta>(slotName, pluginWindowRegistry),
    [slotName],
  );
  const select = useCallback(
    (items: readonly SlotEntry<Record<string, unknown>, PluginWindowViewMeta>[]) =>
      filterHostedSlotEntries(items, windowId, slotName),
    [windowId, slotName],
  );
  return <SlotView slot={handle} props={props} select={select} />;
}

export function PluginWindowApp() {
  const t = useTranslation();
  useWindowAccent();
  useWindowSkin();
  const light = useWindowLight();
  const declaredPoints = useDeclaredSlotPoints();

  const query = useMemo(() => {
    const params = new URLSearchParams(window.location.search);
    const plugin = params.get("plugin")?.trim() ?? "";
    const windowId = params.get("windowId")?.trim() ?? "";
    const slot = params.get("slot")?.trim() ?? "";
    const kind: WindowKind = params.get("kind")?.trim() === "widget" ? "widget" : "overlay";
    const title = params.get("title")?.trim() ?? "";
    const frameless = params.get("frameless") === "1";
    const opacity = parseOpacity(params.get("opacity"));
    return { plugin, windowId, slot, kind, title, frameless, opacity };
  }, []);

  const [frameless, setFrameless] = useState(query.frameless);
  const [opacity, setOpacity] = useState(query.opacity);

  const clientFilter = useCallback(
    (clients: Parameters<typeof selectPluginWindowClients>[0]) =>
      selectPluginWindowClients(clients, {
        plugin: query.plugin,
        slot: query.slot,
        registry: pluginWindowRegistry,
        declared: declaredPoints,
      }),
    [query.plugin, query.slot, declaredPoints],
  );

  useEffect(() => {
    void pluginRuntime("plugin-window", { filter: clientFilter });
  }, [clientFilter]);

  useEffect(() => {
    let active = true;
    let unlisten: (() => void) | null = null;
    void listenPluginWindowChrome((payload) => {
      if (!active) return;
      if (typeof payload.frameless === "boolean") setFrameless(payload.frameless);
      if (typeof payload.opacity === "number" && Number.isFinite(payload.opacity)) {
        setOpacity(Math.min(1, Math.max(0.15, payload.opacity)));
      }
    }).then((stop) => {
      if (!active) stop();
      else unlisten = stop;
    });
    return () => {
      active = false;
      unlisten?.();
    };
  }, []);

  const closeWindow = useCallback(() => {
    void closePluginWindow().catch(() => undefined);
  }, []);

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      const modClose = (event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "w";
      const escapeClose = query.kind !== "widget" && event.key === "Escape";
      if (!escapeClose && !modClose) return;
      event.preventDefault();
      event.stopImmediatePropagation();
      closeWindow();
    };
    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  }, [query.kind, closeWindow]);

  useSyncExternalStore(
    useCallback((notify) => pluginWindowRegistry.subscribe(() => notify()), []),
    () => pluginWindowRegistry.names("plugin-window").join("\0"),
    () => "",
  );
  const entries = useSlotEntries(pluginWindowSlot);
  const resolved = resolvePluginWindowView({
    plugin: query.plugin,
    windowId: query.windowId,
    slot: query.slot,
    viewEntries: entries,
    registry: pluginWindowRegistry,
  });
  const matched = resolved.ownEntry;
  const baseTitle = query.title || matched?.title || query.windowId;
  const resolvedTitle = baseTitle || query.plugin;
  const headerLabel = baseTitle && query.plugin ? `${baseTitle} · ${query.plugin}` : resolvedTitle;
  const selectOwnEntry = useCallback(
    (items: readonly SlotEntry<Record<string, unknown>, PluginWindowViewMeta>[]) => {
      const current = resolvePluginWindowView({
        plugin: query.plugin,
        windowId: query.windowId,
        slot: query.slot,
        viewEntries: items,
        registry: pluginWindowRegistry,
      });
      return current.ownEntry ? [current.ownEntry] : [];
    },
    [query.plugin, query.windowId, query.slot],
  );
  const slotProps = useMemo(
    () => ({ windowId: query.windowId, kind: query.kind, title: resolvedTitle }),
    [query.windowId, query.kind, resolvedTitle],
  );

  const waiting = usePluginWait(query.plugin);
  const showHeader = query.kind !== "widget" && !frameless;
  const windowClass = `plugin-window plugin-window--${query.kind}${frameless ? " plugin-window--frameless" : ""}`;
  const stageStyle = !isMacOS && opacity < 1 ? { opacity } : undefined;

  return (
    <div className={light ? "island-light" : undefined}>
    <main className="plugin-window-stage" style={stageStyle}>
      <div className={windowClass}>
        {showHeader && (
          <header className="plugin-window__header" data-tauri-drag-region>
            <span className="plugin-window__badge" aria-hidden="true">
              <Blocks size={13} strokeWidth={2} />
            </span>
            <span className="plugin-window__title">{headerLabel}</span>
            <button type="button" className="plugin-window__close" aria-label={t.common.close} onClick={closeWindow}>
              <X size={14} strokeWidth={2} aria-hidden="true" />
            </button>
          </header>
        )}
        <div className="plugin-window__body">
          <div className="plugin-slot">
            {resolved.mode === "hosted-slots"
              ? resolved.hostedSlots.map((slotName) => (
                  <HostedDynamicSlot key={slotName} slotName={slotName} windowId={query.windowId} props={slotProps} />
                ))
              : <SlotView slot={pluginWindowSlot} props={slotProps} select={selectOwnEntry} />}
          </div>
        </div>
      </div>
    </main>
    {waiting && <PluginWindowWaiting onClose={closeWindow} />}
    </div>
  );
}
