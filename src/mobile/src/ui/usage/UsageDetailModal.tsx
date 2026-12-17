import { useEffect, useState } from "react";
import { ActivityIndicator, Modal, Pressable, ScrollView, StyleSheet, Text, View } from "react-native";
import {
  canonicalUsageProvider,
  hasExhaustedModelWindow,
  isBalanceDepleted,
  planLabelKey,
  QUOTA_WARN_PERCENT,
  staleReasonLabelKey,
  tightestUsageWindow,
  usageErrorLabelKey,
  usageWindowEntries,
  type AgentUsageItem,
  type DesktopUsagePrefs,
} from "../../core/agentUsage.ts";
import { mobileUsagePrefs, resolveVisibleUsageAgents } from "../../core/usagePrefs.ts";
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
import { UsageBarRow } from "./UsageBarRow.tsx";
import { UsageFilterPanel } from "./UsageFilterPanel.tsx";
import { useNowTick } from "./useAgentUsage.ts";

type Props = {
  open: boolean;
  agents: readonly AgentUsageItem[];
  desktopId?: string | null;
  desktopPrefs?: DesktopUsagePrefs;
  focusProvider?: string;
  fromCache?: boolean;
  cachedAt?: number | null;
  initialShowFilter?: boolean;
  refreshing?: boolean;
  refreshError?: string | null;
  onRefresh?: () => void;
  onClose: () => void;
  returnFocusRef?: FocusTargetRef;
};

