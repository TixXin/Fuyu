import { useEffect, useState } from "react";
import { StyleSheet, Text, View } from "react-native";
import {
  canonicalUsageProvider,
  hasExhaustedModelWindow,
  isBalanceDepleted,
  planLabelKey,
  QUOTA_WARN_PERCENT,
  tightestUsageWindow,
  usageErrorLabelKey,
  usageWindowEntries,
} from "../../core/agentUsage.ts";
import { mobileUsagePrefs, resolveVisibleUsageAgents } from "../../core/usagePrefs.ts";
import { useText } from "../../i18n/useText.ts";
import type { Palette } from "../../theme/tokens.ts";
import { AgentLogo } from "../AgentLogo.tsx";
import { providerName } from "../agents.ts";
import { Tile } from "../computer/Tile.tsx";
import { FONT_SCALE_CAPSULE } from "../fontScale.ts";
import { hapticTap } from "../haptics.ts";
import { Icon } from "../Icon.tsx";
import { useAgo } from "../useAgo.ts";
import { UsageBalanceRow } from "./UsageBalanceRow.tsx";
import { UsageBarRow } from "./UsageBarRow.tsx";
import { UsageDetailModal } from "./UsageDetailModal.tsx";
import { useAgentUsage, useNowTick } from "./useAgentUsage.ts";

type Props = {
  palette: Palette;
  online: boolean;
  about: { methods?: readonly string[] } | null | undefined;
  desktopId?: string | null;
  refreshToken?: number;
};

export function UsageTile({ palette, online, about, desktopId, refreshToken = 0 }: Props) {
  const t = useText();
  const ago = useAgo();
  const [open, setOpen] = useState(false);
  const [openFilter, setOpenFilter] = useState(false);
  const { supported, data, fromCache, cachedAt, loading, error, refreshing, reload } = useAgentUsage(online, about, desktopId);
  const prefs = mobileUsagePrefs.useValue();
  const now = useNowTick(Boolean(data) || (online && supported));

  useEffect(() => {
    if (refreshToken > 0 && online && supported) {
      void reload(true);
    }
  }, [refreshToken, online, supported, reload]);

  if (!supported && !data) return null;
  if (!data) {
    if (!loading) return null;
    return (
      <Tile icon="zap" title={t("usageTitle")} palette={palette} wide>
        <Text style={[styles.hint, { color: palette.textMuted }]}>{t("usageLoading")}</Text>
      </Tile>
    );
  }
  if (data.agents.length === 0) return null;

  const { visible, pinnedSet, showMode } = resolveVisibleUsageAgents(data.agents, prefs, data.prefs, { desktopId, now });
  const warnPercent = data.prefs?.warnPercent ?? QUOTA_WARN_PERCENT;

  const openModal = (withFilter = false) => {
    hapticTap();
    setOpenFilter(withFilter);
    setOpen(true);
  };

  return (
    <>
      <Tile
        icon="zap"
        title={t("usageTitle")}
        palette={palette}
        wide
        onPress={() => openModal(visible.length === 0)}
      >
        {fromCache && cachedAt ? (
          <Text style={[styles.cacheHint, { color: palette.subtle }]}>{t("usageCachedAgo", { ago: ago(cachedAt) })}</Text>
        ) : null}
        {visible.length === 0 ? (
          <Text style={[styles.hint, { color: palette.textMuted }]}>
            {t("usageFilterAllHidden", { count: data.agents.length })}
          </Text>
        ) : (
          <View style={styles.list}>
            {visible.map((item, index) => {
              const entries = usageWindowEntries(item, warnPercent, now);
              const top = tightestUsageWindow(item, warnPercent, now);
              const partialExhausted = hasExhaustedModelWindow(item, warnPercent, now);
              const extraCount = top ? Math.max(0, entries.length - 1) : 0;
              const depletedBalance = isBalanceDepleted(item);
              const errorKey = usageErrorLabelKey(item.error);
              const planKey = planLabelKey(item.provider, item.plan);
              const planText = planKey ? t(planKey) : item.plan;
              const pinned = pinnedSet.has(canonicalUsageProvider(item.provider));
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
                <View
                  key={item.provider}
                  style={[
                    styles.agentBlock,
                    index > 0 ? [styles.divider, { borderTopColor: palette.border }] : null,
                  ]}
                >
                  <View style={styles.agentHead}>
                    <AgentLogo provider={item.provider} size={16} />
                    <Text style={[styles.agentName, { color: palette.text }]}>{providerName(item.provider)}</Text>
                    {pinned ? <Icon name="starFilled" size={11} color={palette.wait} /> : null}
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
                    {extraCount > 0 ? (
                      <Text maxFontSizeMultiplier={FONT_SCALE_CAPSULE} style={[styles.moreMeta, { color: palette.subtle }]}>
                        {partialExhausted ? t("usageOtherModelExhausted") : t("usageMoreWindows", { count: extraCount })}
                      </Text>
                    ) : null}
                  </View>
                  <View style={styles.bars}>
                    {top ? <UsageBarRow entry={top} palette={palette} now={now} show={showMode} compact /> : null}
                    {item.balance ? <UsageBalanceRow balance={item.balance} provider={item.provider} palette={palette} compact /> : null}
                    {!top && !item.balance && errorKey ? (
                      <Text style={[styles.errorLine, { color: palette.danger }]}>{t(errorKey)}</Text>
                    ) : null}
                  </View>
                </View>
              );
            })}
          </View>
        )}
      </Tile>
      <UsageDetailModal
        open={open}
        agents={data.agents}
        desktopId={desktopId}
        desktopPrefs={data.prefs}
        fromCache={fromCache}
        cachedAt={cachedAt}
        initialShowFilter={openFilter}
        refreshing={refreshing}
        refreshError={error}
        onRefresh={online ? () => void reload(true) : undefined}
        onClose={() => setOpen(false)}
      />
    </>
  );
}

const styles = StyleSheet.create({
  list: { gap: 10 },
  hint: { fontSize: 13.5, lineHeight: 19 },
  cacheHint: { fontSize: 11.5, marginBottom: 4 },
  agentBlock: { gap: 6 },
  divider: { borderTopWidth: StyleSheet.hairlineWidth, paddingTop: 9 },
  agentHead: { flexDirection: "row", alignItems: "center", flexWrap: "wrap", gap: 6 },
  agentName: { fontSize: 14, fontWeight: "700" },
  plan: { fontSize: 12, fontWeight: "600" },
  badge: { borderRadius: 10, paddingHorizontal: 7, paddingVertical: 2 },
  badgeText: { fontSize: 11, fontWeight: "700" },
  moreMeta: { fontSize: 11.5, marginLeft: "auto" },
  bars: { gap: 6 },
  errorLine: { fontSize: 12.5, lineHeight: 17 },
});
