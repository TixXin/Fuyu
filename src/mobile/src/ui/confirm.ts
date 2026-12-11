import { Alert, Platform } from "react-native";

export function confirmAction(title: string, body: string, labels: { ok: string; cancel: string }, run: () => void): void {
  if (Platform.OS === "web") {
    const ask = (globalThis as { confirm?: (message: string) => boolean }).confirm;
    if (ask?.(`${title}\n\n${body}`)) run();
    return;
  }
  Alert.alert(title, body, [
    { text: labels.cancel, style: "cancel" },
    { text: labels.ok, onPress: run },
  ]);
}
