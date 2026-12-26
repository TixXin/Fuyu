use fuyu_plugin::view::{
    Button, Control, EmptyKind, Field, List, Section, SendWhen, Tab, Tone, button, column, empty, form, icon, input, list,
    row, row_item, tabs, text, textarea,
};
use fuyu_plugin::{Env, Node, Row};

use crate::address::label;
use crate::book::{Book, lock};
use crate::link::Link;
use crate::phrase::Phrase;
use crate::{Act, Draft, Notice, Snippets, TAB_LINKS, TAB_PHRASES};

pub const PHRASE_LIST: &str = "phrases";
pub const LINK_LIST: &str = "links";

fn found<'a>(book: &'a Book, query: &'a str) -> impl Iterator<Item = &'a Phrase> {
    book.phrases.iter().filter(move |phrase| phrase.holds(query.trim()))
}

fn phrase_row(phrase: &Phrase, env: &Env) -> Row {
    let id = phrase.id.clone();
    let named = |key: &str| env.tf(key, &[("name", &phrase.title)]);
    row_item(id.clone(), phrase.title.as_str())
        .meta(text(phrase.preview()).dim().lines(1))
        .on(Act::Copy(id.clone()))
        .button(Button::icon_only("pencil", named("phrase.edit")).on(Act::Edit(id.clone())))
        .button(Button::icon_only("trash-2", named("phrase.remove")).on(Act::Delete(id)))
}

fn link_row(link: &Link, env: &Env) -> Row {
    let id = link.id.clone();
    let shown = link.shown();
    let remove = env.tf("link.remove", &[("name", &shown)]);
    row_item(id.clone(), shown)
        .lead(icon("globe"))
        .meta(text(label(&link.url)).dim().lines(1))
        .on(Act::Open(id.clone()))
        .button(Button::icon_only("trash-2", remove).on(Act::Remove(id)))
}

pub fn rows(snippets: &Snippets, list: &str, from: u32, to: u32, env: &Env) -> Vec<Row> {
    let book = lock(&snippets.book);
    let (skip, take) = (from as usize, to.saturating_sub(from) as usize);
    if list != LINK_LIST {
        return Vec::new();
    }
    book.links.iter().skip(skip).take(take).map(|one| link_row(one, env)).collect()
}

fn count(number: usize) -> u32 {
    u32::try_from(number).unwrap_or(u32::MAX)
}

fn notice(notice: &Notice, env: &Env) -> Node {
    let (words, tone) = match notice {
        Notice::Copied => (env.t("notice.copied").to_owned(), Tone::Good),
        Notice::Imported(0) => (env.t("notice.nothingNew").to_owned(), Tone::Good),
        Notice::Imported(number) => (env.tf("notice.imported", &[("n", number)]), Tone::Good),
        Notice::NoAddresses => (env.t("notice.noAddresses").to_owned(), Tone::Warn),
        Notice::SetAside(file) => (env.tf("notice.setAside", &[("file", file)]), Tone::Warn),
        Notice::Plain(key) => (env.t(key).to_owned(), Tone::Warn),
    };
    text(words).tone(tone).into()
}

fn editor(draft: &Draft, env: &Env) -> Vec<Node> {
    let title = input(format!("title-{}", draft.key), env.t("phrase.titleName"))
        .placeholder(env.t("phrase.titlePlaceholder"))
        .value(draft.title.as_str())
        .send(SendWhen::Every)
        .on(Act::Title);
    let body = textarea(format!("text-{}", draft.key), env.t("phrase.textName"))
        .placeholder(env.t("phrase.textPlaceholder"))
        .value(draft.text.as_str())
        .send(SendWhen::Every)
        .lines(4, 10)
        .autofocus()
        .on(Act::Text);
    let heading = if draft.id.is_some() { "phrase.editing" } else { "phrase.add" };
    let buttons: Vec<Node> = vec![
        button(env.t("phrase.save")).primary().shortcut("Ctrl+Enter").on(Act::Save).into(),
        button(env.t("phrase.cancel")).on(Act::Cancel).into(),
    ];
    vec![
        text(env.t(heading)).bold().into(),
        title.into(),
        body.into(),
        text(env.t("phrase.hint")).dim().into(),
        row(buttons).into(),
    ]
}

fn phrases(snippets: &Snippets, book: &Book, env: &Env) -> Vec<Node> {
    if let Some(draft) = &snippets.screen.draft {
        return editor(draft, env);
    }
    let mut blocks: Vec<Node> = Vec::new();
    if !book.phrases.is_empty() {
        let search = input("search", env.t("phrase.search"))
            .placeholder(env.t("phrase.search"))
            .value(snippets.screen.query.as_str())
            .send(SendWhen::Every)
            .on(Act::Query);
        blocks.push(search.into());
    }
    let nothing = if book.phrases.is_empty() {
        empty(env.t("phrase.empty"))
    } else {
        empty(env.t("phrase.noMatch")).kind(EmptyKind::NoMatch)
    };
    let held = found(book, &snippets.screen.query).map(|phrase| phrase_row(phrase, env));
    blocks.push(List::of(PHRASE_LIST, held).name(env.t("tab.phrases")).empty(nothing).into());
    blocks.push(button(env.t("phrase.add")).icon("plus").on(Act::New).into());
    blocks
}

fn links(snippets: &Snippets, book: &Book, env: &Env) -> Vec<Node> {
    let nothing = empty(env.t("link.empty")).hint(env.t("link.emptyHint"));
    let table = list(LINK_LIST, count(book.links.len()))
        .name(env.t("tab.links"))
        .empty(nothing)
        .sorts(Act::Move)
        .takes(Act::Drop);
    let file = Field {
        help: env.t("link.importHint").to_owned(),
        ..Field::new("import", env.t("link.import"), Control::Path { value: String::new(), folder: false })
    };
    let chooser = form([Section { rows: vec![file], ..Section::default() }]).on(Act::Import);
    let mut blocks: Vec<Node> = vec![table.into(), chooser.into()];
    if !book.links.is_empty() {
        blocks.push(button(env.t("link.export")).ghost().icon("download").on(Act::Export).into());
    }
    if let Some(path) = &snippets.screen.exported {
        blocks.push(text(env.tf("link.exported", &[("path", path)])).dim().into());
        blocks.push(button(env.t("link.showFolder")).ghost().on(Act::ShowFolder).into());
    }
    blocks
}

pub fn page(snippets: &Snippets, env: &Env) -> Node {
    let book = lock(&snippets.book);
    let mut blocks: Vec<Node> = Vec::new();
    if let Some(shown) = &snippets.screen.notice {
        blocks.push(notice(shown, env));
    }
    let on_links = snippets.tab == TAB_LINKS;
    let items = [(TAB_PHRASES, "tab.phrases"), (TAB_LINKS, "tab.links")]
        .map(|(id, key)| Tab { id: id.to_owned(), label: env.t(key).to_owned(), ..Tab::default() });
    let active = if on_links { TAB_LINKS } else { TAB_PHRASES };
    blocks.push(tabs(active, items).name(env.t("page.tabs")).on(Act::Tab).into());
    if !book.loaded {
        blocks.push(empty(env.t("page.loading")).kind(EmptyKind::Loading).into());
    } else if on_links {
        blocks.extend(links(snippets, &book, env));
    } else {
        blocks.extend(phrases(snippets, &book, env));
    }
    column(blocks).into()
}
