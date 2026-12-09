import "../../../scripts/island-lab/lab.css";
// @ts-expect-error island-lab client is a plain ESM script without TypeScript declarations
import { mountLab } from "../../../scripts/island-lab/lab.mjs";
import { until } from "../shared/pollUntil";

type RecordedRequest = {
  method: string;
  url: string;
  body: unknown;
};

type MockReply = {
  ok: boolean;
  status: number;
  text: () => Promise<string>;
};

const messages: string[] = [];
const check = (condition: unknown, message: string) => {
  if (!condition) throw new Error(message);
  messages.push(`PASS ${message}`);
};

const results = document.getElementById("results")!;
const statusLine = document.getElementById("status")!;
const refreshButton = document.getElementById("refresh") as HTMLButtonElement;
const logList = document.getElementById("log")!;

const recorded: RecordedRequest[] = [];
let statusReply: Record<string, unknown> = {
  lab: { found: false, file: null, reachable: false },
  approval: { found: false },
};
let failNextMedia = false;

const jsonReply = (status: number, body: unknown): MockReply => ({
  ok: status >= 200 && status < 300,
  status,
  text: async () => JSON.stringify(body),
});

const mockFetch = async (url: string, init?: { method?: string; body?: string }): Promise<MockReply> => {
  const method = init?.method ?? "GET";
  const body = init?.body === undefined ? undefined : JSON.parse(init.body);
  recorded.push({ method, url, body });
  if (url === "/api/status") return jsonReply(200, statusReply);
  if (url === "/api/island/media" && failNextMedia) {
    failNextMedia = false;
    return jsonReply(503, { ok: false, error: "找不到 island-lab.json：先跑 pnpm tauri dev。" });
  }
  return jsonReply(200, { ok: true, data: {} });
};

const clickButton = (label: string) => {
  const button = [...document.querySelectorAll<HTMLButtonElement>("#groups button")]
    .find((node) => node.textContent === label);
  if (!button) throw new Error(`Missing button: ${label}`);
  button.click();
};

const waitForLogCount = (count: number) => until(() => logList.querySelectorAll("li").length >= count);

