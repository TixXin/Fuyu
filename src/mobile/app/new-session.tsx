import { Redirect, router, useLocalSearchParams } from "expo-router";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { ActivityIndicator, KeyboardAvoidingView, Pressable, ScrollView, StyleSheet, Text, TextInput, View } from "react-native";
import { biometricApproval } from "../src/core/biometricAuth.ts";
import { computerOf, connection, errorCode } from "../src/core/connection.ts";
import { buildSessionRouteParams, firstParam } from "../src/core/routeParams.ts";
import { useConnection } from "../src/core/useConnection.ts";
import { useText } from "../src/i18n/useText.ts";
import { useTheme } from "../src/theme/useTheme.ts";
import { hapticTap } from "../src/ui/haptics.ts";
import { CONTENT_MAX_WIDTH } from "../src/ui/layout.ts";
import { Screen } from "../src/ui/Screen.tsx";
import { StateNotice } from "../src/ui/StateNotice.tsx";
import { NewSessionAgentAndPermissionPicker, NewSessionDirPicker } from "../src/ui/newSession/NewSessionPickers.tsx";
import {
  canSubmitNewSession,
  formatRetrySeconds,
  generateNewSessionClientId,
  NEW_SESSION_ENABLED,
  NEW_SESSION_MAX_TEXT_BYTES,
  newSessionErrorTextKey,
  submitNewSessionGuarded,
  utf8ByteLength,
  type NewSessionLaunchResult,
  type NewSessionPermissionMode,
} from "../src/ui/newSession/newSessionState.ts";
import { useNewSessionOptions } from "../src/ui/newSession/useNewSessionEntry.ts";

