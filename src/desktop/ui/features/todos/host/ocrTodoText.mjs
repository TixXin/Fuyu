const IMAGE = /!\[[^\]\n]*\]\(<([^>\n]+\.png)>\)/gi;

export const MAX_OCR_TITLE_CHARS = 80;
export const MAX_TODO_NOTE_CHARS = 1000;
export const SHORT_SENDER_LINE_CHARS = 14;

export function noteImagePaths(text) {
  if (typeof text !== "string" || !text) return [];
  const seen = new Set();
  for (const match of text.matchAll(IMAGE)) seen.add(match[1]);
  return [...seen];
}

export function formatNoteImage(path, label = "截图") {
  const cleanLabel = String(label ?? "").replace(/[\]\r\n]/g, "").trim() || "截图";
  const cleanPath = String(path ?? "").replace(/[<>\r\n]/g, "").trim();
  return cleanPath ? `![${cleanLabel}](<${cleanPath}>)` : "";
}

export function stripNoteImages(text) {
  if (typeof text !== "string" || !text) return "";
  const lines = text.replace(/\r\n/g, "\n").split("\n");
  const kept = [];
  for (const rawLine of lines) {
    const hadImage = IMAGE.test(rawLine);
    IMAGE.lastIndex = 0;
    const without = rawLine.replace(IMAGE, " ").replace(/[\t ]{2,}/g, " ").trim();
    if (without || !hadImage) {
      kept.push(hadImage ? without : rawLine.trim());
    }
  }
  return kept.join("\n").trim();
}

export function composeTodoNote(text, imagePaths, label = "截图") {
  const uniquePaths = [];
  const seen = new Set();
  for (const raw of imagePaths ?? []) {
    const clean = String(raw ?? "").replace(/[<>\r\n]/g, "").trim();
    if (clean && !seen.has(clean)) {
      seen.add(clean);
      uniquePaths.push(clean);
    }
  }
  const fittedImages = [];
  let imagesChars = 0;
  for (const path of uniquePaths) {
    const tag = formatNoteImage(path, label);
    if (!tag) continue;
    const tagLen = [...tag].length;
    const nextLen = fittedImages.length === 0 ? tagLen : imagesChars + 1 + tagLen;
    if (nextLen > MAX_TODO_NOTE_CHARS) break;
    fittedImages.push(tag);
    imagesChars = nextLen;
  }
  const imagesPart = fittedImages.join(" ");
  const cleanText = stripNoteImages(text).replace(/[\r\n]+/g, " ").replace(/ {2,}/g, " ").trim();
  if (!imagesPart) {
    const chars = [...cleanText];
    return chars.length <= MAX_TODO_NOTE_CHARS ? cleanText : `${chars.slice(0, MAX_TODO_NOTE_CHARS - 1).join("").trimEnd()}…`;
  }
  if (!cleanText) return imagesPart;
  const budget = MAX_TODO_NOTE_CHARS - imagesChars - 1;
  if (budget <= 0) return imagesPart;
  const textChars = [...cleanText];
  const fittedText = textChars.length <= budget
    ? cleanText
    : budget === 1
      ? "…"
      : `${textChars.slice(0, budget - 1).join("").trimEnd()}…`;
  return `${fittedText} ${imagesPart}`;
}

export function extractOcrTodoFields(rawText) {
  if (typeof rawText !== "string" || !rawText.trim()) return { title: "", note: "" };
  const lines = rawText
    .replace(/\r\n?/g, "\n")
    .split("\n")
    .map((line) => line.replace(/[\t\u00a0 ]+/g, " ").trim())
    .filter(Boolean);
  if (lines.length === 0) return { title: "", note: "" };
  const firstChars = [...lines[0]];
  const candidateTitle = lines.length >= 2 && firstChars.length <= SHORT_SENDER_LINE_CHARS
    ? `${lines[0]} · ${lines[1]}`
    : lines[0];
  const candidateChars = [...candidateTitle];
  const title = candidateChars.length <= MAX_OCR_TITLE_CHARS
    ? candidateTitle
    : `${candidateChars.slice(0, MAX_OCR_TITLE_CHARS - 1).join("").trimEnd()}…`;
  const joined = lines.join(" · ");
  const note = joined === title ? "" : joined;
  return { title, note };
}
