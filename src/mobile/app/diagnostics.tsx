import * as Clipboard from "expo-clipboard";
import Constants from "expo-constants";
import { router } from "expo-router";
import { useEffect, useState, useSyncExternalStore } from "react";
import { Alert, Platform, Pressable, ScrollView, StyleSheet, Text, useWindowDimensions, View } from "react-native";
import { diagnosticErrors } from "../src/core/diagnosticErrors.ts";
import { buildDemoDiagnosticsInput, extractDesktopVersion, formatDiagnosticsReport } from "../src/core/diagnosticsReport.ts";
import { resumeLog, type ResumeSample } from "../src/core/resumeLog.ts";
import { linkKey, useConnection } from "../src/core/useConnection.ts";
import { useRpc } from "../src/core/useRpc.ts";
import { useText } from "../src/i18n/useText.ts";
import { font, radius, space } from "../src/theme/tokens.ts";
import { useTheme } from "../src/theme/useTheme.ts";
import { isLargeFontScale } from "../src/ui/fontScale.ts";
import { hapticError, hapticSuccess } from "../src/ui/haptics.ts";
import { Icon } from "../src/ui/Icon.tsx";
import { Screen } from "../src/ui/Screen.tsx";
import { TechnicalCheckCard } from "../src/ui/settings/TechnicalCheckCard.tsx";

const LIMIT_MS = 1500;

function clock(at: number): string {
  const date = new Date(at);
  return [date.getHours(), date.getMinutes(), date.getSeconds()].map((part) => String(part).padStart(2, "0")).join(":");
}

export default function DiagnosticsScreen() {
  const palette = useTheme();
  const t = useText();
  const snap = useConnection();
  const large = isLargeFontScale(useWindowDimensions().fontScale);
  const row = [styles.row, large && styles.stacked];
  const samples = useSyncExternalStore(resumeLog.subscribe, resumeLog.snapshot);
  const recentErrors = useSyncExternalStore(diagnosticErrors.subscribe, diagnosticErrors.snapshot);
  const about = useRpc<{ protocol?: number; version?: string; desktopVersion?: string; bridgeVersion?: string }>(
    "desktop.about",
    undefined,
    [],
    snap.state === "online" && !snap.demo,
  );
  const [copied, setCopied] = useState(false);

  useEffect(() => {
    if (!copied) return undefined;
    const timer = setTimeout(() => setCopied(false), 2000);
    return () => clearTimeout(timer);
  }, [copied]);

  const copyDiagnostics = async () => {
    const appVersion = Constants.expoConfig?.version ?? null;
    const input = snap.demo
      ? buildDemoDiagnosticsInput(appVersion, Platform.OS)
      : (() => {
          const { protocolVersion, desktopVersion } = extractDesktopVersion(about.data);
          const errors = recentErrors.length ? recentErrors : snap.error ? [{ code: snap.error, at: null }] : [];
          return {
            state: snap.state,
            link: snap.link,
            linkMode: snap.linkSettings.mode,
            latencyMs: snap.latencyMs,
            protocolVersion,
            appVersion,
            desktopVersion,
            platform: Platform.OS,
            recentErrors: errors,
            knownNames: [snap.deviceName, ...snap.computers.map((item) => item.paired.desktop.name)],
          };
        })();
    try {
      await Clipboard.setStringAsync(formatDiagnosticsReport(input));
      hapticSuccess();
      setCopied(true);
    } catch {
      hapticError();
      Alert.alert(t("diagCopyButton"), t("diagCopyFailed"));
    }
  };
  const times = samples.map((sample) => sample.ms);
  const max = times.some((ms) => ms === null) ? null : Math.max(0, ...(times as number[]));
  const slow = times.filter((ms) => ms === null || ms >= LIMIT_MS).length;
  const state = snap.state === "online" ? t("homeLinkedVia", { link: t(linkKey(snap.link)) }) : snap.state === "connecting" ? t("homeConnecting") : t("pairedOffline");
  const card = [styles.card, { backgroundColor: palette.surface, borderColor: palette.border }];
  const away = (sample: ResumeSample) => (sample.hiddenMs < 60_000 ? t("diagSeconds", { n: Math.round(sample.hiddenMs / 1000) }) : t("diagMinutes", { n: Math.round(sample.hiddenMs / 60_000) }));

  return (
    <Screen title={t("diagTitle")} onBack={() => router.back()}>
      <ScrollView contentContainerStyle={styles.content}>
        <Text accessibilityRole="header" style={[styles.section, { color: palette.textMuted }]}>{t("diagCurrent")}</Text>
        <View style={card}>
          <View style={row}>
            <Text style={[styles.label, { color: palette.text }]}>{snap.paired?.desktop.name || t("settingsNotPaired")}</Text>
            <Text style={[styles.value, large && styles.leading, { color: palette.textMuted }]}>{state}</Text>
          </View>
          {snap.latencyMs !== null ? (
            <View style={row}>
              <Text style={[styles.label, { color: palette.text }]}>{t("diagLatency")}</Text>
              <Text style={[styles.value, large && styles.leading, { color: palette.textMuted }]}>{snap.latencyMs} ms</Text>
            </View>
          ) : null}
          <View style={[styles.copyWrap, { borderTopColor: palette.border }]}>
            <Pressable
              accessibilityRole="button"
              accessibilityLabel={copied ? t("diagCopied") : t("diagCopyButton")}
              onPress={() => void copyDiagnostics()}
              style={({ pressed }) => [styles.copyButton, { backgroundColor: palette.ink, opacity: pressed ? 0.85 : 1 }]}
            >
              <Icon name={copied ? "check" : "copy"} size={16} color={palette.onInk} />
              <Text style={[styles.copyButtonText, { color: palette.onInk }]}>{copied ? t("diagCopied") : t("diagCopyButton")}</Text>
            </Pressable>
            <Text style={[styles.hint, { color: palette.textMuted }]}>{snap.demo ? t("diagCopyDemoHint") : t("diagCopyHint")}</Text>
          </View>
        </View>
        <Text accessibilityRole="header" style={[styles.section, { color: palette.textMuted }]}>{t("diagResume")}</Text>
        <View style={card}>
          <Text style={[styles.hint, { color: palette.textMuted }]}>{t("diagResumeHint")}</Text>
          {samples.length ? (
            <>
              <View style={row}>
                <Text style={[styles.label, { color: palette.text }]}>{max === null ? t("diagSummaryFailed", { n: samples.length }) : t("diagSummary", { n: samples.length, max })}</Text>
                <Text style={[styles.value, large && styles.leading, { color: slow ? palette.danger : palette.success, fontWeight: "700" }]}>{slow ? t("diagSlow", { n: slow }) : t("diagAllFast")}</Text>
              </View>
              {[...samples].reverse().map((sample) => (
                <View key={sample.at} style={[styles.sample, { borderTopColor: palette.border }]}>
                  <Text style={[styles.mono, { color: palette.textMuted }]}>{clock(sample.at)}</Text>
                  <Text numberOfLines={1} style={[styles.detail, { color: palette.textMuted }]}>
                    {[away(sample), sample.link ? t(linkKey(sample.link)) : null, sample.reused ? t("diagReused") : t("diagRedialed")].filter(Boolean).join(" · ")}
                  </Text>
                  <Text style={[styles.mono, styles.ms, { color: sample.ms === null || sample.ms >= LIMIT_MS ? palette.danger : palette.text }]}>{sample.ms === null ? t("diagFailed") : `${sample.ms} ms`}</Text>
                </View>
              ))}
              <Pressable accessibilityRole="button" accessibilityLabel={t("diagClear")} onPress={() => resumeLog.clear()} style={styles.clear}>
                <Text style={{ color: palette.danger, fontSize: font.body }}>{t("diagClear")}</Text>
              </Pressable>
            </>
          ) : (
            <Text style={[styles.empty, { color: palette.textMuted }]}>{t("diagNone")}</Text>
          )}
        </View>
        <TechnicalCheckCard />
      </ScrollView>
    </Screen>
  );
}

