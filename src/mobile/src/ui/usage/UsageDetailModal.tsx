import { ActivityIndicator, Modal, Pressable, ScrollView, StyleSheet, Text, View } from "react-native";
import { canonicalUsageProvider, isBalanceDepleted, tightestUsageWindow, usageWindowEntries, type AgentUsageItem } from "../../core/agentUsage.ts";
import { useText } from "../../i18n/useText.ts";
import { useTheme } from "../../theme/useTheme.ts";
import { AgentLogo } from "../AgentLogo.tsx";
import { providerName } from "../agents.ts";
import { FONT_SCALE_CAPSULE, FONT_SCALE_CONTROL, FONT_SCALE_TITLE } from "../fontScale.ts";
import { hapticTap } from "../haptics.ts";
import { Icon } from "../Icon.tsx";
import { MODAL_MAX_WIDTH } from "../layout.ts";
import { useAgo } from "../useAgo.ts";
import { useModalFocus, type FocusTargetRef } from "../useModalFocus.ts";
import { useReducedMotion } from "../useReducedMotion.ts";
import { UsageBalanceRow } from "./UsageBalanceRow.tsx";
import { levelColor, UsageBarRow } from "./UsageBarRow.tsx";

type Props = {
  open: boolean;
  agents: readonly AgentUsageItem[];
  focusProvider?: string;
  refreshing?: boolean;
  onRefresh?: () => void;
  onClose: () => void;
  returnFocusRef?: FocusTargetRef;
};

export function UsageDetailModal({
  open,
  agents,
  focusProvider,
  refreshing = false,
  onRefresh,
  onClose,
  returnFocusRef,
}: Props) {
  const palette = useTheme();
  const t = useText();
  const ago = useAgo();
  const reduced = useReducedMotion();
  const titleRef = useModalFocus(open, returnFocusRef);
  const now = Date.now();
  const focusKey = focusProvider ? canonicalUsageProvider(focusProvider) : null;
  const ordered = focusKey
    ? [...agents].sort((a, b) => Number(canonicalUsageProvider(b.provider) === focusKey) - Number(canonicalUsageProvider(a.provider) === focusKey))
    : agents;

  return (
    <Modal visible={open} transparent animationType={reduced ? "none" : "fade"} onRequestClose={onClose}>
      <View style={styles.backdrop}>
        <Pressable accessibilityRole="button" accessibilityLabel={t("usageClose")} style={StyleSheet.absoluteFill} onPress={onClose} />
        <View accessibilityViewIsModal style={[styles.card, { backgroundColor: palette.surface, borderColor: palette.border }]}>
          <View style={styles.head}>
            <Text ref={titleRef} accessibilityRole="header" maxFontSizeMultiplier={FONT_SCALE_TITLE} style={[styles.title, { color: palette.text }]}>
              {t("usageDetailTitle")}
            </Text>
            <View style={styles.headActions}>
              {onRefresh ? (
                <Pressable
                  accessibilityRole="button"
                  accessibilityLabel={t("usageRefresh")}
                  disabled={refreshing}
                  onPress={() => {
                    hapticTap();
                    onRefresh();
                  }}
                  style={({ pressed }) => [styles.iconBtn, pressed && styles.pressed]}
                >
                  {refreshing ? <ActivityIndicator size="small" color={palette.textMuted} /> : <Icon name="refresh" size={18} color={palette.text} />}
                </Pressable>
              ) : null}
              <Pressable
                accessibilityRole="button"
                accessibilityLabel={t("usageClose")}
                onPress={() => {
                  hapticTap();
                  onClose();
                }}
                style={({ pressed }) => [styles.iconBtn, pressed && styles.pressed]}
              >
                <Icon name="close" size={20} color={palette.text} />
              </Pressable>
            </View>
          </View>
          <ScrollView style={styles.body} contentContainerStyle={styles.bodyInner}>
            {ordered.length === 0 ? (
              <Text style={[styles.empty, { color: palette.textMuted }]}>{t("usageEmptyDetail")}</Text>
            ) : (
              ordered.map((item) => {
                const entries = usageWindowEntries(item);
                const top = tightestUsageWindow(item);
                const depletedBalance = isBalanceDepleted(item);
                const statusLabel =
                  top?.level === "exhausted"
                    ? t("usageStatusExhausted")
                    : depletedBalance
                      ? t("usageBalanceDepleted")
                      : top?.level === "warn"
                        ? t("usageStatusLow")
                        : null;
                const badgeBg =
                  top?.level === "exhausted" || depletedBalance
                    ? palette.danger
                    : top
                      ? levelColor(top.level, palette)
                      : palette.danger;
                return (
                  <View key={item.provider} style={[styles.agentCard, { backgroundColor: palette.group, borderColor: palette.border }]}>
                    <View style={styles.agentHead}>
                      <AgentLogo provider={item.provider} size={18} />
                      <Text style={[styles.agentName, { color: palette.text }]}>{providerName(item.provider)}</Text>
                      {item.plan ? (
                        <Text maxFontSizeMultiplier={FONT_SCALE_CAPSULE} style={[styles.plan, { color: palette.textMuted }]}>
                          {item.plan}
                        </Text>
                      ) : null}
                      {statusLabel ? (
                        <View style={[styles.badge, { backgroundColor: badgeBg }]}>
                          <Text maxFontSizeMultiplier={FONT_SCALE_CAPSULE} style={[styles.badgeText, { color: palette.onInk }]}>
                            {statusLabel}
                          </Text>
                        </View>
                      ) : null}
                    </View>
                    <View style={styles.rows}>
                      {entries.map((entry) => (
                        <UsageBarRow key={entry.key} entry={entry} palette={palette} now={now} />
                      ))}
                      {item.balance ? <UsageBalanceRow balance={item.balance} palette={palette} /> : null}
                    </View>
                    {item.stale ? (
                      <Text style={[styles.meta, { color: palette.wait }]}>{t("usageStaleHint")}</Text>
                    ) : item.updatedAt !== null ? (
                      <Text style={[styles.meta, { color: palette.subtle }]}>{t("usageUpdatedAgo", { ago: ago(item.updatedAt) })}</Text>
                    ) : null}
                  </View>
                );
              })
            )}
          </ScrollView>
          <Pressable
            accessibilityRole="button"
            accessibilityLabel={t("sessionRunDone")}
            onPress={onClose}
            style={({ pressed }) => [styles.done, { backgroundColor: palette.ink }, pressed && styles.pressed]}
          >
            <Text maxFontSizeMultiplier={FONT_SCALE_CONTROL} style={[styles.doneText, { color: palette.onInk }]}>
              {t("sessionRunDone")}
            </Text>
          </Pressable>
        </View>
      </View>
    </Modal>
  );
}

