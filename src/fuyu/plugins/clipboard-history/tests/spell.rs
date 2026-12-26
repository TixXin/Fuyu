#[allow(dead_code)]
mod support;

use std::sync::Arc;

use clipboard_history::Act;
use fuyu_contracts_search::source::{Asked, FakeSources, Look, SearchSourceV1, Who};
use fuyu_system_data::text::Spelling;

use support::{World, act, ids, titles};

fn spelled(full: &str, initials: &str) -> Spelling {
    Spelling::new().with_full(full.into()).with_initials(initials.into())
}

#[test]
fn pinyin_finds_what_was_copied_and_is_asked_for_only_when_needed() {
    let mut world = World::new();
    let mut fake = world.fake().start();
    world.text(&mut fake, "明天的会议");
    world.text(&mut fake, "plain words");
    act(&mut fake, &Act::Search, Some("会议"));
    assert!(world.text.asked().is_empty());
    world.text.answer(vec![spelled("mingtiandehuiyi", "mtdhy")]);
    act(&mut fake, &Act::Search, Some("huiyi"));
    assert_eq!(titles(&mut fake), ["明天的会议"]);
    act(&mut fake, &Act::Search, Some("DHY"));
    assert_eq!(titles(&mut fake), ["明天的会议"]);
    act(&mut fake, &Act::Search, Some("huiyi2"));
    assert!(titles(&mut fake).is_empty());
    let asked = world.text.asked();
    assert_eq!((asked.len(), asked[0].texts.len()), (1, 1), "asked once, and not for plain letters");

    act(&mut fake, &Act::Search, None);
    let id = ids(&mut fake).pop().unwrap();
    act(&mut fake, &Act::Note(id), Some("周报"));
    world.text.answer(vec![spelled("mingtiandehuiyizhoubao", "mtdhyzb")]);
    act(&mut fake, &Act::Search, Some("zhoubao"));
    assert_eq!(titles(&mut fake), ["明天的会议"]);
    assert!(world.text.asked()[1].texts[0].contains("周报"));
}

#[test]
fn the_search_page_waits_for_the_pinyin() {
    let mut world = World::new();
    let search = Arc::new(FakeSources::default());
    let mut fake = world.fake().serve::<SearchSourceV1>(search.clone()).start();
    world.text(&mut fake, "明天的会议");
    world.text.answer(vec![spelled("mingtiandehuiyi", "mtdhy")]);
    let who = vec![Who::new("@fuyu/clipboard-history", "history")];
    fake.emit(SearchSourceV1::asked(), &Asked::Look(Look::new().with_query(7).with_text("huiyi".into()).with_who(who)));
    assert_eq!(search.answers().last().map(|answer| answer.items.len()), Some(1));
}
