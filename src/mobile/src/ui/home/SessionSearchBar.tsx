import { useState } from "react";
import { Pressable, StyleSheet, TextInput, View } from "react-native";
import { useText } from "../../i18n/useText.ts";
import type { Palette } from "../../theme/tokens.ts";
import { hapticTap } from "../haptics.ts";
import { Icon } from "../Icon.tsx";

export function SessionSearchBar({ palette, value, onChange }: { palette: Palette; value: string; onChange: (next: string) => void }) {
  const t = useText();
  const [focused, setFocused] = useState(false);
  return (
    <View style={[styles.searchBox, { backgroundColor: palette.surface, borderColor: focused ? palette.ink : palette.border }]}>
      <Icon name="search" size={16} color={focused ? palette.text : palette.subtle} />
      <TextInput
        value={value}
        onChangeText={onChange}
        onFocus={() => setFocused(true)}
        onBlur={() => setFocused(false)}
        placeholder={t("sessionsSearchPlaceholder")}
        placeholderTextColor={palette.subtle}
        accessibilityLabel={t("sessionsSearchPlaceholder")}
        returnKeyType="search"
        autoCorrect={false}
        style={[styles.searchInput, { color: palette.text }]}
      />
      {value.length > 0 ? (
        <Pressable
          accessibilityRole="button"
          accessibilityLabel={t("sessionsSearchClear")}
          onPress={() => {
            hapticTap();
            onChange("");
          }}
          style={styles.clearBtn}
        >
          <Icon name="close" size={15} color={palette.textMuted} />
        </Pressable>
      ) : null}
    </View>
  );
}

const styles = StyleSheet.create({
  searchBox: { marginTop: 12, minHeight: 44, borderRadius: 22, borderWidth: StyleSheet.hairlineWidth, paddingLeft: 14, paddingRight: 4, flexDirection: "row", alignItems: "center", gap: 8 },
  searchInput: { flex: 1, minHeight: 42, fontSize: 15, paddingVertical: 8 },
  clearBtn: { width: 44, height: 44, alignItems: "center", justifyContent: "center" },
});
