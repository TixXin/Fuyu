import { useCallback, useRef, type WheelEvent } from "react";
import { Bell, Bot, ChevronUp, Languages } from "lucide-react";
import { SlotView } from "../../features/plugin-kernel/SlotView";
import { externalSlotProps, safeExternalCheck } from "../../features/plugin-kernel/externalSlotProps";
import { useSlotEntries } from "../../features/plugin-kernel/useSlotEntries";
import { useIslandContributed } from "../../features/plugin-kernel/useIslandContributions";
import { PluginIcon } from "../../features/plugin-kernel/PluginIcon";
import { useTranslation } from "../../i18n";
import { shortcutLabel } from "../../lib/shortcut/shortcut";
import { headerDotPages, headerPageOrder, isPageEnabled, isPageShown, pageShortcutLabel, pageShortcutOrder, type IslandFeatures } from "./features";
import { createWheelPageSwitchTracker, handleHeaderWheelSwitch } from "./wheelPageSwitch";
import { pulsePageArrow } from "./usePageArrowKeys";
import { headerSlot, TRAILING_HEADER_IDS, withShortcut, type IslandHeaderContext } from "./slots/header";
import { pageSlot } from "./slots/pageSlot";
import "./slots/builtins";
import type { IslandPage } from "./types";
import { usePanelEditing } from "./custom-panels/panelEditing";
import { usePageHoverSwitch } from "./usePageHoverSwitch";
import { usePagePill } from "./usePagePill";
import { FuyuTextIcon } from "../../components/island-widget/FuyuTextIcon";
import { JellyfishMark } from "../../components/jellyfish/JellyfishMark";
import { FUYU_TEXT_ICON, fuyuPageIconName, JELLYFISH_ICON, pageIconComponent } from "../../components/island-widget/pageIcons";
import { FUYU_PAGE_ID } from "../../lib/settings/customPanels";
import { useHeaderSpotlight } from "./usePluginSpotlight";
import { useWindowDragGesture } from "./useWindowDragGesture";
import { useIslandNotch } from "./notch";
import { useHeaderTabFit } from "./useHeaderTabFit";
import { usePageLabel } from "./usePageLabel";
import { NotchHeaderMore, type NotchHeaderMoreItem } from "./NotchHeaderMore";
import { IslandPluginStatusMark } from "./IslandPluginStatusMark";
import { useNotchHeaderSplit } from "./useNotchHeaderSplit";
import { IslandHeaderDot } from "./IslandHeaderDot";
import "./IslandHeader.css";

const FUYU_TAB_MARK_HEIGHT = 15;
const INTERACTIVE = "button, a, input, textarea, select, label, [role='button'], [contenteditable='true']";

type IslandHeaderProps = {
  page: IslandPage;
  isExpanded?: boolean;
  features: IslandFeatures;
  showTitle: boolean;
  isDetached: boolean;
  agentVisualState: string;
  agentStatusLabel: string;
  onPageChange: (page: IslandPage) => void;
  onCollapse: () => void;
  showCollapseButton?: boolean;
  allowBlankCollapse?: boolean;
  onPointerBlankClick?: () => void;
  onOpenSettings: (section?: "updates") => void;
  onOpenTranslator: (() => void) | null;
  onResetPosition: () => void;
  minimizesToTray: boolean;
  onMinimize: () => void;
  pageDigitModifiers: string;
  hoverSwitchPage: boolean;
  hoverSwitchDelayMs: number;
  wheelSwitchPage?: boolean;
  fuyuTabIcon?: boolean;
  onWindowDragStart: () => void;
};

