import { useEffect, useRef } from "react";
import { Keyboard, Linking, Modal, Platform, Pressable, StyleSheet, Text, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { useText } from "../../i18n/useText.ts";
import { useTheme } from "../../theme/useTheme.ts";
import { FONT_SCALE_CONTROL } from "../fontScale.ts";
import { hapticTap } from "../haptics.ts";
import { Icon, type IconName } from "../Icon.tsx";
import { useModalFocus } from "../useModalFocus.ts";
import { useReducedMotion } from "../useReducedMotion.ts";
import { createModalHandoff } from "./modalHandoff.ts";

export type AttachmentSourceChoice = "album" | "camera" | "file";
export type AttachmentPermissionKind = "photo" | "camera";

type SheetProps = {
  open: boolean;
  onClose: () => void;
  onSelect: (choice: AttachmentSourceChoice) => void;
};

export function AttachmentPickerSheet({ open, onClose, onSelect }: SheetProps) {
  const palette = useTheme();
  const t = useText();
  const insets = useSafeAreaInsets();
  const reducedMotion = useReducedMotion();
  const titleRef = useModalFocus(open);
  const onSelectRef = useRef(onSelect);
  onSelectRef.current = onSelect;
  const handoffRef = useRef<ReturnType<typeof createModalHandoff<AttachmentSourceChoice>> | null>(null);
  handoffRef.current ??= createModalHandoff<AttachmentSourceChoice>({
    platform: Platform.OS,
    onRun: (choice) => onSelectRef.current(choice),
  });

  useEffect(() => {
    if (open) handoffRef.current?.cancel();
  }, [open]);

  useEffect(() => () => handoffRef.current?.cancel(), []);

  const options: { key: AttachmentSourceChoice; icon: IconName; label: string }[] = [
    { key: "album", icon: "image", label: t("attachAlbum") },
    { key: "camera", icon: "camera", label: t("attachCamera") },
    { key: "file", icon: "file", label: t("attachFile") },
  ];

  return (
    <Modal
      visible={open}
      transparent
      animationType={reducedMotion ? "none" : "fade"}
      onRequestClose={onClose}
      onDismiss={() => handoffRef.current?.onDismiss()}
    >
      <View style={styles.backdrop}>
        <Pressable accessibilityRole="button" accessibilityLabel={t("cancel")} style={StyleSheet.absoluteFill} onPress={onClose} />
        <View
          accessibilityViewIsModal
          style={[styles.sheet, { backgroundColor: palette.surface, borderColor: palette.border, paddingBottom: Math.max(insets.bottom, 16) }]}
        >
          <Text ref={titleRef} accessibilityRole="header" style={[styles.title, { color: palette.textMuted }]}>{t("attachTitle")}</Text>
          {options.map((opt) => (
            <Pressable
              key={opt.key}
              accessibilityRole="button"
              accessibilityLabel={opt.label}
              onPress={() => {
                hapticTap();
                Keyboard.dismiss();
                handoffRef.current?.queue(opt.key);
                onClose();
              }}
              style={({ pressed }) => [styles.row, { borderBottomColor: palette.border, opacity: pressed ? 0.72 : 1 }]}
            >
              <Icon name={opt.icon} size={20} color={palette.text} />
              <Text maxFontSizeMultiplier={FONT_SCALE_CONTROL} style={[styles.rowText, { color: palette.text }]}>
                {opt.label}
              </Text>
            </Pressable>
          ))}
          <Pressable
            accessibilityRole="button"
            accessibilityLabel={t("cancel")}
            onPress={onClose}
            style={({ pressed }) => [styles.cancelBtn, { backgroundColor: palette.fill, opacity: pressed ? 0.75 : 1 }]}
          >
            <Text maxFontSizeMultiplier={FONT_SCALE_CONTROL} style={[styles.cancelText, { color: palette.text }]}>
              {t("cancel")}
            </Text>
          </Pressable>
        </View>
      </View>
    </Modal>
  );
}

type PermissionProps = {
  kind: AttachmentPermissionKind | null;
  onClose: () => void;
  onOpenSettingsFailed?: (kind: AttachmentPermissionKind) => void;
};

export function AttachmentPermissionModal({ kind, onClose, onOpenSettingsFailed }: PermissionProps) {
  const palette = useTheme();
  const t = useText();
  const reducedMotion = useReducedMotion();
  const titleRef = useModalFocus(Boolean(kind));
  if (!kind) return null;

  const title = kind === "photo" ? t("attachPhotoDeniedTitle") : t("attachCameraDeniedTitle");
  const body = kind === "photo" ? t("attachPhotoDeniedBody") : t("attachCameraDeniedBody");

  return (
    <Modal visible transparent animationType={reducedMotion ? "none" : "fade"} onRequestClose={onClose}>
      <View style={styles.centerBackdrop}>
        <Pressable accessibilityRole="button" accessibilityLabel={t("attachClose")} style={StyleSheet.absoluteFill} onPress={onClose} />
        <View accessibilityViewIsModal style={[styles.dialog, { backgroundColor: palette.surface, borderColor: palette.border }]}>
          <Text ref={titleRef} accessibilityRole="header" style={[styles.dialogTitle, { color: palette.text }]}>{title}</Text>
          <Text style={[styles.dialogBody, { color: palette.textMuted }]}>{body}</Text>
          <View style={styles.dialogActions}>
            <Pressable
              accessibilityRole="button"
              accessibilityLabel={t("cancel")}
              onPress={onClose}
              style={({ pressed }) => [styles.dialogBtn, { backgroundColor: palette.fill, opacity: pressed ? 0.75 : 1 }]}
            >
              <Text maxFontSizeMultiplier={FONT_SCALE_CONTROL} style={[styles.dialogBtnText, { color: palette.text }]}>
                {t("cancel")}
              </Text>
            </Pressable>
            <Pressable
              accessibilityRole="button"
              accessibilityLabel={t("attachOpenSettings")}
              onPress={() => {
                hapticTap();
                const currentKind = kind;
                onClose();
                void Linking.openSettings().catch(() => onOpenSettingsFailed?.(currentKind));
              }}
              style={({ pressed }) => [styles.dialogBtn, { backgroundColor: palette.ink, opacity: pressed ? 0.75 : 1 }]}
            >
              <Text maxFontSizeMultiplier={FONT_SCALE_CONTROL} style={[styles.dialogBtnText, { color: palette.onInk }]}>
                {t("attachOpenSettings")}
              </Text>
            </Pressable>
          </View>
        </View>
      </View>
    </Modal>
  );
}

const styles = StyleSheet.create({
  backdrop: { flex: 1, justifyContent: "flex-end", backgroundColor: "rgba(0,0,0,0.4)" },
  sheet: { borderTopLeftRadius: 20, borderTopRightRadius: 20, borderTopWidth: StyleSheet.hairlineWidth, paddingTop: 14, paddingHorizontal: 16, gap: 4 },
  title: { fontSize: 13, fontWeight: "600", paddingHorizontal: 4, paddingBottom: 6 },
  row: { flexDirection: "row", alignItems: "center", gap: 12, minHeight: 50, paddingHorizontal: 4, borderBottomWidth: StyleSheet.hairlineWidth },
  rowText: { fontSize: 16, fontWeight: "500" },
  cancelBtn: { marginTop: 10, minHeight: 46, borderRadius: 14, alignItems: "center", justifyContent: "center" },
  cancelText: { fontSize: 15, fontWeight: "600" },
  centerBackdrop: { flex: 1, justifyContent: "center", alignItems: "center", padding: 24, backgroundColor: "rgba(0,0,0,0.4)" },
  dialog: { width: "100%", maxWidth: 340, borderRadius: 18, borderWidth: StyleSheet.hairlineWidth, padding: 20, gap: 10 },
  dialogTitle: { fontSize: 17, fontWeight: "700" },
  dialogBody: { fontSize: 14, lineHeight: 20 },
  dialogActions: { flexDirection: "row", flexWrap: "wrap", justifyContent: "flex-end", gap: 10, marginTop: 8 },
  dialogBtn: { minHeight: 44, minWidth: 84, borderRadius: 22, paddingHorizontal: 16, alignItems: "center", justifyContent: "center" },
  dialogBtnText: { fontSize: 14, fontWeight: "600" },
});
