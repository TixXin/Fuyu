import { StyleSheet, Switch, Text, View } from "react-native";
import { font, space } from "../../theme/tokens.ts";
import { useTheme } from "../../theme/useTheme.ts";

export function SwitchRow({ title, hint, accessibilityLabel, value, disabled, onChange }: { title: string; hint?: string; accessibilityLabel?: string; value: boolean; disabled?: boolean; onChange: (next: boolean) => void }) {
  const palette = useTheme();
  return (
    <View style={styles.row}>
      <View style={styles.main}>
        <Text style={[styles.title, { color: palette.text }]}>{title}</Text>
        {hint ? <Text style={[styles.hint, { color: palette.textMuted }]}>{hint}</Text> : null}
      </View>
      <Switch
        accessibilityLabel={accessibilityLabel ?? title}
        accessibilityRole="switch"
        accessibilityState={{ checked: value, disabled }}
        disabled={disabled}
        onValueChange={onChange}
        style={styles.toggle}
        trackColor={{ false: palette.fill, true: palette.success }}
        value={value}
      />
    </View>
  );
}

const styles = StyleSheet.create({
  row: { flexDirection: "row", alignItems: "center", gap: space.md, minHeight: 48 },
  main: { flex: 1, minWidth: 0 },
  title: { fontSize: font.body },
  hint: { fontSize: font.caption, lineHeight: 17, marginTop: 2 },
  toggle: { alignSelf: "center" },
});
