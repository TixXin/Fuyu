use fuyu_libs_agents::{Found, toml_table};
use fuyu_plugin::sort_few;
use serde_json::{Map, Value};

pub const BEGIN: &str = "# BEGIN fuyu next hooks";
pub const END: &str = "# END fuyu next hooks";
const OLD_BLOCKS: [(&str, &str); 2] = [
    ("# BEGIN Fuyu Agent Status Hooks", "# END Fuyu Agent Status Hooks"),
    ("# BEGIN FocuSD Agent Status Hooks", "# END FocuSD Agent Status Hooks"),
];
const OLD_MARKS: [&str; 2] = ["fuyu-agent-", "focusd-agent-"];
const LINES: [&str; 2] = ["relay status codex", "relay approval codex"];
const BROKEN: &str = "config.toml is not TOML that can be edited safely";
const REFUSED: &str = "config.toml writes hooks as an inline table or array, so [[hooks.*]] tables cannot be added next to them";

const WANTED: [(&str, bool, u32, bool); 7] = [
    ("SessionStart", false, 15, true),
    ("UserPromptSubmit", false, 10, false),
    ("PermissionRequest", true, 150, false),
    ("PostToolUse", false, 10, true),
    ("Stop", false, 10, false),
    ("Interrupt", false, 3, false),
    ("SessionEnd", false, 3, false),
];

pub const HOOKS: usize = WANTED.len();

#[derive(Debug, Clone, Default)]
pub struct Commands {
    pub status: String,
    pub approval: String,
}

pub struct Installed {
    pub content: String,
    pub taken: Vec<String>,
}

pub struct Seen {
    pub found: Found,
    pub crowded: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Region {
    Free,
    Ours,
    Old(&'static str),
}

#[derive(Clone, PartialEq)]
enum Kind {
    Mark,
    Text,
    Hook { event: String, child: bool },
    Trust,
    Table,
}

struct Chunk<'a> {
    region: Region,
    kind: Kind,
    lines: Vec<&'a str>,
}

#[derive(Default)]
struct Quote {
    long: Option<u8>,
    depth: usize,
}

impl Quote {
    fn pass(&mut self, line: &str) {
        let bytes = line.as_bytes();
        let mut at = 0;
        while at < bytes.len() {
            if let Some(mark) = self.long {
                if mark == b'"' && bytes[at] == b'\\' {
                    at += 2;
                } else if bytes[at..].starts_with(&[mark; 3]) {
                    self.long = None;
                    at += bytes[at..].iter().take_while(|byte| **byte == mark).count();
                } else {
                    at += 1;
                }
                continue;
            }
            match bytes[at] {
                b'#' => break,
                mark @ (b'"' | b'\'') if bytes[at..].starts_with(&[mark; 3]) => {
                    self.long = Some(mark);
                    at += 3;
                    continue;
                }
                mark @ (b'"' | b'\'') => at += string_length(&bytes[at + 1..], mark),
                b'[' | b'{' => self.depth += 1,
                b']' | b'}' => self.depth = self.depth.saturating_sub(1),
                _ => {}
            }
            at += 1;
        }
    }

    fn inside(&self) -> bool {
        self.long.is_some() || self.depth > 0
    }
}

fn string_length(rest: &[u8], mark: u8) -> usize {
    let mut at = 0;
    while at < rest.len() && rest[at] != mark {
        at += if mark == b'"' && rest[at] == b'\\' { 2 } else { 1 };
    }
    at + 1
}

fn closing<'a>(rest: &'a str, close: &str) -> Option<(&'a str, &'a str)> {
    let bytes = rest.as_bytes();
    let mut at = 0;
    while at < bytes.len() {
        match bytes[at] {
            mark @ (b'"' | b'\'') => at += string_length(&bytes[at + 1..], mark),
            b']' => return rest[at..].strip_prefix(close).map(|after| (&rest[..at], after)),
            _ => {}
        }
        at += 1;
    }
    None
}

fn header(line: &str) -> Option<Kind> {
    let line = line.trim();
    let (rest, close, array) = match line.strip_prefix("[[") {
        Some(rest) => (rest, "]]", true),
        None => (line.strip_prefix('[')?, "]", false),
    };
    let (name, after) = closing(rest, close)?;
    let after = after.trim_start();
    let named = name.trim_start().starts_with(|first: char| first.is_alphanumeric() || "_\"'".contains(first));
    if !named || !(after.is_empty() || after.starts_with('#')) {
        return None;
    }
    let name = name.trim();
    if name == "hooks.state" || name.starts_with("hooks.state.") {
        return Some(Kind::Trust);
    }
    let parts: Vec<&str> = name.split('.').collect();
    Some(match parts.as_slice() {
        ["hooks", event] if array => Kind::Hook { event: (*event).to_owned(), child: false },
        ["hooks", event, "hooks"] if array => Kind::Hook { event: (*event).to_owned(), child: true },
        _ => Kind::Table,
    })
}

