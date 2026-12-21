import { createHash, createHmac, randomBytes } from "node:crypto";
import { request as httpRequest } from "node:http";
import { mkdir, readFile, readdir, rm, stat, writeFile } from "node:fs/promises";
import { join } from "node:path";

const FUYU_DIR = "__FUYU_DIR__";
const NOTES_DIR = join(FUYU_DIR, "agent-notifications");
const CONFIG_FILE = join(FUYU_DIR, "agent-approval.json");
const ROUTE = "/opencode/permission";
const QUESTION_ROUTE = "/opencode/question";
const WAIT_MS = 140000;
const REPLIES = new Set(["once", "always", "reject"]);
const open = new Map();

async function fuyuDirExists() {
  try {
    return (await stat(FUYU_DIR)).isDirectory();
  } catch {
    return false;
  }
}

function noteFile(id) {
  return join(NOTES_DIR, `opencode-plugin-${String(id).replace(/[^A-Za-z0-9_.-]/g, "_")}.json`);
}

async function note(request, waiting = { hook_event_name: "PermissionRequest" }) {
  try {
    if (!(await fuyuDirExists())) return;
    await mkdir(NOTES_DIR, { recursive: true });
    await writeFile(noteFile(request.id), JSON.stringify({ ...waiting, session_id: request.sessionID }));
  } catch {}
}

function asList(value) {
  if (Array.isArray(value)) return value.filter((item) => typeof item === "string");
  return typeof value === "string" && value ? [value] : [];
}

function normalize(type, props) {
  if (!props || typeof props.id !== "string" || typeof props.sessionID !== "string") return null;
  if (type === "permission.asked") {
    return {
      id: props.id,
      sessionID: props.sessionID,
      permission: typeof props.permission === "string" ? props.permission : "",
      patterns: asList(props.patterns),
      metadata: props.metadata && typeof props.metadata === "object" ? props.metadata : {},
    };
  }
  return {
    id: props.id,
    sessionID: props.sessionID,
    permission: typeof props.type === "string" ? props.type : "",
    patterns: asList(props.pattern),
    metadata: props.metadata && typeof props.metadata === "object" ? props.metadata : {},
    message: typeof props.title === "string" ? props.title : undefined,
  };
}

function normalizeQuestion(props) {
  if (!props || typeof props.id !== "string" || typeof props.sessionID !== "string") return null;
  if (!Array.isArray(props.questions) || props.questions.length === 0) return null;
  return { id: props.id, sessionID: props.sessionID, questions: props.questions };
}

async function readEndpoint(file) {
  try {
    const config = JSON.parse((await readFile(file, "utf8")).replace(/^﻿/, ""));
    if (!Number.isInteger(config.port) || typeof config.token !== "string" || !config.token) return null;
    return config;
  } catch {
    return null;
  }
}

async function endpoint() {
  const names = await readdir(FUYU_DIR).catch(() => []);
  const lanes = names.filter((name) => /^agent-approval\.lane-\d+\.json$/.test(name)).sort();
  const configs = [];
  for (const file of [CONFIG_FILE, ...lanes.map((name) => join(FUYU_DIR, name))]) {
    const config = await readEndpoint(file);
    if (config) configs.push(config);
  }
  return configs.length ? configs : null;
}

async function post(configs, body, signal, route = ROUTE) {
  for (const config of configs) {
    const result = await postTo(config, body, signal, route);
    if (result.reached || signal?.aborted) return result.answer;
  }
  return null;
}

function digest(data) {
  return createHash("sha256").update(data).digest("hex");
}

function sign(token, text) {
  return createHmac("sha256", String(token)).update(text).digest("hex");
}