export function UsageDetailModal({
  open,
  agents,
  desktopId,
  desktopPrefs,
  focusProvider,
  fromCache = false,
  cachedAt = null,
  initialShowFilter = false,
  refreshing = false,
  refreshError = null,
  onRefresh,
  onClose,
  returnFocusRef,
}: Props) {
  const palette = useTheme();
  const t = useText();
  const ago = useAgo();
  const reduced = useReducedMotion();
  const titleRef = useModalFocus(open, returnFocusRef);
  const now = useNowTick(open);
  const prefs = mobileUsagePrefs.useValue();
  const { visible, hiddenSet, hiddenCount, pinnedSet, showMode, sortMode, hasCustom } = resolveVisibleUsageAgents(
    agents,
    prefs,
    desktopPrefs,
    { desktopId, now },
  );
  const [filterOpen, setFilterOpen] = useState(initialShowFilter);

  useEffect(() => {
    if (open) setFilterOpen(initialShowFilter || (!focusProvider && agents.length > 0 && visible.length === 0));
  }, [open, initialShowFilter, focusProvider, agents.length, visible.length]);

  const warnPercent = desktopPrefs?.warnPercent ?? QUOTA_WARN_PERCENT;
  const focusKey = focusProvider ? canonicalUsageProvider(focusProvider) : null;
  const displayList = focusKey ? agents : visible;
  const ordered = focusKey
    ? [...displayList].sort((a, b) => Number(canonicalUsageProvider(b.provider) === focusKey) - Number(canonicalUsageProvider(a.provider) === focusKey))
    : displayList;
  const filterHighlighted = filterOpen || (focusKey ? prefs.show !== "auto" : hasCustom);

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
              {agents.length > 0 ? (
                <Pressable
                  accessibilityRole="button"
                  accessibilityLabel={t("usageFilterA11y")}
                  accessibilityState={{ expanded: filterOpen }}
                  onPress={() => {
                    hapticTap();
                    setFilterOpen((prev) => !prev);
                  }}
                  style={({ pressed }) => [
                    styles.filterPill,
                    { backgroundColor: filterHighlighted ? palette.ink : palette.fill },
                    pressed && styles.pressed,
                  ]}
                >
                  <Icon name="list" size={14} color={filterHighlighted ? palette.onInk : palette.text} />
                  <Text
                    numberOfLines={1}
                    maxFontSizeMultiplier={FONT_SCALE_CAPSULE}
                    style={[styles.filterPillText, { color: filterHighlighted ? palette.onInk : palette.text }]}
                  >
                    {t("usageFilter")}
                  </Text>
                </Pressable>
              ) : null}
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
          {fromCache && cachedAt ? (
            <View style={[styles.banner, { backgroundColor: palette.fill, borderColor: palette.border }]}>
              <Text style={[styles.bannerText, { color: palette.textMuted }]}>{t("usageCachedBanner", { ago: ago(cachedAt) })}</Text>
            </View>
          ) : null}
          {refreshError ? (
            <View style={[styles.banner, { backgroundColor: palette.fill, borderColor: palette.wait }]}>
              <Text style={[styles.bannerText, { color: palette.wait }]}>{t("usageRefreshFailed")}</Text>
            </View>
          ) : null}
          <ScrollView style={styles.body} contentContainerStyle={styles.bodyInner}>
            {filterOpen && agents.length > 0 ? (
              <UsageFilterPanel
                agents={agents}
                prefs={prefs}
                hiddenSet={hiddenSet}
                pinnedSet={pinnedSet}
                sortMode={sortMode}
                hasCustom={hasCustom}
                desktopId={desktopId}
                desktopPrefs={desktopPrefs}
                showOnlyMode={Boolean(focusKey)}
                palette={palette}
              />
            ) : null}
            {ordered.length === 0 ? (
              <Text style={[styles.empty, { color: palette.textMuted }]}>
                {agents.length > 0 ? t("usageFilterAllHidden", { count: agents.length }) : t("usageEmptyDetail")}
              </Text>
            ) : (
              ordered.map((item) => {
                const entries = usageWindowEntries(item, warnPercent, now);
                const top = tightestUsageWindow(item, warnPercent, now);
                const partialExhausted = hasExhaustedModelWindow(item, warnPercent, now);
                const depletedBalance = isBalanceDepleted(item);
                const errorKey = usageErrorLabelKey(item.error);
                const planKey = planLabelKey(item.provider, item.plan);
                const planText = planKey ? t(planKey) : item.plan;
                const pinned = !focusKey && pinnedSet.has(canonicalUsageProvider(item.provider));
                const statusLabel =
                  top?.level === "exhausted"
                    ? t("usageStatusExhausted")
                    : depletedBalance
                      ? t("usageBalanceDepleted")
                      : partialExhausted
                        ? t("usageStatusPartialExhausted")
                        : top?.level === "warn"
                          ? t("usageStatusLow")
                          : entries.length === 0 && !item.balance && errorKey
                            ? t("usageStatusError")
                            : null;
                const badgeBg =
                  top?.level === "exhausted" || depletedBalance || (entries.length === 0 && !item.balance && errorKey)
                    ? palette.danger
                    : partialExhausted || top?.level === "warn"
                      ? palette.wait
                      : palette.run;
                return (
                  <View key={item.provider} style={[styles.agentCard, { backgroundColor: palette.group, borderColor: palette.border }]}>
                    <View style={styles.agentHead}>
                      <AgentLogo provider={item.provider} size={18} />
                      <Text style={[styles.agentName, { color: palette.text }]}>{providerName(item.provider)}</Text>
                      {pinned ? <Icon name="starFilled" size={12} color={palette.wait} /> : null}
                      {planText ? (
                        <Text maxFontSizeMultiplier={FONT_SCALE_CAPSULE} style={[styles.plan, { color: palette.textMuted }]}>
                          {planText}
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
                        <UsageBarRow key={entry.key} entry={entry} palette={palette} now={now} show={showMode} />
                      ))}
                      {item.balance ? <UsageBalanceRow balance={item.balance} provider={item.provider} palette={palette} /> : null}
                      {errorKey ? (
                        <Text style={[styles.meta, { color: palette.danger }]}>{t(errorKey)}</Text>
                      ) : null}
                    </View>
                    {item.stale ? (
                      <Text style={[styles.meta, { color: palette.wait }]}>{t(staleReasonLabelKey(item.staleReason))}</Text>
                    ) : item.updatedAt !== null ? (
                      <Text style={[styles.meta, { color: palette.subtle }]}>{t("usageUpdatedAgo", { ago: ago(item.updatedAt) })}</Text>
                    ) : null}
                  </View>
                );
              })
            )}
            {!focusKey && hiddenCount > 0 && ordered.length > 0 && !filterOpen ? (
              <Pressable
                accessibilityRole="button"
                style={styles.hiddenNoteBtn}
                onPress={() => {
                  hapticTap();
                  setFilterOpen(true);
                }}
              >
                <Text style={[styles.hiddenNote, { color: palette.subtle }]}>{t("usageFilterHiddenNote", { count: hiddenCount })}</Text>
              </Pressable>
            ) : null}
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
  card: { width: "100%", maxWidth: MODAL_MAX_WIDTH, borderRadius: 26, borderWidth: StyleSheet.hairlineWidth, padding: 20, gap: 10, maxHeight: "84%" },
  head: { flexDirection: "row", alignItems: "center", justifyContent: "space-between", gap: 8 },
  title: { flex: 1, fontSize: 19, fontWeight: "800" },
  headActions: { flexDirection: "row", alignItems: "center", gap: 2 },
  filterPill: { flexDirection: "row", alignItems: "center", justifyContent: "center", gap: 5, minHeight: 44, borderRadius: 12, paddingHorizontal: 10, marginRight: 2 },
  filterPillText: { fontSize: 12.5, fontWeight: "700" },
  iconBtn: { minWidth: 44, minHeight: 44, alignItems: "center", justifyContent: "center" },
  banner: { borderRadius: 12, borderWidth: 1, paddingHorizontal: 12, paddingVertical: 8 },
  bannerText: { fontSize: 12.5, fontWeight: "600", lineHeight: 17 },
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
  hiddenNoteBtn: { minHeight: 44, alignItems: "center", justifyContent: "center" },
  hiddenNote: { fontSize: 12, textAlign: "center", paddingVertical: 4 },
  done: { minHeight: 46, borderRadius: 14, alignItems: "center", justifyContent: "center", marginTop: 2 },
  doneText: { fontSize: 15, fontWeight: "700" },
  pressed: { opacity: 0.72 },
});
