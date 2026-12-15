import { useEffect, useState } from "react";
import { Image, Platform, Pressable, StyleSheet, Text, View } from "react-native";
import { imageLabel, isLink, readPicture, type ClipEntry } from "../../core/clipboardSurface.ts";
import { useText } from "../../i18n/useText.ts";
import type { Palette } from "../../theme/tokens.ts";
import { Icon, type IconName } from "../Icon.tsx";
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

function kindIcon(entry: ClipEntry, mono: boolean): IconName {
  if (entry.kind !== "image" && isLink(entry.text)) return "globe";
  if (mono) return "term";
  return "file";
}

export function ClipRow({
  entry,
  palette,
  copied = false,
  onPress,
  onLongPress,
}: {
  entry: ClipEntry;
  palette: Palette;
  copied?: boolean;
  onPress: () => void;
  onLongPress?: () => void;
}) {
  const t = useText();
  const ago = useAgo()(entry.copiedAt);
  const image = entry.kind === "image";
  const link = !image && isLink(entry.text);
  const mono = !image && (link || /[{};=]|=>/.test(entry.text));
  const title = image ? t("clipImage", { size: imageLabel(entry.image) }).trim() : entry.text.replace(/\s+/g, " ").trim();
  const badgeIcon = kindIcon(entry, mono);
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityHint={image ? t("clipImageHint") : t("clipTapToCopy")}
      onPress={onPress}
      onLongPress={image ? onLongPress : undefined}
      style={({ pressed }) => [
        styles.row,
        {
          backgroundColor: pressed ? palette.fill : palette.surface,
          borderColor: copied ? palette.success : palette.border,
        },
        pressed ? styles.pressed : null,
      ]}
    >
      {image ? (
        <Thumb id={entry.id} palette={palette} />
      ) : (
        <View style={[styles.kindBadge, { backgroundColor: link ? palette.successSoft : palette.fill }]}>
          <Icon name={badgeIcon} size={17} color={link ? palette.success : palette.textMuted} />
        </View>
      )}
      <View style={styles.main}>
        <Text numberOfLines={2} style={[styles.text, { color: palette.text }, mono ? styles.mono : null]}>
          {title}
        </Text>
        <Text style={[styles.meta, { color: palette.textMuted }]}>
          {entry.favorite ? <Text style={{ color: palette.wait }}>★ </Text> : null}
          {ago}
        </Text>
      </View>
      <View style={[styles.actionDot, copied ? { backgroundColor: palette.successSoft } : null]}>
        <Icon name={copied ? "check" : "copy"} size={17} color={copied ? palette.success : palette.subtle} />
      </View>
    </Pressable>
  );
}

export function HiddenRow({ count, palette }: { count: number; palette: Palette }) {
  const t = useText();
  return (
    <View style={[styles.row, { backgroundColor: palette.surface, borderColor: palette.border }]}>
      <View style={[styles.kindBadge, { backgroundColor: palette.fill }]}>
        <Icon name="lock" size={16} color={palette.subtle} />
      </View>
      <Text style={[styles.hidden, { color: palette.subtle }]}>{count === 1 ? t("clipHiddenOne") : t("clipHidden", { n: count })}</Text>
    </View>
  );
}

const styles = StyleSheet.create({
  row: { flexDirection: "row", alignItems: "center", gap: 12, paddingHorizontal: 14, paddingVertical: 12, borderRadius: 18, borderWidth: StyleSheet.hairlineWidth, minHeight: 60 },
  pressed: { transform: [{ scale: 0.988 }] },
  kindBadge: { width: 38, height: 38, borderRadius: 11, alignItems: "center", justifyContent: "center", flexShrink: 0 },
  main: { flex: 1, minWidth: 0, gap: 3 },
  text: { fontSize: 15, lineHeight: 21 },
  mono: { fontFamily: MONO, fontSize: 13.5 },
  meta: { fontSize: 12 },
  hidden: { flex: 1, fontSize: 14 },
  thumb: { width: 44, height: 44, borderRadius: 10, overflow: "hidden", alignItems: "center", justifyContent: "center" },
  thumbImage: { width: 44, height: 44 },
  actionDot: { width: 32, height: 32, borderRadius: 16, alignItems: "center", justifyContent: "center", flexShrink: 0 },
});
