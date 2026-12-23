import assert from "node:assert/strict";
import test from "node:test";
import {
  ASK_CONSENT_KEY,
  MAX_QUESTION,
  MAX_SCREENSHOT_TEXT,
  consentKeyFor,
  fitWithin,
  loadImageConsent,
  needsImageConsent,
  panelPlace,
  questionFor,
  saveImageConsent,
  screenshotMessages,
  screenshotText,
  systemPrompt,
} from "../../../src/desktop/ui/features/screenshot/ask.ts";
import { normalizeScreenshotSettings } from "../../../src/desktop/ui/features/screenshot/settings.ts";
import { DEFAULT_SETTINGS, canSeeImages, normalizeTranslationSettings, withImageModel } from "../../../src/desktop/ui/lib/ai-services/storage.ts";

const word = (text) => ({ text, x: 0, y: 0, width: 10, height: 10 });

function memoryStorage(initial = {}) {
  const values = new Map(Object.entries(initial));
  return { getItem: (key) => values.get(key) ?? null, setItem: (key, value) => void values.set(key, String(value)), values };
}

test("screenshot ask is off until the user turns it on, also for settings saved before it existed", () => {
  assert.equal(normalizeScreenshotSettings(undefined).askAi, false);
  assert.equal(normalizeScreenshotSettings({ restorePins: false }).askAi, false);
  assert.equal(normalizeScreenshotSettings({ askAi: "yes" }).askAi, false);
  assert.equal(normalizeScreenshotSettings({ askAi: true }).askAi, true);
});

test("a model only counts as seeing pictures for the service and model it was marked on", () => {
  assert.deepEqual(DEFAULT_SETTINGS.imageModels, []);
  const marked = withImageModel(DEFAULT_SETTINGS, "openai", " gpt-4o ", true);
  assert.deepEqual(marked.imageModels, ["openai:gpt-4o"]);
  assert.equal(canSeeImages(marked, "openai", "gpt-4o"), true);
  assert.equal(canSeeImages(marked, "openai", "gpt-4o-mini"), false, "another model of the same service is not marked");
  assert.equal(canSeeImages(marked, "custom", "gpt-4o"), false, "the same model name at another service is not marked");
  assert.equal(canSeeImages(withImageModel(DEFAULT_SETTINGS, "siliconflow", undefined, true), "siliconflow", ""), true, "the service's default model can be marked too");
  assert.deepEqual(withImageModel(marked, "openai", "gpt-4o", false).imageModels, []);
  assert.deepEqual(withImageModel(marked, "openai", "gpt-4o", true).imageModels, ["openai:gpt-4o"], "marking twice keeps one entry");
  const saved = normalizeTranslationSettings({ imageModels: ["openai:gpt-4o", "openai:gpt-4o", 3, "nocolon", `x:${"m".repeat(400)}`, "custom:llava:7b"] });
  assert.deepEqual(saved.imageModels, ["openai:gpt-4o", "custom:llava:7b"]);
  assert.deepEqual(normalizeTranslationSettings({ imageModels: "openai:gpt-4o" }).imageModels, []);
});

test("the text read from a screenshot keeps its lines, joins Chinese without spaces and has a limit", () => {
  assert.equal(screenshotText([[word("Retry"), word("later")], [], [word("错误"), word("代码")]]), "Retry later\n错误代码");
  assert.equal(screenshotText([]), "");
  assert.equal(screenshotText([[word(" ")]]), "");
  assert.equal(screenshotText([[word("a".repeat(MAX_SCREENSHOT_TEXT + 50))]]).length, MAX_SCREENSHOT_TEXT);
});

test("pictures are scaled down to fit 1600 pixels on the longest side and never up", () => {
  assert.deepEqual(fitWithin(800, 600), { width: 800, height: 600 });
  assert.deepEqual(fitWithin(3200, 1000), { width: 1600, height: 500 });
  assert.deepEqual(fitWithin(1000, 4000), { width: 400, height: 1600 });
  assert.deepEqual(fitWithin(9000, 2), { width: 1600, height: 1 });
});

test("cloud pictures need a yes once per service, local models and text never do", () => {
  const storage = memoryStorage();
  assert.deepEqual(loadImageConsent(storage), []);
  const cloud = { images: true, local: false };
  assert.equal(needsImageConsent(cloud, "openai", loadImageConsent(storage)), true);
  assert.equal(needsImageConsent({ images: true, local: true }, "custom:localhost:11434", []), false);
  assert.equal(needsImageConsent({ images: false, local: false }, "openai", []), false);
  saveImageConsent(storage, "openai");
  saveImageConsent(storage, "openai");
  assert.deepEqual(JSON.parse(storage.values.get(ASK_CONSENT_KEY)), ["openai"]);
  assert.equal(needsImageConsent(cloud, "openai", loadImageConsent(storage)), false);
  assert.equal(needsImageConsent(cloud, "deepseek", loadImageConsent(storage)), true, "a yes for one service is not a yes for another");
  assert.equal(consentKeyFor("openai", "https://ignored.example"), "openai");
  assert.equal(consentKeyFor("custom", "https://API.Example.com/v1"), "custom:api.example.com");
  assert.notEqual(consentKeyFor("custom", "https://a.example/v1"), consentKeyFor("custom", "https://b.example/v1"), "a custom address on another host asks again");
  assert.deepEqual(loadImageConsent(memoryStorage({ [ASK_CONSENT_KEY]: "{bad" })), []);
  assert.deepEqual(loadImageConsent(memoryStorage({ [ASK_CONSENT_KEY]: JSON.stringify(["openai", 4, ""]) })), ["openai"]);
});

