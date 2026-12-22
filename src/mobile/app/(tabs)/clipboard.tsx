import * as Clipboard from "expo-clipboard";
import { useEffect, useMemo, useState } from "react";
import { Alert, FlatList, KeyboardAvoidingView, Platform, Pressable, RefreshControl, StyleSheet, Text, TextInput, View } from "react-native";
import { applyFavorite, applyRemove, canFavoriteClipboard, canRemoveClipboard, clipMutationErrorKey, deleteConfirmPreview, isFavoriteDeleteBlocked } from "../../src/core/clipboardActions.ts";
import { canSendClipboardImage } from "../../src/core/clipboardImage.ts";
import { clipErrorKey, imageLabel, shownEntries, type ClipEntry, type ClipFilter } from "../../src/core/clipboardSurface.ts";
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
import { useSendImage } from "../../src/ui/clipboard/useSendImage.ts";
import { ComputerSwitcher } from "../../src/ui/computer/ComputerSwitcher.tsx";
import { FONT_SCALE_CAPSULE, FONT_SCALE_CONTROL } from "../../src/ui/fontScale.ts";
import { hapticError, hapticSelect, hapticSuccess, hapticTap } from "../../src/ui/haptics.ts";
import { Icon } from "../../src/ui/Icon.tsx";
import { CacheSyncBanner } from "../../src/ui/CacheSyncBanner.tsx";
import { PulseDot } from "../../src/ui/PulseDot.tsx";
import { Screen } from "../../src/ui/Screen.tsx";
import { SkeletonCards } from "../../src/ui/SkeletonCards.tsx";
import { ToastBanner } from "../../src/ui/ToastBanner.tsx";
import { ScreenState, useAboutMethods, useLoadTimeout } from "../../src/ui/settings/ScreenState.tsx";
import { resolveScreenState } from "../../src/ui/settings/screenState.ts";
import { useScreenGuard } from "../../src/ui/useScreenGuard.ts";

const FILTERS: { id: ClipFilter; key: "clipAll" | "clipText" | "clipLinks" | "clipImages" }[] = [
  { id: "all", key: "clipAll" },
  { id: "text", key: "clipText" },
  { id: "links", key: "clipLinks" },
  { id: "images", key: "clipImages" },
];

