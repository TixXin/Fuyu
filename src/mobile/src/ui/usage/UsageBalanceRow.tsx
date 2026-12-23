import { StyleSheet, Text, View } from "react-native";
import {
  formatCreditNumber,
  formatWalletAmount,
  isBalanceDepleted,
  type UsageBalance,
} from "../../core/agentUsage.ts";
import { useText } from "../../i18n/useText.ts";
import { useAgo } from "../useAgo.ts";
import type { Palette } from "../../theme/tokens.ts";

type Props = {
  balance: UsageBalance;
  palette: Palette;
  provider?: string;
  compact?: boolean;
};

export function UsageBalanceRow({ balance, palette, provider, compact = false }: Props) {
  const t = useText();
  const ago = useAgo();
  const depleted = isBalanceDepleted({ balance });
  const wallets = balance.wallets ?? [];
  const credits = balance.credits;
  const left = balance.creditsLeft;
  const leftText = left ? (left.unlimited ? t("usageCreditsUnlimited") : formatCreditNumber(left.remaining ?? 0)) : null;

  return (
    <View style={compact ? styles.compactWrap : styles.wrap}>
      {wallets.map((wallet, index) => {
        const grantedNum = Number(wallet.granted ?? "0");
        const showBreakdown = !compact && Boolean(wallet.toppedUp || wallet.granted) && Number.isFinite(grantedNum) && grantedNum > 0;
        return (
          <View key={`${wallet.currency}:${index}`} style={styles.walletBlock}>
            <View style={styles.topRow}>
              <Text style={[styles.label, { color: palette.textMuted }]}>{t("usageBalanceLabel")}</Text>
              <Text style={[styles.amount, { color: depleted ? palette.danger : palette.text }]}>
                {formatWalletAmount(wallet.currency, wallet.total)}
              </Text>
            </View>
            {showBreakdown ? (
              <Text style={[styles.sub, { color: palette.subtle }]}>
                {t("usageBalanceBreakdown", {
                  toppedUp: formatWalletAmount(wallet.currency, wallet.toppedUp ?? "0"),
                  granted: formatWalletAmount(wallet.currency, wallet.granted ?? "0"),
                })}
              </Text>
            ) : null}
          </View>
        );
      })}
      {credits ? (
        <View style={styles.walletBlock}>
          {left && leftText !== null ? (
            <View style={styles.topRow}>
              <Text style={[styles.label, { color: palette.textMuted }]}>{t("usageCreditsLeft", { ago: ago(left.updatedAt) })}</Text>
              <Text style={[styles.amount, { color: palette.text }]}>{leftText}</Text>
            </View>
          ) : null}
          <Text style={[styles.label, { color: palette.text }]}>
            {t("usageCreditsLine", {
              today: formatCreditNumber(credits.today),
              sevenDay: formatCreditNumber(credits.sevenDay),
            })}
          </Text>
          {!compact ? (
            <Text style={[styles.sub, { color: palette.subtle }]}>
              {t("usageCreditsTotal", { total: formatCreditNumber(credits.total) })}
            </Text>
          ) : null}
          {!compact && provider === "workbuddy" && leftText === null ? (
            <Text style={[styles.sub, { color: palette.subtle }]}>{t("usageWorkbuddyHint")}</Text>
          ) : null}
        </View>
      ) : null}
    </View>
  );
}

const styles = StyleSheet.create({
  wrap: { gap: 8 },
  compactWrap: { gap: 4 },
  walletBlock: { gap: 3 },
  topRow: { flexDirection: "row", alignItems: "baseline", justifyContent: "space-between", flexWrap: "wrap", columnGap: 8, rowGap: 2 },
  label: { fontSize: 13, fontWeight: "600" },
  amount: { fontSize: 14, fontWeight: "700", fontVariant: ["tabular-nums"] },
  sub: { fontSize: 12, lineHeight: 16, fontVariant: ["tabular-nums"] },
});
