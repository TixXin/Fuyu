use fuyu_plugin::{
    Env, Node,
    view::{Tone, code, diff, markdown, text},
};
use serde_json::Value;

use fuyu_libs_agents::text::{cut, replaces, shown};

use super::{Card, links::links};

const EDITS: usize = 10;
const LETTERS: usize = 16_000;
const LINES: usize = 400;
const SCREEN: usize = 10;
const COLUMNS: usize = 40;
const GRANTS: usize = 20;

fn rows(text: &str) -> usize {
    let width = |line: &str| line.chars().map(|ch| if ch.is_ascii() { 1 } else { 2 }).sum::<usize>();
    text.trim_end_matches('\n').split('\n').map(|line| width(line).div_ceil(COLUMNS).max(1)).sum()
}

struct Room {
    letters: usize,
    rows: usize,
    cut: bool,
}

impl Room {
    fn keep(&mut self, value: &str, lines: usize) -> String {
        let value = shown(&value.replace("\r\n", "\n"));
        let mut end = value.match_indices('\n').nth(lines - 1).map_or(value.len(), |(at, _)| at);
        if let Some((at, _)) = value.char_indices().nth(self.letters) {
            end = end.min(at);
        }
        self.letters -= value[..end].chars().count();
        self.rows += rows(&value[..end]);
        if value[end..].trim().is_empty() {
            return value[..end].to_owned();
        }
        self.cut = true;
        format!("{}…", &value[..end])
    }
}

fn language(path: &str) -> &str {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    name.rsplit_once('.').map_or("", |(_, extension)| extension)
}

fn targets(env: &Env, room: &mut Room, plan: &str, misleading: bool) -> Option<Node> {
    let key = if misleading { "card.misleading" } else { "card.link" };
    let lines: Vec<String> = links(plan)
        .into_iter()
        .filter(|link| link.misleading == misleading)
        .map(|link| env.tf(key, &[("text", &link.text), ("target", &link.target)]))
        .collect();
    let tone = if misleading { Tone::Danger } else { Tone::Dim };
    (!lines.is_empty()).then(|| text(room.keep(&lines.join("\n"), LINES)).tone(tone).into())
}

fn options(env: &Env, room: &mut Room, input: &Value) -> Vec<Node> {
    let mut lines: Vec<Node> = Vec::new();
    for (key, value) in input.as_object().into_iter().flatten() {
        if matches!(key.as_str(), "command" | "description") || matches!(value, Value::Null | Value::Bool(false)) {
            continue;
        }
        let (words, tone) = match (key.as_str(), value) {
            ("dangerouslyDisableSandbox", Value::Bool(true)) => (env.t("card.noSandbox").to_owned(), Tone::Danger),
            ("run_in_background", Value::Bool(true)) => (env.t("card.background").to_owned(), Tone::Warn),
            ("timeout", Value::Number(ms)) => (env.tf("card.timeout", &[("ms", ms)]), Tone::Warn),
            _ => (param(env, room, key, value), Tone::Warn),
        };
        lines.push(text(words).tone(tone).into());
    }
    lines
}

fn param(env: &Env, room: &mut Room, key: &str, value: &Value) -> String {
    let value = value.as_str().map_or_else(|| value.to_string(), str::to_owned);
    let (key, value) = (cut(&shown(key), 40).0, room.keep(&value, 3));
    env.tf("card.param", &[("key", &key), ("value", &value)])
}

fn granted(value: &Value) -> Option<Vec<(&str, &str)>> {
    let pair = |one: &Value| one.as_object().is_some_and(|fields| fields.len() == 2);
    value
        .as_array()?
        .iter()
        .map(|one| pair(one).then(|| Some((one["tool"].as_str()?, one["prompt"].as_str()?))).flatten())
        .collect()
}

