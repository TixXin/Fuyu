import assert from "node:assert/strict";
import test from "node:test";
import {
  planAutoTranslation,
  resolveAutoSegmentDirection,
  translateBlocksWithAutoDirection,
  translateWithAutoDirection,
  translateWithEngineDirection,
} from "../../../src/desktop/ui/utils/translationDirection.mjs";

test("resolveAutoSegmentDirection keeps English with stray Chinese translating to Chinese and pure/dominant Chinese to English", () => {
  assert.equal(resolveAutoSegmentDirection("Hello world"), "en-zh");
  assert.equal(resolveAutoSegmentDirection("Error: failed to connect to server 一"), "en-zh");
  assert.equal(resolveAutoSegmentDirection("Error: timeout 一二三四"), "en-zh");
  assert.equal(resolveAutoSegmentDirection("确定 取消 Save changes"), "en-zh");
  assert.equal(resolveAutoSegmentDirection("文件 编辑 Open file now"), "en-zh");
  assert.equal(resolveAutoSegmentDirection("12345"), "en-zh");
  assert.equal(resolveAutoSegmentDirection("こんにちは"), "en-zh");

  assert.equal(resolveAutoSegmentDirection("你好"), "zh-en");
  assert.equal(resolveAutoSegmentDirection("打开 Settings 页面"), "zh-en");
  assert.equal(resolveAutoSegmentDirection("用 React 和 TypeScript 开发插件"), "zh-en");
});

test("planAutoTranslation keeps single direction when uniform or minor Chinese UI noise, and splits substantial mixed lines", () => {
  assert.deepEqual(planAutoTranslation("文件\nThe quick brown fox jumps over the lazy dog."), {
    mode: "single",
    direction: "en-zh",
  });
  assert.deepEqual(planAutoTranslation("设置\nEnable automatic updates"), {
    mode: "single",
    direction: "en-zh",
  });
  assert.deepEqual(planAutoTranslation("你好\n世界"), {
    mode: "single",
    direction: "zh-en",
  });

  assert.deepEqual(planAutoTranslation("系统设置 保存 取消\r\nEnable automatic updates\r\nCheck for updates"), {
    mode: "single",
    direction: "en-zh",
  });

  const mixed = planAutoTranslation("请阅读以下中文说明后再继续\r\nEnable automatic updates\r\nCheck for updates");
  assert.equal(mixed.mode, "split");
  assert.deepEqual(mixed.runs, [
    { text: "请阅读以下中文说明后再继续", sep: "\r\n", direction: "zh-en" },
    { text: "Enable automatic updates\r\nCheck for updates", sep: "", direction: "en-zh" },
  ]);
});

test("translateWithAutoDirection batches alternating lines by resolved direction and preserves line separators", async () => {
  const calls = [];
  const result = await translateWithAutoDirection(
    "系统设置 保存 取消\nEnable automatic updates\n关闭 确定\nCheck for updates",
    "auto",
    async (text, direction) => {
      calls.push({ text, direction });
      return text
        .split("\n")
        .map((line) => `[${direction}]${line}`)
        .join("\n");
    },
  );
  assert.deepEqual(calls, [
    { text: "系统设置 保存 取消\n关闭 确定", direction: "zh-en" },
    { text: "Enable automatic updates\nCheck for updates", direction: "en-zh" },
  ]);
  assert.equal(
    result,
    "[zh-en]系统设置 保存 取消\n[en-zh]Enable automatic updates\n[zh-en]关闭 确定\n[en-zh]Check for updates",
  );
});

test("translateBlocksWithAutoDirection separates Chinese and English blocks while batching same-direction blocks", async () => {
  const calls = [];
  const translated = await translateBlocksWithAutoDirection(
    ["系统设置 保存 取消", "Enable automatic updates", "确定 取消 Save changes"],
    "auto",
    async (text, direction) => {
      calls.push({ text, direction });
      return text
        .split("\n")
        .map((line) => `[${direction}]${line}`)
        .join("\n");
    },
  );
  assert.deepEqual(calls, [
    { text: "系统设置 保存 取消", direction: "zh-en" },
    { text: "Enable automatic updates\n确定 取消 Save changes", direction: "en-zh" },
  ]);
  assert.deepEqual(translated, {
    texts: ["[zh-en]系统设置 保存 取消", "[en-zh]Enable automatic updates", "[en-zh]确定 取消 Save changes"],
    error: null,
  });
});

