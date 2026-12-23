import { aiV1, translatorV1 } from "@fuyu/plugin-services";
import { defineBuiltinSeam } from "../../../../../../packages/plugin-base/src/app/builtinSeam.mjs";
import { fromRust, serviceCode } from "../../../utils/aiErrors.mjs";
import { translateWithEngineDirection } from "../../../utils/translationDirection.mjs";
import { provideMcpClientService } from "./mcp/service.mjs";

export const name = "ai-services";
export { fromRust, serviceCode };

const BUILTIN_ENGINES = new Set(["deepseek", "volcengine", "dashscope", "moonshot", "siliconflow", "openai", "custom"]);
const ENGINE_ID = /^[a-z][a-z0-9._-]{0,62}$/;
const ENGINE_FIELDS = new Set(["engine", "model"]);
const isObject = (value) => typeof value === "object" && value !== null && !Array.isArray(value);

function translatorError(code, message, data) {
  return Object.assign(new Error(message), { code, ...(data ? { data } : {}) });
}

function normalizeLabel(label) {
  if (label === undefined) return undefined;
  if (!isObject(label) || typeof label["zh-CN"] !== "string" || !label["zh-CN"].trim() || typeof label.en !== "string" || !label.en.trim()) {
    throw translatorError("bad-params", 'a translation engine label must be { "zh-CN", en } with non-empty text');
  }
  return { "zh-CN": label["zh-CN"].trim(), en: label.en.trim() };
}

function normalizeResult(engine, result) {
  const text = typeof result === "string" ? result : isObject(result) && typeof result.text === "string" ? result.text : null;
  if (text === null) throw translatorError("bad-result", `translation engine ${engine} must return { text } or a string`);
  return { text, engine };
}

function engineOf(method, params) {
  if (!isObject(params)) throw translatorError("bad-params", `translator/v1 ${method} needs an object with the ${method === "ask" ? "messages" : "text"}`);
  const { engine } = params;
  if (engine === undefined || engine === null) return {};
  const extra = isObject(engine) ? Object.keys(engine).filter((key) => !ENGINE_FIELDS.has(key)) : [];
  if (!isObject(engine) || extra.length) throw translatorError("bad-params", `translator/v1 ${method}: engine must be { engine, model }${extra.length ? `, not ${extra.join(", ")}` : ""}`);
  return { provider: engine.engine ?? null, model: engine.model ?? null };
}

const translated = (result) => ({ text: result?.text, engine: result?.engine });
const entryEngineId = (entry) => (typeof entry?.data?.engine === "string" && entry.data.engine ? entry.data.engine : entry.id);

