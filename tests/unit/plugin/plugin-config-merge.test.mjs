import assert from "node:assert/strict";
import { test } from "node:test";
import { planConfig } from "../../../src/desktop/ui/utils/pluginConfigMerge.mjs";
import { scrubConfig } from "../../../src/desktop/ui/lib/plugin-roster/roster.ts";

const A = "https://a.example";
const B = "https://b.example";
const C = "https://c.example";
const NEW = "https://new.example";

const permutations = (items) => (items.length < 2 ? [items] : items.flatMap((item, at) => permutations(items.toSpliced(at, 1)).map((rest) => [item, ...rest])));
const choices = (count, options) => (count === 0 ? [[]] : choices(count - 1, options).flatMap((rest) => options.map((option) => [...rest, option])));

const EDITS = {
  same: (item) => item,
  remove: () => null,
  edit: (item) => ({ ...item, every: 99 }),
  address: (item) => ({ ...item, url: NEW }),
  neighbourAddress: (item, next) => ({ ...item, url: next.url }),
  rename: (item) => ({ ...item, name: "renamed" }),
  neighbourName: (item, next) => ({ ...item, name: next.name }),
};
const ADDED = { name: "added", url: "https://added.example", every: 1 };

const LISTS = {
  named: [{ name: "one", url: A, token: "x", every: 1 }, { name: "two", url: B, token: "y", every: 2 }, { name: "three", url: C, token: "z", every: 3 }],
  unnamed: [{ url: A, token: "x", every: 1 }, { url: B, token: "y", every: 2 }, { url: C, token: "z", every: 3 }],
  sameName: [{ name: "admin", url: A, token: "x", every: 1 }, { name: "admin", url: B, token: "y", every: 2 }, { name: "two", url: C, token: "z", every: 3 }],
  sameAddress: [{ name: "one", url: A, token: "x", every: 1 }, { name: "two", url: A, token: "y", every: 2 }, { name: "three", url: C, token: "z", every: 3 }],
  noAddress: [{ name: "one", token: "x", every: 1 }, { name: "two", token: "y", every: 2 }, { name: "three", url: C, token: "z", every: 3 }],
  someKeys: [{ name: "one", url: A, token: "x", every: 1 }, { name: "two", url: B, every: 2 }, { url: C, token: "z", every: 3 }],
};

const sent = (value) => JSON.parse(JSON.stringify(scrubConfig(value)));

function* changedLists(list) {
  const bare = list.map((item) => sent(item));
  const names = Object.keys(EDITS).filter((name) => list.length < 3 || name !== "edit");
  for (const edits of choices(list.length, names)) {
    const changed = bare.map((item, at) => EDITS[edits[at]](item, bare[(at + 1) % bare.length])).filter(Boolean);
    for (const order of permutations(changed)) {
      for (const next of [order, [ADDED, ...order]]) yield { edits, next: sent({ next }).next };
    }
  }
}

const flat = (accounts) => ({ accounts });
const nested = (accounts) => ({ sync: { accounts, every: 5 } });

function keyProblem(mine, after, mayMove) {
  for (const item of mine) {
    if (!item.token) continue;
    const found = after.filter((other) => other.token === item.token);
    if (found.length !== 1) return `${item.token} should still be here once`;
    if (item.name && found[0].name && found[0].name !== item.name) return `${item.token} should stay with its entry`;
    if (!mayMove && found[0].url !== item.url) return `${item.token} should stay beside its address`;
  }
  return after.filter((item) => item.token).length === mine.filter((item) => item.token).length ? null : "no key should appear from nowhere";
}

