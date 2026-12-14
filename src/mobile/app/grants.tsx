import { router } from "expo-router";
import { useState } from "react";
import { Alert, Pressable, RefreshControl, ScrollView, StyleSheet, Switch, Text, View } from "react-native";
import { errorCode } from "../src/core/connection.ts";
import { isBuiltin, levelsOf, surfaceErrorKey, titleText, type Level, type SurfaceInfo } from "../src/core/surfaces.ts";
import { useLang, useText } from "../src/i18n/useText.ts";
import type { TextKey } from "../src/i18n/zh.ts";
import { useTheme } from "../src/theme/useTheme.ts";
import { gatewayCall, useSurfaces } from "../src/ui/computer/useSurfaces.ts";
import { Screen } from "../src/ui/Screen.tsx";
import { ScreenState, useAboutMethods, useLoadTimeout } from "../src/ui/settings/ScreenState.tsx";
import { resolveScreenState } from "../src/ui/settings/screenState.ts";

const LEVEL_KEYS: Record<Level, TextKey> = { read: "levelRead", write: "levelWrite", control: "levelControl" };

function byPlugin(surfaces: SurfaceInfo[]): SurfaceInfo[] {
  const seen = new Map<string, SurfaceInfo>();
  for (const info of surfaces) {
    const known = seen.get(info.plugin);
    if (!known) seen.set(info.plugin, info);
    else seen.set(info.plugin, { ...known, methods: [...known.methods, ...info.methods] });
  }
  return [...seen.values()];
}

export default function GrantsScreen() {
  const t = useText();
  const lang = useLang();
  const palette = useTheme();
  const { surfaces, error, refreshing, reload, online } = useSurfaces();
  const aboutMethods = useAboutMethods(online);
  const [retryTick, setRetryTick] = useState(0);
  const back = () => (router.canGoBack() ? router.back() : router.replace("/"));
  const plugins = byPlugin(surfaces ?? []);
  const timedOut = useLoadTimeout(online && surfaces === null && !error, retryTick);
  const state = resolveScreenState({
    online,
    hasData: surfaces !== null,
    error,
    timedOut,
    requiredMethod: "surfaces.list",
    aboutMethods,
  });

  const retry = () => {
    setRetryTick((n) => n + 1);
    void reload();
  };

  const turnOff = (info: SurfaceInfo, level: Level, name: string) => {
    Alert.alert(t("grantOffAsk", { name, level: t(LEVEL_KEYS[level]) }), level === "read" ? t("grantOffReadBody") : t("grantOffBody"), [
      { text: t("pcCancel"), style: "cancel" },
      {
        text: t("grantOff"),
        style: "destructive",
        onPress: async () => {
          try {
            await gatewayCall("surfaces.revoke", { plugin: info.plugin, level });
            await reload();
          } catch (failure) {
            Alert.alert(t("clipFailedTitle"), t(surfaceErrorKey(errorCode(failure))));
          }
        },
      },
    ]);
  };

  const row = (info: SurfaceInfo) => {
    const name = titleText(info.title, lang, info.plugin);
    const on = info.allowed.read;
    return (
      <View key={info.plugin} style={[styles.row, { borderColor: palette.border }]}>
        <View style={styles.main}>
          <Text style={[styles.name, { color: palette.text }]}>{name}</Text>
          {isBuiltin(info.plugin) ? null : <Text style={[styles.id, { color: palette.subtle }]}>{info.plugin}</Text>}
          <View style={styles.levels}>
            {levelsOf(info).map((level) => {
              const granted = info.allowed[level];
              const tint = level === "control" ? palette.danger : palette.text;
              const levelLabel = t(LEVEL_KEYS[level]);
              return (
                <Pressable
                  key={level}
                  accessibilityRole="button"
                  accessibilityLabel={t("a11yGrantLevel", { name, level: levelLabel })}
                  accessibilityHint={granted ? t("a11yGrantTapOff") : undefined}
                  accessibilityState={{ selected: granted, disabled: !granted }}
                  disabled={!granted}
                  onPress={() => turnOff(info, level, name)}
                  style={[styles.level, { borderColor: granted ? tint : palette.border, opacity: granted ? 1 : 0.45 }]}
                >
                  <Text style={[styles.levelText, { color: granted ? tint : palette.subtle }]}>{levelLabel}</Text>
                </Pressable>
              );
            })}
          </View>
        </View>
        <Switch value={on} disabled={!on} accessibilityLabel={t("a11yGrantSwitch", { name })} onValueChange={() => turnOff(info, "read", name)} />
      </View>
    );
  };

  const builtins = plugins.filter((info) => isBuiltin(info.plugin));
  const others = plugins.filter((info) => !isBuiltin(info.plugin));
  return (
    <Screen title={t("grantsTitle")} onBack={back}>
      {state === "oldDesktop" ? (
        <ScreenState kind="oldDesktop" message={t("grantsOldBridge")} />
      ) : state === "offline" ? (
        <ScreenState kind="offline" message={t("pairedOfflineBody")} />
      ) : state === "error" ? (
        <ScreenState kind="error" message={timedOut ? t("stateTimeout") : error ? t(surfaceErrorKey(error)) : t("stateLoadFailed")} onAction={retry} />
      ) : state === "loading" ? (
        <ScreenState kind="loading" message={t("pcLoading")} />
      ) : (
        <ScrollView contentContainerStyle={styles.body} refreshControl={<RefreshControl refreshing={refreshing} onRefresh={reload} tintColor={palette.textMuted} />}>
          {!online ? <Text style={[styles.banner, { backgroundColor: palette.surface, borderColor: palette.border, color: palette.textMuted }]}>{t("pcOfflineBanner")}</Text> : null}
          <View style={[styles.group, { backgroundColor: palette.surface, borderColor: palette.border }]}>{builtins.map(row)}</View>
          <Text accessibilityRole="header" style={[styles.label, { color: palette.textMuted }]}>{t("grantsThirdParty")}</Text>
          {others.length ? <View style={[styles.group, { backgroundColor: palette.surface, borderColor: palette.border }]}>{others.map(row)}</View> : <Text style={[styles.foot, { color: palette.subtle }]}>{t("grantsNoThirdParty")}</Text>}
          <Text style={[styles.foot, { color: palette.textMuted }]}>{t("grantsFoot")}</Text>
        </ScrollView>
      )}
    </Screen>
  );
}

const styles = StyleSheet.create({
  body: { paddingHorizontal: 16, paddingBottom: 32, gap: 10 },
  banner: { fontSize: 14, lineHeight: 20, padding: 14, borderRadius: 16, borderWidth: StyleSheet.hairlineWidth, overflow: "hidden" },
  group: { borderRadius: 20, borderWidth: StyleSheet.hairlineWidth, overflow: "hidden" },
  row: { flexDirection: "row", alignItems: "center", gap: 12, padding: 14, borderBottomWidth: StyleSheet.hairlineWidth },
  main: { flex: 1, gap: 4 },
  name: { fontSize: 16, fontWeight: "700" },
  id: { fontSize: 12 },
  levels: { flexDirection: "row", flexWrap: "wrap", gap: 8, marginTop: 4 },
  level: { minHeight: 44, paddingHorizontal: 14, paddingVertical: 8, borderRadius: 22, borderWidth: 1, alignItems: "center", justifyContent: "center" },
  levelText: { fontSize: 13, fontWeight: "700" },
  label: { fontSize: 13, fontWeight: "700", marginTop: 8, marginLeft: 4 },
  foot: { fontSize: 13, lineHeight: 19, marginHorizontal: 6 },
});
