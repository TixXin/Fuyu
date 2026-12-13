import { setTimeout as wait } from "node:timers/promises";

export const OUTPUT_MODES = ["short", "big", "capped", "missing", "error", "slow"];
export const STREAM_ENDINGS = ["done", "abort", "drop"];

const KB = 1024;

function log(bytes) {
  const lines = [];
  for (let size = 0, i = 1; size < bytes; i += 1) {
    const line = `${String(i).padStart(5, "0")} running test window::resize::case_${i} ... ok 中文占位`;
    lines.push(line);
    size += Buffer.byteLength(line) + 1;
  }
  return lines.join("\n");
}

export async function toolOutput(mode, params) {
  if (mode === "missing") return { ...params, found: false };
  if (mode === "error") throw Object.assign(new Error("fake failure of transcript.toolOutput"), { code: "FAILED" });
  if (mode === "slow") await wait(20_000);
  const output = log(mode === "big" || mode === "capped" ? 250 * KB : 3 * KB);
  const totalBytes = mode === "capped" ? 4 * KB * KB : Buffer.byteLength(output);
  return { ...params, found: true, output, totalBytes, truncated: mode === "capped" };
}

const piece = (i) => (i % 10 === 0 ? `\n\n## 第 ${i / 10 + 1} 段\n\n` : `边写边显示的第 ${i} 小段。`);

export async function runStream({ ending, supported, baseSeq, emit, finish, drop }) {
  const streamId = `st-${Date.now()}`;
  const messageId = `live-${streamId}`;
  const pieces = Array.from({ length: 80 }, (_, i) => piece(i));
  if (!supported) {
    await wait(8000);
    finish(messageId, pieces.join(""));
    return;
  }
  let sent = "";
  let seq = 0;
  let replace = false;
  const common = { streamId, messageId, baseSeq, role: "assistant" };
  for (const [index, part] of pieces.entries()) {
    await wait(200);
    if (ending === "abort" && index === 40) {
      emit({ ...common, phase: "abort", seq: (seq += 1) });
      return;
    }
    if (ending === "drop" && index === 30) {
      replace = true;
      void drop();
    }
    sent += part;
    emit({ ...common, phase: "delta", seq: (seq += 1), mode: replace ? "replace" : "append", text: replace ? sent : part, updatedAt: Date.now() });
  }
  emit({ ...common, phase: "done", seq: (seq += 1), updatedAt: Date.now() });
  await wait(600);
  finish(messageId, sent);
}
