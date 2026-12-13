import type { a11yZh } from "./a11yZh.ts";

export const a11yEn: Record<keyof typeof a11yZh, string> = {
  relayErrBusyTitle: "Relay server is full",
  relayErrLimitTitle: "Too many connection attempts",
  relayErrDevicesTitle: "Too many connected devices",
  relayErrDevices: "Too many devices are connected to this computer or using this phone at once. Close other unused phones or browser tabs, then tap Reconnect.",
  relayErrIdleTitle: "Connection paused while idle",
  biometricSection: "Security",
  biometricTitle: "Confirm with Face ID / fingerprint before approving",
  biometricHint: "Checks it is you before approving. Valid for 60 seconds and clears immediately in the background. Deny and Stop never ask.",
  biometricDemoHint: "Demo mode does not run real Face ID or fingerprint checks.",
  biometricNoHardware: "This device does not support Face ID or fingerprint authentication.",
  biometricNotEnrolled: "No Face ID or fingerprint is set up on this phone. Add one in system Settings first.",
  biometricPromptApprove: "Confirm it is you before approving on your computer",
  biometricPromptEnable: "Verify it is you to turn on approval confirmation",
  biometricPromptDisable: "Verify it is you to turn off approval confirmation",
};
