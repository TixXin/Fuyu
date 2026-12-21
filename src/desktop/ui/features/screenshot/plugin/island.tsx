import { lazy, useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { Scissors } from "lucide-react";
import { useTranslation } from "../../../i18n";
import { useIslandOverlayDismiss } from "../../../lib/island-overlay/dismissOverlays";
import { defineSlot, type IslandHeaderMeta, type IslandNoticeMeta, type IslandPageMeta } from "../../plugin-kernel/slots";
import { runIslandAction } from "../../plugin-kernel/useIslandContributions";
import { DelayNotice, DelayNoticeActions } from "../DelayNotice";
import { RecordingNotice, RecordingNoticeActions } from "../RecordingNotice";
import { RecordingPreviewCard } from "../RecordingPreviewCard";
import { ScreenshotNotice, ScreenshotNoticeActions } from "../ScreenshotNotice";
import { panelShownSince, pressedAsPanelOpened } from "../freshPanelClick";
import { DELAY_SECONDS } from "../settings";
import { islandPage } from "./page.ts";
import { screenshotIsland } from "./islandState";
import { OWNER } from "./owner.ts";
import "../ScreenshotDelayMenu.css";

const ScreenshotHistoryPanel = lazy(() => import("../ScreenshotHistoryPanel").then((m) => ({ default: m.ScreenshotHistoryPanel })));

type ScreenshotsPageProps = { embedded?: boolean };

const pageSlot = defineSlot<ScreenshotsPageProps, IslandPageMeta<Readonly<Record<string, unknown>>>>("island.page/v1");

function ScreenshotsPage({ embedded }: ScreenshotsPageProps) {
  return embedded ? <ScreenshotHistoryPanel embedded /> : <ScreenshotHistoryPanel />;
}

type HeaderContext = { hints: ReadonlySet<string> };

const headerSlot = defineSlot<HeaderContext, IslandHeaderMeta<HeaderContext>>("island.header/v1");

type MenuPlace = {
  top: number;
  left: number | null;
  anchorRight: number;
  minLeft: number;
  maxRight: number;
  maxWidth: number;
  maxHeight: number | undefined;
  light: boolean;
  root: Element;
};

const MENU_OFFSET = 6;
const EDGE_INSET = 8;
const MIN_MENU_WIDTH = 100;
const MIN_MENU_HEIGHT = 36;

function measureDelayAnchor(trigger: HTMLElement): MenuPlace {
  const anchor = trigger.getBoundingClientRect();
  const panelEl = trigger.closest(".island__expanded") ?? trigger.closest(".island__surface") ?? trigger.closest(".island");
  const panel = panelEl
    ? panelEl.getBoundingClientRect()
    : { left: 0, top: 0, right: window.innerWidth, bottom: window.innerHeight };
  const minLeft = panel.left + EDGE_INSET;
  const maxRight = Math.max(minLeft, panel.right - EDGE_INSET);
  const maxWidth = Math.max(MIN_MENU_WIDTH, Math.floor(maxRight - minLeft));
  const top = anchor.bottom + MENU_OFFSET;
  const maxHeight = panel.bottom > top + EDGE_INSET
    ? Math.max(MIN_MENU_HEIGHT, Math.floor(panel.bottom - top - EDGE_INSET))
    : undefined;
  const root = trigger.closest(".stage") ?? document.body;
  const light = trigger.closest(".island-light") !== null && root.closest(".island-light") === null;
  return { top, left: null, anchorRight: anchor.right, minLeft, maxRight, maxWidth, maxHeight, light, root };
}

function ScreenshotButton() {
  const t = useTranslation();
  const { startDelayed } = screenshotIsland.use();
  const [place, setPlace] = useState<MenuPlace | null>(null);
  const buttonRef = useRef<HTMLButtonElement>(null);
  const menuRef = useRef<HTMLDivElement>(null);
  const shownAtRef = useRef<number | null>(null);
  const pressedAtRef = useRef<number | null>(null);
  const open = place !== null && Boolean(startDelayed);

  useEffect(() => panelShownSince(buttonRef.current?.closest(".island__expanded") ?? null, () => performance.now(), (at) => {
    shownAtRef.current = at;
  }), []);

  const hide = useCallback(() => setPlace(null), []);
  useIslandOverlayDismiss(open, hide);

  const show = useCallback(() => {
    const trigger = buttonRef.current;
    if (!trigger) return;
    setPlace(measureDelayAnchor(trigger));
  }, []);

  const syncPlace = useCallback(() => {
    const trigger = buttonRef.current;
    const menu = menuRef.current;
    if (!trigger || !menu) return;
    const base = measureDelayAnchor(trigger);
    menu.style.maxWidth = `${base.maxWidth}px`;
    const width = menu.getBoundingClientRect().width;
    const maxLeft = Math.max(base.minLeft, base.maxRight - width);
    const left = Math.max(base.minLeft, Math.min(base.anchorRight - width, maxLeft));
    setPlace((prev) => (
      prev &&
      prev.top === base.top &&
      prev.left === left &&
      prev.maxWidth === base.maxWidth &&
      prev.maxHeight === base.maxHeight &&
      prev.light === base.light &&
      prev.root === base.root
        ? prev
        : { ...base, left }
    ));
  }, []);

  useLayoutEffect(() => {
    if (open) syncPlace();
  }, [open, place?.left, syncPlace]);

  useEffect(() => {
    if (!startDelayed && place !== null) setPlace(null);
  }, [startDelayed, place]);

  useEffect(() => {
    if (!open) return;
    const trigger = buttonRef.current;
    const panelEl = trigger?.closest(".island__expanded") ?? trigger?.closest(".island__surface") ?? trigger?.closest(".island");
    const observer = typeof ResizeObserver !== "undefined" && panelEl ? new ResizeObserver(syncPlace) : null;
    if (panelEl) observer?.observe(panelEl);
    const onPointerDown = (event: PointerEvent) => {
      const target = event.target;
      if (target instanceof Node && (buttonRef.current?.contains(target) || menuRef.current?.contains(target))) return;
      hide();
    };
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      event.stopPropagation();
      hide();
      buttonRef.current?.focus();
    };
    window.addEventListener("pointerdown", onPointerDown, true);
    window.addEventListener("keydown", onKeyDown, true);
    window.addEventListener("blur", hide);
    window.addEventListener("resize", syncPlace);
    return () => {
      observer?.disconnect();
      window.removeEventListener("pointerdown", onPointerDown, true);
      window.removeEventListener("keydown", onKeyDown, true);
      window.removeEventListener("blur", hide);
      window.removeEventListener("resize", syncPlace);
    };
  }, [open, hide, syncPlace]);

  return (
    <span className="island-screenshot-control">
      <button
        ref={buttonRef}
        className="icon-button island-screenshot-button"
        type="button"
        aria-label={t.island.screenshot}
        title={t.screenshot.delay.buttonHint}
        aria-haspopup="menu"
        aria-expanded={open}
        onPointerDown={(event) => {
          event.stopPropagation();
          pressedAtRef.current = performance.now();
        }}
        onClick={(event) => {
          event.stopPropagation();
          hide();
          if (event.detail > 0 && pressedAsPanelOpened(shownAtRef.current, pressedAtRef.current)) return;
          runIslandAction("screenshot.start");
        }}
        onContextMenu={(event) => {
          event.preventDefault();
          event.stopPropagation();
          if (!startDelayed) return;
          if (open) hide();
          else show();
        }}
      >
        <Scissors size={16} strokeWidth={1.5} absoluteStrokeWidth aria-hidden="true" />
      </button>
      {open && place && startDelayed && createPortal(
        <div
          ref={menuRef}
          className={`island-screenshot-delay-menu${place.light ? " island-light" : ""}`}
          role="menu"
          aria-label={t.screenshot.delay.menu}
          data-window-drag="false"
          style={{
            top: place.top,
            left: place.left ?? place.minLeft,
            maxWidth: place.maxWidth,
            maxHeight: place.maxHeight,
            visibility: place.left === null ? "hidden" : undefined,
          }}
          onPointerDown={(event) => event.stopPropagation()}
          onClick={(event) => event.stopPropagation()}
          onContextMenu={(event) => {
            event.preventDefault();
            event.stopPropagation();
          }}
        >
          {DELAY_SECONDS.map((seconds) => (
            <button
              key={seconds}
              type="button"
              role="menuitem"
              className="island-screenshot-delay-menu__item"
              onClick={() => {
                hide();
                startDelayed(seconds);
              }}
            >
              <span>{t.screenshot.delay.option(seconds)}</span>
            </button>
          ))}
        </div>,
        place.root,
      )}
    </span>
  );
}

