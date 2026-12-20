import { useEffect, useRef, useSyncExternalStore } from "react";
import {
  Activity,
  AlertCircle,
  Battery,
  Bell,
  Bluetooth,
  Calendar,
  Check,
  Clock,
  Info,
  Lock,
  Music,
  Play,
  Rocket,
  Sparkles,
  Sun,
  Timer,
  Volume2,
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
import { pageRequestKeyOf } from "../islandSurfaceInterruptBridge";
import { runIslandAction } from "../useIslandContributions";
import "./surfaceInterruptViews.css";

const INTERRUPT_ICONS: Readonly<Record<string, LucideIcon>> = {
  activity: Activity,
  alert: AlertCircle,
  battery: Battery,
  bell: Bell,
  bluetooth: Bluetooth,
  calendar: Calendar,
  check: Check,
  clock: Clock,
  info: Info,
  lock: Lock,
  music: Music,
  play: Play,
  rocket: Rocket,
  sparkles: Sparkles,
  sun: Sun,
  timer: Timer,
  volume: Volume2,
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

export function SurfaceBannerContent() {
  const banner = useSyncExternalStore(subscribeBanner, () => currentBanner, () => currentBanner);
  if (!banner) return null;
  const icon = renderIcon(banner.icon ?? "bell", 14);
  return (
    <span
      className={`plugin-surface-banner plugin-surface-banner--${banner.grow}`}
      role="status"
      aria-live="polite"
      data-plugin={banner.plugin}
      data-banner-id={banner.id}
      data-banner-grow={banner.grow}
    >
      {icon ? <span className={`plugin-surface-banner__icon${toneClass(banner.tone)}`}>{icon}</span> : null}
      <span className="plugin-surface-banner__copy">
        <span className="plugin-surface-banner__title">{banner.title}</span>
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
  if (!wings?.left) return null;
  return (
    <span className="notch-alert__icon" data-plugin-wings={wings.plugin}>
      <WingSlotContent slot={wings.left} side="left" />
    </span>
  );
}

export function SurfaceWingsTrailing() {
  const wings = useSyncExternalStore(subscribeWings, () => currentWings, () => currentWings);
  if (!wings?.right) return null;
  return (
    <span className="notch-alert__value" data-plugin-wings={wings.plugin}>
      <WingSlotContent slot={wings.right} side="right" />
    </span>
  );
}

export function SurfaceWingsPopup() {
  const wings = useSyncExternalStore(subscribeWings, () => currentWings, () => currentWings);
  if (!wings) return null;
  return (
    <span className="plugin-surface-wing-popup" role="status" aria-live="polite" data-plugin-wings={wings.plugin}>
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
  collapseIsland,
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
  const openedRef = useRef<{ key: string; page: string; plugin: string } | null>(null);
  const requestKey = request ? pageRequestKeyOf(request) : null;

  useEffect(() => {
    if (!request || !request.urgent || dnd || !openPage) {
      if (openedRef.current && !request && mode === "expanded" && page === openedRef.current.page) {
        openedRef.current = null;
        collapseIsland?.();
      } else if (!request) {
        openedRef.current = null;
      }
      return;
    }
    if (openedRef.current?.key === requestKey) return;
    openedRef.current = { key: requestKey!, page: request.page, plugin: request.plugin };
    openPage(request.page);
  }, [request, requestKey, dnd, openPage, collapseIsland, mode, page]);

  useEffect(() => {
    const active = openedRef.current;
    if (!active || !request || !request.urgent) return;
    if (mode === "collapsed" || (page && page !== active.page)) {
      openedRef.current = null;
      onDismiss(request);
    }
  }, [mode, page, request, onDismiss]);
}
