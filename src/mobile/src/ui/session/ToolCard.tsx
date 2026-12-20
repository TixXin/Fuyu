import * as Clipboard from "expo-clipboard";
import { useEffect, useMemo, useState, type ReactNode } from "react";
import { ActivityIndicator, Platform, Pressable, ScrollView, StyleSheet, Text, View } from "react-native";
import { useText } from "../../i18n/useText.ts";
import type { Palette } from "../../theme/tokens.ts";
import { useTheme } from "../../theme/useTheme.ts";
import { Icon } from "../Icon.tsx";
import { useFocusTarget } from "../useModalFocus.ts";
import type { ToolBlock } from "./MessageView.tsx";
import { DiffLines } from "./DiffLines.tsx";
import { ToolOutputModal } from "./ToolOutputModal.tsx";
import { blockDiff, toolCounts } from "./diffView.ts";
import { prettyInput, toolLabel, toolVerbKey } from "./toolLabel.ts";
import { canExpandOnWifi, INLINE_FULL_PREVIEW_CHARS, toolOutputErrorKey } from "./toolOutput.ts";
import { useToolOutput } from "./useToolOutput.tsx";

const MONO = Platform.select({ ios: "Menlo", default: "monospace" });
const OUTPUT_LIMIT = 3000;
const DIFF_LIMIT = 80;
const COPIED_MS = 1500;

function StatusMark({ block, palette }: { block: ToolBlock; palette: Palette }) {
  if (!block.result) return <View style={[styles.dot, { backgroundColor: palette.run }]} />;
  return block.result.isError ? <Icon name="close" size={14} color={palette.danger} /> : <Icon name="check" size={14} color={palette.subtle} />;
}

function Section({ title, right, children, palette }: { title: string; right?: ReactNode; children: ReactNode; palette: Palette }) {
  return (
    <View style={styles.section}>
      <View style={styles.sectionHead}>
        <Text style={[styles.sectionTitle, { color: palette.textMuted }]}>{title}</Text>
        {right}
      </View>
      <ScrollView nestedScrollEnabled style={[styles.scroll, { backgroundColor: palette.background }]} contentContainerStyle={styles.scrollInner}>
        {children}
      </ScrollView>
    </View>
  );
}

