mod header;
mod hover;
mod keys;
mod layout;
mod nearby;
mod order;
mod shortcut;
mod size;
mod start;
mod swipe;
mod wheel;

use super::{
    book::{Book, Page},
    layout::{PageLayout, Sides},
};

pub const HOME: &str = "home";

pub fn pages(ids: &[&str]) -> Vec<Page> {
    ids.iter()
        .enumerate()
        .map(|(rank, id)| Page::new(*id, i32::try_from(rank).ok()))
        .collect()
}

pub fn every() -> Vec<Page> {
    pages(&[
        "agents",
        "todo",
        "music",
        "calendar",
        "clipboard",
        "shelf",
        "screenshots",
        "timer",
        "qq",
        "translation",
    ])
}

pub fn without(mut pages: Vec<Page>, off: &[&str]) -> Vec<Page> {
    for page in &mut pages {
        page.enabled &= !off.contains(&page.id.as_str());
    }
    pages
}

pub fn ids(list: &[&str]) -> Vec<String> {
    list.iter().map(|id| (*id).to_owned()).collect()
}

pub fn layout(order: &[&str], hidden: &[&str]) -> PageLayout {
    PageLayout {
        order: ids(order),
        hidden: ids(hidden),
        ..PageLayout::default()
    }
}

pub fn book<'a>(pages: &'a [Page], layout: &'a PageLayout) -> Book<'a> {
    Book {
        pages,
        layout,
        sides: Sides::default(),
    }
}
