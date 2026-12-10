import { router, useLocalSearchParams } from "expo-router";
import { Alert } from "react-native";
import { useText } from "../../src/i18n/useText.ts";
import { EmptyHome, type FoundComputer, type PairPhase } from "../../src/ui/home/EmptyHome.tsx";

const DEMO_COMPUTER: FoundComputer = { name: "MacBook Air", version: "0.9", latencyMs: 4 };

function demoPhase(value: unknown): PairPhase {
  return value === "found" || value === "connected" ? value : "waiting";
}

export default function SessionsScreen() {
  const t = useText();
  const { demo } = useLocalSearchParams<{ demo?: string }>();
  const phase = demoPhase(demo);
  const notReady = () => Alert.alert(t("homeNotReady"));
  return (
    <EmptyHome
      phase={phase}
      computer={phase === "waiting" ? undefined : DEMO_COMPUTER}
      onScan={notReady}
      onPaste={notReady}
      onConnect={notReady}
      onStart={notReady}
      onNamePhone={notReady}
      onSettings={() => router.push("/settings")}
    />
  );
}
