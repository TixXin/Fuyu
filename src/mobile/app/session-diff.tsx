import { Redirect, router, useLocalSearchParams } from "expo-router";
import { useCallback, useEffect, useRef, useState } from "react";
import { ActivityIndicator, Platform, Pressable, ScrollView, StyleSheet, Text, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { computerOf, connection, errorCode } from "../src/core/connection.ts";
import { firstParam } from "../src/core/routeParams.ts";
import {
  formatBytesLabel,
  GIT_DIFF_PAGE_LINES,
  mergeGitDiffPage,
  normalizeGitDiff,
  splitFilePath,
  type SessionGitDiff,
} from "../src/core/sessionGit.ts";
import { useConnection } from "../src/core/useConnection.ts";
import { useText } from "../src/i18n/useText.ts";
import { radius } from "../src/theme/tokens.ts";
import { useTheme } from "../src/theme/useTheme.ts";
import { FONT_SCALE_CAPSULE, FONT_SCALE_CONTROL, FONT_SCALE_TITLE } from "../src/ui/fontScale.ts";
import { hapticTap } from "../src/ui/haptics.ts";
import { Icon } from "../src/ui/Icon.tsx";
import { SESSION_MAX_WIDTH, useLayoutMetrics } from "../src/ui/layout.ts";
import { GitDiffList } from "../src/ui/session/GitDiffList.tsx";

const MONO = Platform.select({ ios: "Menlo", default: "monospace" });

export default function SessionDiffScreen() {
  const palette = useTheme();
  const t = useText();
  const insets = useSafeAreaInsets();
  const layout = useLayoutMetrics();
  const params = useLocalSearchParams();
  const desktopIdParam = firstParam(params.desktopId, 128);
  const provider = firstParam(params.provider, 40) ?? "";
  const sessionId = firstParam(params.sessionId, 200) ?? "";
  const filePath = firstParam(params.path, 512) ?? "";
  const addedParam = firstParam(params.added, 20);
  const removedParam = firstParam(params.removed, 20);

  const snap = useConnection();
  const computer = computerOf(snap, desktopIdParam);
  const desktopId = computer?.id ?? null;
  const online = computer?.state === "online";

  const [diff, setDiff] = useState<SessionGitDiff | null>(null);
  const [loading, setLoading] = useState(true);
  const [loadingMore, setLoadingMore] = useState(false);
  const [failedCode, setFailedCode] = useState<string | null>(null);
  const seqRef = useRef(0);

  const fetchPage = useCallback(async (cursor: number) => {
    if (!online || !desktopId || !provider || !sessionId || !filePath) {
      setLoading(false);
      return;
    }
    const client = connection.rpcFor(desktopId);
    if (!client) {
      setLoading(false);
      return;
    }
    const seq = ++seqRef.current;
    if (cursor === 0) {
      setLoading(true);
      setFailedCode(null);
    } else {
      setLoadingMore(true);
    }
    try {
      const raw = await client.request("git.diff", {
        provider,
        sessionId,
        path: filePath,
        cursor,
        maxLines: GIT_DIFF_PAGE_LINES,
      });
      if (seqRef.current !== seq) return;
      const page = normalizeGitDiff(raw);
      if (!page) {
        setFailedCode("FAILED");
      } else {
        setDiff((prev) => mergeGitDiffPage(prev, page));
        setFailedCode(null);
      }
    } catch (failure) {
      if (seqRef.current !== seq) return;
      setFailedCode(errorCode(failure) || "FAILED");
    } finally {
      if (seqRef.current === seq) {
        setLoading(false);
        setLoadingMore(false);
      }
    }
  }, [online, desktopId, provider, sessionId, filePath]);

  useEffect(() => {
    setDiff(null);
    void fetchPage(0);
  }, [fetchPage]);

  if (!provider || !sessionId || !filePath) return <Redirect href="/" />;

  const { name } = splitFilePath(filePath);
  const addedCount = typeof diff?.added === "number" ? diff.added : addedParam ? Number(addedParam) : null;
  const removedCount = typeof diff?.removed === "number" ? diff.removed : removedParam ? Number(removedParam) : null;

  const renderBlockedCard = (icon: "lock" | "file" | "info", title: string, body: string, retry?: boolean) => (
    <View style={[styles.card, { backgroundColor: palette.surface, borderColor: palette.border }]}>
      <View style={styles.cardTop}>
        <Icon name={icon} size={20} color={icon === "lock" ? palette.wait : palette.textMuted} />
        <Text style={[styles.cardTitle, { color: palette.text }]}>{title}</Text>
      </View>
      <Text style={[styles.cardBody, { color: palette.textMuted }]}>{body}</Text>
      {retry ? (
        <Pressable
          accessibilityRole="button"
          accessibilityLabel={t("stateRetry")}
          onPress={() => {
            hapticTap();
            void fetchPage(0);
          }}
          style={({ pressed }) => [styles.retryBtn, { backgroundColor: palette.fill }, pressed && styles.pressed]}
        >
          <Text maxFontSizeMultiplier={FONT_SCALE_CONTROL} style={[styles.retryText, { color: palette.text }]}>
            {t("stateRetry")}
          </Text>
        </Pressable>
      ) : null}
    </View>
  );

  const renderBody = () => {
    if (!online && !diff) {
      return renderBlockedCard("info", t("changesOfflineTitle"), t("changesOfflineBody"), true);
    }
    if (loading && !diff) {
      return (
        <View style={styles.loadingBox}>
          <ActivityIndicator size="small" color={palette.textMuted} />
        </View>
      );
    }
    if (failedCode === "FORBIDDEN" || diff?.blocked === "not-changed") {
      return renderBlockedCard("info", t("changesDiffNotChangedTitle"), t("changesDiffNotChangedBody"));
    }
    if (failedCode && !diff) {
      return renderBlockedCard("info", t("changesDiffTitle"), t("changesDiffLoadFailed"), true);
    }
    if (!diff) return null;
    if (diff.blocked === "sensitive") {
      return renderBlockedCard("lock", t("changesDiffSensitiveTitle"), t("changesDiffSensitiveBody"));
    }
    if (diff.blocked === "binary") {
      return renderBlockedCard("file", t("changesDiffBinaryTitle"), t("changesDiffBinaryBody"));
    }
    if (diff.blocked === "too-large") {
      const size = formatBytesLabel(diff.sizeBytes);
      const body = size ? t("changesDiffTooLargeBodySize", { size }) : t("changesDiffTooLargeBody");
      return renderBlockedCard("file", t("changesDiffTooLargeTitle"), body);
    }
    if (diff.blocked === "not-repo") {
      return renderBlockedCard("info", t("changesNotRepoTitle"), t("changesNotRepoBody"));
    }
    if (diff.blocked === "not-found" || diff.lines.length === 0) {
      return renderBlockedCard("file", t("changesDiffEmptyTitle"), t("changesDiffEmptyBody"));
    }
    return (
      <GitDiffList
        lines={diff.lines}
        totalLines={diff.totalLines}
        hasMore={diff.hasMore}
        loadingMore={loadingMore}
        truncated={diff.truncated}
        onLoadMore={() => {
          if (diff.nextCursor !== null) void fetchPage(diff.nextCursor);
        }}
      />
    );
  };

  return (
    <View style={[styles.screen, { backgroundColor: palette.background, paddingTop: insets.top }]}>
      <View style={[styles.headWrap, { borderBottomColor: palette.border }]}>
        <View style={styles.head}>
          <Pressable
            accessibilityRole="button"
            accessibilityLabel={t("sessionBack")}
            onPress={() => {
              hapticTap();
              router.back();
            }}
            style={({ pressed }) => [styles.back, pressed && styles.pressed]}
          >
            <Icon name="left" size={24} color={palette.text} />
          </Pressable>
          <View style={styles.headText}>
            <Text accessibilityRole="header" numberOfLines={1} maxFontSizeMultiplier={FONT_SCALE_TITLE} style={[styles.title, { color: palette.text }]}>
              {name}
            </Text>
            <Text numberOfLines={1} ellipsizeMode="head" maxFontSizeMultiplier={FONT_SCALE_CAPSULE} style={[styles.sub, { color: palette.textMuted }]}>
              {filePath}
            </Text>
          </View>
          {addedCount !== null || removedCount !== null ? (
            <Text style={styles.headCounts}>
              <Text style={{ color: palette.success }}>{`+${addedCount ?? 0}`}</Text>
              <Text style={{ color: palette.danger }}>{` −${removedCount ?? 0}`}</Text>
            </Text>
          ) : null}
        </View>
      </View>
      <ScrollView
        style={styles.scroll}
        contentContainerStyle={[styles.body, layout.narrow ? styles.bodyNarrow : null, { paddingBottom: insets.bottom + 24 }]}
      >
        {renderBody()}
      </ScrollView>
    </View>
  );
}

const styles = StyleSheet.create({
  screen: { flex: 1 },
  headWrap: { borderBottomWidth: StyleSheet.hairlineWidth },
  head: {
    flexDirection: "row",
    alignItems: "center",
    gap: 8,
    paddingHorizontal: 12,
    paddingBottom: 10,
    paddingTop: 4,
    width: "100%",
    maxWidth: SESSION_MAX_WIDTH,
    alignSelf: "center",
  },
  back: { minWidth: 44, minHeight: 44, alignItems: "center", justifyContent: "center" },
  pressed: { opacity: 0.65 },
  headText: { flex: 1, minWidth: 0 },
  title: { fontFamily: MONO, fontSize: 15.5, fontWeight: "700" },
  sub: { fontFamily: MONO, fontSize: 11.5, marginTop: 2 },
  headCounts: { fontFamily: MONO, fontSize: 12.5, fontWeight: "700", fontVariant: ["tabular-nums"] },
  scroll: { flex: 1 },
  body: { width: "100%", maxWidth: SESSION_MAX_WIDTH, alignSelf: "center", padding: 16 },
  bodyNarrow: { paddingHorizontal: 12 },
  loadingBox: { paddingVertical: 48, alignItems: "center" },
  card: { borderRadius: radius.lg, borderWidth: StyleSheet.hairlineWidth, padding: 18, gap: 10 },
  cardTop: { flexDirection: "row", alignItems: "center", gap: 8 },
  cardTitle: { flex: 1, fontSize: 16, fontWeight: "700" },
  cardBody: { fontSize: 14, lineHeight: 20 },
  retryBtn: { minHeight: 44, borderRadius: radius.pill, paddingHorizontal: 18, alignItems: "center", justifyContent: "center", alignSelf: "flex-start", marginTop: 4 },
  retryText: { fontSize: 14, fontWeight: "600" },
});
