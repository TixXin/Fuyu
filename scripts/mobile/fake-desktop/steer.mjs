export const STOP_FAIL_CODES = ["NOT_RUNNING", "NO_INTERRUPT_CHANNEL", "DELIVERY_FAILED", "DESKTOP_CONTROL_NOT_GRANTED"];

export function steerCommand(state, refresh, mode = "on", stop = "ok", code = "NOT_RUNNING") {
  if (!STOP_FAIL_CODES.includes(code)) return `没有这种停止失败码：${code}（${STOP_FAIL_CODES.join(" | ")}）`;
  state.steer = { on: mode !== "off", stop: stop === "fail" ? "fail" : "ok", code };
  state.stopped.clear();
  refresh();
  return `插话 ${state.steer.on ? "开" : "关"} · 停下${state.steer.stop === "fail" ? `失败（${code}）` : "成功"}`;
}

export function bumpCommand(state, refresh, sessionId = "s-ask") {
  state.bumped.set(sessionId, Date.now());
  refresh();
  return `会话 ${sessionId} 更新了，没有审批，会插到「需要你」最上面`;
}