const styles = StyleSheet.create({
  content: { padding: space.lg, paddingTop: space.sm, paddingBottom: 32, gap: space.md },
  section: { fontSize: font.caption, fontWeight: "600" },
  card: { borderRadius: radius.md, borderWidth: StyleSheet.hairlineWidth, padding: space.lg, gap: space.md },
  row: { flexDirection: "row", justifyContent: "space-between", alignItems: "center", gap: space.md },
  stacked: { flexDirection: "column", alignItems: "flex-start" },
  label: { fontSize: font.body, flexShrink: 1 },
  value: { fontSize: font.caption, flexShrink: 1, textAlign: "right" },
  leading: { textAlign: "left" },
  hint: { fontSize: font.caption, lineHeight: 18 },
  empty: { fontSize: font.caption, lineHeight: 18, textAlign: "left" },
  sample: { flexDirection: "row", alignItems: "center", gap: space.sm, borderTopWidth: StyleSheet.hairlineWidth, paddingTop: space.sm },
  mono: { fontVariant: ["tabular-nums"], fontSize: font.caption },
  detail: { flex: 1, fontSize: font.caption },
  ms: { minWidth: 64, textAlign: "right" },
  clear: { alignSelf: "flex-start", minHeight: 44, justifyContent: "center", paddingRight: space.md },
  copyWrap: { borderTopWidth: StyleSheet.hairlineWidth, paddingTop: space.md, gap: space.sm },
  copyButton: { minHeight: 44, borderRadius: 22, paddingVertical: 10, paddingHorizontal: space.lg, flexDirection: "row", alignItems: "center", justifyContent: "center", gap: space.sm },
  copyButtonText: { fontSize: font.body, fontWeight: "600", flexShrink: 1, textAlign: "center" },
});
