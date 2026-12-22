import { readsLikeHost } from "./hostValue.mjs";
import { addressEntries, declaredLocalKeys, holdsLocal, isBlank, isLocal, isPlainObject, looksSecret, openEntries, takeLocal } from "./pluginConfigKeys.mjs";
import { weakened } from "./secureSwitch.mjs";

const IDENTITY_KEYS = ["id", "name", "key", "label", "title", "account", "user", "username", "alias"];
const MAX_SHOWN = 160;

function canonical(value) {
  if (Array.isArray(value)) return `[${value.map(canonical).join(",")}]`;
  if (!isPlainObject(value)) return JSON.stringify(value) ?? "null";
  const keys = Object.keys(value).filter((key) => value[key] !== undefined).sort();
  return `{${keys.map((key) => `${JSON.stringify(key)}:${canonical(value[key])}`).join(",")}}`;
}

const same = (a, b) => canonical(a) === canonical(b);

function withoutSecrets(value) {
  if (Array.isArray(value)) return value.map(withoutSecrets);
  if (!isPlainObject(value)) return value;
  return Object.fromEntries(Object.entries(value).filter(([key]) => !looksSecret(key)).map(([key, inner]) => [key, withoutSecrets(inner)]));
}

function shared(value) {
  return takeLocal({ value: withoutSecrets(value) }).kept.value;
}

function sameAsShared(wanted, current) {
  const mine = shared(current);
  return (isBlank(wanted) && isBlank(mine)) || same(wanted, mine);
}

const addressesIn = (value, name = "", loose = false) => addressEntries({ [name]: value }, loose);
const places = (entries) => canonical(entries.map((entry) => `${entry.at}=${entry.value}`).sort());

function placesIn(value, name, loose) {
  const entries = addressesIn(value, name, loose);
  return entries.length > 0 ? places(entries) : "";
}

function holdsSecret(value) {
  if (Array.isArray(value)) return value.some(holdsSecret);
  return isPlainObject(value) && Object.entries(value).some(([key, inner]) => (looksSecret(key) && !isBlank(inner)) || holdsSecret(inner));
}

const hasLocalList = (value) => Array.isArray(value) && holdsLocal(value);

function hasKeepable(value) {
  return holdsSecret(value) || holdsLocal(value) || (isPlainObject(value) && takeLocal(value).local.length > 0);
}

function identityOf(item) {
  return isPlainObject(item) ? Object.fromEntries(IDENTITY_KEYS.filter((key) => !isBlank(item[key])).map((key) => [key, item[key]])) : {};
}

const sharedNames = (a, b) => Object.keys(a).filter((key) => Object.hasOwn(b, key));
const agrees = (a, b) => sharedNames(a, b).every((key) => same(a[key], b[key]));

function describe(item) {
  const mine = shared(item);
  const addresses = addressesIn(mine);
  return { identity: identityOf(mine), addresses: places(addresses), hasAddress: addresses.length > 0 };
}

function sameNamed(a, b) {
  return sharedNames(a.identity, b.identity).length > 0 && agrees(a.identity, b.identity);
}

function sameEntry(a, b) {
  return a.addresses === b.addresses && agrees(a.identity, b.identity) && (a.hasAddress || sameNamed(a, b));
}

function isSameItem(a, b) {
  const [mine, theirs] = [describe(a), describe(b)];
  return sameNamed(mine, theirs) || (mine.hasAddress && mine.addresses === theirs.addresses);
}

function onlyMatch(matches, theirs, mine, at) {
  const found = theirs.flatMap((item, index) => (matches(item, mine[at]) ? [index] : []));
  return found.length === 1 && mine.filter((item) => matches(theirs[found[0]], item)).length === 1 ? found[0] : -1;
}

function pairEntries(wanted, current) {
  const theirs = wanted.map(describe);
  const mine = current.map(describe);
  const pairs = new Map();
  for (const [at, item] of current.entries()) {
    if (!holdsSecret(item)) continue;
    const exact = onlyMatch(sameEntry, theirs, mine, at);
    const found = exact >= 0 ? exact : onlyMatch(sameNamed, theirs, mine, at);
    if (found < 0 || pairs.has(found)) return null;
    pairs.set(found, item);
  }
  return pairs;
}

function mergeList(wanted, current, path, kept) {
  if (!holdsLocal(current) && !holdsSecret(current)) return wanted;
  const pairs = Array.isArray(wanted) && !holdsLocal(current) ? pairEntries(wanted, current) : null;
  if (!pairs) {
    kept.add(path);
    return current;
  }
  return wanted.map((item, at) => (pairs.has(at) ? merge(item, pairs.get(at), path, kept) : item));
}