test("a long page goes out in several requests, and one that fails leaves only its own blocks out", async () => {
  const blocks = ["a", "b", "c", "d"].map((letter) => `${letter} `.repeat(1200).trim());
  const sent = [];
  const shout = async (text) => {
    sent.push([...text].length);
    if (text.startsWith("c")) throw new Error("busy");
    return text.toUpperCase();
  };
  const { texts, error } = await translateBlocksWithAutoDirection(blocks, "en-zh", shout);
  assert.deepEqual(sent, [4799, 4799]);
  assert.deepEqual(texts, [blocks[0].toUpperCase(), blocks[1].toUpperCase(), null, null]);
  assert.equal(error.message, "busy");
  await assert.rejects(translateBlocksWithAutoDirection([blocks[2]], "en-zh", shout), /busy/);
});

test("requests take turns, and none goes out once the translation is no longer wanted", async () => {
  const blocks = Array.from({ length: 6 }, (_, index) => `block ${index}`);
  let running = 0;
  let most = 0;
  const slow = (answer) => async (text) => {
    running += 1;
    most = Math.max(most, running);
    await new Promise((done) => setTimeout(done, 1));
    running -= 1;
    return answer(text);
  };
  const oneLine = slow((text) => text.replaceAll("\n", " "));
  assert.deepEqual((await translateBlocksWithAutoDirection(blocks, "en-zh", oneLine)).texts, blocks);
  assert.equal(most, 3);
  most = 0;
  await translateBlocksWithAutoDirection(blocks, "en-zh", oneLine, { parallel: 1 });
  assert.equal(most, 1);
  const sent = [];
  const closing = slow((text) => {
    sent.push(text);
    return "one line";
  });
  await assert.rejects(translateBlocksWithAutoDirection(blocks, "en-zh", closing, { wanted: () => sent.length < 2, parallel: 1 }).then(({ error }) => { throw error; }), { code: "canceled" });
  assert.deepEqual(sent, [blocks.join("\n"), "block 0"]);
});

test("one block over the limit is split where a word ends and joined back", async () => {
  const sent = [];
  const long = "word ".repeat(1500).trim();
  const { texts } = await translateBlocksWithAutoDirection([long], "zh-en", async (text) => {
    sent.push(text.length);
    return text;
  });
  assert.ok(sent.length === 2 && sent.every((length) => length <= 5000));
  assert.deepEqual(texts, [long]);
});

test("blank lines between Chinese and English paragraphs stay where they were", async () => {
  const calls = [];
  const translated = await translateWithAutoDirection("明天上午开会讨论\n\nPlease bring the report\r\n\r\n谢谢大家", "auto", async (text, direction) => {
    calls.push(text);
    return text.split("\n").map((line) => `[${direction}]${line}`).join("\n");
  });
  assert.equal(translated, "[zh-en]明天上午开会讨论\n\n[en-zh]Please bring the report\r\n\r\n[zh-en]谢谢大家");
  assert.deepEqual(calls, ["明天上午开会讨论\n谢谢大家", "Please bring the report"]);
});

test("translateWithEngineDirection passes auto through unless split, and labels only the Chinese-led batch", async () => {
  const calls = [];
  const run = async (text, direction) => {
    calls.push({ text, direction });
    return text;
  };
  await translateWithEngineDirection("こんにちは", "auto", run);
  await translateWithEngineDirection("你好世界", "auto", run);
  await translateWithEngineDirection("系统设置 保存 取消\nEnable automatic updates", "auto", run);
  await translateWithEngineDirection("你好", "ja-zh", run);
  assert.deepEqual(calls, [
    { text: "こんにちは", direction: "auto" },
    { text: "你好世界", direction: "auto" },
    { text: "系统设置 保存 取消", direction: "zh-en" },
    { text: "Enable automatic updates", direction: "auto" },
    { text: "你好", direction: "ja-zh" },
  ]);
});