const styles = StyleSheet.create({
  backdrop: { flex: 1, justifyContent: "flex-end", alignItems: "center", padding: 12, backgroundColor: "rgba(0,0,0,0.35)" },
  card: { width: "100%", maxWidth: MODAL_MAX_WIDTH, borderRadius: 26, borderWidth: StyleSheet.hairlineWidth, padding: 20, gap: 10, maxHeight: "82%" },
  head: { flexDirection: "row", alignItems: "center", justifyContent: "space-between", gap: 8 },
  title: { flex: 1, fontSize: 19, fontWeight: "800" },
  headActions: { flexDirection: "row", alignItems: "center" },
  iconBtn: { minWidth: 44, minHeight: 44, alignItems: "center", justifyContent: "center" },
  body: { flexGrow: 0 },
  bodyInner: { gap: 12, paddingVertical: 4 },
  empty: { fontSize: 14, lineHeight: 20, paddingVertical: 12 },
  agentCard: { borderRadius: 16, borderWidth: StyleSheet.hairlineWidth, padding: 14, gap: 10 },
  agentHead: { flexDirection: "row", alignItems: "center", flexWrap: "wrap", gap: 6 },
  agentName: { fontSize: 15, fontWeight: "700" },
  plan: { fontSize: 12.5, fontWeight: "600" },
  badge: { borderRadius: 10, paddingHorizontal: 8, paddingVertical: 2 },
  badgeText: { fontSize: 11.5, fontWeight: "700" },
  rows: { gap: 10 },
  meta: { fontSize: 12, lineHeight: 16 },
  done: { minHeight: 46, borderRadius: 14, alignItems: "center", justifyContent: "center", marginTop: 2 },
  doneText: { fontSize: 15, fontWeight: "700" },
  pressed: { opacity: 0.72 },
});