export function ToolCard({ block }: { block: ToolBlock }) {
  const palette = useTheme();
  const t = useText();
  const toolOutput = useToolOutput();
  const [open, setOpen] = useState(false);
  const [all, setAll] = useState(false);
  const sheetTriggerRef = useFocusTarget();
  const [sheetOpen, setSheetOpen] = useState(false);
  const [copied, setCopied] = useState(false);
  const [refetching, setRefetching] = useState(false);
  const [missingCallId, setMissingCallId] = useState(false);
  const label = useMemo(() => {
    const found = toolLabel(block.name, block.input, block.result);
    const path = block.edit?.path.split(/[\\/]/).filter(Boolean).at(-1);
    return found.target || !path ? found : { ...found, verb: found.verb ?? "toolEdited", target: path };
  }, [block.name, block.input, block.edit, block.result]);
  const editing = label.verb === "toolEdited" || label.verb === "toolWrote" || Boolean(block.edit);
  const diff = useMemo(() => (editing ? blockDiff(block) : null), [editing, block]);
  const counts = useMemo(() => (editing ? toolCounts(block) : null), [editing, block]);
  const callId = block.result?.callId;
  const entry = callId ? toolOutput.getEntry(callId) : undefined;
  const loaded = entry?.status === "loaded" ? entry.data : null;
  const output = loaded ? loaded.output : (block.result?.output ?? "");
  const inlineLimit = loaded ? INLINE_FULL_PREVIEW_CHARS : OUTPUT_LIMIT;
  const shown = loaded ? output.slice(0, inlineLimit) : all ? output : output.slice(0, OUTPUT_LIMIT);
  const largeLoaded = Boolean(loaded && loaded.output.length > INLINE_FULL_PREVIEW_CHARS);
  const running = !block.result;
  const verbKey = toolVerbKey(label.verb, running);
  const title = verbKey ? t(verbKey) : running && label.name ? t("workingToolOther", { name: label.name }) : label.name || t("sessionOutput");
  const fullTitle = label.target ? `${title} · ${label.target}` : title;
  const failed = block.result?.isError === true;

  useEffect(() => {
    if (!copied) return undefined;
    const timer = setTimeout(() => setCopied(false), COPIED_MS);
    return () => clearTimeout(timer);
  }, [copied]);

  const copyOutput = async () => {
    await Clipboard.setStringAsync(output);
    setCopied(true);
  };

  const loadFull = async () => {
    if (!callId) {
      setMissingCallId(true);
      return;
    }
    const data = await toolOutput.fetchFull(callId);
    if (data && data.output.length > INLINE_FULL_PREVIEW_CHARS) setSheetOpen(true);
  };

  const refetchFull = async () => {
    if (!callId || refetching) return;
    setRefetching(true);
    try {
      await toolOutput.fetchFull(callId, { force: true });
    } finally {
      setRefetching(false);
    }
  };

  const errorReason = missingCallId ? "unsupportedProvider" : entry?.status === "error" ? entry.reason : null;
  const showWifiRefetch = Boolean(loaded && callId && canExpandOnWifi(loaded, toolOutput.link));

  return (
    <View style={[styles.card, { backgroundColor: palette.group, borderColor: failed ? palette.danger : "transparent" }]}>
      <Pressable accessibilityRole="button" accessibilityState={{ expanded: open }} onPress={() => setOpen(!open)} style={styles.head}>
        <StatusMark block={block} palette={palette} />
        <Text numberOfLines={1} style={[styles.headText, { color: palette.text }]}>
          <Text style={styles.verb}>{title}</Text>
          {label.target ? <Text style={[styles.target, { color: palette.textMuted }]}>{`  ${label.target}`}</Text> : null}
        </Text>
        {counts ? (
          <Text style={styles.counts}>
            <Text style={{ color: palette.success }}>{`+${counts.added}`}</Text>
            <Text style={{ color: palette.danger }}>{` −${counts.removed}`}</Text>
          </Text>
        ) : null}
        <Icon name={open ? "down" : "right"} size={14} color={palette.subtle} />
      </Pressable>
      {open ? (
        <View style={styles.body}>
          {diff ? (
            <Section title={t("sessionInput")} palette={palette}>
              <DiffLines lines={diff} limit={DIFF_LIMIT} />
            </Section>
          ) : block.input ? (
            <Section title={t("sessionInput")} palette={palette}>
              <Text selectable style={[styles.mono, { color: palette.text }]}>
                {prettyInput(block.input)}
              </Text>
            </Section>
          ) : null}
          {block.result ? (
            <Section
              title={t("sessionOutput")}
              palette={palette}
              right={
                output.trim() ? (
                  <Pressable
                    accessibilityRole="button"
                    accessibilityLabel={`${fullTitle}，${t("toolOutputCopyAll")}`}
                    onPress={() => void copyOutput()}
                    style={styles.copyInline}
                  >
                    <Icon name={copied ? "check" : "copy"} size={12} color={palette.textMuted} />
                    <Text style={[styles.copyInlineText, { color: palette.textMuted }]}>{copied ? t("mdCopied") : t("mdCopy")}</Text>
                  </Pressable>
                ) : null
              }
            >
              <Text selectable style={[styles.mono, { color: failed ? palette.danger : palette.text }]}>
                {shown.trim() || t("sessionNoOutput")}
              </Text>
            </Section>
          ) : null}
          {!loaded && output.length > OUTPUT_LIMIT && !all ? (
            <Pressable accessibilityRole="button" accessibilityLabel={t("sessionShowAll", { count: output.length })} onPress={() => setAll(true)} style={styles.showAllBtn}>
              <Text style={[styles.link, { color: palette.textMuted }]}>{t("sessionShowAll", { count: output.length })}</Text>
            </Pressable>
          ) : null}
          {loaded && largeLoaded ? (
            <Pressable
              ref={sheetTriggerRef}
              accessibilityRole="button"
              accessibilityLabel={`${fullTitle}，${t("toolOutputOpenSheet", { kb: loaded.shownKb })}`}
              onPress={() => setSheetOpen(true)}
              style={[styles.actionBtn, { backgroundColor: palette.fill }]}
            >
              <Text style={[styles.actionText, { color: palette.text }]}>{t("toolOutputOpenSheet", { kb: loaded.shownKb })}</Text>
            </Pressable>
          ) : null}
          {loaded?.notice ? (
            <View style={styles.noticeRow}>
              <Text style={[styles.note, styles.noticeText, { color: palette.subtle }]}>
                {t(loaded.notice.kind === "relayCapped" ? "toolOutputRelayCut" : "toolOutputDirectCut", { kb: loaded.notice.kb })}
              </Text>
              {showWifiRefetch ? (
                <Pressable
                  accessibilityRole="button"
                  disabled={refetching}
                  hitSlop={8}
                  onPress={() => void refetchFull()}
                  style={[styles.retryBtn, { backgroundColor: palette.fill }]}
                >
                  {refetching ? (
                    <ActivityIndicator size="small" color={palette.text} />
                  ) : (
                    <Text style={[styles.retryText, { color: palette.text }]}>{t("toolOutputRefetch")}</Text>
                  )}
                </Pressable>
              ) : null}
            </View>
          ) : null}
          {!loaded && block.result?.truncated ? (
            toolOutput.canFetchFull ? (
              entry?.status === "loading" ? (
                <View style={styles.loadingRow}>
                  <ActivityIndicator size="small" color={palette.textMuted} />
                  <Text style={[styles.note, { color: palette.textMuted }]}>{t("toolOutputLoading")}</Text>
                </View>
              ) : errorReason ? (
                <View style={styles.noticeRow}>
                  <Text style={[styles.note, styles.noticeText, { color: palette.danger }]}>{t(toolOutputErrorKey(errorReason))}</Text>
                  {callId ? (
                    <Pressable
                      accessibilityRole="button"
                      hitSlop={8}
                      onPress={() => void loadFull()}
                      style={[styles.retryBtn, { backgroundColor: palette.fill }]}
                    >
                      <Text style={[styles.retryText, { color: palette.text }]}>{t("toolOutputRetry")}</Text>
                    </Pressable>
                  ) : null}
                </View>
              ) : (
                <Pressable
                  accessibilityRole="button"
                  onPress={() => void loadFull()}
                  style={[styles.actionBtn, { backgroundColor: palette.fill }]}
                >
                  <Text style={[styles.actionText, { color: palette.text }]}>{t("toolOutputLoad")}</Text>
                </Pressable>
              )
            ) : (
              <Text style={[styles.note, { color: palette.subtle }]}>{t("sessionOutputCut")}</Text>
            )
          ) : null}
        </View>
      ) : null}
      {sheetOpen && loaded ? (
        <ToolOutputModal
          title={fullTitle}
          failed={failed}
          data={loaded}
          currentLink={toolOutput.link}
          refetching={refetching}
          onRefetch={showWifiRefetch ? () => void refetchFull() : undefined}
          onClose={() => setSheetOpen(false)}
          returnFocusRef={sheetTriggerRef}
        />
      ) : null}
    </View>
  );
}

