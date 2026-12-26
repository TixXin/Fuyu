import { randomBytes } from "node:crypto";
import { readFileSync } from "node:fs";
import { createServer, type IncomingMessage, type Server, type ServerResponse } from "node:http";
import { homedir } from "node:os";
import { join } from "node:path";
import type { Context } from "@fuyu/plugin-base";
import { aiV1, approvalsV1 } from "@fuyu/plugin-services";
import { openOwnFile, storedObject, type LoadedFile } from "../../../../../packages/own-data-file/src/index.mjs";
import { ANSWER_WITHIN_MS, createAsker, type Asked } from "./askIsland.ts";
import { createRequestCheck, NONCE_HEADER, sameText, SIGNATURE_HEADER, signReply } from "./hookAuth.ts";
import { antigravityPresent, install, installed, layoutOf, MAX_INPUT_BYTES, systemRootOf, uninstall, type Layout } from "./install.ts";
import { bindLocale, currentLocale } from "./locale.ts";
import { DEFAULT_CONFIG, METHODS, MODES, normalizeConfig, remember, STRICTEST_CONFIG, TOPICS, type AiState, type ApprovalConfig, type ApprovalMode, type ApprovalState, type ProblemCode, type RecentCall, type Verdict } from "./model.ts";
import { cliDecidesAlone, isCliSession, parseCliRules, passesQuietly, parseToolCall, replyFor, replyWithoutAnswer, WATCHED_TOOL, type HookReply, type NoAnswer, type ToolCall } from "./policy.ts";
import { submissionFor } from "./submission.ts";
import { screen, TRIAGE_SYSTEM, TRIAGE_TIMEOUT_MS, type Screen } from "./triage.ts";

export const name = "@fuyu/antigravity-approval";
export const inject = {
  clients: null,
  "approvals/v1": { required: false },
  "ai/v1": { required: false },
};

const VERSION = "0.4.8";

function configFrom(raw: unknown): ApprovalConfig {
  const source = storedObject(raw, "allowPrefixes");
  if (source.mode !== undefined && !MODES.includes(source.mode as ApprovalMode)) throw new Error("it has an unknown mode");
  return normalizeConfig(source);
}

function readCliRules(home: string) {
  try {
    return parseCliRules(JSON.parse(readFileSync(join(home, ".gemini", "antigravity-cli", "settings.json"), "utf8")));
  } catch {
    return parseCliRules(null);
  }
}

function readBody(req: IncomingMessage): Promise<string | null> {
  return new Promise((resolve) => {
    let size = 0;
    const chunks: Buffer[] = [];
    req.on("data", (chunk: Buffer) => {
      size += chunk.length;
      if (size > MAX_INPUT_BYTES) {
        resolve(null);
        req.destroy();
        return;
      }
      chunks.push(chunk);
    });
    req.on("end", () => resolve(Buffer.concat(chunks).toString("utf8")));
    req.on("error", () => resolve(null));
  });
}

