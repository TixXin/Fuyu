import * as Clipboard from "expo-clipboard";
import { Pressable, StyleSheet, Text } from "react-native";
import { useText } from "../i18n/useText.ts";
import type { Palette } from "../theme/tokens.ts";

export function PasteCodeButton({ palette, onText }: { palette: Palette; onText: (text: string) => void }) {
  const t = useText();
  if (Clipboard.isPasteButtonAvailable) {
    return (
      <Clipboard.ClipboardPasteButton
        acceptedContentTypes={["plain-text"]}
        displayMode="iconAndLabel"
        cornerStyle="capsule"
        backgroundColor={palette.fill}
        foregroundColor={palette.text}
        style={styles.native}
        onPress={(data) => {
          if (data.type === "text" && data.text.trim()) onText(data.text.trim());
        }}
      />
    );
  }
  const read = async () => {
    const text = (await Clipboard.getStringAsync().catch(() => "")).trim();
    if (text) onText(text);
  };
  return (
    <Pressable accessibilityRole="button" accessibilityLabel={t("pasteFromClipboard")} onPress={read} style={styles.link}>
      <Text style={[styles.linkText, { color: palette.text }]}>{t("pasteFromClipboard")}</Text>
    </Pressable>
  );
}

const styles = StyleSheet.create({
  native: { minWidth: 120, height: 44, alignSelf: "flex-start" },
  link: { alignSelf: "flex-start", minHeight: 44, justifyContent: "center", paddingHorizontal: 4 },
  linkText: { fontSize: 14, fontWeight: "600", textDecorationLine: "underline" },
});
