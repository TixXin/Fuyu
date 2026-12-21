import assert from "node:assert/strict";
import { createServer } from "node:http";
import { mkdtemp, readFile, readdir, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import test from "node:test";
import { fileURLToPath, pathToFileURL } from "node:url";
import { replyHeaders, signedRequest } from "./islandSignature.mjs";

const ROOT = join(dirname(fileURLToPath(import.meta.url)), "../../..");
const TEMPLATE_PATH = join(ROOT, "src/desktop/tauri/crates/fuyu-kernel/src/agent_status/hooks/fuyu-opencode-plugin.js");
const TOKEN = "island-token";

const QUESTION = {
  id: "que_1",
  sessionID: "ses_1",
  questions: [
    {
      question: "Which database?",
      header: "DB",
      options: [
        { label: "Postgres", description: "relational" },
        { label: "SQLite", description: "file" },
      ],
    },
  ],
};

async function until(check, what) {
  const deadline = Date.now() + 3000;
  while (!(await check())) {
    assert.ok(Date.now() < deadline, `timed out waiting for ${what}`);
    await new Promise((resolve) => setTimeout(resolve, 20));
  }
}

async function readNote(fuyuDir, id) {
  try {
    return JSON.parse(await readFile(join(fuyuDir, "agent-notifications", `opencode-plugin-${id}.json`), "utf8"));
  } catch {
    return null;
  }
}

async function setUp(t) {
  const fuyuDir = await mkdtemp(join(tmpdir(), "fuyu-opencode-plugin-"));
  const requests = [];
  const server = createServer((req, res) => {
    let raw = "";
    req.setEncoding("utf8");
    req.on("data", (chunk) => (raw += chunk));
    req.on("end", () => {
      const entry = { url: req.url, signed: signedRequest(TOKEN, req, raw), req, raw, body: JSON.parse(raw), res, closed: false };
      res.on("close", () => (entry.closed = true));
      requests.push(entry);
    });
  });
  await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
  await writeFile(join(fuyuDir, "agent-approval.json"), JSON.stringify({ port: server.address().port, token: TOKEN }));
  const template = await readFile(TEMPLATE_PATH, "utf8");
  const pluginPath = join(fuyuDir, "fuyu-island.mjs");
  await writeFile(pluginPath, template.replace('"__FUYU_DIR__"', JSON.stringify(fuyuDir)));
  const plugin = (await import(pathToFileURL(pluginPath).href)).default;
  const replies = [];
  const client = { _client: { post: async (options) => (replies.push(options), { data: true }) } };
  const hooks = await plugin.server({ client, directory: "/work/app" });
  const emit = (type, properties) => hooks.event({ event: { type, properties } });
  t.after(async () => {
    await emit("session.deleted", { sessionID: QUESTION.sessionID });
    await until(
      async () => (await readdir(join(fuyuDir, "agent-notifications")).catch(() => [])).length === 0,
      "all waiting notes to be removed",
    );
    server.closeAllConnections();
    await new Promise((resolve) => server.close(resolve));
    await rm(fuyuDir, { recursive: true, force: true });
  });
  return { fuyuDir, requests, replies, emit };
}

function answer(entry, body) {
  const text = JSON.stringify(body);
  entry.res.writeHead(200, replyHeaders(TOKEN, entry.req, entry.raw, text));
  entry.res.end(text);
}

test("an opencode question waits on the island and the island's labels answer it in opencode", async (t) => {
  const { fuyuDir, requests, replies, emit } = await setUp(t);
  await emit("question.asked", QUESTION);
  await until(() => requests.length === 1, "the island request");
  const [asked] = requests;
  assert.equal(asked.url, "/opencode/question");
  assert.ok(asked.signed, "the request is signed with the token and does not carry it");
  assert.deepEqual(asked.body, { ...QUESTION, cwd: "/work/app" });
  await until(async () => (await readNote(fuyuDir, "que_1")) !== null, "the waiting note");
  assert.deepEqual(await readNote(fuyuDir, "que_1"), {
    hook_event_name: "Notification",
    notification_type: "ask_user_question",
    session_id: "ses_1",
  });

  answer(asked, { answers: [["SQLite"]] });
  await until(() => replies.length === 1, "the reply to opencode");
  assert.equal(replies[0].url, "/question/{requestID}/reply");
  assert.deepEqual(replies[0].path, { requestID: "que_1" });
  assert.deepEqual(replies[0].body, { answers: [["SQLite"]] });
  await until(async () => (await readNote(fuyuDir, "que_1")) === null, "the waiting note to go");
});

test("a question answered in opencode first takes the island's card away and is not answered again", async (t) => {
  const { fuyuDir, requests, replies, emit } = await setUp(t);
  await emit("question.asked", QUESTION);
  await emit("question.asked", QUESTION);
  await until(() => requests.length === 1, "the island request");
  await emit("question.replied", { sessionID: "ses_1", requestID: "que_1", answers: [["Postgres"]] });
  await until(() => requests[0].closed, "the island request to be dropped");
  await until(async () => (await readNote(fuyuDir, "que_1")) === null, "the waiting note to go");
  assert.equal(requests.length, 1);
  assert.deepEqual(replies, []);
});

test("a hand-back or answers that do not fit leave the question to opencode", async (t) => {
  const { fuyuDir, requests, replies, emit } = await setUp(t);
  const two = { ...QUESTION, id: "que_2", questions: [...QUESTION.questions, { ...QUESTION.questions[0], question: "Why?" }] };
  await emit("question.asked", { ...QUESTION, id: "que_0" });
  await emit("question.asked", two);
  await until(() => requests.length === 2, "both island requests");
  answer(requests[0], {});
  answer(requests[1], { answers: [["SQLite"]] });
  await until(() => requests.every((entry) => entry.closed), "both answers to be read");

  await emit("question.asked", QUESTION);
  await until(() => requests.length === 3, "the third island request");
  answer(requests[2], { answers: [["Postgres"]] });
  await until(() => replies.length === 1, "the reply to opencode");
  assert.deepEqual(replies[0].path, { requestID: "que_1" });
  await until(async () => (await readNote(fuyuDir, "que_1")) === null, "the waiting note to go");
});
