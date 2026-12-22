import { addressEntries, declaredLocalKeys, holdsLocal, isBlank, isLocal, isPlainObject, looksSecret, takeLocal } from "./pluginConfigKeys.mjs";

const IDENTITY_KEYS = ["id", "name", "key", "label", "title", "account", "user", "username", "alias"];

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

const addressesIn = (value, name = "") => addressEntries({ [name]: value });
const places = (entries) => canonical(entries.map((entry) => `${entry.at}=${entry.value}`).sort());

function holdsSecret(value) {
  if (Array.isArray(value)) return value.some(holdsSecret);
  return isPlainObject(value) && Object.entries(value).some(([key, inner]) => (looksSecret(key) && !isBlank(inner)) || holdsSecret(inner));
}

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
  if (holdsLocal(current)) return current;
  if (!holdsSecret(current)) return wanted;
  if (sameAsShared(wanted, current)) return current;
  const pairs = Array.isArray(wanted) ? pairEntries(wanted, current) : null;
  if (!pairs) {
    kept.add(path);
    return current;
  }
  return wanted.map((item, at) => (pairs.has(at) ? merge(item, pairs.get(at), path, kept) : item));
}

function leftOver(value, path, kept) {
  if (Array.isArray(value)) {
    if (holdsLocal(value)) return value;
    if (!holdsSecret(value)) return undefined;
    kept.add(path);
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

function merge(wanted, current, path, kept) {
  if (Array.isArray(current)) return mergeList(wanted, current, path, kept);
  if (!isPlainObject(current)) return wanted;
  if (!isPlainObject(wanted)) {
    if (!hasKeepable(current)) return wanted;
    if (!sameAsShared(wanted, current)) kept.add(path);
    return current;
  }
  const next = {};
  for (const [key, value] of Object.entries(wanted)) {
    const mine = current[key];
    if (looksSecret(key)) {
      if (!isBlank(mine)) next[key] = mine;
    } else {
      next[key] = !isBlank(mine) && isLocal(key, mine) ? mine : merge(value, mine, `${path}.${key}`, kept);
    }
  }
  for (const [key, value] of Object.entries(current)) {
    if (Object.hasOwn(next, key)) continue;
    const mine = !isBlank(value) && (looksSecret(key) || isLocal(key, value)) ? value : leftOver(value, `${path}.${key}`, kept);
    if (mine !== undefined) next[key] = mine;
  }
  return next;
}

function unitsOf({ path, name, value, field }) {
  if (Array.isArray(value)) return value.flatMap((item) => unitOf(item, path, name, field));
  if (!isPlainObject(value)) return unitOf(value, path, name, field);
  return Object.entries(value).flatMap(([key, inner]) => unitsOf({ path: `${path}.${key}`, name: key, value: inner, field }));
}

function unitOf(value, path, name, field) {
  const entries = addressesIn(value, name);
  return entries.length === 0 ? [] : [{ path, field, value: places(entries) }];
}

function orderOf(around) {
  const order = {};
  for (const { path, name, value, field } of around) {
    const entries = addressesIn(value, name);
    if (entries.length > 0) order[field] = [...(order[field] ?? []), `${path} ${places(entries)}`].sort();
  }
  return order;
}

function secretsIn(config) {
  const found = [];
  const walk = (value, path, name, around, owners, field) => {
    if (Array.isArray(value)) {
      for (const [at, item] of value.entries()) {
        if (!holdsSecret(item)) continue;
        const others = addressesIn(item, name).length > 0 ? [] : value.filter((_, other) => other !== at);
        const beside = others.map((other) => ({ path, name, value: other, field }));
        walk(item, path, name, [...around, ...beside], [...owners, identityOf(withoutSecrets(item))], field);
      }
      return;
    }
    for (const [key, inner] of Object.entries(value)) {
      const secret = looksSecret(key) && !isBlank(inner);
      if (!secret && !holdsSecret(inner)) continue;
      const at = field === null ? key : `${path}.${key}`;
      const beside = Object.entries(value)
        .filter(([other]) => other !== key)
        .map(([other, next]) => ({ path: field === null ? other : `${path}.${other}`, name: other, value: next, field: field ?? other }));
      const all = [...around, ...beside];
      if (!secret) {
        walk(inner, at, key, all, owners, field ?? key);
        continue;
      }
      const listed = owners.length > 0 || typeof inner === "object";
      found.push({ path: at, value: canonical(inner), field: field ?? key, owners, units: all.flatMap(unitsOf), order: listed ? orderOf(all) : {} });
    }
  };
  walk(config, "", "", [], [], null);
  return found;
}

const sameSecret = (a, b) => a.path === b.path && a.value === b.value && a.owners.length === b.owners.length && a.owners.every((owner, at) => agrees(owner, b.owners[at]));

function newAddresses(next, here) {
  const named = (unit) => `${unit.path}\n${unit.value}`;
  const known = new Set(here.units.map(named));
  const left = new Set(next.units.map((unit) => unit.path));
  const changed = [...next.units.filter((unit) => !known.has(named(unit))), ...here.units.filter((unit) => !left.has(unit.path))].map((unit) => unit.field);
  const moved = Object.keys({ ...next.order, ...here.order }).filter((field) => !same(next.order[field] ?? null, here.order[field] ?? null));
  return [...changed, ...moved];
}

function lostSecrets(next, current) {
  const after = secretsIn(next);
  const before = secretsIn(current);
  const count = (list, secret) => list.filter((other) => other.path === secret.path && other.value === secret.value).length;
  return [
    ...after.filter((secret) => !before.some((other) => sameSecret(secret, other)) || count(after, secret) !== count(before, secret)),
    ...before.filter((secret) => !after.some((other) => sameSecret(secret, other))),
  ].map((secret) => secret.field);
}

function wholeConfig(config) {
  return { units: Object.entries(config).flatMap(([key, value]) => unitsOf({ path: key, name: key, value, field: key })), order: {} };
}

function movedAddresses(next, current, hasSecrets) {
  const before = secretsIn(current);
  const fields = hasSecrets ? newAddresses(wholeConfig(next), wholeConfig(current)) : [];
  for (const secret of secretsIn(next)) {
    const choices = before.filter((other) => sameSecret(secret, other)).map((other) => newAddresses(secret, other));
    if (choices.length > 0 && choices.every((changed) => changed.length > 0)) fields.push(...choices[0]);
  }
  return fields;
}

function takeBack(values, current, check) {
  const back = [];
  for (;;) {
    const found = check({ ...current, ...values });
    if (found.length === 0) return back;
    const named = [...new Set(found)].filter((field) => Object.hasOwn(values, field));
    const fields = named.length > 0 ? named : Object.keys(values);
    if (fields.length === 0) return back;
    for (const field of fields) delete values[field];
    back.push(...fields);
  }
}

export function planConfig(wanted, { values: current = {}, schema = null, localKeys = null, hasSecrets = true } = {}, moveAddresses = false) {
  const declared = Array.isArray(localKeys) ? localKeys : declaredLocalKeys(schema);
  const { kept: incoming } = takeLocal(withoutSecrets(wanted), declared);
  const values = {};
  const kept = new Set();
  for (const [key, value] of Object.entries(incoming)) {
    if (!isBlank(current[key]) && isLocal(key, current[key])) continue;
    values[key] = merge(value, current[key], key, kept);
  }
  for (const field of takeBack(values, current, (next) => lostSecrets(next, current))) kept.add(field);
  const held = moveAddresses ? [] : takeBack(values, current, (next) => movedAddresses(next, current, hasSecrets));
  return { values, held, kept: [...kept].sort() };
}
