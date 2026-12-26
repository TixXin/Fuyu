use std::future::Future;
use std::sync::Arc;
use std::task::{Context, Poll, Waker};

use fuyu_contracts_search::search::{FakeSearch, Open, SearchV1};
use fuyu_contracts_search::source::{
    Asked, Change, FakeSources, Id, Item, Items, Look, Run, STALE, SearchSourceV1, Source, Stop, Who,
};
use fuyu_plugin::api::{Caller, Contract, Failure};

fn now<T>(work: impl Future<Output = Result<T, Failure>>) -> Result<T, Failure> {
    let mut work = Box::pin(work);
    match work.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(done) => done,
        Poll::Pending => panic!("a fake answers at once"),
    }
}

#[test]
fn a_list_changes_only_from_the_mark_that_is_kept() {
    let fake = Arc::new(FakeSources::default());
    let api = SearchSourceV1::proxy(SearchSourceV1::serve(fake.clone()));
    let change = |was: &str, mark: &str, put: Vec<Item>, gone: &[&str]| Change {
        source: "notes".into(),
        was: was.into(),
        mark: mark.into(),
        put,
        gone: gone.iter().map(|id| (*id).to_owned()).collect(),
    };
    let items = Items { source: "notes".into(), mark: "1".into(), items: vec![Item::new("a", "甲"), Item::new("b", "乙")] };
    assert!(now(api.put(Caller::default(), items.clone())).is_err_and(|failure| failure.is(Failure::NOT_FOUND)));
    let source = Source { id: "notes".into(), title: "笔记".into(), ..Source::default() };
    assert_eq!(now(api.register(Caller::default(), source.clone())).map(|held| held.count), Ok(0));
    assert_eq!(now(api.put(Caller::default(), items)).map(|held| held.count), Ok(2));
    let stale = now(api.change(Caller::default(), change("0", "2", Vec::new(), &["a"])));
    assert!(stale.is_err_and(|failure| failure.is(STALE)));
    let put = vec![Item::new("b", "丙"), Item::new("c", "丁")];
    assert_eq!(now(api.change(Caller::default(), change("1", "2", put, &["a"]))).map(|held| held.count), Ok(2));
    let titles: Vec<String> = fake.items("notes").into_iter().map(|item| item.title).collect();
    assert_eq!(titles, ["丙", "丁"]);
    assert_eq!(now(api.register(Caller::default(), source)).map(|held| held.mark), Ok("2".to_owned()));
    assert_eq!(now(api.remove(Caller::default(), Id { id: "notes".into() })), Ok(true));
    assert!(fake.sources().is_empty());
}

#[test]
fn an_event_says_whom_it_is_for() {
    let look = Look { query: 7, text: "报告".into(), who: vec![Who::new("@fuyu/notes", "notes")] };
    assert!(look.is_for("@fuyu/notes", "notes"));
    assert!(!look.is_for("@fuyu/todos", "notes"));
    let run = Run { plugin: "@fuyu/notes".into(), source: "notes".into(), ..Run::default() };
    assert!(run.is_for("@fuyu/notes", "notes"));
    assert!(!run.is_for("@fuyu/notes", "drafts"));
    for asked in [Asked::Look(look), Asked::Stop(Stop { query: 7 })] {
        let json = fuyu_plugin::api::encode(&asked).expect("json");
        assert_eq!(fuyu_plugin::api::decode::<Asked>(&json), Ok(asked));
    }
}

#[test]
fn a_fake_search_records_what_it_was_asked() {
    let fake = Arc::new(FakeSearch::default());
    let api = SearchV1::proxy(SearchV1::serve(fake.clone()));
    assert_eq!(now(api.open(Caller::default(), Open { text: "天气".into() })), Ok(()));
    assert_eq!(fake.opened(), [Open { text: "天气".into() }]);
}
