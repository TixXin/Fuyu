import { act, StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { emit } from "@tauri-apps/api/event";
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import "../../../src/desktop/ui/styles/tokens.css";
import { I18nProvider } from "../../../src/desktop/ui/i18n";
import { RecordingNotice, RecordingNoticeActions } from "../../../src/desktop/ui/features/screenshot/RecordingNotice";
import { RecordingPreviewCard } from "../../../src/desktop/ui/features/screenshot/RecordingPreviewCard";
import { useRecording } from "../../../src/desktop/ui/features/screenshot/useRecording";
import "../../../src/desktop/ui/features/file-shelf/plugin/services.ts";

Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: true });

const IDLE = { phase: "idle", countdown: 0, paused: false, elapsedMs: 0, sinceMs: 0 };
const calls: { command: string; payload: unknown }[] = [];
mockIPC((command, payload) => {
  calls.push({ command, payload });
  switch (command) {
    case "screen_recording_status": return { ...IDLE, phase: "countdown", countdown: 3 };
    case "add_file_shelf_paths": return { items: [] };
    case "screen_recording_copy_file": return null;
    case "screen_recording_read_preview": return new Uint8Array([0, 0, 0, 24]).buffer;
    case "screen_recording_export_mp4": {
      const req = (payload as { request: { startSec: number; endSec: number; durationSec: number } }).request;
      const reused = req.startSec <= 0.05 && req.durationSec - req.endSec <= 0.05;
      return { path: "C:\\Videos\\浮屿录屏\\Fuyu_trim.mp4", reusedSource: reused, seconds: req.endSec - req.startSec };
    }
    case "screen_recording_export_gif": {
      const req = (payload as { request: { startSec: number; endSec: number } }).request;
      return { path: "C:\\Videos\\浮屿录屏\\Fuyu_trim.gif", reusedSource: false, seconds: req.endSec - req.startSec };
    }
    case "screen_recording_discard": return 2;
    case "set_island_overflow_rect": return null;
    default: return null;
  }
}, { shouldMockEvents: true });
mockWindows("main");

function Harness() {
  const recording = useRecording();
  return (
    <>
      <div style={{ position: "relative", width: 360, height: 38, borderRadius: 19, overflow: "hidden" }}>
        <div style={{ display: "flex", alignItems: "center", gap: 8, height: 38, padding: "0 18px", background: "var(--island-background-color, #000)" }}>
          <RecordingNotice recording={recording} />
          <RecordingNoticeActions recording={recording} />
        </div>
      </div>
      <RecordingPreviewCard recording={recording} />
    </>
  );
}

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <I18nProvider>
      <Harness />
    </I18nProvider>
  </StrictMode>,
);

const results = document.getElementById("results")!;
const messages: string[] = [];
const check = (condition: unknown, message: string) => {
  if (!condition) throw new Error(message);
  messages.push(`PASS ${message}`);
};
const wait = (ms: number) => act(async () => { await new Promise((resolve) => setTimeout(resolve, ms)); });
const text = () => document.querySelector(".recording-notice__text")?.textContent ?? null;
const button = (label: string) => document.querySelector<HTMLButtonElement>(`.screenshot-notice__actions button[aria-label="${label}"]`);
const click = (label: string) => act(async () => { button(label)!.click(); });
const send = (event: string, payload: unknown) => act(async () => { await emit(event, payload); });
const last = (command: string) => [...calls].reverse().find((call) => call.command === command);
const setRange = (label: string, value: string) => act(async () => {
  const input = document.querySelector<HTMLInputElement>(`.recording-preview input[aria-label="${label}"]`)!;
  const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!;
  setter.call(input, value);
  input.dispatchEvent(new Event("input", { bubbles: true }));
  input.dispatchEvent(new Event("change", { bubbles: true }));
});
const previewButton = (match: string) =>
  [...document.querySelectorAll<HTMLButtonElement>(".recording-preview button")].find(
    (node) => node.textContent?.includes(match) || node.getAttribute("aria-label") === match,
  );

