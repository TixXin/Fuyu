use fuyu_plugin::sort_few;
use fuyu_libs_agents::{Found, Quote, heading, toml_table};
use serde_json::{Map, Value};

pub const BEGIN: &str = "# BEGIN fuyu next hooks";
pub const END: &str = "# END fuyu next hooks";
const OLD_BLOCKS: [(&str, &str); 2] = [
    ("# BEGIN Fuyu Agent Status Hooks (Kimi Code)", "# END Fuyu Agent Status Hooks (Kimi Code)"),
    ("# BEGIN FocuSD Agent Status Hooks (Kimi Code)", "# END FocuSD Agent Status Hooks (Kimi Code)"),
];
const OLD_MARKS: [&str; 2] = ["fuyu-agent-", "focusd-agent-"];
const LINE: &str = "relay status kimiCode";
const BROKEN: &str = "config.toml is not TOML that can be edited safely";
const REFUSED: &str = "config.toml writes hooks as an inline array or table, so [[hooks]] tables cannot be added to it";

const WANTED: [(&str, u32); 8] = [
    ("SessionStart", 5),
    ("UserPromptSubmit", 5),
    ("PermissionRequest", 5),
    ("PermissionResult", 5),
    ("Stop", 10),
    ("StopFailure", 10),
    ("Interrupt", 10),
    ("SessionEnd", 5),
];

pub const HOOKS: usize = WANTED.len();

pub struct Installed {
    pub content: String,
    pub taken: Vec<String>,
}

#[derive(Clone, Copy, PartialEq)]
enum Region {
    Free,
    Ours,
    Old(&'static str),
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Mark,
    Text,
    Hook,
    Table,
}

struct Chunk<'a> {
    region: Region,
    kind: Kind,
    lines: Vec<&'a str>,
}

fn header(line: &str) -> Option<Kind> {
    let (name, listed) = heading(line)?;
    Some(if listed && name == "hooks" { Kind::Hook } else { Kind::Table })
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
    command.contains("fuyu") && command.contains(LINE)
}

fn old(command: &str) -> bool {
    OLD_MARKS.iter().any(|mark| command.contains(mark))
}

fn command_in(lines: &[&str]) -> String {
    let parsed = parse(&lines.concat());
    let hook = parsed.as_ref().and_then(|table| table.get("hooks")?.as_array()?.first());
    hook.map(command_of).unwrap_or_default().to_owned()
}

#[derive(Default)]
struct Stripped<'a> {
    kept: Vec<&'a str>,
    ours: bool,
    taken: Vec<&'a str>,
}