const styles = StyleSheet.create({
  card: { borderRadius: 12, borderWidth: StyleSheet.hairlineWidth },
  head: { flexDirection: "row", alignItems: "center", gap: 8, paddingHorizontal: 10, minHeight: 44 },
  dot: { width: 7, height: 7, borderRadius: 4, marginHorizontal: 3.5 },
  headText: { flex: 1, minWidth: 0, fontSize: 13 },
  verb: { fontWeight: "700" },
  target: { fontFamily: MONO, fontSize: 12 },
  counts: { fontFamily: MONO, fontSize: 11.5, fontWeight: "700" },
  body: { paddingHorizontal: 10, paddingBottom: 10, gap: 8 },
  section: { gap: 4 },
  sectionHead: { flexDirection: "row", alignItems: "center", justifyContent: "space-between", gap: 8 },
  sectionTitle: { fontSize: 11.5, fontWeight: "700" },
  copyInline: { flexDirection: "row", alignItems: "center", gap: 4, minHeight: 44, paddingHorizontal: 8 },
  copyInlineText: { fontSize: 11.5, fontWeight: "600" },
  scroll: { maxHeight: 240, borderRadius: 8 },
  scrollInner: { padding: 8 },
  mono: { fontFamily: MONO, fontSize: 12, lineHeight: 17 },
  showAllBtn: { alignSelf: "flex-start", minHeight: 44, justifyContent: "center" },
  link: { fontSize: 12.5, fontWeight: "700" },
  note: { fontSize: 12, lineHeight: 17 },
  loadingRow: { flexDirection: "row", alignItems: "center", gap: 8, minHeight: 36 },
  noticeRow: { flexDirection: "row", alignItems: "center", gap: 8 },
  noticeText: { flex: 1, minWidth: 0 },
  actionBtn: { minHeight: 44, borderRadius: 12, paddingHorizontal: 14, paddingVertical: 8, alignItems: "center", justifyContent: "center" },
  actionText: { fontSize: 13, fontWeight: "600" },
  retryBtn: { minHeight: 44, borderRadius: 12, paddingHorizontal: 14, paddingVertical: 8, alignItems: "center", justifyContent: "center" },
  retryText: { fontSize: 12.5, fontWeight: "700" },
});
