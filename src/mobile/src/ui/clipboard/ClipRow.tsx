import { useEffect, useState } from "react";
import { Image, Platform, Pressable, StyleSheet, Text, useWindowDimensions, View } from "react-native";
import { imageLabel, isLink, readPicture, type ClipEntry } from "../../core/clipboardSurface.ts";
import { useText } from "../../i18n/useText.ts";
import type { Palette } from "../../theme/tokens.ts";
import { isLargeFontScale } from "../fontScale.ts";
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
  canFavorite = false,
  canDelete = false,
  busy = false,
  onPress,
  onLongPress,
  onToggleFavorite,
  onDelete,
}: {
  entry: ClipEntry;
  palette: Palette;
  copied?: boolean;
  canFavorite?: boolean;
  canDelete?: boolean;
  busy?: boolean;
  onPress: () => void;
  onLongPress?: () => void;
  onToggleFavorite?: () => void;
  onDelete?: () => void;
}) {
  const t = useText();
  const ago = useAgo()(entry.copiedAt);
  const { fontScale, width } = useWindowDimensions();
  const stackActions = isLargeFontScale(fontScale) || width < 350;
  const image = entry.kind === "image";
  const link = !image && isLink(entry.text);
  const mono = !image && (link || /[{};=]|=>/.test(entry.text));
  const title = image ? t("clipImage", { size: imageLabel(entry.image) }).trim() : entry.text.replace(/\s+/g, " ").trim();
  const badgeIcon = kindIcon(entry, mono);
  const hasActions = (canFavorite && Boolean(onToggleFavorite)) || (canDelete && Boolean(onDelete));

  const actions = hasActions ? (
    <View style={[styles.actions, stackActions ? styles.actionsStacked : null]}>
      {canFavorite && onToggleFavorite ? (
        <Pressable
          accessibilityRole="button"
          accessibilityLabel={entry.favorite ? t("clipUnfavoriteLabel") : t("clipFavoriteLabel")}
          accessibilityState={{ selected: entry.favorite, disabled: busy }}
          disabled={busy}
          onPress={onToggleFavorite}
          style={({ pressed }) => [styles.actionBtn, pressed ? { backgroundColor: palette.fill } : null, busy ? styles.dim : null]}
        >
          <Icon name={entry.favorite ? "starFilled" : "star"} size={18} color={entry.favorite ? palette.wait : palette.subtle} />
        </Pressable>
      ) : null}
      {canDelete && onDelete ? (
        <Pressable
          accessibilityRole="button"
          accessibilityLabel={t("clipDeleteLabel")}
          accessibilityState={{ disabled: busy }}
          disabled={busy}
          onPress={onDelete}
          style={({ pressed }) => [styles.actionBtn, pressed ? { backgroundColor: palette.fill } : null, busy ? styles.dim : null]}
        >
          <Icon name="trash" size={17} color={palette.textMuted} />
        </Pressable>
      ) : null}
    </View>
  ) : null;

  return (
    <View
      style={[
        styles.card,
        {
          backgroundColor: palette.surface,
          borderColor: copied ? palette.success : palette.border,
        },
        stackActions && hasActions ? styles.cardStacked : null,
      ]}
    >
      <Pressable
        accessibilityRole="button"
        accessibilityLabel={title}
        accessibilityHint={image ? t("clipImageHint") : t("clipTapToCopy")}
        onPress={onPress}
        onLongPress={image ? onLongPress : undefined}
        style={({ pressed }) => [
          styles.row,
          pressed ? { backgroundColor: palette.fill } : null,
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
        {!hasActions ? (
          <View style={[styles.actionDot, copied ? { backgroundColor: palette.successSoft } : null]}>
            <Icon name={copied ? "check" : "copy"} size={17} color={copied ? palette.success : palette.subtle} />
          </View>
        ) : copied ? (
          <View style={[styles.actionDot, { backgroundColor: palette.successSoft }]}>
            <Icon name="check" size={17} color={palette.success} />
          </View>
        ) : null}
      </Pressable>
      {actions}
    </View>
  );
}

export function HiddenRow({ count, palette }: { count: number; palette: Palette }) {
  const t = useText();
  return (
    <View style={[styles.hiddenRow, { backgroundColor: palette.surface, borderColor: palette.border }]}>
      <View style={[styles.kindBadge, { backgroundColor: palette.fill }]}>
        <Icon name="lock" size={16} color={palette.subtle} />
      </View>
      <Text style={[styles.hidden, { color: palette.subtle }]}>{count === 1 ? t("clipHiddenOne") : t("clipHidden", { n: count })}</Text>
    </View>
  );
}

const styles = StyleSheet.create({
  card: { flexDirection: "row", alignItems: "center", borderRadius: 18, borderWidth: StyleSheet.hairlineWidth, minHeight: 60, overflow: "hidden" },
  cardStacked: { flexDirection: "column", alignItems: "stretch" },
  row: { flex: 1, flexDirection: "row", alignItems: "center", gap: 12, paddingHorizontal: 14, paddingVertical: 12, minHeight: 60 },
  hiddenRow: { flexDirection: "row", alignItems: "center", gap: 12, paddingHorizontal: 14, paddingVertical: 12, borderRadius: 18, borderWidth: StyleSheet.hairlineWidth, minHeight: 60 },
  pressed: { transform: [{ scale: 0.992 }] },
  kindBadge: { width: 38, height: 38, borderRadius: 11, alignItems: "center", justifyContent: "center", flexShrink: 0 },
  main: { flex: 1, minWidth: 0, gap: 3 },
  text: { fontSize: 15, lineHeight: 21 },
  mono: { fontFamily: MONO, fontSize: 13.5 },
  meta: { fontSize: 12 },
  hidden: { flex: 1, fontSize: 14 },
  thumb: { width: 44, height: 44, borderRadius: 10, overflow: "hidden", alignItems: "center", justifyContent: "center" },
  thumbImage: { width: 44, height: 44 },
  actionDot: { width: 32, height: 32, borderRadius: 16, alignItems: "center", justifyContent: "center", flexShrink: 0 },
  actions: { flexDirection: "row", alignItems: "center", paddingRight: 4, flexShrink: 0 },
  actionsStacked: { justifyContent: "flex-end", paddingHorizontal: 8, paddingBottom: 4 },
  actionBtn: { minWidth: 44, minHeight: 44, borderRadius: 22, alignItems: "center", justifyContent: "center" },
  dim: { opacity: 0.45 },
});
