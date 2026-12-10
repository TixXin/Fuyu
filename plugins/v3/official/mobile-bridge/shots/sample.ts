import { DEFAULT_CONFIG, type BridgeState } from "../src/model.ts";

const NOW = Date.parse("2026-12-10T10:24:00");

const state: BridgeState = {
  config: { ...DEFAULT_CONFIG, enabled: true, relayMode: "custom", relayUrl: "wss://relay.example.com/ws", keepAwake: true },
  running: true,
  error: null,
  port: 47821,
  endpoints: { lan: ["ws://192.168.1.23:47821/ws"], tailscale: ["ws://100.88.12.4:47821/ws"] },
  relay: { state: "online", error: null },
  devices: [
    { id: "phone-iphone-01", name: "iPhone 17 Pro", pairedAt: NOW - 86_400_000 * 3, lastSeenAt: NOW - 60_000, link: "lan" },
    { id: "phone-pixel-002", name: "Pixel 10", pairedAt: NOW - 86_400_000 * 9, lastSeenAt: NOW - 86_400_000, link: null },
  ],
  pairing: {
    code: `fuyu-pair:1:${"sample-pairing-code-for-the-settings-screenshot-".repeat(5)}`,
    expiresAt: NOW + 4 * 60_000 + 32_000,
  },
  fingerprint: "7F3A-91C2-0B4E-D6A8-55E1",
  hasAccessCode: true,
  updatedAt: NOW,
};

export default {
  now: NOW,
  host: {
    calls: {
      state,
    },
  },
  shots: [{ slot: "settings.section/v1", file: "settings.png" }],
};
