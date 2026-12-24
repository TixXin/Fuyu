use fuyu_plugin::{
    Env, Node,
    view::{Tone, code, diff, markdown, text},
};
use serde_json::Value;

use crate::{card::Card, hook::shown};

const EDITS: usize = 10;
const LETTERS: usize = 16_000;
const LINES: usize = 400;

struct Room {
    letters: usize,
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

fn change(room: &mut Room, path: &str, edit: &Value) -> Node {
    let side = |key: &str| edit[key].as_str().unwrap_or_default();
    let (before, after) = (room.keep(side("old_string"), LINES / 2), room.keep(side("new_string"), LINES / 2));
    diff(before, after).name(shown(path)).language(language(path)).into()
}

pub fn detail(env: &Env, card: &Card) -> (Vec<Node>, bool) {
    let tool = card.body.tool_name.as_str();
    let input = &card.body.tool_input;
    let field = |key: &str| input[key].as_str().filter(|value| !value.is_empty());
    let mut room = Room { letters: LETTERS, cut: false };
    let mut nodes: Vec<Node> = Vec::new();
    let edits = input["edits"].as_array().filter(|edits| !edits.is_empty());
    match (tool, field("command"), field("file_path")) {
        ("Bash" | "PowerShell", Some(command), _) => {
            nodes.push(code(room.keep(command, LINES)).language(tool.to_ascii_lowercase()).into());
        }
        ("Edit", _, Some(path)) => {
            nodes.push(change(&mut room, path, input));
            if input["replace_all"] == true {
                nodes.push(text(env.t("card.replaceAll")).tone(Tone::Warn).into());
            }
        }
        ("MultiEdit", _, Some(path)) if edits.is_some() => {
            let edits = edits.into_iter().flatten();
            room.cut |= input["edits"].as_array().is_some_and(|edits| edits.len() > EDITS);
            nodes.extend(edits.take(EDITS).map(|edit| change(&mut room, path, edit)));
        }
        ("Write", _, Some(path)) => {
            nodes.push(text(shown(path)).bold().into());
            let content = room.keep(field("content").unwrap_or_default(), LINES);
            nodes.push(code(content).language(language(path)).into());
        }
        _ => match field("plan").filter(|_| tool == "ExitPlanMode") {
            Some(plan) => nodes.push(markdown(room.keep(plan, LINES)).into()),
            None => {
                let all = serde_json::to_string_pretty(input).unwrap_or_default();
                nodes.push(code(room.keep(&all, LINES)).language("json").into());
            }
        },
    }
    if room.cut {
        nodes.push(text(env.t("card.truncated")).tone(Tone::Warn).into());
    }
    (nodes, room.cut)
}
