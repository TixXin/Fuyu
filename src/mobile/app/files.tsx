import { router } from "expo-router";
import { useEffect, useState } from "react";
import { Alert, Pressable, RefreshControl, ScrollView, StyleSheet, Text, View } from "react-native";
import { readShelf, type ShelfFile } from "../src/core/computerData.ts";
import { shelfLimit, sizeText, type Source } from "../src/core/fileTransfer.ts";
import { canSaveToFolder, pickFiles, pickPhotos, previewFile, saveToFolder, shareFile } from "../src/core/phoneFiles.ts";
import { BUILTINS, findSurface, surfaceErrorKey } from "../src/core/surfaces.ts";
import type { Job } from "../src/core/transferQueue.ts";
import { useLang, useText } from "../src/i18n/useText.ts";
import { useTheme } from "../src/theme/useTheme.ts";
import { useSurfaceData } from "../src/ui/computer/useSurfaceData.ts";
import { useSurfaces } from "../src/ui/computer/useSurfaces.ts";
import { ShelfRow } from "../src/ui/files/ShelfRow.tsx";
import { TransferRow } from "../src/ui/files/TransferRow.tsx";
import { transfers, useTransfers } from "../src/ui/files/transfers.ts";
import { Icon, type IconName } from "../src/ui/Icon.tsx";
import { useLayoutMetrics } from "../src/ui/layout.ts";
import { Screen } from "../src/ui/Screen.tsx";
import { ScreenState, useAboutMethods, useLoadTimeout } from "../src/ui/settings/ScreenState.tsx";
import { resolveScreenState } from "../src/ui/settings/screenState.ts";

type Shelf = { files: ShelfFile[]; maxBytes: number | null };
const read = (value: unknown): Shelf => ({ files: readShelf(value), maxBytes: shelfLimit(value) });

function PickButton({ icon, label, onPress, dim, stack, palette }: { icon: IconName; label: string; onPress: () => void; dim: boolean; stack: boolean; palette: ReturnType<typeof useTheme> }) {
  return (
    <Pressable accessibilityRole="button" accessibilityLabel={label} onPress={onPress} style={({ pressed }) => [styles.pick, stack ? styles.pickStack : null, { backgroundColor: pressed ? palette.fill : palette.surface, borderColor: palette.border, opacity: dim ? 0.5 : 1 }]}>
      <Icon name={icon} size={20} color={palette.text} />
      <Text style={[styles.pickText, { color: palette.text }]}>
        {label}
      </Text>
    </Pressable>
  );
}

