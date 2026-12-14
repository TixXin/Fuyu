import { useMemo, useState } from "react";
import { Alert, NativeModules, Platform, Pressable, StyleSheet, Text, View } from "react-native";
import {
  checkAndroidUpdate,
  isAllowedReleaseUrl,
  readAndroidInstallerPackage,
  shouldShowAndroidUpdateCheck,
} from "../../core/androidUpdate.ts";
import { useText } from "../../i18n/useText.ts";
import { font, space } from "../../theme/tokens.ts";
import { useTheme } from "../../theme/useTheme.ts";
import { Icon } from "../Icon.tsx";

interface UpdateCheckRowProps {
  demo: boolean;
  currentVersion: string;
  onOpenUrl: (url: string) => void;
}

export function UpdateCheckRow({ demo, currentVersion, onOpenUrl }: UpdateCheckRowProps) {
  const palette = useTheme();
  const t = useText();
  const [checking, setChecking] = useState(false);
  const [hint, setHint] = useState<string | null>(null);

  const visible = useMemo(() => {
    const installer = Platform.OS === "android"
      ? readAndroidInstallerPackage(NativeModules as Record<string, unknown>)
      : null;
    return shouldShowAndroidUpdateCheck(Platform.OS, installer);
  }, []);

  if (!visible) return null;

  const openCheckedUrl = (url: string) => {
    if (isAllowedReleaseUrl(url)) onOpenUrl(url);
  };

  const onPress = async () => {
    if (demo) {
      Alert.alert(t("demoModeTitle"), t("demoNotAvailable"));
      return;
    }
    if (checking) return;
    setChecking(true);
    setHint(t("updateChecking"));
    const result = await checkAndroidUpdate({ currentVersion });
    setChecking(false);

    if (result.kind === "upToDate") {
      const message = t("updateUpToDate", { version: currentVersion || "-" });
      setHint(message);
      Alert.alert(t("updateCheckTitle"), message);
      return;
    }
    if (result.kind === "updateAvailable") {
      setHint(t("updateAvailableHint", { version: result.latestVersion }));
      const body = result.notes
        ? t("updateAvailableBodyWithNotes", { current: currentVersion, latest: result.latestVersion, notes: result.notes })
        : t("updateAvailableBody", { current: currentVersion, latest: result.latestVersion });
      Alert.alert(t("updateAvailableTitle", { version: result.latestVersion }), body, [
        { text: t("updateDownloadAction"), onPress: () => openCheckedUrl(result.releaseUrl) },
        { text: t("cancel"), style: "cancel" },
      ]);
      return;
    }
    setHint(null);
    const title = result.kind === "rateLimited" ? t("updateRateLimitedTitle") : t("updateFailedTitle");
    const body = result.kind === "rateLimited" ? t("updateRateLimitedBody") : t("updateFailedBody");
    Alert.alert(title, body, [
      { text: t("updateOpenDownloadsAction"), onPress: () => openCheckedUrl(result.downloadUrl) },
      { text: t("cancel"), style: "cancel" },
    ]);
  };

  const subtitle = demo ? t("demoNotAvailable") : hint;
  return (
    <>
      <View style={[styles.divider, { backgroundColor: palette.border }]} />
      <Pressable
        accessibilityRole="button"
        accessibilityLabel={t("updateCheckTitle")}
        accessibilityState={{ busy: checking, disabled: checking }}
        disabled={checking}
        onPress={() => {
          void onPress();
        }}
        style={({ pressed }) => [styles.actionRow, pressed ? { backgroundColor: palette.fill } : null]}
      >
        <View style={styles.entryMain}>
          <Text style={[styles.label, { color: palette.text }]}>{t("updateCheckTitle")}</Text>
          {subtitle ? (
            <Text numberOfLines={2} style={[styles.hint, { color: palette.textMuted }]}>
              {subtitle}
            </Text>
          ) : null}
        </View>
        <Icon name="right" size={16} color={palette.subtle} />
      </Pressable>
    </>
  );
}

const styles = StyleSheet.create({
  divider: { height: StyleSheet.hairlineWidth, marginLeft: space.lg },
  actionRow: {
    flexDirection: "row",
    justifyContent: "space-between",
    alignItems: "center",
    gap: space.md,
    minHeight: 50,
    paddingHorizontal: space.lg,
    paddingVertical: space.md,
  },
  entryMain: { flex: 1, minWidth: 0 },
  label: { fontSize: font.body, flexShrink: 1 },
  hint: { fontSize: font.caption },
});