function toEngineContribution(spec, _caller, handle) {
  if (!isObject(spec) || typeof spec.engine !== "string" || !ENGINE_ID.test(spec.engine)) {
    throw translatorError("bad-params", "a translation engine needs an id matching /^[a-z][a-z0-9._-]{0,62}$/");
  }
  const { engine } = spec;
  if (BUILTIN_ENGINES.has(engine) || handle.list().some((entry) => entryEngineId(entry) === engine)) {
    throw translatorError("conflict", `translation engine ${engine} is already registered`, { engine });
  }
  if (typeof spec.translate !== "function") {
    throw translatorError("bad-params", `translation engine ${engine} must provide a translate function`);
  }
  if (spec.rewrite !== undefined && typeof spec.rewrite !== "function") {
    throw translatorError("bad-params", `translation engine ${engine}: rewrite must be a function when given`);
  }
  const label = normalizeLabel(spec.label);
  const defaultModel = typeof spec.defaultModel === "string" && spec.defaultModel.trim() ? spec.defaultModel.trim() : undefined;
  const hasSecret = spec.hasSecret === undefined ? true : spec.hasSecret;
  const dynamicSecret = typeof hasSecret === "function";
  return {
    id: engine,
    data: {
      engine,
      ...(label ? { label } : {}),
      ...(defaultModel ? { defaultModel } : {}),
      hasSecret: dynamicSecret ? true : hasSecret !== false,
      dynamicSecret,
      supportsRewrite: Boolean(spec.rewrite),
    },
    handler: async (payload) => {
      if (payload?.op === "hasSecret") {
        return dynamicSecret ? Boolean(await hasSecret()) : hasSecret !== false;
      }
      if (payload?.op === "rewrite") {
        if (!spec.rewrite) {
          throw translatorError("unsupported", `translation engine ${engine} does not support rewrite`);
        }
        const text = typeof payload?.text === "string" ? payload.text.trim() : "";
        if (!text) throw translatorError("empty-text", "translator/v1 rewrite needs non-empty text", { reason: "translation.empty" });
        const model = typeof payload?.model === "string" && payload.model.trim() ? payload.model.trim() : defaultModel ?? null;
        const progress = (chunk) => {
          const piece = typeof chunk === "string" ? chunk : isObject(chunk) && typeof chunk.piece === "string" ? chunk.piece : null;
          if (piece !== null) payload?.onProgress?.({ piece });
        };
        const answer = await spec.rewrite({ text, task: payload?.task ?? "polish", prompt: payload?.prompt ?? null, model }, { progress });
        return normalizeResult(engine, answer);
      }
      const text = typeof payload?.text === "string" ? payload.text.trim() : "";
      if (!text) throw translatorError("empty-text", "translator/v1 translate needs non-empty text", { reason: "translation.empty" });
      const model = typeof payload?.model === "string" && payload.model.trim() ? payload.model.trim() : defaultModel ?? null;
      const answer = await spec.translate({ text, direction: payload?.direction ?? "auto", model });
      return normalizeResult(engine, answer);
    },
  };
}

