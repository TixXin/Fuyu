import { spawn } from "node:child_process";

const PROGRAM = "__PROGRAM__";
const AGENT = "__AGENT__";
const REPLIES = new Set(["once", "always", "reject"]);
const open = new Map();
const titles = new Map();
const parents = new Map();
const prompts = new Set();
const replies = new Map();
let queue = Promise.resolve();

function relay(channel, body, options) {
  return new Promise((resolve) => {
    let child;
    try {
      child = spawn(PROGRAM, ["relay", channel, AGENT], { ...options, windowsHide: true, stdio: ["pipe", "pipe", "ignore"] });
    } catch {
      resolve(null);
      return;
    }
    const out = [];
    child.on("error", () => resolve(null));
    child.stdout.on("data", (chunk) => out.push(chunk));
    child.on("close", () => {
      try {
        resolve(JSON.parse(Buffer.concat(out).toString("utf8")));
      } catch {
        resolve(null);
      }
    });
    child.stdin.on("error", () => {});
    child.stdin.end(JSON.stringify(body));
  });
}

function cut(value, most) {
  return typeof value === "string" ? value.slice(0, most) : undefined;
}

function brief(args) {
  if (!args || typeof args !== "object") return {};
  return {
    command: cut(args.command, 2000),
    file_path: cut(args.filePath ?? args.file_path ?? args.path, 2000),
    url: cut(args.url, 2000),
    pattern: cut(args.pattern, 2000),
    description: cut(args.description, 500),
  };
}

function say(directory, event, sessionID, extra) {
  if (!sessionID || parents.has(sessionID)) return;
  const body = { hook_event_name: event, session_id: sessionID, cwd: directory, title: titles.get(sessionID), ...extra };
  queue = queue.then(() => relay("status", body, { timeout: 10000 })).catch(() => {});
}

const NAMES = { bash: "Bash", shell: "Bash", edit: "Edit", patch: "Edit", write: "Write", read: "Read", webfetch: "WebFetch" };

function list(value) {
  if (Array.isArray(value)) return value.filter((item) => typeof item === "string");
  return typeof value === "string" && value ? [value] : [];
}

function call(props, type) {
  const action = type === "permission.asked" ? props.permission : props.type;
  const patterns = list(type === "permission.asked" ? props.patterns : props.pattern);
  const meta = props.metadata && typeof props.metadata === "object" ? props.metadata : {};
  const name = NAMES[action] ?? (typeof action === "string" && action ? action : AGENT);
  const path = meta.filepath ?? meta.filePath ?? meta.path ?? patterns[0];
  let input;
  if (name === "Bash") input = { command: meta.command ?? patterns.join("\n") };
  else if (name === "Edit" || name === "Write" || name === "Read") input = { file_path: path, diff: meta.diff };
  else if (name === "WebFetch") input = { url: meta.url ?? patterns[0] };
  else input = { ...meta, patterns };
  const note = props.title ?? meta.description;
  if (note) input.description = note;
  const rules = list(props.always).map((pattern) => ({ toolName: name, ruleContent: pattern }));
  return {
    tool_name: name,
    tool_input: input,
    permission_suggestions: rules.length ? [{ type: "addRules", behavior: "allow", rules }] : undefined,
  };
}

