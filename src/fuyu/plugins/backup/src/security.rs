use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value};

use crate::address::*;
pub use crate::address::{has_percent_encoding, reads_like_host};
use crate::guard::*;
use crate::scrub::{
    has_keepable, holds_local, holds_secret, is_blank, is_local, looks_secret, scrub_secrets, shared_only, take_local,
    without_secrets,
};

pub(crate) const MAX_SHOWN: usize = 160;
pub(crate) const MAX_WORD_LEN: usize = 300;
pub(crate) const MAX_HOST_TEXT: usize = 4000;

pub(crate) const ADDRESS_WORDS: [&str; 14] = [
    "url",
    "urls",
    "uri",
    "uris",
    "endpoint",
    "endpoints",
    "host",
    "hosts",
    "hostname",
    "server",
    "servers",
    "homeserver",
    "proxy",
    "port",
];
pub(crate) const HOST_WORDS: [&str; 13] = [
    "address", "addr", "domain", "origin", "gateway", "relay", "api", "base", "site", "ip", "smtp", "imap", "instance",
];
pub(crate) const NOT_HOST_WORDS: [&str; 18] = [
    "timeout", "version", "size", "count", "limit", "interval", "delay", "retry", "retries", "currency", "language",
    "locale", "color", "font", "format", "width", "height", "rate",
];
pub(crate) const IDENTITY_KEYS: [&str; 9] =
    ["id", "name", "key", "label", "title", "account", "user", "username", "alias"];
pub(crate) const FILE_ENDINGS: [&str; 78] = [
    "txt", "json", "yaml", "yml", "toml", "ini", "cfg", "conf", "log", "csv", "tsv", "xml", "html", "htm", "css",
    "scss", "js", "mjs", "cjs", "ts", "tsx", "jsx", "vue", "rb", "go", "java", "kt", "swift", "lua", "sql", "cpp",
    "cs", "php", "bat", "cmd", "exe", "dll", "dmg", "pkg", "msi", "gz", "tar", "rar", "png", "jpg", "jpeg", "gif",
    "webp", "svg", "ico", "bmp", "heic", "tiff", "pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "epub", "wav",
    "ogg", "opus", "flac", "aac", "caf", "aiff", "mkv", "avi", "webm", "ttf", "otf", "woff", "db", "sqlite", "bak",
    "tmp",
];

pub(crate) const STRONG_WORDS: [&str; 14] = [
    "starttls",
    "tls",
    "ssl",
    "https",
    "insecure",
    "unsecure",
    "unencrypted",
    "selfsigned",
    "plaintext",
    "cleartext",
    "encryption",
    "encrypted",
    "encrypt",
    "unauthorized",
];
pub(crate) const CHECK_WORDS: [&str; 4] = ["secure", "security", "verification", "verify"];
pub(crate) const CERT_WORDS: [&str; 4] = ["certificates", "certificate", "certs", "cert"];
pub(crate) const PEER_WORDS: [&str; 14] = [
    "hostname",
    "host",
    "peer",
    "server",
    "connection",
    "smtp",
    "imap",
    "pop3",
    "mqtt",
    "ftp",
    "ldap",
    "proxy",
    "websocket",
    "identity",
];
pub(crate) const LINK_WORDS: [&str; 2] = ["mail", "api"];
pub(crate) const REFUSING_WORDS: [&str; 8] =
    ["reject", "block", "deny", "disallow", "no", "disable", "verify", "check"];
pub(crate) const SKIPPING_WORDS: [&str; 5] = ["skip", "ignore", "bypass", "disabled", "without"];
pub(crate) const PLAIN_WORDS: [&str; 2] = ["http", "plain"];
pub(crate) const LENIENT_WORDS: [&str; 3] = ["allow", "accept", "trust"];
pub(crate) const FILLER_WORDS: [&str; 8] = ["use", "enabled", "enable", "force", "is", "mode", "errors", "error"];
pub(crate) const SCHEME_KEYS: [&str; 3] = ["protocol", "scheme", "transport"];
pub(crate) const SECURE_SCHEMES: [&str; 11] =
    ["https", "wss", "smtps", "imaps", "pop3s", "ftps", "sftp", "mqtts", "ldaps", "tls", "ssl"];
