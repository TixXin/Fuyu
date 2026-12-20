import { useCallback, useMemo } from "react";
import { IslandPages } from "./IslandPages";
import { useTranslation } from "../../i18n";
import { openSettingsWindow } from "../settings/api";
import { takeIslandClickFocus } from "./api";
import { IslandHoverPreview } from "./IslandHoverPreview";
import { useIslandPreviewControl } from "./useIslandPreviewControl";
import { islandHost } from "./islandHost";
import { useIslandSettings } from "../../lib/settings/useIslandSettings";
import { useMigrateLegacySwitches, useSettingsWithBuiltinSwitches } from "../../features/plugin-kernel/useLegacySwitches";
import { IslandShell } from "./IslandShell";
import { IslandTaskbarParts, type IslandShellBase } from "./IslandTaskbarParts";
import { useTaskbarBarWidth, useTaskbarParts } from "./useTaskbarParts";
import { taskbarBarMode, taskbarBarStays } from "./taskbarBar";
import { useIslandWindow } from "./useIslandWindow";
import { useNativeGlassSync } from "./useNativeGlassSync";
import { getExpandedIslandHeight } from "./expandedHeight";
import { getIslandStageStyle } from "./stageStyle";
import { useDevicePixelRatio } from "./useDevicePixelRatio";
import { useGameMode } from "./useGameMode";
import { useIslandKeyboard } from "./useIslandKeyboard";
import { usePageArrowKeys } from "./usePageArrowKeys";
import { usePageSwipe } from "./usePageSwipe";
import { IslandPageArrows } from "./IslandPageArrows";
import { pageShortcutOrder } from "./features";
import { useIslandFeatures } from "./useIslandFeatures";
import { useIslandNavigation, useRememberLastPage } from "./useIslandNavigation";
import { useIslandExpandToggle } from "./useIslandExpandToggle";
import { useIslandTucking } from "./useIslandTucking";
import { useIslandOnTaskbar } from "./useIslandOnTaskbar";
import { useIslandHover } from "./useIslandHover";
import { useIslandCollapsePolicy } from "./useIslandCollapsePolicy";
import { useIslandPopup } from "./useIslandPopup";
import { editGrowWidth, PANEL_EDIT_GROW, usePanelEditing } from "./custom-panels/panelEditing";
import { COLLAPSED_HEIGHT_PX } from "../../lib/settings/settingsLimits";
import { COLLAPSED_ISLAND_HEIGHT, MIN_COLLAPSED_ISLAND_WIDTH, POPUP_ISLAND_WIDTH, grownCollapsedHeight, maxExpandedIslandHeight, panelIslandWidth } from "./layout";
import { useResolvedTheme } from "../../lib/theme/useResolvedTheme";
import { surfaceThemeColors } from "../../lib/theme/themeMode";
import { islandMotionVariables } from "../../lib/theme/islandMotion";
import { useReducedMotion } from "../../lib/theme/useReducedMotion";
import { useIslandActivity } from "./useIslandActivity";
import { useIslandGlass } from "./useIslandGlass";
import { useIslandGlassStatus } from "./useIslandGlassStatus";
import { useAccentColor } from "../../lib/theme/useAccentColor";
import { useWindowSkin } from "../../lib/theme/useWindowSkin";
import { useCollapsedGauges } from "./useCollapsedGauges";
import { mergeIslandDecor, useIslandDecor } from "../../features/plugin-kernel/islandDecor";
import { useTrayLanguage } from "./useTrayLanguage";
import { useTrayMark } from "./useTrayMark";
import { useFirstRunGuide } from "./useFirstRunGuide";
import { useOnboardingDemo } from "./useOnboardingDemo";
import { useIslandFirstHints } from "./useIslandFirstHints";
import { useV2UpgradeNotice } from "./useV2UpgradeNotice";
import { useIslandLayerNotice } from "./useIslandLayerNotice";
import { useSpaceSwitch } from "./useSpaceSwitch";
import { useIslandNotice } from "./islandNotice";
import { islandSideOf, useIslandEdge } from "./useIslandSide";
import { sideColumnTarget } from "./sideColumn";
import { notifyIslandManualTuck } from "../../features/plugin-kernel/islandSurfaceDismiss";
import { IslandRunners } from "./IslandRunners";
import { islandMarginY } from "./islandForm";
import { useAutoIslandForm } from "./autoIslandForm";
import { NOTCH_WING, hasNotchDrop, notchBarWidth, notchExpandedExtra, notchFittedWidth, notchLook, notchPanelWidth, useIslandNotch, useNotchDropSync, useNotchTextRow, useNotchWingNeed } from "./notch";
import { anyNotchText } from "./notchText";
import { useNotchTextModes } from "../../lib/settings/collapsedText";
import "./IslandApp.css";
import { PluginSlot } from "../../features/plugin-kernel/PluginSlot";
import { runIslandAction, useIslandContributed, useSettleIslandContributions } from "../../features/plugin-kernel/useIslandContributions";
import { useCollapsedBarCap, useCollapsedWidth, useNotchWingCap } from "./useCollapsedWidth";
import { effectiveIslandOpacity } from "./idleDim";
import { useIdleDim } from "./useIdleDim";
import { overlaySlot } from "./slots/overlay";
import { SlotView } from "../../features/plugin-kernel/SlotView";
import type { IslandPage } from "./types";
import { useHomePage } from "./useHomePage";
import { noticeMeasure, urgentPopupPage } from "../../features/plugin-kernel/islandContributions";
import { FUYU_PAGE_ID } from "../../lib/settings/customPanels";
import { IslandResize } from "./resize/IslandResize";
import { useIslandResize } from "./resize/useIslandResize";
import { islandPageSize, widestPageWidth } from "./pageSize";
import { useNotchRimView } from "./notch-rim/useNotchRimView";
import { useNotchRingView } from "./notch-ring/useNotchRingView";
import { ringLit } from "./notch-ring/ringPlan";
import { notchRingExtra, notchRingLook } from "../../lib/settings/notchRingSettings";
import { JellyfishStyleContext } from "../../components/jellyfish/jellyfishStyleContext";

