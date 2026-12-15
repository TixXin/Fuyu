import * as Clipboard from "expo-clipboard";
import { useEffect, useMemo, useState } from "react";
import { Alert, FlatList, KeyboardAvoidingView, Platform, Pressable, RefreshControl, StyleSheet, Text, TextInput, View } from "react-native";
import { clipErrorKey, shownEntries, type ClipEntry, type ClipFilter } from "../../src/core/clipboardSurface.ts";
import { errorCode } from "../../src/core/connection.ts";
import { shareFile } from "../../src/core/phoneFiles.ts";
import { linkKey, useConnection } from "../../src/core/useConnection.ts";
import { useText } from "../../src/i18n/useText.ts";
import { useTheme } from "../../src/theme/useTheme.ts";
import { ClipRow, HiddenRow } from "../../src/ui/clipboard/ClipRow.tsx";
import { OriginalBar } from "../../src/ui/clipboard/OriginalBar.tsx";
import { SendBar } from "../../src/ui/clipboard/SendBar.tsx";
import { useClipboard } from "../../src/ui/clipboard/useClipboard.ts";
import { originalBase64, useOriginal } from "../../src/ui/clipboard/useOriginal.ts";
import { ComputerSwitcher } from "../../src/ui/computer/ComputerSwitcher.tsx";
import { FONT_SCALE_CAPSULE, FONT_SCALE_CONTROL } from "../../src/ui/fontScale.ts";
import { Icon } from "../../src/ui/Icon.tsx";
import { Screen } from "../../src/ui/Screen.tsx";
import { ScreenState, useAboutMethods, useLoadTimeout } from "../../src/ui/settings/ScreenState.tsx";
import { resolveScreenState } from "../../src/ui/settings/screenState.ts";

const FILTERS: { id: ClipFilter; key: "clipAll" | "clipText" | "clipLinks" | "clipImages" }[] = [
  { id: "all", key: "clipAll" },
  { id: "text", key: "clipText" },
  { id: "links", key: "clipLinks" },
  { id: "images", key: "clipImages" },
];

export default function ClipboardScreen() {
  const t = useText();
  const palette = useTheme();
  const snap = useConnection();
  const online = snap.state === "online";
  const connecting = snap.state === "connecting";
  const aboutMethods = useAboutMethods(online);
  const clip = useClipboard(true);
  const original = useOriginal();
  const [filter, setFilter] = useState<ClipFilter>("all");
  const [query, setQuery] = useState("");
  const [notice, setNotice] = useState<string | null>(null);
  const [retryTick, setRetryTick] = useState(0);
  const shown = useMemo(() => shownEntries(clip.items ?? [], filter, query), [clip.items, filter, query]);
  const timedOut = useLoadTimeout(online && !clip.checked && clip.items === null && !clip.error, `${snap.focusId ?? ""}:${retryTick}`);
  const linkLabel = online ? t(linkKey(snap.link)) : connecting ? t("homeConnecting") : t("pairedOffline");

  const state = resolveScreenState({
    online,
    hasData: clip.items !== null,
    isEmpty: clip.items !== null && shown.length === 0,
    error: clip.error,
    timedOut,
    oldDesktop: clip.checked && clip.allowed === null,
    allowed: clip.checked && clip.allowed !== null ? clip.allowed.read : undefined,
    requiredMethod: "surfaces.list",
    aboutMethods,
  });

  useEffect(() => {
    if (!notice) return undefined;
    const timer = setTimeout(() => setNotice(null), 2200);
    return () => clearTimeout(timer);
  }, [notice]);

  const retry = () => {
    setRetryTick((n) => n + 1);
    void clip.reload();
  };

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

  return (
    <KeyboardAvoidingView style={styles.fill} behavior={Platform.OS === "ios" ? "padding" : undefined}>
      <Screen
        title={t("clipTitle")}
        right={
          <View style={[styles.pill, { backgroundColor: palette.surface, borderColor: palette.border }]}>
            <View style={[styles.dot, { backgroundColor: online ? palette.success : connecting ? palette.wait : palette.danger }]} />
            <Text numberOfLines={1} maxFontSizeMultiplier={FONT_SCALE_CAPSULE} style={[styles.pillText, { color: palette.textMuted }]}>
              {linkLabel}
            </Text>
          </View>
        }
      >
        <ComputerSwitcher />
        {state === "oldDesktop" ? (
          <ScreenState kind="oldDesktop" message={t("clipOld")} />
        ) : state === "noPermission" ? (
          <ScreenState kind="noPermission" title={t("clipOffTitle")} message={t("clipOffBody")} />
        ) : state === "offline" ? (
          <ScreenState kind="offline" message={t("pairedOfflineBody")} />
        ) : state === "error" ? (
          <ScreenState kind="error" message={timedOut ? t("stateTimeout") : clip.error ? t(clipErrorKey(clip.error)) : t("clipFailed")} onAction={retry} />
        ) : state === "loading" ? (
          <ScreenState kind="loading" message={t("clipLoading")} />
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
                  <Pressable
                    key={item.id}
                    accessibilityRole="button"
                    accessibilityLabel={t(item.key)}
                    accessibilityState={{ selected: on }}
                    onPress={() => setFilter(item.id)}
                    style={[styles.chip, { backgroundColor: on ? palette.ink : palette.surface, borderColor: on ? palette.ink : palette.border }]}
                  >
                    <Text maxFontSizeMultiplier={FONT_SCALE_CONTROL} style={[styles.chipText, { color: on ? palette.onInk : palette.text }]}>{t(item.key)}</Text>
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
              ListEmptyComponent={<ScreenState kind="empty" message={query || filter !== "all" ? t("clipNoMatch") : t("clipEmpty")} />}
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
        {original.job ? <OriginalBar job={original.job} palette={palette} bottom={0} onCancel={original.cancel} /> : null}
        {clip.allowed?.read ? <SendBar allowed={clip.allowed} online={online} palette={palette} bottom={0} onSend={send} /> : null}
      </Screen>
    </KeyboardAvoidingView>
  );
}

const styles = StyleSheet.create({
  fill: { flex: 1 },
  grow: { flexGrow: 1 },
  pill: { flexDirection: "row", alignItems: "center", gap: 6, minHeight: 28, paddingHorizontal: 10, paddingVertical: 4, borderRadius: 14, borderWidth: StyleSheet.hairlineWidth, flexShrink: 1 },
  dot: { width: 6, height: 6, borderRadius: 3 },
  pillText: { fontSize: 12, fontWeight: "700" },
  search: { flexDirection: "row", alignItems: "center", gap: 8, marginHorizontal: 16, marginTop: 4, paddingHorizontal: 14, borderRadius: 22, borderWidth: StyleSheet.hairlineWidth },
  searchInput: { flex: 1, minHeight: 44, fontSize: 15 },
  chips: { flexDirection: "row", flexWrap: "wrap", gap: 8, paddingHorizontal: 16, paddingVertical: 10 },
  chip: { minHeight: 44, paddingHorizontal: 16, paddingVertical: 10, borderRadius: 22, borderWidth: StyleSheet.hairlineWidth, alignItems: "center", justifyContent: "center" },
  chipText: { fontSize: 13, fontWeight: "600" },
  list: { paddingHorizontal: 16, paddingBottom: 24, gap: 8 },
  notice: { position: "absolute", alignSelf: "center", bottom: 150, flexDirection: "row", alignItems: "center", gap: 8, paddingHorizontal: 16, minHeight: 40, borderRadius: 20 },
  noticeText: { fontSize: 14, fontWeight: "600" },
});
