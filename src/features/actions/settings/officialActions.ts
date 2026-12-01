import type { DraftDoc, DraftStep } from "./draft.ts";

export type SampleKey =
  | "github-search"
  | "bing-search"
  | "timestamp"
  | "json-format"
  | "base64"
  | "url-codec"
  | "summarize-todo"
  | "translate-copy"
  | "vscode"
  | "exchange-rate";

export type SamplePlatform = "macos" | "windows";

export const SAMPLE_ENGINES = { fuyu: ">=0.3.15-beta.4" };
export const SAMPLE_VERSION = "1.0.0";
export const TEXT_SURFACES = ["selection", "clipboard", "search"];
export const MARKET_SAMPLE_NAMES: Readonly<Record<Exclude<SampleKey, "vscode">, string>> = {
  "github-search": "github-search",
  "bing-search": "bing-search",
  timestamp: "timestamp-convert",
  "json-format": "json-format",
  base64: "base64",
  "url-codec": "url-codec",
  "summarize-todo": "summarize-to-todo",
  "translate-copy": "translate-and-copy",
  "exchange-rate": "exchange-rate",
};

const STAMP = String.raw`-?\d{9,13}`;
const DATE = String.raw`\d{4}[-/]\d{1,2}[-/]\d{1,2}(?:[ T]\d{1,2}:\d{2}(?::\d{2}(?:\.\d{1,3})?)?(?:Z|[+-]\d{2}:?\d{2})?)?`;
const BASE64 = String.raw`(?=[\s\S]{8})(?=[^A-Za-z]*[A-Za-z])(?=[^0-9+/=]*[0-9+/=])(?:[A-Za-z0-9+/]{4})+(?:[A-Za-z0-9+/]{2}==|[A-Za-z0-9+/]{3}=)?`;
const ESCAPE = String.raw`%[0-9A-Fa-f]{2}`;
const CURRENCIES = ["USD", "CNY", "EUR", "JPY", "GBP", "HKD", "KRW", "AUD", "CAD", "CHF", "SGD", "THB", "INR"];

const both = (zh: string, en: string) => ({ "zh-CN": zh, en });

const VSCODE_STEP: Record<SamplePlatform, DraftStep> = {
  macos: { type: "run", program: "/usr/bin/open", args: ["-a", "Visual Studio Code", "{{input|trim}}"] },
  windows: { type: "run", program: "rundll32.exe", args: ["url.dll,FileProtocolHandler", "vscode://file/{{input|trim}}"] },
};

type Body = { title: unknown; steps: DraftStep[]; [field: string]: unknown };