for (const [label, full] of Object.entries(LISTS)) {
  test(`every reorder, addition, removal, move and rename of a list keeps each key beside its own address: ${label}`, () => {
    let applied = 0;
    for (const mine of [full.slice(0, 2), full]) {
      for (const { edits, next } of changedLists(mine)) {
        for (const wrap of mine.length < 3 ? [flat, nested] : [flat]) {
          const read = (config) => config.accounts ?? config.sync.accounts;
          const current = wrap(mine);
          for (const mayMove of [false, true]) {
            const { values, held, kept } = planConfig(wrap(next), { values: current, hasSecrets: false }, mayMove);
            const after = read({ ...current, ...values });
            const taken = JSON.stringify(sent({ after }).after) === JSON.stringify(next);
            const problem =
              keyProblem(mine, after, mayMove) ??
              (taken !== (held.length + kept.length === 0) ? "exactly the lists that were not taken over should be reported" : null) ??
              (mayMove && held.length > 0 ? "nothing should wait once the user agreed" : null);
            if (problem) assert.fail(`${problem}: ${JSON.stringify({ edits, next, after, held, kept })}`);
            if (taken && next.length > 0) applied += 1;
          }
        }
      }
    }
    assert.ok(applied > 0);
  });
}

test("an address outside the list counts for the keys inside it, in every combination", () => {
  const places = [A, B, ""];
  const current = { server: A, backup: { host: "b.example", port: 1 }, accounts: [{ name: "one", token: "x" }, { name: "two", token: "y" }], work: { url: B, token: "w" }, home: { url: C, token: "h" } };
  for (const server of places) {
    for (const port of [1, 2]) {
      for (const [work, home] of [[B, C], [C, B], [B, B], ["", C]]) {
        for (const names of [["one", "two"], ["two", "one"], ["one"]]) {
          const wanted = { server, backup: { host: "b.example", port }, accounts: names.map((name) => ({ name })), work: { url: work }, home: { url: home } };
          const { values, held } = planConfig(wanted, { values: current, hasSecrets: false });
          const after = { ...current, ...values };
          assert.deepEqual([after.server, after.backup, after.work, after.home], [current.server, current.backup, current.work, current.home]);
          assert.deepEqual(after.accounts.map((item) => item.token).sort(), ["x", "y"]);
          const moved = [server !== A && "server", port !== 1 && "backup", work !== B && "work", home !== C && "home"].filter(Boolean).sort();
          assert.deepEqual(held.toSorted(), moved);
        }
      }
    }
  }
});

test("reordering a list keeps each key beside its address without asking", () => {
  const values = { accounts: [{ url: A, token: "x" }, { url: B, token: "y" }] };
  assert.deepEqual(planConfig({ accounts: [{ url: B }, { url: A }] }, { values, hasSecrets: false }), {
    values: { accounts: [{ url: B, token: "y" }, { url: A, token: "x" }] },
    held: [],
    kept: [],
  });
});

test("keys and addresses in two lists that go by position stay together or stay as they are", () => {
  const logins = [{ user: "a", token: "x" }, { user: "b", token: "y" }];
  const current = { servers: [A, B], logins };
  const bare = [{ user: "a" }, { user: "b" }, { user: "c" }];
  const partner = { x: A, y: B };
  for (const servers of [[A, B], [B, A], [A], [B], [A, NEW], [NEW, B], [NEW, A, B], [A, B, NEW], [B, NEW], []]) {
    for (const order of [[0, 1], [1, 0], [2, 0, 1], [0, 1, 2], [0], [1], [1, 2, 0]]) {
      const wanted = { servers, logins: order.map((at) => bare[at]) };
      for (const mayMove of [false, true]) {
        const { values, held, kept } = planConfig(wanted, { values: current, hasSecrets: false }, mayMove);
        const after = { ...current, ...values };
        const note = JSON.stringify({ wanted, after, held, kept, mayMove });
        for (const [token, address] of Object.entries(partner)) {
          const at = after.logins.findIndex((item) => item.token === token);
          assert.ok(at >= 0, note);
          assert.ok(after.servers[at] === address || (mayMove && after.servers[at] === NEW), note);
        }
        const taken = JSON.stringify(sent(after)) === JSON.stringify(sent(wanted));
        assert.equal(taken, held.length + kept.length === 0, note);
      }
    }
  }
  assert.deepEqual(planConfig({ urls: [B, A] }, { values: { urls: [A, B], tokens: ["x", "y"] }, hasSecrets: false }), { values: {}, held: [], kept: ["urls"] });
});

