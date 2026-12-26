use std::sync::Arc;
use std::task::{Context, Poll, Waker};

use fuyu_api::{BoxFuture, Caller, Contract, Failure};
use fuyu_contracts_clipboard::{
    CopyEntry, FakeHistory, HistoryV1, Ids, List, Only, SERVICE, SetFavorite,
};

fn now<T>(mut future: BoxFuture<'_, Result<T, Failure>>) -> Result<T, Failure> {
    match future.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(result) => result,
        Poll::Pending => panic!("the fake answers at once"),
    }
}

#[test]
fn a_call_goes_out_and_comes_back_through_the_wire() {
    let fake = Arc::new(FakeHistory::default());
    let older = fake.add("first");
    let newer = fake.add("second");
    let history = HistoryV1::proxy(HistoryV1::serve(fake.clone()));
    assert_eq!(HistoryV1::NAME, SERVICE);

    let listed = now(history.list(Caller::default(), List::default())).unwrap();
    assert_eq!(listed.total, 2);
    assert_eq!(listed.entries[0].id, newer);

    let keep = SetFavorite { ids: vec![older.clone()], favorite: true };
    assert_eq!(now(history.set_favorite(Caller::default(), keep)).unwrap().count, 1);
    let both = Ids { ids: vec![older.clone(), newer.clone()] };
    assert_eq!(now(history.remove(Caller::default(), both)).unwrap().count, 1);
    let favorites = List { only: Only::Favorites, ..List::default() };
    assert_eq!(now(history.list(Caller::default(), favorites)).unwrap().total, 1);
    assert_eq!(now(history.restore(Caller::default(), ())).unwrap().count, 1);

    let copy = CopyEntry { id: older.clone(), plain: true };
    now(history.copy(Caller::default(), copy.clone())).unwrap();
    assert_eq!(fake.copied(), vec![copy]);
    let gone = CopyEntry { id: "none".to_owned(), plain: false };
    let refused = now(history.copy(Caller::default(), gone)).unwrap_err();
    assert!(refused.is(Failure::NOT_FOUND));
}

#[test]
fn a_masked_entry_hands_out_no_text() {
    let fake = FakeHistory::default();
    let masked = fuyu_contracts_clipboard::Entry { id: "a".to_owned(), masked: true, ..Default::default() };
    fake.put(masked, Some("secret".to_owned()));
    let history = HistoryV1::proxy(HistoryV1::serve(Arc::new(fake)));
    let request = fuyu_contracts_clipboard::Id { id: "a".to_owned() };
    let detail = now(history.get(Caller::default(), request)).unwrap();
    assert_eq!(detail.text, None);
}
