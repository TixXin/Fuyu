import { router } from "expo-router";
import { useEffect, useState } from "react";
import { Alert, View } from "react-native";
import { connection } from "../../src/core/connection.ts";
import { discoverySupported, useFoundDesktops } from "../../src/core/discovery.ts";
import { errorKey, linkKey, useConnection } from "../../src/core/useConnection.ts";
import { useLang, useText } from "../../src/i18n/useText.ts";
import { useTheme } from "../../src/theme/useTheme.ts";
import { EmptyHome, type FoundComputer } from "../../src/ui/home/EmptyHome.tsx";
import type { FoundChoice } from "../../src/ui/home/FoundComputers.tsx";
import { resolveSingleOfflineNotice } from "../../src/ui/home/homeState.ts";
import { PairedHome } from "../../src/ui/home/PairedHome.tsx";
import { InputSheet } from "../../src/ui/InputSheet.tsx";
import { PasteCodeButton } from "../../src/ui/PasteCodeButton.tsx";
import { pairWithCode } from "../../src/ui/pairWithCode.ts";
import { useScreenGuard } from "../../src/ui/useScreenGuard.ts";

function hostOf(url: string | undefined): string {
  return /^wss?:\/\/([^/:]+)/.exec(url ?? "")?.[1] ?? "";
}

export default function SessionsScreen() {
  const t = useText();
  const lang = useLang();
  const palette = useTheme();
  const snap = useConnection();
  const [pasteOpen, setPasteOpen] = useState(false);
  const [renameOpen, setRenameOpen] = useState(false);
  const guarded = useScreenGuard(pasteOpen, pasteOpen, () => setPasteOpen(false));
  const busy = snap.pairing && !snap.paired;
  const problem = errorKey(snap.error);
  const found = useFoundDesktops(snap.loaded && !snap.paired && !snap.demo);
  const [pickedKey, setPickedKey] = useState<string | null>(null);
  const [askedFound, setAskedFound] = useState(false);
  const target = found.find((item) => item.key === pickedKey) ?? found[0];

  useEffect(() => {
    if (!busy) setAskedFound(false);
  }, [busy]);

  useEffect(() => {
    if (pasteOpen && snap.paired) setPasteOpen(false);
  }, [pasteOpen, snap.paired]);

  const scan = () => {
    if (snap.demo) {
      Alert.alert(t("demoModeTitle"), t("demoNotAvailable"), [
        { text: t("demoGotIt"), style: "cancel" },
        {
          text: t("demoExit"),
          onPress: () => {
            connection.exitDemo();
            router.replace("/");
          },
        },
      ]);
      return;
    }
    connection.clearError();
    router.push("/scan");
  };
  const pasteFlow = () => {
    connection.clearError();
    setPasteOpen(true);
  };
  const settings = () => router.push("/settings");

  if (!snap.loaded) return <View style={{ flex: 1, backgroundColor: palette.background }} />;

  const sheets = (
    <>
      <InputSheet
        visible={pasteOpen && guarded}
        title={t("pasteTitle")}
        hint={t("pasteHint")}
        initial=""
        placeholder={t("pastePlaceholder")}
        multiline
        confirm={t("pasteConnect")}
        busy={busy}
        error={pasteOpen && problem ? t(problem) : null}
        extra={<PasteCodeButton palette={palette} onText={(code) => void pairWithCode(code, t)} />}
        onSubmit={(code) => void pairWithCode(code, t)}
        onClose={() => setPasteOpen(false)}
      />
      <InputSheet
        visible={renameOpen}
        title={t("renameTitle")}
        hint={t("renameHint")}
        initial={snap.deviceName ?? ""}
        confirm={t("save")}
        onSubmit={(name) => {
          setRenameOpen(false);
          void connection.rename(name);
        }}
        onClose={() => setRenameOpen(false)}
      />
    </>
  );

  if (snap.paired?.onboarded) {
    return (
      <>
        <PairedHome snap={snap} onScan={scan} />
        {sheets}
      </>
    );
  }

  const showFound = !snap.paired && Boolean(target) && (!busy || askedFound);
  const choices: FoundChoice[] = showFound
    ? (busy ? found.filter((item) => item === target) : found).map((item) => ({ key: item.key, name: item.desktop.name || t("settingsComputer"), detail: t("homeFoundMeta", { address: hostOf(item.endpoints.lan[0]) }), fingerprint: item.fingerprint }))
    : [];
  const computer: FoundComputer | undefined = snap.paired
    ? { name: snap.paired.desktop.name || t("settingsComputer"), latencyMs: snap.latencyMs ?? undefined }
    : showFound && target
      ? { name: target.desktop.name || t("settingsComputer"), detail: t("homeFoundMeta", { address: hostOf(target.endpoints.lan[0]) }) }
      : undefined;
  const welcome = snap.paired ? resolveSingleOfflineNotice({ state: snap.state, error: snap.error, connectingSlow: false }).kind : "none";
  return (
    <>
      <EmptyHome
        phase={snap.paired ? "connected" : showFound ? "found" : "waiting"}
        computer={computer}
        linkLabel={t(linkKey(snap.link))}
        lost={welcome === "none" ? undefined : welcome}
        discovering={discoverySupported}
        busy={busy}
        checkCode={snap.checkCode}
        codePending={snap.codePending}
        choices={choices}
        selectedKey={target?.key ?? null}
        notice={!pasteOpen && problem ? t(problem) : null}
        onScan={scan}
        onPaste={pasteFlow}
        onConnect={() => {
          if (!target) return;
          connection.clearError();
          setAskedFound(true);
          void connection.pairFound(target);
        }}
        onCancel={() => connection.cancelPairing()}
        onSelect={setPickedKey}
        onCodeAnswer={(same) => connection.answerCheckCode(same)}
        onStart={() => void connection.finishOnboarding()}
        onNamePhone={() => setRenameOpen(true)}
        onSettings={settings}
        onTryDemo={() => connection.enterDemo(lang)}
      />
      {sheets}
    </>
  );
}