test("a port alone does not give an entry an address of its own", () => {
  const values = { hosts: ["a.example", "b.example"], logins: [{ user: "a", port: 22, token: "x" }, { user: "b", port: 22, token: "y" }] };
  const logins = [{ user: "b", port: 22 }, { user: "a", port: 22 }];
  assert.deepEqual(planConfig({ hosts: values.hosts.toReversed() }, { values, hasSecrets: false }), { values: {}, held: [], kept: ["hosts"] });
  assert.deepEqual(planConfig({ logins }, { values, hasSecrets: false }), { values: {}, held: [], kept: ["logins"] });
  const both = { hosts: values.hosts.toReversed(), logins: values.logins.toReversed() };
  assert.deepEqual(planConfig({ hosts: both.hosts, logins }, { values, hasSecrets: false }), { values: both, held: [], kept: [] }, "lists that move together still match");
});

test("lists of different lengths do not go by position, and a changed part of an entry is a new address", () => {
  const accounts = [{ name: "one", token: "x" }, { name: "two", token: "y" }];
  const here = (more) => ({ values: { accounts, ...more }, hasSecrets: false });
  const turned = [{ name: "two" }, { name: "one" }];
  assert.deepEqual(planConfig({ feeds: [A, B] }, here({ feeds: [A, B, C] })), { values: { feeds: [A, B] }, held: [], kept: [] });
  assert.deepEqual(planConfig({ accounts: turned }, here({ servers: [A] })), { values: { accounts: accounts.toReversed() }, held: [], kept: [] });
  assert.deepEqual(planConfig({ accounts: [{ name: "one", url: NEW }, { name: "two" }] }, here({ servers: [A] })), { values: {}, held: ["accounts"], kept: [] });
  const servers = [{ host: "a.example", port: 80 }, { host: "b.example", port: 443 }];
  assert.deepEqual(planConfig({ servers: [{ host: "a.example", port: 443 }, servers[1]] }, here({ servers })), { values: {}, held: ["servers"], kept: [] });
});

test("a list elsewhere can change while every key has an address of its own", () => {
  const values = { feeds: [A, B], accounts: [{ url: C, token: "x" }] };
  assert.deepEqual(planConfig({ feeds: [A] }, { values, hasSecrets: false }), { values: { feeds: [A] }, held: [], kept: [] });
  assert.deepEqual(planConfig({ feeds: [B, A] }, { values, hasSecrets: false }), { values: { feeds: [B, A] }, held: [], kept: [] });
});

test("with keys in the credential store, an entry that takes over another entry's address waits, in every combination", () => {
  const values = { accounts: [{ name: "one", url: A }, { name: "two", url: B }, { name: "three" }] };
  const before = { one: A, two: B, three: undefined };
  let applied = 0;
  for (const names of [["one", "two", "three"], ["two", "one"], ["one"], ["one", "four"], ["three", "one", "two"]]) {
    for (const urls of choices(names.length, [A, B, undefined])) {
      const accounts = names.map((name, at) => (urls[at] ? { name, url: urls[at] } : { name }));
      const { held } = planConfig({ accounts }, { values, hasSecrets: true });
      const moved = accounts.some((item) => Object.hasOwn(before, item.name) && item.url !== before[item.name]);
      if (moved) assert.deepEqual(held, ["accounts"], JSON.stringify(accounts));
      else if (accounts.some((item) => item.url)) {
        assert.deepEqual(held, [], JSON.stringify(accounts));
        applied += 1;
      }
    }
  }
  assert.ok(applied > 5);
  for (const two of [{ url: B }, { title: "Two", url: B }]) {
    for (const one of [{ name: "one", url: A }, { name: "one" }]) {
      assert.deepEqual(planConfig({ accounts: [{ name: "one", url: B }, two] }, { values: { accounts: [one, two] }, hasSecrets: true }).held, ["accounts"]);
    }
  }
  assert.deepEqual(planConfig({ accounts: [{ name: "uno", url: A }, { name: "two", url: B }] }, { values, hasSecrets: true }).held, [], "a new name has no stored key");
});

test("an entry with a key in a named map stays whole when the other device dropped it", () => {
  const work = { name: "Work", region: "eu", url: A, token: "x" };
  for (const mayMove of [false, true]) {
    assert.deepEqual(planConfig({ accounts: { home: { url: B } } }, { values: { accounts: { work } }, hasSecrets: false }, mayMove).values.accounts?.work ?? work, work);
    assert.deepEqual(planConfig({ accounts: {} }, { values: { accounts: { work } }, hasSecrets: false }, mayMove), { values: { accounts: { work } }, held: [], kept: ["accounts.work"] });
  }
});