export function apply(ctx) {
  const logger = ctx.logger("ai-services");
  let provider = null;
  const seam = defineBuiltinSeam(ctx, {
    point: "translator.engines/v1",
    legacySeam: "translator.engines",
    accessor: "translatorEngines",
    service: "translator/v1",
    onChange: () => provider?.emit("changed", {}),
    toContribution: toEngineContribution,
  });

  const findEngine = (id) => (typeof id === "string" ? seam.list().find((entry) => entryEngineId(entry) === id) ?? null : null);
  const call = (method, params, options) =>
    ctx.rust.call(`translator.${method}`, params, { timeoutMs: translatorV1.methods[method]?.timeoutMs, ...options }).catch((error) => {
      throw fromRust(error);
    });

  const purposeOf = (method, params) => {
    if (method === "translate") return "translate";
    const seesImages = method === "ask" && Array.isArray(params.messages) && params.messages.some((message) => Array.isArray(message?.images) && message.images.length > 0);
    return seesImages ? "vision" : "ask";
  };

  const resolveEngine = async (method, params) => {
    const engine = engineOf(method, params);
    const list = seam.list();
    if (engine.provider || list.length === 0) return engine;
    const saved = await call("defaultEngine", { purpose: purposeOf(method, params) }).catch(() => null);
    if (!saved?.provider || !list.some((entry) => entryEngineId(entry) === saved.provider)) return engine;
    return { provider: saved.provider, model: engine.model ?? saved.model ?? null };
  };

  provider = ctx.services.provide(translatorV1, {
    translate: async (params) => {
      const engine = await resolveEngine("translate", params);
      const custom = engine.provider ? findEngine(engine.provider) : null;
      if (custom) {
        if (!custom.invoke) throw translatorError("unsupported", `translation engine ${engine.provider} cannot be invoked`);
        const text = typeof params.text === "string" ? params.text.trim() : "";
        if (!text) throw translatorError("empty-text", "translator/v1 translate needs non-empty text", { reason: "translation.empty" });
        const model = engine.model ?? custom.data?.defaultModel ?? null;
        const requestedDirection = params.direction ?? "auto";
        const translatedText = await translateWithEngineDirection(text, requestedDirection, async (chunk, dir) => {
          const answer = await custom.invoke({ text: chunk, direction: dir, model });
          return normalizeResult(engine.provider, answer).text;
        });
        return { text: translatedText, engine: engine.provider };
      }
      return translated(await call("translate", { text: params.text, direction: params.direction ?? "auto", ...engine }));
    },
    rewrite: async (params, caller) => {
      const engine = await resolveEngine("rewrite", params);
      const custom = engine.provider ? findEngine(engine.provider) : null;
      if (custom) {
        if (custom.data?.supportsRewrite === false || !custom.invoke) {
          throw translatorError("unsupported", `translation engine ${engine.provider} does not support rewrite`);
        }
        const text = typeof params.text === "string" ? params.text.trim() : "";
        if (!text) throw translatorError("empty-text", "translator/v1 rewrite needs non-empty text", { reason: "translation.empty" });
        const model = engine.model ?? custom.data?.defaultModel ?? null;
        const answer = await custom.invoke({
          op: "rewrite",
          text,
          task: params.task,
          prompt: params.prompt ?? null,
          model,
          onProgress: (chunk) => {
            if (typeof chunk?.piece === "string") caller.progress({ piece: chunk.piece });
          },
        });
        return normalizeResult(engine.provider, answer);
      }
      const onProgress = (data) => {
        if (typeof data?.piece === "string") caller.progress({ piece: data.piece });
      };
      return translated(await call("rewrite", { text: params.text, task: params.task, prompt: params.prompt ?? null, ...engine }, { onProgress }));
    },
    engines: async () => {
      const [result, extra] = await Promise.all([
        call("engines", null),
        Promise.all(
          seam.list().map(async (entry) => {
            const engineId = entryEngineId(entry);
            const hasSecret = entry.data?.dynamicSecret === true && entry.invoke
              ? await entry.invoke({ op: "hasSecret" }).then(Boolean, (error) => {
                logger.warn(`translation engine ${engineId} could not check its key: ${error?.code ?? "failed"}`);
                return false;
              })
              : entry.data?.hasSecret !== false;
            return {
              engine: engineId,
              hasSecret,
              ...(entry.data?.label ? { label: entry.data.label } : {}),
              ...(entry.data?.defaultModel ? { defaultModel: entry.data.defaultModel } : {}),
            };
          }),
        ),
      ]);
      const builtins = Array.isArray(result?.engines)
        ? result.engines.map((entry) => ({ engine: entry?.engine, hasSecret: entry?.hasSecret === true }))
        : [];
      return { engines: [...builtins, ...extra] };
    },
  });

  ctx.services.provide(aiV1, {
    ask: async (params, caller) => {
      const engine = await resolveEngine("ask", params);
      if (engine.provider && findEngine(engine.provider)) {
        throw translatorError("unsupported", `translation engine ${engine.provider} does not support ask`);
      }
      const onProgress = (data) => {
        if (typeof data?.piece === "string") caller.progress({ piece: data.piece });
      };
      const messages = Array.isArray(params.messages) ? params.messages.map((message) => ({ role: message?.role, text: message?.text ?? "", images: message?.images ?? [] })) : params.messages;
      const result = await call("ask", { messages, system: params.system ?? null, ...engine }, { onProgress, timeoutMs: aiV1.methods.ask.timeoutMs });
      return { text: result?.text, engine: result?.engine, local: result?.local === true };
    },
    status: async (params) => {
      const engine = await resolveEngine("status", params ?? {});
      if (engine.provider && findEngine(engine.provider)) return { engine: engine.provider, ready: false, local: false, images: false };
      const result = await call("askStatus", { ...engine });
      return { engine: result?.engine, ready: result?.ready === true, local: result?.local === true, images: result?.images === true };
    },
  });

  provideMcpClientService(ctx);
}
