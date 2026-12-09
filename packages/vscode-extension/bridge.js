const crypto = require("node:crypto");
const fs = require("node:fs");
const http = require("node:http");
const os = require("node:os");
const path = require("node:path");
const { pickTerminal } = require("./match.js");

const MAX_BODY_BYTES = 64 * 1024;
const MAX_PROMPT_BYTES = 32 * 1024;

function defaultBridgesDir() {
  return path.join(os.homedir(), ".fuyu", "editor-bridges");
}

function normalizePids(input) {
  if (!Array.isArray(input)) return [];
  return input
    .map((value) => (typeof value === "number" ? value : Number.parseInt(String(value), 10)))
    .filter((pid) => Number.isInteger(pid) && pid > 0);
}

function timingSafeMatch(actual, expected) {
  const a = Buffer.from(String(actual ?? ""), "utf8");
  const b = Buffer.from(String(expected ?? ""), "utf8");
  if (a.length !== b.length) return false;
  return crypto.timingSafeEqual(a, b);
}

function readJsonBody(req) {
  return new Promise((resolve, reject) => {
    const chunks = [];
    let total = 0;
    req.on("data", (chunk) => {
      total += chunk.length;
      if (total > MAX_BODY_BYTES) {
        reject(Object.assign(new Error("body too large"), { status: 413, code: "PAYLOAD_TOO_LARGE" }));
        req.destroy();
        return;
      }
      chunks.push(chunk);
    });
    req.on("end", () => {
      try {
        const raw = Buffer.concat(chunks).toString("utf8");
        resolve(raw.trim() ? JSON.parse(raw) : {});
      } catch {
        reject(Object.assign(new Error("invalid json"), { status: 400, code: "BAD_JSON" }));
      }
    });
    req.on("error", reject);
  });
}

function writeJson(res, status, payload) {
  const body = Buffer.from(JSON.stringify(payload), "utf8");
  res.writeHead(status, {
    "Content-Type": "application/json; charset=utf-8",
    "Content-Length": String(body.length),
    Connection: "close",
  });
  res.end(body);
}

async function resolveMatchingTerminal(listTerminals, query) {
  const terminals = await listTerminals();
  const snapshots = await Promise.all(
    terminals.map(async (terminal) => ({
      processId: await Promise.resolve(terminal.processId).catch(() => undefined),
      name: terminal.name,
    })),
  );
  const index = pickTerminal(snapshots, query);
  return index >= 0 ? terminals[index] : null;
}

function startBridge({
  listTerminals,
  bridgesDir = defaultBridgesDir(),
  pid = process.pid,
  appName = "VS Code",
  bearer = crypto.randomBytes(32).toString("hex"),
} = {}) {
  const expectedAuth = `Bearer ${bearer}`;
  const server = http.createServer(async (req, res) => {
    if (req.method !== "POST") {
      writeJson(res, 405, { ok: false, errorCode: "METHOD_NOT_ALLOWED" });
      return;
    }
    if (!timingSafeMatch(req.headers.authorization, expectedAuth)) {
      writeJson(res, 401, { ok: false, errorCode: "UNAUTHORIZED" });
      return;
    }
    let body;
    try {
      body = await readJsonBody(req);
    } catch (error) {
      writeJson(res, error?.status || 400, { ok: false, errorCode: error?.code || "BAD_JSON" });
      return;
    }
    const query = {
      pids: normalizePids(body?.pids),
      title: typeof body?.title === "string" ? body.title : "",
    };
    if (req.url === "/probe") {
      const terminal = await resolveMatchingTerminal(listTerminals, query);
      writeJson(res, 200, terminal ? { matched: true, terminalName: terminal.name ?? "" } : { matched: false });
      return;
    }
    if (req.url === "/send-text") {
      const text = typeof body?.text === "string" ? body.text : "";
      if (!text.trim() || Buffer.byteLength(text, "utf8") > MAX_PROMPT_BYTES) {
        writeJson(res, 400, { ok: false, errorCode: "INVALID_TEXT" });
        return;
      }
      const terminal = await resolveMatchingTerminal(listTerminals, query);
      if (!terminal) {
        writeJson(res, 404, { ok: false, errorCode: "TERMINAL_NOT_FOUND" });
        return;
      }
      terminal.sendText(text, body?.addNewLine !== false);
      writeJson(res, 200, { ok: true, terminalName: terminal.name ?? "" });
      return;
    }
    writeJson(res, 404, { ok: false, errorCode: "NOT_FOUND" });
  });

  const recordPath = path.join(bridgesDir, `vscode-${pid}.json`);
  let closed = false;

  const ready = new Promise((resolve, reject) => {
    server.once("error", reject);
    server.listen(0, "127.0.0.1", () => {
      const address = server.address();
      const port = typeof address === "object" && address ? address.port : 0;
      try {
        fs.mkdirSync(bridgesDir, { recursive: true, mode: 0o700 });
        fs.writeFileSync(
          recordPath,
          JSON.stringify({ pid, port, bearer, appName, version: 1 }),
          { encoding: "utf8", mode: 0o600 },
        );
      } catch {}
      resolve({ port, bearer, recordPath });
    });
  });

  function stop() {
    if (closed) return Promise.resolve();
    closed = true;
    try {
      fs.rmSync(recordPath, { force: true });
    } catch {}
    return new Promise((resolve) => server.close(() => resolve()));
  }

  return { ready, stop, recordPath };
}

module.exports = { startBridge, defaultBridgesDir };
