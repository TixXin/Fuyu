use std::rc::Rc;

use app_kit::{code::Code, diff::{Diff, DiffRow}, markdown::Markdown};
use fuyu_view as view;
use gpui::{AnyElement, IntoElement, SharedString};

use crate::{at::At, convert};

pub(crate) fn code(made: &view::Code, id: SharedString) -> AnyElement {
    Code::new(id, made.source.clone()).language(made.language.clone()).lines(made.lines as usize).wrap(!made.nowrap).into_any_element()
}

fn row(made: &view::DiffRow) -> DiffRow {
    let number = |line: u32| line as usize;
    match made {
        view::DiffRow::Same { old, new, text, .. } => DiffRow::Same { old: number(*old), new: number(*new), text: text.clone().into() },
        view::DiffRow::Added { new, text, .. } => DiffRow::Added { new: number(*new), text: text.clone().into() },
        view::DiffRow::Removed { old, text, .. } => DiffRow::Removed { old: number(*old), text: text.clone().into() },
        view::DiffRow::Skipped(count) => DiffRow::Skipped(number(*count)),
        _ => DiffRow::Skipped(0),
    }
}

pub(crate) fn diff(made: &view::Diff, id: SharedString) -> AnyElement {
    let diff = if made.rows.is_empty() {
        Diff::new(id, made.before.clone(), made.after.clone())
    } else {
        Diff::rows(id, Rc::new(made.rows.iter().map(row).collect::<Vec<_>>()))
    };
    diff.name(made.name.clone()).language(made.language.clone()).lines(made.lines as usize).into_any_element()
}

pub(super) fn markdown(made: &view::Markdown, id: SharedString, at: &At) -> AnyElement {
    let at = at.clone();
    Markdown::new(id, made.source.clone())
        .lines(made.lines as usize)
        .writing(made.writing)
        .size(convert::size(made.size))
        .on_link(move |url, _, _| at.link(&url))
        .into_any_element()
}
