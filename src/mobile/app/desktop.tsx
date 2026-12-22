import { router } from "expo-router";
import { useEffect, useState } from "react";
import { Alert, RefreshControl, ScrollView, StyleSheet, Text, View } from "react-native";
import { biometricApproval } from "../src/core/biometricAuth.ts";
import { desktopErrorKey, tierOf, windowName, type DesktopAction, type DesktopNode, type Tier } from "../src/core/desktopView.ts";
import { BUILTINS, findSurface } from "../src/core/surfaces.ts";
import { useText } from "../src/i18n/useText.ts";
import type { TextKey } from "../src/i18n/zh.ts";
import { useTheme } from "../src/theme/useTheme.ts";
import { useSurfaces } from "../src/ui/computer/useSurfaces.ts";
import { shouldShowDesktopNotice } from "../src/ui/desktop/desktopNotice.ts";
import { ElementList } from "../src/ui/desktop/ElementList.tsx";
import { NodeBar } from "../src/ui/desktop/NodeBar.tsx";
import { ShotView } from "../src/ui/desktop/ShotView.tsx";
import { STOP_SPACE, StopButton } from "../src/ui/desktop/StopButton.tsx";
import { TierBanner } from "../src/ui/desktop/TierBanner.tsx";
import { useDesktopView, type Notice } from "../src/ui/desktop/useDesktopView.ts";
import { WindowList } from "../src/ui/desktop/WindowList.tsx";
import { InputSheet } from "../src/ui/InputSheet.tsx";
import { Screen } from "../src/ui/Screen.tsx";
import { useFocusTarget } from "../src/ui/useModalFocus.ts";
import { useScreenGuard } from "../src/ui/useScreenGuard.ts";
import { ScreenState, useAboutMethods, useLoadTimeout } from "../src/ui/settings/ScreenState.tsx";
import { resolveScreenState } from "../src/ui/settings/screenState.ts";

const BLOCKED: Record<Exclude<Tier, "control">, TextKey> = { view: "dvNoControl", locked: "dvLocked", stopped: "dvStopped", off: "dvUnavailable" };

function noticeKey(notice: Notice): TextKey {
  return notice.kind === "error" ? desktopErrorKey(notice.key) : (notice.key as TextKey);
}