export function apply(ctx: Context) {
  const approvals = ctx.services.get(approvalsV1);
  const ai = ctx.services.get(aiV1);
  // eslint-disable-next-line fuyu/review-sensitive -- the plugin installs its Antigravity hook under ~/.gemini and reads the agy CLI permission rules there
  const home = homedir();
  const layout: Layout = layoutOf(home);
  bindLocale(ctx);
  let settingsLost = false;
  const configOf = ({ value, fresh }: LoadedFile<ApprovalConfig>): ApprovalConfig => {
    settingsLost = value === null && !fresh;
    return value ?? normalizeConfig(null, fresh ? DEFAULT_CONFIG : STRICTEST_CONFIG);
  };
  const file = openOwnFile<ApprovalConfig>(join(ctx.dataDir, "config.json"), {
    parse: configFrom,
    locale: currentLocale,
    every: (run, ms) => ctx.setInterval(run, ms),
    back: (loaded) => {
      const before = config.mode;
      config = configOf(loaded);
      void followMode(before);
    },
  });
  let config = configOf(file.load());
  let server: Server | null = null;
  const pending = new Set<() => Promise<void>>();
  let disposed = false;
  let problem: ProblemCode | null = null;
  let recent: RecentCall[] = [];
  let aiState: AiState | null = null;
  let chain: Promise<unknown> = Promise.resolve();

  const snapshot = (): ApprovalState => ({ config, settingsLost, ai: aiState, installed: server !== null && installed(layout), problem, recent, updatedAt: Date.now() });
  const publish = () => ctx.clients.publish(TOPICS.state, snapshot());
  const note = (call: ToolCall, verdict: Verdict) => {
    recent = remember(recent, { at: Date.now(), command: call.command || call.toolName, verdict });
    publish();
  };

  const readAi = async (): Promise<AiState | null> => {
    try {
      const status = await ai.status({});
      aiState = { ready: status.ready, local: status.local };
    } catch {
      aiState = null;
    }
    return aiState;
  };

  const recheckApprovals = async () => {
    if (problem !== "no-approvals") return;
    try {
      await approvals.list();
      if (problem === "no-approvals") problem = null;
    } catch {
      return;
    }
  };

  const withinTime = <T>(work: Promise<T>): Promise<T | null> =>
    new Promise((resolve) => {
      const cancel = ctx.setTimeout(() => resolve(null), TRIAGE_TIMEOUT_MS);
      work.then(
        (value) => {
          void cancel();
          resolve(value);
        },
        () => {
          void cancel();
          resolve(null);
        },
      );
    });

  const askModel = async (prompt: string): Promise<string | null> => {
    const status = await readAi();
    if (!status?.ready || (!status.local && !config.allowCloudAi)) return null;
    const answer = await withinTime(ai.ask({ system: TRIAGE_SYSTEM, messages: [{ role: "user", text: prompt }] }));
    return answer?.text ?? null;
  };

  const askIsland = createAsker({
    submit: (request: ReturnType<typeof submissionFor>) => approvals.submit(request),
    later: (run, ms) => ctx.setTimeout(run, ms),
    now: () => Date.now(),
  });

  const withoutAnswer = (call: ToolCall, why: NoAnswer): HookReply => {
    const reply = replyWithoutAnswer(why, config.mode);
    note(call, reply ? "unanswered" : "ask");
    return reply;
  };

  const judge = async (raw: string, asker: Asked): Promise<HookReply> => {
    const until = Date.now() + ANSWER_WITHIN_MS;
    let call: ToolCall | null = null;
    try {
      call = parseToolCall(JSON.parse(raw));
    } catch {
      return null;
    }
    if (!call || call.toolName !== WATCHED_TOOL || config.mode === "turbo") return null;
    const quiet = passesQuietly(call.command, config) || (config.followCliRules && isCliSession(call.transcriptPath) && cliDecidesAlone(call.command, readCliRules(home)));
    if (quiet) {
      note(call, "skipped");
      return null;
    }
    if (config.mode === "triage") {
      const verdict: Screen = await screen(call.command, call.cwd, askModel);
      if (verdict !== "review") {
        note(call, verdict);
        return null;
      }
    }
    try {
      const result = await askIsland(submissionFor(call, currentLocale()), until, asker);
      if (result.kind === "dropped") return null;
      if (result.kind !== "answered") return withoutAnswer(call, result.kind);
      if (problem === "no-approvals") problem = null;
      note(call, result.outcome.decision);
      return replyFor(result.outcome);
    } catch (error) {
      const code = (error as { code?: unknown } | null)?.code;
      if (code !== "not-ready") return withoutAnswer(call, code === "timeout" ? "expired" : "failed");
      problem = "no-approvals";
      note(call, "ask");
      return null;
    }
  };

  const answer = (res: ServerResponse, reply: HookReply, sign: (text: string) => string | null) => {
    const text = reply === null ? "" : JSON.stringify(reply);
    const signature = sign(text);
    res.writeHead(200, { ...(text ? { "content-type": "application/json" } : {}), ...(signature ? { [SIGNATURE_HEADER]: signature } : {}) });
    res.end(text);
  };

  const replyOnce = (raw: string, res: ServerResponse) =>
    new Promise<HookReply>((resolve) => {
      const asker: Asked = { gone: false, onGone: null };
      const leave = () => {
        asker.gone = true;
        asker.onGone?.();
      };
      const sent = new Promise<void>((done) => {
        res.on("finish", done);
        res.on("close", done);
      });
      const stopNow = () => {
        resolve(replyWithoutAnswer("stopped", config.mode));
        leave();
        return sent;
      };
      pending.add(stopNow);
      void sent.then(() => {
        pending.delete(stopNow);
        leave();
      });
      judge(raw, asker).then(resolve, () => resolve(replyWithoutAnswer("failed", config.mode)));
    });

  const refuse = (res: ServerResponse) => {
    res.writeHead(404);
    res.end();
  };

  const listen = (key: string) =>
    new Promise<Server>((resolve, reject) => {
      const signed = createRequestCheck(key);
      const next = createServer((req, res) => {
        if (req.method !== "POST" || req.url !== "/pre-tool-use") return refuse(res);
        void readBody(req).then(async (raw) => {
          if (raw === null) return refuse(res);
          const nonce = req.headers[NONCE_HEADER];
          const bySignature = signed(nonce, req.headers[SIGNATURE_HEADER], raw);
          if (!bySignature && !sameText(req.headers["x-fuyu-key"], key)) return refuse(res);
          const reply = await replyOnce(raw, res);
          answer(res, reply, (text) => (bySignature ? signReply(key, nonce as string, raw, text) : null));
        });
      });
      next.once("error", reject);
      next.listen(0, "127.0.0.1", () => resolve(next));
    });

  function removeHook() {
    try {
      uninstall(layout);
    } catch {
      void 0;
    }
  }

  async function stop() {
    removeHook();
    const current = server;
    server = null;
    if (current) {
      const closed = new Promise<void>((resolve) => current.close(() => resolve()));
      while (pending.size > 0) await Promise.all([...pending].map((stopNow) => stopNow()));
      (current as Server & { closeAllConnections?: () => void }).closeAllConnections?.();
      await closed;
    }
  }

  async function start() {
    problem = null;
    if (disposed || config.mode === "turbo") return;
    if (!antigravityPresent(layout)) {
      problem = "no-antigravity";
      return;
    }
    const key = randomBytes(24).toString("hex");
    try {
      server = await listen(key);
      if (disposed) {
        await stop();
        return;
      }
      const address = server.address();
      const port = typeof address === "object" && address ? address.port : 0;
      install(layout, { node: process.execPath, platform: process.platform, systemRoot: systemRootOf(process.env), version: VERSION, port, key });
    } catch {
      problem = "start-failed";
      await stop();
    }
  }

  const restart = () => {
    chain = chain.then(async () => {
      await stop();
      await start();
      publish();
    });
    return chain;
  };

  const followMode = async (before: ApprovalMode) => {
    if ((before === "turbo") !== (config.mode === "turbo") || (config.mode !== "turbo" && server === null)) await restart();
    else publish();
  };

  ctx.clients.handle(METHODS.state, async () => {
    await chain;
    await Promise.all([readAi(), recheckApprovals()]);
    return snapshot();
  });

  file.editing(ctx.clients)(METHODS.setConfig, async (patch: unknown) => {
    if (disposed) return snapshot();
    const before = config;
    const next = normalizeConfig(patch, before);
    file.save(next);
    settingsLost = false;
    config = next;
    await followMode(before.mode);
    return snapshot();
  });

  ctx.effect(() => () => {
    disposed = true;
    removeHook();
    const task = chain.then(stop);
    chain = task;
    return task;
  }, "antigravity-approval");

  void restart();
}
