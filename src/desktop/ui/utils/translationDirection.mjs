function isHanCodePoint(code) {
  return (code >= 0x3400 && code <= 0x4dbf) || (code >= 0x4e00 && code <= 0x9fff) || (code >= 0xf900 && code <= 0xfaff);
}

const LETTER_RE = /\p{L}/u;

export function countScript(text) {
  let han = 0;
  let otherLetters = 0;
  let otherWords = 0;
  let inOtherWord = false;
  for (const ch of text) {
    const code = ch.codePointAt(0);
    if (code !== undefined && isHanCodePoint(code)) {
      han += 1;
      inOtherWord = false;
    } else if (LETTER_RE.test(ch)) {
      otherLetters += 1;
      if (!inOtherWord) {
        otherWords += 1;
        inOtherWord = true;
      }
    } else {
      inOtherWord = false;
    }
  }
  return { han, otherLetters, otherWords };
}

export function resolveAutoSegmentDirection(text) {
  const { han, otherLetters, otherWords } = countScript(text);
  if (han > 0 && (han * 2 >= otherLetters || (otherWords > 0 && otherWords <= 2 && han >= otherWords * 3))) {
    return "zh-en";
  }
  return "en-zh";
}

function splitLinesWithSeparators(text) {
  const lines = [];
  let start = 0;
  for (let index = 0; index < text.length; index += 1) {
    if (text[index] === "\r" && text[index + 1] === "\n") {
      lines.push({ text: text.slice(start, index), sep: "\r\n" });
      index += 1;
      start = index + 1;
    } else if (text[index] === "\n") {
      lines.push({ text: text.slice(start, index), sep: "\n" });
      start = index + 1;
    }
  }
  lines.push({ text: text.slice(start), sep: "" });
  return lines;
}

export function planAutoTranslation(text) {
  const lines = splitLinesWithSeparators(text);
  const annotated = lines.map((line) => {
    const counts = countScript(line.text);
    const hasLetters = counts.han > 0 || counts.otherLetters > 0;
    return {
      ...line,
      hasLetters,
      direction: hasLetters ? resolveAutoSegmentDirection(line.text) : null,
    };
  });
  let hasZh = false;
  let hasEn = false;
  for (const line of annotated) {
    if (line.direction === "zh-en") hasZh = true;
    else if (line.direction === "en-zh") hasEn = true;
  }
  if (!hasZh) return { mode: "single", direction: "en-zh" };
  if (!hasEn) return { mode: "single", direction: "zh-en" };

  const total = countScript(text);
  if (total.han * 4 < total.otherLetters) {
    return { mode: "single", direction: "en-zh" };
  }

  const firstDirection = annotated.find((line) => line.direction !== null)?.direction ?? "en-zh";
  const runs = [];
  for (const line of annotated) {
    const dir = line.direction ?? (runs.length > 0 ? runs[runs.length - 1].direction : firstDirection);
    const last = runs[runs.length - 1];
    if (last && last.direction === dir) {
      last.text = `${last.text}${last.sep}${line.text}`;
      last.sep = line.sep;
    } else {
      runs.push({ text: line.text, sep: line.sep, direction: dir });
    }
  }
  return { mode: "split", runs };
}

function splitNonEmptyLines(count, translated) {
  const parts = translated
    .split(/\r?\n/)
    .map((part) => part.trim())
    .filter((part) => part.length > 0);
  return parts.length === count ? parts : null;
}

async function translateGroup(items, direction, run) {
  if (items.length === 1) {
    return [await run(items[0], direction)];
  }
  const canBatch = items.every((item) => !/[\r\n]/.test(item));
  if (canBatch) {
    const joined = items.join("\n");
    const split = splitNonEmptyLines(items.length, await run(joined, direction));
    if (split) return split;
  }
  return Promise.all(items.map((item) => run(item, direction)));
}