function postTo(config, body, signal, route) {
  const nonce = randomBytes(16).toString("hex");
  const time = String(Math.floor(Date.now() / 1000));
  const bodyHash = digest(body);
  return new Promise((resolve) => {
    const req = httpRequest(
      {
        host: "127.0.0.1",
        port: config.port,
        path: route,
        method: "POST",
        signal,
        timeout: WAIT_MS,
        headers: {
          "Content-Type": "application/json",
          "Content-Length": Buffer.byteLength(body),
          "X-Fuyu-Nonce": nonce,
          "X-Fuyu-Time": time,
          "X-Fuyu-Signature": sign(config.token, `fuyu-approval-request\n${nonce}\n${time}\n${route}\n${bodyHash}`),
        },
      },
      (res) => {
        if (res.statusCode !== 200) {
          res.resume();
          resolve({ reached: false, answer: null });
          return;
        }
        const chunks = [];
        res.on("data", (chunk) => chunks.push(chunk));
        res.on("error", () => resolve({ reached: true, answer: null }));
        res.on("end", () => {
          const raw = Buffer.concat(chunks);
          const wanted = sign(config.token, `fuyu-approval-response\n${nonce}\n${bodyHash}\n${digest(raw)}`);
          if (res.headers["x-fuyu-signature"] !== wanted) {
            resolve({ reached: false, answer: null });
            return;
          }
          try {
            resolve({ reached: true, answer: JSON.parse(raw.toString("utf8")) });
          } catch {
            resolve({ reached: true, answer: null });
          }
        });
      },
    );
    req.on("timeout", () => req.destroy());
    req.on("error", (error) => resolve({ reached: error?.code !== "ECONNREFUSED", answer: null }));
    req.end(body);
  });
}

async function reply(client, request, answer) {
  const raw = client?._client;
  if (answer.message && raw && typeof raw.post === "function") {
    try {
      const result = await raw.post({
        url: "/permission/{requestID}/reply",
        path: { requestID: request.id },
        body: { reply: answer.reply, message: answer.message },
        headers: { "Content-Type": "application/json" },
      });
      if (result && !result.error) return;
    } catch {}
  }
  try {
    await client.postSessionIdPermissionsPermissionId({
      path: { id: request.sessionID, permissionID: request.id },
      body: { response: answer.reply },
    });
  } catch {}
}

async function answerQuestion(client, request, answers) {
  const raw = client?._client;
  if (!raw || typeof raw.post !== "function") return;
  try {
    await raw.post({
      url: "/question/{requestID}/reply",
      path: { requestID: request.id },
      body: { answers },
      headers: { "Content-Type": "application/json" },
    });
  } catch {}
}

function isAnswers(value, count) {
  return (
    Array.isArray(value) &&
    value.length === count &&
    value.every((answer) => Array.isArray(answer) && answer.length > 0 && answer.every((label) => typeof label === "string"))
  );
}

async function ask(client, request, directory, controller) {
  const config = await endpoint();
  if (!config || controller.signal.aborted) return;
  const answer = await post(config, JSON.stringify({ ...request, cwd: directory }), controller.signal, QUESTION_ROUTE);
  if (controller.signal.aborted || !open.has(request.id)) return;
  if (!answer || !isAnswers(answer.answers, request.questions.length)) return;
  await answerQuestion(client, request, answer.answers);
  settle(request.id);
}

function track(request) {
  if (!request || open.has(request.id)) return null;
  const controller = new AbortController();
  open.set(request.id, { controller, sessionID: request.sessionID });
  return controller;
}

function settle(id) {
  const entry = open.get(id);
  if (!entry) return;
  open.delete(id);
  entry.controller.abort();
  rm(noteFile(id), { force: true }).catch(() => {});
}

async function decide(client, request, directory, controller) {
  const config = await endpoint();
  if (!config || controller.signal.aborted) return;
  const answer = await post(config, JSON.stringify({ ...request, cwd: directory }), controller.signal);
  if (controller.signal.aborted || !open.has(request.id)) return;
  if (!answer || !REPLIES.has(answer.reply)) return;
  await reply(client, request, answer);
  settle(request.id);
}

async function server({ client, directory }) {
  if (process.env.FUYU_AGENT_STATUS === "off") return {};
  return {
    event: async ({ event }) => {
      const props = event?.properties;
      switch (event?.type) {
        case "permission.asked":
        case "permission.updated": {
          const request = normalize(event.type, props);
          const controller = track(request);
          if (!controller) return;
          await note(request);
          decide(client, request, directory, controller).catch(() => {});
          return;
        }
        case "question.asked": {
          const request = normalizeQuestion(props);
          const controller = track(request);
          if (!controller) return;
          await note(request, { hook_event_name: "Notification", notification_type: "ask_user_question" });
          ask(client, request, directory, controller).catch(() => {});
          return;
        }
        case "permission.replied":
        case "question.replied":
        case "question.rejected":
          settle(props?.requestID ?? props?.permissionID);
          return;
        case "session.idle":
        case "session.error":
        case "session.deleted": {
          const sessionID = props?.sessionID ?? props?.info?.id;
          for (const [id, entry] of open) {
            if (entry.sessionID === sessionID) settle(id);
          }
          return;
        }
        default:
      }
    },
  };
}

export default { id: "fuyu-island", server, setup: async () => {} };
