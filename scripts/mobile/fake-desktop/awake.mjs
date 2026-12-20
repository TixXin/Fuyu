import { wakeTargets } from "../../../packages/mobile-client/src/node/index.mjs";

const FALLBACK_WAKE = [{ mac: "AA:BB:CC:DD:EE:01", broadcast: "192.168.1.255" }];

export function fakeWakeTargets(state) {
  if (state.scenario === "old") return [];
  const detected = wakeTargets();
  return detected.length > 0 ? detected : FALLBACK_WAKE;
}

export function fakeWelcomePayload(state) {
  const wake = fakeWakeTargets(state);
  return wake.length > 0 ? { wake } : {};
}

export function runAwakeCommand(state, events, mode = "on") {
  if (mode !== "on" && mode !== "off") return "用法：awake <on|off>";
  const on = mode === "on";
  state.keepAwakeActive = on;
  if (!on) state.awake = false;
  events.keepAwake({ active: on, agentActive: on, manualActive: state.awake });
  return on ? "电脑端保持唤醒中（已推 desktop.keepAwake）" : "电脑端已恢复允许睡眠（已推 desktop.keepAwake）";
}