fn chunks(text: &str) -> Vec<Chunk<'_>> {
    let mut found: Vec<Chunk<'_>> = Vec::new();
    let mut region = Region::Free;
    let mut quote = Quote::default();
    let mut fresh = true;
    for line in text.split_inclusive('\n') {
        if !quote.inside() {
            let mark = line.trim();
            let old = OLD_BLOCKS.iter().find(|(begin, _)| *begin == mark);
            let ends = match region {
                Region::Ours => mark == END,
                Region::Old(end) => mark == end,
                Region::Free => false,
            };
            let marked = if mark == BEGIN {
                region = Region::Ours;
                Some(region)
            } else if let Some((_, end)) = old {
                region = Region::Old(end);
                Some(region)
            } else if ends {
                Some(std::mem::replace(&mut region, Region::Free))
            } else {
                if mark.starts_with("# BEGIN ") {
                    fresh |= region != Region::Free;
                    region = Region::Free;
                }
                None
            };
            if let Some(region) = marked {
                found.push(Chunk { region, kind: Kind::Mark, lines: vec![line] });
                fresh = true;
                continue;
            }
            if let Some(kind) = header(mark) {
                found.push(Chunk { region, kind, lines: vec![line] });
                fresh = false;
                continue;
            }
        }
        quote.pass(line);
        match found.last_mut() {
            Some(chunk) if !fresh => chunk.lines.push(line),
            _ => found.push(Chunk { region, kind: Kind::Text, lines: vec![line] }),
        }
        fresh = false;
    }
    found
}

fn says_nothing(line: &str) -> bool {
    let line = line.trim();
    line.is_empty() || line.starts_with('#')
}

fn own_length(lines: &[&str]) -> usize {
    let loose = lines.len() - lines.iter().rev().take_while(|line| says_nothing(line)).count();
    lines[loose..].iter().position(|line| line.trim_start().starts_with('#')).map_or(lines.len(), |at| loose + at)
}

fn mine(command: &str) -> bool {
    command.contains("fuyu") && LINES.iter().any(|line| command.contains(line))
}

fn old(command: &str) -> bool {
    OLD_MARKS.iter().any(|mark| command.contains(mark))
}

#[derive(Clone, Copy, PartialEq)]
enum Owner {
    Ours,
    Old,
}

fn owner(chunk: &Chunk<'_>) -> Option<Owner> {
    let text: String = chunk.lines.iter().filter(|line| !says_nothing(line)).copied().collect();
    if old(&text) {
        Some(Owner::Old)
    } else {
        mine(&text).then_some(Owner::Ours)
    }
}

fn owners(chunks: &[Chunk<'_>]) -> Vec<Option<Owner>> {
    let mut found: Vec<Option<Owner>> = vec![None; chunks.len()];
    for (at, chunk) in chunks.iter().enumerate() {
        let Kind::Hook { event, child } = &chunk.kind else { continue };
        if *child {
            found[at] = owner(chunk);
            continue;
        }
        let children: Vec<Option<Owner>> = chunks[at + 1..]
            .iter()
            .take_while(|next| matches!(&next.kind, Kind::Hook { event: other, child: true } if other == event))
            .map(owner)
            .collect();
        let bare = chunk.lines[1..].iter().all(|line| says_nothing(line) || line.trim_start().starts_with("matcher"));
        if bare && !children.is_empty() && children.iter().all(Option::is_some) {
            found[at] = children[0];
        }
    }
    found
}

#[derive(Default)]
struct Stripped<'a> {
    kept: Vec<&'a str>,
    at: Option<usize>,
    ours: Vec<&'a str>,
    trust: Vec<String>,
    taken: Vec<&'a str>,
    stray: bool,
    old: bool,
    crowded: bool,
}