async function runChecks() {
  try {
    for (let tries = 0; tries < 50 && !text(); tries += 1) await wait(20);
    check(text() === "3 秒后开始录屏", `A countdown already running when the island loads is shown (${text()})`);
    check(button("取消"), "…with a cancel button");
    await send("recording-state", { ...IDLE, phase: "countdown", countdown: 1 });
    check(text() === "1 秒后开始录屏", "The countdown follows the native side");

    await send("recording-state", { ...IDLE, phase: "recording", elapsedMs: 0, sinceMs: Date.now() - 2_500 });
    check(text() === "录屏中 00:02", `Recording shows the time since it started (${text()})`);
    check(document.querySelector(".recording-notice__dot--live"), "…with a pulsing red dot");
    check(button("停止并保存（Ctrl+Shift+6）")?.getAttribute("data-stop-guarded") === "true", "Stop button enters 350 ms anti-misclick cooldown when recording starts");
    await click("停止并保存（Ctrl+Shift+6）");
    check(!last("screen_recording_stop"), "Clicking stop within 350 ms of appearing is ignored");
    await click("暂停");
    check((last("screen_recording_pause")?.payload as { paused: boolean }).paused === true, "Pause asks the native side to pause");
    await send("recording-state", { ...IDLE, phase: "recording", paused: true, elapsedMs: 65_000, sinceMs: 0 });
    check(text() === "已暂停 01:05" && button("继续"), `Paused shows the time so far and a resume button (${text()})`);
    await wait(600);
    check(text() === "已暂停 01:05", "…and the time stands still while paused");
    check(button("停止并保存（Ctrl+Shift+6）")?.getAttribute("data-stop-guarded") === null, "Stop button leaves cooldown after 350 ms");

    await send("recording-state", { ...IDLE, phase: "recording", paused: true, elapsedMs: 65_000, sinceMs: 0, microphoneMissing: true });
    check(text() === "已暂停 01:05 · 麦克风不可用", `A recording without its microphone says so while it runs (${text()})`);
    check(button("停止并保存（Ctrl+Shift+6）") && button("继续"), "…and keeps going");

    await click("停止并保存（Ctrl+Shift+6）");
    check(last("screen_recording_stop"), "Stop asks the native side to stop");
    await send("recording-state", IDLE);
    await send("recording-finished", { summary: { path: "C:\\Videos\\浮屿录屏\\Fuyu_1.mp4", width: 1920, height: 1080, seconds: 12.4, frames: 300, repeats: 70, dropped: 0, hardware: true, systemAudio: true, microphone: false }, error: null });
    check(text() === "录屏已保存 · 00:12", `When it is saved, the card says so with its length (${text()})`);
    check(button("复制文件") && button("预览与剪切") && button("在文件夹中显示") && button("放进文件中转") && button("关闭"), "…with copy file, preview & trim, show in folder, file shelf and close");

    await click("复制文件");
    await wait(10);
    check((last("screen_recording_copy_file")?.payload as { path: string }).path.endsWith("Fuyu_1.mp4"), "Copy button copies the MP4 file to the system clipboard");
    check(text() === "已复制到剪贴板", "…and reports clipboard copy feedback");

    await click("放进文件中转");
    check((last("add_file_shelf_paths")?.payload as { paths: string[] }).paths[0].endsWith("Fuyu_1.mp4"), "The file shelf button shelves the video");
    await wait(10);
    check(text() === "已放进文件中转", "…and says so");

    await click("预览与剪切");
    await wait(20);
    check(Boolean(document.querySelector(".recording-preview")), "Preview button opens the lightweight recording preview & trim dialog");
    await setRange("起点", "2");
    await setRange("终点", "8");
    await act(async () => { previewButton("另存 MP4")!.click(); });
    await wait(10);
    const mp4Req = (last("screen_recording_export_mp4")?.payload as { request: { startSec: number; endSec: number } }).request;
    check(mp4Req.startSec === 2 && mp4Req.endSec === 8 && text() === "已导出 MP4", "Trimmed MP4 export passes the selected start/end range");

    await act(async () => { previewButton("导出 GIF")!.click(); });
    await wait(10);
    const gifReq = (last("screen_recording_export_gif")?.payload as { request: { startSec: number; endSec: number } }).request;
    check(gifReq.startSec === 2 && gifReq.endSec === 8 && text() === "已导出 GIF", "Trimmed GIF export passes the selected start/end range");

    await act(async () => { previewButton("放弃并清理")!.click(); });
    await wait(10);
    check((last("screen_recording_discard")?.payload as { path: string }).path.endsWith("Fuyu_1.mp4"), "Discard removes the recording and cleans temp cache");
    check(!document.querySelector(".recording-preview") && text() === "已放弃并清理缓存", "…closes the preview and confirms cleanup");

    await click("关闭");
    check(!text(), "Close takes the card away");

    const early = { path: "C:\\Videos\\浮屿录屏\\Fuyu_2.mp4", width: 1920, height: 1080, seconds: 12.4, frames: 300, repeats: 70, dropped: 0, hardware: true, systemAudio: true, microphone: false };
    await send("recording-finished", { summary: { ...early, stopped: "diskFull" }, error: null });
    check(text() === "磁盘快满，已提前保存 · 00:12", `A recording ended by a full disk says why (${text()})`);
    check(button("复制文件") && button("在文件夹中显示"), "…and the part that was recorded can still be used");
    await send("recording-finished", { summary: { ...early, stopped: "displayChanged" }, error: null });
    check(text() === "屏幕有变动，已提前保存 · 00:12", `A recording ended by a screen change says why (${text()})`);

    await send("recording-finished", { summary: null, error: { code: "recording.diskFull", message: "There is not enough free disk space to record.", args: { megabytes: 300 } } });
    check(text() === "磁盘空间不够，没有开始录屏（至少留 300 MB）。", `A recording that could not start for lack of space says so (${text()})`);

    await send("recording-finished", { summary: null, error: { code: "recording.failed", message: "The recording failed.", args: {}, detail: "no graphics card" } });
    check(text()?.includes("录屏失败"), `A failed recording shows the error (${text()})`);
    check(!button("复制文件") && !button("预览与剪切") && !button("在文件夹中显示") && button("关闭"), "…with only a close button");

    results.textContent = `${messages.join("\n")}\n\n全部 ${messages.length} 项检查通过。`;
    results.dataset.result = "passed";
  } catch (error) {
    results.textContent = `${messages.join("\n")}\nFAIL ${String(error)}`;
    results.dataset.result = "failed";
  }
}

void runChecks();
