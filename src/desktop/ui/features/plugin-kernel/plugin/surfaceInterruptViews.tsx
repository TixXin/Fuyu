import { useEffect, useRef, useSyncExternalStore } from "react";
import {
  Activity,
  AlertCircle,
  Blocks,
  Check,
  Clock,
  Info,
  Play,
  Puzzle,
  Rocket,
  Sparkles,
  Sun,
  Timer,
  X,
  type LucideIcon,
} from "lucide-react";
import type { IslandSurfaceGlowTone, IslandSurfaceWingSlot } from "@fuyu/plugin-services";
import { useTranslation } from "../../../i18n";
import {
  type ActivePluginPageRequest,
  type ActivePluginSurfaceBanner,
  type ActivePluginSurfaceWings,
} from "../islandSurfaceBridge";
import {
  createPluginPageRequestDismissTracker,
  type PluginPageRequestDismissTracker,
} from "../islandSurfaceDismiss";
import { runIslandAction } from "../useIslandContributions";
import "./surfaceInterruptViews.css";

const INTERRUPT_ICONS: Readonly<Record<string, LucideIcon>> = {
  activity: Activity,
  alert: AlertCircle,
  blocks: Blocks,
  check: Check,
  clock: Clock,
  info: Info,
  play: Play,
  puzzle: Puzzle,
  rocket: Rocket,
  sparkles: Sparkles,
  sun: Sun,
  timer: Timer,
};

let currentBanner: ActivePluginSurfaceBanner | null = null;
let currentWings: ActivePluginSurfaceWings | null = null;
let bannerDismissHandler: ((plugin: string) => void) | null = null;
const bannerListeners = new Set<() => void>();
const wingsListeners = new Set<() => void>();

export function setActiveSurfaceBanner(next: ActivePluginSurfaceBanner | null) {
  if (JSON.stringify(currentBanner) === JSON.stringify(next)) return;
  currentBanner = next;
  for (const listener of [...bannerListeners]) listener();
}

export function setActiveSurfaceWings(next: ActivePluginSurfaceWings | null) {
  if (JSON.stringify(currentWings) === JSON.stringify(next)) return;
  currentWings = next;
  for (const listener of [...wingsListeners]) listener();
}

export function setBannerDismissHandler(handler: ((plugin: string) => void) | null) {
  bannerDismissHandler = handler;
}

function subscribeBanner(listener: () => void) {
  bannerListeners.add(listener);
  return () => bannerListeners.delete(listener);
}

function subscribeWings(listener: () => void) {
  wingsListeners.add(listener);
  return () => wingsListeners.delete(listener);
}

function toneClass(tone?: IslandSurfaceGlowTone): string {
  return tone ? ` plugin-surface-tone--${tone}` : "";
}

function renderIcon(name?: string, size = 14) {
  if (!name) return null;
  const Icon = INTERRUPT_ICONS[name.toLowerCase()];
  return Icon ? <Icon size={size} strokeWidth={2} aria-hidden="true" /> : null;
}

function PluginOriginTag({ plugin, sourceName }: { plugin: string; sourceName: string }) {
  return (
    <span className="plugin-surface-source" data-plugin-source={plugin} title={sourceName}>
      <Puzzle size={10} strokeWidth={2} aria-hidden="true" />
      <span className="plugin-surface-source__name">{sourceName}</span>
    </span>
  );
}

export function SurfaceBannerContent() {
  const banner = useSyncExternalStore(subscribeBanner, () => currentBanner, () => currentBanner);
  if (!banner) return null;
  const icon = renderIcon(banner.icon ?? "puzzle", 14) ?? <Puzzle size={14} strokeWidth={2} aria-hidden="true" />;
  const sourceName = banner.sourceName || banner.plugin;
  return (
    <span
      className={`plugin-surface-banner plugin-surface-banner--${banner.grow}`}
      role="status"
      aria-live="polite"
      aria-label={`${sourceName} · ${banner.title}`}
      data-plugin={banner.plugin}
      data-banner-id={banner.id}
      data-banner-grow={banner.grow}
    >
      <span className={`plugin-surface-banner__icon${toneClass(banner.tone)}`}>{icon}</span>
      <span className="plugin-surface-banner__copy">
        <span className="plugin-surface-banner__head">
          <PluginOriginTag plugin={banner.plugin} sourceName={sourceName} />
          <span className="plugin-surface-banner__title">{banner.title}</span>
        </span>
        {banner.body && banner.grow !== "compact" ? (
          <span className="plugin-surface-banner__body">{banner.body}</span>
        ) : null}
      </span>
    </span>
  );
}

