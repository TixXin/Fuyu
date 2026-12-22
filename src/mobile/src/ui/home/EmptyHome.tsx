import { useState } from "react";
import { ActivityIndicator, Pressable, ScrollView, StyleSheet, Text, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { useText } from "../../i18n/useText.ts";
import type { Palette } from "../../theme/tokens.ts";
import { useTheme } from "../../theme/useTheme.ts";
import { FONT_SCALE_CAPSULE, FONT_SCALE_TITLE } from "../fontScale.ts";
import { Icon, type IconName } from "../Icon.tsx";
import { Jellyfish } from "../jelly/Jellyfish.tsx";
import type { JellyMood } from "../jelly/jellyShape.ts";
import { CONTENT_MAX_WIDTH, useLayoutMetrics } from "../layout.ts";
import { useFocusTarget } from "../useModalFocus.ts";
import { useScreenGuard } from "../useScreenGuard.ts";
import { FoundComputers, type FoundChoice } from "./FoundComputers.tsx";
import { HomeTopbar, StatusRow } from "./HomeTopbar.tsx";
import type { SingleOfflineNotice } from "./homeState.ts";
import { DoneArt, PairStage, SearchArt, StageCaption } from "./PairStage.tsx";
import { PairStepsSheet } from "./PairStepsSheet.tsx";

export type PairPhase = "waiting" | "found" | "connected";
export type FoundComputer = { name: string; detail?: string; latencyMs?: number };

type Props = {
  phase: PairPhase;
  computer?: FoundComputer;
  linkLabel?: string;
  lost?: Exclude<SingleOfflineNotice["kind"], "none">;
  discovering?: boolean;
  busy?: boolean;
  checkCode?: string | null;
  codePending?: boolean;
  choices?: FoundChoice[];
  selectedKey?: string | null;
  notice?: string | null;
  onScan: () => void;
  onPaste: () => void;
  onConnect: () => void;
  onCancel?: () => void;
  onSelect?: (key: string) => void;
  onCodeAnswer?: (same: boolean) => void;
  onStart: () => void;
  onNamePhone: () => void;
  onSettings: () => void;
  onTryDemo?: () => void;
};

const LOST = {
  connecting: { pill: "homeConnecting", title: "homePairedTitle", body: "homePairedBody", tone: "muted" },
  offline: { pill: "pairedOffline", title: "homePairedTitle", body: "homePairedBody", tone: "warn" },
  revoked: { pill: "homeRevokedTitle", title: "homeRevokedTitle", body: "errNOT_PAIRED", tone: "warn" },
} as const;

const LEGEND: [JellyMood, "moodRunning" | "moodWaiting" | "moodDone" | "moodFailed"][] = [
  ["running", "moodRunning"],
  ["waiting", "moodWaiting"],
  ["done", "moodDone"],
  ["failed", "moodFailed"],
];

function FootButtons({
  palette,
  main,
  mainIcon,
  alt,
  altIcon,
  demoLabel,
  busy = false,
  altLive = false,
  onMain,
  onAlt,
  onTryDemo,
}: {
  palette: Palette;
  main: string;
  mainIcon?: IconName;
  alt: string;
  altIcon?: IconName;
  demoLabel?: string;
  busy?: boolean;
  altLive?: boolean;
  onMain: () => void;
  onAlt: () => void;
  onTryDemo?: () => void;
}) {
  const altOff = busy && !altLive;
  return (
    <View style={styles.foot}>
      <Pressable
        accessibilityRole="button"
        accessibilityLabel={main}
        accessibilityState={{ busy, disabled: busy }}
        disabled={busy}
        onPress={onMain}
        style={({ pressed }) => [styles.mainBtn, { backgroundColor: palette.ink, opacity: pressed ? 0.85 : 1 }]}
      >
        {busy ? <ActivityIndicator color={palette.onInk} /> : mainIcon ? <Icon name={mainIcon} size={19} color={palette.onInk} /> : null}
        <Text style={[styles.mainText, { color: palette.onInk }]}>{main}</Text>
      </Pressable>
      <Pressable
        accessibilityRole="button"
        accessibilityLabel={alt}
        disabled={altOff}
        onPress={onAlt}
        style={[styles.alt, altOff ? styles.dim : null]}
      >
        {altIcon ? <Icon name={altIcon} size={15} color={palette.textMuted} /> : null}
        <Text style={[styles.altText, { color: palette.text }]}>{alt}</Text>
      </Pressable>
      {onTryDemo && demoLabel ? (
        <Pressable accessibilityRole="button" accessibilityLabel={demoLabel} disabled={busy} onPress={onTryDemo} style={[styles.alt, busy ? styles.dim : null]}>
          <Text style={[styles.demoText, { color: palette.textMuted }]}>{demoLabel}</Text>
        </Pressable>
      ) : null}
    </View>
  );
}

export function EmptyHome({ phase, computer, linkLabel, lost, discovering = false, busy = false, checkCode, codePending = false, choices = [], selectedKey = null, notice, onScan, onPaste, onConnect, onCancel, onSelect, onCodeAnswer, onStart, onNamePhone, onSettings, onTryDemo }: Props) {
  const palette = useTheme();
  const t = useText();
  useScreenGuard(Boolean(checkCode));
  const insets = useSafeAreaInsets();
  const layout = useLayoutMetrics();
  const [stepsOpen, setStepsOpen] = useState(false);
  const stepsTriggerRef = useFocusTarget();
  const name = computer?.name ?? "";
  const linked = phase === "connected";
  const down = linked && lost ? LOST[lost] : null;
  const pill = down ? t(down.pill) : linked ? t("homeLinkedVia", { link: linkLabel ?? t("linkLan") }) : phase === "found" ? t("homeFoundCount", { count: Math.max(choices.length, 1) }) : t("homeStandby");
  const title = down ? t(down.title) : linked ? t("homeDoneTitle") : phase === "found" ? t("homeFoundTitle") : t("homeWaitTitle");
  const body = down ? t(down.body, { name }) : linked ? t("homeDoneBody", { name }) : phase === "found" ? t("homeFoundBody") : discovering ? t("pairWaitBody") : t("pairWaitBodyScan");

  const spaced = checkCode ? `${checkCode.slice(0, 3)} ${checkCode.slice(3)}` : "";
  const found = choices.length ? (
    <FoundComputers palette={palette} choices={choices} selectedKey={selectedKey} locked={busy} note={notice} onSelect={(key) => onSelect?.(key)} />
  ) : computer ? (
    <View style={[styles.device, { backgroundColor: palette.surface, borderColor: palette.border }]}>
      <View style={[styles.deviceIcon, { backgroundColor: palette.fill }]}>
        <Icon name="laptop" size={20} color={palette.text} />
      </View>
      <View style={styles.deviceMain}>
        <Text numberOfLines={2} style={[styles.deviceName, { color: palette.text }]}>
          {computer.name}
        </Text>
        <View style={styles.deviceMeta}>
          <View style={[styles.dot, { backgroundColor: palette.success }]} />
          <Text numberOfLines={2} style={[styles.deviceMetaText, { color: palette.textMuted }]}>
            {computer.detail ?? t("homeFoundNearby")}
          </Text>
        </View>
      </View>
    </View>
  ) : undefined;

  return (
    <View style={[styles.screen, { backgroundColor: palette.background, paddingTop: insets.top }]}>
      <View style={styles.column}>
        <HomeTopbar palette={palette} onScan={onScan} onSettings={onSettings} />
        <ScrollView
          contentContainerStyle={[styles.scroll, { paddingBottom: Math.max(insets.bottom, 20) }]}
          showsVerticalScrollIndicator={false}
        >
          <StatusRow
            palette={palette}
            label={pill}
            tone={down ? down.tone : linked ? "ok" : "muted"}
            meta={linked && !down && computer?.latencyMs != null ? `${computer.latencyMs} ms` : t("homeEncryptedDirect")}
          />
          <View style={[styles.hero, layout.narrow ? styles.heroNarrow : null]}>
            <Text accessibilityRole="header" maxFontSizeMultiplier={FONT_SCALE_TITLE} style={[styles.heroTitle, layout.narrow ? styles.heroTitleNarrow : null, { color: palette.text }]}>
              {title}
            </Text>
            <Text style={[styles.heroBody, { color: palette.textMuted }]}>{body}</Text>
          </View>
          <PairStage
            palette={palette}
            footer={
              phase === "found" && found ? (
                <View style={styles.foundStack}>
                  {checkCode ? (
                    <View style={styles.foundStatus}>
                      <StageCaption palette={palette} text={t("homeCheckCode", { code: spaced })} dot={palette.run} />
                    </View>
                  ) : notice && choices.length < 2 ? (
                    <View style={styles.foundStatus}>
                      <StageCaption palette={palette} text={notice} dot={palette.danger} />
                    </View>
                  ) : null}
                  {found}
                </View>
              ) : undefined
            }
          >
            {linked && !down ? <DoneArt palette={palette} /> : <SearchArt mood={phase === "found" ? "waiting" : "sleep"} palette={palette} waves={lost === "connecting" || (phase === "waiting" && (discovering || busy))} />}
            {phase === "waiting" ? (
              notice ? <StageCaption palette={palette} text={notice} dot={palette.danger} /> : <StageCaption palette={palette} text={busy ? t("homeConnecting") : discovering ? t("homeSearching") : t("homeWaitingScan")} dot={palette.run} />
            ) : null}
          </PairStage>
          <View style={styles.bottom}>
            {linked ? (
              <View style={styles.legend}>
                {LEGEND.map(([mood, key]) => (
                  <View key={mood} style={[styles.legendItem, { backgroundColor: palette.surface, borderColor: palette.border }]}>
                    <Jellyfish mood={mood} height={16} light={palette.scheme === "light"} still />
                    <Text maxFontSizeMultiplier={FONT_SCALE_CAPSULE} style={[styles.legendText, { color: palette.textMuted }]}>{t(key)}</Text>
                  </View>
                ))}
              </View>
            ) : (
              <Pressable
                ref={stepsTriggerRef}
                accessibilityRole="button"
                accessibilityLabel={`${t("pairHowTitle")}，${t("homeHowGo")}`}
                onPress={() => setStepsOpen(true)}
                style={({ pressed }) => [styles.how, { backgroundColor: pressed ? palette.fill : palette.surface, borderColor: palette.border }]}
              >
                <View style={styles.howTop}>
                  <View style={[styles.howIcon, { backgroundColor: palette.fill }]}>
                    <Icon name="laptop" size={16} color={palette.text} />
                  </View>
                  <View style={styles.howMain}>
                    <Text style={[styles.howTitle, { color: palette.text }]}>{t("pairHowTitle")}</Text>
                    <Text style={[styles.howPath, { color: palette.textMuted }]}>{t("pairHowPath")}</Text>
                  </View>
                </View>
                <View style={styles.howFoot}>
                  <Text style={[styles.howGo, { color: palette.textMuted }]}>{t("homeHowGo")}</Text>
                  <Icon name="right" size={14} color={palette.textMuted} />
                </View>
              </Pressable>
            )}
            {linked ? (
              <FootButtons palette={palette} main={t("homeStart")} alt={t("homeNamePhone")} onMain={onStart} onAlt={onNamePhone} />
            ) : phase === "found" ? (
              codePending && checkCode ? (
                <FootButtons palette={palette} main={t("homeCodeMatch")} mainIcon="check" alt={t("homeCodeDiffer")} altIcon="close" onMain={() => onCodeAnswer?.(true)} onAlt={() => onCodeAnswer?.(false)} />
              ) : busy ? (
                <FootButtons palette={palette} main={checkCode ? t("homeAsking") : t("homeConnecting")} alt={t("cancel")} busy altLive onMain={onConnect} onAlt={onCancel ?? onScan} />
              ) : (
                <FootButtons palette={palette} main={t("homeConnect", { name })} mainIcon="laptop" alt={t("homeScanOther")} altIcon="scan" demoLabel={t("homeTryDemo")} onMain={onConnect} onAlt={onScan} onTryDemo={onTryDemo} />
              )
            ) : (
              <FootButtons palette={palette} main={busy ? t("homeConnecting") : t("homeScan")} mainIcon="scan" alt={t("homePaste")} altIcon="copy" demoLabel={t("homeTryDemo")} busy={busy} onMain={onScan} onAlt={onPaste} onTryDemo={onTryDemo} />
            )}
          </View>
        </ScrollView>
      </View>
      <PairStepsSheet visible={stepsOpen} palette={palette} onClose={() => setStepsOpen(false)} returnFocusRef={stepsTriggerRef} />
    </View>
  );
}

const styles = StyleSheet.create({
  screen: { flex: 1 },
  column: { flex: 1, width: "100%", maxWidth: CONTENT_MAX_WIDTH, alignSelf: "center" },
  scroll: { flexGrow: 1 },
  foundStack: { gap: 8 },
  foundStatus: { alignItems: "center" },
  dot: { width: 6, height: 6, borderRadius: 3 },
  hero: { paddingHorizontal: 24, paddingTop: 10 },
  heroNarrow: { paddingHorizontal: 16 },
  heroTitle: { fontSize: 34, lineHeight: 40, fontWeight: "800", letterSpacing: -1, marginBottom: 8 },
  heroTitleNarrow: { fontSize: 30, lineHeight: 36 },
  heroBody: { fontSize: 14, lineHeight: 21, maxWidth: 340 },
  device: { flexDirection: "row", alignItems: "center", gap: 12, padding: 13, borderRadius: 22, borderWidth: StyleSheet.hairlineWidth },
  deviceIcon: { width: 38, height: 38, borderRadius: 12, alignItems: "center", justifyContent: "center" },
  deviceMain: { flex: 1, minWidth: 0 },
  deviceName: { fontSize: 15.5, fontWeight: "700" },
  deviceMeta: { flexDirection: "row", alignItems: "center", gap: 5, marginTop: 2 },
  deviceMetaText: { flexShrink: 1, fontSize: 12.5 },
  bottom: { marginTop: "auto", paddingTop: 4 },
  how: { marginHorizontal: 22, minHeight: 54, gap: 8, paddingHorizontal: 12, paddingVertical: 12, borderRadius: 20, borderWidth: StyleSheet.hairlineWidth },
  howTop: { flexDirection: "row", alignItems: "flex-start", gap: 10 },
  howIcon: { width: 34, height: 34, borderRadius: 11, alignItems: "center", justifyContent: "center", flexShrink: 0 },
  howMain: { flex: 1, minWidth: 0 },
  howTitle: { fontSize: 14, fontWeight: "700" },
  howPath: { fontSize: 12.5, lineHeight: 17, marginTop: 2 },
  howFoot: { flexDirection: "row", alignItems: "center", justifyContent: "flex-end", gap: 4, paddingLeft: 44 },
  howGo: { fontSize: 13, fontWeight: "600", flexShrink: 1 },
  legend: { marginHorizontal: 22, flexDirection: "row", flexWrap: "wrap", gap: 6 },
  legendItem: { flexGrow: 1, minWidth: 74, alignItems: "center", gap: 5, paddingTop: 10, paddingBottom: 8, paddingHorizontal: 6, borderRadius: 16, borderWidth: StyleSheet.hairlineWidth },
  legendText: { fontSize: 11.5, fontWeight: "600" },
  foot: { paddingHorizontal: 22, paddingTop: 12, alignItems: "center", gap: 6 },
  mainBtn: { alignSelf: "stretch", minHeight: 52, paddingVertical: 12, borderRadius: 26, flexDirection: "row", alignItems: "center", justifyContent: "center", gap: 8, paddingHorizontal: 20 },
  mainText: { fontSize: 16, fontWeight: "600", letterSpacing: -0.15, flexShrink: 1, textAlign: "center" },
  alt: { minHeight: 44, paddingHorizontal: 14, paddingVertical: 8, flexDirection: "row", alignItems: "center", justifyContent: "center", gap: 6 },
  dim: { opacity: 0.4 },
  altText: { fontSize: 14, fontWeight: "600", textAlign: "center" },
  demoText: { fontSize: 13.5, fontWeight: "600", textAlign: "center" },
});
