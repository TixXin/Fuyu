use fuyu_contracts_capture::actions::Place;
use fuyu_plugin::view::{Button, Columns, Tone, button, column, empty, image, input, list, row, row_item, text};
use fuyu_plugin::{Env, Node, Row};

use crate::actions::Offered;
use crate::history::{Entry, found, full_path};
use crate::save::civil;
use crate::{Act, LIST, SEARCH, Screenshot};

const SNIPPET: usize = 80;
const DAY_MS: u64 = 86_400_000;
const CELL: f32 = 148.0;
const THUMB_RATIO: f32 = 1.6;

fn local(entry: &Entry, env: &Env) -> u64 {
    (entry.at_ms + env.local_ms()).saturating_sub(env.now_ms())
}

fn day_title(date: &str, env: &Env) -> String {
    let today = civil(env.local_ms()).0;
    let yesterday = civil(env.local_ms().saturating_sub(DAY_MS)).0;
    if date == today {
        env.t("page.today").to_owned()
    } else if date == yesterday {
        env.t("page.yesterday").to_owned()
    } else {
        date.to_owned()
    }
}

fn draw(entry: &Entry, actions: &[Offered], env: &Env) -> Row {
    let time = civil(local(entry, env)).1.replace('-', ":");
    let name = entry.name.clone();
    let size = format!("{}×{}", entry.width, entry.height);
    let thumb = image(format!("data:{}", entry.file()), format!("{time} {size}")).ratio(THUMB_RATIO);
    let mut drawn = row_item(name.clone(), time)
        .lead(thumb)
        .files([full_path(env.data_dir(), &entry.file())])
        .meta(text(size).tone(Tone::Dim))
        .on(Act::Copy(name.clone()));
    let line = entry.text.as_deref().unwrap_or_default().lines().find(|line| !line.trim().is_empty());
    if let Some(line) = line {
        drawn = drawn.meta(text(line.trim().chars().take(SNIPPET).collect::<String>()).lines(1));
    }
    drawn = drawn.button(Button::icon_only("copy", env.t("page.copy")).on(Act::Copy(name.clone())));
    for offered in actions {
        let act = Act::HistoryAction(name.clone(), offered.plugin.clone(), offered.action.id.clone());
        let extra = if offered.action.icon.is_empty() {
            button(&offered.action.title).on(act)
        } else {
            Button::icon_only(&offered.action.icon, &offered.action.title).on(act)
        };
        drawn = drawn.button(extra);
    }
    drawn.button(Button::icon_only("trash-2", env.t("page.delete")).on(Act::Delete(name)))
}

impl Screenshot {
    pub(crate) fn history_rows(&self, env: &Env, from: u32, to: u32) -> Vec<Row> {
        let actions = self.actions.lock().for_place(Place::History);
        found(&self.history, &self.query)
            .into_iter()
            .skip(from as usize)
            .take(to.saturating_sub(from) as usize)
            .map(|entry| draw(entry, &actions, env))
            .collect()
    }

    fn nothing(&self, env: &Env) -> Node {
        if !self.history.is_empty() {
            return empty(env.tf("page.noMatch", &[("query", &self.query)])).into();
        }
        if self.setting::<u32>(env, "historyDays") == 0 {
            return empty(env.t("page.off")).hint(env.t("page.offHint")).into();
        }
        let hint = match &self.region_key {
            Some(key) => env.tf("page.emptyHint", &[("key", &env.shortcut(key))]),
            None => env.t("page.emptyHintNoKey").to_owned(),
        };
        empty(env.t("page.empty")).hint(hint).into()
    }

    pub(crate) fn page(&self, env: &Env) -> Node {
        let shoot = button(env.t("page.shoot")).icon("scan").on(Act::Shoot);
        let search = input(SEARCH, env.t("page.search")).placeholder(env.t("page.searchHint")).value(self.query.as_str()).on(Act::Search);
        let mut blocks: Vec<Node> = vec![row([Node::from(search), shoot.into()]).into()];
        if self.setting::<u32>(env, "historyDays") == 0 && !self.history.is_empty() {
            let words = text(env.tf("page.kept", &[("n", &self.history.len())])).tone(Tone::Dim).grow();
            let forget = button(env.t("page.forget")).danger().confirm(env.t("page.forgetConfirm")).on(Act::Forget);
            blocks.push(row([Node::from(words), forget.into()]).into());
        }
        let shown = found(&self.history, &self.query);
        let mut entries = list(LIST, u32::try_from(shown.len()).unwrap_or(u32::MAX)).name(env.t("page.list")).empty(self.nothing(env)).grid(Columns::Least(CELL));
        let mut groups: Vec<(String, u32)> = Vec::new();
        for entry in shown {
            let date = civil(local(entry, env)).0;
            match groups.last_mut() {
                Some((last, count)) if *last == date => *count += 1,
                _ => groups.push((date, 1)),
            }
        }
        for (date, count) in groups {
            let title = day_title(&date, env);
            entries = entries.group(date, title, count);
        }
        blocks.push(entries.into());
        column(blocks).into()
    }
}