const openTranslator = () => {
  runIslandAction("translation.open");
};

export function IslandApp() {
  const t = useTranslation();
  useTrayLanguage();
  const navigation = useIslandNavigation();
  const { mode, isTucked, page, setPage, collapseIsland, tuckIsland, revealIsland, minimizeToEdge, openIslandPage, markHoverOpen } = navigation;
  const edge = useIslandEdge();
  const side = islandSideOf(edge);
  const [storedSettings, setSettings] = useIslandSettings();
  useMigrateLegacySwitches(storedSettings);
  const settings = useResolvedTheme(useSettingsWithBuiltinSwitches(storedSettings));
  useWindowSkin(settings);
  useTrayMark(settings.jellyfishStyle);
  const { lines: contributedLines, alerts, popups, style, settled, preview: contributedPreview, reveal: contributedReveal, status: contributedStatus, summaryGrow, glow: contributedGlow, notices } = useIslandContributed();
  const onTaskbar = useIslandOnTaskbar();
  const notch = useIslandNotch();
  const barStays = taskbarBarStays(onTaskbar, side === null && notch === null);
  const barMode = taskbarBarMode(mode, barStays);
  const game = useGameMode(settings, { mode, isTucked, previewActive: !isTucked && contributedPreview !== null, onTaskbar: onTaskbar.placed, collapseIsland, tuckIsland, revealIsland });
  const director = useMemo(
    () => ({ openIslandPage, collapseIsland, tuckIsland, revealIsland }),
    [openIslandPage, collapseIsland, tuckIsland, revealIsland],
  );
  const { features, openEnabledPage } = useIslandFeatures({
    settings,
    page,
    setPage,
    openIslandPage,
    islandSide: side,
  });
  const isEmptyIsland = useMemo(() => {
    const pages = pageShortcutOrder(features);
    return pages.every((id) => id === FUYU_PAGE_ID);
  }, [features]);
  const emptyGreeting = useFirstRunGuide(director, mode, isEmptyIsland);
  const demo = useOnboardingDemo();
  const decor = useIslandDecor();
  const gauges = useCollapsedGauges(barMode !== "collapsed" || isTucked || game.quiet);
  const collapsedSlots = useMemo(() => mergeIslandDecor([decor, gauges]), [decor, gauges]);

  const firstHints = useIslandFirstHints({
    mode,
    isTucked,
    quiet: game.quiet,
    demoActive: demo.active,
    pageSwipe: settings.pageSwipe,
    islandExpandShortcut: settings.islandExpandShortcut,
  });
  const v2Upgrade = useV2UpgradeNotice({
    mode,
    isTucked,
    quiet: game.quiet,
    demoActive: demo.active,
  });
  const layerNotice = useIslandLayerNotice({ mode, isTucked, shortcut: settings.islandLayerShortcut });
  const space = useSpaceSwitch({ sweepOn: settings.notchRingSpaceSwitch, numberOn: settings.notchRingSpaceNumber, active: notch !== null && !notch.simulated && mode === "collapsed" && !isTucked && !game.quiet });
  const autoForm = useAutoIslandForm();
  const barText = settings.showCollapsedText && !notch;
  const notchModes = useNotchTextModes();
  const notchText = notch !== null && settings.showCollapsedText && anyNotchText(notchModes);
  const notchRow = useNotchTextRow();
  const grow = barMode === "collapsed" && !isTucked && notch === null && side === null ? summaryGrow : null;
  const effectiveWidthMode = notch || onTaskbar.docked ? "auto" : settings.collapsedWidthMode;
  const notchWingCap = useNotchWingCap(settings.collapsedScale, notch?.width);
  const notchWingLimit = notch ? Math.min(settings.notchWingMax, notchWingCap) : settings.notchWingMax;
  const notchWingNeed = useNotchWingNeed();
  const activeNotchWing = notch ? Math.max(notchWingLimit, notchWingNeed ?? 0) : 0;
  const barCap = useCollapsedBarCap(settings.collapsedScale, settings.collapsedWidthExtra, onTaskbar.docked, effectiveWidthMode);
  const widthCap = notch ? Math.max(barCap, MIN_COLLAPSED_ISLAND_WIDTH + activeNotchWing - NOTCH_WING + 4) : barCap;
  const textWidth = useCollapsedWidth({
    barText, showTitle: settings.showTitle, widthExtra: notch ? 0 : settings.collapsedWidthExtra,
    widthMode: effectiveWidthMode, fixedWidth: settings.collapsedFixedWidth, stripPercent: settings.collapsedStripPercent, collapsedScale: settings.collapsedScale,
    noticeText: noticeMeasure(notices) ?? layerNotice.text ?? space.notice.text ?? v2Upgrade.text ?? emptyGreeting.text ?? (firstHints.current ? t.island.firstHint.tips[firstHints.current.id] : null),
    peeking: contributedPreview !== null || contributedLines.some((line) => line.drop === true),
    slots: collapsedSlots, cap: widthCap, growWidth: grow?.width ?? 0,
  });
  const baseCollapsedHeight = notch || onTaskbar.docked ? COLLAPSED_ISLAND_HEIGHT : COLLAPSED_HEIGHT_PX[settings.collapsedHeightPreset];
  const collapsedIslandHeight = grownCollapsedHeight(Math.max(baseCollapsedHeight, grow?.height ?? baseCollapsedHeight), baseCollapsedHeight);
  const fullTopStrip = !notch && !onTaskbar.docked && side === null && settings.collapsedWidthMode === "strip" && settings.collapsedStripPercent >= 99 && islandMarginY(settings, autoForm) === 0;
  const collapsedIslandWidth = useTaskbarBarWidth(notchFittedWidth(textWidth, notch, settings.collapsedScale, alerts.size > 0, activeNotchWing), barStays && mode === "expanded");
  useIslandTucking({ settings, navigation });

  const urgentPage = urgentPopupPage(popups) as IslandPage | null;
  const homePage = useHomePage(settings, urgentPage, page, features);
  const openPopup = [...popups.values()].find((entry) => entry.open === true);
  const hasOpenPopup = openPopup !== undefined;
  useRememberLastPage(mode, page, hasOpenPopup);
  useIslandExpandToggle({ mode, homePage, openEnabledPage, collapseIsland });
  const panelEditing = usePanelEditing() !== null && !hasOpenPopup;
  const fuyuPage = page === FUYU_PAGE_ID && !hasOpenPopup;
  const pageSize = islandPageSize(settings, page);
  const panelWidth = pageSize.width;
  const editGrow = panelEditing ? editGrowWidth(panelIslandWidth(panelWidth, settings.expandedScale), settings.expandedScale) : 0;
  const popupResizable = mode === "expanded" && hasOpenPopup && openPopup?.resizable === true;
  const basePopupWidth = openPopup?.width !== undefined ? panelIslandWidth(openPopup.width, settings.expandedScale) : undefined;
  const pageIslandHeight = fuyuPage && !hasOpenPopup ? pageSize.height : getExpandedIslandHeight({ maxPanelHeight: pageSize.height, panel: popups.get(page), popup: hasOpenPopup });
  const editGrowHeight = panelEditing && !hasOpenPopup ? PANEL_EDIT_GROW.height : 0;
  const baseExpandedHeight = Math.min(maxExpandedIslandHeight(settings.expandedScale), pageIslandHeight + editGrowHeight + notchExpandedExtra(notch, settings.expandedScale, hasOpenPopup));
  const resizeModel = useIslandResize(settings, setSettings, page, pageSize, notch !== null, onTaskbar.docked, { active: popupResizable, width: basePopupWidth ?? POPUP_ISLAND_WIDTH, height: baseExpandedHeight, remember: settings.agentNoticeRememberSize }, notchWingCap);
  const customPopupWidth = popupResizable && resizeModel.popupOverride.width !== null ? panelIslandWidth(resizeModel.popupOverride.width, settings.expandedScale) : basePopupWidth;
  const { popup, expandedIslandWidth: popupWidth } = useIslandPopup(mode, hasOpenPopup, null, panelIslandWidth(panelWidth + editGrow, settings.expandedScale), openPopup?.wide === true, customPopupWidth);
  const expandedIslandWidth = notchPanelWidth(popupWidth, notch, settings.expandedScale, popup);
  const widestIslandWidth = notchPanelWidth(panelIslandWidth(widestPageWidth(settings), settings.expandedScale), notch, settings.expandedScale, false);
  const popupDragHeight = popupResizable ? (resizeModel.popupOverride.height ?? resizeModel.popupOverride.dragHeight) : null;
  const expandedIslandHeight = popup && popupDragHeight !== null ? Math.min(maxExpandedIslandHeight(settings.expandedScale), popupDragHeight) : baseExpandedHeight;
  const islandNotice = useIslandNotice({ firstHints, emptyGreeting, v2Upgrade, layer: layerNotice, space: space.notice });
  const isDimmed = useIdleDim({
    enabled: settings.idleDim,
    seconds: settings.idleDimSeconds,
    mode,
    isTucked,
    demoActive: demo.active,
    hasNotice: islandNotice !== null,
    hasPreview: contributedPreview !== null,
    hasAlert: alerts.size > 0,
    hasOpenPopup,
    hasReveal: contributedReveal.always || contributedReveal.allowed || contributedReveal.pauseIdle,
    hasAgentInterjection: contributedLines.some((line) => line.interjection === true),
    agentWaiting: contributedStatus?.state === "waiting",
  });
  const islandOpacity = effectiveIslandOpacity(settings, { mode, isTucked, isDimmed });
  const look = useMemo(() => (mode !== "collapsed" ? surfaceThemeColors(settings, "panel") : notch ? notchLook(settings) : surfaceThemeColors(settings, "collapsed")), [mode, notch, settings]);
  const accent = useAccentColor(settings);
  const notchRim = useNotchRimView(settings, accent, game.quiet);
  const notchRing = useNotchRingView(settings, accent, game.quiet, space.sweep);
  const ringExtra = notch && !notch.simulated && mode === "collapsed" && !isTucked ? notchRingExtra(settings, ringLit(notchRingLook(settings, "Island"), contributedGlow), settings.collapsedScale) : 0;
  const devicePixelRatio = useDevicePixelRatio();
  const reducedMotion = useReducedMotion();
  const { glass, glassStyle, layerState } = useIslandGlass({ settings, background: look.islandBackgroundColor, accent, cover: style.tint, mode, isTucked, quiet: game.quiet, reducedMotion });
  const fadeEdge = onTaskbar.placed ? "bottom" : edge;
  const taskbarParts = useTaskbarParts({
    onTaskbar, settings, look, mode, docked: side === null && notch === null, accent, devicePixelRatio,
    collapsedIslandWidth, expandedIslandHeight, expandedIslandWidth, edge: fadeEdge,
  });
  const { taskbarClear, lightStage } = taskbarParts;
  const stageStyle = useMemo(
    () => ({
      ...getIslandStageStyle(look, mode, collapsedIslandWidth, expandedIslandHeight, expandedIslandWidth, accent, devicePixelRatio, fadeEdge),
      ...islandMotionVariables(settings.islandMotion, mode === "collapsed" ? "close" : "open", reducedMotion, settings.islandBounce, settings.islandMotionSpeed),
      ...(collapsedIslandHeight !== COLLAPSED_ISLAND_HEIGHT ? { "--collapsed-island-height": `${collapsedIslandHeight}px` } : {}),
      ...(fullTopStrip && mode === "collapsed" ? { "--island-top-fillet-size": 0 } : {}),
      ...(ringExtra > 0 ? { "--island-notch-ring-extra": `${ringExtra}px` } : {}),
      ...(islandOpacity < 1 ? { "--island-opacity": String(islandOpacity) } : {}),
      ...(settings.islandMotion === "none" ? { "--island-opacity-duration": "0ms" } : {}),
      ...(popupDragHeight !== null ? { "--notice-drag-height": `${popupDragHeight}px` } : {}),
      ...style.vars,
      ...glassStyle,
    }),
    [collapsedIslandWidth, collapsedIslandHeight, fullTopStrip, ringExtra, expandedIslandHeight, expandedIslandWidth, popupDragHeight, mode, look, accent, devicePixelRatio, fadeEdge, settings.islandMotion, settings.islandBounce, settings.islandMotionSpeed, reducedMotion, islandOpacity, style.vars, glassStyle],
  );

  const openFromHoverPreview = useCallback(() => { openEnabledPage(homePage); markHoverOpen(); }, [homePage, markHoverOpen, openEnabledPage]);
  const hoverPreview = useIslandPreviewControl({
    settings, mode, side, quiet: game.quiet, onTaskbarPlaced: onTaskbar.placed,
    isTucked: isTucked || navigation.isPeeking, homePage, collapsedIslandWidth,
    collapsedIslandHeight, expandedIslandWidth, onExpand: openFromHoverPreview,
  });
  const islandActivity = useIslandActivity({ powerMode: settings.powerMode, mode, previewOpen: hoverPreview.previewOpen, isTucked, isPeeking: navigation.isPeeking });
  const collapsePolicy = useIslandCollapsePolicy(settings, mode, page);
  const { isPositionDetached, nativeGlassState, minimizeIsland, startIslandDrag, resetIslandPosition } = useIslandWindow({
    mode, previewOpen: hoverPreview.previewOpen, previewWidth: hoverPreview.previewWidth, previewHeight: hoverPreview.previewHeight,
    isTucked, isDimmed, gamePassthrough: game.passthrough, settings, setSettings, backgroundColor: look.islandBackgroundColor,
    expandedIslandHeight, expandedIslandWidth, widestIslandWidth, collapsedIslandWidth, collapsedIslandHeight,
    notchRingExtra: ringExtra, ready: settled, collapseOnBlur: collapsePolicy.collapseOnBlur, onCollapse: collapseIsland,
  });

  useNativeGlassSync(settings.appearanceMode === "liquidGlass" && settings.glassBackdrop === "native");
  useIslandGlassStatus({ settings, nativeGlassState, layer: layerState });

  useNotchDropSync(notch !== null && mode === "collapsed" && !isTucked && hasNotchDrop({
    preview: contributedPreview, notice: islandNotice !== null, peek: contributedLines.some((line) => line.drop === true), row: notchText && notchRow,
  }));
  const hoverTucked = useIslandHover({ settings, navigation, quiet: game.quiet, homePage, openEnabledPage, hasOpenPopup, holdOpen: collapsePolicy.holdOpen });

  const openSettingsFromPanel = useCallback((section?: "updates") => {
    openSettingsWindow(section);
    collapseIsland();
  }, [collapseIsland]);

  useIslandKeyboard(
    collapseIsland,
    openSettingsFromPanel,
    mode,
    features,
    page,
    setPage,
    settings.pageDigitModifiers,
    settings.pageNextShortcut,
    settings.pagePreviousShortcut,
  );
  usePageArrowKeys({
    enabled: settings.pageArrowKeys,
    mode,
    blocked: hasOpenPopup || panelEditing,
    features,
    page,
    homePage,
    onPageChange: setPage,
    onOpenPage: openEnabledPage,
    onCollapse: collapseIsland,
  });
  usePageSwipe({ enabled: settings.pageSwipe && mode === "expanded" && !hasOpenPopup && !panelEditing, panelWheelEnabled: mode === "expanded" && !hasOpenPopup && !panelEditing, panelWheelModifiers: settings.panelWheelSwitchModifiers, headerWheelEnabled: settings.wheelSwitchPage, hasTranslator: features.translation, features, page, onPageChange: setPage });

  useSettleIslandContributions();

  const pageSwitch = useMemo(
    () => ({ effect: settings.pageSwitchPanel, speed: settings.pageSwitchSpeed, directional: settings.pageSwitchDirectional }),
    [settings.pageSwitchPanel, settings.pageSwitchSpeed, settings.pageSwitchDirectional],
  );
  const shell: IslandShellBase = {
    page,
    homePage,
    popup,
    appearanceMode: settings.appearanceMode,
    nativeGlassState,
    hoverGrow: settings.islandHover,
    hoverBounce: settings.islandBounce, noticePulse: settings.noticePulse,
    glass: { ...glass, nativeState: nativeGlassState },
    isTucked, isDimmed,
    tuckStyle: settings.tuckStyle,
    tuckLipHeight: settings.tuckLipHeight,
    tuckLipWidth: settings.tuckLipWidth,
    tuckHint: settings,
    isDetached: isPositionDetached || islandMarginY(settings, autoForm) > 0,
    side,
    sideHeight: sideColumnTarget({ mode: settings.sideHeightMode, custom: settings.sideHeight, maxPanelHeight: settings.maxPanelHeight, expandedScale: settings.expandedScale, collapsedScale: settings.collapsedScale }),
    showTitle: settings.showTitle,
    showCollapsedText: barText,
    overflowMore: settings.collapsedOverflowMore,
    notchWingMax: notchWingLimit,
    notchWingAlign: settings.notchWingAlign,
    barCap,
    collapsedWidthPx: collapsedIslandWidth,
    centerConflict: settings.collapsedCenterConflict,
    textAlign: settings.collapsedTextAlign,
    showQuietButton: settings.collapsedShowQuietButton,
    notchText,
    notchRim,
    notchRing,
    features,
    onOpenPage: openEnabledPage,
    taskbarHandle: onTaskbar.placed ? (settings.expandTrigger === "hover" ? "modifier" : "hover") : null,
    onWindowDragStart: startIslandDrag,
    onCollapse: collapseIsland,
    showCollapseButton: collapsePolicy.showCollapseButton,
    allowBlankCollapse: collapsePolicy.allowBlankCollapse,
    onResetPosition: resetIslandPosition,
    minimizesToTray: settings.minimizeAction === "tray",
    onMinimize: settings.minimizeAction === "tray" ? minimizeIsland : minimizeToEdge,
    onOpenTranslator: features.translation ? openTranslator : null,
    onOpenSettings: openSettingsFromPanel,
    onTuck: () => {
      notifyIslandManualTuck();
      tuckIsland();
    },
    onReveal: hoverTucked,
    onPageChange: setPage,
    pageDigitModifiers: settings.pageDigitModifiers,
    hoverSwitchPage: settings.hoverSwitchPage,
    hoverSwitchDelayMs: settings.hoverSwitchDelayMs,
    wheelSwitchPage: settings.wheelSwitchPage,
    hoverPreview: hoverPreview.previewEnabled ? {
      open: hoverPreview.previewOpen,
      chipContext: settings.previewChipContext,
      width: hoverPreview.previewWidth,
      height: hoverPreview.previewHeight,
      content: (
        <IslandHoverPreview
          open={hoverPreview.previewOpen} homePage={homePage} settings={settings}
          contextualCard={hoverPreview.contextualCard} onPauseAutoExpandChange={hoverPreview.setPauseAutoExpand}
          onOpenPage={openEnabledPage} onExpand={() => openEnabledPage(homePage)} onClose={hoverPreview.closePreview}
        />
      ),
    } : undefined,
    fuyuTabIcon: settings.fuyuTabIcon,
    notice: islandNotice,
    collapsedSlots,
    pageSwitch,
    onPointerHoverChange: islandActivity.onPointerHoverChange,
    pageArrows: settings.pageArrows && !hasOpenPopup && !panelEditing && side === null ? <IslandPageArrows features={features} page={page} onPageChange={setPage} /> : null,
    resize: <IslandResize model={resizeModel} expanded={mode === "expanded"} enabled={(!popup || popupResizable) && !isTucked && side === null && !taskbarParts.panelled} barEdges={settings.collapsedEdgeResize} barBadge={settings.collapsedResizeBadge} size={popupResizable ? { width: Math.round(expandedIslandWidth), height: Math.round(expandedIslandHeight) } : pageSize} extra={settings[resizeModel.barKey]} barWidth={notch ? (wing) => notchBarWidth(notch, settings.collapsedScale, wing) : undefined} />,
  };
  const pages = (
    <>
      <PluginSlot window="island" name="island.dev/v1" />
      <IslandPages
        page={page}
        mode={mode}
        settings={settings}
        features={features}
      />
    </>
  );

  return (
    <JellyfishStyleContext.Provider value={settings.jellyfishStyle}>
      <main className={`stage stage--font-${settings.fontFamily}${lightStage ? " island-light" : ""}${taskbarClear ? " stage--taskbar-clear" : ""}${style.classNames.map((name) => ` ${name}`).join("")}`} style={stageStyle}>
        <IslandRunners mode={mode} barMode={barMode} page={page} isTucked={isTucked} quiet={game.quiet} barText={barText || notchText} setSettings={setSettings} openSettings={openSettingsWindow} takeClickFocus={takeIslandClickFocus} host={islandHost} demo={demo} background={look.islandBackgroundColor} accent={accent} settings={settings} features={features} openIslandPage={openIslandPage} setPage={setPage} isPeeking={navigation.isPeeking} minimizeToEdge={minimizeToEdge} openEnabledPage={openEnabledPage} collapseIsland={collapseIsland} tuckIsland={tuckIsland} revealIsland={revealIsland} />
        {taskbarParts.panelled ? (
          <IslandTaskbarParts shell={shell} mode={mode} parts={taskbarParts} lift={onTaskbar.lift}>
            {pages}
          </IslandTaskbarParts>
        ) : (
          <IslandShell mode={mode} {...shell}>
            {pages}
          </IslandShell>
        )}
        <SlotView slot={overlaySlot} props={{}} />
      </main>
    </JellyfishStyleContext.Provider>
  );
}
