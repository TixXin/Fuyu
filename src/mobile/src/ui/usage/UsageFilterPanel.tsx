import { Pressable, StyleSheet, Text, View } from "react-native";
import { canonicalUsageProvider, type AgentUsageItem, type DesktopUsagePrefs } from "../../core/agentUsage.ts";
import {
  DEFAULT_MOBILE_USAGE_PREFS,
  mobileUsagePrefs,
  toggleUsageProviderPref,
  type MobileUsagePrefs,
  type UsageShowChoice,
} from "../../core/usagePrefs.ts";
import { useText } from "../../i18n/useText.ts";
import type { Palette } from "../../theme/tokens.ts";
import { AgentLogo } from "../AgentLogo.tsx";
import { providerName } from "../agents.ts";
import { FONT_SCALE_CAPSULE, FONT_SCALE_CONTROL } from "../fontScale.ts";
import { hapticTap } from "../haptics.ts";
import { Icon } from "../Icon.tsx";

type Props = {
  agents: readonly AgentUsageItem[];
  prefs: MobileUsagePrefs;
  hiddenSet: ReadonlySet<string>;
  desktopPrefs?: DesktopUsagePrefs;
  palette: Palette;
};

const SHOW_CHOICES: readonly UsageShowChoice[] = ["auto", "used", "remaining"];

export function UsageFilterPanel({ agents, prefs, hiddenSet, desktopPrefs, palette }: Props) {
  const t = useText();
  const hasCustom = prefs.customized || prefs.show !== "auto";
  const showLabels: Record<UsageShowChoice, string> = {
    auto: t("usageShowAuto"),
    used: t("usageShowUsed"),
    remaining: t("usageShowRemaining"),
  };

  return (
    <View style={[styles.box, { backgroundColor: palette.group, borderColor: palette.border }]}>
      <View style={styles.sectionHead}>
        <Text style={[styles.sectionTitle, { color: palette.textMuted }]}>{t("usageFilterAgents")}</Text>
        {hasCustom ? (
          <Pressable
            accessibilityRole="button"
            accessibilityLabel={t("usageFilterReset")}
            onPress={() => {
              hapticTap();
              void mobileUsagePrefs.set(DEFAULT_MOBILE_USAGE_PREFS);
            }}
            style={({ pressed }) => [styles.resetBtn, pressed && styles.pressed]}
          >
            <Text maxFontSizeMultiplier={FONT_SCALE_CAPSULE} style={[styles.resetText, { color: palette.run }]}>
              {t("usageFilterReset")}
            </Text>
          </Pressable>
        ) : null}
      </View>
      <View style={styles.chips}>
        {agents.map((item) => {
          const id = canonicalUsageProvider(item.provider);
          const visible = !hiddenSet.has(id);
          return (
            <Pressable
              key={item.provider}
              accessibilityRole="checkbox"
              accessibilityState={{ checked: visible }}
              accessibilityLabel={providerName(item.provider)}
              onPress={() => {
                hapticTap();
                void mobileUsagePrefs.set(toggleUsageProviderPref(prefs, item.provider, agents, desktopPrefs));
              }}
              style={({ pressed }) => [
                styles.chip,
                {
                  backgroundColor: visible ? palette.surface : palette.fill,
                  borderColor: visible ? palette.ink : palette.border,
                  opacity: visible ? 1 : 0.65,
                },
                pressed && styles.pressed,
              ]}
            >
              <AgentLogo provider={item.provider} size={15} />
              <Text numberOfLines={1} maxFontSizeMultiplier={FONT_SCALE_CONTROL} style={[styles.chipText, { color: palette.text }]}>
                {providerName(item.provider)}
              </Text>
              {visible ? <Icon name="check" size={13} color={palette.ink} /> : null}
            </Pressable>
          );
        })}
      </View>
      <View style={styles.modeSection}>
        <Text style={[styles.sectionTitle, { color: palette.textMuted }]}>{t("usageFilterShowMode")}</Text>
        <View style={styles.segments}>
          {SHOW_CHOICES.map((choice) => {
            const active = prefs.show === choice;
            return (
              <Pressable
                key={choice}
                accessibilityRole="radio"
                accessibilityState={{ selected: active }}
                accessibilityLabel={showLabels[choice]}
                onPress={() => {
                  hapticTap();
                  void mobileUsagePrefs.set({ ...prefs, show: choice });
                }}
                style={({ pressed }) => [
                  styles.segBtn,
                  {
                    backgroundColor: active ? palette.ink : palette.surface,
                    borderColor: active ? palette.ink : palette.border,
                  },
                  pressed && styles.pressed,
                ]}
              >
                <Text
                  numberOfLines={1}
                  maxFontSizeMultiplier={FONT_SCALE_CAPSULE}
                  style={[styles.segText, { color: active ? palette.onInk : palette.text }]}
                >
                  {showLabels[choice]}
                </Text>
              </Pressable>
            );
          })}
        </View>
      </View>
    </View>
  );
}

const styles = StyleSheet.create({
  box: { borderRadius: 16, borderWidth: StyleSheet.hairlineWidth, padding: 12, gap: 10 },
  sectionHead: { flexDirection: "row", alignItems: "center", justifyContent: "space-between", gap: 8 },
  sectionTitle: { fontSize: 12.5, fontWeight: "700" },
  resetBtn: { minHeight: 44, paddingHorizontal: 8, justifyContent: "center" },
  resetText: { fontSize: 12.5, fontWeight: "700" },
  chips: { flexDirection: "row", flexWrap: "wrap", gap: 8 },
  chip: {
    flexDirection: "row",
    alignItems: "center",
    gap: 6,
    minHeight: 44,
    borderRadius: 12,
    borderWidth: 1,
    paddingHorizontal: 12,
    paddingVertical: 8,
  },
  chipText: { fontSize: 13, fontWeight: "600", maxWidth: 160 },
  modeSection: { gap: 6 },
  segments: { flexDirection: "row", gap: 6 },
  segBtn: {
    flex: 1,
    minHeight: 44,
    borderRadius: 12,
    borderWidth: 1,
    alignItems: "center",
    justifyContent: "center",
    paddingHorizontal: 8,
  },
  segText: { fontSize: 12.5, fontWeight: "700" },
  pressed: { opacity: 0.72 },
});