function leftOver(value, path, kept) {
  if (hasLocalList(value)) return value;
  if (holdsSecret(value)) {
    if (!isBlank(shared(value))) kept.add(path);
    return value;
  }
  if (!isPlainObject(value)) return undefined;
  const next = {};
  for (const [key, inner] of Object.entries(value)) {
    const mine = !isBlank(inner) && (looksSecret(key) || isLocal(key, inner)) ? inner : leftOver(inner, `${path}.${key}`, kept);
    if (mine !== undefined) next[key] = mine;
  }
  return Object.keys(next).length > 0 ? next : undefined;
}

const staysHere = (key, mine) => !isBlank(mine) && isLocal(key, mine) && !hasLocalList(mine);

function merge(wanted, current, path, kept) {
  if (typeof current !== "object" || current === null) return wanted;
  if (sameAsShared(wanted, current)) return current;
  if (Array.isArray(current)) return mergeList(wanted, current, path, kept);
  if (!isPlainObject(wanted)) {
    if (!hasKeepable(current)) return wanted;
    kept.add(path);
    return current;
  }
  const next = {};
  for (const [key, value] of Object.entries(wanted)) {
    const mine = current[key];
    if (looksSecret(key)) {
      if (!isBlank(mine)) next[key] = mine;
    } else {
      next[key] = staysHere(key, mine) ? mine : merge(value, mine, `${path}.${key}`, kept);
    }
  }
  for (const [key, value] of Object.entries(current)) {
    if (Object.hasOwn(next, key)) continue;
    const mine = !isBlank(value) && (looksSecret(key) || isLocal(key, value)) ? value : leftOver(value, `${path}.${key}`, kept);
    if (mine !== undefined) next[key] = mine;
  }
  return next;
}

const keyUnit = (path, field, key) => (readsLikeHost(key) ? [{ path: `${path}:`, field, identity: {}, value: key }] : []);

function unitsOf({ path, name, value, field, loose }) {
  if (Array.isArray(value)) return value.map((item) => ({ path, field, identity: identityOf(withoutSecrets(item)), value: placesIn(item, name, loose) }));
  if (isPlainObject(value)) return Object.entries(value).filter(([key]) => !looksSecret(key)).flatMap(([key, inner]) => [...(loose ? keyUnit(path, field, key) : []), ...unitsOf({ path: `${path}.${key}`, name: key, value: inner, field, loose })]);
  const found = placesIn(value, name, loose);
  return found === "" ? [] : [{ path, field, identity: {}, value: found }];
}

function listsIn({ path, name, value, field, loose }) {
  if (Array.isArray(value)) return [{ path, field, items: value.map((item) => placesIn(item, name, loose)) }];
  return isPlainObject(value) ? Object.entries(value).flatMap(([key, inner]) => listsIn({ path: `${path}.${key}`, name: key, value: inner, field, loose })) : [];
}

const hasOwnAddress = (item, name, loose) => addressesIn(item, name, loose).some((entry) => !/^\d+$/.test(entry.value));

function secretsIn(config, loose = false) {
  const found = [];
  const walk = (value, { path, name, field, around, owners, levels }) => {
    if (Array.isArray(value)) {
      for (const [at, item] of value.entries()) {
        if (!holdsSecret(item)) continue;
        const own = hasOwnAddress(item, name, false);
        const others = own ? [] : value.filter((_, other) => other !== at).map((other) => ({ path: `${path}[]`, name, value: other, field, ordered: false, loose: loose && !hasOwnAddress(item, name, true) }));
        const outer = own ? around.map((entry) => ({ ...entry, ordered: false })) : around;
        walk(item, { path, name, field, around: [...outer, ...others], owners: [...owners, identityOf(withoutSecrets(item))], levels: own ? [] : [...levels, { path, at, size: value.length }] });
      }
      return;
    }
    for (const [key, inner] of Object.entries(value)) {
      const secret = looksSecret(key) && !isBlank(inner);
      if (!secret && !holdsSecret(inner)) continue;
      const placeOf = (other) => ({ path: field === null ? other : `${path}.${other}`, name: other, field: field ?? other });
      const beside = Object.entries(value).filter(([other]) => other !== key).map(([other, next]) => ({ ...placeOf(other), value: next, ordered: true, loose }));
      const here = { ...placeOf(key), around: [...around, ...beside], owners, levels };
      if (!secret) {
        walk(inner, here);
        continue;
      }
      const own = Array.isArray(inner) ? inner.map((_, at) => ({ path: `${here.path}[${at}]`, at, size: inner.length })) : [];
      const lists = here.around.filter((entry) => entry.ordered).flatMap(listsIn);
      found.push({ ...here, value: canonical(inner), units: [...here.around.flatMap(unitsOf), ...(loose ? beside.flatMap((entry) => keyUnit(path, entry.field, entry.name)) : [])], lists, levels: [...levels, ...own] });
    }
  };
  walk(config, { path: "", name: "", field: null, around: [], owners: [], levels: [] });
  return found;
}

