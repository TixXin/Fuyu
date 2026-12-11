import type { ActionEntry, ActionRunResult } from "@fuyu/plugin-services";
import { text } from "./model.ts";
import { surfaceError, type BuiltinSurface } from "./surfaces.ts";

export const ACTIONS_OWNER = "builtin:actions";
export const ACTIONS_SURFACE = "actions";

export interface ActionsClient {
  list(): Promise<{ actions: ActionEntry[] }>;
  run(params: { id: string; surface: "island" }): Promise<ActionRunResult>;
}

type Localized = { "zh-CN"?: string; en?: string };

function titleOf(entry: ActionEntry): Localized {
  const title = entry.doc.title;
  if (typeof title === "string") return { "zh-CN": title, en: title };
  if (title && typeof title === "object") {
    const { "zh-CN": zh, en } = title as Localized;
    return { "zh-CN": typeof zh === "string" ? zh : en, en: typeof en === "string" ? en : zh };
  }
  return { "zh-CN": entry.id, en: entry.id };
}

const runnable = (entry: ActionEntry) => entry.available && entry.enabled && !entry.revoked && entry.missingSecrets.length === 0 && entry.summary.input === "none";

export function phoneActions(actions: ActionEntry[]) {
  return { actions: actions.filter(runnable).map((entry) => ({ id: entry.id, title: titleOf(entry), risk: entry.summary.risk })) };
}

export function phoneRun({ state, output, error }: ActionRunResult) {
  return { state, output: output === null ? null : output.slice(0, 2000), error: error ? { code: error.code, message: error.message.slice(0, 500) } : null };
}

export function actionsSurface(actions: ActionsClient): BuiltinSurface {
  return {
    plugin: ACTIONS_OWNER,
    surface: ACTIONS_SURFACE,
    title: { "zh-CN": "动作", en: "Actions" },
    card: null,
    events: [],
    methods: {
      list: { level: "read", run: async () => phoneActions((await actions.list()).actions) },
      run: {
        level: "control",
        bucket: "discrete",
        run: async (params) => {
          const id = text(params, "id", 128) as string;
          const entry = (await actions.list()).actions.find((item) => item.id === id);
          if (!entry || !runnable(entry)) throw surfaceError("NOT_FOUND", `no action ${id} the phone can run`);
          return phoneRun(await actions.run({ id, surface: "island" }));
        },
      },
    },
  };
}
