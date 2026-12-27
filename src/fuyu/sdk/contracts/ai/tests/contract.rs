use std::future::Future;
use std::pin::pin;
use std::sync::Arc;
use std::task::{Context, Poll, Waker};

use fuyu_api::{Caller, Contract, Failure};
use fuyu_contracts_ai::ai::{AiV1, Ask, Choice, Format, Message, Picture, Piece, Which};
use fuyu_contracts_ai::ask::{Open, QuickAsk};
use fuyu_contracts_ai::codes::{self, Kind, kind};
use fuyu_contracts_ai::engines::{self, Answer, Id, Job, Taken, TranslatorEnginesV1, Work};
use fuyu_contracts_ai::fake::{FakeAi, FakeAsk, FakeTranslator, FakeTranslatorEngines};
use fuyu_contracts_ai::translator::{Rewrite, Task, Translate, TranslatorV1};
use fuyu_plugin::collect;

#[test]
fn quick_ask_remembers_the_text_it_was_given() {
    let fake = FakeAsk::default();
    assert_eq!(serde_json::from_str::<Open>("{}").unwrap(), Open::default());
    now(fake.open(Caller::default(), Open::new().with_text("hi".to_owned()))).unwrap();
    assert_eq!(fake.opened(), [Open::new().with_text("hi".to_owned())]);
}

fn now<T>(work: impl Future<Output = T>) -> T {
    match pin!(work).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(done) => done,
        Poll::Pending => panic!("a fake answers at once"),
    }
}

fn from(engine: &str) -> Piece {
    Piece::from_engine(engine.to_owned(), false)
}

fn text(text: &str) -> Piece {
    Piece::text(text.to_owned())
}

#[test]
fn questions_and_translations_may_take_as_long_as_they_promise() {
    assert_eq!(AiV1::WITHIN, [("ask", 300)]);
    assert_eq!(TranslatorV1::WITHIN, [("translate", 120), ("rewrite", 120)]);
}

