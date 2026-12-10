import type { ReactNode } from "react";
import { Pressable, StyleSheet, Text, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { useText } from "../i18n/useText.ts";
import { useTheme } from "../theme/useTheme.ts";
import { Icon } from "./Icon.tsx";

export function Screen({ title, right, onBack, children }: { title: string; right?: ReactNode; onBack?: () => void; children: ReactNode }) {
  const palette = useTheme();
  const t = useText();
  const insets = useSafeAreaInsets();
  return (
    <View style={[styles.screen, { backgroundColor: palette.background, paddingTop: insets.top }]}>
      <View style={styles.head}>
        {onBack ? (
          <Pressable accessibilityRole="button" accessibilityLabel={t("sessionBack")} hitSlop={10} onPress={onBack} style={styles.back}>
            <Icon name="left" size={26} color={palette.text} />
          </Pressable>
        ) : null}
        <Text accessibilityRole="header" numberOfLines={1} style={[styles.title, { color: palette.text }]}>
          {title}
        </Text>
        {right}
      </View>
      {children}
    </View>
  );
}

const styles = StyleSheet.create({
  screen: { flex: 1 },
  head: { flexDirection: "row", alignItems: "center", justifyContent: "space-between", gap: 12, paddingHorizontal: 24, paddingTop: 12, paddingBottom: 8 },
  back: { marginLeft: -8, width: 32, height: 38, justifyContent: "center" },
  title: { flex: 1, fontSize: 32, lineHeight: 38, fontWeight: "800", letterSpacing: -0.8 },
});
