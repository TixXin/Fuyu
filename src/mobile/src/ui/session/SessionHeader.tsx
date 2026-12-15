import { router } from "expo-router";
import { Pressable, StyleSheet, Text, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { useText } from "../../i18n/useText.ts";
import { useTheme } from "../../theme/useTheme.ts";
import { AgentLogo } from "../AgentLogo.tsx";
import { lightMood } from "../agents.ts";
import { FONT_SCALE_CAPSULE, FONT_SCALE_TITLE } from "../fontScale.ts";
import { Icon } from "../Icon.tsx";
import { Jellyfish } from "../jelly/Jellyfish.tsx";
import { SESSION_MAX_WIDTH } from "../layout.ts";

type Props = {
  provider: string;
  light: string | null | undefined;
  title: string;
  subtitle: string;
};

export function SessionHeader({ provider, light, title, subtitle }: Props) {
  const palette = useTheme();
  const t = useText();
  const insets = useSafeAreaInsets();
  return (
    <View style={[styles.wrap, { paddingTop: insets.top + 4, borderBottomColor: palette.border }]}>
      <View style={styles.head}>
        <Pressable accessibilityRole="button" accessibilityLabel={t("sessionBack")} onPress={() => router.back()} style={styles.back}>
          <Icon name="left" size={24} color={palette.text} />
        </Pressable>
        <Jellyfish mood={lightMood(light ?? "")} height={24} light={palette.scheme === "light"} still />
        <View style={styles.text}>
          <Text accessibilityRole="header" numberOfLines={1} maxFontSizeMultiplier={FONT_SCALE_TITLE} style={[styles.title, { color: palette.text }]}>
            {title}
          </Text>
          <View style={styles.subRow}>
            <AgentLogo provider={provider} size={14} />
            <Text numberOfLines={1} maxFontSizeMultiplier={FONT_SCALE_CAPSULE} style={[styles.sub, { color: palette.textMuted }]}>
              {subtitle}
            </Text>
          </View>
        </View>
      </View>
    </View>
  );
}

const styles = StyleSheet.create({
  wrap: { borderBottomWidth: StyleSheet.hairlineWidth },
  head: { flexDirection: "row", alignItems: "center", gap: 10, paddingHorizontal: 12, paddingBottom: 8, width: "100%", maxWidth: SESSION_MAX_WIDTH, alignSelf: "center" },
  back: { minWidth: 44, minHeight: 44, alignItems: "center", justifyContent: "center" },
  text: { flex: 1, minWidth: 0 },
  title: { fontSize: 16, fontWeight: "700" },
  subRow: { flexDirection: "row", alignItems: "center", gap: 5, marginTop: 2 },
  sub: { flex: 1, fontSize: 12 },
});