const BODIES: Record<Exclude<SampleKey, "vscode">, Body> = {
  "github-search": {
    title: both("用 GitHub 搜", "Search with GitHub"),
    description: both("在 GitHub 上搜选中的文字：代码、仓库、issue", "Search GitHub for the selected text: code, repositories and issues"),
    icon: "search-code",
    keywords: ["GitHub", "搜索", "代码", "仓库", "search", "code", "repository"],
    keyword: "gh",
    accepts: { input: "text", maxLength: 2000 },
    surfaces: TEXT_SURFACES,
    steps: [{ type: "openUrl", url: "https://github.com/search?q={{input|url}}" }],
  },
  "bing-search": {
    title: both("用必应搜", "Search with Bing"),
    description: both("用必应搜选中的文字，在浏览器里打开结果", "Search Bing for the selected text and open the results in the browser"),
    icon: "search",
    keywords: ["必应", "Bing", "搜索", "网页", "search", "web"],
    keyword: "bing",
    accepts: { input: "text", maxLength: 2000 },
    surfaces: TEXT_SURFACES,
    steps: [{ type: "openUrl", url: "https://www.bing.com/search?q={{input|url}}" }],
  },
  timestamp: {
    title: both("时间戳互转", "Timestamp ⇄ date"),
    description: both(
      "Unix 时间戳（秒或毫秒）换成本地时间，日期换成秒级时间戳，按输入自动判断方向",
      "Turns a Unix timestamp (seconds or milliseconds) into local time, or a date into a timestamp in seconds, picking the direction from the input",
    ),
    icon: "calendar-clock",
    keywords: ["时间戳", "日期", "时间", "转换", "timestamp", "date", "unix", "epoch"],
    keyword: "ts",
    accepts: { input: "text", maxLength: 64, match: { regex: String.raw`^\s*(?:${STAMP}|${DATE})\s*$` } },
    surfaces: TEXT_SURFACES,
    steps: [
      { id: "stamp", type: "transform", op: "replace", text: "{{input|trim}}", pattern: `^(?!${STAMP}$)[\\s\\S]*$`, replacement: "0" },
      { id: "date", type: "transform", op: "timestamp-to-date", text: "{{steps.stamp}}", unit: "auto" },
      { id: "day", type: "transform", op: "replace", text: "{{input|trim}}", pattern: `^${STAMP}$`, replacement: "2000-01-01" },
      { id: "seconds", type: "transform", op: "date-to-timestamp", text: "{{steps.day}}", unit: "s" },
      {
        id: "result",
        type: "transform",
        op: "replace",
        text: "{{input|trim}}\n{{steps.date}}\n{{steps.seconds}}",
        pattern: String.raw`^(?:${STAMP}\n([^\n]*)\n[^\n]*|[^\n]*\n[^\n]*\n([^\n]*))$`,
        replacement: "$1$2",
      },
      { type: "show", text: "{{steps.result}}", actions: ["copy", "paste"] },
    ],
  },
  "json-format": {
    title: both("JSON 格式化", "Format JSON"),
    description: both("把 JSON 整理成两格缩进，可以复制或粘贴回去", "Indents JSON by two spaces, ready to copy or paste back"),
    icon: "braces",
    keywords: ["JSON", "格式化", "美化", "缩进", "format", "pretty", "indent"],
    keyword: "json",
    accepts: { input: "text", match: "json" },
    surfaces: TEXT_SURFACES,
    steps: [
      { id: "formatted", type: "transform", op: "json-format", text: "{{input}}" },
      { type: "show", text: "{{steps.formatted}}", actions: ["copy", "paste"] },
    ],
  },
  base64: {
    title: both("Base64 编解码", "Base64 encode / decode"),
    description: both(
      "像 Base64 的文字解码成原文，其他文字编码成 Base64，按输入自动判断方向",
      "Decodes text that looks like Base64 and encodes anything else, picking the direction from the input",
    ),
    icon: "binary",
    keywords: ["Base64", "编码", "解码", "转换", "encode", "decode"],
    keyword: "b64",
    accepts: { input: "text", maxLength: 100000 },
    surfaces: TEXT_SURFACES,
    steps: [
      { id: "plain", type: "transform", op: "replace", text: "{{input|trim}}", pattern: `^${BASE64}$`, replacement: "" },
      { id: "encoded", type: "transform", op: "base64-encode", text: "{{steps.plain}}" },
      { id: "packed", type: "transform", op: "replace", text: "{{input|trim}}", pattern: `^(?!${BASE64}$)[\\s\\S]*$`, replacement: "" },
      { id: "decoded", type: "transform", op: "base64-decode", text: "{{steps.packed}}" },
      { type: "show", text: "{{steps.encoded}}{{steps.decoded}}", actions: ["copy", "paste"] },
    ],
  },
  "url-codec": {
    title: both("网址编解码", "URL encode / decode"),
    description: both(
      "带 %XX 的文字解码成原文，其他文字编码成网址能用的格式，按输入自动判断方向",
      "Decodes text with %XX escapes and percent-encodes anything else, picking the direction from the input",
    ),
    icon: "link",
    keywords: ["网址", "URL", "编码", "解码", "百分号", "encode", "decode", "percent"],
    keyword: "urlc",
    accepts: { input: "text", maxLength: 100000 },
    surfaces: TEXT_SURFACES,
    steps: [
      { id: "plain", type: "transform", op: "replace", text: "{{input|trim}}", pattern: `^[\\s\\S]*${ESCAPE}[\\s\\S]*$`, replacement: "" },
      { id: "encoded", type: "transform", op: "url-encode", text: "{{steps.plain}}" },
      { id: "escaped", type: "transform", op: "replace", text: "{{input|trim}}", pattern: `^(?![\\s\\S]*${ESCAPE})[\\s\\S]*$`, replacement: "" },
      { id: "decoded", type: "transform", op: "url-decode", text: "{{steps.escaped}}" },
      { type: "show", text: "{{steps.encoded}}{{steps.decoded}}", actions: ["copy", "paste"] },
    ],
  },
  "summarize-todo": {
    title: both("总结成待办", "Summarize to to-do"),
    description: both("让 AI 把选中的文字总结成一句话，加到今天的待办，原文放进备注", "Has AI sum up the selection in one line and adds it to today's to-dos, with the full text as the note"),
    icon: "list-plus",
    keywords: ["待办", "总结", "AI", "摘要", "todo", "summary", "task"],
    accepts: { input: "text", minLength: 20, maxLength: 20000 },
    surfaces: TEXT_SURFACES,
    steps: [
      { id: "sum", type: "ai", task: "summarize", text: "{{input}}" },
      { type: "todo", title: "{{steps.sum|first-line|truncate:120}}", date: "{{today}}", note: "{{input}}" },
      { type: "show", text: both("已加到今天的待办：{{steps.sum|first-line}}", "Added to today: {{steps.sum|first-line}}") },
    ],
  },
  "translate-copy": {
    title: both("翻译后复制", "Translate and copy"),
    description: both("用翻译设置里的 AI 翻译选中的文字，译文直接放进剪贴板", "Translates the selection with the AI from your translation settings and puts the result on the clipboard"),
    icon: "languages",
    keywords: ["翻译", "复制", "剪贴板", "AI", "translate", "copy", "clipboard"],
    accepts: { input: "text", maxLength: 20000 },
    surfaces: TEXT_SURFACES,
    steps: [
      { id: "translated", type: "ai", task: "translate", text: "{{input}}" },
      { type: "copy", text: "{{steps.translated}}" },
      { type: "show", text: both("已复制：{{steps.translated}}", "Copied: {{steps.translated}}"), actions: ["paste"] },
    ],
  },
  "exchange-rate": {
    title: both("查汇率", "Exchange rate"),
    description: both(
      "查两种货币今天的汇率，数据是欧洲央行每天的参考汇率，来自免密钥的 Frankfurter（frankfurter.dev）",
      "Looks up today's rate between two currencies: the European Central Bank's daily reference rates from Frankfurter (frankfurter.dev), no key needed",
    ),
    icon: "coins",
    keywords: ["汇率", "货币", "外汇", "换算", "exchange", "currency", "rate", "forex"],
    keyword: "fx",
    accepts: { input: "none" },
    params: [
      { id: "from", label: both("从", "From"), type: "select", options: CURRENCIES, default: "USD" },
      { id: "to", label: both("换成", "To"), type: "select", options: CURRENCIES, default: "CNY" },
    ],
    surfaces: ["search", "island"],
    steps: [
      { id: "reply", type: "http", method: "GET", url: "https://api.frankfurter.dev/v2/rate/{{params.from|url}}/{{params.to|url}}", timeoutMs: 10000 },
      { id: "rate", type: "transform", op: "json-get", text: "{{steps.reply}}", path: "rate" },
      { id: "date", type: "transform", op: "json-get", text: "{{steps.reply}}", path: "date" },
      {
        type: "show",
        text: both("1 {{params.from}} = {{steps.rate}} {{params.to}}（{{steps.date}}，欧洲央行）", "1 {{params.from}} = {{steps.rate}} {{params.to}} ({{steps.date}}, ECB)"),
        actions: ["copy"],
      },
    ],
  },
};