test("a list that stays because it has a path of this computer is reported", () => {
  const accounts = [{ name: "one", url: A, keyFile: "/Users/me/key" }, { name: "two", url: B, every: 1 }];
  const wanted = [{ name: "one", url: A }, { name: "two", url: B, every: 2 }];
  assert.deepEqual(planConfig({ accounts, sync: { accounts } }, { values: { accounts, sync: { accounts } } }), { values: {}, held: [], kept: [] });
  assert.deepEqual(planConfig({ accounts: wanted }, { values: { accounts } }).kept, ["accounts"]);
  assert.deepEqual(planConfig({ sync: { accounts: wanted } }, { values: { sync: { accounts } } }), { values: { sync: { accounts } }, held: [], kept: ["sync.accounts"] });
});

test("only the fields a plugin's form has are planned, and a stored value the form no longer accepts is left alone", () => {
  const schema = { properties: { server: {}, accounts: {} } };
  assert.deepEqual(planConfig({ server: A, mirror: B }, { values: {}, schema }), { values: {}, held: ["server"], kept: [] });
  assert.deepEqual(planConfig({ accounts: [{ name: "one" }] }, { values: {}, schema, ignoredKeys: ["accounts"] }), { values: {}, held: [], kept: ["accounts"] });
  assert.deepEqual(planConfig({ accounts: [] }, { values: { accounts: [] }, schema, ignoredKeys: ["accounts"] }), { values: {}, held: [], kept: [] });
});

test("only the fields whose address changed wait when two entries share a key", () => {
  const accounts = [{ name: "one", url: A, token: "x" }, { name: "one", url: B, token: "x" }];
  assert.deepEqual(planConfig({ server: NEW, accounts: accounts.map(({ name, url }) => ({ name, url })) }, { values: { server: C, accounts }, hasSecrets: false }).held, ["server"]);
});

test("a host and a port recombined between entries are a new address for a key outside the list", () => {
  const servers = [{ host: "a.example", port: 1 }, { host: "b.example", port: 2 }];
  const mixed = [{ host: "a.example", port: 2 }, { host: "b.example", port: 1 }];
  for (const here of [{ values: { servers }, hasSecrets: true }, { values: { servers, token: "x" }, hasSecrets: false }]) {
    assert.deepEqual(planConfig({ servers: mixed }, here).held, ["servers"]);
    assert.deepEqual(planConfig({ servers: servers.toReversed() }, here), { values: { servers: servers.toReversed() }, held: [], kept: [] });
  }
});

test("address fields that never travel do not make an unchanged address look cleared", () => {
  const oauth = { authUrl: A, tokenUrl: B, scope: "read" };
  assert.deepEqual(planConfig({ oauth: { authUrl: A, scope: "write" } }, { values: { oauth } }), { values: { oauth: { ...oauth, scope: "write" } }, held: [], kept: [] });
  const card = { url: A, webhookUrl: B, coverUrl: "file:///tmp/a.png", every: 1 };
  assert.deepEqual(planConfig({ card: { url: A, every: 2 } }, { values: { card } }), { values: { card: { ...card, every: 2 } }, held: [], kept: [] });
});

test("a list with keys that the other device emptied, dropped or cannot be told apart stays and is reported", () => {
  const accounts = [{ user: "admin", token: "x" }, { user: "admin", token: "y" }];
  const here = { values: { sync: { accounts, every: 5 } }, hasSecrets: false };
  for (const sync of [{ accounts: [], every: 9 }, { accounts: null, every: 9 }, { every: 9 }, { accounts: [{ user: "admin" }], every: 9 }]) {
    for (const mayMove of [false, true]) {
      assert.deepEqual(planConfig({ sync }, here, mayMove), { values: { sync: { accounts, every: 9 } }, held: [], kept: ["sync.accounts"] });
    }
  }
  assert.deepEqual(planConfig({ sync: { accounts: [{ user: "admin" }, { user: "admin" }], every: 5 } }, here), { values: here.values, held: [], kept: [] });
});