export default function NewSessionScreen() {
  const palette = useTheme();
  const t = useText();
  const rawParams = useLocalSearchParams();
  const initialDesktopId = firstParam(rawParams?.desktopId, 128);
  const snap = useConnection();
  const [selectedDesktopId, setSelectedDesktopId] = useState<string | null>(initialDesktopId ?? snap.focusId ?? snap.computers[0]?.id ?? null);
  const computer = useMemo(
    () => computerOf(snap, selectedDesktopId) ?? snap.computers[0] ?? null,
    [snap, selectedDesktopId],
  );
  const desktopId = computer?.id ?? null;
  const online = computer?.state === "online";
  const { options, loading, refresh } = useNewSessionOptions(computer, snap.demo);

  const [dirId, setDirId] = useState<string | null>(null);
  const [provider, setProvider] = useState<string | null>(null);
  const [permissionMode, setPermissionMode] = useState<NewSessionPermissionMode>("default");
  const [text, setText] = useState("");
  const [submitting, setSubmitting] = useState(false);
  const [errorInfo, setErrorInfo] = useState<{ code: string; retryAfterMs?: number; authFailed?: boolean } | null>(null);
  const clientIdRef = useRef<string | null>(null);

  useEffect(() => {
    if (!options) {
      setDirId(null);
      setProvider(null);
      setPermissionMode("default");
      return;
    }
    setDirId((current) => (current && options.dirs.some((d) => d.id === current) ? current : options.dirs[0]?.id ?? null));
    setProvider((current) => (current && options.agents.some((a) => a.provider === current) ? current : options.agents[0]?.provider ?? null));
  }, [options]);

  const activeAgent = useMemo(
    () => options?.agents.find((a) => a.provider === provider) ?? options?.agents[0] ?? null,
    [options, provider],
  );

  useEffect(() => {
    if (activeAgent && !activeAgent.permissionModes.includes(permissionMode)) {
      setPermissionMode(activeAgent.permissionModes[0] ?? "default");
    }
  }, [activeAgent, permissionMode]);

  const tooLong = useMemo(() => utf8ByteLength(text) > NEW_SESSION_MAX_TEXT_BYTES, [text]);
  const canStart = canSubmitNewSession({
    online,
    submitting,
    dirId,
    provider: activeAgent?.provider ?? null,
    text,
    enabled: NEW_SESSION_ENABLED,
  });

  const handleStart = useCallback(async () => {
    if (!canStart || !desktopId || !dirId || !activeAgent) return;
    const client = connection.rpcFor(desktopId);
    if (!client) return;
    hapticTap();
    setSubmitting(true);
    setErrorInfo(null);
    const clientId = clientIdRef.current ?? generateNewSessionClientId();
    clientIdRef.current = clientId;
    try {
      const outcome = await submitNewSessionGuarded({
        enabled: NEW_SESSION_ENABLED,
        online,
        authenticate: (promptMessage, cancelLabel) => biometricApproval.authenticate(promptMessage, cancelLabel),
        promptMessage: t("newSessionAuthPrompt"),
        cancelLabel: t("newSessionAuthCancel"),
        request: (method, payload) => client.request<NewSessionLaunchResult>(method, payload),
        payload: { dirId, provider: activeAgent.provider, text, permissionMode, clientId },
      });
      if (!outcome.ok) {
        if (outcome.reason === "auth-cancelled") setErrorInfo({ code: "AUTH_CANCELLED", authFailed: true });
        return;
      }
      if (outcome.result.accepted) {
        clientIdRef.current = null;
        const pickedDir = options?.dirs.find((item) => item.id === dirId);
        const params = buildSessionRouteParams({
          desktopId,
          provider: outcome.result.provider,
          sessionId: outcome.result.sessionId,
          title: text.trim().slice(0, 60),
          cwd: pickedDir?.path,
          light: "working",
        });
        if (outcome.result.pending) params.pending = "1";
        router.replace({ pathname: "/session", params });
        return;
      }
      clientIdRef.current = null;
      setErrorInfo({ code: outcome.result.errorCode, retryAfterMs: outcome.result.retryAfterMs });
    } catch (failure) {
      const code = errorCode(failure);
      if (code && code !== "TIMEOUT" && code !== "OFFLINE" && code !== "CLOSED") {
        clientIdRef.current = null;
      }
      setErrorInfo({ code: code ?? "FAILED" });
    } finally {
      setSubmitting(false);
    }
  }, [canStart, desktopId, dirId, activeAgent, online, t, text, permissionMode, options]);

  if (!NEW_SESSION_ENABLED || snap.demo) return <Redirect href="/" />;

  const back = () => (router.canGoBack() ? router.back() : router.replace("/"));
  const errorMessage = errorInfo
    ? errorInfo.authFailed
      ? t("newSessionAuthFailed")
      : t(newSessionErrorTextKey(errorInfo.code), { seconds: formatRetrySeconds(errorInfo.retryAfterMs) })
    : null;

  return (
    <Screen title={t("newSessionTitle")} onBack={back}>
      <KeyboardAvoidingView behavior="padding" style={styles.flex}>
        <ScrollView contentContainerStyle={styles.scroll} keyboardShouldPersistTaps="handled">
          {snap.computers.length > 1 ? (
            <View style={styles.section}>
              <Text style={[styles.label, { color: palette.textMuted }]}>{t("newSessionComputer")}</Text>
              <View style={styles.chips}>
                {snap.computers.map((item) => {
                  const selected = item.id === desktopId;
                  return (
                    <Pressable
                      key={item.id}
                      accessibilityRole="button"
                      accessibilityState={{ selected }}
                      accessibilityLabel={item.paired.desktop.name}
                      onPress={() => {
                        hapticTap();
                        clientIdRef.current = null;
                        setSelectedDesktopId(item.id);
                        setErrorInfo(null);
                      }}
                      style={[
                        styles.chip,
                        { backgroundColor: selected ? palette.accent : palette.surface, borderColor: selected ? palette.accent : palette.border },
                      ]}
                    >
                      <Text style={[styles.chipText, { color: selected ? palette.onAccent : palette.text }]}>
                        {item.paired.desktop.name}
                      </Text>
                    </Pressable>
                  );
                })}
              </View>
            </View>
          ) : null}

          {!online ? (
            <StateNotice
              compact
              kind="offline"
              title={t("homeOfflineTitle")}
              body={t("newSessionOfflineHint")}
              action={{ label: t("stateReconnect"), onPress: () => void connection.reconnect(desktopId ?? undefined) }}
            />
          ) : loading && !options ? (
            <StateNotice compact kind="loading" title={t("newSessionLoading")} body={t("newSessionFolderHint")} />
          ) : !options ? (
            <StateNotice
              compact
              kind="no-permission"
              title={t("newSessionUnavailableTitle")}
              body={t("newSessionUnavailableBody")}
              action={{ label: t("newSessionRefreshList"), onPress: () => void refresh() }}
            />
          ) : (
            <>
              <NewSessionDirPicker
                palette={palette}
                dirs={options.dirs}
                selectedId={dirId}
                onSelect={(next) => {
                  clientIdRef.current = null;
                  setDirId(next);
                }}
              />
              <NewSessionAgentAndPermissionPicker
                palette={palette}
                agents={options.agents}
                activeAgent={activeAgent}
                permissionMode={permissionMode}
                onSelectAgent={(next) => {
                  clientIdRef.current = null;
                  setProvider(next);
                }}
                onSelectMode={(next) => {
                  clientIdRef.current = null;
                  setPermissionMode(next);
                }}
              />

              <View style={styles.section}>
                <Text style={[styles.label, { color: palette.textMuted }]}>{t("newSessionPrompt")}</Text>
                <TextInput
                  multiline
                  value={text}
                  onChangeText={(next) => {
                    setText(next);
                    clientIdRef.current = null;
                  }}
                  placeholder={t("newSessionPromptPlaceholder")}
                  placeholderTextColor={palette.subtle}
                  accessibilityLabel={t("newSessionPrompt")}
                  style={[
                    styles.input,
                    { color: palette.text, backgroundColor: palette.surface, borderColor: tooLong ? palette.danger : palette.border },
                  ]}
                />
                {tooLong ? <Text style={[styles.errorText, { color: palette.danger }]}>{t("newSessionPromptTooLong")}</Text> : null}
              </View>

              {errorMessage ? (
                <View style={[styles.errorCard, { backgroundColor: palette.surface, borderColor: palette.danger }]}>
                  <Text style={[styles.errorText, { color: palette.danger }]}>{errorMessage}</Text>
                  <View style={styles.errorActions}>
                    {errorInfo?.code === "DIR_NOT_ALLOWED" || errorInfo?.code === "AGENT_NOT_ALLOWED" ? (
                      <Pressable
                        accessibilityRole="button"
                        accessibilityLabel={t("newSessionRefreshList")}
                        onPress={() => void refresh()}
                        style={[styles.secondaryBtn, { borderColor: palette.border }]}
                      >
                        <Text style={[styles.secondaryBtnText, { color: palette.accent }]}>{t("newSessionRefreshList")}</Text>
                      </Pressable>
                    ) : null}
                    {errorInfo?.code === "SPAWN_FAILED" || errorInfo?.code === "DESKTOP_TOO_OLD" ? (
                      <Pressable
                        accessibilityRole="button"
                        accessibilityLabel={t("newSessionCheckComputer")}
                        onPress={() => router.push("/computers")}
                        style={[styles.secondaryBtn, { borderColor: palette.border }]}
                      >
                        <Text style={[styles.secondaryBtnText, { color: palette.accent }]}>{t("newSessionCheckComputer")}</Text>
                      </Pressable>
                    ) : null}
                  </View>
                </View>
              ) : null}

              <Pressable
                accessibilityRole="button"
                accessibilityLabel={submitting ? t("newSessionStarting") : t("newSessionStart")}
                accessibilityState={{ disabled: !canStart }}
                disabled={!canStart}
                onPress={() => void handleStart()}
                style={({ pressed }) => [
                  styles.submit,
                  { backgroundColor: canStart ? palette.accent : palette.surface, borderColor: canStart ? palette.accent : palette.border },
                  pressed && canStart && styles.pressed,
                ]}
              >
                {submitting ? <ActivityIndicator size="small" color={palette.onAccent} /> : null}
                <Text style={[styles.submitText, { color: canStart ? palette.onAccent : palette.subtle }]}>
                  {submitting ? t("newSessionStarting") : t("newSessionStart")}
                </Text>
              </Pressable>
            </>
          )}
        </ScrollView>
      </KeyboardAvoidingView>
    </Screen>
  );
}

