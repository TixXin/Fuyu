import { useMemo, useState } from "react";
import { FlatList, Modal, Platform, Pressable, ScrollView, StyleSheet, Text, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { useText } from "../../i18n/useText.ts";
import { useTheme } from "../../theme/useTheme.ts";
import { FONT_SCALE_CONTROL, FONT_SCALE_TITLE } from "../fontScale.ts";
import { Icon } from "../Icon.tsx";
import { SHEET_MAX_WIDTH } from "../layout.ts";
import { useFocusTarget, useModalFocus, type FocusTargetRef } from "../useModalFocus.ts";
import { useReducedMotion } from "../useReducedMotion.ts";
import { DiffLines } from "./DiffLines.tsx";
import { diffBlocks } from "./diffView.ts";
import { shownPath } from "./editsPath.ts";
import type { Block } from "./MessageView.tsx";
import { expandFileChange, type FileChange } from "./turnEdits.ts";

const MONO = Platform.select({ ios: "Menlo", default: "monospace" });

function Nums({ added, removed }: { added: number; removed: number }) {
  const palette = useTheme();
  return (
    <Text style={styles.nums}>
      <Text style={{ color: palette.success }}>{`+${added}`}</Text>
      <Text style={{ color: palette.danger }}>{` −${removed}`}</Text>
    </Text>
  );
}

function Bar({ added, removed }: { added: number; removed: number }) {
  const palette = useTheme();
  return (
    <View style={styles.bar}>
      {diffBlocks(added, removed).map((sign, index) => (
        <View key={index} style={[styles.slot, { backgroundColor: sign === "+" ? palette.success : sign === "-" ? palette.danger : palette.fill }]} />
      ))}
    </View>
  );
}

function shortPath(path: string): string {
  const parts = path.split(/[\\/]/).filter(Boolean);
  return parts.length > 3 ? `…/${parts.slice(-3).join("/")}` : parts.join("/") || path;
}

function FileSection({ steps, file }: { steps: readonly Block[]; file: FileChange }) {
  const palette = useTheme();
  const t = useText();
  const edits = useMemo(() => expandFileChange(steps, file), [steps, file]);
  return (
    <View style={[styles.file, { backgroundColor: palette.surface, borderColor: palette.border }]}>
      <View style={styles.fileHead}>
        <Text selectable style={[styles.path, { color: palette.text }]}>
          {shownPath(file.path, file.tag)}
        </Text>
        <Nums added={file.added} removed={file.removed} />
      </View>
      {edits.map((edit) =>
        edit.lines.length > 0 ? (
          <ScrollView key={edit.id} horizontal nestedScrollEnabled style={[styles.diff, { backgroundColor: palette.group }]} contentContainerStyle={styles.diffInner}>
            <DiffLines lines={edit.lines} />
          </ScrollView>
        ) : null,
      )}
      {edits.some((edit) => edit.hidden > 0) ? (
        <Text style={[styles.hidden, { color: palette.textMuted }]}>{t("editsHiddenLines", { count: edits.reduce((sum, edit) => sum + edit.hidden, 0) })}</Text>
      ) : null}
    </View>
  );
}

function ChangesSheet({ files, steps, onClose, returnFocusRef }: { files: FileChange[]; steps: readonly Block[]; onClose: () => void; returnFocusRef?: FocusTargetRef }) {
  const palette = useTheme();
  const t = useText();
  const insets = useSafeAreaInsets();
  const reduced = useReducedMotion();
  const titleRef = useModalFocus(true, returnFocusRef);
  return (
    <Modal visible animationType={reduced ? "none" : "slide"} presentationStyle="pageSheet" onRequestClose={onClose}>
      <View accessibilityViewIsModal style={[styles.sheet, { backgroundColor: palette.background, paddingBottom: insets.bottom }]}>
        <View style={styles.sheetColumn}>
          <View style={[styles.sheetHead, { borderBottomColor: palette.border }]}>
            <Text ref={titleRef} accessibilityRole="header" maxFontSizeMultiplier={FONT_SCALE_TITLE} style={[styles.sheetTitle, { color: palette.text }]}>
              {t("changesTitle", { n: files.length })}
            </Text>
            <Pressable accessibilityRole="button" accessibilityLabel={t("sessionRunDone")} onPress={onClose} style={styles.closeBtn}>
              <Icon name="close" size={22} color={palette.text} />
            </Pressable>
          </View>
          <FlatList
            data={files}
            keyExtractor={(file) => file.id}
            renderItem={({ item }) => <FileSection steps={steps} file={item} />}
            initialNumToRender={3}
            maxToRenderPerBatch={3}
            windowSize={5}
            contentContainerStyle={styles.sheetBody}
            ListFooterComponent={<Text style={[styles.foot, { color: palette.subtle }]}>{t("changesNote")}</Text>}
          />
        </View>
      </View>
    </Modal>
  );
}

export function ChangesCard({ files, steps }: { files: FileChange[]; steps: readonly Block[] }) {
  const palette = useTheme();
  const t = useText();
  const [open, setOpen] = useState(false);
  const triggerRef = useFocusTarget();
  const added = files.reduce((sum, file) => sum + file.added, 0);
  const removed = files.reduce((sum, file) => sum + file.removed, 0);
  return (
    <View style={styles.row}>
      <View style={[styles.card, { backgroundColor: palette.surface, borderColor: palette.border }]}>
        <View style={styles.head}>
          <Icon name="file" size={15} color={palette.textMuted} />
          <Text style={[styles.title, { color: palette.text }]}>{t("changesTitle", { n: files.length })}</Text>
          <Nums added={added} removed={removed} />
        </View>
        {files.map((file) => (
          <View key={file.id} style={styles.line}>
            <Text numberOfLines={1} ellipsizeMode="head" style={[styles.linePath, { color: palette.textMuted }]}>
              {shownPath(shortPath(file.path), file.tag)}
            </Text>
            <Nums added={file.added} removed={file.removed} />
            <Bar added={file.added} removed={file.removed} />
          </View>
        ))}
        <Pressable
          ref={triggerRef}
          accessibilityRole="button"
          accessibilityLabel={`${t("changesTitle", { n: files.length })}，${t("changesSeeAll")}`}
          onPress={() => setOpen(true)}
          style={[styles.all, { backgroundColor: palette.fill }]}
        >
          <Text maxFontSizeMultiplier={FONT_SCALE_CONTROL} style={[styles.allText, { color: palette.text }]}>{t("changesSeeAll")}</Text>
        </Pressable>
      </View>
      {open ? <ChangesSheet files={files} steps={steps} onClose={() => setOpen(false)} returnFocusRef={triggerRef} /> : null}
    </View>
  );
}

const styles = StyleSheet.create({
  row: { paddingHorizontal: 14, paddingVertical: 4 },
  card: { borderRadius: 16, borderWidth: StyleSheet.hairlineWidth, padding: 12, gap: 8 },
  head: { flexDirection: "row", alignItems: "center", gap: 8 },
  title: { flex: 1, fontSize: 14, fontWeight: "700" },
  nums: { fontFamily: MONO, fontSize: 12, fontWeight: "700" },
  line: { flexDirection: "row", alignItems: "center", gap: 8 },
  linePath: { flex: 1, minWidth: 0, fontFamily: MONO, fontSize: 12 },
  bar: { flexDirection: "row", gap: 2 },
  slot: { width: 7, height: 7, borderRadius: 1.5 },
  all: { minHeight: 44, paddingVertical: 10, paddingHorizontal: 14, borderRadius: 22, alignItems: "center", justifyContent: "center", marginTop: 2 },
  allText: { fontSize: 14, fontWeight: "600", textAlign: "center" },
  sheet: { flex: 1 },
  sheetColumn: { flex: 1, width: "100%", maxWidth: SHEET_MAX_WIDTH, alignSelf: "center" },
  sheetHead: { flexDirection: "row", alignItems: "center", justifyContent: "space-between", gap: 10, paddingHorizontal: 18, paddingVertical: 12, borderBottomWidth: StyleSheet.hairlineWidth },
  sheetTitle: { flex: 1, fontSize: 18, fontWeight: "800" },
  closeBtn: { minWidth: 44, minHeight: 44, alignItems: "center", justifyContent: "center" },
  sheetBody: { padding: 14, gap: 12 },
  file: { borderRadius: 14, borderWidth: StyleSheet.hairlineWidth, padding: 12, gap: 8 },
  fileHead: { flexDirection: "row", alignItems: "flex-start", gap: 10 },
  path: { flex: 1, fontFamily: MONO, fontSize: 12.5, fontWeight: "600" },
  diff: { borderRadius: 8 },
  diffInner: { padding: 8 },
  hidden: { fontSize: 12, lineHeight: 17 },
  foot: { fontSize: 12, lineHeight: 17, textAlign: "center", paddingVertical: 8 },
});
