import assert from "node:assert/strict";
import { test } from "node:test";
import { addressMoves, planConfig } from "../../../src/desktop/ui/utils/pluginConfigMerge.mjs";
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

const HOST_MOVES = {
  homeserver: ["matrix.a.example", "matrix.b.example"],
  webdav: ["dav.a.example/x", "dav.b.example/x"],
  workspace: ["a.slack.com", "b.slack.com"],
  mailserver: ["mx.a.example", "mx.b.example"],
  address: ["nas:8080", "nas2:8080"],
  store: ["nas:8080/dav", "nas2:8080/dav"],
  target: ["10.0.0.2", "10.0.0.3"],
  box: ["10.0.0.2:22", "10.0.0.3:22"],
  relayed: ["[fe80::1]:22", "[fe80::2]:22"],
  six: ["fe80::1", "fe80::2"],
  where: ["localhost", "nas.example"],
  brokers: ["a.example:9092,b.example:9092", "a.example:9092,c.example:9092"],
  exit: ["bob:pw@a.example:80", "bob:pw@b.example:80"],
  gateway: ["nas", "nas2"],
  peers: ["a.example, ", "b.example, "],
  country: ["cloud.rs", "other.rs"],
  shell: ["nas.sh", "other.sh"],
  accents: ["m\u00fcnchen.de", "k\u00f6ln.de"],
  kana: ["\u4f8b\u3048.jp", "\u4f8b.jp"],
  mixed: ["NAS.Local", "Other.Local"],
  spaced: ["mx.a.example 587", "mx.b.example 587"],
  comma: ["mx.a.example,587", "mx.b.example,587"],
  login: ["bob@a.example:22", "bob@b.example:22"],
  repo: ["git@a.example:me/x.git", "git@b.example:me/x.git"],
  several: ["a.example, nas", "b.example, nas"],
  panel: ["1panel:8080", "2panel:8080"],
  any: ["*.a.example", "*.b.example"],
  onlyBefore: ["dav.a.example", "somewhere"],
  bundle: ["com.a.example", "com.b.example"],
  template: ["{user}.a.example", "{user}.b.example"],
  api: ["v1", "v2"],
  domain: ["{one}", "{two}"],
};

test("beside a key, a value that reads like a host is an address whatever its field is called", () => {
  for (const [key, [from, to]] of Object.entries(HOST_MOVES)) {
    const shapes = [
      [{ [key]: from, token: "x" }, { [key]: to }, false],
      [{ net: { [key]: from }, password: "x" }, { net: { [key]: to } }, false],
      [{ [key]: from }, { [key]: to }, true],
    ];
    for (const [values, wanted, hasSecrets] of shapes) {
      const plan = planConfig(wanted, { values, hasSecrets });
      assert.deepEqual([plan.values, plan.held], [{}, Object.keys(wanted)], `${key} ${JSON.stringify(values)}`);
      assert.deepEqual(planConfig(wanted, { values, hasSecrets }, true).values, wanted, key);
    }
    const accounts = [{ name: "one", [key]: from, token: "x" }];
    assert.deepEqual(planConfig({ accounts: [{ name: "one", [key]: to }] }, { values: { accounts }, hasSecrets: false }).held, ["accounts"], key);
  }
});

test("ordinary text beside a key is not taken for a host", () => {
  const texts = ["1.2.3", "v1.2.3", "1.2.3-beta.1", "0.4", "a.txt", "main.go", "main.ts:42", "chime.caf", "photo.final.png", "index.html", "Node.js", "10:30", "10:30:00", "dd.MM.yyyy", "yyyy.MM.dd", "node:20", "postgres:16", "2026-12-22T10:30", "2026-12-22", "16:9", "St. Paul", "me@example.com", "gpt-3.5-turbo", "gpt-4.1", "llama3:8b", "zh-CN", "Asia/Shanghai", "owner/repo", "#ff00aa", "Hello, world", "好的。", "daily", "300.1.1.1", "1,234.50", "nas:99999"];
  for (const text of texts) {
    assert.deepEqual(planConfig({ label: text }, { values: { label: "before", token: "x" }, hasSecrets: true }), { values: { label: text }, held: [], kept: [] }, text);
  }
});

