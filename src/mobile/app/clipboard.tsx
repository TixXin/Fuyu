import * as Clipboard from "expo-clipboard";
import { router } from "expo-router";
import { useEffect, useMemo, useState } from "react";
import { Alert, FlatList, KeyboardAvoidingView, Platform, Pressable, RefreshControl, StyleSheet, Text, TextInput, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { clipErrorKey, shownEntries, type ClipEntry, type ClipFilter } from "../src/core/clipboardSurface.ts";
import { errorCode } from "../src/core/connection.ts";
import { shareFile } from "../src/core/phoneFiles.ts";
import { useConnection } from "../src/core/useConnection.ts";
import { useText } from "../src/i18n/useText.ts";
import { useTheme } from "../src/theme/useTheme.ts";
import { ClipRow, HiddenRow } from "../src/ui/clipboard/ClipRow.tsx";
import { OriginalBar } from "../src/ui/clipboard/OriginalBar.tsx";
import { SendBar } from "../src/ui/clipboard/SendBar.tsx";
import { useClipboard } from "../src/ui/clipboard/useClipboard.ts";
import { originalBase64, useOriginal } from "../src/ui/clipboard/useOriginal.ts";
import { EmptyState } from "../src/ui/EmptyState.tsx";
import { Icon } from "../src/ui/Icon.tsx";
import { Screen } from "../src/ui/Screen.tsx";

const FILTERS: { id: ClipFilter; key: "clipAll" | "clipText" | "clipLinks" | "clipImages" }[] = [
  { id: "all", key: "clipAll" },
  { id: "text", key: "clipText" },
  { id: "links", key: "clipLinks" },
  { id: "images", key: "clipImages" },
];

export default function ClipboardScreen() {
  const t = useText();
  const palette = useTheme();
  const insets = useSafeAreaInsets();
  const online = useConnection().state === "online";
  const clip = useClipboard(true);
  const original = useOriginal();
  const [filter, setFilter] = useState<ClipFilter>("all");
  const [query, setQuery] = useState("");
  const [notice, setNotice] = useState<string | null>(null);
  const shown = useMemo(() => shownEntries(clip.items ?? [], filter, query), [clip.items, filter, query]);

  useEffect(() => {
    if (!notice) return undefined;
    const timer = setTimeout(() => setNotice(null), 2200);
    return () => clearTimeout(timer);
  }, [notice]);

  const failed = (failure: unknown) => {
    const code = errorCode(failure);
    if (code !== "CANCELLED") Alert.alert(t("clipFailedTitle"), t(clipErrorKey(code)));
  };

  const copyHere = async (entry: ClipEntry) => {
    try {
      if (entry.kind === "image") {
        await Clipboard.setImageAsync(await originalBase64(await original.fetchOriginal(entry.id)));
      } else {
        await Clipboard.setStringAsync(entry.text);
      }
      setNotice(entry.truncated ? t("clipCopiedPart") : t("clipCopiedHere"));
    } catch (failure) {
      failed(failure);
    }
  };

  const shareImage = async (entry: ClipEntry) => {
    try {
      const fetched = await original.fetchOriginal(entry.id);
      await shareFile(fetched.uri, fetched.name);
    } catch (failure) {
      failed(failure);
    }
  };

  const send = async (how: "copy" | "paste", text: string) => {
    try {
      await clip.call(how === "copy" ? "copyText" : "pasteText", { text });
      setNotice(how === "copy" ? t("clipSentCopy") : t("clipSentPaste"));
      return true;
    } catch (failure) {
      failed(failure);
      return false;
    }
  };

  const back = () => (router.canGoBack() ? router.back() : router.replace("/"));
  const off = !clip.checked ? null : clip.allowed === null ? t("clipOld") : !clip.allowed.read ? t("clipOffBody") : null;

  return (
    <KeyboardAvoidingView style={styles.fill} behavior={Platform.OS === "ios" ? "padding" : undefined}>
      <Screen title={t("clipTitle")} onBack={back}>
        {!online && clip.items === null ? (
          <EmptyState message={t("pairedOfflineBody")} />
        ) : off ? (
          <View style={[styles.off, { backgroundColor: palette.surface, borderColor: palette.border }]}>
            <Icon name="lock" size={22} color={palette.textMuted} />
            <Text style={[styles.offTitle, { color: palette.text }]}>{t("clipOffTitle")}</Text>
            <Text style={[styles.offBody, { color: palette.textMuted }]}>{off}</Text>
          </View>
        ) : (
          <>
            <View style={[styles.search, { backgroundColor: palette.surface, borderColor: palette.border }]}>
              <Icon name="search" size={18} color={palette.subtle} />
              <TextInput value={query} onChangeText={setQuery} placeholder={t("clipSearch")} placeholderTextColor={palette.subtle} returnKeyType="search" style={[styles.searchInput, { color: palette.text }]} />
            </View>
            <View style={styles.chips}>
              {FILTERS.map((item) => {
                const on = item.id === filter;
                return (
                  <Pressable key={item.id} accessibilityRole="button" accessibilityState={{ selected: on }} onPress={() => setFilter(item.id)} style={[styles.chip, { backgroundColor: on ? palette.ink : palette.surface, borderColor: on ? palette.ink : palette.border }]}>
                    <Text style={[styles.chipText, { color: on ? palette.onInk : palette.text }]}>{t(item.key)}</Text>
                  </Pressable>
                );
              })}
            </View>
            <FlatList
              data={shown}
              keyExtractor={(item) => item.id}
              keyboardShouldPersistTaps="handled"
              contentContainerStyle={shown.length || clip.hidden ? styles.list : styles.grow}
              refreshControl={<RefreshControl refreshing={clip.refreshing} onRefresh={clip.reload} tintColor={palette.textMuted} />}
              renderItem={({ item }) => <ClipRow entry={item} palette={palette} onPress={() => void copyHere(item)} onLongPress={() => void shareImage(item)} />}
              ListEmptyComponent={clip.items ? <EmptyState message={query || filter !== "all" ? t("clipNoMatch") : t("clipEmpty")} /> : clip.error ? <EmptyState message={t(clipErrorKey(clip.error))} /> : undefined}
              ListFooterComponent={clip.hidden && filter === "all" && !query ? <HiddenRow count={clip.hidden} palette={palette} /> : undefined}
            />
          </>
        )}
        {notice ? (
          <View pointerEvents="none" style={[styles.notice, { backgroundColor: palette.ink }]}>
            <Icon name="check" size={16} color={palette.onInk} />
            <Text style={[styles.noticeText, { color: palette.onInk }]}>{notice}</Text>
          </View>
        ) : null}
        {original.job ? <OriginalBar job={original.job} palette={palette} bottom={insets.bottom} onCancel={original.cancel} /> : null}
        {clip.allowed?.read ? <SendBar allowed={clip.allowed} online={online} palette={palette} bottom={insets.bottom} onSend={send} /> : null}
      </Screen>
    </KeyboardAvoidingView>
  );
}

const styles = StyleSheet.create({
  fill: { flex: 1 },
  grow: { flexGrow: 1 },
  search: { flexDirection: "row", alignItems: "center", gap: 8, marginHorizontal: 16, marginTop: 4, paddingHorizontal: 14, borderRadius: 22, borderWidth: StyleSheet.hairlineWidth },
  searchInput: { flex: 1, height: 44, fontSize: 15 },
  chips: { flexDirection: "row", flexWrap: "wrap", gap: 8, paddingHorizontal: 16, paddingVertical: 10 },
  chip: { height: 32, paddingHorizontal: 14, borderRadius: 16, borderWidth: StyleSheet.hairlineWidth, alignItems: "center", justifyContent: "center" },
  chipText: { fontSize: 13, fontWeight: "600" },
  list: { paddingHorizontal: 16, paddingBottom: 24, gap: 8 },
  off: { margin: 16, padding: 18, borderRadius: 20, borderWidth: StyleSheet.hairlineWidth, gap: 8 },
  offTitle: { fontSize: 17, fontWeight: "700" },
  offBody: { fontSize: 14, lineHeight: 20 },
  notice: { position: "absolute", alignSelf: "center", bottom: 150, flexDirection: "row", alignItems: "center", gap: 8, paddingHorizontal: 16, height: 40, borderRadius: 20 },
  noticeText: { fontSize: 14, fontWeight: "600" },
});