#[test]
fn a_picture_travels_as_a_number() {
    let picture = Picture::new(7, Format::Jpeg);
    let messages = vec![Message::user("看图").with_pictures(vec![picture])];
    let ask = Ask::new(messages);
    let wire = serde_json::to_value(&ask).unwrap();
    assert_eq!(wire["messages"][0]["pictures"], serde_json::json!([{ "blob": 7, "format": "jpeg" }]));
    assert_eq!(serde_json::from_value::<Ask>(wire).unwrap(), ask);
    let short: Ask = serde_json::from_str(r#"{"messages":[{"text":"hi"}]}"#).unwrap();
    assert_eq!(short.messages, [Message::user("hi")]);
    assert_eq!(serde_json::from_str::<Translate>(r#"{"text":"hi"}"#).unwrap().direction, "auto");
}

#[test]
fn the_fake_model_answers_in_pieces_and_can_break_off() {
    let fake = Arc::new(FakeAi::default());
    let api = AiV1::proxy(AiV1::serve(fake.clone()));
    let ask = || Ask::new(vec![Message::user("一")]);
    let status = now(api.status(Caller::default(), Which::default())).unwrap();
    assert_eq!((status.ready, status.missing.as_deref()), (false, Some(codes::NO_KEY)));
    fake.answer(&["你", "好"]);
    fake.fail(&["半"], Failure::new(codes::ASK_CUT_OFF, "cut off"));
    assert!(now(api.status(Caller::default(), Which::default())).unwrap().ready);
    let (out, heard) = collect::<Piece>();
    assert_eq!(now(api.ask(Caller::default(), ask(), out)), Ok(()));
    assert_eq!(heard.take().unwrap(), [from("fake"), text("你"), text("好")]);
    let (out, heard) = collect::<Piece>();
    assert!(now(api.ask(Caller::default(), ask(), out)).unwrap_err().is(codes::ASK_CUT_OFF));
    assert_eq!(heard.take().unwrap(), [from("fake"), text("半")]);
    assert_eq!(fake.asked().len(), 2);
}

#[test]
fn the_fake_translator_echoes_unless_told_otherwise() {
    let fake = Arc::new(FakeTranslator::default());
    let api = TranslatorV1::proxy(TranslatorV1::serve(fake.clone()));
    let hello = |choice: Option<Choice>| Translate::new("hi".into()).with_choice(choice);
    assert_eq!(now(api.translate(Caller::default(), hello(None))).unwrap().text, "[auto]hi");
    fake.answer(&["你好"]);
    let choice = Choice::new("ecdict".into()).with_model(None);
    let made = now(api.translate(Caller::default(), hello(Some(choice)))).unwrap();
    assert_eq!((made.text.as_str(), made.engine.as_str()), ("你好", "ecdict"));
    fake.fail(Failure::new(codes::NO_KEY, "no key"));
    let (out, _) = collect::<Piece>();
    let request = Rewrite::new("hi".into(), Task::Polish);
    assert!(now(api.rewrite(Caller::default(), request, out)).unwrap_err().is(codes::NO_KEY));
    assert_eq!((fake.translated().len(), fake.rewritten().len()), (2, 1));
}

#[test]
fn the_fake_registry_hands_out_jobs() {
    let fake = Arc::new(FakeTranslatorEngines::default());
    let api = TranslatorEnginesV1::proxy(TranslatorEnginesV1::serve(fake.clone()));
    let engine = engines::Engine::new("ecdict".into()).with_ready(true);
    assert_eq!(now(api.put(Caller::default(), engine)), Ok(()));
    let work = Work::translate("cat".into(), "auto".into());
    let wanted = fake.job(Taken::new("ecdict".into(), work.clone()).with_model(None));
    assert_eq!(now(api.take(Caller::default(), Job::new(wanted.job))).unwrap().work, work);
    let answer = Answer::new(wanted.job).with_text(Some("猫".into())).with_problem(None);
    assert_eq!(now(api.answer(Caller::default(), answer.clone())), Ok(true));
    assert_eq!(now(api.answer(Caller::default(), answer)), Ok(false));
    assert_eq!(now(api.remove(Caller::default(), Id::new("ecdict".into()))), Ok(true));
    assert!(fake.engines().is_empty());
}

#[test]
fn a_code_tells_what_to_do_next() {
    assert_eq!(kind(codes::NO_KEY), Kind::Setup);
    assert_eq!(kind(codes::NO_ADDRESS), Kind::Setup);
    assert_eq!(kind(codes::ASK_EMPTY), Kind::Empty);
    assert_eq!(kind(codes::TOO_LONG), Kind::Caller);
    assert_eq!(kind(codes::ENGINE_GONE), Kind::Unsupported);
    assert_eq!(kind(codes::SERVICE_DOWN), Kind::Service);
    assert_eq!(kind("translation.http"), Kind::Service);
}

#[test]
fn new_sources_are_kept_and_broken_accounts_are_skipped() {
    let told = serde_json::json!({ "accounts": [
        { "id": "claudeCode", "usage": { "source": "api" } },
        { "id": 123 },
        { "id": "later", "usage": { "source": "somethingNewer" } },
        { "id": "cursor", "usage": { "source": "cursor" } },
    ] });
    let report: fuyu_contracts_ai::usage::Report = serde_json::from_value(told).unwrap();
    let ids: Vec<&str> = report.accounts.iter().map(|account| account.id.as_str()).collect();
    assert_eq!(ids, ["claudeCode", "later", "cursor"]);
}

#[test]
fn optional_parts_do_not_hide_later_text_or_weaken_required_parts() {
    let (all, collected) = collect::<Piece>();
    let words = Arc::new(std::sync::Mutex::new(String::new()));
    let kept = words.clone();
    let (one, handled) = fuyu_plugin::each::<Piece>(move |part| {
        if let Piece::Text { text, .. } = part {
            kept.lock().unwrap().push_str(&text);
        }
    });
    for sink in [all.into_parts(), one.into_parts()] {
        sink.give(br#"{"type":"text","text":"a"}"#.to_vec());
        sink.give(br#"{"type":"progress","required":false}"#.to_vec());
        sink.give(br#"{"type":"text","text":"b"}"#.to_vec());
    }
    assert!(matches!(collected.take().unwrap().as_slice(), [Piece::Text { .. }, Piece::Unknown(_), Piece::Text { .. }]));
    handled.done().unwrap();
    assert_eq!(*words.lock().unwrap(), "ab");
    assert!(fuyu_api::decode::<Piece>(br#"{"type":"progress","required":true}"#).is_err());
    assert!(fuyu_api::decode::<Piece>(br#"{"type":"text"}"#).is_err());
}
