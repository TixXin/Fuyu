use std::sync::Arc;

use calendar::serve::{Served, lock};
use fuyu_contracts_planner::calendar_source::{CalendarSource, Feed, Id, MAX_FEEDS};
use fuyu_contracts_planner::holidays::{Between, Holidays};
use fuyu_plugin::api::Caller;
use fuyu_system_base::timer::FakeTimer;
use fuyu_system_net::net::{Chunk, FakeNet};

fn run<T>(future: impl Future<Output = T>) -> T {
    let mut future = std::pin::pin!(future);
    let mut context = std::task::Context::from_waker(std::task::Waker::noop());
    loop {
        if let std::task::Poll::Ready(value) = future.as_mut().poll(&mut context) {
            return value;
        }
    }
}

fn served(net: &Arc<FakeNet>, timer: &Arc<FakeTimer>) -> Served {
    Served { shared: Arc::default(), timer: timer.clone(), net: net.clone(), clock: Arc::new(|| 1_800_000_000_000) }
}

fn caller(plugin: &str) -> Caller {
    Caller { path: vec![plugin.into()], ..Caller::default() }
}

fn feed(id: &str) -> Feed {
    Feed { id: id.to_owned(), name: id.to_owned(), ..Feed::default() }
}

fn answer(net: &FakeNet, status: u16, body: &str) {
    net.answer(vec![
        Chunk::Head { status, url: String::new(), headers: Vec::new(), not_modified: false, validators: Default::default() },
        Chunk::Text { text: body.to_owned() },
        Chunk::End { bytes: body.len() as u64 },
    ]);
}

fn between(from: &str, to: &str) -> Between {
    Between { from: from.to_owned(), to: to.to_owned() }
}

#[test]
fn holidays_are_fetched_once_and_only_the_asked_days_come_back() {
    let (net, timer) = (Arc::new(FakeNet::default()), Arc::new(FakeTimer::default()));
    let served = served(&net, &timer);
    let year = r#"{"year":2027,"days":[{"name":"春节","date":"2027-02-06","isOffDay":true},{"name":"春节","date":"2027-02-20","isOffDay":false}]}"#;
    answer(&net, 500, "");
    answer(&net, 200, year);
    for _ in 0..2 {
        let found = run(served.days(caller("other"), between("2027-02-01", "2027-02-10"))).expect("days");
        assert_eq!(found.days.iter().map(|day| (day.date.as_str(), day.off)).collect::<Vec<_>>(), [("2027-02-06", true)]);
        assert!(found.unknown_years.is_empty());
    }
    assert_eq!(net.asked().len(), 2);
    assert_eq!(timer.set_ids(), ["inbox"]);
}

#[test]
fn a_year_that_cannot_be_had_is_named() {
    let (net, timer) = (Arc::new(FakeNet::default()), Arc::new(FakeTimer::default()));
    let found = run(served(&net, &timer).days(caller("other"), between("2028-01-01", "2028-01-05"))).expect("days");
    assert_eq!((found.days.len(), found.unknown_years), (0, vec![2028]));
    assert!(run(served(&net, &timer).days(caller("other"), between("2028-01-05", "2028-01-01"))).is_err());
}

#[test]
fn a_plugin_adds_only_its_own_calendars_and_not_without_end() {
    let (net, timer) = (Arc::new(FakeNet::default()), Arc::new(FakeTimer::default()));
    let served = served(&net, &timer);
    assert!(run(served.put(Caller::default(), feed("work"))).is_err());
    assert!(run(served.put(caller("a"), feed("Not An Id"))).is_err());
    for n in 0..MAX_FEEDS {
        run(served.put(caller("a"), feed(&format!("c{n}")))).expect("room");
    }
    assert_eq!(run(served.put(caller("b"), feed("one-more"))).expect_err("full").code, "busy");
    assert!(!run(served.remove(caller("b"), Id { id: "c0".into() })).expect("not theirs"));
    assert!(run(served.remove(caller("a"), Id { id: "c0".into() })).expect("theirs"));
    {
        let mut shared = lock(&served.shared);
        assert_eq!(shared.feeds.len(), MAX_FEEDS - 1);
        shared.keep_only(&|owner| owner != "a");
        assert_eq!((shared.feeds.len(), shared.inbox.len()), (0, 1));
    }
    run(served.put(caller("b"), feed("one-more"))).expect("room again");
}
