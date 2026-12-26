use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use super::{LONG, request};
use crate::message::{ReplyHead, Request, new_id};
use crate::{Client, Endpoint, Outcome, frame, os};

fn serving(serve: impl FnOnce(os::Listener) + Send + 'static) -> (std::path::PathBuf, Client) {
    let home = std::env::temp_dir().join(format!("fuyu-relay-test-{}", new_id().unwrap()));
    let endpoint = Endpoint::new(&home);
    endpoint.record_program(&std::env::current_exe().unwrap()).unwrap();
    let listener = os::Listener::bind(&endpoint).unwrap();
    thread::spawn(move || serve(listener));
    let mut client = Client::new(endpoint);
    client.reconnect = Duration::from_secs(1);
    (home, client)
}

fn hear(listener: &mut os::Listener) -> (os::Stream, Request) {
    let mut stream = listener.accept().unwrap();
    let request = stream.within(LONG, frame::read_request).unwrap();
    (stream, request)
}

#[test]
fn an_app_that_keeps_hanging_up_is_given_up_long_before_the_wait_ends() {
    let heard = Arc::new(AtomicUsize::new(0));
    let hearing = heard.clone();
    let (home, client) = serving(move |mut listener| {
        loop {
            let _hung_up = hear(&mut listener);
            hearing.fetch_add(1, Ordering::SeqCst);
        }
    });
    let began = Instant::now();
    assert_eq!(client.send(&request("ls")), Outcome::HandBack);
    assert!(began.elapsed() < Duration::from_secs(30));
    assert!(heard.load(Ordering::SeqCst) >= 2);
    std::fs::remove_dir_all(home).ok();
}

#[test]
fn a_connection_that_held_for_a_while_gets_the_whole_time_to_return() {
    let (home, client) = serving(move |mut listener| {
        drop(hear(&mut listener));
        let held = hear(&mut listener);
        thread::sleep(Duration::from_millis(1500));
        drop(held);
        let (mut stream, asked) = hear(&mut listener);
        let head = serde_json::to_vec(&ReplyHead { id: asked.id, answered: true }).unwrap();
        frame::write(&mut stream, &head, b"ok").unwrap();
        stream.wait_for_ack(LONG);
    });
    assert_eq!(client.send(&request("ls")), Outcome::Answer(b"ok".to_vec()));
    std::fs::remove_dir_all(home).ok();
}
