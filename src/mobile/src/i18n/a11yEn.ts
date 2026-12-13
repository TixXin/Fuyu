import type { a11yZh } from "./a11yZh.ts";

export const a11yEn: Record<keyof typeof a11yZh, string> = {
  relayErrBusyTitle: "Relay server is full",
  relayErrLimitTitle: "Too many connection attempts",
  relayErrDevicesTitle: "Too many connected devices",
  relayErrDevices: "Too many devices are connected to this computer or using this phone at once. Close other unused phones or browser tabs, then tap Reconnect.",
  relayErrIdleTitle: "Connection paused while idle",
};