fn strip(text: &str, take_old: bool) -> Stripped<'_> {
    let chunks = chunks(text);
    let owners = owners(&chunks);
    let mut out = Stripped::default();
    let mut holes: Vec<usize> = Vec::new();
    let mut group: Option<(usize, &str, bool)> = None;
    let mut headed = None;
    for (index, (chunk, owner)) in chunks.iter().zip(owners).enumerate() {
        if let Kind::Hook { event, child: false } = &chunk.kind {
            group = Some((index, event, owner == Some(Owner::Old)));
        }
        let inside_old = take_old && matches!(chunk.region, Region::Old(_));
        let own = own_length(&chunk.lines);
        let empty = chunk.kind == Kind::Text && chunk.lines.iter().all(|line| line.trim().is_empty());
        match (chunk.region, &chunk.kind, owner) {
            (Region::Ours, _, _) if empty => {}
            _ if empty && inside_old => out.taken.extend(&chunk.lines),
            (Region::Ours, Kind::Mark, _) => {
                out.at.get_or_insert(out.kept.len());
                if !take_old {
                    holes.push(out.kept.len());
                }
            }
            (Region::Old(_), Kind::Mark, _) if take_old => {
                out.old = true;
                holes.push(out.kept.len());
                out.taken.extend(&chunk.lines);
            }
            (Region::Ours, Kind::Trust, _) => out.trust.push(chunk.lines[..own].concat().trim_end().to_owned()),
            (_, Kind::Trust, _) if inside_old => out.taken.extend(&chunk.lines[..own]),
            (region, _, Some(Owner::Ours)) => {
                out.stray |= region != Region::Ours;
                out.ours.extend(&chunk.lines[..own]);
            }
            (_, _, Some(Owner::Old)) if take_old => {
                out.old = true;
                if let Kind::Hook { event, child: true } = &chunk.kind
                    && let Some((parent, of, false)) = group
                    && of == event
                    && headed != Some(parent)
                {
                    headed = Some(parent);
                    out.taken.extend(chunks[parent].lines.iter().filter(|line| !says_nothing(line)));
                }
                out.taken.extend(&chunk.lines[..own]);
            }
            (region, _, _) => {
                out.crowded |= region == Region::Ours && !chunk.lines.iter().all(|line| says_nothing(line));
                out.kept.extend(&chunk.lines);
                continue;
            }
        }
        if chunk.kind != Kind::Mark {
            out.kept.extend(&chunk.lines[own..]);
        }
    }
    holes.dedup();
    for hole in holes.into_iter().rev() {
        let blank = |line: Option<&&str>| line.is_none_or(|line| line.trim().is_empty());
        if hole > 0 && blank(out.kept.get(hole - 1)) && blank(out.kept.get(hole)) {
            out.kept.remove(hole - 1);
            out.at = out.at.map(|at| if at >= hole { at - 1 } else { at });
        }
    }
    out
}

fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for ch in text.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            ch if ch.is_control() => out.push_str(&format!("\\u{:04x}", u32::from(ch))),
            ch => out.push(ch),
        }
    }
    out.push('"');
    out
}

fn body(commands: &Commands) -> Vec<String> {
    let mut lines = Vec::new();
    for (event, approval, timeout, background) in WANTED {
        let command = quoted(if approval { &commands.approval } else { &commands.status });
        if !lines.is_empty() {
            lines.push(String::new());
        }
        lines.extend([format!("[[hooks.{event}]]"), String::new(), format!("[[hooks.{event}.hooks]]")]);
        lines.push("type = \"command\"".to_owned());
        lines.extend([format!("command = {command}"), format!("command_windows = {command}")]);
        lines.push(format!("timeout = {timeout}"));
        if background {
            lines.push("async = true".to_owned());
        }
    }
    lines
}

fn meaning<'a>(lines: impl Iterator<Item = &'a str>) -> Vec<&'a str> {
    lines.map(str::trim).filter(|line| !says_nothing(line)).collect()
}

type Table = Map<String, Value>;

fn outline(text: &str) -> Option<(Table, Vec<(String, Value)>)> {
    let mut table = toml_table(text.trim_start_matches('\u{feff}'))?;
    let mut others = Vec::new();
    if let Some(Value::Object(hooks)) = table.remove("hooks") {
        for (event, groups) in hooks.iter().filter(|(event, _)| *event != "state") {
            for group in groups.as_array().into_iter().flatten() {
                for hook in group.get("hooks").and_then(Value::as_array).into_iter().flatten() {
                    let command = hook.get("command").and_then(Value::as_str).unwrap_or_default();
                    if !mine(command) && !old(command) {
                        others.push((event.clone(), hook.clone()));
                    }
                }
            }
        }
    }
    Some((table, others))
}

fn told(text: &str) -> Option<(Table, Vec<String>, Vec<&str>)> {
    let mut table = toml_table(bom(text).1)?;
    let mut hooks = Vec::new();
    if let Some(Value::Object(events)) = table.remove("hooks") {
        for (event, groups) in events {
            let Value::Array(groups) = groups else {
                hooks.push(format!("{event} {groups}"));
                continue;
            };
            for mut group in groups {
                match group.as_object_mut().and_then(|group| group.remove("hooks")) {
                    Some(Value::Array(inner)) => hooks.extend(inner.iter().map(|hook| format!("{event} {group} {hook}"))),
                    inner => hooks.push(format!("{event} {group} {inner:?}")),
                }
            }
        }
    }
    sort_few(&mut hooks, String::cmp);
    let mut notes: Vec<&str> = text.lines().map(str::trim).filter(|line| line.starts_with('#')).collect();
    sort_few(&mut notes, Ord::cmp);
    Some((table, hooks, notes))
}

