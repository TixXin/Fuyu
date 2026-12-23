use std::{future::Future, pin::Pin, time::Duration};

use tokio::time::Instant;

use super::*;

type Answer = Result<Option<&'static str>, String>;
type Check = Pin<Box<dyn Future<Output = Answer>>>;

fn after(ms: u64, answer: Answer) -> Check {
    Box::pin(async move {
        tokio::time::sleep(Duration::from_millis(ms)).await;
        answer
    })
}

fn silent() -> Check {
    after(20_000, Err("timed out".to_owned()))
}

fn ask(checks: Vec<Check>, patience: Patience) -> (Answer, u64) {
    let runtime = tokio::runtime::Builder::new_current_thread().enable_time().start_paused(true).build().unwrap();
    runtime.block_on(async {
        let started = Instant::now();
        let answer = newest_answer(checks, patience, |version| version).await;
        (answer, started.elapsed().as_millis() as u64)
    })
}

#[test]
fn both_answers_in_time_give_the_newest_version() {
    let checks = || vec![after(200, Ok(Some("1.2.0"))), after(2_500, Ok(Some("1.3.0")))];
    assert_eq!(ask(checks(), Patience::Asked), (Ok(Some("1.3.0")), 2_500));
    assert_eq!(ask(checks(), Patience::Background), (Ok(Some("1.3.0")), 2_500));
}

#[test]
fn a_new_version_waits_three_more_seconds_for_the_silent_source() {
    for patience in [Patience::Asked, Patience::Background] {
        assert_eq!(ask(vec![after(200, Ok(Some("1.2.0"))), silent()], patience), (Ok(Some("1.2.0")), 3_200));
    }
}

#[test]
fn up_to_date_is_only_told_to_the_user_after_every_source_had_its_time() {
    let late = || vec![after(200, Ok(None)), after(9_000, Ok(Some("1.3.0")))];
    assert_eq!(ask(late(), Patience::Asked), (Ok(Some("1.3.0")), 9_000));
    assert_eq!(ask(late(), Patience::Background), (Ok(None), 3_200));
    assert_eq!(ask(vec![after(200, Ok(None)), silent()], Patience::Asked), (Ok(None), 20_000));
}

#[test]
fn a_failed_source_does_not_shorten_the_wait_for_the_other() {
    for patience in [Patience::Asked, Patience::Background] {
        assert_eq!(ask(vec![after(100, Err("refused".to_owned())), after(9_000, Ok(None))], patience), (Ok(None), 9_000));
        let (answer, at) = ask(vec![after(100, Err("refused".to_owned())), silent()], patience);
        assert_eq!((answer.is_err(), at), (true, 20_000));
    }
}