export default function ClipboardScreen() {
  useScreenGuard();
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
  const [searchFocused, setSearchFocused] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);
  const [copiedId, setCopiedId] = useState<string | null>(null);
  const [busyId, setBusyId] = useState<string | null>(null);
  const [retryTick, setRetryTick] = useState(0);
  const imageUpload = useSendImage(clip.maxImageBytes, () => {
    setNotice(t("clipSentImage"));
    void clip.reload();
  });
  const canSendImage = canSendClipboardImage(clip.allowed, online, clip.methods);
  const canFavorite = canFavoriteClipboard(clip.allowed, online, clip.methods);
  const canDelete = canRemoveClipboard(clip.allowed, online, clip.methods);
  const allItems = useMemo(() => clip.items ?? [], [clip.items]);
  const shown = useMemo(() => shownEntries(allItems, filter, query), [allItems, filter, query]);
  const counts = useMemo(
    () => ({
      all: allItems.length,
      text: shownEntries(allItems, "text", "").length,
      links: shownEntries(allItems, "links", "").length,
      images: shownEntries(allItems, "images", "").length,
    }),
    [allItems],
  );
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
    const timer = setTimeout(() => setNotice(null), 2000);
    return () => clearTimeout(timer);
  }, [notice]);

  useEffect(() => {
    if (!copiedId) return undefined;
    const timer = setTimeout(() => setCopiedId(null), 1600);
    return () => clearTimeout(timer);
  }, [copiedId]);

  const retry = () => {
    setRetryTick((n) => n + 1);
    void clip.reload();
  };

  const failed = (failure: unknown) => {
    const code = errorCode(failure);
    if (code !== "CANCELLED") {
      hapticError();
      Alert.alert(t("clipFailedTitle"), t(clipErrorKey(code)));
    }
  };

  const copyHere = async (entry: ClipEntry) => {
    try {
      if (entry.kind === "image") {
        await Clipboard.setImageAsync(await originalBase64(await original.fetchOriginal(entry.id)));
      } else {
        await Clipboard.setStringAsync(entry.text);
      }
      hapticSuccess();
      setCopiedId(entry.id);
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

  const toggleFavorite = async (entry: ClipEntry) => {
    if (busyId) return;
    const nextFavorite = !entry.favorite;
    hapticTap();
    setBusyId(entry.id);
    clip.mutateItems((items) => applyFavorite(items, entry.id, nextFavorite));
    try {
      await clip.call("setFavorite", { id: entry.id, favorite: nextFavorite });
      hapticSuccess();
      setNotice(nextFavorite ? t("clipFavorited") : t("clipUnfavorited"));
    } catch (failure) {
      clip.mutateItems((items) => applyFavorite(items, entry.id, entry.favorite));
      hapticError();
      Alert.alert(t("clipFailedTitle"), t(clipMutationErrorKey(errorCode(failure))));
    } finally {
      setBusyId(null);
    }
  };

  const removeEntry = async (entry: ClipEntry) => {
    if (busyId) return;
    setBusyId(entry.id);
    const snapshot = clip.items;
    clip.mutateItems((items) => applyRemove(items, entry.id));
    try {
      await clip.call("remove", { id: entry.id });
      hapticSuccess();
      setNotice(t("clipDeleted"));
    } catch (failure) {
      if (snapshot) clip.mutateItems(() => snapshot);
      hapticError();
      const code = errorCode(failure);
      const key = clipMutationErrorKey(code);
      if (key === "clipDeleteFavorite") {
        void clip.reload();
        Alert.alert(t("clipDeleteFavoriteTitle"), t(key));
      } else {
        Alert.alert(t("clipFailedTitle"), t(key));
      }
    } finally {
      setBusyId(null);
    }
  };

  const confirmDelete = (entry: ClipEntry) => {
    if (busyId) return;
    hapticTap();
    if (isFavoriteDeleteBlocked(entry)) {
      Alert.alert(t("clipDeleteFavoriteTitle"), t("clipDeleteFavorite"));
      return;
    }
    const preview = deleteConfirmPreview(entry, t("clipImage", { size: imageLabel(entry.image) }));
    Alert.alert(t("clipDeleteConfirmTitle"), t("clipDeleteConfirmBody", { preview }), [
      { text: t("clipCancel"), style: "cancel" },
      { text: t("clipDeleteAction"), style: "destructive", onPress: () => void removeEntry(entry) },
    ]);
  };

  const pickImage = () => {
    if (Platform.OS === "web") {
      void imageUpload.sendFrom("library");
      return;
    }
    Alert.alert(t("clipSendImageTitle"), t("clipSendImageBody"), [
      { text: t("clipSendImageLibrary"), onPress: () => void imageUpload.sendFrom("library") },
      { text: t("clipSendImageCamera"), onPress: () => void imageUpload.sendFrom("camera") },
      { text: t("clipCancel"), style: "cancel" },
    ]);
  };

  return (
    <KeyboardAvoidingView style={styles.fill} behavior={Platform.OS === "ios" ? "padding" : undefined}>
      <Screen
        title={t("clipTitle")}
        right={
          <View style={[styles.pill, { backgroundColor: palette.surface, borderColor: palette.border }]}>
            <PulseDot color={online ? palette.success : connecting ? palette.wait : palette.danger} size={6} active={online} />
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
          <View style={styles.skeletonWrap}>
            <SkeletonCards count={5} />
          </View>
        ) : (
          <>
            {clip.cachedSyncedAt !== null ? <CacheSyncBanner syncedAt={clip.cachedSyncedAt} insetHorizontal={16} /> : null}
            <View style={[styles.search, { backgroundColor: palette.surface, borderColor: searchFocused ? palette.ink : palette.border }]}>
              <Icon name="search" size={18} color={searchFocused ? palette.text : palette.subtle} />
              <TextInput
                value={query}
                onChangeText={setQuery}
                onFocus={() => setSearchFocused(true)}
                onBlur={() => setSearchFocused(false)}
                placeholder={t("clipSearch")}
                placeholderTextColor={palette.subtle}
                returnKeyType="search"
                style={[styles.searchInput, { color: palette.text }]}
              />
              {query.length > 0 ? (
                <Pressable
                  accessibilityRole="button"
                  accessibilityLabel={t("clipSearchClear")}
                  onPress={() => {
                    hapticTap();
                    setQuery("");
                  }}
                  style={styles.clearBtn}
                >
                  <Icon name="close" size={16} color={palette.textMuted} />
                </Pressable>
              ) : null}
            </View>
            <View style={styles.chips}>
              {FILTERS.map((item) => {
                const on = item.id === filter;
                const count = counts[item.id];
                return (
                  <Pressable
                    key={item.id}
                    accessibilityRole="button"
                    accessibilityLabel={`${t(item.key)} ${count}`}
                    accessibilityState={{ selected: on }}
                    onPress={() => {
                      if (item.id !== filter) hapticSelect();
                      setFilter(item.id);
                    }}
                    style={[styles.chip, { backgroundColor: on ? palette.ink : palette.surface, borderColor: on ? palette.ink : palette.border }]}
                  >
                    <Text maxFontSizeMultiplier={FONT_SCALE_CONTROL} style={[styles.chipText, { color: on ? palette.onInk : palette.text }]}>
                      {count > 0 ? `${t(item.key)} ${count}` : t(item.key)}
                    </Text>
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
              renderItem={({ item }) => (
                <ClipRow
                  entry={item}
                  palette={palette}
                  copied={copiedId === item.id}
                  canFavorite={canFavorite}
                  canDelete={canDelete}
                  busy={busyId === item.id}
                  onPress={() => void copyHere(item)}
                  onLongPress={() => void shareImage(item)}
                  onToggleFavorite={canFavorite ? () => void toggleFavorite(item) : undefined}
                  onDelete={canDelete ? () => confirmDelete(item) : undefined}
                />
              )}
              ListEmptyComponent={<ScreenState kind="empty" message={query || filter !== "all" ? t("clipNoMatch") : t("clipEmpty")} />}
              ListFooterComponent={clip.hidden && filter === "all" && !query ? <HiddenRow count={clip.hidden} palette={palette} /> : undefined}
            />
          </>
        )}
        <ToastBanner message={notice} bottom={clip.allowed?.read ? 156 : 30} />
        {original.job ? <OriginalBar job={original.job} palette={palette} bottom={0} onCancel={original.cancel} /> : null}
        {!original.job && imageUpload.job ? <OriginalBar job={imageUpload.job} palette={palette} bottom={0} labelKey="clipSendingImage" onCancel={imageUpload.cancel} /> : null}
        {clip.allowed?.read ? (
          <SendBar
            allowed={clip.allowed}
            online={online}
            palette={palette}
            bottom={0}
            canSendImage={canSendImage}
            imageBusy={imageUpload.sending}
            onPickImage={pickImage}
            onNotice={setNotice}
            onSend={send}
          />
        ) : null}
      </Screen>
    </KeyboardAvoidingView>
  );
}

const styles = StyleSheet.create({
  fill: { flex: 1 },
  grow: { flexGrow: 1 },
  skeletonWrap: { paddingHorizontal: 16 },
  pill: { flexDirection: "row", alignItems: "center", gap: 6, minHeight: 28, paddingHorizontal: 10, paddingVertical: 4, borderRadius: 14, borderWidth: StyleSheet.hairlineWidth, flexShrink: 1 },
  pillText: { fontSize: 12, fontWeight: "700" },
  search: { flexDirection: "row", alignItems: "center", gap: 8, marginHorizontal: 16, marginTop: 4, paddingLeft: 14, paddingRight: 4, borderRadius: 22, borderWidth: StyleSheet.hairlineWidth },
  searchInput: { flex: 1, minHeight: 44, fontSize: 15 },
  clearBtn: { width: 44, height: 44, alignItems: "center", justifyContent: "center" },
  chips: { flexDirection: "row", flexWrap: "wrap", gap: 8, paddingHorizontal: 16, paddingVertical: 10 },
  chip: { minHeight: 44, paddingHorizontal: 15, paddingVertical: 10, borderRadius: 22, borderWidth: StyleSheet.hairlineWidth, alignItems: "center", justifyContent: "center" },
  chipText: { fontSize: 13, fontWeight: "600", fontVariant: ["tabular-nums"] },
  list: { paddingHorizontal: 16, paddingBottom: 24, gap: 8 },
});
