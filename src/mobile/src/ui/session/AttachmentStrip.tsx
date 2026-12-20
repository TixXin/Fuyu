import { Image, Modal, Pressable, ScrollView, StyleSheet, Text, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { sizeText } from "../../core/fileTransfer.ts";
import { previewFile } from "../../core/phoneFiles.ts";
import type { DraftAttachment } from "../../core/sessionAttachments.ts";
import { useLang, useText } from "../../i18n/useText.ts";
import { useTheme } from "../../theme/useTheme.ts";
import { FONT_SCALE_CAPSULE, FONT_SCALE_CONTROL } from "../fontScale.ts";
import { hapticTap } from "../haptics.ts";
import { Icon } from "../Icon.tsx";
import { useModalFocus } from "../useModalFocus.ts";
import { useReducedMotion } from "../useReducedMotion.ts";

type StripProps = {
  items: readonly DraftAttachment[];
  disabled?: boolean;
  onPreview: (item: DraftAttachment) => void;
  onRemove: (id: string) => void;
};

export function AttachmentStrip({ items, disabled = false, onPreview, onRemove }: StripProps) {
  const palette = useTheme();
  const t = useText();
  const lang = useLang();
  if (!items.length) return null;

  return (
    <ScrollView
      horizontal
      showsHorizontalScrollIndicator={false}
      contentContainerStyle={styles.strip}
      keyboardShouldPersistTaps="handled"
    >
      {items.map((item) => (
        <View
          key={item.id}
          style={[styles.card, { backgroundColor: palette.surface, borderColor: palette.border }]}
        >
          <Pressable
            accessibilityRole="button"
            accessibilityLabel={`${t("attachPreview")}：${item.name}`}
            disabled={disabled}
            onPress={() => {
              hapticTap();
              onPreview(item);
            }}
            style={({ pressed }) => [styles.previewArea, pressed && styles.pressed]}
          >
            {item.kind === "image" ? (
              <Image source={{ uri: item.uri }} style={styles.thumb} resizeMode="cover" />
            ) : (
              <View style={[styles.fileBox, { backgroundColor: palette.fill }]}>
                <Icon name="file" size={20} color={palette.textMuted} />
                <Text numberOfLines={2} maxFontSizeMultiplier={FONT_SCALE_CAPSULE} style={[styles.fileName, { color: palette.text }]}>
                  {item.name}
                </Text>
                <Text numberOfLines={1} maxFontSizeMultiplier={FONT_SCALE_CAPSULE} style={[styles.fileSize, { color: palette.textMuted }]}>
                  {sizeText(item.bytes, lang)}
                </Text>
              </View>
            )}
          </Pressable>
          <Pressable
            accessibilityRole="button"
            accessibilityLabel={t("attachRemove", { name: item.name })}
            disabled={disabled}
            onPress={() => {
              hapticTap();
              onRemove(item.id);
            }}
            style={({ pressed }) => [styles.removeBtn, pressed && styles.pressed]}
          >
            <View style={[styles.removeBadge, { backgroundColor: palette.ink }]}>
              <Icon name="close" size={14} color={palette.onInk} />
            </View>
          </Pressable>
        </View>
      ))}
    </ScrollView>
  );
}

type PreviewModalProps = {
  item: DraftAttachment | null;
  onClose: () => void;
  onRemove: (id: string) => void;
};

export function AttachmentPreviewModal({ item, onClose, onRemove }: PreviewModalProps) {
  const palette = useTheme();
  const t = useText();
  const lang = useLang();
  const insets = useSafeAreaInsets();
  const reducedMotion = useReducedMotion();
  const titleRef = useModalFocus(Boolean(item));

  if (!item) return null;

  return (
    <Modal visible transparent animationType={reducedMotion ? "none" : "fade"} onRequestClose={onClose}>
      <View accessibilityViewIsModal style={[styles.modalRoot, { backgroundColor: palette.background, paddingTop: Math.max(insets.top, 16), paddingBottom: Math.max(insets.bottom, 16) }]}>
        <View style={[styles.modalHeader, { borderBottomColor: palette.border }]}>
          <Pressable
            accessibilityRole="button"
            accessibilityLabel={t("attachClose")}
            onPress={onClose}
            style={({ pressed }) => [styles.headerBtn, pressed && styles.pressed]}
          >
            <Icon name="close" size={22} color={palette.text} />
          </Pressable>
          <View style={styles.headerMeta}>
            <Text ref={titleRef} accessibilityRole="header" numberOfLines={1} style={[styles.modalTitle, { color: palette.text }]}>
              {item.name}
            </Text>
            <Text numberOfLines={1} maxFontSizeMultiplier={FONT_SCALE_CAPSULE} style={[styles.modalSub, { color: palette.textMuted }]}>
              {sizeText(item.bytes, lang)}
              {item.width && item.height ? ` · ${item.width}×${item.height}` : ""}
            </Text>
          </View>
          <Pressable
            accessibilityRole="button"
            accessibilityLabel={t("attachRemove", { name: item.name })}
            onPress={() => {
              hapticTap();
              onRemove(item.id);
              onClose();
            }}
            style={({ pressed }) => [styles.headerBtn, pressed && styles.pressed]}
          >
            <Icon name="trash" size={20} color={palette.danger} />
          </Pressable>
        </View>
        <View style={styles.modalBody}>
          {item.kind === "image" ? (
            <Image source={{ uri: item.uri }} style={styles.fullImage} resizeMode="contain" />
          ) : (
            <View style={[styles.filePreviewCard, { backgroundColor: palette.surface, borderColor: palette.border }]}>
              <Icon name="file" size={44} color={palette.textMuted} />
              <Text style={[styles.filePreviewName, { color: palette.text }]}>{item.name}</Text>
              <Text style={[styles.filePreviewMeta, { color: palette.textMuted }]}>{sizeText(item.bytes, lang)}</Text>
              <Pressable
                accessibilityRole="button"
                accessibilityLabel={t("attachOpenPreview")}
                onPress={() => void previewFile(item.uri).catch(() => undefined)}
                style={({ pressed }) => [styles.previewAction, { backgroundColor: palette.ink, opacity: pressed ? 0.8 : 1 }]}
              >
                <Text maxFontSizeMultiplier={FONT_SCALE_CONTROL} style={[styles.previewActionText, { color: palette.onInk }]}>
                  {t("attachOpenPreview")}
                </Text>
              </Pressable>
            </View>
          )}
        </View>
      </View>
    </Modal>
  );
}

const styles = StyleSheet.create({
  strip: { flexDirection: "row", alignItems: "center", gap: 10, paddingTop: 10, paddingBottom: 4, paddingLeft: 2, paddingRight: 10 },
  card: { position: "relative", borderRadius: 14, borderWidth: StyleSheet.hairlineWidth, overflow: "visible" },
  previewArea: { borderRadius: 13, overflow: "hidden", minWidth: 68, minHeight: 68 },
  thumb: { width: 68, height: 68, borderRadius: 13 },
  fileBox: { width: 120, height: 68, borderRadius: 13, paddingHorizontal: 8, paddingVertical: 6, justifyContent: "space-between" },
  fileName: { fontSize: 11.5, fontWeight: "600", lineHeight: 14 },
  fileSize: { fontSize: 10.5 },
  removeBtn: { position: "absolute", top: -16, right: -16, width: 44, height: 44, alignItems: "center", justifyContent: "center" },
  removeBadge: { width: 24, height: 24, borderRadius: 12, alignItems: "center", justifyContent: "center" },
  pressed: { opacity: 0.72 },
  modalRoot: { flex: 1 },
  modalHeader: { flexDirection: "row", alignItems: "center", gap: 10, paddingHorizontal: 12, paddingBottom: 10, borderBottomWidth: StyleSheet.hairlineWidth },
  headerBtn: { minWidth: 44, minHeight: 44, alignItems: "center", justifyContent: "center" },
  headerMeta: { flex: 1, minWidth: 0 },
  modalTitle: { fontSize: 15, fontWeight: "600" },
  modalSub: { fontSize: 12, marginTop: 2 },
  modalBody: { flex: 1, alignItems: "center", justifyContent: "center", padding: 16 },
  fullImage: { width: "100%", height: "100%" },
  filePreviewCard: { width: "100%", maxWidth: 320, borderRadius: 18, borderWidth: StyleSheet.hairlineWidth, padding: 24, alignItems: "center", gap: 10 },
  filePreviewName: { fontSize: 16, fontWeight: "600", textAlign: "center" },
  filePreviewMeta: { fontSize: 13 },
  previewAction: { marginTop: 8, minHeight: 44, minWidth: 120, borderRadius: 22, paddingHorizontal: 20, alignItems: "center", justifyContent: "center" },
  previewActionText: { fontSize: 14, fontWeight: "600" },
});
