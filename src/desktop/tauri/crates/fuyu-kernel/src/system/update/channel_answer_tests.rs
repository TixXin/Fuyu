use std::{future::Future, pin::Pin, time::Duration};

use tokio::time::Instant;

use super::*;

type Told = Result<Option<&'static str>, String>;
type Check = Pin<Box<dyn Future<Output = Told>>>;

fn after(ms: u64, answer: Told) -> Check {
    Box::pin(async move {
        tokio::time::sleep(Duration::from_millis(ms)).await;
        answer
    })
}

fn silent() -> Check {
    after(20_000, Err("timed out".to_owned()))
}

fn ask(site: Check, github: Check) -> (Result<Answer<&'static str>, String>, u64) {
    let runtime = tokio::runtime::Builder::new_current_thread().enable_time().start_paused(true).build().unwrap();
    runtime.block_on(async {
        let started = Instant::now();
        let answer = newest_answer(vec![(Origin::Site, site), (Origin::Github, github)], |version| version).await;
        (answer, started.elapsed().as_millis() as u64)
    })
}

fn told(found: Option<&'static str>, complete: bool) -> Result<Answer<&'static str>, String> {
    Ok(Answer { found, complete })
}

#[test]
fn both_answers_in_time_give_the_newest_version() {
    assert_eq!(ask(after(200, Ok(Some("1.2.0"))), after(2_500, Ok(Some("1.3.0")))), (told(Some("1.3.0"), true), 2_500));
}

#[test]
fn a_new_version_on_the_site_waits_three_more_seconds_for_github() {
    assert_eq!(ask(after(200, Ok(Some("1.2.0"))), silent()), (told(Some("1.2.0"), false), 3_200));
}

#[test]
fn a_new_version_on_github_waits_for_the_site_for_as_long_as_it_takes() {
    assert_eq!(ask(after(9_000, Ok(Some("1.3.0"))), after(200, Ok(Some("1.2.0")))), (told(Some("1.3.0"), true), 9_000));
    assert_eq!(ask(silent(), after(200, Ok(Some("1.2.0")))), (told(Some("1.2.0"), false), 20_000));
}

#[test]
fn up_to_date_is_only_said_after_every_source_had_its_time() {
    assert_eq!(ask(after(200, Ok(None)), after(9_000, Ok(Some("1.3.0")))), (told(Some("1.3.0"), true), 9_000));
    assert_eq!(ask(after(9_000, Ok(None)), after(200, Ok(None))), (told(None, true), 9_000));
    assert_eq!(ask(after(200, Ok(None)), silent()), (told(None, false), 20_000));
}

#[test]
fn a_failed_source_does_not_shorten_the_wait_for_the_other() {
    let refused = || after(100, Err("refused".to_owned()));
    assert_eq!(ask(refused(), after(9_000, Ok(None))), (told(None, false), 9_000));
    let (answer, at) = ask(refused(), silent());
    assert_eq!((answer.is_err(), at), (true, 20_000));
}

#[test]
fn the_same_version_is_taken_from_the_site_whoever_answers_first() {
    let runtime = tokio::runtime::Builder::new_current_thread().enable_time().start_paused(true).build().unwrap();
    let from = |ms: u64, name: &'static str| async move {
        tokio::time::sleep(Duration::from_millis(ms)).await;
        Ok(Some(("1.3.0", name)))
    };
    for (site, github) in [(200, 900), (900, 200)] {
        let checks = vec![(Origin::Site, from(site, "site")), (Origin::Github, from(github, "GitHub"))];
        let answer = runtime.block_on(newest_answer(checks, |(version, _)| version)).unwrap();
        assert_eq!(answer.found, Some(("1.3.0", "site")), "site {site} ms, GitHub {github} ms");
    }
}
