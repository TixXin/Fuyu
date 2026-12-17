import { Redirect, router, useLocalSearchParams } from "expo-router";
import { useMemo } from "react";
import { FlatList, Platform, Pressable, StyleSheet, Text, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { computerOf } from "../src/core/connection.ts";
import { firstParam, normalizeSessionParams } from "../src/core/routeParams.ts";
import { useConnection } from "../src/core/useConnection.ts";
import { useText } from "../src/i18n/useText.ts";
import { radius } from "../src/theme/tokens.ts";
import { useTheme } from "../src/theme/useTheme.ts";
import { FONT_SCALE_CAPSULE, FONT_SCALE_TITLE } from "../src/ui/fontScale.ts";
import { hapticTap } from "../src/ui/haptics.ts";
import { Icon } from "../src/ui/Icon.tsx";
import { SESSION_MAX_WIDTH, useLayoutMetrics } from "../src/ui/layout.ts";
import { EditCard } from "../src/ui/session/EditCard.tsx";
import { FILE_LIST_RENDER } from "../src/ui/session/editsFileList.ts";
import { shownDir, shownName, shownPath } from "../src/ui/session/editsPath.ts";
import { useEditsTarget } from "../src/ui/session/editsStore.ts";
import { collectSessionEdits, SESSION_EDITS_ENABLED, EDIT_PER_FILE_MAX, type EditScope } from "../src/ui/session/sessionEdits.ts";

const MONO = Platform.select({ ios: "Menlo", default: "monospace" });

export default function SessionEditFileScreen() {
  const palette = useTheme();
  const t = useText();
  const insets = useSafeAreaInsets();
  const layout = useLayoutMetrics();
  const params = useLocalSearchParams();
  const { desktopId: paramDesktopId, provider, sessionId } = normalizeSessionParams(params);
  const fileId = firstParam(params.file, 80) ?? "";
  const scope: EditScope = firstParam(params.scope, 8) === "all" ? "all" : "last";
  const snap = useConnection();
  const { snapshot } = useEditsTarget(paramDesktopId, computerOf(snap, paramDesktopId)?.id ?? null, provider, sessionId);
  const messages = snapshot?.messages ?? null;
  const file = useMemo(() => collectSessionEdits(messages, scope, fileId).files.find((item) => item.id === fileId) ?? null, [messages, scope, fileId]);

  if (!SESSION_EDITS_ENABLED || !provider || !sessionId || !fileId) return <Redirect href="/" />;

  const name = file ? shownName(file.name, file.tag) : t("editsScreenTitle");
  const dir = file ? file.dir : "";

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
            {dir ? (
              <Text numberOfLines={1} ellipsizeMode="head" maxFontSizeMultiplier={FONT_SCALE_CAPSULE} style={[styles.sub, { color: palette.textMuted }]}>
                {shownDir(dir)}
              </Text>
            ) : null}
          </View>
          {file ? (
            <Text style={styles.headCounts}>
              <Text style={{ color: palette.success }}>{`+${file.added}`}</Text>
              <Text style={{ color: palette.danger }}>{` −${file.removed}`}</Text>
            </Text>
          ) : null}
        </View>
      </View>
      <FlatList
        style={styles.scroll}
        data={file?.edits ?? []}
        keyExtractor={(edit) => edit.id}
        renderItem={({ item, index }) => <EditCard edit={item} index={index} path={file?.path ?? ""} tag={file?.tag ?? ""} />}
        initialNumToRender={FILE_LIST_RENDER.initialNumToRender}
        maxToRenderPerBatch={FILE_LIST_RENDER.maxToRenderPerBatch}
        windowSize={FILE_LIST_RENDER.windowSize}
        contentContainerStyle={[styles.body, layout.narrow ? styles.bodyNarrow : null, { paddingBottom: insets.bottom + 24 }]}
        ListHeaderComponent={
          file ? (
            <View style={styles.listHead}>
              <Text selectable style={[styles.fullPath, { color: palette.textMuted }]}>
                {shownPath(file.path, file.tag)}
              </Text>
              {file.full ? (
                <>
                  <Text maxFontSizeMultiplier={FONT_SCALE_CAPSULE} style={[styles.hint, { color: palette.textMuted }]}>
                    {t("editsFullPathLabel")}
                  </Text>
                  <Text selectable style={[styles.fullPath, { color: palette.textMuted }]}>
                    {shownPath(file.full)}
                  </Text>
                </>
              ) : null}
              <Text maxFontSizeMultiplier={FONT_SCALE_CAPSULE} style={[styles.hint, { color: palette.textMuted }]}>
                {t("editsHorizontalHint")}
              </Text>
              {file.moreEdits ? <Text style={[styles.note, { color: palette.wait }]}>{t("editsMoreEdits", { count: EDIT_PER_FILE_MAX })}</Text> : null}
            </View>
          ) : undefined
        }
        ListEmptyComponent={
          file ? undefined : (
            <View style={[styles.card, { backgroundColor: palette.surface, borderColor: palette.border }]}>
              <Text style={[styles.cardTitle, { color: palette.text }]}>{t("editsFileGoneTitle")}</Text>
              <Text style={[styles.cardBody, { color: palette.textMuted }]}>{t("editsFileGoneBody")}</Text>
            </View>
          )
        }
        ListFooterComponent={
          file ? (
            <View style={styles.listFoot}>
              {file.moreEdits ? <Text style={[styles.note, { color: palette.wait }]}>{t("editsMoreEdits", { count: EDIT_PER_FILE_MAX })}</Text> : null}
              {file.truncated ? <Text style={[styles.note, { color: palette.textMuted }]}>{t("editsFileTruncatedNote")}</Text> : null}
              <Text style={[styles.note, styles.foot, { color: palette.subtle }]}>{t("editsToolNote")}</Text>
            </View>
          ) : undefined
        }
      />
    </View>
  );
}

const styles = StyleSheet.create({
  screen: { flex: 1 },
  headWrap: { borderBottomWidth: StyleSheet.hairlineWidth },
  head: { flexDirection: "row", alignItems: "center", gap: 8, paddingHorizontal: 12, paddingBottom: 10, paddingTop: 4, width: "100%", maxWidth: SESSION_MAX_WIDTH, alignSelf: "center" },
  back: { minWidth: 44, minHeight: 44, alignItems: "center", justifyContent: "center" },
  pressed: { opacity: 0.65 },
  headText: { flex: 1, minWidth: 0 },
  title: { fontFamily: MONO, fontSize: 15.5, fontWeight: "700" },
  sub: { fontFamily: MONO, fontSize: 11.5, marginTop: 2 },
  headCounts: { fontFamily: MONO, fontSize: 12.5, fontWeight: "700", fontVariant: ["tabular-nums"] },
  scroll: { flex: 1 },
  body: { width: "100%", maxWidth: SESSION_MAX_WIDTH, alignSelf: "center", padding: 16, gap: 12 },
  bodyNarrow: { paddingHorizontal: 12 },
  listHead: { gap: 12 },
  listFoot: { gap: 12 },
  hint: { fontSize: 12, paddingHorizontal: 4 },
  fullPath: { fontFamily: MONO, fontSize: 12, lineHeight: 17, paddingHorizontal: 4 },
  card: { borderRadius: radius.lg, borderWidth: StyleSheet.hairlineWidth, padding: 18, gap: 8 },
  cardTitle: { fontSize: 16, fontWeight: "700" },
  cardBody: { fontSize: 14, lineHeight: 20 },
  note: { fontSize: 12.5, lineHeight: 18 },
  foot: { textAlign: "center", paddingTop: 4 },
});
