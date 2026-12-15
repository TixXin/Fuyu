import { Redirect, router, useLocalSearchParams } from "expo-router";
import { useCallback, useEffect, useRef, useState } from "react";
import { ActivityIndicator, FlatList, Platform, Pressable, StyleSheet, Text, View } from "react-native";
import { computerOf, connection } from "../src/core/connection.ts";
import { normalizeSessionParams } from "../src/core/routeParams.ts";
import {
  normalizeGitStatus,
  splitFilePath,
  statusLabelKey,
  supportsGitChanges,
  type GitChangedFile,
  type SessionGitStatus,
} from "../src/core/sessionGit.ts";
import { useConnection } from "../src/core/useConnection.ts";
import { useRpc } from "../src/core/useRpc.ts";
import { useText } from "../src/i18n/useText.ts";
import { radius } from "../src/theme/tokens.ts";
import { useTheme } from "../src/theme/useTheme.ts";
import { FONT_SCALE_CAPSULE, FONT_SCALE_CONTROL } from "../src/ui/fontScale.ts";
import { hapticTap } from "../src/ui/haptics.ts";
import { Icon } from "../src/ui/Icon.tsx";
import { SESSION_MAX_WIDTH, useLayoutMetrics } from "../src/ui/layout.ts";
import { Screen } from "../src/ui/Screen.tsx";

const MONO = Platform.select({ ios: "Menlo", default: "monospace" });

