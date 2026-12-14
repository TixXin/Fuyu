import { router, useLocalSearchParams } from "expo-router";
import { useState } from "react";
import { RefreshControl, ScrollView, StyleSheet, Text, View } from "react-native";
import { normalizePluginCardParams } from "../src/core/routeParams.ts";
import { findSurface, surfaceErrorKey, titleText } from "../src/core/surfaces.ts";
import { resolveViewText, viewFromLegacyCard } from "../src/core/viewProtocol.ts";
import { useLang, useText } from "../src/i18n/useText.ts";
import { useTheme } from "../src/theme/useTheme.ts";
import { PluginCardList } from "../src/ui/computer/PluginCardList.tsx";
import { useSurfaceAction } from "../src/ui/computer/useSurfaceAction.ts";
import { useSurfaces } from "../src/ui/computer/useSurfaces.ts";
import { Screen } from "../src/ui/Screen.tsx";
import { ScreenState, useAboutMethods, useLoadTimeout } from "../src/ui/settings/ScreenState.tsx";
import { resolveScreenState } from "../src/ui/settings/screenState.ts";

export default function PluginCardScreen() {
  const t = useText();
  const lang = useLang();
  const palette = useTheme();
  const { plugin, surface } = normalizePluginCardParams(useLocalSearchParams());
  const { surfaces, error, refreshing, reload, online } = useSurfaces();
  const aboutMethods = useAboutMethods(online);
  const [retryTick, setRetryTick] = useState(0);
  const info = plugin && surface ? findSurface(surfaces, { plugin, surface }) : undefined;
  const name = info ? titleText(info.title, lang, info.plugin) : "";
  const act = useSurfaceAction(info, name);
  const back = () => (router.canGoBack() ? router.back() : router.replace("/computer"));
  const doc = info?.view ?? (info?.card ? viewFromLegacyCard(info.card) : null);
  const screenTitle = (doc?.title ? resolveViewText(doc.title, lang) : "") || info?.card?.title || name;
  const timedOut = useLoadTimeout(online && surfaces === null && !error, retryTick);

  const state = resolveScreenState({
    online,
    hasData: surfaces !== null,
    error,
    timedOut,
    allowed: info ? info.allowed.read : undefined,
    requiredMethod: "surfaces.list",
    aboutMethods,
  });

  const retry = () => {
    setRetryTick((n) => n + 1);
    void reload();
  };

  return (
    <Screen title={screenTitle} onBack={back}>
      {state === "oldDesktop" ? (
        <ScreenState kind="oldDesktop" message={t("surfaceOld")} />
      ) : state === "offline" ? (
        <ScreenState kind="offline" message={t("pairedOfflineBody")} />
      ) : state === "error" ? (
        <ScreenState kind="error" message={timedOut ? t("stateTimeout") : error ? t(surfaceErrorKey(error)) : t("stateLoadFailed")} onAction={retry} />
      ) : state === "loading" ? (
        <ScreenState kind="loading" message={t("pcLoading")} />
      ) : state === "noPermission" ? (
        <ScreenState kind="noPermission" message={t("pcTurnOnBody")} />
      ) : !info || !doc || doc.block.type !== "list" ? (
        <ScreenState kind="empty" message={t("pcPluginNoCard")} />
      ) : (
        <ScrollView contentContainerStyle={styles.body} refreshControl={<RefreshControl refreshing={refreshing} onRefresh={reload} tintColor={palette.textMuted} />}>
          {doc.block.items.length === 0 ? (
            <Text style={[styles.empty, { color: palette.subtle }]}>{t("pcCardAllEmpty")}</Text>
          ) : (
            <View style={[styles.list, { backgroundColor: palette.surface, borderColor: palette.border }]}>
              <PluginCardList items={doc.block.items} info={info} palette={palette} act={act} />
            </View>
          )}
        </ScrollView>
      )}
    </Screen>
  );
}

const styles = StyleSheet.create({
  body: { paddingHorizontal: 16, paddingBottom: 32 },
  list: { gap: 12, padding: 14, borderRadius: 20, borderWidth: StyleSheet.hairlineWidth },
  empty: { fontSize: 14, padding: 16 },
});
