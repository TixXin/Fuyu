import { Pressable, StyleSheet, Text, View } from "react-native";
import { useText } from "../../i18n/useText.ts";
import type { Palette } from "../../theme/tokens.ts";
import { Icon } from "../Icon.tsx";

export type FoundChoice = { key: string; name: string; detail: string; fingerprint: string };

type Props = {
  palette: Palette;
  choices: FoundChoice[];
  selectedKey: string | null;
  locked: boolean;
  note?: string | null;
  onSelect: (key: string) => void;
};

export function FoundComputers({ palette, choices, selectedKey, locked, note, onSelect }: Props) {
  const t = useText();
  const many = choices.length > 1;
  return (
    <View style={styles.list}>
      {many && note ? <Text accessibilityLiveRegion="polite" style={[styles.pick, { color: palette.danger, backgroundColor: palette.surface }]}>{note}</Text> : null}
      {many && !note ? <Text style={[styles.pick, { color: palette.textMuted, backgroundColor: palette.surface }]}>{t("homeFoundPick")}</Text> : null}
      {choices.map((choice) => {
        const selected = !many || choice.key === selectedKey;
        return (
          <Pressable
            key={choice.key}
            accessibilityRole={many ? "radio" : undefined}
            accessibilityState={many ? { checked: selected, disabled: locked } : undefined}
            accessibilityLabel={`${choice.name}, ${choice.detail}, ${t("homeFingerprint", { value: choice.fingerprint })}`}
            disabled={!many || locked}
            onPress={() => onSelect(choice.key)}
            style={[styles.device, { backgroundColor: palette.surface, borderColor: selected && many ? palette.text : palette.border }]}
          >
            <View style={[styles.deviceIcon, { backgroundColor: palette.fill }]}>
              <Icon name="laptop" size={20} color={palette.text} />
            </View>
            <View style={styles.deviceMain}>
              <Text numberOfLines={2} style={[styles.deviceName, { color: palette.text }]}>
                {choice.name}
              </Text>
              <View style={styles.deviceMeta}>
                <View style={[styles.dot, { backgroundColor: palette.success }]} />
                <Text numberOfLines={2} style={[styles.deviceMetaText, { color: palette.textMuted }]}>
                  {choice.detail}
                </Text>
              </View>
              <Text selectable style={[styles.fingerprint, { color: palette.textMuted }]}>
                {t("homeFingerprint", { value: choice.fingerprint })}
              </Text>
            </View>
            {many && selected ? <Icon name="check" size={18} color={palette.text} /> : null}
          </Pressable>
        );
      })}
    </View>
  );
}

const styles = StyleSheet.create({
  list: { gap: 8 },
  pick: { fontSize: 12.5, lineHeight: 17, paddingHorizontal: 10, paddingVertical: 6, borderRadius: 12, overflow: "hidden" },
  dot: { width: 6, height: 6, borderRadius: 3 },
  device: { flexDirection: "row", alignItems: "center", gap: 12, padding: 13, borderRadius: 22, borderWidth: StyleSheet.hairlineWidth },
  deviceIcon: { width: 38, height: 38, borderRadius: 12, alignItems: "center", justifyContent: "center" },
  deviceMain: { flex: 1, minWidth: 0 },
  deviceName: { fontSize: 15.5, fontWeight: "700" },
  deviceMeta: { flexDirection: "row", alignItems: "center", gap: 5, marginTop: 2 },
  deviceMetaText: { flexShrink: 1, fontSize: 12.5 },
  fingerprint: { fontSize: 11.5, marginTop: 3, fontVariant: ["tabular-nums"] },
});
