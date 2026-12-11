import { expectNotified } from "../testing/expect.mjs";
import { serviceError } from "../host/services.mjs";
import { defineService } from "../services.mjs";
import { ACTIVITY_PRESSED } from "./activities.mjs";

export const MESSAGES = defineService("messages/v1", {
  methods: { sources: true, notify: true, clear: true },
  events: { changed: true, arrived: true, action: true },
});

const FIELDS = ["name", "title", "body", "progress", "state", "icon", "buttons"];

class FakeActivities {
  constructor(now) {
    this.now = now;
    this.byPlugin = new Map();
  }

  of(plugin) {
    let map = this.byPlugin.get(plugin);
    if (!map) this.byPlugin.set(plugin, (map = new Map()));
    return map;
  }

  put(plugin, id, fields) {
    const map = this.of(plugin);
    const before = map.get(id);
    const activity = before ? { ...before } : { id, source: plugin, name: null, title: "", body: null, progress: null, state: "running", icon: null, buttons: [] };
    for (const key of FIELDS) {
      if (fields[key] !== undefined) activity[key] = fields[key] ?? (key === "buttons" ? [] : null);
    }
    activity.updatedAt = this.now();
    map.set(id, activity);
    return { activity: { ...activity }, created: !before };
  }

  answer(method, params) {
    const { plugin } = params;
    if (method === "pluginKernel.activityPut") return { value: this.put(plugin, params.id, params.activity ?? {}) };
    if (method === "pluginKernel.activityList") return { value: { activities: [...this.of(plugin).values()].map((item) => ({ ...item })) } };
    if (method === "pluginKernel.activityClear") {
      this.byPlugin.delete(plugin);
      return { value: { ok: true } };
    }
    if (method !== "pluginKernel.activityRemove") return undefined;
    const found = this.of(plugin).get(params.id);
    if (!found) throw serviceError("not-found", `no activity ${params.id}`);
    this.of(plugin).delete(params.id);
    return { value: { removed: true, state: found.state } };
  }
}

class FakeTrayCards {
  constructor() {
    this.cards = new Map();
  }

  answer(method, params) {
    if (method === "pluginKernel.trayCardSet") {
      const changed = JSON.stringify(this.cards.get(params.plugin)) !== JSON.stringify(params.card);
      this.cards.set(params.plugin, params.card);
      return { value: { changed } };
    }
    if (method !== "pluginKernel.trayCardClear") return undefined;
    return { value: { changed: this.cards.delete(params.plugin) } };
  }
}

function defaultMessages(now) {
  return {
    sources: () => ({ sources: [] }),
    notify: () => ({ shown: true, receivedAt: now() }),
    clear: () => ({ ok: true }),
  };
}

export const APP_TESTING = Object.freeze({
  create({ id, now, calls, deliver, idle }) {
    const activities = new FakeActivities(now);
    const trayCards = new FakeTrayCards();
    const notifications = () => calls.filter((call) => call.service === MESSAGES.name && call.method === "notify").map((call) => call.params);
    return {
      services: [[MESSAGES, defaultMessages(now)]],
      answer: (method, params) => activities.answer(method, params) ?? trayCards.answer(method, params),
      members: {
        get notifications() {
          return notifications();
        },
        expectNotified: (pattern = {}) => expectNotified(notifications(), pattern),
        trayCard: () => trayCards.cards.get(id) ?? null,
        activities: () => [...activities.of(id).values()].map((item) => ({ ...item })),
        async pressActivity(activity, button) {
          await deliver(ACTIVITY_PRESSED, { plugin: id, id: activity, button });
          await idle();
        },
      },
    };
  },
});