try {
  const lab = mountLab({
    doc: document,
    fetcher: mockFetch,
    now: () => 1_700_000_000_000,
    formatTime: () => "10:00:00",
    schedule: () => 0,
  });
  await lab.initialStatus;

  const headings = [...document.querySelectorAll<HTMLElement>("#groups h2")].map((node) => node.textContent);
  check(headings.includes("音乐与歌词"), "Lab renders the music and lyrics group");
  check(headings.includes("摄像头 / 麦克风"), "Lab renders the camera and microphone group");

  check(
    statusLine.dataset.state === "warn" && statusLine.textContent?.includes("找不到 island-lab.json"),
    "Disconnected status warns when island-lab.json is missing",
  );

  statusReply = { lab: { found: true, file: "/tmp/island-lab.json", reachable: false }, approval: { found: true } };
  refreshButton.click();
  await until(() => statusLine.textContent?.includes("连不上开发版的岛"));
  check(statusLine.dataset.state === "warn", "Unreachable island keeps warning state");

  statusReply = { lab: { found: true, file: "/tmp/island-lab.json", reachable: true }, approval: { found: true } };
  refreshButton.click();
  await until(() => statusLine.dataset.state === "ok");
  check(statusLine.textContent === "已连上正在运行的开发版岛。", "Connected status turns green once island responds");

  let expectedLogs = 0;

  clickButton("播放中文歌（带歌词）");
  expectedLogs += 1;
  await waitForLogCount(expectedLogs);
  const chineseCall = recorded[recorded.length - 1];
  const chineseBody = chineseCall.body as Record<string, unknown>;
  check(
    chineseCall.method === "PUT" && chineseCall.url === "/api/island/media" && chineseBody.playing === true && typeof chineseBody.lrc === "string",
    "Chinese track button sends PUT /api/island/media with timed lyrics",
  );

  clickButton("播放英文歌（逐字 + 翻译）");
  expectedLogs += 1;
  await waitForLogCount(expectedLogs);
  const bilingualBody = recorded[recorded.length - 1].body as Record<string, unknown>;
  check(
    typeof bilingualBody.lrc === "string" && bilingualBody.lrc.includes("<00:01.00>") && typeof bilingualBody.translation === "string",
    "Bilingual track button sends word-timed karaoke LRC and translation",
  );

  clickButton("暂停播放");
  expectedLogs += 1;
  await waitForLogCount(expectedLogs);
  check(
    (recorded[recorded.length - 1].body as Record<string, unknown>).playing === false,
    "Pause music button sends playing: false",
  );

  clickButton("播放无歌词曲目");
  expectedLogs += 1;
  await waitForLogCount(expectedLogs);
  check(
    (recorded[recorded.length - 1].body as Record<string, unknown>).lrc === null,
    "Plain track button sends lrc: null",
  );

  clickButton("清除假音乐（回到真实播放）");
  expectedLogs += 1;
  await waitForLogCount(expectedLogs);
  check(
    recorded[recorded.length - 1].method === "DELETE" && recorded[recorded.length - 1].url === "/api/island/media",
    "Clear fake music sends DELETE /api/island/media",
  );

  clickButton("摄像头使用中（FaceTime）");
  expectedLogs += 1;
  await waitForLogCount(expectedLogs);
  const camBody = recorded[recorded.length - 1].body as { camera: string[]; microphone: string[] };
  check(
    recorded[recorded.length - 1].method === "PUT" && recorded[recorded.length - 1].url === "/api/island/device-use" && camBody.camera.join() === "FaceTime" && camBody.microphone.length === 0,
    "Camera button sends PUT /api/island/device-use with camera app",
  );

  clickButton("麦克风使用中（Discord）");
  expectedLogs += 1;
  await waitForLogCount(expectedLogs);
  const micBody = recorded[recorded.length - 1].body as { camera: string[]; microphone: string[] };
  check(
    micBody.camera.length === 0 && micBody.microphone.join() === "Discord",
    "Microphone button sends microphone app only",
  );

  clickButton("摄像头 + 麦克风（Zoom）");
  expectedLogs += 1;
  await waitForLogCount(expectedLogs);
  const bothBody = recorded[recorded.length - 1].body as { camera: string[]; microphone: string[] };
  check(
    bothBody.camera.join() === "Zoom" && bothBody.microphone.join() === "Zoom",
    "Combined camera + mic button sends both lists",
  );

  clickButton("清除占用（回到真实检测）");
  expectedLogs += 1;
  await waitForLogCount(expectedLogs);
  check(
    recorded[recorded.length - 1].method === "DELETE" && recorded[recorded.length - 1].url === "/api/island/device-use",
    "Clear device use sends DELETE /api/island/device-use",
  );

  const beforeReset = recorded.length;
  clickButton("复原");
  expectedLogs += 1;
  await waitForLogCount(expectedLogs);
  const resetCalls = recorded.slice(beforeReset).map((entry) => `${entry.method} ${entry.url}`);
  check(
    resetCalls.includes("DELETE /api/island/media") && resetCalls.includes("DELETE /api/island/device-use") && resetCalls.includes("DELETE /api/island/notch") && resetCalls.includes("POST /api/island/action"),
    "Reset scene clears media, device-use, notch, agent status and collapses the island",
  );

  failNextMedia = true;
  clickButton("播放中文歌（带歌词）");
  expectedLogs += 1;
  await waitForLogCount(expectedLogs);
  const firstLog = logList.querySelector("li");
  check(
    firstLog?.classList.contains("log__line--error") && firstLog.textContent?.includes("找不到 island-lab.json"),
    "Failed lab API call appends an error line to the log",
  );

  lab.dispose();
  results.textContent = messages.join("\n");
  document.documentElement.dataset.testResult = "passed";
} catch (error) {
  results.textContent = [...messages, `FAIL ${error instanceof Error ? error.message : String(error)}`].join("\n");
  document.documentElement.dataset.testResult = "failed";
}
