import { router, useLocalSearchParams } from "expo-router";
import { useEffect, useState } from "react";
import { Alert, View } from "react-native";
import { connection } from "../../src/core/connection.ts";
import { errorKey, linkKey, useConnection } from "../../src/core/useConnection.ts";
import { useText } from "../../src/i18n/useText.ts";
import { useTheme } from "../../src/theme/useTheme.ts";
import { EmptyHome, type FoundComputer, type PairPhase } from "../../src/ui/home/EmptyHome.tsx";
import { PairedHome } from "../../src/ui/home/PairedHome.tsx";
import { InputSheet } from "../../src/ui/InputSheet.tsx";
import { PasteCodeButton } from "../../src/ui/PasteCodeButton.tsx";

const DEMO_COMPUTER: FoundComputer = { name: "MacBook Air", version: "0.9", latencyMs: 4 };

export default function SessionsScreen() {
  const t = useText();
  const palette = useTheme();
  const snap = useConnection();
  const { demo } = useLocalSearchParams<{ demo?: string }>();
  const [pasteOpen, setPasteOpen] = useState(false);
  const [renameOpen, setRenameOpen] = useState(false);
  const busy = snap.state === "connecting" && !snap.paired;
  const problem = errorKey(snap.error);

  useEffect(() => {
    if (pasteOpen && snap.paired) setPasteOpen(false);
  }, [pasteOpen, snap.paired]);

  const scan = () => {
    connection.clearError();
    router.push("/scan");
  };
  const pasteFlow = () => {
    connection.clearError();
    setPasteOpen(true);
  };
  const settings = () => router.push("/settings");

  if (demo === "found" || demo === "connected" || demo === "waiting") {
    const phase = demo as PairPhase;
    const notReady = () => Alert.alert(t("homeNotReady"));
    return (
      <EmptyHome
        phase={phase}
        discovering
        computer={phase === "waiting" ? undefined : DEMO_COMPUTER}
        onScan={notReady}
        onPaste={notReady}
        onConnect={notReady}
        onStart={notReady}
        onNamePhone={notReady}
        onSettings={settings}
      />
    );
  }
  if (!snap.loaded) return <View style={{ flex: 1, backgroundColor: palette.background }} />;

  const sheets = (
    <>
      <InputSheet
        visible={pasteOpen}
        title={t("pasteTitle")}
        hint={t("pasteHint")}
        initial=""
        placeholder={t("pastePlaceholder")}
        multiline
        confirm={t("pasteConnect")}
        busy={busy}
        error={pasteOpen && problem ? t(problem) : null}
        extra={<PasteCodeButton palette={palette} onText={(code) => void connection.pair(code)} />}
        onSubmit={(code) => void connection.pair(code)}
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
        <PairedHome snap={snap} onScan={scan} onSettings={settings} />
        {sheets}
      </>
    );
  }

  const computer: FoundComputer | undefined = snap.paired ? { name: snap.paired.desktop.name || t("settingsComputer"), version: "", latencyMs: snap.latencyMs ?? undefined } : undefined;
  return (
    <>
      <EmptyHome
        phase={snap.paired ? "connected" : "waiting"}
        computer={computer}
        linkLabel={t(linkKey(snap.link))}
        busy={busy}
        notice={!pasteOpen && problem ? t(problem) : null}
        onScan={scan}
        onPaste={pasteFlow}
        onConnect={() => undefined}
        onStart={() => void connection.finishOnboarding()}
        onNamePhone={() => setRenameOpen(true)}
        onSettings={settings}
      />
      {sheets}
    </>
  );
}