function vscodeBody(platform: SamplePlatform): Body {
  return {
    title: both("在 VS Code 打开路径", "Open path in VS Code"),
    description: both(
      "把选中的文件或文件夹路径交给 VS Code 打开；会在电脑上运行程序，只能自己建，市场不收",
      "Opens the selected file or folder path in VS Code. It runs a program on this computer, so it is a template only, not in the market",
    ),
    icon: "code-xml",
    keywords: ["VS Code", "编辑器", "路径", "打开", "editor", "path", "open", "vscode"],
    platforms: [platform],
    accepts: { input: "text", match: "path", maxLength: 1000 },
    surfaces: TEXT_SURFACES,
    steps: [structuredClone(VSCODE_STEP[platform])],
  };
}

export const SAMPLE_KEYS: readonly SampleKey[] = [
  "github-search",
  "bing-search",
  "timestamp",
  "json-format",
  "base64",
  "url-codec",
  "summarize-todo",
  "translate-copy",
  "vscode",
  "exchange-rate",
];

export function sampleIdOf(key: SampleKey): string {
  return key === "vscode" ? "@fuyu/open-in-vscode" : `@fuyu/${MARKET_SAMPLE_NAMES[key]}`;
}

export function officialSample(key: SampleKey, platform: SamplePlatform = "windows"): DraftDoc {
  const body = key === "vscode" ? vscodeBody(platform) : structuredClone(BODIES[key]);
  return { format: 1, id: sampleIdOf(key), version: SAMPLE_VERSION, ...body, engines: { ...SAMPLE_ENGINES } };
}

export function marketSampleText(key: Exclude<SampleKey, "vscode">): string {
  const { format, id, version, title, description, icon, keywords, keyword, engines, platforms, accepts, params, surfaces, steps } = officialSample(key);
  return `${JSON.stringify({ format, id, version, title, description, icon, keywords, keyword, engines, platforms, accepts, params, surfaces, steps }, null, 2)}\n`;
}