export function SurfaceBannerActions() {
  const banner = useSyncExternalStore(subscribeBanner, () => currentBanner, () => currentBanner);
  const closeLabel = useTranslation().common.close;
  if (!banner) return null;
  return (
    <span className="plugin-surface-banner__actions" data-plugin-banner-actions={banner.plugin}>
      {banner.actions.map((action) => (
        <button
          key={action.actionId}
          type="button"
          className={`plugin-surface-banner__btn${action.tone !== "default" ? ` plugin-surface-banner__btn--${action.tone}` : ""}`}
          data-banner-action={action.id}
          title={action.label}
          aria-label={action.label}
          onClick={(event) => {
            event.stopPropagation();
            runIslandAction(action.actionId);
          }}
        >
          {action.label}
        </button>
      ))}
      <button
        type="button"
        className="plugin-surface-banner__close"
        data-banner-dismiss={banner.plugin}
        aria-label={closeLabel}
        title={closeLabel}
        onClick={(event) => {
          event.stopPropagation();
          bannerDismissHandler?.(banner.plugin);
        }}
      >
        <X size={12} strokeWidth={2} aria-hidden="true" />
      </button>
    </span>
  );
}

function WingSlotContent({ slot, side }: { slot?: IslandSurfaceWingSlot; side: "left" | "right" }) {
  if (!slot) return null;
  const icon = renderIcon(slot.icon, 15);
  return (
    <span
      className={`plugin-surface-wing${toneClass(slot.tone)}`}
      data-wing-side={side}
      data-wing-icon={slot.icon || undefined}
    >
      {icon}
      {slot.text ? <span className="plugin-surface-wing__text">{slot.text}</span> : null}
    </span>
  );
}

export function SurfaceWingsLeading() {
  const wings = useSyncExternalStore(subscribeWings, () => currentWings, () => currentWings);
  if (!wings) return null;
  const sourceName = wings.sourceName || wings.plugin;
  return (
    <span
      className="notch-alert__icon plugin-surface-wing-wrap"
      data-plugin-wings={wings.plugin}
      data-plugin-source={wings.plugin}
      title={sourceName}
      aria-label={wings.label ? `${sourceName} · ${wings.label}` : sourceName}
    >
      <span className="plugin-surface-wing-mark" data-plugin-wing-mark="true" aria-hidden="true">
        <Puzzle size={11} strokeWidth={2} />
      </span>
      <WingSlotContent slot={wings.left} side="left" />
    </span>
  );
}

export function SurfaceWingsTrailing() {
  const wings = useSyncExternalStore(subscribeWings, () => currentWings, () => currentWings);
  if (!wings?.right) return null;
  const sourceName = wings.sourceName || wings.plugin;
  return (
    <span
      className="notch-alert__value plugin-surface-wing-wrap"
      data-plugin-wings={wings.plugin}
      data-plugin-source={wings.plugin}
      title={sourceName}
    >
      <WingSlotContent slot={wings.right} side="right" />
    </span>
  );
}

export function SurfaceWingsPopup() {
  const wings = useSyncExternalStore(subscribeWings, () => currentWings, () => currentWings);
  if (!wings) return null;
  const sourceName = wings.sourceName || wings.plugin;
  const accessible = wings.label ? `${sourceName} · ${wings.label}` : sourceName;
  return (
    <span
      className="plugin-surface-wing-popup"
      role="status"
      aria-live="polite"
      aria-label={accessible}
      data-plugin-wings={wings.plugin}
    >
      <PluginOriginTag plugin={wings.plugin} sourceName={sourceName} />
      <WingSlotContent slot={wings.left} side="left" />
      {wings.label ? <span className="plugin-surface-wing-popup__label">{wings.label}</span> : null}
      <WingSlotContent slot={wings.right} side="right" />
    </span>
  );
}

export function usePluginPageRequestEffect({
  request,
  mode,
  page,
  dnd,
  openPage,
  onDismiss,
}: {
  request: ActivePluginPageRequest | null;
  mode?: string;
  page?: string;
  dnd: boolean;
  openPage?: (page: string) => void;
  collapseIsland?: () => void;
  onDismiss: (request: ActivePluginPageRequest) => void;
}) {
  const trackerRef = useRef<PluginPageRequestDismissTracker | null>(null);
  if (trackerRef.current === null) trackerRef.current = createPluginPageRequestDismissTracker();

  useEffect(() => {
    const tracker = trackerRef.current;
    if (!tracker) return;
    const activeRequest = request && request.urgent && !dnd ? request : null;
    if (activeRequest && openPage && tracker.markOpened(activeRequest)) {
      openPage(activeRequest.page);
    }
    const dismissed = tracker.syncView(mode, page, activeRequest);
    if (dismissed && activeRequest) {
      onDismiss(activeRequest);
    }
  }, [request, mode, page, dnd, openPage, onDismiss]);
}