export default function SessionChangesScreen() {
  const palette = useTheme();
  const t = useText();
  const layout = useLayoutMetrics();
  const { desktopId: paramDesktopId, provider, sessionId } = normalizeSessionParams(useLocalSearchParams());
  const snap = useConnection();
  const computer = computerOf(snap, paramDesktopId);
  const desktopId = computer?.id ?? null;
  const online = computer?.state === "online";
  const about = useRpc<{ methods?: string[] }>("desktop.about", undefined, [], online, desktopId);
  const supported = supportsGitChanges(about.data);
  const [status, setStatus] = useState<SessionGitStatus | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState(false);
  const seqRef = useRef(0);

  const load = useCallback(async () => {
    if (!online || !desktopId || !supported || !provider || !sessionId) {
      setLoading(false);
      return;
    }
    const client = connection.rpcFor(desktopId);
    if (!client) {
      setLoading(false);
      return;
    }
    const seq = ++seqRef.current;
    setLoading(true);
    setError(false);
    try {
      const raw = await client.request("git.status", { provider, sessionId });
      if (seqRef.current !== seq) return;
      const parsed = normalizeGitStatus(raw);
      setStatus(parsed);
      setError(!parsed);
    } catch {
      if (seqRef.current !== seq) return;
      setError(true);
    } finally {
      if (seqRef.current === seq) setLoading(false);
    }
  }, [online, desktopId, supported, provider, sessionId]);

  useEffect(() => {
    if (online && about.data) void load();
    else if (!online) setLoading(false);
  }, [online, about.data, load]);

  if (!provider || !sessionId) return <Redirect href="/" />;

  const statusTone = (kind: GitChangedFile["status"]) => {
    if (kind === "added" || kind === "untracked") return palette.success;
    if (kind === "deleted" || kind === "unmerged") return palette.danger;
    if (kind === "renamed" || kind === "copied") return palette.run;
    return palette.wait;
  };

  const renderFile = ({ item }: { item: GitChangedFile }) => {
    const { name, dir } = splitFilePath(item.path);
    const stLabel = t(statusLabelKey(item.status));
    const detailParts: string[] = [];
    if (item.sensitive) detailParts.push(t("changesTagSensitive"));
    if (item.binary) detailParts.push(t("changesTagBinary"));
    if (item.tooLarge) detailParts.push(t("changesTagTooLarge"));
    if (typeof item.added === "number" || typeof item.removed === "number") {
      detailParts.push(t("changesFileLinesA11y", { added: item.added ?? 0, removed: item.removed ?? 0 }));
    }
    const a11y = t("changesFileRowA11y", {
      path: item.path,
      status: stLabel,
      detail: detailParts.join("，") || stLabel,
    });
    const tone = statusTone(item.status);
    return (
      <Pressable
        accessibilityRole="button"
        accessibilityLabel={a11y}
        onPress={() => {
          hapticTap();
          router.push({
            pathname: "/session-diff",
            params: {
              desktopId: desktopId ?? "",
              provider,
              sessionId,
              path: item.path,
              status: item.status,
              ...(typeof item.added === "number" ? { added: String(item.added) } : {}),
              ...(typeof item.removed === "number" ? { removed: String(item.removed) } : {}),
            },
          });
        }}
        style={({ pressed }) => [
          styles.fileRow,
          { backgroundColor: palette.surface, borderColor: palette.border },
          pressed && styles.pressed,
        ]}
      >
        <View style={styles.fileMain}>
          <View style={styles.fileTop}>
            <View style={[styles.statusBadge, { borderColor: tone }]}>
              <Text numberOfLines={1} maxFontSizeMultiplier={FONT_SCALE_CAPSULE} style={[styles.statusText, { color: tone }]}>
                {stLabel}
              </Text>
            </View>
            <Text numberOfLines={1} style={[styles.fileName, { color: palette.text }]}>
              {name}
            </Text>
          </View>
          {dir ? (
            <Text numberOfLines={1} ellipsizeMode="head" style={[styles.fileDir, { color: palette.textMuted }]}>
              {dir}
            </Text>
          ) : null}
          {item.oldPath ? (
            <Text numberOfLines={1} ellipsizeMode="head" style={[styles.fileDir, { color: palette.subtle }]}>
              {t("changesRenamedFrom", { path: item.oldPath })}
            </Text>
          ) : null}
          <View style={[styles.metaRow, layout.singleColumn ? styles.metaWrap : null]}>
            {typeof item.added === "number" || typeof item.removed === "number" ? (
              <Text style={styles.counts}>
                <Text style={{ color: palette.success }}>{`+${item.added ?? 0}`}</Text>
                <Text style={{ color: palette.danger }}>{` −${item.removed ?? 0}`}</Text>
              </Text>
            ) : null}
            {item.sensitive ? (
              <View style={[styles.tag, { backgroundColor: palette.group, borderColor: palette.wait }]}>
                <Text numberOfLines={1} maxFontSizeMultiplier={FONT_SCALE_CAPSULE} style={[styles.tagText, { color: palette.wait }]}>
                  {t("changesTagSensitive")}
                </Text>
              </View>
            ) : null}
            {item.binary ? (
              <View style={[styles.tag, { backgroundColor: palette.group, borderColor: palette.border }]}>
                <Text numberOfLines={1} maxFontSizeMultiplier={FONT_SCALE_CAPSULE} style={[styles.tagText, { color: palette.textMuted }]}>
                  {t("changesTagBinary")}
                </Text>
              </View>
            ) : null}
            {item.tooLarge ? (
              <View style={[styles.tag, { backgroundColor: palette.group, borderColor: palette.border }]}>
                <Text numberOfLines={1} maxFontSizeMultiplier={FONT_SCALE_CAPSULE} style={[styles.tagText, { color: palette.textMuted }]}>
                  {t("changesTagTooLarge")}
                </Text>
              </View>
            ) : null}
          </View>
        </View>
        <Icon name="right" size={18} color={palette.subtle} />
      </Pressable>
    );
  };

  const refreshBtn = (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={t("changesRefreshA11y")}
      disabled={loading || !online}
      onPress={() => {
        hapticTap();
        void load();
      }}
      style={({ pressed }) => [styles.iconBtn, (pressed || loading) && styles.pressed]}
    >
      <Icon name="refresh" size={20} color={online ? palette.text : palette.subtle} />
    </Pressable>
  );

  const renderNotice = (title: string, body: string, retry?: boolean) => (
    <View style={styles.center}>
      <View style={[styles.noticeCard, { backgroundColor: palette.surface, borderColor: palette.border }]}>
        <Text style={[styles.noticeTitle, { color: palette.text }]}>{title}</Text>
        <Text style={[styles.noticeBody, { color: palette.textMuted }]}>{body}</Text>
        {retry ? (
          <Pressable
            accessibilityRole="button"
            accessibilityLabel={t("stateRetry")}
            onPress={() => {
              hapticTap();
              void load();
            }}
            style={({ pressed }) => [styles.retryBtn, { backgroundColor: palette.fill }, pressed && styles.pressed]}
          >
            <Text maxFontSizeMultiplier={FONT_SCALE_CONTROL} style={[styles.retryText, { color: palette.text }]}>
              {t("stateRetry")}
            </Text>
          </Pressable>
        ) : null}
      </View>
    </View>
  );

  return (
    <Screen title={t("changesScreenTitle")} onBack={() => router.back()} right={refreshBtn} maxWidth={SESSION_MAX_WIDTH}>
      {!online && !status ? (
        renderNotice(t("changesOfflineTitle"), t("changesOfflineBody"), true)
      ) : about.data && !supported ? (
        renderNotice(t("changesOldDesktopTitle"), t("changesOldDesktopBody"))
      ) : loading && !status ? (
        <View style={styles.center}>
          <ActivityIndicator size="small" color={palette.textMuted} />
        </View>
      ) : error && !status ? (
        renderNotice(t("changesScreenTitle"), t("changesLoadFailed"), true)
      ) : status && !status.isGitRepo ? (
        renderNotice(t("changesNotRepoTitle"), t("changesNotRepoBody"))
      ) : status && status.files.length === 0 ? (
        renderNotice(t("changesEmptyTitle"), t("changesEmptyBody"))
      ) : status ? (
        <FlatList
          data={status.files}
          keyExtractor={(item) => item.path}
          renderItem={renderFile}
          contentContainerStyle={[styles.list, layout.narrow ? styles.listNarrow : null]}
          ListHeaderComponent={
            <View style={styles.summaryWrap}>
              <View style={[styles.summaryCard, { backgroundColor: palette.surface, borderColor: palette.border }]}>
                {status.branch ? (
                  <View style={styles.branchRow}>
                    <Icon name="branch" size={15} color={palette.textMuted} />
                    <Text selectable numberOfLines={2} style={[styles.branchText, { color: palette.text }]}>
                      {status.detached
                        ? t("changesDetachedLabel", { branch: status.branch })
                        : t("changesBranchLabel", { branch: status.branch })}
                    </Text>
                  </View>
                ) : null}
                <Text style={[styles.summaryText, { color: palette.textMuted }]}>
                  {t("changesSummary", {
                    files: status.totalFiles,
                    added: status.totalAdded,
                    removed: status.totalRemoved,
                  })}
                </Text>
                <Text style={[styles.readOnlyText, { color: palette.subtle }]}>{t("changesReadOnlyNote")}</Text>
              </View>
              {status.truncated ? (
                <View style={[styles.warnBanner, { backgroundColor: palette.group, borderColor: palette.border }]}>
                  <Text style={[styles.warnText, { color: palette.textMuted }]}>
                    {t("changesListTruncated", { shown: status.files.length, total: status.totalFiles })}
                  </Text>
                </View>
              ) : null}
            </View>
          }
        />
      ) : null}
    </Screen>
  );
}