fn grants(env: &Env, room: &mut Room, input: &Value) -> Vec<Node> {
    let mut lines: Vec<String> = Vec::new();
    for (key, value) in input.as_object().into_iter().flatten() {
        let nothing = matches!(value, Value::Null | Value::Bool(false)) || value.as_array().is_some_and(Vec::is_empty);
        if matches!(key.as_str(), "plan" | "planFilePath") || nothing {
            continue;
        }
        match granted(value).filter(|_| key == "allowedPrompts") {
            Some(granted) => {
                room.cut |= granted.len() > GRANTS;
                for (tool, prompt) in granted.into_iter().take(GRANTS) {
                    let (tool, prompt) = (cut(&shown(tool), 40).0, room.keep(prompt, 3));
                    lines.push(env.tf("card.granted", &[("tool", &tool), ("prompt", &prompt)]));
                }
            }
            None => lines.push(param(env, room, key, value)),
        }
    }
    lines.into_iter().map(|line| text(line).tone(Tone::Warn).into()).collect()
}

fn change(room: &mut Room, path: &str, edit: &Value) -> Node {
    let side = |key: &str| edit[key].as_str().unwrap_or_default();
    let (before, after) = (room.keep(side("old_string"), LINES / 2), room.keep(side("new_string"), LINES / 2));
    diff(before, after).name(shown(path)).language(language(path)).into()
}

pub fn detail(env: &Env, card: &Card) -> (Vec<Node>, bool) {
    let tool = card.asked.tool.as_str();
    let input = &card.input;
    let field = |key: &str| input[key].as_str().filter(|value| !value.is_empty());
    let mut room = Room { letters: LETTERS, rows: 0, cut: false };
    let mut head: Vec<Node> = Vec::new();
    let mut nodes: Vec<Node> = Vec::new();
    let edits = input["edits"].as_array().filter(|edits| !edits.is_empty());
    match (tool, field("command"), field("file_path")) {
        ("apply_patch", Some(patch), _) => nodes.push(code(room.keep(patch, LINES)).language("diff").into()),
        (_, Some(command), None) => {
            let language = if tool == "PowerShell" { "powershell" } else { "bash" };
            nodes.push(code(room.keep(command, LINES)).language(language).into());
            let before = room.rows;
            head = options(env, &mut room, input);
            room.rows = before;
        }
        ("Edit", _, Some(path)) if replaces(input) => {
            nodes.push(change(&mut room, path, input));
            if input["replace_all"] == true {
                head.push(text(env.t("card.replaceAll")).tone(Tone::Warn).into());
            }
        }
        ("MultiEdit", _, Some(path)) if edits.is_some_and(|edits| edits.iter().all(replaces)) => {
            let edits = edits.into_iter().flatten();
            room.cut |= input["edits"].as_array().is_some_and(|edits| edits.len() > EDITS);
            nodes.extend(edits.take(EDITS).map(|edit| change(&mut room, path, edit)));
        }
        ("Write", _, Some(path)) if input["content"].is_string() => {
            nodes.push(text(shown(path)).bold().into());
            let content = room.keep(field("content").unwrap_or_default(), LINES);
            nodes.push(code(content).language(language(path)).into());
        }
        _ => match field("plan").filter(|_| tool == "ExitPlanMode") {
            Some(plan) => {
                head = grants(env, &mut room, input);
                room.rows = 0;
                if plan.contains("]:") {
                    nodes.push(code(room.keep(plan, LINES)).language("markdown").into());
                } else {
                    nodes.push(markdown(room.keep(plan, LINES)).into());
                    head.extend(targets(env, &mut room, plan, true));
                    nodes.extend(targets(env, &mut room, plan, false));
                }
            }
            None => {
                let all = serde_json::to_string_pretty(input).unwrap_or_default();
                nodes.push(code(room.keep(&all, LINES)).language("json").into());
            }
        },
    }
    if !card.asked.reason.is_empty() {
        head.push(text(room.keep(&card.asked.reason, LINES)).dim().into());
    }
    if room.rows + head.len() > SCREEN {
        head.insert(0, text(env.tf("card.scroll", &[("count", &room.rows)])).tone(Tone::Warn).bold().into());
    }
    if room.cut {
        head.push(text(env.t("card.truncated")).tone(Tone::Warn).into());
    }
    head.append(&mut nodes);
    (head, room.cut)
}