pageSlot.add({ ...islandPage, component: ScreenshotsPage }, OWNER);
headerSlot.add({ id: "screenshot", order: 40, enabled: ({ hints }) => hints.has("screenshot.start"), component: ScreenshotButton }, OWNER);

type NoticeSources = object;

const noticeSlot = defineSlot<NoticeSources, IslandNoticeMeta<NoticeSources>>("island.notice/v1");
const overlaySlot = defineSlot<object>("island.overlay/v1");

function RecordingContent() {
  const { recording } = screenshotIsland.use();
  return recording && <RecordingNotice recording={recording} />;
}

function RecordingActions() {
  const { recording } = screenshotIsland.use();
  return recording && <RecordingNoticeActions recording={recording} />;
}

function DelayContent() {
  const { delay } = screenshotIsland.use();
  return delay && <DelayNotice delay={delay} />;
}

function DelayActions() {
  const { delay } = screenshotIsland.use();
  return delay && <DelayNoticeActions delay={delay} />;
}

function ScreenshotContent() {
  const { notice } = screenshotIsland.use();
  return notice && <ScreenshotNotice key={notice.taken?.path} notice={notice} />;
}

function ScreenshotActions() {
  const { notice } = screenshotIsland.use();
  return notice && <ScreenshotNoticeActions notice={notice} />;
}

function RecordingPreviewOverlay() {
  const { recording } = screenshotIsland.use();
  return recording ? <RecordingPreviewCard recording={recording} /> : null;
}

noticeSlot.add({ id: "recording", order: 10, component: RecordingContent, actions: RecordingActions }, OWNER);
noticeSlot.add({ id: "delay", order: 15, component: DelayContent, actions: DelayActions }, OWNER);
noticeSlot.add({ id: "screenshot", order: 40, component: ScreenshotContent, actions: ScreenshotActions }, OWNER);
overlaySlot.add({ id: "recording.preview", order: 50, component: RecordingPreviewOverlay }, OWNER);