export default function FilesScreen() {
  const t = useText();
  const lang = useLang();
  const palette = useTheme();
  const layout = useLayoutMetrics();
  const { surfaces, error: surfacesError, reload: reloadSurfaces, online } = useSurfaces();
  const aboutMethods = useAboutMethods(online);
  const info = findSurface(surfaces, BUILTINS.files);
  const { data, error: dataError, reload } = useSurfaceData<Shelf>(info, "list", read);
  const jobs = useTransfers();
  const [handled] = useState(() => new Set(jobs.filter((job) => job.state === "done").map((job) => job.id)));
  const [refreshing, setRefreshing] = useState(false);
  const [retryTick, setRetryTick] = useState(0);
  const back = () => (router.canGoBack() ? router.back() : router.replace("/computer"));
  const maxBytes = data?.maxBytes ?? null;
  const canWrite = Boolean(info?.allowed.write);

  const surfacesTimedOut = useLoadTimeout(online && surfaces === null && !surfacesError, retryTick);
  const shelfTimedOut = useLoadTimeout(online && Boolean(info?.allowed.read) && data === null && !dataError, retryTick);

  const outerState = resolveScreenState({
    online,
    hasData: surfaces !== null,
    error: surfacesError,
    timedOut: surfacesTimedOut,
    oldDesktop: surfaces !== null && !info,
    allowed: surfaces !== null && Boolean(info) ? Boolean(info?.allowed.read) : undefined,
    requiredMethod: "surfaces.list",
    aboutMethods,
  });

  const shelfState = resolveScreenState({
    online,
    hasData: data !== null,
    isEmpty: data !== null && data.files.length === 0,
    error: dataError,
    timedOut: shelfTimedOut,
  });

  const share = (job: Job) => job.result && void shareFile(job.result.uri, job.result.name).catch(() => undefined);
  const preview = (job: Job) => job.result && void previewFile(job.result.uri).catch(() => share(job));
  const save = (job: Job) =>
    job.result &&
    void saveToFolder(job.result.uri, job.result.name)
      .then((saved) => saved && Alert.alert(t("filesSaved"), job.result?.name))
      .catch(() => Alert.alert(t("clipFailedTitle"), t("filesFailed")));

  useEffect(() => {
    for (const job of jobs) {
      if (job.state !== "done" || handled.has(job.id)) continue;
      handled.add(job.id);
      if (job.kind === "send") void reload();
      else share(job);
    }
  }, [jobs, handled, reload]);

  const onRefresh = async () => {
    setRefreshing(true);
    setRetryTick((n) => n + 1);
    try {
      await reload();
    } finally {
      setRefreshing(false);
    }
  };

  const retryOuter = () => {
    setRetryTick((n) => n + 1);
    void reloadSurfaces();
  };

  const send = async (pick: () => Promise<Source[]>) => {
    if (!canWrite) {
      Alert.alert(t("filesWriteOffTitle"), t("filesWriteOff"));
      return;
    }
    let picked: Source[];
    try {
      picked = await pick();
    } catch {
      Alert.alert(t("clipFailedTitle"), t("filesPickFailed"));
      return;
    }
    const big = maxBytes === null ? [] : picked.filter((source) => source.bytes > maxBytes);
    for (const source of picked) if (!big.includes(source)) transfers.send(source);
    if (big.length) Alert.alert(big.map((source) => source.name).join("\n"), t("filesTooLarge", { max: sizeText(maxBytes ?? 0, lang) }));
  };

  const fetch = (file: ShelfFile) => {
    if (file.isDir) return Alert.alert(file.name, t("filesFolderErr"));
    if (file.missing) return Alert.alert(file.name, t("filesGone"));
    if (maxBytes !== null && file.size > maxBytes) return Alert.alert(file.name, t("filesTooLarge", { max: sizeText(maxBytes, lang) }));
    transfers.fetch(file.id, file.name, file.size);
  };

  const finished = jobs.some((job) => job.state !== "queued" && job.state !== "running");
  const files = data?.files ?? [];

  return (
    <Screen title={t("filesTitle")} onBack={back}>
      {outerState === "oldDesktop" ? (
        <ScreenState kind="oldDesktop" message={t("filesOldBridge")} />
      ) : outerState === "offline" ? (
        <ScreenState kind="offline" message={t("pairedOfflineBody")} />
      ) : outerState === "error" ? (
        <ScreenState kind="error" message={surfacesTimedOut ? t("stateTimeout") : t("filesLoadFailed")} onAction={retryOuter} />
      ) : outerState === "loading" ? (
        <ScreenState kind="loading" message={t("pcLoading")} />
      ) : outerState === "noPermission" ? (
        <ScreenState kind="noPermission" message={t("filesNotGranted")} />
      ) : (
        <ScrollView contentContainerStyle={styles.body} refreshControl={<RefreshControl refreshing={refreshing} onRefresh={() => void onRefresh()} tintColor={palette.textMuted} />}>
          {!online ? <Text style={[styles.banner, { backgroundColor: palette.surface, borderColor: palette.border, color: palette.textMuted }]}>{t("pcOfflineBanner")}</Text> : null}
          <Text accessibilityRole="header" style={[styles.label, { color: palette.textMuted }]}>{t("filesFromPhone")}</Text>
          <View style={[styles.picks, layout.singleColumn ? styles.picksStack : null]} pointerEvents={online ? "auto" : "none"}>
            <PickButton icon="image" label={t("filesPhotos")} dim={!canWrite || !online} stack={layout.singleColumn} palette={palette} onPress={() => void send(pickPhotos)} />
            <PickButton icon="folder" label={t("filesDocs")} dim={!canWrite || !online} stack={layout.singleColumn} palette={palette} onPress={() => void send(pickFiles)} />
          </View>
          {jobs.length ? (
            <View style={styles.list}>
              {jobs.map((job) => (
                <TransferRow key={job.id} job={job} palette={palette} onCancel={() => transfers.cancel(job.id)} onShare={() => share(job)} onPreview={() => preview(job)} onSave={canSaveToFolder ? () => save(job) : undefined} />
              ))}
              {finished ? (
                <Pressable accessibilityRole="button" accessibilityLabel={t("filesClear")} onPress={() => transfers.clearFinished()} style={styles.clear}>
                  <Text style={[styles.clearText, { color: palette.textMuted }]}>{t("filesClear")}</Text>
                </Pressable>
              ) : null}
            </View>
          ) : null}
          <Text accessibilityRole="header" style={[styles.label, { color: palette.textMuted }]}>{t("filesOnShelf")}</Text>
          {shelfState === "error" ? (
            <ScreenState kind="error" message={shelfTimedOut ? t("stateTimeout") : dataError ? t(surfaceErrorKey(dataError)) : t("filesLoadFailed")} onAction={() => void onRefresh()} />
          ) : shelfState === "loading" ? (
            <ScreenState kind="loading" message={t("stateLoading")} />
          ) : shelfState === "offline" ? (
            <ScreenState kind="offline" message={t("pairedOfflineBody")} />
          ) : shelfState === "oldDesktop" ? (
            <ScreenState kind="oldDesktop" message={t("filesOldBridge")} />
          ) : shelfState === "noPermission" ? (
            <ScreenState kind="noPermission" message={t("filesNotGranted")} />
          ) : files.length ? (
            <View style={styles.list} pointerEvents={online ? "auto" : "none"}>
              <Text style={[styles.hint, { color: palette.subtle }]}>{t("filesTapHint")}</Text>
              {files.map((file) => (
                <ShelfRow key={file.id} file={file} palette={palette} tooLarge={maxBytes !== null && file.size > maxBytes} onPress={() => fetch(file)} />
              ))}
            </View>
          ) : (
            <Text style={[styles.empty, { color: palette.textMuted }]}>{t("filesEmpty")}</Text>
          )}
        </ScrollView>
      )}
    </Screen>
  );
}

