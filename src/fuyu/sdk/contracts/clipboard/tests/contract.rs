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

    let keep = SetFavorite::new(vec![older.clone()], true);
    assert_eq!(now(history.set_favorite(Caller::default(), keep)).unwrap().count, 1);
    let both = Ids::new(vec![older.clone(), newer.clone()]);
    assert_eq!(now(history.remove(Caller::default(), both)).unwrap().count, 1);
    let favorites = List::new().with_only(Only::Favorites);
    assert_eq!(now(history.list(Caller::default(), favorites)).unwrap().total, 1);
    assert_eq!(now(history.restore(Caller::default(), ())).unwrap().count, 1);

    let copy = CopyEntry::new(older.clone()).with_plain(true);
    now(history.copy(Caller::default(), copy.clone())).unwrap();
    assert_eq!(fake.copied(), vec![copy]);
    let gone = CopyEntry::new("none".to_owned()).with_plain(false);
    let refused = now(history.copy(Caller::default(), gone)).unwrap_err();
    assert!(refused.is(Failure::NOT_FOUND));
}

#[test]
fn a_masked_entry_hands_out_no_text() {
    let fake = FakeHistory::default();
    let masked = fuyu_contracts_clipboard::Entry::new().with_id("a".to_owned()).with_masked(true);
    fake.put(masked, Some("secret".to_owned()));
    let history = HistoryV1::proxy(HistoryV1::serve(Arc::new(fake)));
    let request = fuyu_contracts_clipboard::Id::new("a".to_owned());
    let detail = now(history.get(Caller::default(), request)).unwrap();
    assert_eq!(detail.text, None);
}

#[test]
fn writes_require_explicit_values_even_to_clear() {
    use fuyu_api::decode;
    use fuyu_contracts_clipboard::{EditText, SetNote};

    assert!(decode::<SetNote>(br#"{"id":"x"}"#).is_err());
    assert!(decode::<SetNote>(br#"{"id":"x","note":null}"#).is_err());
    assert!(decode::<SetNote>(br#"{"note":"a"}"#).is_err());
    assert!(decode::<EditText>(br#"{"id":"x"}"#).is_err());
    assert!(decode::<SetFavorite>(br#"{"ids":["x"]}"#).is_err());
    assert!(decode::<SetFavorite>(br#"{"ids":[2],"favorite":false}"#).is_err());
    assert_eq!(decode::<SetNote>(br#"{"id":"x","note":""}"#).unwrap().note, "");
    assert!(!decode::<SetFavorite>(br#"{"ids":["x"],"favorite":false}"#).unwrap().favorite);
}

#[test]
fn large_records_fit_even_after_escaping_and_keep_utf8_boundaries() {
    use fuyu_contracts_clipboard::{Detail, ReadPart};
    let fake = Arc::new(FakeHistory::default());
    let text = "\0".repeat((512 << 10) - 1) + &"浮".repeat(2_000_000);
    let id = fake.add(&text);
    let history = HistoryV1::proxy(HistoryV1::serve(fake));
    let mut result = String::new();
    loop {
        let request = ReadPart::new(id.clone()).with_html(false).with_offset(result.len() as u64);
        let part = now(history.get_part(Caller::default(), request)).unwrap();
        assert!(fuyu_api::encode(&part).unwrap().len() < fuyu_api::Parts::BODY_LIMIT);
        result.push_str(&part.value.unwrap());
        let Some(next) = part.next else { break };
        assert_eq!(next, result.len() as u64);
    }
    assert_eq!(result, text);
    let mut detail = Detail::new().with_html(Some("浮屿".into()));
    assert_eq!(detail.part(true, 3).unwrap().value.as_deref(), Some("屿"));
    assert!(detail.part(true, 1).unwrap_err().is(Failure::BAD_PARAMS));
    detail.entry.masked = true;
    assert_eq!(detail.part(true, 0).unwrap().value, None);
}
