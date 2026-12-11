import { addNetworkStateListener, getNetworkStateAsync, type NetworkState } from "expo-network";
import type { NetworkType } from "./client.ts";

const WIFI_LIKE = new Set(["WIFI", "ETHERNET"]);

export function networkTypeOf(state: Pick<NetworkState, "type"> | null | undefined): NetworkType {
  const type = String(state?.type ?? "");
  if (type === "CELLULAR") return "cellular";
  return WIFI_LIKE.has(type) ? "wifi" : "unknown";
}

export function watchNetwork(onChange: (network: NetworkType) => void): () => void {
  let stopped = false;
  const subscription = addNetworkStateListener((state) => onChange(networkTypeOf(state)));
  getNetworkStateAsync().then(
    (state) => {
      if (!stopped) onChange(networkTypeOf(state));
    },
    () => {},
  );
  return () => {
    stopped = true;
    subscription.remove();
  };
}
