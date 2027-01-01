use std::sync::Arc;

use calendar::Calendar;
use calendar::widget::WIDGET;
use fuyu_contracts_planner::calendar::Event;
use fuyu_plugin::{Point, Surface};
use fuyu_plugin::fake::Fake;
use fuyu_plugin::view::{Node, Row};
use fuyu_system_base::timer::{FakeTimer, TimerV1};
use fuyu_system_net::net::{FakeNet, NetV1};
use serde_json::json;

const CARGO: &str = include_str!("../Cargo.toml");
const HOUR: i64 = 3_600_000;

fn rows(tree: &Node) -> Vec<Row> {
    match tree {
        Node::List(list) => list.rows.clone(),
        Node::Stack(stack) => stack.children.iter().flat_map(rows).collect(),
        _ => Vec::new(),
    }
}

fn names(tree: &Node) -> Vec<String> {
    rows(tree).iter().map(|row| row.title.iter().map(|span| span.text.as_str()).collect()).collect()
}

fn event(title: &str, start: i64) -> Event {
    Event::new().with_uid(title.to_owned()).with_title(title.to_owned()).with_calendar("work".to_owned())
        .with_start_ms(start).with_end_ms(start + HOUR)
}

#[test]
fn the_card_lists_what_is_left_of_today_and_then_tomorrow() {
    let noon = 1_800_014_400_000_i64;
    let world = |events: Vec<Event>| {
        let held = json!({ "sources": [{ "id": "cal-1", "kind": "ics", "name": "work", "url": "", "host": "example.com" }],
            "fetched_ms": noon, "held": { "cal-1": { "events": events, "synced_ms": noon } } });
        Fake::<Calendar>::new().manifest(CARGO).at(noon as u64)
            .serve::<NetV1>(Arc::new(FakeNet::default()))
            .serve::<TimerV1>(Arc::new(FakeTimer::default()))
            .state(held).start()
    };
    let card = Surface::new(Point::Widget, WIDGET);
    let mut busy = world(vec![event("past", noon - 3 * HOUR), event("late", noon + 2 * HOUR), event("soon", noon + HOUR / 2)]);
    assert_eq!(names(&busy.render(&card)), ["soon", "late"]);
    let mut free = world(vec![event("past", noon - 3 * HOUR), event("tomorrow", noon + 24 * HOUR)]);
    assert_eq!(names(&free.render(&card)), ["tomorrow"]);
}
