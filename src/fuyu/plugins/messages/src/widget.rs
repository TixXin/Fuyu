use fuyu_plugin::view::{Align, Button, Node, Size, Tone, column, icon, text};
use fuyu_plugin::Env;

use crate::feed::count_text;
use crate::{Act, MessagesPlugin};

const NAMED: usize = 2;

pub fn widget(plugin: &MessagesPlugin, env: &Env) -> Node {
    let mut sources: Vec<(String, crate::book::Unread)> = plugin
        .sources_on(env)
        .into_iter()
        .map(|id| {
            let unread = plugin.book.unread(&id);
            (id, unread)
        })
        .filter(|(_, unread)| unread.any())
        .collect();
    sources.sort_by_key(|(_, unread)| std::cmp::Reverse(unread.count));
    let all = plugin.book.all_unread();
    if sources.is_empty() {
        let words = env.t("widget.none");
        let parts = [
            Node::from(icon("message-circle").tone(Tone::Dim)),
            text(words).dim().size(Size::S).lines(2).into(),
        ];
        return column(parts)
            .align(Align::Center)
            .grow()
            .on(Act::Show(None), words)
            .into();
    }
    let mut parts: Vec<Node> = Vec::new();
    if all.count > 0 {
        parts.push(text(count_text(all)).bold().size(Size::Xl).into());
    }
    let line = |(id, unread): &(String, crate::book::Unread)| {
        let name = plugin.name(id, env);
        let words = if unread.count > 0 {
            format!("{name} {}", count_text(*unread))
        } else {
            env.tf("widget.new", &[("source", &name)])
        };
        Node::from(text(words).dim().size(Size::S).lines(1))
    };
    parts.extend(sources.iter().take(NAMED).map(line));
    let said = if all.count > 0 {
        env.tf("bar.unread", &[("n", &all.count)])
    } else {
        env.tf("widget.new", &[("source", &plugin.name(&sources[0].0, env))])
    };
    let first = (sources.len() == 1).then(|| sources[0].0.clone());
    column(parts)
        .align(Align::Center)
        .grow()
        .on(Act::Show(first), said)
        .into()
}

pub fn bell(plugin: &MessagesPlugin, env: &Env) -> Node {
    let all = plugin.book.all_unread();
    let name = match all.count {
        0 if all.pending => env.t("item.hint").to_owned(),
        0 => env.t("page.title").to_owned(),
        count => env.tf("bar.unread", &[("n", &count)]),
    };
    let first = plugin
        .sources_on(env)
        .into_iter()
        .find(|source| plugin.book.unread(source).any());
    let mut bell = Button::icon_only("bell", name).on(Act::Show(first));
    if all.any() {
        bell.tone = Tone::Accent;
    }
    bell.into()
}