pub(crate) const PLAIN_SCHEMES: [&str; 11] =
    ["http", "ws", "smtp", "imap", "pop3", "ftp", "mqtt", "ldap", "tcp", "plain", "plaintext"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AddressMove {
    pub key: String,
    pub value: String,
    pub current: Option<String>,
    pub weaker: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ConfigMergePlan {
    pub values: Map<String, Value>,
    pub held: Vec<String>,
    pub kept: Vec<String>,
    pub addresses: Vec<AddressMove>,
}

pub(crate) type Best = (usize, Vec<(String, AddressMove)>, bool);

#[derive(Clone)]
pub(crate) struct OpenEntry {
    key: String,
    at: String,
    value: String,
    address: bool,
}

pub(crate) fn canonical(value: &Value) -> String {
    match value {
        Value::Array(items) => {
            let parts: Vec<String> = items.iter().map(canonical).collect();
            format!("[{}]", parts.join(","))
        }
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            let parts: Vec<String> = keys
                .into_iter()
                .map(|k| format!("{}:{}", serde_json::to_string(k).unwrap_or_default(), canonical(&map[k])))
                .collect();
            format!("{{{}}}", parts.join(","))
        }
        other => serde_json::to_string(other).unwrap_or_else(|_| "null".into()),
    }
}

pub(crate) fn identity_of(item: &Value) -> BTreeMap<String, Value> {
    let Some(map) = item.as_object() else {
        return BTreeMap::new();
    };
    IDENTITY_KEYS
        .iter()
        .filter_map(|key| map.get(*key).filter(|v| !is_blank(v)).map(|v| ((*key).to_owned(), v.clone())))
        .collect()
}

pub(crate) fn identity_canonical(id: &BTreeMap<String, Value>) -> String {
    let map: Map<String, Value> = id.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
    canonical(&Value::Object(map))
}

pub(crate) fn identities_agree(a: &BTreeMap<String, Value>, b: &BTreeMap<String, Value>) -> bool {
    a.iter().all(|(k, av)| b.get(k).is_none_or(|bv| canonical(av) == canonical(bv)))
}

pub(crate) fn same_named(a: &BTreeMap<String, Value>, b: &BTreeMap<String, Value>) -> bool {
    a.keys().any(|k| b.contains_key(k)) && identities_agree(a, b)
}

pub(crate) fn open_entries<F>(config: &Map<String, Value>, beside_key: bool, label_of: &F) -> Vec<OpenEntry>
where
    F: Fn(&Value, usize, &[Value], &str, &str) -> String,
{
    fn walk<F>(value: &Value, name: &str, key: &str, at: &str, beside_key: bool, label_of: &F, out: &mut Vec<OpenEntry>)
    where
        F: Fn(&Value, usize, &[Value], &str, &str) -> String,
    {
        match value {
            Value::Array(items) => {
                for (idx, item) in items.iter().enumerate() {
                    let lbl = label_of(item, idx, items, name, key);
                    walk(item, name, key, &format!("{at}[{lbl}]"), beside_key, label_of, out);
                }
            }
            Value::Object(map) => {
                for (inner, next) in map {
                    if looks_secret(inner) {
                        continue;
                    }
                    let next_key = if key.is_empty() { inner.clone() } else { format!("{key}.{inner}") };
                    let next_at = format!("{at}.{inner}");
                    if beside_key && !key.is_empty() && reads_like_host(inner) {
                        out.push(OpenEntry {
                            key: key.to_owned(),
                            at: format!("{next_at}:"),
                            value: inner.clone(),
                            address: true,
                        });
                    }
                    walk(next, inner, &next_key, &next_at, beside_key, label_of, out);
                }
            }
            Value::String(s) if !s.is_empty() => {
                out.push(OpenEntry {
                    key: key.to_owned(),
                    at: at.to_owned(),
                    value: s.clone(),
                    address: is_address_value(name, s, beside_key),
                });
            }
            Value::Number(n) => {
                let s = n.to_string();
                out.push(OpenEntry {
                    key: key.to_owned(),
                    at: at.to_owned(),
                    value: s.clone(),
                    address: is_address_value(name, &s, beside_key && names_host_key(name)),
                });
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    let root = Value::Object(config.clone());
    walk(&root, "", "", "", beside_key, label_of, &mut out);
    out
}

pub(crate) fn places_in(value: &Value, name: &str, loose: bool) -> String {
    let mut wrapper = Map::new();
    wrapper.insert(name.to_owned(), value.clone());
    let entries: Vec<String> = open_entries(&wrapper, loose, &|_, idx, _, _, _| idx.to_string())
        .into_iter()
        .filter(|e| e.address)
        .map(|e| format!("{}={}", e.at, e.value))
        .collect();
    if entries.is_empty() {
        String::new()
    } else {
        let mut sorted = entries;
        sorted.sort();
        canonical(&Value::Array(sorted.into_iter().map(Value::String).collect()))
    }
}

#[derive(Clone)]
pub(crate) struct ItemDesc {
    identity: BTreeMap<String, Value>,
    addresses: String,
    has_address: bool,
}

pub(crate) fn describe_item(item: &Value) -> ItemDesc {
    let clean = shared_only(item);
    let addresses = places_in(&clean, "", false);
    let has_address = !addresses.is_empty();
    ItemDesc { identity: identity_of(&clean), addresses, has_address }
}

pub(crate) fn is_same_item(a: &Value, b: &Value) -> bool {
    let (da, db) = (describe_item(a), describe_item(b));
    same_named(&da.identity, &db.identity) || (da.has_address && da.addresses == db.addresses)
}

pub fn weakened_in(next: &Map<String, Value>, current: &Map<String, Value>) -> Vec<(String, AddressMove)> {
    fn walk_obj(
        after: &Map<String, Value>,
        before: &Map<String, Value>,
        prefix: &str,
        root_field: &str,
        inside: bool,
        out: &mut Vec<(String, AddressMove)>,
    ) {
        let mut keys: BTreeSet<&str> = BTreeSet::new();
        keys.extend(after.keys().map(String::as_str));
        keys.extend(before.keys().map(String::as_str));
        for key in keys {
            if looks_secret(key) || (inside && is_switch_key(key)) {
                continue;
            }
            let path = if prefix.is_empty() { key.to_owned() } else { format!("{prefix}.{key}") };
            let root = if root_field.is_empty() { key } else { root_field };
            let a = after.get(key);
            let b = before.get(key);
            if is_weaker_value(key, a, b, inside) {
                let current_val = b.filter(|v| !is_blank(v)).map(|v| shown_sec_val(Some(v)));
                out.push((
                    root.to_owned(),
                    AddressMove { key: path.clone(), value: shown_sec_val(a), current: current_val, weaker: true },
                ));
            }
            let next_inside = inside || matches!(sec_side(key, false), Some(SecSide::Guard | SecSide::Reversed));
            if !next_inside && !mentions_security(a) && !mentions_security(b) {
                continue;
            }
            match a {
                Some(Value::Object(ao)) => {
                    let empty = Map::new();
                    let bo = b.and_then(Value::as_object).unwrap_or(&empty);
                    walk_obj(ao, bo, &path, root, next_inside, out);
                }
                Some(Value::Array(arr)) => {
                    let empty_arr = Vec::new();
                    let barr = b.and_then(Value::as_array).unwrap_or(&empty_arr);
                    walk_list(arr, barr, &path, root, next_inside, out);
                }
                _ => {}
            }
        }
    }

    fn walk_list(
        after: &[Value],
        before: &[Value],
        path: &str,
        root: &str,
        inside: bool,
        out: &mut Vec<(String, AddressMove)>,
    ) {
        let items: Vec<&Map<String, Value>> = after.iter().filter_map(Value::as_object).collect();
        let mut left: Vec<&Map<String, Value>> = before.iter().filter_map(Value::as_object).collect();
        let eval = |a: &Map<String, Value>, b: &Map<String, Value>| -> Vec<(String, AddressMove)> {
            let mut found = Vec::new();
            walk_obj(a, b, path, root, inside, &mut found);
            found
        };
        let pick_from = |item: &Map<String, Value>,
                         left: &mut Vec<&Map<String, Value>>,
                         only_same: bool|
         -> Option<Vec<(String, AddressMove)>> {
            let item_val = Value::Object(item.clone());
            let mut best: Option<Best> = None;
            for (idx, &cand) in left.iter().enumerate() {
                if only_same && !is_same_item(&item_val, &Value::Object(cand.clone())) {
                    continue;
                }
                let found = eval(item, cand);
                let eq = item == cand;
                let better = match &best {
                    None => true,
                    Some((_, prev_found, prev_eq)) => {
                        found.len() < prev_found.len() || (found.len() == prev_found.len() && eq && !*prev_eq)
                    }
                };
                if better {
                    best = Some((idx, found, eq));
                }
            }
            let (idx, found, _) = best?;
            left.remove(idx);
            Some(found)
        };
        let first_pass: Vec<Option<Vec<(String, AddressMove)>>> =
            items.iter().map(|item| pick_from(item, &mut left, true)).collect();
        for (item, matched) in items.into_iter().zip(first_pass) {
            let found =
                matched.or_else(|| pick_from(item, &mut left, false)).unwrap_or_else(|| eval(item, &Map::new()));
            out.extend(found);
        }
    }

    let mut out = Vec::new();
    for key in next.keys() {
        let mut a = Map::new();
        let mut b = Map::new();
        if let Some(v) = next.get(key) {
            a.insert(key.clone(), v.clone());
        }
        if let Some(v) = current.get(key) {
            b.insert(key.clone(), v.clone());
        }
        walk_obj(&a, &b, "", key, false, &mut out);
    }
    out
}

pub(crate) fn entries_in(value: &Value, name: &str, path: &str, out: &mut Vec<String>) {
    match value {
        Value::Array(items) => {
            for item in items {
                out.push(format!("{path} {}", places_in(item, name, false)));
                out.push(format!("{path} {}", identity_canonical(&identity_of(item))));
                entries_in(item, name, path, out);
            }
        }
        Value::Object(map) => {
            for (k, inner) in map {
                let next = if path.is_empty() { k.clone() } else { format!("{path}.{k}") };
                entries_in(inner, k, &next, out);
            }
        }
        _ => {}
    }
}

pub(crate) fn labelled_entries(
    config: &Map<String, Value>,
    other: &Map<String, Value>,
    beside_key: bool,
) -> Vec<OpenEntry> {
    let mut known = Vec::new();
    entries_in(&Value::Object(other.clone()), "", "", &mut known);
    open_entries(config, beside_key, &|item, index, list, name, path| {
        let id = identity_canonical(&identity_of(item));
        if id != "{}"
            && known.contains(&format!("{path} {id}"))
            && list.iter().filter(|e| identity_canonical(&identity_of(e)) == id).count() == 1
        {
            return id;
        }
        let addrs = places_in(item, name, false);
        let target = format!("{path} {addrs}");
        if !addrs.is_empty()
            && known.iter().filter(|l| **l == target).count() == 1
            && list.iter().filter(|e| places_in(e, name, false) == addrs).count() == 1
        {
            addrs
        } else {
            format!("#{index}")
        }
    })
}

pub fn address_moves(before: &Map<String, Value>, after: &Map<String, Value>, beside_key: bool) -> Vec<AddressMove> {
    let mine = labelled_entries(before, after, beside_key);
    let next = labelled_entries(after, before, beside_key);
    let mut taken_and_left = Vec::new();
    for entry in &next {
        let old = mine.iter().find(|m| m.at == entry.at);
        if (entry.address || old.is_some_and(|o| o.address))
            && old.map(|o| o.value.as_str()) != Some(entry.value.as_str())
        {
            taken_and_left.push(AddressMove {
                key: entry.key.clone(),
                value: shown(&entry.value),
                current: old.map(|o| shown(&o.value)),
                weaker: false,
            });
        }
    }
    for entry in &mine {
        if entry.address && !next.iter().any(|n| n.at == entry.at) {
            taken_and_left.push(AddressMove {
                key: entry.key.clone(),
                value: String::new(),
                current: Some(shown(&entry.value)),
                weaker: false,
            });
        }
    }
    let weaker: Vec<AddressMove> =
        if beside_key { weakened_in(after, before).into_iter().map(|(_, mv)| mv).collect() } else { Vec::new() };
    let covered: BTreeSet<&str> = weaker.iter().map(|r| r.key.as_str()).collect();
    let mut out: Vec<AddressMove> = taken_and_left.into_iter().filter(|r| !covered.contains(r.key.as_str())).collect();
    out.extend(weaker);
    out
}

#[derive(Clone)]
pub(crate) struct AddrUnit {
    path: String,
    field: String,
    identity: BTreeMap<String, Value>,
    value: String,
}

pub(crate) fn units_of(path: &str, name: &str, value: &Value, field: &str, loose: bool, out: &mut Vec<AddrUnit>) {
    match value {
        Value::Array(items) => {
            for item in items {
                out.push(AddrUnit {
                    path: path.to_owned(),
                    field: field.to_owned(),
                    identity: identity_of(&without_secrets(item)),
                    value: places_in(item, name, loose),
                });
            }
        }
        Value::Object(map) => {
            for (k, inner) in map {
                if looks_secret(k) {
                    continue;
                }
                if loose && reads_like_host(k) {
                    out.push(AddrUnit {
                        path: format!("{path}:"),
                        field: field.to_owned(),
                        identity: BTreeMap::new(),
                        value: k.clone(),
                    });
                }
                let next_path = if path.is_empty() { k.clone() } else { format!("{path}.{k}") };
                units_of(&next_path, k, inner, field, loose, out);
            }
        }
        _ => {
            let found = places_in(value, name, loose);
            if !found.is_empty() {
                out.push(AddrUnit {
                    path: path.to_owned(),
                    field: field.to_owned(),
                    identity: BTreeMap::new(),
                    value: found,
                });
            }
        }
    }
}

pub(crate) fn all_units(config: &Map<String, Value>, loose: bool) -> Vec<AddrUnit> {
    let mut out = Vec::new();
    for (k, v) in config {
        if looks_secret(k) {
            continue;
        }
        if loose && reads_like_host(k) {
            out.push(AddrUnit { path: ":".into(), field: k.clone(), identity: BTreeMap::new(), value: k.clone() });
        }
        units_of(k, k, v, k, loose, &mut out);
    }
    out
}

pub(crate) fn is_new_address(unit: &AddrUnit, before: &[AddrUnit]) -> bool {
    let nearby: Vec<&AddrUnit> = before.iter().filter(|o| o.path == unit.path).collect();
    let named: Vec<&&AddrUnit> = nearby.iter().filter(|o| same_named(&o.identity, &unit.identity)).collect();
    if !named.is_empty() {
        return !named.iter().any(|o| o.value == unit.value);
    }
    !unit.value.is_empty() && !nearby.iter().any(|o| o.value == unit.value)
}

pub(crate) fn new_address_fields(next: &[AddrUnit], here: &[AddrUnit]) -> BTreeSet<String> {
    let left: BTreeSet<&str> = next.iter().filter(|u| !u.value.is_empty()).map(|u| u.path.as_str()).collect();
    let mut fields = BTreeSet::new();
    for u in next {
        if is_new_address(u, here) {
            fields.insert(u.field.clone());
        }
    }
    for u in here {
        if !u.value.is_empty() && !left.contains(u.path.as_str()) {
            fields.insert(u.field.clone());
        }
    }
    fields
}

pub(crate) fn same_as_shared(wanted: &Value, current: &Value) -> bool {
    let mine = shared_only(current);
    (is_blank(wanted) && is_blank(&mine)) || canonical(wanted) == canonical(&mine)
}

pub(crate) fn same_entry_desc(a: &ItemDesc, b: &ItemDesc) -> bool {
    a.addresses == b.addresses
        && identities_agree(&a.identity, &b.identity)
        && (a.has_address || same_named(&a.identity, &b.identity))
}

pub(crate) fn only_match<F>(theirs: &[ItemDesc], mine: &[ItemDesc], at: usize, pred: F) -> Option<usize>
where
    F: Fn(&ItemDesc, &ItemDesc) -> bool,
{
    let found: Vec<usize> =
        theirs.iter().enumerate().filter(|(_, item)| pred(item, &mine[at])).map(|(i, _)| i).collect();
    if found.len() != 1 {
        return None;
    }
    let idx = found[0];
    let back_count = mine.iter().filter(|item| pred(&theirs[idx], item)).count();
    (back_count == 1).then_some(idx)
}

pub(crate) fn pair_entries<'a>(wanted: &[Value], current: &'a [Value]) -> Option<BTreeMap<usize, &'a Value>> {
    let theirs: Vec<ItemDesc> = wanted.iter().map(describe_item).collect();
    let mine: Vec<ItemDesc> = current.iter().map(describe_item).collect();
    let mut pairs = BTreeMap::new();
    for (at, item) in current.iter().enumerate() {
        if !holds_secret(item) {
            continue;
        }
        let found = only_match(&theirs, &mine, at, same_entry_desc)
            .or_else(|| only_match(&theirs, &mine, at, |a, b| same_named(&a.identity, &b.identity)))?;
        if pairs.contains_key(&found) {
            return None;
        }
        pairs.insert(found, item);
    }
    Some(pairs)
}

pub(crate) fn left_over(value: &Value, path: &str, kept: &mut BTreeSet<String>) -> Option<Value> {
    if value.is_array() && holds_local(value) {
        return Some(value.clone());
    }
    if holds_secret(value) {
        if !is_blank(&shared_only(value)) {
            kept.insert(path.to_owned());
        }
        return Some(value.clone());
    }
    let map = value.as_object()?;
    let mut next = Map::new();
    for (k, inner) in map {
        let sub = if !is_blank(inner) && (looks_secret(k) || is_local(k, inner)) {
            Some(inner.clone())
        } else {
            left_over(inner, &format!("{path}.{k}"), kept)
        };
        if let Some(v) = sub {
            next.insert(k.clone(), v);
        }
    }
    (!next.is_empty()).then_some(Value::Object(next))
}

pub(crate) fn stays_here(key: &str, mine: &Value) -> bool {
    !is_blank(mine) && is_local(key, mine) && !(mine.is_array() && holds_local(mine))
}

pub(crate) fn merge_value(wanted: &Value, current: Option<&Value>, path: &str, kept: &mut BTreeSet<String>) -> Value {
    let Some(current) = current else {
        return wanted.clone();
    };
    if !current.is_object() && !current.is_array() {
        return wanted.clone();
    }
    if same_as_shared(wanted, current) {
        return current.clone();
    }
    if let Value::Array(cur_items) = current {
        if !holds_local(current) && !holds_secret(current) {
            return wanted.clone();
        }
        if let Value::Array(want_items) = wanted
            && !holds_local(current)
            && let Some(pairs) = pair_entries(want_items, cur_items)
        {
            return Value::Array(
                want_items
                    .iter()
                    .enumerate()
                    .map(|(i, item)| match pairs.get(&i) {
                        Some(cur) => merge_value(item, Some(cur), path, kept),
                        None => item.clone(),
                    })
                    .collect(),
            );
        }
        kept.insert(path.to_owned());
        return current.clone();
    }
    let Some(wmap) = wanted.as_object() else {
        if has_keepable(current) {
            kept.insert(path.to_owned());
            return current.clone();
        }
        return wanted.clone();
    };
    let Some(cmap) = current.as_object() else {
        return wanted.clone();
    };
    let mut next = Map::new();
    for (k, wv) in wmap {
        if looks_secret(k) {
            if let Some(c) = cmap.get(k).filter(|v| !is_blank(v)) {
                next.insert(k.clone(), c.clone());
            }
        } else if let Some(c) = cmap.get(k).filter(|v| stays_here(k, v)) {
            next.insert(k.clone(), c.clone());
        } else {
            next.insert(k.clone(), merge_value(wv, cmap.get(k), &format!("{path}.{k}"), kept));
        }
    }
    for (k, cv) in cmap {
        if next.contains_key(k) {
            continue;
        }
        let keep = if !is_blank(cv) && (looks_secret(k) || is_local(k, cv)) {
            Some(cv.clone())
        } else {
            left_over(cv, &format!("{path}.{k}"), kept)
        };
        if let Some(v) = keep {
            next.insert(k.clone(), v);
        }
    }
    Value::Object(next)
}

pub fn plan_plugin_config(
    wanted: &Map<String, Value>,
    current: &Map<String, Value>,
    has_secrets: bool,
    move_addresses: bool,
) -> ConfigMergePlan {
    let mut cleaned_val = Value::Object(wanted.clone());
    scrub_secrets(&mut cleaned_val);
    let _local = take_local(&mut cleaned_val);
    let Value::Object(incoming) = cleaned_val else {
        return ConfigMergePlan::default();
    };
    let mut values = Map::new();
    let mut kept = BTreeSet::new();
    for (k, v) in &incoming {
        if let Some(cur) = current.get(k)
            && stays_here(k, cur)
        {
            continue;
        }
        values.insert(k.clone(), merge_value(v, current.get(k), k, &mut kept));
    }
    let protect = has_secrets || holds_secret(&Value::Object(current.clone()));
    let mut held_set = BTreeSet::new();
    if protect && !move_addresses {
        let mut combined = current.clone();
        for (k, v) in &values {
            combined.insert(k.clone(), v.clone());
        }
        for (root, _) in weakened_in(&combined, current) {
            if values.get(&root) != current.get(&root) {
                held_set.insert(root);
            }
        }
        for loose in [false, true] {
            for field in new_address_fields(&all_units(&combined, loose), &all_units(current, loose)) {
                if values.get(&field) != current.get(&field) {
                    held_set.insert(field);
                }
            }
        }
    }
    let mut before_slice = Map::new();
    let mut after_slice = Map::new();
    for (k, v) in &values {
        if let Some(cur) = current.get(k) {
            before_slice.insert(k.clone(), cur.clone());
        }
        after_slice.insert(k.clone(), v.clone());
    }
    let addresses = address_moves(&before_slice, &after_slice, protect);
    for field in &held_set {
        values.remove(field);
    }
    ConfigMergePlan { values, held: held_set.into_iter().collect(), kept: kept.into_iter().collect(), addresses }
}
