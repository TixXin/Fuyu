import { useEffect, useMemo, useRef, useState } from "react";
import {
  commandsV1,
  islandSurfaceV1,
  type IslandSurfaceSnapshot,
} from "@fuyu/plugin-services";
import { useNoticePause } from "../../../lib/notice-pause/useNoticePause";
import { surfacePolicyOf } from "../../../lib/plugin-surface-prefs/prefs";
import { rememberSurfacePlugin, syncPluginSurfaceDemotions } from "../../../lib/plugin-surface-prefs/storage";
import { notifyPluginSurfacePrefsChanged, usePluginSurfacePrefs } from "../../../lib/plugin-surface-prefs/usePluginSurfacePrefs";
import {
  SURFACE_BANNER_ITEM,
  SURFACE_LINE_ITEM,
  SURFACE_WINGS_ITEM,
  mapSurfaceSnapshot,
  type ActivePluginPageRequest,
  type SurfaceActionBinding,
} from "../islandSurfaceBridge";
import { pageRequestKeyOf } from "../islandSurfaceInterruptBridge";
import {
  SurfaceBannerActions,
  SurfaceBannerContent,
  SurfaceWingsLeading,
  SurfaceWingsPopup,
  SurfaceWingsTrailing,
  setActiveSurfaceBanner,
  setActiveSurfaceWings,
  setBannerDismissHandler,
  usePluginPageRequestEffect,
} from "./surfaceInterruptViews";
import { SurfaceLineView, setActiveSurfaceLine } from "./surfaceLineView";
import { subscribeIslandIdleTucked, subscribeIslandIdleTuckMs } from "../islandIdleTuck";
import {
  clearPluginRevealActivated,
  consumeManualTuckDismiss,
  dismissedPluginRevealKeys,
  releasePluginRevealSuppression,
  subscribeIslandManualTuck,
  type ActivePluginReveal,
} from "../islandSurfaceDismiss";
import { windowServices } from "../services";
import { defineSlot, type IslandAlertMeta, type IslandNoticeMeta } from "../slots";
import { useIslandAction, useIslandContributions } from "../useIslandContributions";
import { useSlotEntries } from "../useSlotEntries";

const OWNER = "plugin-kernel";
const pageSlot = defineSlot("island.page/v1");
const lineSlot = defineSlot("island.line/v1");
const noticeSlot = defineSlot<object, IslandNoticeMeta<object>>("island.notice/v1");
const alertSlot = defineSlot<object, IslandAlertMeta<object>>("island.alert/v1");

lineSlot.add({ id: SURFACE_LINE_ITEM, component: SurfaceLineView });
noticeSlot.add({ id: SURFACE_BANNER_ITEM, order: 35, component: SurfaceBannerContent, actions: SurfaceBannerActions });
alertSlot.add({ id: SURFACE_WINGS_ITEM, order: 80, component: SurfaceWingsLeading, trailing: SurfaceWingsTrailing, popup: SurfaceWingsPopup });

function ActionBinder({ id, binding }: { id: string; binding: SurfaceActionBinding }) {
  useIslandAction(id, () => {
    clearPluginRevealActivated(binding.plugin);
    void windowServices
      .get(islandSurfaceV1)
      .reportFeedback({ plugin: binding.plugin, kind: "action" })
      .catch(() => undefined);
    void windowServices
      .get(commandsV1)
      .run({ plugin: binding.plugin, command: binding.command })
      .catch((error: unknown) => console.error(`Failed to run surface command ${binding.plugin}:${binding.command}`, error));
  });
  return null;
}

