import { useEffect, useState } from "react";
import { Platform, Pressable, StyleSheet, Text, View } from "react-native";
import { useText } from "../../i18n/useText.ts";
import { liveActivityManager, readLiveSupport } from "../../push/liveActivity.ts";
import {
  liveCategoryTextKey,
  liveStatusTextKey,
  type LivePreviewStep,
} from "../../push/liveActivityModel.ts";
import type { LiveActivityLevel, LiveActivityPrefs } from "../../push/prefs.ts";
import { font, radius, space } from "../../theme/tokens.ts";
import { useTheme } from "../../theme/useTheme.ts";
import { SwitchRow } from "./SwitchRow.tsx";

export function LiveActivityCard({
  desktopName,
  prefs,
  relayUnsupported,
  onToggle,
  onLevel,
  onOpenSettings,
}: {
  desktopName: string;
  prefs: LiveActivityPrefs;
  relayUnsupported?: boolean;
  onToggle: (on: boolean) => void;
  onLevel: (level: LiveActivityLevel) => void;
  onOpenSettings: () => void;
}) {
  const palette = useTheme();
  const t = useText();
  const support = readLiveSupport();
  const [previewStep, setPreviewStep] = useState<LivePreviewStep | null>(null);
  const [previewDone, setPreviewDone] = useState(false);

  useEffect(() => () => {
    liveActivityManager.stopPreview();
  }, []);

  const togglePreview = () => {
    if (previewStep) {
      liveActivityManager.stopPreview();
      setPreviewStep(null);
      return;
    }
    setPreviewDone(false);
    liveActivityManager.startPreview({
      computer: desktopName,
      level: prefs.level,
      demoTitle: t("liveDemoTitle"),
      onStep: (step) => setPreviewStep(step),
      onDone: () => setPreviewDone(true),
    });
  };

  const iosDisabled = Platform.OS === "ios" && support.supported && !support.enabled;
  const androidPromotedOff = Platform.OS === "android" && support.supported && support.promoted === false;
  const previewStatusText = previewStep
    ? t(liveStatusTextKey(previewStep.payload.state), {
        agent: previewStep.payload.agent,
        category: t(liveCategoryTextKey(previewStep.payload.category)),
      })
    : "";

  return (
    <View style={[styles.card, { backgroundColor: palette.surface, borderColor: palette.border }]}>
      <SwitchRow
        title={t("liveSwitchTitle")}
        hint={t(Platform.OS === "android" ? "liveSwitchHintAndroid" : "liveSwitchHint")}
        accessibilityLabel={`${desktopName}，${t("liveSwitchTitle")}`}
        value={prefs.enabled}
        onChange={onToggle}
      />

      {iosDisabled ? (
        <View style={styles.noticeBlock}>
          <Text style={[styles.note, { color: palette.wait }]}>{t("liveSystemDisabledIos")}</Text>
          <Pressable
            accessibilityRole="button"
            accessibilityLabel={t("pushOpenSettings")}
            onPress={onOpenSettings}
            style={[styles.secondaryBtn, { backgroundColor: palette.fill }]}
          >
            <Text style={[styles.secondaryBtnText, { color: palette.text }]}>{t("pushOpenSettings")}</Text>
          </Pressable>
        </View>
      ) : null}

      {androidPromotedOff ? (
        <View style={styles.noticeBlock}>
          <Text style={[styles.note, { color: palette.textMuted }]}>{t("liveSystemPromotedOffAndroid")}</Text>
          <Pressable
            accessibilityRole="button"
            accessibilityLabel={t("pushOpenSettings")}
            onPress={onOpenSettings}
            style={[styles.secondaryBtn, { backgroundColor: palette.fill }]}
          >
            <Text style={[styles.secondaryBtnText, { color: palette.text }]}>{t("pushOpenSettings")}</Text>
          </Pressable>
        </View>
      ) : null}

      {relayUnsupported ? (
        <Text style={[styles.note, { color: palette.wait }]}>{t("liveRelayTooOld")}</Text>
      ) : null}

      {prefs.enabled ? (
        <View style={[styles.levelBlock, { borderTopColor: palette.border }]}>
          <Text style={[styles.subhead, { color: palette.text }]}>{t("liveLevelTitle")}</Text>
          <View style={styles.choiceRow}>
            {(["basic", "title"] as const).map((level) => {
              const selected = prefs.level === level;
              const label = level === "basic" ? t("liveLevelBasic") : t("liveLevelTitleOpt");
              return (
                <Pressable
                  key={level}
                  accessibilityRole="radio"
                  accessibilityState={{ selected }}
                  accessibilityLabel={label}
                  onPress={() => onLevel(level)}
                  style={[
                    styles.choiceChip,
                    {
                      backgroundColor: selected ? palette.ink : palette.fill,
                      borderColor: selected ? palette.ink : palette.border,
                    },
                  ]}
                >
                  <Text style={[styles.choiceText, { color: selected ? palette.onInk : palette.text }]}>{label}</Text>
                </Pressable>
              );
            })}
          </View>
          <Text style={[styles.note, { color: palette.textMuted }]}>
            {prefs.level === "title" ? t("liveLevelTitleHint") : t("liveLevelBasicHint")}
          </Text>
        </View>
      ) : null}

      <View style={[styles.previewBlock, { borderTopColor: palette.border }]}>
        <Text style={[styles.subhead, { color: palette.text }]}>{t("livePreviewTitle")}</Text>
        <Text style={[styles.note, { color: palette.textMuted }]}>{t("livePreviewHint")}</Text>
        {previewStep ? (
          <View style={[styles.previewBanner, { backgroundColor: palette.fill, borderColor: palette.border }]}>
            <Text style={[styles.previewMeta, { color: palette.accent }]}>
              {t("livePreviewStepRunning", { step: previewStep.index, label: t(previewStep.stageKey) })}
            </Text>
            <Text style={[styles.previewLine, { color: palette.text }]}>{previewStatusText}</Text>
            {previewStep.payload.title ? (
              <Text style={[styles.note, { color: palette.textMuted }]} numberOfLines={1}>
                {previewStep.payload.title}
              </Text>
            ) : null}
            {previewStep.payload.count > 0 ? (
              <Text style={[styles.note, { color: palette.textMuted }]}>
                {t("liveMoreRunning", { count: previewStep.payload.count })}
              </Text>
            ) : null}
          </View>
        ) : previewDone ? (
          <Text style={[styles.note, { color: palette.success }]}>{t("livePreviewDone")}</Text>
        ) : null}
        <Pressable
          accessibilityRole="button"
          accessibilityLabel={previewStep ? t("livePreviewStop") : t("livePreviewStart")}
          onPress={togglePreview}
          style={[styles.secondaryBtn, { backgroundColor: previewStep ? palette.danger : palette.fill }]}
        >
          <Text style={[styles.secondaryBtnText, { color: previewStep ? palette.onInk : palette.text }]}>
            {previewStep ? t("livePreviewStop") : t("livePreviewStart")}
          </Text>
        </Pressable>
      </View>
    </View>
  );
}

