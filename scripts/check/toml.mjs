const BARE_KEY = /[A-Za-z0-9_-]/;
const ESCAPES = { b: "\b", t: "\t", n: "\n", f: "\f", r: "\r", '"': '"', "\\": "\\" };

export function parseToml(source) {
  const text = source.replace(/^\uFEFF/, "").replace(/\r\n/g, "\n");
  let at = 0;

  const fail = (what) => {
    throw new Error(`TOML 第 ${text.slice(0, at).split("\n").length} 行：${what}`);
  };

  const skip = (newlines) => {
    for (;;) {
      const next = text[at];
      if (next === " " || next === "\t" || (newlines && next === "\n")) at += 1;
      else if (next === "#") while (at < text.length && text[at] !== "\n") at += 1;
      else return;
    }
  };

  const expect = (wanted) => {
    if (text[at] !== wanted) fail(`这里应该是 ${JSON.stringify(wanted)}`);
    at += 1;
  };

  const escape = (multiline) => {
    const next = text[at + 1];
    if (next === "u" || next === "U") {
      const length = next === "u" ? 4 : 8;
      const code = Number.parseInt(text.slice(at + 2, at + 2 + length), 16);
      at += 2 + length;
      return String.fromCodePoint(code);
    }
    if (multiline && /\s/.test(next ?? "")) {
      at += 1;
      while (/\s/.test(text[at] ?? "")) at += 1;
      return "";
    }
    if (!(next in ESCAPES)) fail("不认识的转义");
    at += 2;
    return ESCAPES[next];
  };

  const string = () => {
    const quote = text[at];
    const multiline = text.startsWith(quote.repeat(3), at);
    const close = multiline ? quote.repeat(3) : quote;
    at += close.length;
    if (multiline && text[at] === "\n") at += 1;
    let out = "";
    while (!text.startsWith(close, at)) {
      if (at >= text.length || (!multiline && text[at] === "\n")) fail("字符串没有结束");
      if (quote === '"' && text[at] === "\\") out += escape(multiline);
      else {
        out += text[at];
        at += 1;
      }
    }
    at += close.length;
    return out;
  };

  const key = () => {
    const parts = [];
    for (;;) {
      skip(false);
      if (text[at] === '"' || text[at] === "'") parts.push(string());
      else {
        const start = at;
        while (BARE_KEY.test(text[at] ?? "")) at += 1;
        if (start === at) fail("缺键名");
        parts.push(text.slice(start, at));
      }
      skip(false);
      if (text[at] !== ".") return parts;
      at += 1;
    }
  };

  const walk = (table, keys) =>
    keys.reduce((node, part) => {
      if (!Object.hasOwn(node, part)) node[part] = {};
      return Array.isArray(node[part]) ? node[part].at(-1) : node[part];
    }, table);

  const assign = (table, keys, value) => {
    const node = walk(table, keys.slice(0, -1));
    const last = keys.at(-1);
    if (Object.hasOwn(node, last)) fail(`${keys.join(".")} 写了两遍`);
    node[last] = value;
  };

  const items = (close, read) => {
    at += 1;
    for (;;) {
      skip(true);
      if (text[at] === close) break;
      read();
      skip(true);
      if (text[at] === ",") at += 1;
      else if (text[at] !== close) fail("缺逗号");
    }
    at += 1;
  };

  const value = () => {
    const next = text[at];
    if (next === '"' || next === "'") return string();
    if (next === "[") {
      const list = [];
      items("]", () => list.push(value()));
      return list;
    }
    if (next === "{") {
      const table = {};
      items("}", () => {
        const keys = key();
        expect("=");
        skip(false);
        assign(table, keys, value());
      });
      return table;
    }
    const start = at;
    while (at < text.length && !/[\s,\]}#]/.test(text[at])) at += 1;
    const word = text.slice(start, at);
    if (word === "true" || word === "false") return word === "true";
    if (/^\d{4}-\d{2}-\d{2}/.test(word)) return word;
    const number = Number(word.replaceAll("_", ""));
    if (!word || Number.isNaN(number)) fail(`看不懂的值 ${word}`);
    return number;
  };

  const root = {};
  let current = root;
  for (skip(true); at < text.length; skip(true)) {
    if (text[at] === "[") {
      const list = text[at + 1] === "[";
      at += list ? 2 : 1;
      const keys = key();
      expect("]");
      if (list) {
        expect("]");
        const parent = walk(root, keys.slice(0, -1));
        const name = keys.at(-1);
        parent[name] ??= [];
        parent[name].push((current = {}));
      } else current = walk(root, keys);
    } else {
      const keys = key();
      expect("=");
      skip(false);
      assign(current, keys, value());
    }
    skip(false);
    if (at < text.length) expect("\n");
  }
  return root;
}
