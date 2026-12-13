import assert from "node:assert/strict";
import { mkdtemp, readFile, readdir, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import test from "node:test";
import { fileURLToPath, pathToFileURL } from "node:url";
import { isDeepStrictEqual } from "node:util";

const ROOT = join(dirname(fileURLToPath(import.meta.url)), "../../..");
const TEMPLATE_PATH = join(ROOT, "src/desktop/tauri/crates/fuyu-kernel/src/agent_status/hooks/fuyu-dsh-plugin.js");

function fakeCordis() {
  const listeners = new Map();
  const disposers = [];
  const ctx = {
    on(event, fn, options) {
      const list = listeners.get(event) ?? [];
      list.push({ fn, options });
      listeners.set(event, list);
    },
    inject() {},
    effect(setup) {
      const cleanup = setup();
      if (typeof cleanup === "function") disposers.push(cleanup);
    },
  };
  return {
    ctx,
    listener(event) {
      return listeners.get(event)?.[0];
    },
    emit(event, ...args) {
      for (const { fn } of listeners.get(event) ?? []) fn(...args);
    },
    async dispose() {
      await Promise.all(disposers.splice(0).map((fn) => fn()));
    },
  };
}

async function loadPlugin(fuyuDir) {
  const template = await readFile(TEMPLATE_PATH, "utf8");
  const code = template.replace("\"__FUYU_DIR__\"", JSON.stringify(fuyuDir));
  const path = join(fuyuDir, `plugin-${Date.now()}-${Math.random().toString(16).slice(2)}.mjs`);
  await writeFile(path, code, "utf8");
  return import(pathToFileURL(path).href);
}

async function notes(fuyuDir) {
  const dir = join(fuyuDir, "agent-notifications");
  const names = (await readdir(dir).catch(() => [])).sort();
  const read = await Promise.all(names.map(async (name) => {
    try {
      return { name, body: JSON.parse(await readFile(join(dir, name), "utf8")) };
    } catch (error) {
      if (error?.code === "ENOENT" || error instanceof SyntaxError) return null;
      throw error;
    }
  }));
  return read.filter(Boolean);
}

async function eventually(read, expected) {
  const deadline = Date.now() + 2000;
  let actual = await read();
  while (!isDeepStrictEqual(actual, expected) && Date.now() < deadline) {
    await new Promise((resolve) => setTimeout(resolve, 10));
    actual = await read();
  }
  assert.deepEqual(actual, expected);
}

async function settled() {
  await new Promise((resolve) => setTimeout(resolve, 30));
}

function deferred() {
  let resolve;
  let reject;
  const promise = new Promise((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

const session = { id: "dsh-session-1", header: { id: "dsh-session-1", cwd: "/work/demo" } };
const question = { id: "q1", question: "Which database?", options: [{ label: "Postgres" }, { label: "SQLite" }] };

async function withPlugin(run) {
  const fuyuDir = await mkdtemp(join(tmpdir(), "fuyu-dsh-questions-"));
  const cordis = fakeCordis();
  try {
    const plugin = await loadPlugin(fuyuDir);
    plugin.apply(cordis.ctx);
    await run(cordis, fuyuDir);
  } finally {
    await cordis.dispose();
    await rm(fuyuDir, { recursive: true, force: true });
  }
}

test("a DSH question marks the session waiting and passes through to DSH's own answerer", async () => {
  await withPlugin(async (cordis, fuyuDir) => {
    const listener = cordis.listener("user-questions/request");
    assert.equal(listener?.options?.prepend, true);

    const answer = { answers: [{ id: "q1", selected: ["SQLite"] }] };
    const ui = deferred();
    let delegated = 0;
    const pending = listener.fn(
      { questions: [question], agent: { session }, wait: { callId: "call-7", timed: true } },
      () => {
        delegated += 1;
        return ui.promise;
      },
    );
    await settled();
    assert.equal(delegated, 1);
    await eventually(() => notes(fuyuDir), [
      {
        name: "dsh-question-call-7-1.json",
        body: { hook_event_name: "Notification", notification_type: "ask_user_question", session_id: "dsh-session-1" },
      },
    ]);

    ui.resolve(answer);
    assert.deepEqual(await pending, answer);
    await settled();
    await eventually(() => notes(fuyuDir), []);
  });
});

test("a cancelled or failed question clears its note and keeps DSH's error", async () => {
  await withPlugin(async (cordis, fuyuDir) => {
    const listener = cordis.listener("user-questions/request").fn;
    const controller = new AbortController();
    const ui = deferred();
    const pending = listener({ questions: [question], agent: { session }, signal: controller.signal }, () => ui.promise);
    await settled();
    await eventually(async () => (await notes(fuyuDir)).length, 1);

    controller.abort();
    await settled();
    await eventually(() => notes(fuyuDir), []);
    const failure = Object.assign(new Error("aborted"), { code: "ASK_ABORTED" });
    ui.reject(failure);
    await assert.rejects(pending, (error) => error === failure);

    assert.deepEqual(await listener({ questions: [question], agent: { session }, signal: controller.signal }, async () => "next"), "next");
    await settled();
    await eventually(() => notes(fuyuDir), []);
  });
});

test("turn end, session disposal and plugin disposal clear open question notes", async () => {
  await withPlugin(async (cordis, fuyuDir) => {
    const listener = cordis.listener("user-questions/request").fn;
    const other = { id: "dsh-session-2", header: {} };
    void listener({ questions: [question], agent: { session } }, () => new Promise(() => {}));
    void listener({ questions: [question], agent: { session: other } }, () => new Promise(() => {}));
    await settled();
    await eventually(async () => (await notes(fuyuDir)).map((note) => note.body.session_id), ["dsh-session-1", "dsh-session-2"]);

    cordis.emit("session/event", session, { type: "turn/end", data: { reason: "completed" } });
    await settled();
    await eventually(async () => (await notes(fuyuDir)).map((note) => note.body.session_id), ["dsh-session-2"]);

    void listener({ questions: [question], agent: { session } }, () => new Promise(() => {}));
    await settled();
    cordis.emit("session/disposed", other);
    await settled();
    await eventually(async () => (await notes(fuyuDir)).map((note) => note.body.session_id), ["dsh-session-1"]);

    await cordis.dispose();
    await settled();
    await eventually(() => notes(fuyuDir), []);
  });
});

test("an approval-intent question counts as a permission wait", async () => {
  await withPlugin(async (cordis, fuyuDir) => {
    const listener = cordis.listener("user-questions/request").fn;
    const approval = {
      id: "a1",
      question: "Allow screen control?",
      detail: "Control the browser",
      options: [{ label: "Allow" }, { label: "Deny" }],
      intent: { kind: "approval", approve: "Allow", reject: "Deny" },
    };
    void listener({ questions: [approval], agent: { session } }, () => new Promise(() => {}));
    await settled();
    await eventually(async () => (await notes(fuyuDir)).map((note) => note.body), [
      { hook_event_name: "PermissionRequest", session_id: "dsh-session-1" },
    ]);
  });
});

test("the plugin writes no note when Fuyu's folder is gone or status is off", async () => {
  const fuyuDir = await mkdtemp(join(tmpdir(), "fuyu-dsh-questions-gone-"));
  const plugin = await loadPlugin(fuyuDir);
  const cordis = fakeCordis();
  plugin.apply(cordis.ctx);
  await rm(fuyuDir, { recursive: true, force: true });
  const answer = { answers: [] };
  assert.equal(await cordis.listener("user-questions/request").fn({ questions: [question], agent: { session } }, async () => answer), answer);
  await settled();
  await assert.rejects(readdir(fuyuDir), { code: "ENOENT" });
  await cordis.dispose();

  const previous = process.env.FUYU_AGENT_STATUS;
  process.env.FUYU_AGENT_STATUS = "off";
  try {
    const off = fakeCordis();
    plugin.apply(off.ctx);
    assert.equal(off.listener("user-questions/request"), undefined);
  } finally {
    if (previous === undefined) delete process.env.FUYU_AGENT_STATUS;
    else process.env.FUYU_AGENT_STATUS = previous;
  }
});
