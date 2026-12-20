import { useState } from "react";
import { Image, StyleSheet, Text, View } from "react-native";
import { useTheme } from "../../theme/useTheme.ts";
import { Icon } from "../Icon.tsx";
import type { SentAttachmentDisplay } from "./sentAttachments.ts";

function SentAttachmentItem({ item }: { item: SentAttachmentDisplay }) {
  const palette = useTheme();
  const [broken, setBroken] = useState(false);
  const showThumb = item.kind === "image" && Boolean(item.previewUri) && !broken;

  return (
    <View style={[styles.card, { borderColor: palette.onInk }]}>
      {showThumb ? (
        <Image
          source={{ uri: item.previewUri }}
          resizeMode="cover"
          onError={() => setBroken(true)}
          style={[styles.thumb, { backgroundColor: palette.fill }]}
        />
      ) : (
        <View style={[styles.iconBox, { backgroundColor: palette.surface }]}>
          <Icon name={item.kind === "image" ? "image" : "file"} size={20} color={palette.textMuted} />
        </View>
      )}
      <Text numberOfLines={2} ellipsizeMode="middle" style={[styles.name, { color: palette.onInk }]}>
        {item.name}
      </Text>
    </View>
  );
}

export function SentAttachmentList({ items }: { items: readonly SentAttachmentDisplay[] }) {
  if (!items.length) return null;
  return (
    <View style={styles.list}>
      {items.map((item, index) => (
        <SentAttachmentItem key={`${item.name}:${index}`} item={item} />
      ))}
    </View>
  );
}

const styles = StyleSheet.create({
  list: { gap: 6, maxWidth: "100%" },
  card: { flexDirection: "row", alignItems: "center", gap: 10, padding: 6, borderRadius: 12, borderWidth: StyleSheet.hairlineWidth },
  thumb: { width: 52, height: 52, borderRadius: 8 },
  iconBox: { width: 44, height: 44, borderRadius: 8, alignItems: "center", justifyContent: "center" },
  name: { flexShrink: 1, minWidth: 0, fontSize: 13.5, lineHeight: 18, fontWeight: "600" },
});