const styles = StyleSheet.create({
  flex: { flex: 1 },
  scroll: { paddingHorizontal: 16, paddingBottom: 36, gap: 18, width: "100%", maxWidth: CONTENT_MAX_WIDTH, alignSelf: "center" },
  section: { gap: 8 },
  label: { fontSize: 13, fontWeight: "700" },
  chips: { flexDirection: "row", flexWrap: "wrap", gap: 8 },
  chip: { minHeight: 44, paddingHorizontal: 14, paddingVertical: 10, borderRadius: 12, borderWidth: 1, justifyContent: "center" },
  chipText: { fontSize: 14, fontWeight: "600" },
  input: { minHeight: 112, padding: 14, borderRadius: 14, borderWidth: 1, fontSize: 15, lineHeight: 22, textAlignVertical: "top" },
  errorCard: { padding: 14, borderRadius: 14, borderWidth: 1, gap: 10 },
  errorText: { fontSize: 13.5, lineHeight: 19 },
  errorActions: { flexDirection: "row", flexWrap: "wrap", gap: 8 },
  secondaryBtn: { minHeight: 44, paddingHorizontal: 14, borderRadius: 10, borderWidth: 1, justifyContent: "center" },
  secondaryBtnText: { fontSize: 13.5, fontWeight: "600" },
  submit: { minHeight: 50, borderRadius: 14, borderWidth: 1, flexDirection: "row", alignItems: "center", justifyContent: "center", gap: 8, paddingHorizontal: 18 },
  submitText: { fontSize: 16, fontWeight: "700" },
  pressed: { opacity: 0.78 },
});