test("the first question carries the screenshot, follow-ups carry the conversation", () => {
  const image = { kind: "image", image: "data:image/jpeg;base64,AAAA" };
  const text = { kind: "text", text: "Retry later" };
  assert.deepEqual(screenshotMessages(image, [], "这是什么"), [{ role: "user", text: "这是什么", images: ["data:image/jpeg;base64,AAAA"] }]);
  assert.deepEqual(screenshotMessages(text, [], "什么意思"), [{ role: "user", text: "<screenshot-text>\nRetry later\n</screenshot-text>\n\n什么意思" }]);
  const done = [{ question: "什么意思", answer: "稍后重试" }, { question: "为什么", answer: "服务忙" }];
  const followUp = screenshotMessages(text, done, "怎么办");
  assert.deepEqual(followUp.map((message) => message.role), ["user", "assistant", "user", "assistant", "user"]);
  assert.ok(followUp[0].text.includes("Retry later") && followUp[0].text.endsWith("什么意思"));
  assert.equal(followUp[4].text, "怎么办");
  const many = Array.from({ length: 20 }, (_, index) => ({ question: `q${index}`, answer: `a${index}` }));
  const trimmed = screenshotMessages(image, many, "last");
  assert.equal(trimmed[0].images?.length, 1, "the screenshot stays even when old turns are dropped");
  assert.equal(trimmed[0].text, "q0");
  assert.equal(trimmed.length, 2 + 7 * 2 + 1);
  assert.equal(trimmed[2].text, "q13");
  assert.equal(screenshotMessages(image, [{ question: "空的", answer: " " }], "再问").length, 1, "a turn without an answer is not sent");
  assert.match(systemPrompt(text), /cannot see the picture/);
  assert.match(systemPrompt(image), /picture in the first message/);
});

test("a long conversation about a screenshot drops old turns instead of passing the limit of one conversation", () => {
  const LIMIT = 20_000;
  const size = (sent) => sent.reduce((sum, message) => sum + (message.text?.length ?? 0), 0);
  const text = { kind: "text", text: "字".repeat(MAX_SCREENSHOT_TEXT) };
  const turn = (index, length) => ({ question: `q${index}`, answer: "答".repeat(length) });
  const long = screenshotMessages(text, Array.from({ length: 7 }, (_, index) => turn(index, 2500)), "问".repeat(MAX_QUESTION));
  assert.ok(size(long) <= LIMIT, `sent ${size(long)}`);
  assert.ok(long[0].text.includes(text.text) && long[0].text.endsWith("q0"), "the screenshot's words stay");
  assert.equal(long.at(-3).text, "q6", "the newest turns are the ones that stay");
  const hugeFirst = screenshotMessages(text, [turn(0, 15_000), turn(1, 200)], "last");
  assert.ok(size(hugeFirst) <= LIMIT);
  assert.deepEqual(hugeFirst.map((message) => message.role), ["user", "assistant", "user"]);
  assert.ok(hugeFirst[0].text.includes(text.text) && hugeFirst[0].text.endsWith("q1"));
  const onlyHuge = screenshotMessages(text, [turn(0, 15_000)], "last");
  assert.equal(onlyHuge.length, 1);
  assert.ok(onlyHuge[0].text.endsWith("last"));
});

test("an empty first question asks the default one, and questions have a limit", () => {
  assert.equal(questionFor("  ", "这是什么？"), "这是什么？");
  assert.equal(questionFor(" 为什么 ", "这是什么？"), "为什么");
  assert.equal(questionFor("", ""), "");
  assert.equal(questionFor("长".repeat(MAX_QUESTION + 9), "").length, MAX_QUESTION);
});

test("the answer panel sits beside the selection, stays on the screen and keeps clear of the toolbar", () => {
  const view = { width: 1280, height: 800 };
  assert.deepEqual(panelPlace({ x: 100, y: 100, width: 300, height: 200 }, view), { left: 408, top: 100, width: 360, maxHeight: 696 });
  assert.equal(panelPlace({ x: 800, y: 100, width: 300, height: 200 }, view).left, 432, "no room on the right: it goes to the left");
  assert.equal(panelPlace({ x: 100, y: 100, width: 1100, height: 600 }, view).left, 916, "no room on either side: it stays inside the screen on the right");
  assert.equal(panelPlace({ x: 100, y: 700, width: 300, height: 50 }, view).top, 556, "near the bottom it moves up so it can still show an answer");
  assert.equal(panelPlace({ x: 0, y: 0, width: 300, height: 200 }, { width: 300, height: 600 }).width, 292, "a narrow screen gets a narrower panel");
  const toolbar = { left: 4, top: 208, right: 816, bottom: 250 };
  assert.deepEqual(panelPlace({ x: 40, y: 40, width: 200, height: 160 }, view, toolbar), { left: 248, top: 258, width: 360, maxHeight: 538 }, "too little room above the toolbar: it goes below");
  const roomy = panelPlace({ x: 40, y: 40, width: 200, height: 400 }, view, { left: 4, top: 448, right: 816, bottom: 490 });
  assert.deepEqual([roomy.top, roomy.top + roomy.maxHeight], [40, 440], "enough room above the toolbar: it stops above it");
  assert.equal(panelPlace({ x: 40, y: 40, width: 200, height: 160 }, view, { left: 0, top: 208, right: 200, bottom: 250 }).maxHeight, 756, "a toolbar that does not reach the panel changes nothing");
});
