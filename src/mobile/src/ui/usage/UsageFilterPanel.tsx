import { Pressable, StyleSheet, Text, View } from "react-native";
import { canonicalUsageProvider, type AgentUsageItem, type DesktopUsagePrefs } from "../../core/agentUsage.ts";
import {
  mobileUsagePrefs,
  resetUsagePrefsForDesktop,
  toggleUsagePinPref,
  toggleUsageProviderPref,
  type MobileUsagePrefs,
  type UsageShowChoice,
  type UsageSortMode,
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
  pinnedSet: ReadonlySet<string>;
  sortMode: UsageSortMode;
  hasCustom: boolean;
  desktopId?: string | null;
  desktopPrefs?: DesktopUsagePrefs;
  showOnlyMode?: boolean;
  palette: Palette;
};

const SHOW_CHOICES: readonly UsageShowChoice[] = ["auto", "used", "remaining"];
const SORT_CHOICES: readonly UsageSortMode[] = ["default", "tightest"];

export function UsageFilterPanel({
  agents,
  prefs,
  hiddenSet,
  pinnedSet,
  sortMode,
  hasCustom,
  desktopId,
  desktopPrefs,
  showOnlyMode = false,
  palette,
}: Props) {
  const t = useText();
  const showLabels: Record<UsageShowChoice, string> = {
    auto: t("usageShowAuto"),
    used: t("usageShowUsed"),
    remaining: t("usageShowRemaining"),
  };
  const sortLabels: Record<UsageSortMode, string> = {
    default: t("usageSortDefault"),
    tightest: t("usageSortTightest"),
  };
  const canReset = showOnlyMode ? prefs.show !== "auto" : hasCustom;

  const onReset = () => {
    hapticTap();
    if (showOnlyMode) {
      void mobileUsagePrefs.set({ ...prefs, show: "auto" });
      return;
    }
    void mobileUsagePrefs.set(resetUsagePrefsForDesktop(prefs, desktopId));
  };

  return (
    <View style={[styles.box, { backgroundColor: palette.group, borderColor: palette.border }]}>
      {!showOnlyMode ? (
        <>
          <View style={styles.sectionHead}>
            <Text style={[styles.sectionTitle, { color: palette.textMuted }]}>{t("usageFilterAgents")}</Text>
            {canReset ? (
              <Pressable
                accessibilityRole="button"
                accessibilityLabel={t("usageFilterReset")}
                onPress={onReset}
                style={({ pressed }) => [styles.resetBtn, pressed && styles.pressed]}
              >
                <Text maxFontSizeMultiplier={FONT_SCALE_CAPSULE} style={[styles.resetText, { color: palette.run }]}>
                  {t("usageFilterReset")}
                </Text>
              </Pressable>
            ) : null}
          </View>
          <View style={styles.agentList}>
            {agents.map((item) => {
              const id = canonicalUsageProvider(item.provider);
              const name = providerName(item.provider);
              const visible = !hiddenSet.has(id);
              const pinned = visible && pinnedSet.has(id);
              return (
                <View
                  key={item.provider}
                  style={[
                    styles.agentRow,
                    {
                      backgroundColor: visible ? palette.surface : palette.fill,
                      borderColor: visible ? palette.border : palette.border,
                    },
                  ]}
                >
                  <Pressable
                    accessibilityRole="checkbox"
                    accessibilityState={{ checked: visible }}
                    accessibilityLabel={name}
                    onPress={() => {
                      hapticTap();
                      void mobileUsagePrefs.set(toggleUsageProviderPref(prefs, item.provider, agents, desktopPrefs, desktopId));
                    }}
                    style={({ pressed }) => [styles.agentToggle, !visible && styles.mutedRow, pressed && styles.pressed]}
                  >
                    <View
                      style={[
                        styles.checkBox,
                        {
                          backgroundColor: visible ? palette.ink : "transparent",
                          borderColor: visible ? palette.ink : palette.subtle,
                        },
                      ]}
                    >
                      {visible ? <Icon name="check" size={12} color={palette.onInk} /> : null}
                    </View>
                    <AgentLogo provider={item.provider} size={16} />
                    <Text numberOfLines={1} maxFontSizeMultiplier={FONT_SCALE_CONTROL} style={[styles.agentName, { color: palette.text }]}>
                      {name}
                    </Text>
                  </Pressable>
                  <Pressable
                    accessibilityRole="button"
                    accessibilityState={{ selected: pinned }}
                    accessibilityLabel={pinned ? t("usageUnpinA11y", { agent: name }) : t("usagePinA11y", { agent: name })}
                    onPress={() => {
                      hapticTap();
                      void mobileUsagePrefs.set(toggleUsagePinPref(prefs, item.provider, agents, desktopPrefs, desktopId));
                    }}
                    style={({ pressed }) => [styles.pinBtn, pressed && styles.pressed]}
                  >
                    <Icon name={pinned ? "starFilled" : "star"} size={15} color={pinned ? palette.wait : palette.subtle} />
                  </Pressable>
                </View>
              );
            })}
          </View>
          <View style={styles.modeSection}>
            <Text style={[styles.sectionTitle, { color: palette.textMuted }]}>{t("usageFilterSortMode")}</Text>
            <View style={styles.segments}>
              {SORT_CHOICES.map((choice) => {
                const active = sortMode === choice;
                return (
                  <Pressable
                    key={choice}
                    accessibilityRole="radio"
                    accessibilityState={{ selected: active }}
                    accessibilityLabel={sortLabels[choice]}
                    onPress={() => {
                      hapticTap();
                      void mobileUsagePrefs.set({ ...prefs, sort: choice });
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
                      {sortLabels[choice]}
                    </Text>
                  </Pressable>
                );
              })}
            </View>
          </View>
        </>
      ) : null}
      <View style={styles.modeSection}>
        <View style={styles.sectionHead}>
          <Text style={[styles.sectionTitle, { color: palette.textMuted }]}>{t("usageFilterShowMode")}</Text>
          {showOnlyMode && canReset ? (
            <Pressable
              accessibilityRole="button"
              accessibilityLabel={t("usageFilterReset")}
              onPress={onReset}
              style={({ pressed }) => [styles.resetBtn, pressed && styles.pressed]}
            >
              <Text maxFontSizeMultiplier={FONT_SCALE_CAPSULE} style={[styles.resetText, { color: palette.run }]}>
                {t("usageFilterReset")}
              </Text>
            </Pressable>
          ) : null}
        </View>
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
  agentList: { gap: 6 },
  agentRow: { flexDirection: "row", alignItems: "center", borderRadius: 12, borderWidth: StyleSheet.hairlineWidth, paddingLeft: 10 },
  agentToggle: { flex: 1, flexDirection: "row", alignItems: "center", gap: 8, minHeight: 44, paddingVertical: 6 },
  mutedRow: { opacity: 0.6 },
  checkBox: { width: 18, height: 18, borderRadius: 5, borderWidth: 1.5, alignItems: "center", justifyContent: "center" },
  agentName: { flex: 1, fontSize: 13.5, fontWeight: "600" },
  pinBtn: { minWidth: 44, minHeight: 44, alignItems: "center", justifyContent: "center" },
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
