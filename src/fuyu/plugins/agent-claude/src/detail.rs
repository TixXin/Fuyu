use fuyu_plugin::{
    Env, Node,
    view::{Tone, code, diff, markdown, text},
};
use serde_json::Value;

use crate::{
    card::Card,
    hook::{card_text, shown},
};

const EDITS: usize = 10;

struct Cut(bool);

impl Cut {
    fn keep(&mut self, value: &str) -> String {
        let (kept, cut) = card_text(&shown(&value.replace("\r\n", "\n")));
        self.0 |= cut;
        kept
    }
}

fn language(path: &str) -> &str {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    name.rsplit_once('.').map_or("", |(_, extension)| extension)
}

fn change(cut: &mut Cut, path: &str, edit: &Value) -> Node {
    let side = |key: &str| edit[key].as_str().unwrap_or_default();
    let (before, after) = (cut.keep(side("old_string")), cut.keep(side("new_string")));
    diff(before, after).name(shown(path)).language(language(path)).into()
}

pub fn detail(env: &Env, card: &Card) -> Vec<Node> {
    let tool = card.body.tool_name.as_str();
    let input = &card.body.tool_input;
    let field = |key: &str| input[key].as_str().filter(|value| !value.is_empty());
    let mut cut = Cut(false);
    let mut nodes: Vec<Node> = Vec::new();
    let edits = input["edits"].as_array().filter(|edits| !edits.is_empty());
    match (tool, field("command"), field("file_path")) {
        ("Bash" | "PowerShell", Some(command), _) => {
            nodes.push(code(cut.keep(command)).language(tool.to_ascii_lowercase()).into());
        }
        ("Edit", _, Some(path)) => {
            nodes.push(change(&mut cut, path, input));
            if input["replace_all"] == true {
                nodes.push(text(env.t("card.replaceAll")).tone(Tone::Warn).into());
            }
        }
        ("MultiEdit", _, Some(path)) if edits.is_some() => {
            let edits = edits.into_iter().flatten();
            cut.0 |= input["edits"].as_array().is_some_and(|edits| edits.len() > EDITS);
            nodes.extend(edits.take(EDITS).map(|edit| change(&mut cut, path, edit)));
        }
        ("Write", _, Some(path)) => {
            nodes.push(text(shown(path)).bold().into());
            let content = cut.keep(field("content").unwrap_or_default());
            nodes.push(code(content).language(language(path)).into());
        }
        _ => match field("plan").filter(|_| tool == "ExitPlanMode") {
            Some(plan) => nodes.push(markdown(cut.keep(plan)).into()),
            None => nodes.push(code(cut.keep(&card.text())).into()),
        },
    }
    if cut.0 {
        nodes.push(text(env.t("card.truncated")).tone(Tone::Warn).into());
    }
    nodes
}