const sameSecret = (a, b) => a.path === b.path && a.value === b.value && a.owners.length === b.owners.length && a.owners.every((owner, at) => agrees(owner, b.owners[at]));

function isNewAddress(unit, before) {
  const nearby = before.filter((other) => other.path === unit.path);
  const named = nearby.filter((other) => sameNamed(other, unit));
  if (named.length > 0) return !named.some((other) => other.value === unit.value);
  return unit.value !== "" && !nearby.some((other) => other.value === unit.value);
}

function newAddresses(next, here) {
  const left = new Set(next.filter((unit) => unit.value !== "").map((unit) => unit.path));
  return [...next.filter((unit) => isNewAddress(unit, here)), ...here.filter((unit) => unit.value !== "" && !left.has(unit.path))].map((unit) => unit.field);
}

function misplaced(next, here) {
  const fields = here.lists.flatMap((list) => {
    const moved = here.levels.some((level) => {
      const now = next.levels.find((other) => other.path === level.path);
      if (level.size < 2 || level.size !== list.items.length || list.items[level.at] === "" || !now) return false;
      const partner = next.lists.find((other) => other.path === list.path)?.items[now.at] ?? "";
      return partner !== list.items[level.at] && (partner === "" || list.items.includes(partner));
    });
    return moved ? [list.field] : [];
  });
  return fields.length > 0 ? [next.field, ...fields] : [];
}

function leastChange(next, before, compare) {
  const choices = before.filter((other) => sameSecret(next, other)).map((other) => compare(next, other));
  return choices.sort((a, b) => a.length - b.length)[0] ?? [];
}

function eachSecret(next, current, compare) {
  return [false, true].flatMap((loose) => {
    const before = secretsIn(current, loose);
    return secretsIn(next, loose).flatMap((secret) => leastChange(secret, before, compare));
  });
}

function lostSecrets(next, current) {
  const after = secretsIn(next);
  const before = secretsIn(current);
  const count = (list, secret) => list.filter((other) => other.path === secret.path && other.value === secret.value).length;
  const gone = [
    ...after.filter((secret) => !before.some((other) => sameSecret(secret, other)) || count(after, secret) !== count(before, secret)),
    ...before.filter((secret) => !after.some((other) => sameSecret(secret, other))),
  ];
  return [...gone.map((secret) => secret.field), ...eachSecret(next, current, misplaced)];
}

const allUnits = (config, loose) => Object.entries(config).flatMap(([key, value]) => (looksSecret(key) ? [] : [...(loose ? keyUnit("", key, key) : []), ...unitsOf({ path: key, name: key, value, field: key, loose })]));

function movedAddresses(next, current, hasSecrets) {
  const beside = eachSecret(next, current, (a, b) => newAddresses(a.units, b.units));
  const anywhere = hasSecrets ? [false, true].flatMap((loose) => newAddresses(allUnits(next, loose), allUnits(current, loose))) : [];
  const weaker = hasSecrets || holdsSecret(current) ? weakened(next, current, isSameItem).map(({ field }) => field) : [];
  return [...anywhere, ...beside, ...weaker];
}

export function isSafeStep(patch, { values: current = {}, hasSecrets = true } = {}) {
  const next = { ...current, ...patch };
  return lostSecrets(next, current).length === 0 && movedAddresses(next, current, hasSecrets).length === 0;
}

export function touchesAddress(patch, { values: current = {}, hasSecrets = true } = {}) {
  if (!hasSecrets && !holdsSecret(current)) return false;
  const before = Object.fromEntries(Object.keys(patch).map((field) => [field, current[field]]));
  return addressEntries(patch, true).length > 0 || addressEntries(before, true).length > 0 || weakened(patch, before, isSameItem).length > 0;
}

function takeBack(values, current, check) {
  const back = [];
  for (;;) {
    const found = check({ ...current, ...values });
    if (found.length === 0) return back;
    const named = [...new Set(found)].filter((field) => Object.hasOwn(values, field) && !same(values[field], current[field]));
    const fields = named.length > 0 ? named : Object.keys(values);
    if (fields.length === 0) return back;
    for (const field of fields) delete values[field];
    back.push(...fields);
  }
}

function entriesIn(value, name = "", path = "") {
  if (Array.isArray(value)) return value.flatMap((item) => [`${path} ${placesIn(item, name)}`, `${path} ${canonical(identityOf(item))}`, ...entriesIn(item, name, path)]);
  return isPlainObject(value) ? Object.entries(value).flatMap(([key, inner]) => entriesIn(inner, key, path === "" ? key : `${path}.${key}`)) : [];
}