export function IslandSurfaceRunner({
  quiet,
  mode,
  page,
  openEnabledPage,
  collapseIsland,
}: {
  quiet?: boolean;
  mode?: string;
  page?: string;
  openEnabledPage?: (page: string) => void;
  collapseIsland?: () => void;
} = {}) {
  const prefs = usePluginSurfacePrefs();
  const { paused } = useNoticePause();
  const dnd = Boolean(quiet) || paused;
  const [snapshot, setSnapshot] = useState<IslandSurfaceSnapshot | null>(null);
  const [now, setNow] = useState(() => Date.now());
  const pages = useSlotEntries(pageSlot);

  const { pagesByPlugin, ownedPagesByPlugin, pluginPagesPolicy } = useMemo(() => {
    const firstMap = new Map<string, string>();
    const policyMap: Record<string, string[]> = {};
    for (const entry of pages) {
      if (!entry.external || !entry.owner) continue;
      if (!firstMap.has(entry.owner)) firstMap.set(entry.owner, entry.id);
      (policyMap[entry.owner] ??= []).push(entry.id);
    }
    const ownedMap = new Map<string, ReadonlySet<string>>(
      Object.entries(policyMap).map(([owner, ids]) => [owner, new Set(ids)]),
    );
    return { pagesByPlugin: firstMap, ownedPagesByPlugin: ownedMap, pluginPagesPolicy: policyMap };
  }, [pages]);

  const policySyncedRef = useRef(false);

  useEffect(() => {
    const surface = windowServices.get(islandSurfaceV1);
    let cancelled = false;
    const applySnapshot = (next: IslandSurfaceSnapshot) => {
      if (cancelled) return;
      let changed = false;
      for (const item of next.plugins) {
        if (rememberSurfacePlugin(item.plugin)) changed = true;
      }
      if (syncPluginSurfaceDemotions(next.demotions, { authoritative: policySyncedRef.current })) changed = true;
      if (changed) notifyPluginSurfacePrefsChanged();
      setNow(Date.now());
      setSnapshot(next);
    };
    const off = surface.on("changed", applySnapshot);
    const sync = () => {
      void surface.snapshot().then(applySnapshot, () => undefined);
    };
    sync();
    const offServices = windowServices.watch(() => {
      policySyncedRef.current = false;
      sync();
    });
    return () => {
      cancelled = true;
      off();
      offServices();
    };
  }, []);

  useEffect(() => {
    const surface = windowServices.get(islandSurfaceV1);
    const policy = { ...surfacePolicyOf(prefs, dnd), pluginPages: pluginPagesPolicy };
    let cancelled = false;
    const push = () => {
      void surface
        .setPolicy(policy)
        .then(() => {
          if (cancelled || policySyncedRef.current) return;
          policySyncedRef.current = true;
          void surface.snapshot().then((next) => {
            if (cancelled) return;
            if (syncPluginSurfaceDemotions(next.demotions, { authoritative: true })) {
              notifyPluginSurfacePrefsChanged();
            }
            setNow(Date.now());
            setSnapshot(next);
          }, () => undefined);
        })
        .catch(() => undefined);
    };
    push();
    const offServices = windowServices.watch(push);
    return () => {
      cancelled = true;
      offServices();
    };
  }, [prefs, dnd, pluginPagesPolicy]);

  const [dismissedReveals, setDismissedReveals] = useState(dismissedPluginRevealKeys);
  const [dismissedPageRequests, setDismissedPageRequests] = useState<ReadonlySet<string>>(() => new Set());
  const mapped = useMemo(
    () =>
      mapSurfaceSnapshot(snapshot, prefs, {
        now,
        pagesByPlugin,
        ownedPagesByPlugin,
        dnd,
        dismissedReveals,
        dismissedPageRequests,
      }),
    [snapshot, prefs, pagesByPlugin, ownedPagesByPlugin, now, dnd, dismissedReveals, dismissedPageRequests],
  );

  const lastActiveRevealRef = useRef<ActivePluginReveal | null>(null);
  useEffect(() => {
    if (mapped.activeReveal) lastActiveRevealRef.current = mapped.activeReveal;
    else releasePluginRevealSuppression();
  }, [mapped.activeReveal, dismissedReveals]);

  useEffect(() => {
    return subscribeIslandManualTuck(() => {
      const dismissed = consumeManualTuckDismiss(lastActiveRevealRef.current, Date.now());
      setDismissedReveals(dismissedPluginRevealKeys());
      if (!dismissed) return;
      void windowServices
        .get(islandSurfaceV1)
        .reportFeedback({ plugin: dismissed, kind: "dismiss" })
        .catch(() => undefined);
    });
  }, []);

  useEffect(() => {
    return subscribeIslandIdleTuckMs((ms) => {
      if (ms === null || ms <= 0) return;
      void windowServices.get(islandSurfaceV1).setPolicy({ idleTuckMs: ms }).catch(() => undefined);
    });
  }, []);

  useEffect(() => {
    return subscribeIslandIdleTucked(() => {
      void windowServices.get(islandSurfaceV1).setPolicy({ idleTucked: true }).catch(() => undefined);
    });
  }, []);

  useEffect(() => {
    setActiveSurfaceLine(mapped.activeLine);
    return () => setActiveSurfaceLine(null);
  }, [mapped.activeLine]);

  useEffect(() => {
    setActiveSurfaceBanner(mapped.activeBanner);
    return () => setActiveSurfaceBanner(null);
  }, [mapped.activeBanner]);

  useEffect(() => {
    setActiveSurfaceWings(mapped.activeWings);
    return () => setActiveSurfaceWings(null);
  }, [mapped.activeWings]);

  useEffect(() => {
    setBannerDismissHandler((plugin) => {
      void windowServices
        .get(islandSurfaceV1)
        .reportFeedback({ plugin, kind: "dismiss", target: "banner" })
        .catch(() => undefined);
    });
    return () => setBannerDismissHandler(null);
  }, []);

  const dismissPageRequest = useMemo(
    () => (req: ActivePluginPageRequest) => {
      const key = pageRequestKeyOf(req);
      setDismissedPageRequests((prev) => (prev.has(key) ? prev : new Set([...prev, key].slice(-32))));
      void windowServices
        .get(islandSurfaceV1)
        .reportFeedback({ plugin: req.plugin, kind: "dismiss", target: "pageRequest" })
        .catch(() => undefined);
    },
    [],
  );

  usePluginPageRequestEffect({
    request: mapped.activePageRequest,
    mode,
    page,
    dnd,
    openPage: openEnabledPage,
    collapseIsland,
    onDismiss: dismissPageRequest,
  });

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
