import type { Context } from "@fuyu/plugin-base";
import { aiV1, selectionV1 } from "@fuyu/plugin-services";
import { islandApi } from "./island-api.ts";
import { bindLocale, currentLocale } from "./locale.ts";
import { EMPTY_STATE, METHODS, MAX_QUESTION, TOPICS, buildPrompt, detailOf, isAskMode, problemOf, type AskMode, type AskState } from "./model.ts";

export const name = "@fuyu/selection-ask";
export const inject = { clients: null, commands: null, island: { required: false } };

const PAGE_ID = "@fuyu/selection-ask";
const ASK_TIMEOUT_MS = 120_000;
const COMMAND_TITLE = { "zh-CN": "选中文字问 AI", en: "Ask AI about selection" };

export function apply(ctx: Context) {
  bindLocale(ctx);
  const selection = ctx.services.get(selectionV1);
  const ai = ctx.services.get(aiV1);
  let state: AskState = { ...EMPTY_STATE };
  let run = 0;

  function publish(patch: Partial<AskState>): AskState {
    state = { ...state, ...patch, updatedAt: Date.now() };
    ctx.clients.publish(TOPICS.state, state);
    return state;
  }

  function fail(error: unknown, patch: Partial<AskState> = {}): AskState {
    return publish({ ...patch, status: "error", problem: problemOf(error), detail: detailOf(error) });
  }

  async function answer(mode: AskMode, question: string): Promise<AskState> {
    const picked = state.selection;
    if (!picked) return publish({ status: "error", problem: "no-selection", detail: null });
    const id = ++run;
    publish({ status: "asking", mode, question, answer: "", problem: null, detail: null });
    try {
      const status = await ai.status({});
      if (!status.ready) return id === run ? publish({ status: "error", problem: "ai-not-ready", detail: null }) : state;
      const prompt = buildPrompt(mode, question, picked, currentLocale());
      let streamed = "";
      const result = await ai.ask(
        { messages: [{ role: "user", text: prompt.user }], system: prompt.system },
        {
          timeoutMs: ASK_TIMEOUT_MS,
          onProgress: ({ piece }) => {
            if (id !== run || typeof piece !== "string") return;
            streamed += piece;
            publish({ answer: streamed });
          },
        },
      );
      return id === run ? publish({ status: "done", answer: result.text }) : state;
    } catch (error) {
      return id === run ? fail(error) : state;
    }
  }

  async function readAndAsk(): Promise<AskState> {
    const id = ++run;
    publish({ status: "reading", problem: null, detail: null, answer: "" });
    let read;
    try {
      read = await selection.get({});
    } catch (error) {
      if (id === run) fail(error);
      await openPage();
      return state;
    }
    if (id !== run) return state;
    if (!read.text) {
      publish({ status: "error", problem: "no-selection", detail: null, app: read.app });
      await openPage();
      return state;
    }
    publish({ selection: read.text, truncated: read.truncated, app: read.app, source: read.source, question: "" });
    await openPage();
    return answer(state.mode === "custom" ? "explain" : state.mode, "");
  }

  async function openPage(): Promise<void> {
    const island = islandApi(ctx);
    try {
      await island?.open?.(PAGE_ID);
    } catch {
      return;
    }
  }

  ctx.clients.handle(METHODS.getState, async () => state);

  ctx.clients.handle(METHODS.ask, async (params?: { mode?: unknown; question?: unknown }) => {
    const mode = isAskMode(params?.mode) ? params.mode : "explain";
    const question = typeof params?.question === "string" ? params.question.slice(0, MAX_QUESTION) : "";
    return answer(mode, question);
  });

  ctx.commands.register("ask", () => readAndAsk(), { title: COMMAND_TITLE });
}
