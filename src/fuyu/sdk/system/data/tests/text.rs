use std::{
    future::Future,
    pin::pin,
    sync::Arc,
    task::{Context, Poll, Waker},
};

use fuyu_api::{Caller, Failure};
use fuyu_system_data::text::{FakeText, Text, Texts};

fn now<T>(future: impl Future<Output = Result<T, Failure>>) -> Result<T, Failure> {
    let mut context = Context::from_waker(Waker::noop());
    match pin!(future).poll(&mut context) {
        Poll::Ready(answer) => answer,
        Poll::Pending => panic!("the fake answers at once"),
    }
}

fn me() -> Caller {
    Caller::of(&Arc::from("a"))
}

fn texts(of: &[&str]) -> Texts {
    Texts {
        texts: of.iter().map(|one| (*one).to_owned()).collect(),
    }
}

#[test]
fn the_fake_hands_texts_back_unchanged_until_an_answer_is_queued() {
    let fake = FakeText::default();
    let song = texts(&["聽著", "", "love"]);
    assert_eq!(now(fake.simplify(me(), song.clone())).unwrap(), song.texts);
    fake.answer_simplify(vec!["听着".into()]);
    assert_eq!(
        now(fake.simplify(me(), texts(&["聽著"]))).unwrap(),
        ["听着"]
    );
    assert_eq!(fake.asked_to_simplify(), [song, texts(&["聽著"])]);
    assert_eq!(fake.asked(), []);
}
