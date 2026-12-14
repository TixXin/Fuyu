import { useEffect, useState } from "react";
import { Image, Platform, Pressable, StyleSheet, Text, View } from "react-native";
import { imageLabel, isLink, readPicture, type ClipEntry } from "../../core/clipboardSurface.ts";
import { useText } from "../../i18n/useText.ts";
import type { Palette } from "../../theme/tokens.ts";
import { Icon } from "../Icon.tsx";
import { useAgo } from "../useAgo.ts";
import { clipCall } from "./useClipboard.ts";

const MONO = Platform.select({ ios: "Menlo", default: "monospace" });
const thumbs = new Map<string, string>();

function Thumb({ id, palette }: { id: string; palette: Palette }) {
  const [uri, setUri] = useState(() => thumbs.get(id) ?? null);
  useEffect(() => {
    if (uri) return undefined;
    let live = true;
    clipCall("image", { id, size: "thumb" })
      .then((answer) => {
        const picture = readPicture(answer);
        if (!picture) return;
        const next = `data:${picture.mime};base64,${picture.data}`;
        thumbs.set(id, next);
        if (live) setUri(next);
      })
      .catch(() => undefined);
    return () => {
      live = false;
    };
  }, [id, uri]);
  return <View style={[styles.thumb, { backgroundColor: palette.fill }]}>{uri ? <Image source={{ uri }} style={styles.thumbImage} resizeMode="cover" /> : <Icon name="image" size={18} color={palette.subtle} />}</View>;
}

export function ClipRow({ entry, palette, onPress, onLongPress }: { entry: ClipEntry; palette: Palette; onPress: () => void; onLongPress?: () => void }) {
  const t = useText();
  const ago = useAgo()(entry.copiedAt);
  const image = entry.kind === "image";
  const mono = !image && (isLink(entry.text) || /[{};=]|=>/.test(entry.text));
  const title = image ? t("clipImage", { size: imageLabel(entry.image) }).trim() : entry.text.replace(/\s+/g, " ").trim();
  return (
    <Pressable accessibilityRole="button" accessibilityHint={image ? t("clipImageHint") : t("clipTapToCopy")} onPress={onPress} onLongPress={image ? onLongPress : undefined} style={({ pressed }) => [styles.row, { backgroundColor: pressed ? palette.fill : palette.surface, borderColor: palette.border }]}>
      {image ? <Thumb id={entry.id} palette={palette} /> : null}
      <View style={styles.main}>
        <Text numberOfLines={2} style={[styles.text, { color: palette.text }, mono ? styles.mono : null]}>
          {title}
        </Text>
        <Text style={[styles.meta, { color: palette.textMuted }]}>{entry.favorite ? `★ ${ago}` : ago}</Text>
      </View>
      <Icon name="copy" size={18} color={palette.subtle} />
    </Pressable>
  );
}

export function HiddenRow({ count, palette }: { count: number; palette: Palette }) {
  const t = useText();
  return (
    <View style={[styles.row, { backgroundColor: palette.surface, borderColor: palette.border }]}>
      <Icon name="lock" size={18} color={palette.subtle} />
      <Text style={[styles.hidden, { color: palette.subtle }]}>{count === 1 ? t("clipHiddenOne") : t("clipHidden", { n: count })}</Text>
    </View>
  );
}

const styles = StyleSheet.create({
  row: { flexDirection: "row", alignItems: "center", gap: 12, paddingHorizontal: 14, paddingVertical: 12, borderRadius: 18, borderWidth: StyleSheet.hairlineWidth },
  main: { flex: 1, minWidth: 0, gap: 3 },
  text: { fontSize: 15, lineHeight: 21 },
  mono: { fontFamily: MONO, fontSize: 13.5 },
  meta: { fontSize: 12 },
  hidden: { flex: 1, fontSize: 14 },
  thumb: { width: 44, height: 44, borderRadius: 10, overflow: "hidden", alignItems: "center", justifyContent: "center" },
  thumbImage: { width: 44, height: 44 },
});