const styles = StyleSheet.create({
  card: { borderRadius: radius.md, borderWidth: StyleSheet.hairlineWidth, padding: space.lg, gap: space.md },
  noticeBlock: { gap: space.sm },
  levelBlock: { borderTopWidth: StyleSheet.hairlineWidth, paddingTop: space.md, gap: space.sm },
  previewBlock: { borderTopWidth: StyleSheet.hairlineWidth, paddingTop: space.md, gap: space.sm },
  subhead: { fontSize: font.body, fontWeight: "600" },
  note: { fontSize: font.caption, lineHeight: 18 },
  choiceRow: { flexDirection: "row", flexWrap: "wrap", gap: space.sm },
  choiceChip: {
    minHeight: 44,
    paddingHorizontal: space.lg,
    paddingVertical: 10,
    borderRadius: radius.pill,
    borderWidth: StyleSheet.hairlineWidth,
    justifyContent: "center",
    alignItems: "center",
  },
  choiceText: { fontSize: font.caption, fontWeight: "600" },
  previewBanner: { borderRadius: radius.sm, borderWidth: StyleSheet.hairlineWidth, padding: space.md, gap: 4 },
  previewMeta: { fontSize: font.caption, fontWeight: "700" },
  previewLine: { fontSize: font.body, fontWeight: "600" },
  secondaryBtn: {
    minHeight: 44,
    borderRadius: radius.pill,
    paddingHorizontal: space.xl,
    paddingVertical: 10,
    alignItems: "center",
    justifyContent: "center",
    alignSelf: "flex-start",
  },
  secondaryBtnText: { fontSize: font.body, fontWeight: "600" },
});
