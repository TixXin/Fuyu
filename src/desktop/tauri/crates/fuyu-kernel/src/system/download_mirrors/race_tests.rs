use std::{collections::HashMap, path::Path, sync::Mutex, time::Duration};

use serde::Deserialize;
use tokio::time::{sleep_until, Instant};

use super::*;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Shared {
    order: Vec<String>,
    direct: String,
    silent_ms: u64,
    max_racing: usize,
    watch_ms: u64,
    slow_kb_per_second: u64,
    patient_ms: u64,
    paused_ms: u64,
    cases: Vec<Case>,
}

#[derive(Deserialize)]
struct Case {
    name: String,
    hedge: Option<bool>,
    sources: HashMap<String, Vec<Vec<(u64, String)>>>,
    expect: Expect,
}

#[derive(Deserialize)]
struct Expect {
    winner: Option<String>,
    at: u64,
    launches: Vec<(String, u64)>,
    cancelled: Vec<String>,
}

fn shared() -> Shared {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../../../tests/fixtures/source-race.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

struct CancelNote<'a> {
    name: &'static str,
    ended: bool,
    cancelled: &'a Mutex<Vec<String>>,
}

impl Drop for CancelNote<'_> {
    fn drop(&mut self) {
        if !self.ended {
            self.cancelled.lock().unwrap().push(self.name.to_owned());
        }
    }
}

async fn play(steps: Vec<(u64, String)>, name: &'static str, lane: Lane, cancelled: &Mutex<Vec<String>>) -> Result<&'static str, String> {
    let mut note = CancelNote { name, ended: false, cancelled };
    let started = Instant::now();
    for (at, what) in steps {
        sleep_until(started + Duration::from_millis(at)).await;
        match what.as_str() {
            "moved" => lane.moved(),
            "claim" => lane.claim().await,
            size if size.ends_with(" KB") => lane.received(size[..size.len() - 3].parse::<usize>().unwrap() * 1024),
            "fail" => {
                note.ended = true;
                return Err("failed".to_owned());
            }
            other => {
                if other == "missing" {
                    lane.missing();
                }
                note.ended = true;
                return Ok(name);
            }
        }
    }
    std::future::pending().await
}

fn paused() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread().enable_time().start_paused(true).build().unwrap()
}

#[test]
fn the_race_follows_the_cases_shared_with_the_plugin_market() {
    let shared = shared();
    assert_eq!(SILENT, Duration::from_millis(shared.silent_ms));
    assert_eq!(MAX_RACING, shared.max_racing);
    assert_eq!(WATCH, Duration::from_millis(shared.watch_ms));
    assert_eq!(SLOW_BYTES, shared.slow_kb_per_second * 1024);
    assert_eq!(PATIENT, Duration::from_millis(shared.patient_ms));
    assert_eq!(PAUSED, Duration::from_millis(shared.paused_ms));
    assert_eq!(shared.direct, DIRECT);
    assert!(!shared.cases.is_empty());
    for case in shared.cases {
        paused().block_on(async {
            let started = Instant::now();
            let sources: Vec<Source> = shared
                .order
                .iter()
                .filter(|name| case.sources.contains_key(*name))
                .map(|name| Source { name: Box::leak(name.clone().into_boxed_str()), url: name.clone() })
                .collect();
            let launches = Mutex::new(Vec::new());
            let cancelled = Mutex::new(Vec::new());
            let ended = race(sources, case.hedge.unwrap_or(true), |_: &String| false, |source, lane| {
                let turn = launches.lock().unwrap().iter().filter(|(name, _): &&(String, u64)| name == source.name).count();
                launches.lock().unwrap().push((source.name.to_owned(), started.elapsed().as_millis() as u64));
                play(case.sources[source.name][turn].clone(), source.name, lane, &cancelled)
            })
            .await;
            let at = started.elapsed().as_millis() as u64;
            assert_eq!(ended.ok().map(|(_, name)| name.to_owned()), case.expect.winner, "{}", case.name);
            assert_eq!(at, case.expect.at, "{}", case.name);
            assert_eq!(*launches.lock().unwrap(), case.expect.launches, "{}", case.name);
            let mut cancelled = cancelled.into_inner().unwrap();
            let mut expected = case.expect.cancelled;
            cancelled.sort();
            expected.sort();
            assert_eq!(cancelled, expected, "{}", case.name);
        });
    }
}

#[test]
fn a_fatal_failure_stops_the_race_and_failures_keep_the_source_order() {
    let sources = || ["GitHub", "A", "B"].map(|name| Source { name, url: name.to_owned() }).to_vec();
    paused().block_on(async {
        let stopped = race(sources(), true, |error: &&str| *error == "disk", |source, _| async move {
            Err::<(), _>(if source.name == "A" { "disk" } else { "refused" })
        })
        .await;
        assert_eq!(stopped, Err(vec![("GitHub", "refused"), ("A", "disk")]));

        let failed = race(sources(), true, |_| false, |source, _| async move {
            tokio::time::sleep(Duration::from_secs(if source.name == "GitHub" { 9 } else { 1 })).await;
            Err::<(), _>(source.name)
        })
        .await;
        assert_eq!(failed, Err(vec![("GitHub", "GitHub"), ("A", "A"), ("B", "B")]));
    });
}

#[test]
fn a_download_that_cannot_carry_on_is_not_given_up_for_being_slow() {
    let sources = ["GitHub", "A"].map(|name| Source { name, url: name.to_owned() }).to_vec();
    paused().block_on(async {
        let asked = Mutex::new(Vec::new());
        let ended = race(sources, true, |_: &&str| false, |source, lane| {
            asked.lock().unwrap().push(source.name);
            async move {
                lane.stay();
                lane.claim().await;
                for _ in 0..60 {
                    tokio::time::sleep(Duration::from_secs(1)).await;
                    lane.received(10 * 1024);
                }
                Ok(())
            }
        })
        .await;
        assert_eq!(ended, Ok(((), "GitHub")));
        assert_eq!(*asked.lock().unwrap(), ["GitHub"]);
    });
}

#[test]
fn a_file_kept_in_memory_says_that_it_cannot_carry_on() {
    let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
    let url = format!("http://{}/file", server.server_addr());
    let serving = std::thread::spawn(move || {
        if let Ok(Some(request)) = server.recv_timeout(Duration::from_secs(5)) {
            let _ = request.respond(tiny_http::Response::from_data(vec![7; CLAIM_BYTES * 2]));
        }
    });
    let client = reqwest::Client::builder().no_proxy().timeout(Duration::from_secs(5)).build().unwrap();
    let lane = Lane::solo();
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let bytes = runtime.block_on(fetch_alone(&client, &url, 1024 * 1024, &lane)).unwrap();
    serving.join().unwrap();
    assert_eq!(bytes.len(), CLAIM_BYTES * 2);
    assert!(lane.board().stays);
}
