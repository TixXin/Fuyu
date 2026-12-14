import type { ReactNode } from "react";
import { Pressable, StyleSheet, Text, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { useText } from "../i18n/useText.ts";
import { useTheme } from "../theme/useTheme.ts";
import { FONT_SCALE_TITLE } from "./fontScale.ts";
import { Icon } from "./Icon.tsx";
import { CONTENT_MAX_WIDTH, useLayoutMetrics } from "./layout.ts";

export function Screen({
  title,
  right,
  onBack,
  maxWidth = CONTENT_MAX_WIDTH,
  children,
}: {
  title: string;
  right?: ReactNode;
  onBack?: () => void;
  maxWidth?: number;
  children: ReactNode;
}) {
  const palette = useTheme();
  const t = useText();
  const insets = useSafeAreaInsets();
  const layout = useLayoutMetrics();
  return (
    <View style={[styles.screen, { backgroundColor: palette.background, paddingTop: insets.top }]}>
      <View style={[styles.column, { maxWidth }]}>
        <View style={[styles.head, layout.narrow ? styles.headNarrow : null]}>
          {onBack ? (
            <Pressable accessibilityRole="button" accessibilityLabel={t("sessionBack")} onPress={onBack} style={styles.back}>
              <Icon name="left" size={26} color={palette.text} />
            </Pressable>
          ) : null}
          <Text accessibilityRole="header" numberOfLines={2} maxFontSizeMultiplier={FONT_SCALE_TITLE} style={[styles.title, layout.narrow ? styles.titleNarrow : null, { color: palette.text }]}>
            {title}
          </Text>
          {right}
        </View>
        {children}
      </View>
    </View>
  );
}

const styles = StyleSheet.create({
  screen: { flex: 1 },
  column: { flex: 1, width: "100%", alignSelf: "center" },
  head: { flexDirection: "row", alignItems: "center", justifyContent: "space-between", gap: 10, paddingHorizontal: 24, paddingTop: 10, paddingBottom: 8, minHeight: 52 },
  headNarrow: { paddingHorizontal: 16 },
  back: { marginLeft: -10, minWidth: 44, minHeight: 44, alignItems: "center", justifyContent: "center" },
  title: { flex: 1, minWidth: 0, fontSize: 30, lineHeight: 36, fontWeight: "800", letterSpacing: -0.7 },
  titleNarrow: { fontSize: 26, lineHeight: 32 },
});