function labelled(config, other, besideKey) {
  const known = entriesIn(other);
  const labelOf = (item, index, list, name, path) => {
    const identity = canonical(identityOf(item));
    if (identity !== "{}" && known.includes(`${path} ${identity}`) && list.filter((entry) => canonical(identityOf(entry)) === identity).length === 1) return identity;
    const addresses = placesIn(item, name);
    const once = addresses !== "" && known.filter((label) => label === `${path} ${addresses}`).length === 1;
    return once && list.filter((entry) => placesIn(entry, name) === addresses).length === 1 ? addresses : `#${index}`;
  };
  return openEntries(config, { labelOf, besideKey });
}

const shown = (text) => (text.length > MAX_SHOWN ? `${text.slice(0, MAX_SHOWN - 40)}\u2026${text.slice(-40)}` : text);

export function addressMoves(before, after, besideKey) {
  const mine = labelled(before, after, besideKey);
  const next = labelled(after, before, besideKey);
  const entryAt = (list, at) => list.find((entry) => entry.at === at);
  const taken = next
    .map((entry) => ({ entry, old: entryAt(mine, entry.at) }))
    .filter(({ entry, old }) => (entry.address || old?.address) && old?.value !== entry.value)
    .map(({ entry: { key, value }, old }) => ({ key, value: shown(value), current: old ? shown(old.value) : null }));
  const left = mine.filter((entry) => entry.address && !entryAt(next, entry.at)).map(({ key, value }) => ({ key, value: "", current: shown(value) }));
  const weaker = besideKey ? weakened(after, before, isSameItem).map((row) => ({ key: row.key, value: shown(row.value), current: row.current === null ? null : shown(row.current), weaker: true })) : [];
  const covered = new Set(weaker.map((row) => row.key));
  return [...[...taken, ...left].filter((row) => !covered.has(row.key)), ...weaker];
}

function choicesIn(value) {
  if (Array.isArray(value)) return [{ last: value.length, names: value.flatMap((item) => (isPlainObject(item) ? Object.values(identityOf(item)) : [item])) }];
  return isPlainObject(value) ? [{ last: -1, names: Object.keys(value) }, ...Object.values(value).flatMap(choicesIn)] : [];
}

function choosers(values, current, left) {
  const lists = left.flatMap(choicesIn);
  const last = Math.max(-1, ...lists.map((list) => list.last));
  const names = new Set(lists.flatMap((list) => list.names).filter((name) => ["string", "number"].includes(typeof name) && name !== "").map(String));
  const picks = (value) => ["string", "number"].includes(typeof value) && names.has(String(value));
  const counts = (value) => last >= 0 && Number.isInteger(value) && value >= -1 && value <= last;
  return Object.keys(values).filter((field) => !same(values[field], current[field]) && (counts(values[field]) || picks(values[field]) || picks(current[field])));
}

export function planConfig(wanted, { values: current = {}, schema = null, localKeys = null, hasSecrets = true, ignoredKeys = [] } = {}, moveAddresses = false) {
  const declared = Array.isArray(localKeys) ? localKeys : declaredLocalKeys(schema);
  const { kept: incoming } = takeLocal(withoutSecrets(wanted), declared);
  const form = isPlainObject(schema) && isPlainObject(schema.properties) ? schema.properties : null;
  const values = {};
  const kept = new Set();
  for (const [key, value] of Object.entries(incoming)) {
    if (staysHere(key, current[key]) || (form && !Object.hasOwn(form, key))) continue;
    if (!ignoredKeys.includes(key)) values[key] = merge(value, current[key], key, kept);
    else if (!sameAsShared(value, current[key])) kept.add(key);
  }
  for (const field of takeBack(values, current, (next) => lostSecrets(next, current))) kept.add(field);
  const bothOf = (fields) => fields.flatMap((field) => [incoming[field], current[field]]);
  const beside = Object.keys(incoming).filter((key) => [...kept].some((path) => path === key || path.startsWith(`${key}.`)) && (holdsSecret(current[key]) || addressesIn(current[key], key, true).length > 0));
  if (hasSecrets || holdsSecret(current)) for (const field of choosers(values, current, bothOf(beside))) {
    delete values[field];
    kept.add(field);
  }
  const all = Object.keys(values);
  const waiting = () => bothOf(all.filter((field) => !Object.hasOwn(values, field)));
  const held = moveAddresses ? [] : takeBack(values, current, (next) => [...movedAddresses(next, current, hasSecrets), ...lostSecrets(next, current), ...choosers(values, current, waiting())]);
  return { values, held, kept: [...kept].sort() };
}
