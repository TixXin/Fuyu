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
    let change = |was: &str, mark: &str, put: Vec<Item>, gone: &[&str]| Change::new("notes".into(), was.into())
        .with_mark(mark.into())
        .with_put(put)
        .with_gone(gone.iter().map(|id| (*id).to_owned()).collect());
    let items = Items::new("notes".into(), vec![Item::new("a", "甲"), Item::new("b", "乙")]).with_mark("1".into());
    assert!(now(api.put(Caller::default(), items.clone())).is_err_and(|failure| failure.is(Failure::NOT_FOUND)));
    let source = Source::new("notes".into(), "笔记".into());
    assert_eq!(now(api.register(Caller::default(), source.clone())).map(|held| held.count), Ok(0));
    assert_eq!(now(api.put(Caller::default(), items)).map(|held| held.count), Ok(2));
    let stale = now(api.change(Caller::default(), change("0", "2", Vec::new(), &["a"])));
    assert!(stale.is_err_and(|failure| failure.is(STALE)));
    let put = vec![Item::new("b", "丙"), Item::new("c", "丁")];
    assert_eq!(now(api.change(Caller::default(), change("1", "2", put, &["a"]))).map(|held| held.count), Ok(2));
    let titles: Vec<String> = fake.items("notes").into_iter().map(|item| item.title).collect();
    assert_eq!(titles, ["丙", "丁"]);
    assert_eq!(now(api.register(Caller::default(), source)).map(|held| held.mark), Ok("2".to_owned()));
    assert_eq!(now(api.remove(Caller::default(), Id::new("notes".into()))), Ok(true));
    assert!(fake.sources().is_empty());
}

#[test]
fn an_event_says_whom_it_is_for() {
    let look = Look::new().with_query(7).with_text("报告".into()).with_who(vec![Who::new("@fuyu/notes", "notes")]);
    assert!(look.is_for("@fuyu/notes", "notes"));
    assert!(!look.is_for("@fuyu/todos", "notes"));
    let run = Run::new().with_plugin("@fuyu/notes".into()).with_source("notes".into());
    assert!(run.is_for("@fuyu/notes", "notes"));
    assert!(!run.is_for("@fuyu/notes", "drafts"));
    for asked in [Asked::Look(look), Asked::Stop(Stop::new(7))] {
        let json = fuyu_plugin::api::encode(&asked).expect("json");
        assert_eq!(fuyu_plugin::api::decode::<Asked>(&json), Ok(asked));
    }
}

#[test]
fn a_fake_search_records_what_it_was_asked() {
    let fake = Arc::new(FakeSearch::default());
    let api = SearchV1::proxy(SearchV1::serve(fake.clone()));
    assert_eq!(now(api.open(Caller::default(), Open::new().with_text("天气".into()))), Ok(()));
    assert_eq!(fake.opened(), [Open::new().with_text("天气".into())]);
}