test("a login name that reads like a host does not count as the login's own address", () => {
  const values = { hosts: [A, B], logins: [{ user: "bob.smith", token: "x" }, { user: "al.jones", token: "y" }] };
  assert.deepEqual(planConfig({ hosts: [B, A] }, { values, hasSecrets: false }), { values: {}, held: [], kept: ["hosts"] });
});

test("an entry that takes another entry's address waits when its key is kept outside the list", () => {
  const accounts = [{ name: "work", url: A }, { name: "home", url: B }];
  for (const here of [{ values: { accounts }, hasSecrets: true }, { values: { accounts, workToken: "x", homeToken: "y" }, hasSecrets: false }]) {
    assert.deepEqual(planConfig({ accounts: [{ name: "work", url: B }, { name: "home", url: A }] }, here), { values: {}, held: ["accounts"], kept: [] });
    assert.deepEqual(planConfig({ accounts: [{ name: "work", url: B }, accounts[1]] }, here).held, ["accounts"]);
    assert.deepEqual(planConfig({ accounts: accounts.toReversed() }, here), { values: { accounts: accounts.toReversed() }, held: [], kept: [] });
  }
});

test("an entry with a key but no address stays whole when a named map comes without it", () => {
  const accounts = { work: { user: "bob", region: "eu", token: "T" } };
  assert.deepEqual(planConfig({ accounts: {} }, { values: { accounts }, hasSecrets: false }), { values: { accounts }, held: [], kept: ["accounts.work"] });
  const items = [{ name: "x", icon: "/Users/me/x.png", every: 1 }];
  assert.deepEqual(planConfig({ items: [{ name: "x", every: 2 }, { name: "y" }] }, { values: { items }, hasSecrets: false }).kept, ["items"]);
});

test("text that merely reads like a host never takes away a question about a real address", () => {
  for (const mine of [{ apiKey: "sk-abc123" }, { password: "summer.rain" }, { model: "deepseek.chat", token: "x" }, { format: "dd.MM.yyyy", token: "x" }, { webdav: "nas:8080", token: "x" }]) {
    const { apiKey: _key, password: _password, token: _token, ...open } = mine;
    const providers = [{ name: "endpoint", url: A }, { name: "key", ...mine }];
    const plan = planConfig({ providers: [{ name: "endpoint", url: B }, { name: "key", ...open }] }, { values: { providers }, hasSecrets: false });
    assert.deepEqual([plan.values, plan.held], [{}, ["providers"]], JSON.stringify(mine));
  }
});

test("adding an entry or changing its ordinary text does not ask when every entry has its own host", () => {
  const accounts = [{ name: "a", webdav: "nas:8080", token: "x" }, { name: "b", webdav: "nas2:8080", token: "y" }];
  const more = [{ name: "a", webdav: "nas:8080" }, { name: "b", webdav: "nas2:8080" }, { name: "c", webdav: "nas3:8080" }];
  assert.deepEqual(planConfig({ accounts: more }, { values: { accounts }, hasSecrets: false }).held, []);
  const unnamed = planConfig({ list: [{ url: A, theme: "github.light" }] }, { values: { list: [{ url: A, theme: "github.dark", token: "x" }] }, hasSecrets: false }, true);
  assert.deepEqual(unnamed, { values: { list: [{ url: A, theme: "github.light", token: "x" }] }, held: [], kept: [] });
});

