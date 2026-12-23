import assert from "node:assert/strict";
import test from "node:test";

Object.defineProperty(globalThis, "window", {
  configurable: true,
  value: { crypto: globalThis.crypto, setTimeout: globalThis.setTimeout },
});

const STORE = "../../../src/desktop/ui/features/todos/todoStore.ts";
const stores = await Promise.all(["a", "b"].map((name) => import(`${STORE}?window=${name}`)));
const same = (left, right) => JSON.stringify(left) === JSON.stringify(right);
const settle = () => new Promise((resolve) => setImmediate(resolve));

function randomFrom(seed) {
  let state = seed >>> 0;
  return (below) => {
    state = (state + 0x6d2b79f5) >>> 0;
    let mixed = Math.imul(state ^ (state >>> 15), state | 1);
    mixed ^= mixed + Math.imul(mixed ^ (mixed >>> 7), mixed | 61);
    return ((mixed ^ (mixed >>> 14)) >>> 0) % below;
  };
}

function openShared(random, todos, scheduled) {
  const file = { revision: 1, changed: {}, data: { date: "2026-12-23", todos, scheduled, archives: [], dailyNote: "", activeTodoId: null } };
  const channels = { a: { asks: [], answers: [], events: [] }, b: { asks: [], answers: [], events: [] } };
  let writes = 0;
  const save = (change, by) => {
    const fields = Object.keys(change).filter((key) => !same(change[key], file.data[key]));
    if (fields.length === 0) return;
    file.data = { ...file.data, ...change };
    file.revision += 1;
    for (const key of fields) if (!by || key === "todos" || key === "scheduled") file.changed[key] = file.revision;
    const { data, revision } = file;
    for (const [name, store] of [["a", stores[0]], ["b", stores[1]]]) {
      if (name !== by) channels[name].events.push(() => store.receiveTodoFileChange(data, revision, fields));
    }
  };
  ["a", "b"].forEach((name, at) => {
    stores[at].switchToTodoFile(file.data, 1, ({ baseRevision, fieldRevisions = {}, ...change }) => {
      writes += 1;
      return new Promise((resolve) => {
        channels[name].asks.push(() => {
          const refused = Object.keys(change).filter((key) => (file.changed[key] ?? 0) > Math.min(baseRevision, fieldRevisions[key] ?? baseRevision));
          save(Object.fromEntries(Object.entries(change).filter(([key]) => !refused.includes(key))), name);
          const answer = { revision: file.revision, conflicts: refused, data: refused.length > 0 ? file.data : null };
          channels[name].answers.push(() => resolve(answer));
        });
      });
    });
  });
  const queues = Object.values(channels).flatMap((channel) => Object.values(channel));
  return {
    file,
    save,
    writes: () => writes,
    async deliverOne() {
      const waiting = queues.filter((queue) => queue.length > 0);
      if (waiting.length === 0) return false;
      waiting[random(waiting.length)].shift()();
      await settle();
      return true;
    },
  };
}

function change(data, random, token) {
  const { todos, scheduled } = data;
  const pick = (list) => list[random(list.length)];
  const without = (list, item) => list.filter((entry) => entry.id !== item.id);
  const kind = random(6);
  if (kind <= 1 && todos.length > 0) {
    const item = pick(todos);
    return { todos: without(todos, item), scheduled: [...without(scheduled, item), { ...item, date: `2026-12-${24 + random(5)}` }] };
  }
  if (kind <= 2 && scheduled.length > 0) {
    const { date: _date, ...item } = pick(scheduled);
    return { todos: [...without(todos, item), item], scheduled: without(scheduled, item) };
  }
  if (kind === 3 && todos.length > 0) {
    const item = pick(todos);
    return { todos: todos.map((todo) => (todo.id === item.id ? { ...todo, note: [todo.note, token].filter(Boolean).join(" · ") } : todo)) };
  }
  if (kind === 4 && todos.length > 0) {
    const item = pick(todos);
    return { todos: todos.map((todo) => (todo.id === item.id ? { ...todo, completed: !todo.completed } : todo)) };
  }
  if (kind === 5) return { dailyNote: token };
  return { todos: [...todos, { id: token, title: token, completed: false, createdAt: 1 }] };
}

async function playRound(seed, steps) {
  const random = randomFrom(seed);
  const todo = (id) => ({ id, title: id, completed: false, createdAt: 1 });
  const { file, save, writes, deliverOne } = openShared(random, [todo("t1"), todo("t2")], [{ ...todo("s1"), date: "2026-12-24" }]);
  const ids = new Set(["t1", "t2", "s1"]);
  for (let step = 0; step < steps; step += 1) {
    const by = random(3);
    const next = change(by === 2 ? file.data : stores[by].todoFileData(), random, `n${step}`);
    for (const item of next.todos ?? []) ids.add(item.id);
    if (by === 2) save(next);
    else for (const key of ["todos", "scheduled", "dailyNote"]) if (next[key]) stores[by].queueTodoChange({ [key]: next[key] });
    await settle();
    for (let turns = random(4); turns > 0; turns -= 1) await deliverOne();
  }
  let turns = 0;
  while (await deliverOne()) assert.ok((turns += 1) < 500, `round ${seed} with ${steps} changes never stops saving`);
  const here = new Set([...file.data.todos, ...file.data.scheduled].map((item) => item.id));
  const lists = ({ todos, scheduled }) => ({ todos, scheduled });
  return {
    lost: [...ids].filter((id) => !here.has(id)),
    apart: stores.some((store) => !same(lists(store.todoFileData()), lists(file.data))),
    writes: writes(),
  };
}

for (const steps of [2, 3, 8]) {
  test(`${steps} quick changes from two windows and elsewhere never lose a todo nobody deleted, and all end up the same`, async () => {
    const bad = { lost: [], apart: [] };
    for (let seed = 1; seed <= 600; seed += 1) {
      const round = await playRound(seed * 100 + steps, steps);
      if (round.lost.length > 0) bad.lost.push(`${seed}: ${round.lost}`);
      if (round.apart) bad.apart.push(seed);
    }
    assert.deepEqual(bad, { lost: [], apart: [] });
  });
}
