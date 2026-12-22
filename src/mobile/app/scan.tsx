import { CameraView, useCameraPermissions, type BarcodeScanningResult } from "expo-camera";
import { Redirect, router } from "expo-router";
import { StatusBar } from "expo-status-bar";
import { useEffect, useRef, useState } from "react";
import { Alert, Linking, Pressable, ScrollView, StyleSheet, Text, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { PAIRING_PREFIX } from "../src/core/client.ts";
import { connection } from "../src/core/connection.ts";
import { errorKey, useConnection } from "../src/core/useConnection.ts";
import { useText } from "../src/i18n/useText.ts";
import { useTheme } from "../src/theme/useTheme.ts";
import { Icon } from "../src/ui/Icon.tsx";
import { FONT_SCALE_COMPACT_BODY, FONT_SCALE_CONTROL, FONT_SCALE_TITLE } from "../src/ui/fontScale.ts";
import { InputSheet } from "../src/ui/InputSheet.tsx";
import { CONTENT_MAX_WIDTH } from "../src/ui/layout.ts";
import { useFocusTarget } from "../src/ui/useModalFocus.ts";
import { PasteCodeButton } from "../src/ui/PasteCodeButton.tsx";
import { pairWithCode } from "../src/ui/pairWithCode.ts";
import { useScreenGuard } from "../src/ui/useScreenGuard.ts";

const FRAME = 248;

export default function ScanScreen() {
  const t = useText();
  const insets = useSafeAreaInsets();
  const [permission, requestPermission] = useCameraPermissions();
  const palette = useTheme();
  const snap = useConnection();
  const [wrong, setWrong] = useState(false);
  const [pasteOpen, setPasteOpen] = useState(false);
  const guarded = useScreenGuard(true, pasteOpen, () => setPasteOpen(false));
  const handled = useRef(false);
  const pasteTriggerRef = useFocusTarget();
  const busy = snap.pairing;
  useEffect(
    () => () => {
      connection.cancelPairing();
      connection.clearError();
    },
    [],
  );
  const problem = errorKey(snap.pairError);

  const onScanned = ({ data }: BarcodeScanningResult) => {
    if (handled.current) return;
    if (!data.startsWith(PAIRING_PREFIX)) {
      setWrong(true);
      return;
    }
    handled.current = true;
    setWrong(false);
    void pairPasted(data).finally(() => {
      handled.current = false;
    });
  };
  const closeScan = () => {
    connection.cancelPairing();
    router.back();
  };
  const closeSheet = () => {
    connection.cancelPairing();
    setPasteOpen(false);
  };
  const pasteInstead = () => {
    connection.clearError();
    setPasteOpen(true);
  };
  const pairPasted = async (code: string) => {
    if (await pairWithCode(code, t)) router.back();
  };
  const openSettings = () => {
    void Linking.openSettings().catch(() => Alert.alert(t("settingsOpenFailed")));
  };

  if (snap.demo) return <Redirect href="/" />;

  return (
    <View style={styles.screen}>
      <StatusBar style="light" />
      {permission?.granted ? (
        <CameraView style={StyleSheet.absoluteFill} facing="back" barcodeScannerSettings={{ barcodeTypes: ["qr"] }} onBarcodeScanned={onScanned} />
      ) : null}
      <View style={[styles.top, { paddingTop: insets.top + 8 }]}>
        <Pressable accessibilityRole="button" accessibilityLabel={t("cancel")} onPress={closeScan} style={styles.close}>
          <Text maxFontSizeMultiplier={FONT_SCALE_CONTROL} style={styles.closeText}>{t("cancel")}</Text>
        </Pressable>
        <Text accessibilityRole="header" maxFontSizeMultiplier={FONT_SCALE_TITLE} style={styles.title}>
          {t("scanTitle")}
        </Text>
        <View style={styles.close} />
      </View>
      <ScrollView style={styles.middle} contentContainerStyle={styles.middleContent}>
        {permission && !permission.granted ? (
          <View style={styles.ask}>
            <Text maxFontSizeMultiplier={FONT_SCALE_COMPACT_BODY} style={styles.askText}>{permission.canAskAgain ? t("scanNoPermission") : t("scanDeniedHint")}</Text>
            {permission.canAskAgain ? (
              <Pressable accessibilityRole="button" accessibilityLabel={t("scanAllow")} onPress={requestPermission} style={styles.allow}>
                <Text maxFontSizeMultiplier={FONT_SCALE_CONTROL} style={styles.allowText}>{t("scanAllow")}</Text>
              </Pressable>
            ) : (
              <Pressable accessibilityRole="button" accessibilityLabel={t("scanOpenSettings")} onPress={openSettings} style={styles.allow}>
                <Text maxFontSizeMultiplier={FONT_SCALE_CONTROL} style={styles.allowText}>{t("scanOpenSettings")}</Text>
              </Pressable>
            )}
          </View>
        ) : (
          <View style={styles.frame}>
            <View style={[styles.corner, styles.tl]} />
            <View style={[styles.corner, styles.tr]} />
            <View style={[styles.corner, styles.bl]} />
            <View style={[styles.corner, styles.br]} />
          </View>
        )}
        <Text maxFontSizeMultiplier={FONT_SCALE_COMPACT_BODY} style={[styles.hint, wrong || (problem && !pasteOpen) ? styles.wrong : null]}>{busy ? t("homeConnecting") : wrong ? t("errNOT_PAIRING") : problem && !pasteOpen ? t(problem) : t("scanHint")}</Text>
      </ScrollView>
      <View style={[styles.bottom, { paddingBottom: insets.bottom + 24 }]}>
        <Pressable ref={pasteTriggerRef} accessibilityRole="button" accessibilityLabel={t("scanPasteInstead")} onPress={pasteInstead} style={styles.paste}>
          <Icon name="copy" size={16} color="#ffffff" />
          <Text maxFontSizeMultiplier={FONT_SCALE_CONTROL} style={styles.pasteText}>{t("scanPasteInstead")}</Text>
        </Pressable>
      </View>
      <InputSheet
        visible={pasteOpen && guarded}
        title={t("pasteTitle")}
        hint={t("pasteHint")}
        initial=""
        placeholder={t("pastePlaceholder")}
        multiline
        confirm={t("pasteConnect")}
        busy={busy}
        error={problem ? t(problem) : null}
        extra={<PasteCodeButton palette={palette} onText={(code) => void pairPasted(code)} />}
        onSubmit={(code) => void pairPasted(code)}
        onClose={closeSheet}
        returnFocusRef={pasteTriggerRef}
      />
    </View>
  );
}

const corner = { position: "absolute" as const, width: 34, height: 34, borderColor: "#ffffff" };

const styles = StyleSheet.create({
  screen: { flex: 1, backgroundColor: "#000000" },
  top: { flexDirection: "row", alignItems: "center", justifyContent: "space-between", paddingHorizontal: 16, width: "100%", maxWidth: CONTENT_MAX_WIDTH, alignSelf: "center" },
  close: { minWidth: 64, minHeight: 44, justifyContent: "center" },
  closeText: { color: "#ffffff", fontSize: 16, fontWeight: "600" },
  title: { color: "#ffffff", fontSize: 17, fontWeight: "700", flexShrink: 1, textAlign: "center" },
  middle: { flex: 1, width: "100%", maxWidth: CONTENT_MAX_WIDTH, alignSelf: "center" },
  middleContent: { flexGrow: 1, alignItems: "center", justifyContent: "center", gap: 22, paddingHorizontal: 32, paddingVertical: 16 },
  frame: { width: FRAME, height: FRAME },
  corner,
  tl: { top: 0, left: 0, borderTopWidth: 4, borderLeftWidth: 4, borderTopLeftRadius: 18 },
  tr: { top: 0, right: 0, borderTopWidth: 4, borderRightWidth: 4, borderTopRightRadius: 18 },
  bl: { bottom: 0, left: 0, borderBottomWidth: 4, borderLeftWidth: 4, borderBottomLeftRadius: 18 },
  br: { bottom: 0, right: 0, borderBottomWidth: 4, borderRightWidth: 4, borderBottomRightRadius: 18 },
  hint: { color: "rgba(255,255,255,0.85)", fontSize: 14, textAlign: "center", lineHeight: 20 },
  wrong: { color: "#ffcd3c" },
  ask: { alignItems: "center", gap: 16 },
  askText: { color: "#ffffff", fontSize: 15, textAlign: "center", lineHeight: 22 },
  allow: { minHeight: 44, paddingHorizontal: 22, paddingVertical: 10, borderRadius: 22, backgroundColor: "#ffffff", alignItems: "center", justifyContent: "center" },
  allowText: { color: "#111111", fontSize: 15, fontWeight: "600" },
  bottom: { alignItems: "center" },
  paste: { flexDirection: "row", alignItems: "center", gap: 8, minHeight: 44, paddingHorizontal: 18, paddingVertical: 10, borderRadius: 22, backgroundColor: "rgba(255,255,255,0.16)" },
  pasteText: { color: "#ffffff", fontSize: 15, fontWeight: "600" },
});
