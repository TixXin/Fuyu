import * as Clipboard from "expo-clipboard";
import { useEffect, useMemo, useState } from "react";
import { ActivityIndicator, FlatList, Modal, Platform, Pressable, StyleSheet, Text, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { useText } from "../../i18n/useText.ts";
import { useTheme } from "../../theme/useTheme.ts";
import { FONT_SCALE_CAPSULE, FONT_SCALE_CONTROL, FONT_SCALE_TITLE } from "../fontScale.ts";
import { Icon } from "../Icon.tsx";
import { SHEET_MAX_WIDTH } from "../layout.ts";
import { useModalFocus, type FocusTargetRef } from "../useModalFocus.ts";
import { useReducedMotion } from "../useReducedMotion.ts";
import { canExpandOnWifi, chunkOutput, type OutputChunk, type ToolOutputLink, type ToolOutputLoaded } from "./toolOutput.ts";

const MONO = Platform.select({ ios: "Menlo", default: "monospace" });
const COPIED_MS = 1500;

type Props = {
  title: string;
  failed: boolean;
  data: ToolOutputLoaded;
  currentLink: ToolOutputLink;
  refetching: boolean;
  onRefetch?: () => void;
  onClose: () => void;
  returnFocusRef?: FocusTargetRef;
};

export function ToolOutputModal({ title, failed, data, currentLink, refetching, onRefetch, onClose, returnFocusRef }: Props) {
  const palette = useTheme();
  const t = useText();
  const insets = useSafeAreaInsets();
  const reduced = useReducedMotion();
  const titleRef = useModalFocus(true, returnFocusRef);
  const [copied, setCopied] = useState(false);
  const chunks = useMemo(() => chunkOutput(data.output), [data.output]);
  const showWifiRefetch = Boolean(onRefetch) && canExpandOnWifi(data, currentLink);
  const sizeLabel =
    data.truncated && data.totalKb > data.shownKb
      ? t("toolOutputSizeOf", { shown: data.shownKb, total: data.totalKb })
      : t("toolOutputSize", { kb: data.shownKb });

  useEffect(() => {
    if (!copied) return undefined;
    const timer = setTimeout(() => setCopied(false), COPIED_MS);
    return () => clearTimeout(timer);
  }, [copied]);

  const copyAll = async () => {
    await Clipboard.setStringAsync(data.output);
    setCopied(true);
  };

  const renderChunk = ({ item }: { item: OutputChunk }) => (
    <Text selectable style={[styles.chunk, { color: failed ? palette.danger : palette.text }]}>
      {item.text}
    </Text>
  );

  return (
    <Modal visible animationType={reduced ? "none" : "slide"} presentationStyle="pageSheet" onRequestClose={onClose}>
      <View accessibilityViewIsModal style={[styles.sheet, { backgroundColor: palette.background, paddingBottom: insets.bottom }]}>
        <View style={styles.column}>
          <View style={[styles.head, { borderBottomColor: palette.border }]}>
            <View style={styles.headText}>
              <Text ref={titleRef} accessibilityRole="header" numberOfLines={1} maxFontSizeMultiplier={FONT_SCALE_TITLE} style={[styles.title, { color: palette.text }]}>
                {title || t("toolOutputSheetTitle")}
              </Text>
              <Text numberOfLines={1} maxFontSizeMultiplier={FONT_SCALE_CAPSULE} style={[styles.sub, { color: palette.textMuted }]}>
                {sizeLabel}
              </Text>
            </View>
            <Pressable
              accessibilityRole="button"
              accessibilityLabel={t("toolOutputCopyAll")}
              onPress={() => void copyAll()}
              style={[styles.copyBtn, { backgroundColor: palette.fill }]}
            >
              <Icon name={copied ? "check" : "copy"} size={14} color={palette.text} />
              <Text maxFontSizeMultiplier={FONT_SCALE_CONTROL} style={[styles.copyText, { color: palette.text }]}>{copied ? t("mdCopied") : t("mdCopy")}</Text>
            </Pressable>
            <Pressable accessibilityRole="button" accessibilityLabel={t("sessionRunDone")} onPress={onClose} style={styles.closeBtn}>
              <Icon name="close" size={22} color={palette.text} />
            </Pressable>
          </View>
          {data.notice ? (
            <View style={[styles.banner, { backgroundColor: palette.group, borderBottomColor: palette.border }]}>
              <Text style={[styles.bannerText, { color: palette.textMuted }]}>
                {t(data.notice.kind === "relayCapped" ? "toolOutputRelayCut" : "toolOutputDirectCut", { kb: data.notice.kb })}
              </Text>
              {showWifiRefetch ? (
                <Pressable accessibilityRole="button" accessibilityLabel={t("toolOutputRefetch")} disabled={refetching} onPress={onRefetch} style={[styles.refetchBtn, { backgroundColor: palette.fill }]}>
                  {refetching ? (
                    <ActivityIndicator size="small" color={palette.text} />
                  ) : (
                    <Text maxFontSizeMultiplier={FONT_SCALE_CONTROL} style={[styles.refetchText, { color: palette.text }]}>{t("toolOutputRefetch")}</Text>
                  )}
                </Pressable>
              ) : null}
            </View>
          ) : null}
          <FlatList
            data={chunks}
            keyExtractor={(item) => String(item.index)}
            renderItem={renderChunk}
            contentContainerStyle={styles.body}
            initialNumToRender={12}
            maxToRenderPerBatch={10}
            windowSize={7}
            removeClippedSubviews
            ListEmptyComponent={<Text style={[styles.empty, { color: palette.textMuted }]}>{t("sessionNoOutput")}</Text>}
          />
        </View>
      </View>
    </Modal>
  );
}

const styles = StyleSheet.create({
  sheet: { flex: 1 },
  column: { flex: 1, width: "100%", maxWidth: SHEET_MAX_WIDTH, alignSelf: "center" },
  head: { flexDirection: "row", alignItems: "center", gap: 10, paddingHorizontal: 16, paddingVertical: 12, borderBottomWidth: StyleSheet.hairlineWidth },
  headText: { flex: 1, minWidth: 0 },
  title: { fontSize: 16, fontWeight: "800" },
  sub: { fontSize: 12, marginTop: 2 },
  copyBtn: { flexDirection: "row", alignItems: "center", gap: 6, minHeight: 44, paddingHorizontal: 14, borderRadius: 22 },
  copyText: { fontSize: 13, fontWeight: "600" },
  closeBtn: { width: 44, height: 44, alignItems: "center", justifyContent: "center" },
  banner: { flexDirection: "row", flexWrap: "wrap", alignItems: "center", gap: 10, paddingHorizontal: 16, paddingVertical: 10, borderBottomWidth: StyleSheet.hairlineWidth },
  bannerText: { flex: 1, minWidth: 160, fontSize: 12.5, lineHeight: 18 },
  refetchBtn: { minHeight: 44, paddingHorizontal: 14, borderRadius: 22, alignItems: "center", justifyContent: "center" },
  refetchText: { fontSize: 12.5, fontWeight: "700" },
  body: { padding: 14, gap: 0 },
  chunk: { fontFamily: MONO, fontSize: 12, lineHeight: 17.5 },
  empty: { fontSize: 14, textAlign: "center", padding: 32 },
});