export function IslandHeader({
  page,
  isExpanded = true,
  features,
  showTitle,
  isDetached,
  agentVisualState,
  agentStatusLabel,
  onPageChange,
  onCollapse,
  showCollapseButton = false,
  allowBlankCollapse = true,
  onPointerBlankClick,
  onOpenSettings,
  onOpenTranslator,
  onResetPosition,
  minimizesToTray,
  onMinimize,
  pageDigitModifiers,
  hoverSwitchPage,
  hoverSwitchDelayMs,
  wheelSwitchPage = false,
  fuyuTabIcon = false,
  onWindowDragStart,
}: IslandHeaderProps) {
  const t = useTranslation();
  const { builtinLabels, pageLabel } = usePageLabel();
  const { hints, status, badges } = useIslandContributed();
  const isPluginStatus = Boolean(status?.plugin);
  const editing = usePanelEditing() !== null;
  const hoverSwitch = usePageHoverSwitch(hoverSwitchPage && !editing && isExpanded, hoverSwitchDelayMs, page, onPageChange);
  const wheelTrackerRef = useRef<ReturnType<typeof createWheelPageSwitchTracker> | null>(null);
  if (wheelTrackerRef.current === null) wheelTrackerRef.current = createWheelPageSwitchTracker();
  const spotlightOf = useHeaderSpotlight();
  const { didDragRef, prepareWindowDrag, cancelWindowDrag } = useWindowDragGesture(false, onWindowDragStart);
  const pages = useSlotEntries(pageSlot);
  const headerEntries = useSlotEntries(headerSlot);
  const dots = headerDotPages(pages, features);
  const dotById = new Map(dots.map((item) => [item.id, item]));
  const shortcutOrder = pageShortcutOrder(features);
  const agentsShown = isPageShown("agents", features);
  const messagesShown = isPageShown("qq", features) && headerEntries.some((item) => item.id === "messages");
  const translationAsTab = Boolean(onOpenTranslator) && features.translation && isPageShown("translation", features) && headerEntries.some((item) => item.id === "translator");
  type HeaderTabEntry =
    | { kind: "dot"; id: IslandPage; item: (typeof dots)[number] }
    | { kind: "agents"; id: IslandPage }
    | { kind: "messages"; id: IslandPage }
    | { kind: "translation"; id: IslandPage };
  const tabs: HeaderTabEntry[] = shortcutOrder.flatMap<HeaderTabEntry>((id) => {
    const dot = dotById.get(id);
    if (dot) return [{ kind: "dot", id: dot.id, item: dot }];
    if (id === "agents" && agentsShown) return [{ kind: "agents", id: "agents" }];
    if (id === "qq" && messagesShown) return [{ kind: "messages", id: "qq" }];
    if (id === "translation" && translationAsTab) return [{ kind: "translation", id: "translation" }];
    return [];
  });
  const agentsTabIndex = agentsShown ? tabs.findIndex((entry) => entry.kind === "agents") : -1;
  const splitIndex = agentsTabIndex >= 0 ? agentsTabIndex + 1 : 0;
  const titleTabs = tabs.slice(0, splitIndex);
  const rowTabs = tabs.slice(splitIndex);
  const startRef = useRef<HTMLDivElement>(null);
  const titleRef = useRef<HTMLDivElement>(null);
  const dotsRef = useRef<HTMLDivElement>(null);
  const leadActionsRef = useRef<HTMLDivElement>(null);
  const actionsRef = useRef<HTMLDivElement>(null);
  const moreElRef = useRef<HTMLButtonElement | null>(null);
  const setMoreEl = useCallback((element: HTMLButtonElement | null) => {
    moreElRef.current = element;
  }, []);
  const notch = useIslandNotch();
  const notchHeader = Boolean(notch && !notch.simulated);
  const headerRef = useRef<HTMLElement>(null);
  const icons = features.pageLayout?.icons;
  const iconName = (id: string) => (id === FUYU_PAGE_ID ? fuyuPageIconName(icons, id, fuyuTabIcon) : icons?.[id]);
  const iconKey = tabs.map((entry) => `${entry.id}:${iconName(entry.id) ?? ""}`).join(",");
  const pillIconKey = dots.map((item) => `${item.id}:${iconName(item.id) ?? ""}`).join(",");
  const tabMetrics = tabs.map((entry) => {
    if (entry.kind !== "dot") return { id: entry.id, textIcon: false };
    const chosen = iconName(entry.id);
    const Custom = chosen === FUYU_TEXT_ICON || chosen === JELLYFISH_ICON ? null : pageIconComponent(chosen, entry.item.external ? undefined : entry.item.icon ?? undefined);
    const textIcon = chosen === FUYU_TEXT_ICON || (!Custom && !entry.item.external && entry.item.icon === FuyuTextIcon);
    return { id: entry.id, textIcon };
  });
  const notchVisibleCount = useNotchHeaderSplit(notchHeader, startRef, titleRef, dotsRef, moreElRef, tabMetrics, iconKey);
  const fitRefs = { header: headerRef, title: titleRef, row: dotsRef, more: moreElRef, actions: [leadActionsRef, actionsRef] };
  const fitKey = [iconKey, showTitle, showCollapseButton, t.island.appName, ...dots.map((item) => pageLabel(item))].join("|");
  const fit = useHeaderTabFit(!notchHeader, fitRefs, tabMetrics, splitIndex, fitKey);
  const visibleCount = notchHeader ? notchVisibleCount : fit.visible;
  const compactTabs = !notchHeader && fit.compact;
  const visibleTabs = tabs.slice(0, visibleCount);
  const visibleIds = new Set<string>(visibleTabs.map((entry) => entry.id));
  const hiddenTabs = tabs.slice(visibleCount);
  const pillRef = usePagePill(headerRef, dotsRef, `${page}|${showTitle}|${pillIconKey}|${compactTabs}|${notchHeader ? 0 : hiddenTabs.length}`);
  const AgentsIcon = pageIconComponent(iconName("agents"), Bot) ?? Bot;
  const MessagesIcon = pageIconComponent(iconName("qq"), Bell) ?? Bell;
  const TranslationIcon = pageIconComponent(iconName("translation"), Languages) ?? Languages;
  const buttons: IslandHeaderContext = {
    page,
    features,
    isDetached,
    onOpenSettings,
    onOpenTranslator,
    hints,
    onResetPosition,
    minimizesToTray,
    onMinimize,
    pageDigitModifiers,
    withShortcut: (label, target) => withShortcut({ features, pageDigitModifiers }, label, target),
    isPageEnabled: (target) => isPageEnabled(target, features),
    isPageShown: (target) => isPageShown(target, features),
  };
  const renderDotIcon = (item: (typeof dots)[number], inMenu = false, iconOnly = inMenu) => {
    const target: IslandPage = item.id;
    const Icon = item.icon;
    const label = pageLabel(item);
    const chosen = iconName(target);
    const Custom = chosen === FUYU_TEXT_ICON || chosen === JELLYFISH_ICON ? null : pageIconComponent(chosen, item.external ? undefined : Icon ?? undefined);
    if (chosen === JELLYFISH_ICON || (iconOnly && (chosen === FUYU_TEXT_ICON || (!Custom && !item.external && Icon === FuyuTextIcon)))) {
      return <JellyfishMark mood="idle" paused height={inMenu ? 14 : FUYU_TAB_MARK_HEIGHT} />;
    }
    if (Custom) return <Custom size={15} strokeWidth={1.8} absoluteStrokeWidth />;
    if (item.external) return <PluginIcon icon={Icon} label={label} size={15} strokeWidth={1.8} owner={item.owner} />;
    return Icon ? <Icon size={Icon === FuyuTextIcon ? 18 : 15} strokeWidth={1.8} absoluteStrokeWidth aria-hidden="true" /> : null;
  };
  const renderDot = (item: (typeof dots)[number]) => {
    const target: IslandPage = item.id;
    const label = pageLabel(item);
    const named = item.external || !(target in builtinLabels);
    return (
      <IslandHeaderDot
        key={target}
        target={target}
        active={page === target}
        external={Boolean(item.external)}
        named={named}
        ariaLabel={withShortcut(buttons, label, target)}
        badge={badges.get(target)}
        spotlight={spotlightOf(item)}
        hoverProps={hoverSwitch(target)}
        icon={renderDotIcon(item, false, compactTabs)}
        onSelect={onPageChange}
      />
    );
  };

  const isHeaderItemEnabled = (item: (typeof headerEntries)[number]) =>
    item.external
      ? safeExternalCheck(item.enabled, externalSlotProps("island.header/v1", buttons) as IslandHeaderContext)
      : (item.enabled?.(buttons) ?? true);

  const leadActions = (
    <SlotView
      slot={headerSlot}
      props={buttons}
      select={(items) => items.filter((item) => item.id !== "messages" && !(translationAsTab && item.id === "translator") && !TRAILING_HEADER_IDS.has(item.id) && isHeaderItemEnabled(item))}
    />
  );

  const renderHeaderSlotButton = (key: string, slotId: "messages" | "translator") => (
    <SlotView
      key={key}
      slot={headerSlot}
      props={buttons}
      select={(items) => items.filter((item) => item.id === slotId && isHeaderItemEnabled(item))}
    />
  );

  const agentStatusIconClassName = `island__agent-status-icon island__agent-status-icon--${isPluginStatus ? "idle" : agentVisualState}`;

  const renderAgentsButton = () => (
    <button
      key="agents"
      className={`island__agent-button${page === "agents" ? " island__agent-button--active" : ""}`}
      type="button"
      aria-label={withShortcut(buttons, isPluginStatus ? t.agent.sessions.open : `${agentStatusLabel} · ${t.agent.sessions.open}`, "agents")}
      aria-pressed={page === "agents"}
      {...hoverSwitch("agents")}
      onClick={(event) => {
        event.stopPropagation();
        onPageChange("agents");
      }}
    >
      <AgentsIcon className={agentStatusIconClassName} size={16} strokeWidth={1.8} absoluteStrokeWidth />
    </button>
  );

  const renderTab = (entry: (typeof tabs)[number]) =>
    entry.kind === "agents"
      ? renderAgentsButton()
      : entry.kind === "messages"
        ? renderHeaderSlotButton("qq", "messages")
        : entry.kind === "translation"
          ? renderHeaderSlotButton("translation", "translator")
          : renderDot(entry.item);

  const agentsPage = pages.find((item) => item.id === "agents");
  const messagesPage = pages.find((item) => item.id === "qq");
  const translationPage = pages.find((item) => item.id === "translation");
  const hiddenMoreItems: NotchHeaderMoreItem[] = hiddenTabs.map((entry) => {
    const shortcut = pageShortcutLabel(features, entry.id, pageDigitModifiers);
    const formattedShortcut = shortcut ? shortcutLabel(shortcut) : null;
    if (entry.kind === "agents") {
      return { id: "agents", label: agentsPage ? pageLabel(agentsPage) : "AI Agent", shortcut: formattedShortcut, icon: <AgentsIcon className={agentStatusIconClassName} size={15} strokeWidth={1.8} absoluteStrokeWidth />, active: page === "agents" };
    }
    if (entry.kind === "messages") {
      return { id: "qq", label: messagesPage ? pageLabel(messagesPage) : t.messages.title, shortcut: formattedShortcut, icon: <MessagesIcon size={15} strokeWidth={1.8} absoluteStrokeWidth />, active: page === "qq" };
    }
    if (entry.kind === "translation") {
      return { id: "translation", label: translationPage ? pageLabel(translationPage) : t.translator.title, shortcut: formattedShortcut, icon: <TranslationIcon size={15} strokeWidth={1.8} absoluteStrokeWidth />, active: page === "translation" };
    }
    return {
      id: entry.item.id,
      label: pageLabel(entry.item),
      shortcut: formattedShortcut,
      icon: renderDotIcon(entry.item, true),
      active: page === entry.item.id,
      spotlight: spotlightOf(entry.item),
    };
  });

  const hasStaticNotchTitle = !agentsShown || showTitle;

  const wheelPages = headerPageOrder(features, onOpenTranslator !== null);
  const handleHeaderWheel = (event: WheelEvent<HTMLElement>) => {
    if (!wheelTrackerRef.current) return;
    handleHeaderWheelSwitch(event, {
      enabled: wheelSwitchPage && isExpanded && !editing,
      pages: wheelPages,
      currentPage: page,
      tracker: wheelTrackerRef.current,
      now: performance.now(),
      devicePixelRatio: typeof window === "undefined" ? 1 : window.devicePixelRatio,
      onPageChange,
      onStep: (step) => pulsePageArrow(step < 0 ? "previous" : "next"),
    });
  };

  return (
    <header
      ref={headerRef}
      className="island__header"
      onWheel={handleHeaderWheel}
      onPointerDown={prepareWindowDrag}
      onPointerUp={cancelWindowDrag}
      onPointerCancel={cancelWindowDrag}
      onClick={(event) => {
        if (didDragRef.current || !allowBlankCollapse) return;
        if (event.target instanceof Element && event.target.closest(INTERACTIVE)) return;
        if (event.detail > 0) (onPointerBlankClick ?? onCollapse)();
        else onCollapse();
      }}
    >
      <span ref={pillRef} className="island__page-pill" aria-hidden="true" />
      <div ref={startRef} className="island__header-start">
      {notchHeader ? (
        <>
          {hasStaticNotchTitle && (
            <div ref={titleRef} className="island__title">
              {!agentsShown && <Bot className={agentStatusIconClassName} size={16} strokeWidth={1.5} absoluteStrokeWidth aria-label={isPluginStatus ? undefined : agentStatusLabel} />}
              <IslandPluginStatusMark status={status} />
              {showTitle && <span>{t.island.appName}</span>}
            </div>
          )}
          <div ref={dotsRef} className="editor-dots" aria-label={t.island.editor}>
            {visibleTabs.map(renderTab)}
          </div>
          {hiddenMoreItems.length > 0 && (
            <NotchHeaderMore items={hiddenMoreItems} page={page} isExpanded={isExpanded} buttonRef={setMoreEl} onSelect={onPageChange} />
          )}
        </>
      ) : (
        <>
          <div ref={titleRef} className="island__title">
            {titleTabs.filter((entry) => visibleIds.has(entry.id)).map(renderTab)}
            {!agentsShown && <Bot className={agentStatusIconClassName} size={16} strokeWidth={1.5} absoluteStrokeWidth aria-label={isPluginStatus ? undefined : agentStatusLabel} />}
            <IslandPluginStatusMark status={status} />
            {showTitle && !compactTabs && <span>{t.island.appName}</span>}
          </div>

          <div ref={dotsRef} className="editor-dots" aria-label={t.island.editor}>
            {rowTabs.filter((entry) => visibleIds.has(entry.id)).map(renderTab)}
            {hiddenMoreItems.length > 0 && (
              <NotchHeaderMore items={hiddenMoreItems} page={page} isExpanded={isExpanded} buttonRef={setMoreEl} onSelect={onPageChange} />
            )}
          </div>
          <div ref={leadActionsRef} className="window-actions window-actions--lead">{leadActions}</div>
        </>
      )}
      </div>

      <button
        className="island__collapse-target"
        type="button"
        aria-label={t.island.collapseIsland}
        data-tooltip=""
        onClick={(event) => {
          event.stopPropagation();
          if (!allowBlankCollapse) return;
          if (event.detail > 0) {
            if (didDragRef.current) return;
            (onPointerBlankClick ?? onCollapse)();
            return;
          }
          onCollapse();
        }}
      />

      <div ref={actionsRef} className="window-actions">
        {notchHeader && leadActions}
        <SlotView slot={headerSlot} props={buttons} select={(items) => items.filter((item) => TRAILING_HEADER_IDS.has(item.id) && isHeaderItemEnabled(item))} />
        {showCollapseButton && (
          <button className="icon-button island-collapse-button" type="button" aria-label={t.island.collapseIsland} onClick={(event) => { event.stopPropagation(); onCollapse(); }}>
            <ChevronUp size={16} strokeWidth={1.6} absoluteStrokeWidth aria-hidden="true" />
          </button>
        )}
      </div>
    </header>
  );
}