fn strip(text: &str, take_old: bool) -> Stripped<'_> {
    let mut out = Stripped::default();
    let mut holes: Vec<usize> = Vec::new();
    for chunk in chunks(text) {
        let said = if chunk.kind == Kind::Hook { command_in(&chunk.lines) } else { String::new() };
        let inside_old = take_old && matches!(chunk.region, Region::Old(_));
        let own = own_length(&chunk.lines);
        let blank = chunk.kind == Kind::Text && chunk.lines.iter().all(|line| line.trim().is_empty());
        if blank && chunk.region == Region::Ours {
            continue;
        }
        if blank && inside_old {
            out.taken.extend(&chunk.lines);
            continue;
        }
        if chunk.kind == Kind::Mark && chunk.region == Region::Ours {
            out.ours = true;
            holes.push(out.kept.len());
        } else if chunk.kind == Kind::Mark && inside_old {
            holes.push(out.kept.len());
            out.taken.extend(&chunk.lines);
        } else if old(&said) && take_old {
            out.taken.extend(&chunk.lines[..own]);
            out.kept.extend(&chunk.lines[own..]);
        } else if mine(&said) && !old(&said) {
            out.ours = true;
            out.kept.extend(&chunk.lines[own..]);
        } else {
            out.kept.extend(&chunk.lines);
        }
    }
    holes.dedup();
    for hole in holes.into_iter().rev() {
        let blank = |line: Option<&&str>| line.is_none_or(|line| line.trim().is_empty());
        if hole > 0 && blank(out.kept.get(hole - 1)) && blank(out.kept.get(hole)) {
            out.kept.remove(hole - 1);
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

fn body(command: &str) -> Vec<String> {
    let command = quoted(command);
    let mut lines = Vec::new();
    for (event, timeout) in WANTED {
        if !lines.is_empty() {
            lines.push(String::new());
        }
        lines.push("[[hooks]]".to_owned());
        lines.push(format!("event = \"{event}\""));
        lines.push(format!("command = {command}"));
        lines.push(format!("timeout = {timeout}"));
    }
    lines
}

fn bom(text: &str) -> (&str, &str) {
    text.split_at(text.len() - text.trim_start_matches('\u{feff}').len())
}

fn newline(text: &str) -> &'static str {
    if text.contains("\r\n") { "\r\n" } else { "\n" }
}

type Table = Map<String, Value>;

fn parse(text: &str) -> Option<Table> {
    toml_table(bom(text).1)
}

fn command_of(hook: &Value) -> &str {
    hook.get("command").and_then(Value::as_str).unwrap_or_default()
}

fn holds(text: &str, what: fn(&str) -> bool) -> bool {
    let hooks = parse(text).and_then(|mut table| table.remove("hooks"));
    hooks.as_ref().and_then(Value::as_array).is_some_and(|hooks| hooks.iter().any(|hook| what(command_of(hook))))
}

fn outline(text: &str) -> Option<(Table, Vec<Value>)> {
    let mut table = parse(text)?;
    let others = match table.remove("hooks") {
        None => Vec::new(),
        Some(Value::Array(hooks)) => hooks.into_iter().filter(|hook| !mine(command_of(hook)) && !old(command_of(hook))).collect(),
        Some(other) => vec![other],
    };
    Some((table, others))
}

fn told(text: &str) -> Option<(Table, Vec<Value>, Vec<&str>)> {
    let mut table = parse(text)?;
    let hooks = match table.remove("hooks") {
        None => Vec::new(),
        Some(Value::Array(hooks)) => hooks,
        Some(other) => vec![other],
    };
    let mut notes: Vec<&str> = text.lines().map(str::trim).filter(|line| line.starts_with('#')).collect();
    sort_few(&mut notes, Ord::cmp);
    Some((table, hooks, notes))
}

pub fn alike(one: &str, other: &str) -> bool {
    let (Some(one), Some(mut other)) = (told(one), told(other)) else { return false };
    one.0 == other.0
        && one.2 == other.2
        && one.1.len() == other.1.len()
        && one.1.iter().all(|hook| other.1.iter().position(|left| left == hook).map(|at| other.1.swap_remove(at)).is_some())
}

pub fn install(content: &str, command: &str) -> Result<Installed, String> {
    let (mark, text) = bom(content);
    let found = strip(text, true);
    let newline = newline(text);
    let mut lines = vec![BEGIN.to_owned()];
    lines.extend(body(command));
    lines.push(END.to_owned());
    let block: String = lines.iter().map(|line| format!("{line}{newline}")).collect();
    let before = found.kept.concat();
    let gap = match before.as_str() {
        "" => String::new(),
        before if before.ends_with('\n') => newline.to_owned(),
        _ => newline.repeat(2),
    };
    let next = format!("{mark}{before}{gap}{block}");
    let plain = outline(&before).ok_or(BROKEN)?;
    let made = outline(&next).ok_or(REFUSED)?;
    if made != plain || outline(text).is_some_and(|was| was != plain) {
        return Err(BROKEN.to_owned());
    }
    let again = strip(&next, true);
    if !again.ours || holds(&again.kept.concat(), mine) {
        return Err(BROKEN.to_owned());
    }
    let taken = found.taken.concat();
    Ok(Installed { content: next, taken: Some(taken).filter(|taken| !taken.is_empty()).into_iter().collect() })
}

pub fn inspect(content: &str, command: &str) -> Found {
    let text = bom(content).1;
    let Some(table) = parse(text) else { return Found::Broken };
    let hooks = match table.get("hooks") {
        None => &[][..],
        Some(Value::Array(hooks)) => hooks,
        Some(_) => return Found::Refused,
    };
    let marked = text.lines().any(|line| OLD_BLOCKS.iter().any(|(begin, _)| line.trim() == *begin));
    if marked || hooks.iter().any(|hook| old(command_of(hook))) {
        return Found::Old;
    }
    let mut ours: Vec<(&str, &str, i64)> = hooks
        .iter()
        .filter(|hook| mine(command_of(hook)))
        .map(|hook| {
            let event = hook.get("event").and_then(Value::as_str).unwrap_or_default();
            let timeout = hook.get("timeout").and_then(Value::as_i64).unwrap_or_default();
            (event, command_of(hook), timeout)
        })
        .collect();
    if ours.is_empty() {
        return match install(content, command) {
            Ok(_) => Found::Missing,
            Err(reason) if reason == REFUSED => Found::Refused,
            Err(_) => Found::Broken,
        };
    }
    let mut wanted: Vec<(&str, &str, i64)> =
        WANTED.iter().map(|(event, timeout)| (*event, command, i64::from(*timeout))).collect();
    sort_few(&mut ours, Ord::cmp);
    sort_few(&mut wanted, Ord::cmp);
    if ours == wanted { Found::Ours } else { Found::Partial }
}

pub fn old_parts(content: &str) -> Vec<String> {
    let taken = strip(bom(content).1, true).taken.concat();
    Some(taken).filter(|taken| !taken.is_empty()).into_iter().collect()
}

pub fn remove(content: &str, give_back: &[String]) -> Result<String, String> {
    let (mark, text) = bom(content);
    let found = strip(text, false);
    if parse(text).is_none() && (found.ours || !give_back.is_empty()) {
        return Err(BROKEN.to_owned());
    }
    let newline = newline(text);
    let mut next = text.to_owned();
    if found.ours {
        next = found.kept.concat();
        let made = outline(&next).ok_or(BROKEN)?;
        if outline(text).is_some_and(|was| was != made) {
            return Err(BROKEN.to_owned());
        }
    }
    let marked = next.lines().any(|line| OLD_BLOCKS.iter().any(|(begin, _)| line.trim() == *begin));
    let there = marked || holds(&next, old);
    if !there && !give_back.is_empty() {
        let gap = if next.is_empty() { "" } else { newline };
        next = format!("{next}{gap}{}", give_back.concat());
    }
    Ok(format!("{mark}{next}"))
}

#[cfg(test)]
mod tests;