const styles = StyleSheet.create({
  iconBtn: { minWidth: 44, minHeight: 44, alignItems: "center", justifyContent: "center" },
  pressed: { opacity: 0.65 },
  center: { flex: 1, justifyContent: "center", padding: 20 },
  noticeCard: { borderRadius: radius.lg, borderWidth: StyleSheet.hairlineWidth, padding: 18, gap: 10 },
  noticeTitle: { fontSize: 16, fontWeight: "700" },
  noticeBody: { fontSize: 14, lineHeight: 20 },
  retryBtn: { minHeight: 44, borderRadius: radius.pill, paddingHorizontal: 18, alignItems: "center", justifyContent: "center", alignSelf: "flex-start", marginTop: 4 },
  retryText: { fontSize: 14, fontWeight: "600" },
  list: { paddingHorizontal: 20, paddingBottom: 28, gap: 10 },
  listNarrow: { paddingHorizontal: 14 },
  summaryWrap: { gap: 10, marginBottom: 4 },
  summaryCard: { borderRadius: radius.lg, borderWidth: StyleSheet.hairlineWidth, padding: 14, gap: 6 },
  branchRow: { flexDirection: "row", alignItems: "center", gap: 6 },
  branchText: { flex: 1, fontFamily: MONO, fontSize: 13.5, fontWeight: "700" },
  summaryText: { fontFamily: MONO, fontSize: 13, fontWeight: "600", fontVariant: ["tabular-nums"] },
  readOnlyText: { fontSize: 12, lineHeight: 17 },
  warnBanner: { borderRadius: radius.md, borderWidth: StyleSheet.hairlineWidth, padding: 12 },
  warnText: { fontSize: 12.5, lineHeight: 18 },
  fileRow: {
    minHeight: 56,
    borderRadius: radius.md,
    borderWidth: StyleSheet.hairlineWidth,
    paddingHorizontal: 14,
    paddingVertical: 12,
    flexDirection: "row",
    alignItems: "center",
    gap: 10,
  },
  fileMain: { flex: 1, minWidth: 0, gap: 4 },
  fileTop: { flexDirection: "row", alignItems: "center", gap: 8 },
  statusBadge: { borderRadius: 6, borderWidth: 1, paddingHorizontal: 6, paddingVertical: 1 },
  statusText: { fontSize: 11, fontWeight: "700" },
  fileName: { flex: 1, minWidth: 0, fontFamily: MONO, fontSize: 13.5, fontWeight: "700" },
  fileDir: { fontFamily: MONO, fontSize: 11.5 },
  metaRow: { flexDirection: "row", alignItems: "center", gap: 8, marginTop: 2 },
  metaWrap: { flexWrap: "wrap" },
  counts: { fontFamily: MONO, fontSize: 12, fontWeight: "700", fontVariant: ["tabular-nums"] },
  tag: { borderRadius: 6, borderWidth: StyleSheet.hairlineWidth, paddingHorizontal: 6, paddingVertical: 2 },
  tagText: { fontSize: 11, fontWeight: "600" },
});
