use super::{HOME, book, every, layout, without};
use crate::pages::{
    book::{Book, Page},
    layout::{Dock, PageLayout, Sides},
    start::{Opening, StartPage, active_page},
};

fn with_home(off: &[&str]) -> Vec<Page> {
    let mut list = without(every(), off);
    list.insert(0, Page::new(HOME, -1));
    list
}

fn opening(start: StartPage) -> Opening<'static> {
    Opening {
        start,
        home: Some(HOME),
        last: Some("music"),
        ..Opening::default()
    }
}

fn opened(opening: Opening<'static>, off: &[&str], layout: &PageLayout) -> String {
    let list = with_home(off);
    let list: &'static [Page] = Box::leak(list.into_boxed_slice());
    let layout: &'static PageLayout = Box::leak(Box::new(layout.clone()));
    opening
        .page(&book(list, layout))
        .expect("some page opens")
        .to_owned()
}

#[test]
fn the_start_page_follows_the_setting_and_an_urgent_page_wins() {
    let plain = PageLayout::default();
    let urgent = |start| Opening {
        urgent: Some("agents"),
        ..opening(start)
    };
    assert_eq!(opened(opening(StartPage::Home), &[], &plain), HOME);
    assert_eq!(opened(opening(StartPage::Last), &[], &plain), "music");
    assert_eq!(opened(urgent(StartPage::Last), &[], &plain), "agents");
    assert_eq!(
        opened(urgent(StartPage::Last), &["agents"], &plain),
        "music"
    );
    assert_eq!(opened(opening(StartPage::Last), &["music"], &plain), HOME);
}

#[test]
fn a_hidden_last_page_or_home_page_is_not_where_the_island_opens() {
    let no_music = layout(&[], &["music"]);
    assert_eq!(opened(opening(StartPage::Last), &[], &no_music), HOME);
    let no_home = layout(&["timer", "todo", "agents"], &[HOME]);
    assert_eq!(opened(opening(StartPage::Home), &[], &no_home), "timer");
    assert_eq!(opened(opening(StartPage::Last), &[], &no_home), "music");
}

#[test]
fn a_last_page_that_sits_on_a_side_is_not_where_the_island_opens() {
    let list = with_home(&[]);
    let mut saved = PageLayout::default();
    saved.set_dock("music", Dock::Left);
    let view = Book {
        sides: Sides {
            left: true,
            right: false,
        },
        ..book(&list, &saved)
    };
    assert_eq!(opening(StartPage::Last).page(&view), Some(HOME));
}

#[test]
fn an_island_without_visible_pages_only_opens_an_explicit_enabled_target() {
    let mut pages = [Page::new(HOME, 0), Page::new("music", 1), Page::new("off", 2)];
    pages[2].enabled = false;
    let mut saved = layout(&[], &[HOME]);
    saved.set_dock("music", Dock::Left);
    let view = Book {
        sides: Sides { left: true, right: false },
        ..book(&pages, &saved)
    };
    for start in [StartPage::Last, StartPage::Home, StartPage::Fixed, StartPage::Active] {
        for last in [HOME, "music", "off", "gone"] {
            let request = Opening {
                start,
                last: Some(last),
                fixed: Some("music"),
                active: Some(HOME),
                home: Some(HOME),
                urgent: None,
            };
            assert_eq!(request.page(&view), None, "{start:?} with {last}");
        }
    }
    let urgent = |page| Opening { urgent: Some(page), ..opening(StartPage::Last) };
    assert_eq!(urgent(HOME).page(&view), Some(HOME));
    assert_eq!(urgent("music").page(&view), Some("music"));
    assert_eq!(urgent("off").page(&view), None);
}

#[test]
fn a_fixed_page_opens_while_it_can_be_shown() {
    let plain = PageLayout::default();
    let fixed = |page| Opening {
        fixed: Some(page),
        ..opening(StartPage::Fixed)
    };
    assert_eq!(opened(fixed("calendar"), &[], &plain), "calendar");
    let urgent = Opening {
        urgent: Some("agents"),
        ..fixed("calendar")
    };
    assert_eq!(opened(urgent, &[], &plain), "agents");
    assert_eq!(opened(opening(StartPage::Fixed), &[], &plain), HOME);
    assert_eq!(opened(fixed("music"), &[], &layout(&[], &["music"])), HOME);
    assert_eq!(opened(fixed("calendar"), &["calendar"], &plain), HOME);
}

#[test]
fn the_active_page_opens_when_something_is_going_on() {
    let plain = PageLayout::default();
    let active = Opening {
        active: Some("agents"),
        ..opening(StartPage::Active)
    };
    assert_eq!(opened(active, &[], &plain), "agents");
    assert_eq!(opened(opening(StartPage::Active), &[], &plain), HOME);
    let urgent = Opening {
        urgent: Some("qq"),
        ..active
    };
    assert_eq!(opened(urgent, &[], &plain), "qq");
}

#[test]
fn the_active_page_comes_from_the_bar_then_live_cards_then_requests() {
    let plain = PageLayout::default();
    let find = |lines: &[Option<&'static str>],
                live: &[Option<&'static str>],
                asked: &[Option<&'static str>],
                off: &[&str]| {
        let list = with_home(off);
        active_page(
            &book(&list, &plain),
            lines.iter().copied(),
            live.iter().copied(),
            asked.iter().copied(),
        )
    };
    let (agents, music, qq) = (Some("agents"), Some("music"), Some("qq"));
    assert_eq!(find(&[agents, music], &[qq], &[], &[]), agents);
    assert_eq!(find(&[None, music], &[qq], &[], &[]), music);
    assert_eq!(find(&[], &[qq], &[], &[]), qq);
    assert_eq!(find(&[agents], &[qq], &[], &["agents"]), qq);
    assert_eq!(find(&[], &[qq], &[], &["qq"]), None);
    assert_eq!(find(&[], &[], &[qq], &[]), qq);
    assert_eq!(find(&[], &[], &[], &[]), None);
}

#[test]
fn an_unknown_setting_opens_the_last_page() {
    assert_eq!(StartPage::default(), StartPage::Last);
    assert_eq!(StartPage::from_name("sideways"), StartPage::Last);
    assert_eq!(StartPage::from_name("home"), StartPage::Home);
    assert_eq!(StartPage::from_name("fixed"), StartPage::Fixed);
    assert_eq!(StartPage::from_name("active"), StartPage::Active);
}