export default function DesktopScreen() {
  const t = useText();
  const palette = useTheme();
  const { surfaces, error: surfacesError, reload: reloadSurfaces, online } = useSurfaces();
  const aboutMethods = useAboutMethods(online);
  const info = findSurface(surfaces, BUILTINS.desktop);
  const allowed = Boolean(info?.allowed.control);
  const view = useDesktopView(online && allowed, () => biometricApproval.confirmAction(t("biometricPromptControl"), t("cancel")));
  const [listing, setListing] = useState(false);
  const [typing, setTyping] = useState<DesktopNode | null>(null);
  const guarded = useScreenGuard(Boolean(view.current), typing !== null, () => setTyping(null));
  const nodeBarRef = useFocusTarget();
  const [refreshing, setRefreshing] = useState(false);
  const [retryTick, setRetryTick] = useState(0);
  const tier = tierOf(view.status, view.lastError, Date.now());
  const stoppedUntil = view.status?.stoppedUntil ?? 0;
  const { reload } = view;

  const surfacesTimedOut = useLoadTimeout(online && surfaces === null && !surfacesError, retryTick);
  const windowsTimedOut = useLoadTimeout(online && allowed && !view.current && view.windows === null && !view.lastError, retryTick);

  const outerState = resolveScreenState({
    online,
    hasData: surfaces !== null,
    error: surfacesError,
    timedOut: surfacesTimedOut,
    oldDesktop: surfaces !== null && !info,
    allowed: surfaces !== null && Boolean(info) ? allowed : undefined,
    requiredMethod: "surfaces.list",
    aboutMethods,
  });

  useEffect(() => {
    const wait = stoppedUntil - Date.now();
    if (wait <= 0) return undefined;
    const timer = setTimeout(() => void reload(), wait + 300);
    return () => clearTimeout(timer);
  }, [stoppedUntil, reload]);

  const back = () => {
    if (view.current) view.close();
    else if (router.canGoBack()) router.back();
    else router.replace("/computer");
  };

  const retryOuter = () => {
    setRetryTick((n) => n + 1);
    void reloadSurfaces();
  };

  const retryWindows = () => {
    setRetryTick((n) => n + 1);
    void view.reload();
  };

  const act = (action: DesktopAction) => {
    const node = view.picked;
    if (!node) return;
    if (tier !== "control") return void Alert.alert(t("clipFailedTitle"), t(BLOCKED[tier]));
    if (!node.enabled) return;
    if (action === "setValue") return void setTyping(node);
    void view.act(node, action);
  };

  const pull = async () => {
    setRefreshing(true);
    if (view.current) view.refresh();
    else await view.reload();
    setRefreshing(false);
  };

  const body = () => {
    if (outerState === "oldDesktop") return <ScreenState kind="oldDesktop" message={t("dvOldBridge")} />;
    if (outerState === "offline") return <ScreenState kind="offline" message={t("pairedOfflineBody")} />;
    if (outerState === "error") return <ScreenState kind="error" message={surfacesTimedOut ? t("dvLoadTimeout") : t("dvLoadFailed")} onAction={retryOuter} />;
    if (outerState === "loading") return <ScreenState kind="loading" message={t("pcLoading")} />;
    if (outerState === "noPermission") return <ScreenState kind="noPermission" title={t("dvNoPermissionTitle")} message={t("dvTurnOnBody")} />;
    const showNotice = shouldShowDesktopNotice(tier, view.notice);
    const listState = resolveScreenState({
      online,
      hasData: view.windows !== null,
      isEmpty: view.windows !== null && view.windows.length === 0,
      error: view.lastError,
      timedOut: windowsTimedOut,
    });
    return (
      <ScrollView contentContainerStyle={[styles.body, { paddingBottom: STOP_SPACE + 24 }]} refreshControl={<RefreshControl refreshing={refreshing} onRefresh={pull} tintColor={palette.textMuted} />}>
        <TierBanner tier={tier} stoppedUntil={stoppedUntil} palette={palette} />
        {showNotice && view.notice ? (
          <Text accessibilityLiveRegion="polite" style={[styles.notice, { backgroundColor: view.notice.kind === "info" ? palette.successSoft : palette.surface, borderColor: view.notice.kind === "info" ? palette.success : palette.wait, color: palette.text }]}>
            {t(noticeKey(view.notice))}
          </Text>
        ) : null}
        {view.current ? (
          <>
            {view.shot || view.loading ? <ShotView shot={view.shot} nodes={view.snap?.nodes ?? []} picked={view.picked} loading={view.loading} palette={palette} onPick={view.setPicked} /> : null}
            <View ref={nodeBarRef}>
              <NodeBar picked={view.picked} canAct={tier === "control"} busy={view.loading} palette={palette} onAct={act} onList={() => setListing(true)} onRefresh={view.refresh} />
            </View>
          </>
        ) : listState === "offline" ? (
          <ScreenState kind="offline" message={t("pairedOfflineBody")} />
        ) : listState === "oldDesktop" ? (
          <ScreenState kind="oldDesktop" message={t("dvOldBridge")} />
        ) : listState === "noPermission" ? (
          <ScreenState kind="noPermission" title={t("dvNoPermissionTitle")} message={t("dvTurnOnBody")} />
        ) : listState === "error" ? (
          <ScreenState kind="error" message={windowsTimedOut ? t("dvLoadTimeout") : view.lastError ? t(desktopErrorKey(view.lastError)) : t("dvLoadFailed")} onAction={retryWindows} />
        ) : listState === "loading" ? (
          <ScreenState kind="loading" message={t("dvLoading")} />
        ) : listState === "empty" ? (
          <ScreenState kind="empty" message={t("dvEmpty")} />
        ) : (
          <WindowList windows={view.windows ?? []} palette={palette} onOpen={view.open} />
        )}
      </ScrollView>
    );
  };

  return (
    <Screen title={view.current ? windowName(view.current) : t("dvTitle")} onBack={back}>
      {body()}
      {online && allowed ? <StopButton palette={palette} onPress={() => void view.stop()} /> : null}
      <ElementList visible={listing} nodes={view.snap?.nodes ?? []} truncated={view.snap?.truncated ?? false} palette={palette} onPick={view.setPicked} onClose={() => setListing(false)} returnFocusRef={nodeBarRef} />
      <InputSheet
        visible={typing !== null && guarded}
        title={t("dvTypeTitle", { name: typing ? typing.name || typing.role : "" })}
        hint={t("dvTypeHint")}
        initial=""
        multiline
        confirm={t("dvSend")}
        onClose={() => setTyping(null)}
        returnFocusRef={nodeBarRef}
        onSubmit={(value) => {
          const node = typing;
          setTyping(null);
          if (node) void view.act(node, "setValue", value);
        }}
      />
    </Screen>
  );
}

const styles = StyleSheet.create({
  body: { paddingHorizontal: 16, gap: 12, flexGrow: 1 },
  notice: { fontSize: 14, lineHeight: 20, padding: 12, borderRadius: 14, borderWidth: 1, overflow: "hidden" },
});
