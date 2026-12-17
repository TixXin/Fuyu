import { useCallback, useEffect, useMemo, useRef, useState, type ComponentRef, type ReactNode } from "react";
import { AccessibilityInfo, Pressable, StyleSheet, Text, TextInput, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { insertQuickReplyAtSelection, type QuickReplyItem } from "../../core/quickReplies.ts";
import type { DraftAttachment } from "../../core/sessionAttachments.ts";
import { applySlashCommand, detectSlashQuery, filterSlashCommands, type SlashCommandItem } from "../../core/slashCommands.ts";
import { useLang, useText } from "../../i18n/useText.ts";
import { useTheme } from "../../theme/useTheme.ts";
import { FONT_SCALE_COMPACT_BODY, FONT_SCALE_CONTROL } from "../fontScale.ts";
import { hapticError, hapticSuccess, hapticWarn } from "../haptics.ts";
import { Icon } from "../Icon.tsx";
import { announcePolite } from "../useStatusAnnouncements.ts";
import { AttachmentStrip } from "./AttachmentStrip.tsx";
import { composerDrafts } from "./composerDraft.ts";
import { PrimaryButton } from "./PrimaryButton.tsx";
import { primaryAction, type PrimaryAction } from "./primaryAction.ts";
import { QuickReplyBar } from "./QuickReplyBar.tsx";
import { SlashCommandMenu } from "./SlashCommandMenu.tsx";
import { useStopGuard } from "./useStopGuard.ts";
import { useVoiceInput } from "./useVoiceInput.ts";
import { VoiceBar } from "./VoiceBar.tsx";
import { VoiceConsentModal } from "./VoiceConsentModal.tsx";
import { insertTranscriptAtSelection, type TextSelection } from "./voiceMachine.ts";
import { VoiceTriggerButton } from "./VoiceTriggerButton.tsx";

type Props = {
  placeholder: string;
  disabledText: string | null;
  stopOnly?: boolean;
  hint?: string | null;
  attachmentProblem?: string | null;
  lockedQueue?: boolean;
  lockedAction?: { label: string; busy?: boolean; onPress: () => void } | null;
  accessory?: ReactNode;
  quickReplies?: readonly QuickReplyItem[];
  onManageQuickReplies?: () => void;
  slashCommands?: readonly SlashCommandItem[];
  canAttach?: boolean;
  attachments?: readonly DraftAttachment[];
  onAttachPress?: () => void;
  onRemoveAttachment?: (id: string) => void;
  onPreviewAttachment?: (item: DraftAttachment) => void;
  working?: boolean;
  online?: boolean;
  sessionKey?: string;
  onStop?: () => Promise<string | null>;
  onSend: (text: string) => Promise<string | null>;
};

export function Composer({
  placeholder,
  disabledText,
  stopOnly = false,
  hint = null,
  attachmentProblem = null,
  lockedQueue = false,
  lockedAction = null,
  accessory,
  quickReplies = [],
  onManageQuickReplies,
  slashCommands = [],
  canAttach = false,
  attachments = [],
  onAttachPress,
  onRemoveAttachment,
  onPreviewAttachment,
  working = false,
  online = true,
  sessionKey = "",
  onStop,
  onSend,
}: Props) {
  const palette = useTheme();
  const t = useText();
  const lang = useLang();
  const insets = useSafeAreaInsets();
  const [value, setValue] = useState(() => composerDrafts.get(sessionKey));
  const valueKey = useRef(sessionKey);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const [stopSent, setStopSent] = useState(false);
  const [focused, setFocused] = useState(false);
  const [inputKey, setInputKey] = useState(0);
  const focusedRef = useRef(false);
  const refocusRef = useRef(false);
  const sentRef = useRef<{ text: string; at: number; handled: boolean } | null>(null);
  const [selection, setSelection] = useState<TextSelection | null>(null);
  const [dismissedSlash, setDismissedSlash] = useState(false);
  const selectionRef = useRef<TextSelection | null>(null);
  const inputRef = useRef<ComponentRef<typeof TextInput>>(null);

  useEffect(() => {
    if (valueKey.current !== sessionKey) {
      valueKey.current = sessionKey;
      setValue(composerDrafts.get(sessionKey));
      return;
    }
    composerDrafts.set(sessionKey, value);
  }, [value, sessionKey]);

  const handleChangeText = useCallback((next: string) => {
    const sent = sentRef.current;
    if (sent && next.replace(/\s/g, "") === sent.text.replace(/\s/g, "") && Date.now() - sent.at < 800) {
      if (!sent.handled) {
        sent.handled = true;
        refocusRef.current = focusedRef.current;
        setValue("");
        setInputKey((k) => k + 1);
      }
      return;
    }
    sentRef.current = null;
    setValue(next);
    setDismissedSlash(false);
  }, []);

  const insertVoiceText = useCallback((transcript: string) => {
    setDismissedSlash(false);
    setValue((prev) => {
      const next = insertTranscriptAtSelection(prev, selectionRef.current, transcript);
      const cursor = { start: next.cursor, end: next.cursor };
      selectionRef.current = cursor;
      setSelection(cursor);
      return next.text;
    });
  }, []);

  const insertQuickReply = useCallback((replyText: string) => {
    setDismissedSlash(false);
    setValue((prev) => {
      const next = insertQuickReplyAtSelection(prev, selectionRef.current, replyText);
      const cursor = { start: next.cursor, end: next.cursor };
      selectionRef.current = cursor;
      setSelection(cursor);
      return next.text;
    });
    inputRef.current?.focus();
  }, []);

  const quickSend = useCallback(
    async (replyText: string) => {
      const clean = replyText.trim();
      if (busy || !clean || disabledText) return;
      setBusy(true);
      setProblem(null);
      setStopSent(false);
      const failure = await onSend(clean);
      setBusy(false);
      if (failure) {
        hapticError();
        setProblem(failure);
        announcePolite(t("a11ySendFailed", { reason: failure }));
      } else {
        hapticSuccess();
        announcePolite(t("quickReplySent"));
      }
    },
    [busy, disabledText, onSend, t],
  );

  const slashMatch = useMemo(() => (disabledText ? null : detectSlashQuery(value, selection)), [disabledText, value, selection]);
  const filteredSlash = useMemo(
    () => (slashMatch && !dismissedSlash ? filterSlashCommands(slashCommands, slashMatch.query, lang) : []),
    [slashMatch, dismissedSlash, slashCommands, lang],
  );
  const showSlashMenu = !disabledText && filteredSlash.length > 0;

  const selectSlashCommand = useCallback(
    (cmd: SlashCommandItem) => {
      if (!slashMatch) return;
      const next = applySlashCommand(value, slashMatch, cmd.name);
      const cursor = { start: next.cursor, end: next.cursor };
      selectionRef.current = cursor;
      setSelection(cursor);
      setValue(next.text);
      setDismissedSlash(false);
      inputRef.current?.focus();
    },
    [slashMatch, value],
  );

  const voice = useVoiceInput({
    sessionKey,
    disabled: Boolean(disabledText),
    onInsertText: insertVoiceText,
  });

  const hasText = value.trim().length > 0;
  const hasAttachments = attachments.length > 0;
  const action = primaryAction({
    hasText,
    hasAttachments,
    working,
    canStop: Boolean(onStop),
    canVoice: voice.available,
    locked: Boolean(disabledText),
    stopOnly,
  });
  const stopGuarded = useStopGuard(action, sessionKey);
  const voiceActive = voice.state.phase === "requesting" || voice.state.phase === "listening" || voice.state.phase === "processing";

  useEffect(() => {
    setProblem(null);
    setStopSent(false);
    setDismissedSlash(false);
    setSelection(null);
    selectionRef.current = null;
  }, [sessionKey]);

  useEffect(() => {
    if (inputKey === 0 || !refocusRef.current) return;
    refocusRef.current = false;
    inputRef.current?.focus();
  }, [inputKey]);

  useEffect(() => {
    if (!working || !online) setStopSent(false);
  }, [working, online]);

  const press = async (next: PrimaryAction) => {
    if (busy) return;
    if (next === "stop" && (!online || stopGuarded)) return;
    const typed = value;
    setBusy(true);
    setProblem(null);
    if (next !== "stop") setStopSent(false);
    const failure = next === "stop" ? await onStop?.() : next === "send" || next === "queue" ? await onSend(value.trim()) : null;
    setBusy(false);
    if (failure) {
      hapticError();
      setProblem(failure);
      announcePolite(t("a11ySendFailed", { reason: failure }));
    } else if (next === "stop") {
      hapticWarn();
      setStopSent(true);
      AccessibilityInfo.announceForAccessibility(t("composerStopSent"));
    } else {
      hapticSuccess();
      setValue("");
      sentRef.current = typed ? { text: typed, at: Date.now(), handled: false } : null;
      setSelection(null);
      selectionRef.current = null;
      setDismissedSlash(false);
    }
  };

  const stopNotice = stopSent && working && online ? t("composerStopSent") : null;
  const activeProblem = problem ?? attachmentProblem;
  const note = activeProblem ?? disabledText ?? stopNotice ?? (action === "queue" ? t("composerQueueHint") : hint);
  const showSecondaryMic = voice.available && !disabledText && (hasText || hasAttachments);

  return (
    <View style={[styles.wrap, { paddingBottom: Math.max(insets.bottom, 10), backgroundColor: palette.background, borderTopColor: palette.border }]}>
      {showSlashMenu ? (
        <SlashCommandMenu
          commands={filteredSlash}
          onSelect={selectSlashCommand}
          onDismiss={() => setDismissedSlash(true)}
        />
      ) : null}
      {voice.available ? (
        <VoiceBar
          state={voice.state}
          liveText={voice.liveText}
          onStop={voice.onTapToggle}
          onCancel={voice.onCancel}
          onRetry={voice.onTapToggle}
          onDismiss={voice.onDismissError}
          onOpenSettings={voice.onOpenSettings}
          onToggleLocale={voice.onToggleLocale}
        />
      ) : null}
      {note ? (
        <View style={styles.noteRow}>
          <Text style={[styles.note, { color: activeProblem ? palette.danger : palette.textMuted }]}>{note}</Text>
          {lockedAction && !activeProblem && !disabledText ? (
            <Pressable
              accessibilityRole="button"
              accessibilityLabel={lockedAction.label}
              accessibilityState={{ disabled: lockedAction.busy === true, busy: lockedAction.busy === true }}
              disabled={lockedAction.busy === true}
              onPress={lockedAction.onPress}
              style={({ pressed }) => [
                styles.noteBtn,
                { borderColor: palette.border, backgroundColor: palette.surface, opacity: lockedAction.busy ? 0.55 : pressed ? 0.75 : 1 },
              ]}
            >
              <Text maxFontSizeMultiplier={FONT_SCALE_CONTROL} style={[styles.noteBtnText, { color: palette.text }]}>
                {lockedAction.label}
              </Text>
            </Pressable>
          ) : null}
        </View>
      ) : null}
      {disabledText ? null : accessory}
      {!disabledText && !showSlashMenu && quickReplies.length > 0 ? (
        <QuickReplyBar
          items={quickReplies}
          disabled={busy}
          onInsert={insertQuickReply}
          onQuickSend={(text) => void quickSend(text)}
          onManage={onManageQuickReplies}
        />
      ) : null}
      {!disabledText && hasAttachments && onPreviewAttachment && onRemoveAttachment ? (
        <AttachmentStrip items={attachments} disabled={busy} onPreview={onPreviewAttachment} onRemove={onRemoveAttachment} />
      ) : null}
      <View style={styles.row}>
        {canAttach && !disabledText && onAttachPress ? (
          <Pressable
            accessibilityRole="button"
            accessibilityLabel={t("attachAdd")}
            disabled={busy}
            onPress={onAttachPress}
            style={({ pressed }) => [
              styles.attachBtn,
              { backgroundColor: palette.surface, borderColor: palette.border, opacity: busy ? 0.5 : pressed ? 0.72 : 1 },
            ]}
          >
            <Icon name="plus" size={20} color={palette.text} />
          </Pressable>
        ) : null}
        <TextInput
          key={inputKey}
          ref={inputRef}
          value={value}
          onChangeText={handleChangeText}
          onFocus={() => {
            focusedRef.current = true;
            setFocused(true);
          }}
          onBlur={() => {
            focusedRef.current = false;
            setFocused(false);
          }}
          onSelectionChange={(event) => {
            selectionRef.current = event.nativeEvent.selection;
            setSelection(event.nativeEvent.selection);
          }}
          editable={!disabledText}
          multiline
          placeholder={placeholder}
          placeholderTextColor={palette.subtle}
          maxFontSizeMultiplier={FONT_SCALE_COMPACT_BODY}
          style={[styles.input, { color: palette.text, backgroundColor: palette.surface, borderColor: focused && !disabledText ? palette.ink : palette.border }]}
        />
        {showSecondaryMic ? (
          <VoiceTriggerButton
            state={voice.state}
            screenReader={voice.screenReader}
            disabled={busy || Boolean(disabledText)}
            secondary
            onPressIn={voice.onPressIn}
            onPressOut={voice.onPressOut}
            onSlideMove={voice.onSlideMove}
            onTapToggle={voice.onTapToggle}
          />
        ) : null}
        {action === "voice" || (!showSecondaryMic && voiceActive) ? (
          <VoiceTriggerButton
            state={voice.state}
            screenReader={voice.screenReader}
            disabled={busy || Boolean(disabledText)}
            onPressIn={voice.onPressIn}
            onPressOut={voice.onPressOut}
            onSlideMove={voice.onSlideMove}
            onTapToggle={voice.onTapToggle}
          />
        ) : (
          <PrimaryButton action={action} busy={busy} online={online} guarded={stopGuarded} lockedQueue={lockedQueue} onPress={(next) => void press(next)} />
        )}
      </View>
      {voice.available ? (
        <VoiceConsentModal open={voice.consentVisible} onAllow={voice.onAcceptConsent} onDecline={voice.onDeclineConsent} />
      ) : null}
    </View>
  );
}

const styles = StyleSheet.create({
  wrap: { borderTopWidth: StyleSheet.hairlineWidth, paddingHorizontal: 12, paddingTop: 10, gap: 6 },
  noteRow: { flexDirection: "row", flexWrap: "wrap", alignItems: "center", justifyContent: "space-between", gap: 8, paddingHorizontal: 4 },
  note: { flex: 1, flexShrink: 1, minWidth: 160, fontSize: 12.5, lineHeight: 17 },
  noteBtn: { minHeight: 44, minWidth: 44, paddingHorizontal: 12, paddingVertical: 8, borderRadius: 22, borderWidth: StyleSheet.hairlineWidth, alignItems: "center", justifyContent: "center" },
  noteBtnText: { fontSize: 12.5, fontWeight: "600" },
  row: { flexDirection: "row", alignItems: "flex-end", gap: 8 },
  attachBtn: { width: 44, height: 44, borderRadius: 22, borderWidth: StyleSheet.hairlineWidth, alignItems: "center", justifyContent: "center" },
  input: { flex: 1, minHeight: 44, maxHeight: 140, borderRadius: 22, borderWidth: StyleSheet.hairlineWidth, paddingHorizontal: 16, paddingTop: 12, paddingBottom: 12, fontSize: 15 },
});
