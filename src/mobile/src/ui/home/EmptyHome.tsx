import { useState } from "react";
import { Platform, Pressable, StyleSheet, Text, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { useText } from "../../i18n/useText.ts";
import type { Palette } from "../../theme/tokens.ts";
import { useTheme } from "../../theme/useTheme.ts";
import { Icon, type IconName } from "../Icon.tsx";
import { Jellyfish } from "../jelly/Jellyfish.tsx";
import type { JellyMood } from "../jelly/jellyShape.ts";
import { DoneArt, PairStage, SearchArt, StageCaption } from "./PairStage.tsx";
import { PairStepsSheet } from "./PairStepsSheet.tsx";

export type PairPhase = "waiting" | "found" | "connected";
export type FoundComputer = { name: string; version: string; latencyMs?: number };

type Props = {
  phase: PairPhase;
  computer?: FoundComputer;
  onScan: () => void;
  onPaste: () => void;
  onConnect: () => void;
  onStart: () => void;
  onNamePhone: () => void;
  onSettings: () => void;
};

const MONO = Platform.select({ ios: "Menlo", default: "monospace" });
const LEGEND: [JellyMood, "moodRunning" | "moodWaiting" | "moodDone" | "moodFailed"][] = [
  ["running", "moodRunning"],
  ["waiting", "moodWaiting"],
  ["done", "moodDone"],
  ["failed", "moodFailed"],
];

function TopIcon({ name, label, palette, onPress }: { name: IconName; label: string; palette: Palette; onPress: () => void }) {
  return (
    <Pressable accessibilityRole="button" accessibilityLabel={label} hitSlop={8} onPress={onPress} style={styles.topIcon}>
      <Icon name={name} size={24} color={palette.text} />
    </Pressable>
  );
}

function FootButtons({ palette, main, mainIcon, alt, altIcon, onMain, onAlt }: { palette: Palette; main: string; mainIcon?: IconName; alt: string; altIcon?: IconName; onMain: () => void; onAlt: () => void }) {
  return (
    <View style={styles.foot}>
      <Pressable accessibilityRole="button" onPress={onMain} style={({ pressed }) => [styles.mainBtn, { backgroundColor: palette.ink, opacity: pressed ? 0.85 : 1 }]}>
        {mainIcon ? <Icon name={mainIcon} size={19} color={palette.onInk} /> : null}
        <Text numberOfLines={1} style={[styles.mainText, { color: palette.onInk }]}>
          {main}
        </Text>
      </Pressable>
      <Pressable accessibilityRole="button" hitSlop={10} onPress={onAlt} style={styles.alt}>
        {altIcon ? <Icon name={altIcon} size={15} color={palette.textMuted} /> : null}
        <Text style={[styles.altText, { color: palette.text }]}>{alt}</Text>
      </Pressable>
    </View>
  );
}

export function EmptyHome({ phase, computer, onScan, onPaste, onConnect, onStart, onNamePhone, onSettings }: Props) {
  const palette = useTheme();
  const t = useText();
  const insets = useSafeAreaInsets();
  const [stepsOpen, setStepsOpen] = useState(false);
  const name = computer?.name ?? "";
  const linked = phase === "connected";
  const pill = linked ? t("homeLinked") : phase === "found" ? t("homeFoundCount") : t("homeStandby");
  const title = linked ? t("homeDoneTitle") : phase === "found" ? t("homeFoundTitle") : t("homeWaitTitle");
  const body = linked ? t("homeDoneBody", { name }) : phase === "found" ? t("homeFoundBody") : t("homeWaitBody");

  const found = computer ? (
    <View style={[styles.device, { backgroundColor: palette.surface, borderColor: palette.border }]}>
      <View style={[styles.deviceIcon, { backgroundColor: palette.fill }]}>
        <Icon name="laptop" size={20} color={palette.text} />
      </View>
      <View style={styles.deviceMain}>
        <Text numberOfLines={1} style={[styles.deviceName, { color: palette.text }]}>
          {computer.name}
        </Text>
        <View style={styles.deviceMeta}>
          <View style={[styles.dot, { backgroundColor: palette.success }]} />
          <Text numberOfLines={1} style={[styles.deviceMetaText, { color: palette.textMuted }]}>
            {t("homeFoundMeta", { version: computer.version })}
          </Text>
        </View>
      </View>
    </View>
  ) : undefined;

  return (
    <View style={[styles.screen, { backgroundColor: palette.background, paddingTop: insets.top }]}>
      <View style={styles.topbar}>
        <View style={styles.brand}>
          <Jellyfish mood="idle" height={26} light={palette.scheme === "light"} />
          <Text style={[styles.brandText, { color: palette.text }]}>{t("appName")}</Text>
        </View>
        <View style={styles.topActions}>
          <TopIcon name="scan" label={t("homeScan")} palette={palette} onPress={onScan} />
          <TopIcon name="gear" label={t("tabSettings")} palette={palette} onPress={onSettings} />
        </View>
      </View>
      <View style={styles.meta}>
        <View style={[styles.status, { backgroundColor: palette.surface, borderColor: palette.border }]}>
          <View style={[styles.dot, { backgroundColor: linked ? palette.success : palette.subtle }]} />
          <Text style={[styles.statusText, { color: linked ? palette.success : palette.textMuted }]}>{pill}</Text>
        </View>
        <Text style={[styles.code, { color: palette.subtle }]}>{linked && computer?.latencyMs !== undefined ? `${computer.latencyMs} ms` : "E2EE · LAN"}</Text>
      </View>
      <View style={styles.hero}>
        <Text accessibilityRole="header" style={[styles.heroTitle, { color: palette.text }]}>
          {title}
        </Text>
        <Text style={[styles.heroBody, { color: palette.textMuted }]}>{body}</Text>
      </View>
      <PairStage palette={palette} footer={phase === "found" ? found : undefined}>
        {linked ? <DoneArt palette={palette} /> : <SearchArt mood={phase === "found" ? "waiting" : "sleep"} palette={palette} waves={phase === "waiting"} />}
        {phase === "waiting" ? <StageCaption palette={palette} text={t("homeSearching")} dot={palette.run} /> : null}
      </PairStage>
      {linked ? (
        <View style={styles.legend}>
          {LEGEND.map(([mood, key]) => (
            <View key={mood} style={[styles.legendItem, { backgroundColor: palette.surface, borderColor: palette.border }]}>
              <Jellyfish mood={mood} height={16} light={palette.scheme === "light"} still />
              <Text style={[styles.legendText, { color: palette.textMuted }]}>{t(key)}</Text>
            </View>
          ))}
        </View>
      ) : (
        <Pressable accessibilityRole="button" onPress={() => setStepsOpen(true)} style={[styles.how, { backgroundColor: palette.surface, borderColor: palette.border }]}>
          <View style={[styles.howIcon, { backgroundColor: palette.fill }]}>
            <Icon name="laptop" size={16} color={palette.text} />
          </View>
          <View style={styles.howMain}>
            <Text style={[styles.howTitle, { color: palette.text }]}>{t("homeHowTitle")}</Text>
            <Text numberOfLines={1} style={[styles.howPath, { color: palette.textMuted }]}>
              {t("homeHowPath")}
            </Text>
          </View>
          <Text style={[styles.howGo, { color: palette.textMuted }]}>{t("homeHowGo")}</Text>
          <Icon name="right" size={14} color={palette.textMuted} />
        </Pressable>
      )}
      <View style={{ paddingBottom: Math.max(insets.bottom, 16) }}>
        {linked ? (
          <FootButtons palette={palette} main={t("homeStart")} alt={t("homeNamePhone")} onMain={onStart} onAlt={onNamePhone} />
        ) : phase === "found" ? (
          <FootButtons palette={palette} main={t("homeConnect", { name })} mainIcon="laptop" alt={t("homeScanOther")} altIcon="scan" onMain={onConnect} onAlt={onScan} />
        ) : (
          <FootButtons palette={palette} main={t("homeScan")} mainIcon="scan" alt={t("homePaste")} altIcon="copy" onMain={onScan} onAlt={onPaste} />
        )}
      </View>
      <PairStepsSheet visible={stepsOpen} palette={palette} onClose={() => setStepsOpen(false)} />
    </View>
  );
}

const styles = StyleSheet.create({
  screen: { flex: 1 },
  topbar: { flexDirection: "row", alignItems: "center", justifyContent: "space-between", paddingHorizontal: 20, paddingTop: 8, paddingBottom: 6 },
  brand: { flexDirection: "row", alignItems: "center", gap: 8 },
  brandText: { fontSize: 22, fontWeight: "800", letterSpacing: -0.4 },
  topActions: { flexDirection: "row", alignItems: "center", gap: 14 },
  topIcon: { width: 32, height: 32, alignItems: "center", justifyContent: "center" },
  meta: { flexDirection: "row", alignItems: "center", justifyContent: "space-between", paddingHorizontal: 24, paddingTop: 10 },
  status: { flexDirection: "row", alignItems: "center", gap: 7, height: 26, paddingHorizontal: 10, borderRadius: 999, borderWidth: StyleSheet.hairlineWidth },
  statusText: { fontSize: 11.5, fontWeight: "700", letterSpacing: 0.2 },
  dot: { width: 6, height: 6, borderRadius: 3 },
  code: { fontFamily: MONO, fontSize: 11, fontWeight: "600", letterSpacing: 0.6 },
  hero: { paddingHorizontal: 24, paddingTop: 16 },
  heroTitle: { fontSize: 38, lineHeight: 42, fontWeight: "800", letterSpacing: -1.2, marginBottom: 8 },
  heroBody: { fontSize: 14, lineHeight: 21, maxWidth: 320 },
  device: { flexDirection: "row", alignItems: "center", gap: 12, padding: 13, borderRadius: 22, borderWidth: StyleSheet.hairlineWidth, shadowColor: "#000", shadowOpacity: 0.06, shadowRadius: 12, shadowOffset: { width: 0, height: 6 } },
  deviceIcon: { width: 38, height: 38, borderRadius: 12, alignItems: "center", justifyContent: "center" },
  deviceMain: { flex: 1, minWidth: 0 },
  deviceName: { fontSize: 15.5, fontWeight: "700" },
  deviceMeta: { flexDirection: "row", alignItems: "center", gap: 5, marginTop: 1 },
  deviceMetaText: { flexShrink: 1, fontSize: 12.5 },
  how: { marginHorizontal: 22, flexDirection: "row", alignItems: "center", gap: 10, padding: 11, borderRadius: 20, borderWidth: StyleSheet.hairlineWidth },
  howIcon: { width: 34, height: 34, borderRadius: 11, alignItems: "center", justifyContent: "center" },
  howMain: { flex: 1, minWidth: 0 },
  howTitle: { fontSize: 14, fontWeight: "700" },
  howPath: { fontSize: 12, marginTop: 1 },
  howGo: { fontSize: 13, fontWeight: "600" },
  legend: { marginHorizontal: 22, flexDirection: "row", gap: 6 },
  legendItem: { flex: 1, alignItems: "center", gap: 5, paddingTop: 10, paddingBottom: 8, borderRadius: 16, borderWidth: StyleSheet.hairlineWidth },
  legendText: { fontSize: 11.5, fontWeight: "600" },
  foot: { paddingHorizontal: 22, paddingTop: 12, alignItems: "center", gap: 13 },
  mainBtn: { alignSelf: "stretch", height: 52, borderRadius: 26, flexDirection: "row", alignItems: "center", justifyContent: "center", gap: 8, paddingHorizontal: 20 },
  mainText: { fontSize: 16, fontWeight: "600", letterSpacing: -0.15 },
  alt: { flexDirection: "row", alignItems: "center", gap: 6 },
  altText: { fontSize: 14, fontWeight: "600" },
});
