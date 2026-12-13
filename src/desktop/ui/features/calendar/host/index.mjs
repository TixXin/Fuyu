import { calendarV1 } from "@fuyu/plugin-services";
import { defineBuiltinSeam } from "../../../../../../packages/plugin-base/src/app/builtinSeam.mjs";
import {
  mergeCalendarEvents,
  mergeCalendarSources,
  normalizeCalendarEvent,
  normalizeCalendarProblem,
} from "./sources.mjs";

export const name = "calendar";

const PASSED = new Set(["bad-params", "timeout", "peer-gone"]);
const SOURCE_ID = /^[a-z][a-z0-9._-]{0,62}$/;

const isObject = (value) => typeof value === "object" && value !== null && !Array.isArray(value);
const number = (value) => (typeof value === "number" && Number.isFinite(value) ? value : 0);

function calendarError(code, message, data) {
  return Object.assign(new Error(message), { code, ...(data ? { data } : {}) });
}

export function fromRust(error) {
  const reason = typeof error?.code === "string" ? error.code : "failed";
  const code = PASSED.has(reason) ? reason : reason === "inactive" ? "peer-gone" : "failed";
  const data = { reason };
  if (isObject(error?.data?.args)) data.args = error.data.args;
  if (typeof error?.data?.detail === "string") data.detail = error.data.detail;
  return calendarError(code, String(error?.message ?? error), data);
}

export function serviceEvents(snapshot) {
  const read = isObject(snapshot) ? snapshot : {};
  const list = (value) => (Array.isArray(value) ? value.filter(isObject) : []);
  return {
    events: list(read.events).filter((event) => typeof event.uid === "string").map((event) => normalizeCalendarEvent(event)),
    problems: list(read.problems).map((problem) => normalizeCalendarProblem(problem)),
    fetchedAt: number(read.fetchedAt),
    fromMs: number(read.fromMs),
    toMs: number(read.toMs),
    sourceCount: number(read.sourceCount),
  };
}

export function serviceSources(list) {
  const read = Array.isArray(list?.sources) ? list.sources : Array.isArray(list) ? list : [];
  return {
    sources: read
      .filter((source) => isObject(source) && typeof source.id === "string")
      .map((source) => ({
        id: source.id,
        kind: source.kind === "caldav" || source.kind === "microsoftGraph" ? source.kind : "ics",
        name: String(source.name ?? ""),
        host: String(source.host ?? ""),
      })),
  };
}

export function refreshOf(params) {
  if (params === undefined || params === null) return false;
  if (!isObject(params) || Object.keys(params).some((key) => key !== "refresh") || (params.refresh !== undefined && typeof params.refresh !== "boolean")) {
    throw calendarError("bad-params", "calendar/v1 events takes { refresh?: boolean }");
  }
  return params.refresh === true;
}

const sourceIdOf = (entry) => (typeof entry?.data?.id === "string" && entry.data.id ? entry.data.id : entry.id);

function toCalendarContribution(spec, _caller, handle) {
  if (!isObject(spec) || typeof spec.id !== "string" || !SOURCE_ID.test(spec.id)) {
    throw calendarError("bad-params", "a calendar source needs an id matching /^[a-z][a-z0-9._-]{0,62}$/");
  }
  if (handle.list().some((entry) => sourceIdOf(entry) === spec.id)) {
    throw calendarError("conflict", `calendar source ${spec.id} is already registered`, { id: spec.id });
  }
  if (typeof spec.name !== "string" || !spec.name.trim()) {
    throw calendarError("bad-params", `calendar source ${spec.id} needs a non-empty name`);
  }
  if (typeof spec.events !== "function") {
    throw calendarError("bad-params", `calendar source ${spec.id} must provide an events function`);
  }
  const kind = typeof spec.kind === "string" && spec.kind.trim() ? spec.kind.trim() : "plugin";
  const host = typeof spec.host === "string" && spec.host.trim() ? spec.host.trim() : spec.id;
  return {
    id: spec.id,
    data: { id: spec.id, kind, name: spec.name.trim(), host },
    handler: (params) => spec.events(params),
  };
}

export function apply(ctx) {
  let provider = null;
  const seam = defineBuiltinSeam(ctx, {
    point: "calendar.sources/v1",
    legacySeam: "calendar.sources",
    accessor: "calendarSources",
    service: "calendar/v1",
    onChange: () => provider?.emit("changed", {}),
    toContribution: toCalendarContribution,
  });

  const registryView = {
    list() {
      return seam.list().map((entry) => {
        const id = sourceIdOf(entry);
        return {
          id,
          kind: typeof entry.data?.kind === "string" && entry.data.kind ? entry.data.kind : "plugin",
          name: typeof entry.data?.name === "string" && entry.data.name ? entry.data.name : id,
          host: typeof entry.data?.host === "string" && entry.data.host ? entry.data.host : id,
        };
      });
    },
    async collect({ refresh = false, fromMs = 0, toMs = 0 } = {}) {
      const entries = seam.list();
      if (!entries.length) return { events: [], problems: [], sourceCount: 0 };
      const events = [];
      const problems = [];
      await Promise.all(
        entries.map(async (entry) => {
          const id = sourceIdOf(entry);
          const nameValue = typeof entry.data?.name === "string" && entry.data.name ? entry.data.name : id;
          if (!entry.invoke) return;
          try {
            const answer = await entry.invoke({ refresh: refresh === true, fromMs, toMs });
            const rawEvents = Array.isArray(answer) ? answer : isObject(answer) && Array.isArray(answer.events) ? answer.events : [];
            for (const item of rawEvents) {
              if (isObject(item) && typeof item.uid === "string") {
                events.push(normalizeCalendarEvent(item, nameValue));
              }
            }
            if (isObject(answer) && Array.isArray(answer.problems)) {
              for (const problem of answer.problems) {
                if (isObject(problem)) problems.push(normalizeCalendarProblem(problem, id));
              }
            }
          } catch (error) {
            problems.push({
              sourceId: id,
              reason: typeof error?.code === "string" && error.code ? error.code : "failed",
              message: String(error?.message ?? error),
            });
          }
        }),
      );
      return { events, problems, sourceCount: entries.length };
    },
  };

  const call = (method, params) =>
    ctx.rust.call(`calendar.${method}`, params, { timeoutMs: calendarV1.methods[method].timeoutMs }).catch((error) => {
      throw fromRust(error);
    });

  provider = ctx.services.provide(calendarV1, {
    events: async (params) => {
      const refresh = refreshOf(params);
      const base = serviceEvents(await call("events", { refresh }));
      return mergeCalendarEvents(base, registryView, refresh);
    },
    sources: async () => {
      const base = serviceSources(await call("sources", null));
      return mergeCalendarSources(base, registryView);
    },
  });
}