pub fn alike(one: &str, other: &str) -> bool {
    told(one).is_some_and(|one| told(other) == Some(one))
}

fn newline(text: &str) -> &'static str {
    if text.contains("\r\n") { "\r\n" } else { "\n" }
}

fn place(kept: &[&str]) -> Option<usize> {
    let mut quote = Quote::default();
    let mut headers = Vec::new();
    for (at, line) in kept.iter().enumerate() {
        if !quote.inside()
            && let Some(kind) = header(line)
        {
            headers.push((at, matches!(kind, Kind::Hook { .. } | Kind::Trust)));
            continue;
        }
        quote.pass(line);
    }
    let after = headers.iter().rposition(|(_, hooks)| *hooks).map_or(0, |last| last + 1);
    let mut at = headers.get(after)?.0;
    while at > 0 && kept[at - 1].trim_start().starts_with('#') {
        at -= 1;
    }
    Some(at)
}

fn bom(text: &str) -> (&str, &str) {
    text.split_at(text.len() - text.trim_start_matches('\u{feff}').len())
}

pub fn install(content: &str, commands: &Commands) -> Result<Installed, String> {
    let (mark, text) = bom(content);
    let found = strip(text, true);
    let newline = newline(text);
    let mut lines = vec![BEGIN.to_owned()];
    lines.extend(body(commands));
    for table in &found.trust {
        lines.push(String::new());
        lines.extend(table.lines().map(str::to_owned));
    }
    lines.push(END.to_owned());
    let block: String = lines.iter().map(|line| format!("{line}{newline}")).collect();
    let at = found.at.or_else(|| place(&found.kept));
    let next = match at {
        Some(at) => {
            let (before, after) = (found.kept[..at].concat(), found.kept[at..].concat());
            let apart = if found.at.is_some() || after.is_empty() { "" } else { newline };
            format!("{mark}{before}{block}{apart}{after}")
        }
        None => {
            let before = found.kept.concat();
            let gap = match before.as_str() {
                "" => String::new(),
                before if before.ends_with('\n') => newline.to_owned(),
                _ => newline.repeat(2),
            };
            format!("{mark}{before}{gap}{block}")
        }
    };
    let plain = outline(&found.kept.concat()).ok_or(BROKEN)?;
    let made = outline(&next).ok_or(REFUSED)?;
    if made != plain || outline(text).is_some_and(|was| was != plain) {
        return Err(BROKEN.to_owned());
    }
    if strip(&next, true).at.is_none() {
        return Err(BROKEN.to_owned());
    }
    let taken = found.taken.concat();
    Ok(Installed { content: next, taken: Some(taken).filter(|taken| !taken.is_empty()).into_iter().collect() })
}

pub fn inspect(content: &str, commands: &Commands) -> Seen {
    let (_, text) = bom(content);
    let found = strip(text, true);
    let seen = |found| Seen { found, crowded: false };
    if found.old {
        return seen(Found::Old);
    }
    if found.at.is_some() {
        let expected = body(commands);
        let same = meaning(found.ours.iter().copied()) == meaning(expected.iter().map(String::as_str));
        let closed = text.lines().any(|line| line.trim() == END);
        if same && closed && !found.stray && outline(text).is_some() {
            return Seen { found: Found::Ours, crowded: found.crowded };
        }
        return seen(Found::Partial);
    }
    if found.stray {
        return seen(Found::Partial);
    }
    if outline(text).is_none() {
        return seen(Found::Broken);
    }
    match install(content, commands) {
        Ok(_) => seen(Found::Missing),
        Err(reason) if reason == REFUSED => seen(Found::Refused),
        Err(_) => seen(Found::Broken),
    }
}

pub fn old_parts(content: &str) -> Vec<String> {
    let taken = strip(bom(content).1, true).taken.concat();
    Some(taken).filter(|taken| !taken.is_empty()).into_iter().collect()
}

pub fn remove(content: &str, give_back: &[String]) -> Result<String, String> {
    let (mark, text) = bom(content);
    let found = strip(text, false);
    let newline = newline(text);
    let mut next = text.to_owned();
    if found.at.is_some() || found.stray {
        next = found.kept.concat();
        let made = outline(&next).ok_or(BROKEN)?;
        if outline(text).is_some_and(|was| was != made) {
            return Err(BROKEN.to_owned());
        }
    }
    let there = OLD_BLOCKS.iter().any(|(begin, _)| next.contains(begin)) || old(&next);
    if !there && !give_back.is_empty() {
        let gap = if next.is_empty() { "" } else { newline };
        next = format!("{next}{gap}{}", give_back.concat());
    }
    Ok(format!("{mark}{next}"))
}

#[cfg(test)]
mod tests;