async function reply(client, request, answer) {
  const raw = client?._client;
  if ((answer.message || !request.sessionID) && raw && typeof raw.post === "function") {
    try {
      const result = await raw.post({
        url: "/permission/{requestID}/reply",
        path: { requestID: request.id },
        body: { reply: answer.reply, message: answer.message || undefined },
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

function fits(answers, count) {
  return (
    Array.isArray(answers) &&
    answers.length === count &&
    answers.every((one) => Array.isArray(one) && one.length > 0 && one.every((label) => typeof label === "string"))
  );
}

function settle(id) {
  const entry = open.get(id);
  if (!entry) return;
  open.delete(id);
  entry.controller.abort();
}

async function ask(channel, request, body, done) {
  if (open.has(request.id)) return;
  const controller = new AbortController();
  open.set(request.id, { controller, sessionID: request.sessionID });
  const answer = await relay(channel, body, { signal: controller.signal });
  if (controller.signal.aborted || !open.has(request.id) || !answer) return;
  await done(answer);
}

function permission(client, directory, props, type) {
  if (typeof props?.id !== "string" || typeof props.sessionID !== "string") return;
  const session = parents.get(props.sessionID) ?? props.sessionID;
  const body = { hook_event_name: "PermissionRequest", session_id: session, cwd: directory, ...call(props, type) };
  ask("approval", props, body, async (answer) => {
    if (!REPLIES.has(answer.reply)) return;
    await reply(client, props, answer);
    settle(props.id);
  }).catch(() => {});
}

function question(client, directory, props) {
  if (typeof props?.id !== "string" || typeof props.sessionID !== "string") return;
  if (!Array.isArray(props.questions) || props.questions.length === 0) return;
  const questions = props.questions.map((one) => ({
    question: one.question,
    header: one.header,
    multiSelect: one.multiple === true,
    options: (one.options ?? []).map((option) => ({ label: option.label, description: option.description })),
  }));
  const body = {
    hook_event_name: "PreToolUse",
    session_id: parents.get(props.sessionID) ?? props.sessionID,
    cwd: directory,
    tool_name: "AskUserQuestion",
    tool_input: { questions },
  };
  ask("ask", props, body, async (answer) => {
    if (!fits(answer.answers, questions.length)) return;
    await answerQuestion(client, props, answer.answers);
    settle(props.id);
  }).catch(() => {});
}

function follow(directory, type, props) {
  const info = props?.info;
  const session = props?.sessionID ?? info?.id;
  if (type === "session.created" || type === "session.updated") {
    if (!info?.id) return;
    if (info.parentID) parents.set(info.id, info.parentID);
    if (info.title) titles.set(info.id, cut(info.title, 200));
    if (type === "session.created") say(info.directory ?? directory, "SessionStart", info.id, {});
    return;
  }
  if (type === "message.part.updated") {
    const part = props?.part;
    if (part?.type === "text" && !part.synthetic && !prompts.has(part.messageID)) replies.set(part.sessionID, cut(part.text, 4000));
    return;
  }
  if (type === "session.idle") {
    say(directory, "Stop", session, { last_assistant_message: replies.get(session) });
    replies.delete(session);
  } else if (type === "session.error") {
    say(directory, props?.error?.name === "MessageAbortedError" ? "Interrupt" : "StopFailure", session, {});
  } else if (type === "session.deleted") {
    say(directory, "SessionEnd", session, {});
  } else {
    return;
  }
  for (const [id, entry] of open) {
    if (entry.sessionID === session) settle(id);
  }
}

async function server({ client, directory }) {
  if (process.env.FUYU_AGENT_STATUS === "off") return {};
  return {
    "chat.message": async (input, output) => {
      if (output?.message?.id) prompts.add(output.message.id);
      const texts = (output?.parts ?? []).filter((part) => part.type === "text" && !part.synthetic);
      say(directory, "UserPromptSubmit", input?.sessionID, { prompt: cut(texts.map((part) => part.text).join("\n"), 4000) });
    },
    "tool.execute.before": async (input, output) => {
      say(directory, "PreToolUse", input?.sessionID, { tool_name: NAMES[input?.tool] ?? input?.tool, tool_input: brief(output?.args) });
    },
    "tool.execute.after": async (input) => {
      say(directory, "PostToolUse", input?.sessionID, { tool_name: NAMES[input?.tool] ?? input?.tool });
    },
    event: async ({ event }) => {
      const props = event?.properties;
      switch (event?.type) {
        case "permission.asked":
        case "permission.updated":
          permission(client, directory, props, event.type);
          return;
        case "question.asked":
          question(client, directory, props);
          return;
        case "permission.replied":
        case "question.replied":
        case "question.rejected":
          settle(props?.requestID ?? props?.permissionID);
          return;
        default:
          follow(directory, event?.type, props);
      }
    },
  };
}

export default { id: "fuyu-relay", server, setup: async () => {} };