const styles = StyleSheet.create({
  body: { paddingHorizontal: 16, paddingBottom: 32, gap: 10, flexGrow: 1 },
  banner: { fontSize: 14, lineHeight: 20, padding: 14, borderRadius: 16, borderWidth: StyleSheet.hairlineWidth, overflow: "hidden" },
  label: { fontSize: 13, fontWeight: "700", marginTop: 6, marginLeft: 4 },
  picks: { flexDirection: "row", gap: 10 },
  picksStack: { flexDirection: "column" },
  pick: { flex: 1, flexDirection: "row", alignItems: "center", justifyContent: "center", gap: 8, minHeight: 56, paddingVertical: 12, paddingHorizontal: 14, borderRadius: 16, borderWidth: StyleSheet.hairlineWidth },
  pickStack: { flex: 0, width: "100%" },
  pickText: { flexShrink: 1, fontSize: 15, fontWeight: "600", textAlign: "center" },
  list: { gap: 8 },
  hint: { fontSize: 13, marginLeft: 4 },
  empty: { fontSize: 14, lineHeight: 20, marginHorizontal: 4 },
  clear: { alignSelf: "center", minHeight: 44, paddingHorizontal: 14, justifyContent: "center" },
  clearText: { fontSize: 13, fontWeight: "600" },
});
