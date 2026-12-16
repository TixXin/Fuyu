import { useState } from "react";
import { StyleSheet, Text, View } from "react-native";
import { isBalanceDepleted, tightestUsageWindow, usageWindowEntries } from "../../core/agentUsage.ts";
import { useText } from "../../i18n/useText.ts";
import type { Palette } from "../../theme/tokens.ts";
import { AgentLogo } from "../AgentLogo.tsx";
import { providerName } from "../agents.ts";
import { Tile } from "../computer/Tile.tsx";
import { FONT_SCALE_CAPSULE } from "../fontScale.ts";
import { hapticTap } from "../haptics.ts";
import { UsageBalanceRow } from "./UsageBalanceRow.tsx";
import { levelColor, UsageBarRow } from "./UsageBarRow.tsx";
import { UsageDetailModal } from "./UsageDetailModal.tsx";
import { useAgentUsage } from "./useAgentUsage.ts";

type Props = {
  palette: Palette;
  online: boolean;
  about: { methods?: readonly string[] } | null | undefined;
};

export function UsageTile({ palette, online, about }: Props) {
  const t = useText();
  const [open, setOpen] = useState(false);
  const { supported, data, refreshing, reload } = useAgentUsage(online, about);

  if (!supported || !data || data.agents.length === 0) return null;

  const now = Date.now();

  return (
    <>
      <Tile
        icon="zap"
        title={t("usageTitle")}
        palette={palette}
        wide
        onPress={() => {
          hapticTap();
          setOpen(true);
        }}
      >
        <View style={styles.list}>
          {data.agents.map((item, index) => {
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
                <View style={styles.bars}>
                  {entries.map((entry) => (
                    <UsageBarRow key={entry.key} entry={entry} palette={palette} now={now} compact />
                  ))}
                  {item.balance ? <UsageBalanceRow balance={item.balance} palette={palette} compact /> : null}
                </View>
              </View>
            );
          })}
        </View>
      </Tile>
      <UsageDetailModal
        open={open}
        agents={data.agents}
        refreshing={refreshing}
        onRefresh={() => void reload()}
        onClose={() => setOpen(false)}
      />
    </>
  );
}

const styles = StyleSheet.create({
  list: { gap: 12 },
  agentBlock: { gap: 8 },
  divider: { borderTopWidth: StyleSheet.hairlineWidth, paddingTop: 10 },
  agentHead: { flexDirection: "row", alignItems: "center", flexWrap: "wrap", gap: 6 },
  agentName: { fontSize: 14, fontWeight: "700" },
  plan: { fontSize: 12, fontWeight: "600" },
  badge: { borderRadius: 10, paddingHorizontal: 7, paddingVertical: 2 },
  badgeText: { fontSize: 11, fontWeight: "700" },
  bars: { gap: 7 },
});
