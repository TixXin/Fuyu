use std::collections::HashMap;

use fuyu_view::{Button, Node};
use gpui::SharedString;

fn button_identity(button: &Button) -> String {
    format!("button:{}:{}:{}", button.on.0, button.label, button.name)
}

fn identity(node: &Node) -> String {
    match node {
        Node::Stack(made) if !made.key.is_empty() => format!("stack:{}", made.key),
        Node::Stack(made) => format!("stack:{}:{}", made.on.0, made.title),
        Node::Button(made) => button_identity(made),
        Node::Toggle(made) => format!("toggle:{}:{}", made.on.0, made.label),
        Node::Choice(made) => format!("choice:{}:{}", made.on.0, made.name),
        Node::Select(made) => format!("select:{}:{}", made.on.0, made.name),
        Node::Slider(made) => format!("slider:{}:{}", made.on.0, made.name),
        Node::Tabs(made) => format!("tabs:{}", made.on.0),
        Node::Progress(made) => format!("progress:{}", made.name),
        Node::Text(_) => "text".to_owned(),
        Node::TimeText(_) => "time".to_owned(),
        Node::Icon(_) => "icon".to_owned(),
        Node::Badge(_) => "badge".to_owned(),
        Node::Empty(_) => "empty".to_owned(),
        Node::Input(made) => format!("input:{}", made.key),
        Node::Form(made) => format!("form:{}", made.on.0),
        Node::List(made) => format!("list:{}", made.id),
        Node::Metric(_) => "metric".to_owned(),
        Node::Image(made) => format!("image:{}:{}", made.asset, made.name),
        Node::Menu(made) => format!("menu:{}:{}", made.name, made.label),
        Node::Popover(made) => format!("popover:{}", made.name),
        Node::Toast(made) => format!("toast:{}", made.id),
        Node::Textarea(made) => format!("textarea:{}", made.key),
        Node::Viewer(made) => format!("viewer:{}", made.name),
        Node::Code(_) => "code".to_owned(),
        Node::Diff(made) => format!("diff:{}", made.name),
        Node::Markdown(_) => "markdown".to_owned(),
        Node::Table(made) => format!("table:{}", made.id),
        Node::Timeline(made) => format!("timeline:{}", made.id),
        Node::Calendar(made) => format!("calendar:{}", made.name),
        Node::Canvas(made) => format!("canvas:{}", made.name),
        Node::Chat(made) => format!("chat:{}", made.id),
        Node::Sprite(made) => format!("sprite:{}", made.name),
        Node::Chart(made) => format!("chart:{}", made.name),
        Node::Waveform(made) => format!("waveform:{}", made.name),
        Node::TimedText(made) => format!("timed:{}", made.name),
        Node::Preview(made) => format!("preview:{}", made.name),
        _ => "unknown".to_owned(),
    }
}

fn apart(slot: &str, identities: impl Iterator<Item = String>) -> Vec<SharedString> {
    let mut seen = HashMap::<String, usize>::new();
    identities
        .map(|identity| {
            let times = seen.entry(identity.clone()).or_default();
            *times += 1;
            format!("{slot}{identity}#{times}").into()
        })
        .collect()
}

pub(crate) fn names(slot: &str, nodes: &[Node]) -> Vec<SharedString> {
    apart(slot, nodes.iter().map(identity))
}

pub(crate) fn button_names(slot: &str, buttons: &[Button]) -> Vec<SharedString> {
    apart(slot, buttons.iter().map(button_identity))
}