export async function translateWithAutoDirection(text, direction, run) {
  if (direction !== "auto") {
    return run(text, direction);
  }
  const plan = planAutoTranslation(text);
  if (plan.mode === "single") {
    return run(text, plan.direction);
  }
  const byDirection = new Map();
  plan.runs.forEach((entry, index) => {
    const list = byDirection.get(entry.direction) ?? [];
    list.push({ index, text: entry.text.trimEnd() });
    byDirection.set(entry.direction, list);
  });
  const outputs = new Array(plan.runs.length);
  await Promise.all(
    [...byDirection.entries()].map(async ([dir, group]) => {
      const translated = await translateGroup(
        group.map((entry) => entry.text),
        dir,
        run,
      );
      group.forEach((entry, offset) => {
        outputs[entry.index] = translated[offset];
      });
    }),
  );
  const blankTail = (text) => text.slice(text.trimEnd().length);
  return plan.runs.map((entry, index) => `${outputs[index].trimEnd()}${blankTail(entry.text)}${entry.sep}`).join("");
}

export async function translateWithEngineDirection(text, direction, run) {
  if (direction !== "auto" || planAutoTranslation(text).mode === "single") {
    return run(text, direction);
  }
  return translateWithAutoDirection(text, direction, (chunk, dir) => run(chunk, dir === "zh-en" ? "zh-en" : "auto"));
}

const MAX_REQUEST_LENGTH = 5000;
const MAX_PARALLEL = 3;

function takeTurns(run, parallel, wanted) {
  const waiting = [];
  let running = 0;
  const next = () => {
    if (running >= parallel || waiting.length === 0) return;
    running += 1;
    waiting.shift()();
  };
  return async (...args) => {
    await new Promise((start) => {
      waiting.push(start);
      next();
    });
    try {
      if (!wanted()) throw Object.assign(new Error("The translation is no longer wanted."), { code: "canceled" });
      return await run(...args);
    } finally {
      running -= 1;
      next();
    }
  };
}
const BREAK_RE = /[\s，。！？；,.!?;]/u;

function splitLongText(text) {
  const letters = [...text];
  const parts = [];
  let start = 0;
  while (letters.length - start > MAX_REQUEST_LENGTH) {
    const limit = start + MAX_REQUEST_LENGTH;
    let end = limit;
    while (end > start + MAX_REQUEST_LENGTH / 2 && !BREAK_RE.test(letters[end - 1])) end -= 1;
    if (!BREAK_RE.test(letters[end - 1])) end = limit;
    parts.push(letters.slice(start, end).join(""));
    start = end;
  }
  parts.push(letters.slice(start).join(""));
  return parts.map((part) => part.trim()).filter((part) => part.length > 0);
}

async function translateBlock(text, direction, run) {
  const parts = await Promise.all(splitLongText(text).map((part) => run(part, direction)));
  return parts.map((part) => part.replace(/\s*\n\s*/g, " ").trim()).join(/-(zh|ja)/.test(direction) ? "" : " ");
}

function batchBlocks(entries) {
  const batches = [];
  let length = 0;
  for (const entry of entries) {
    const size = [...entry.text].length + 1;
    const last = batches[batches.length - 1];
    if (last && length + size <= MAX_REQUEST_LENGTH) {
      last.push(entry);
      length += size;
    } else {
      batches.push([entry]);
      length = size;
    }
  }
  return batches;
}

export async function translateBlocksWithAutoDirection(texts, direction, ask, { parallel = MAX_PARALLEL, wanted = () => true } = {}) {
  const run = takeTurns(ask, parallel, wanted);
  const groups = new Map();
  texts.forEach((text, index) => {
    const dir = direction === "auto" ? resolveAutoSegmentDirection(text) : direction;
    const list = groups.get(dir) ?? [];
    list.push({ index, text });
    groups.set(dir, list);
  });
  const outputs = new Array(texts.length).fill(null);
  const errors = [];
  const translateBatch = async (batch, dir) => {
    if (batch.length > 1) {
      const together = splitNonEmptyLines(batch.length, await run(batch.map((entry) => entry.text).join("\n"), dir));
      if (together) {
        batch.forEach((entry, offset) => { outputs[entry.index] = together[offset]; });
        return;
      }
    }
    await Promise.all(batch.map((entry) =>
      translateBlock(entry.text, dir, run).then((text) => { outputs[entry.index] = text; }, (error) => { errors.push(error); }),
    ));
  };
  await Promise.all([...groups].flatMap(([dir, entries]) =>
    batchBlocks(entries).map((batch) => translateBatch(batch, dir).catch((error) => { errors.push(error); })),
  ));
  if (errors.length > 0 && outputs.every((text) => text === null)) throw errors[0];
  return { texts: outputs, error: errors[0] ?? null };
}