test("the rows shown before an address changes carry both real values and never a key", () => {
  const moves = (before, after) => addressMoves(before, after, true).map(({ current, value }) => [current, value]);
  assert.deepEqual(moves({ webdav: "dav.a.example" }, { webdav: "somewhere" }), [["dav.a.example", "somewhere"]]);
  assert.deepEqual(moves({ webdav: "somewhere" }, { webdav: "dav.a.example" }), [["somewhere", "dav.a.example"]]);
  assert.deepEqual(moves({ list: [{ name: "w", webdav: "dav.a.example" }] }, { list: [{ name: "w", webdav: "somewhere" }] }), [["dav.a.example", "somewhere"]]);
  const twins = [{ webdav: A }, { name: "l", url: B }, { name: "l", webdav: "other" }];
  assert.deepEqual(moves({ list: twins }, { list: [twins[0], twins[1], { name: "l", webdav: A }] }), [["other", A]]);
  for (const secret of [{ apiKey: "sk-abc123" }, { password: "summer.rain" }, { webhook: "https://hooks.example/x" }]) {
    const rows = moves({ one: { url: A, ...secret }, list: [{ url: A, ...secret }] }, { one: { url: B, ...secret }, list: [{ url: B }] });
    assert.equal(JSON.stringify(rows).includes(Object.values(secret)[0]), false);
    assert.equal(rows.some(([, value]) => value === B), true);
  }
});

test("an address filled in for the first time waits, however it is written", () => {
  const spellings = ["dav.b.example", "dav.b.example/x;v=1", "dav.b.example/x?a=1,2", "b.CoM", "b.CoM:443", "https:b.example", "https:/b.example", "{r}.b.example", "${r}.b.example", "b\u3002example", "3232235777", "0300.0250.1.1", "com.b.example", "nas:8080", "b.example (home)"];
  for (const webdav of spellings) {
    for (const before of ["", "plain"]) {
      for (const here of [{ values: { webdav: before, token: "x" }, hasSecrets: false }, { values: { webdav: before }, hasSecrets: true }]) {
        assert.deepEqual(planConfig({ webdav }, here), { values: {}, held: ["webdav"], kept: [] }, `${webdav} after "${before}"`);
      }
    }
  }
  for (const key of ["gateway", "address", "domain", "api"]) {
    assert.deepEqual(planConfig({ [key]: "anything at all" }, { values: { [key]: "", token: "x" }, hasSecrets: false }).held, [key]);
  }
});

test("a host used as a field name is an address", () => {
  const held = (values, wanted, hasSecrets = false) => planConfig(wanted, { values, hasSecrets }).held;
  assert.deepEqual(held({ servers: { "a.example": { on: true } }, token: "x" }, { servers: { "b.example": { on: true } } }), ["servers"]);
  assert.deepEqual(held({ servers: { "a.example": { on: true } } }, { servers: { "b.example": { on: true } } }, true), ["servers"]);
  assert.deepEqual(held({ hosts: { "a.example": "main" }, token: "x" }, { hosts: { "b.example": "main" } }), ["hosts"]);
  assert.deepEqual(held({ servers: { "a.example": { on: true } }, token: "x" }, { servers: { "a.example": { on: false } } }), []);
  assert.deepEqual(held({ servers: { "a.example": { token: "x" } } }, { servers: { "a.example": {}, "b.example": { on: true } } }), [], "its key stays under its own host");
  assert.deepEqual(addressMoves({ servers: { "a.example": {} } }, { servers: { "b.example": {} } }, true).map(({ current, value }) => [current, value]), [[null, "b.example"], ["a.example", ""]]);
});

test("a very long value waits instead of being read, and is shown shortened", () => {
  for (const text of [`${"a".repeat(15000)}=`, "word ".repeat(200000), `${"a.".repeat(100000)}=`]) {
    const start = performance.now();
    assert.deepEqual(planConfig({ icon: text }, { values: { icon: "q", token: "x" }, hasSecrets: false }).held, ["icon"]);
    assert.ok(performance.now() - start < 2000, "a long value is not read through");
    assert.ok(addressMoves({ icon: "q" }, { icon: text }, true)[0].value.length < 200);
  }
});
