import { Pressable, StyleSheet, Text, View } from "react-native";
import { nodeLabel, type DesktopAction, type DesktopNode } from "../../core/desktopView.ts";
import { useText } from "../../i18n/useText.ts";
import type { TextKey } from "../../i18n/zh.ts";
import type { Palette } from "../../theme/tokens.ts";
import { Chip } from "../computer/Tile.tsx";
import { Icon } from "../Icon.tsx";

type Props = {
  picked: DesktopNode | null;
  canAct: boolean;
  busy: boolean;
  palette: Palette;
  onAct: (action: DesktopAction) => void;
  onList: () => void;
  onRefresh: () => void;
};

const LABELS: Record<DesktopAction, TextKey> = { press: "dvPress", focus: "dvFocus", setValue: "dvType" };

export function NodeBar({ picked, canAct, busy, palette, onAct, onList, onRefresh }: Props) {
  const t = useText();
  const actions = picked ? (["press", "setValue", "focus"] as const).filter((action) => picked.actions.includes(action)).slice(0, 2) : [];
  const dim = !canAct || busy || (picked !== null && !picked.enabled);
  return (
    <View style={styles.wrap}>
      <View style={styles.head}>
        <Icon name={picked ? "check" : "zap"} size={16} color={palette.textMuted} />
        <Text numberOfLines={2} style={[styles.label, { color: picked ? palette.text : palette.textMuted }]}>
          {picked ? (picked.enabled ? nodeLabel(picked) : `${nodeLabel(picked)} · ${t("dvDisabled")}`) : t("dvPickHint")}
        </Text>
        <Chip label={t("dvElements")} palette={palette} onPress={onList} />
        <Pressable accessibilityRole="button" accessibilityLabel={t("dvRefresh")} hitSlop={8} onPress={onRefresh} style={[styles.round, { backgroundColor: palette.group }]}>
          <Icon name="refresh" size={16} color={palette.text} />
        </Pressable>
      </View>
      {actions.length ? (
        <View style={styles.row}>
          {actions.map((action, index) => (
            <Pressable
              key={action}
              accessibilityRole="button"
              accessibilityState={{ disabled: dim }}
              onPress={() => onAct(action)}
              style={({ pressed }) => [styles.button, index === 0 ? { backgroundColor: palette.ink } : { borderColor: palette.border, borderWidth: 1, backgroundColor: pressed ? palette.fill : palette.surface }, dim && styles.dim]}
            >
              <Text style={[styles.buttonText, { color: index === 0 ? palette.onInk : palette.text }]}>{t(LABELS[action])}</Text>
            </Pressable>
          ))}
        </View>
      ) : null}
    </View>
  );
}

const styles = StyleSheet.create({
  wrap: { gap: 10 },
  head: { flexDirection: "row", alignItems: "center", gap: 8 },
  label: { flex: 1, fontSize: 15, fontWeight: "600" },
  round: { width: 36, height: 36, borderRadius: 18, alignItems: "center", justifyContent: "center" },
  row: { flexDirection: "row", gap: 8 },
  button: { flex: 1, minHeight: 46, paddingVertical: 10, paddingHorizontal: 12, borderRadius: 23, alignItems: "center", justifyContent: "center" },
  buttonText: { fontSize: 16, fontWeight: "700" },
  dim: { opacity: 0.4 },
});
