import { router } from "expo-router";
import { Platform, Pressable, StyleSheet, Text, View } from "react-native";
import { imageLabel, isLink } from "../../core/clipboardSurface.ts";
import { useText } from "../../i18n/useText.ts";
import type { Palette } from "../../theme/tokens.ts";
import { useClipboard } from "../clipboard/useClipboard.ts";
import { Icon } from "../Icon.tsx";

const MONO = Platform.select({ ios: "Menlo", default: "monospace" });

export function ClipboardTile({ palette }: { palette: Palette }) {
  const t = useText();
  const clip = useClipboard(false, 2);
  if (!clip.checked || !clip.allowed) return null;
  const lines = (clip.items ?? []).slice(0, 2);
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={t("clipTitle")}
      onPress={() => router.push("/clipboard")}
      style={({ pressed }) => [styles.tile, { backgroundColor: pressed ? palette.fill : palette.surface, borderColor: palette.border, opacity: clip.allowed?.read ? 1 : 0.72 }]}
    >
      <View style={styles.head}>
        <Icon name="clip" size={16} color={palette.textMuted} />
        <Text style={[styles.name, { color: palette.textMuted }]}>{t("clipTitle")}</Text>
        <Icon name="right" size={16} color={palette.subtle} />
      </View>
      {!clip.allowed.read ? (
        <Text style={[styles.off, { color: palette.textMuted }]}>{t("clipLockedBody")}</Text>
      ) : lines.length === 0 ? (
        <Text style={[styles.off, { color: palette.subtle }]}>{t("clipEmpty")}</Text>
      ) : (
        lines.map((entry) => (
          <Text key={entry.id} numberOfLines={1} style={[styles.line, { color: palette.text, borderTopColor: palette.border }, entry.kind === "text" && isLink(entry.text) ? styles.mono : null]}>
            {entry.kind === "image" ? t("clipImage", { size: imageLabel(entry.image) }).trim() : entry.text.replace(/\s+/g, " ").trim()}
          </Text>
        ))
      )}
    </Pressable>
  );
}

const styles = StyleSheet.create({
  tile: { marginTop: 12, minHeight: 48, paddingHorizontal: 14, paddingTop: 12, paddingBottom: 11, borderRadius: 20, borderWidth: StyleSheet.hairlineWidth, gap: 6 },
  head: { flexDirection: "row", alignItems: "center", gap: 6 },
  name: { flex: 1, fontSize: 13, fontWeight: "700" },
  line: { fontSize: 13.5, paddingTop: 6, borderTopWidth: StyleSheet.hairlineWidth },
  mono: { fontFamily: MONO },
  off: { fontSize: 13, lineHeight: 18, paddingTop: 2 },
});
