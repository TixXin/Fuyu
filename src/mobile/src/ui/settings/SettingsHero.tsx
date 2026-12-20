import { router } from "expo-router";
import { Pressable, StyleSheet, Text, View } from "react-native";
import type { ConnectionSnapshot } from "../../core/connection.ts";
import { linkKey } from "../../core/useConnection.ts";
import { useText } from "../../i18n/useText.ts";
import { font, radius, space } from "../../theme/tokens.ts";
import { useTheme } from "../../theme/useTheme.ts";
import { FONT_SCALE_CAPSULE, FONT_SCALE_CONTROL } from "../fontScale.ts";
import { onlineSummary } from "../home/computerGroups.ts";
import { Icon } from "../Icon.tsx";
import { Jellyfish } from "../jelly/Jellyfish.tsx";
import { PulseDot } from "../PulseDot.tsx";

type Props = {
  snap: ConnectionSnapshot;
  onExitDemo: () => void;
};

export function SettingsHero({ snap, onExitDemo }: Props) {
  const palette = useTheme();
  const t = useText();
  const paired = snap.paired;
  const multi = snap.computers.length > 1;
  const summary = onlineSummary(snap.computers);
  const online = snap.state === "online";
  const connecting = snap.state === "connecting";
  const mood = snap.demo ? "idle" : online ? "done" : connecting ? "running" : paired ? "stale" : "idle";
  const dot = snap.demo ? palette.run : online ? palette.success : connecting ? palette.wait : palette.danger;

  const heading = !paired
    ? t("settingsNotPaired")
    : multi
      ? t("settingsHeroComputers", summary)
      : paired.desktop.name || t("settingsComputer");

  const statusText = snap.demo
    ? t("demoStatusPill")
    : !paired
      ? t("homeWaitBodyScan")
      : multi
        ? t("computersOnline", summary)
        : online
          ? snap.latencyMs != null
            ? `${t("homeLinkedVia", { link: t(linkKey(snap.link)) })} · ${snap.latencyMs} ms`
            : t("homeLinkedVia", { link: t(linkKey(snap.link)) })
          : connecting
            ? t("homeConnecting")
            : t("pairedOffline");

  return (
    <View style={[styles.card, { backgroundColor: palette.surface, borderColor: palette.border }]}>
      <View style={[styles.avatar, { backgroundColor: palette.group }]}>
        <Jellyfish mood={mood} height={34} light={palette.scheme === "light"} />
      </View>
      <View style={styles.body}>
        <View style={styles.topRow}>
          <Text numberOfLines={2} style={[styles.title, { color: palette.text }]}>
            {heading}
          </Text>
          {snap.demo ? (
            <View style={[styles.demoPill, { backgroundColor: palette.fill }]}>
              <Text maxFontSizeMultiplier={FONT_SCALE_CAPSULE} style={[styles.demoPillText, { color: palette.text }]}>
                {t("settingsDemoRunning")}
              </Text>
            </View>
          ) : null}
        </View>
        <View style={styles.statusRow}>
          {paired ? <PulseDot color={dot} size={7} active={online && !snap.demo} /> : null}
          <Text numberOfLines={2} style={[styles.status, { color: palette.textMuted }]}>
            {statusText}
          </Text>
        </View>
        {snap.demo ? (
          <Pressable
            accessibilityRole="button"
            accessibilityLabel={t("demoModeExit")}
            onPress={onExitDemo}
            style={({ pressed }) => [styles.action, { backgroundColor: pressed ? palette.fill : palette.group, borderColor: palette.border }]}
          >
            <Text maxFontSizeMultiplier={FONT_SCALE_CONTROL} style={[styles.actionText, { color: palette.danger }]}>
              {t("demoModeExit")}
            </Text>
          </Pressable>
        ) : !paired ? (
          <Pressable
            accessibilityRole="button"
            accessibilityLabel={t("settingsHeroPairNow")}
            onPress={() => router.push("/scan")}
            style={({ pressed }) => [styles.action, { backgroundColor: palette.ink, opacity: pressed ? 0.85 : 1 }]}
          >
            <Icon name="scan" size={16} color={palette.onInk} />
            <Text maxFontSizeMultiplier={FONT_SCALE_CONTROL} style={[styles.actionText, { color: palette.onInk }]}>
              {t("settingsHeroPairNow")}
            </Text>
          </Pressable>
        ) : null}
      </View>
    </View>
  );
}

const styles = StyleSheet.create({
  card: { flexDirection: "row", alignItems: "center", gap: 14, padding: 16, borderRadius: 22, borderWidth: StyleSheet.hairlineWidth },
  avatar: { width: 58, height: 58, borderRadius: 18, alignItems: "center", justifyContent: "center", flexShrink: 0 },
  body: { flex: 1, minWidth: 0, gap: 4 },
  topRow: { flexDirection: "row", alignItems: "center", gap: 8, flexWrap: "wrap" },
  title: { fontSize: 18, fontWeight: "700", flexShrink: 1 },
  demoPill: { paddingHorizontal: 8, paddingVertical: 3, borderRadius: radius.pill },
  demoPillText: { fontSize: 11, fontWeight: "700" },
  statusRow: { flexDirection: "row", alignItems: "center", gap: 6 },
  dot: { width: 7, height: 7, borderRadius: 3.5, flexShrink: 0 },
  status: { fontSize: font.caption, lineHeight: 17, flexShrink: 1 },
  action: { alignSelf: "flex-start", flexDirection: "row", alignItems: "center", gap: 6, minHeight: 44, paddingHorizontal: 14, borderRadius: radius.pill, borderWidth: StyleSheet.hairlineWidth, marginTop: 6 },
  actionText: { fontSize: 13.5, fontWeight: "700" },
});
