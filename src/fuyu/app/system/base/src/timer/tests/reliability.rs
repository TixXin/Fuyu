use super::*;

fn alert(id: &str, when: i64) -> At {
    At { notice: notice(id), ..at(id, when) }
}

fn repeat(id: &str) -> Every {
    Every { id: id.into(), millis: 1_000 }
}

#[test]
fn failed_release_hushes_now_and_retries_without_reviving_the_owner() {
    let mut rig = Rig::new("timer-release-failed");
    rig.timer.at("a", alert("ring", START)).unwrap();
    rig.timer.at("a", alert("later", START + MINUTE)).unwrap();
    rig.timer.every("a", repeat("tick")).unwrap();
    rig.timer.at("b", at("other", START + MINUTE)).unwrap();
    rig.shown.take();
    rig.events.take();
    let blocked = rig.dir.join("timer.json.tmp");
    fs::create_dir(&blocked).unwrap();
    assert_eq!(rig.timer.release("a").unwrap_err().code, Code::Failed);
    assert_eq!(rig.shown.take(), ["dismiss a ring"]);
    assert!(rig.pass(MINUTE).is_empty());
    assert!(rig.shown.take().is_empty());
    fs::remove_dir(blocked).unwrap();
    assert_eq!(rig.pass(1), ["b other"]);
    rig.restart();
    assert!(rig.pass(MINUTE).is_empty());
    assert!(rig.shown.take().is_empty());
}

#[test]
fn a_release_before_the_file_can_be_read_filters_the_recovered_slips() {
    let mut rig = Rig::new("timer-release-unreadable");
    rig.timer.at("a", alert("one", START + MINUTE)).unwrap();
    rig.timer.at("b", at("two", START + MINUTE)).unwrap();
    let path = rig.dir.join("timer.json");
    let saved = rig.dir.join("locked");
    fs::rename(&path, &saved).unwrap();
    fs::create_dir(&path).unwrap();
    rig.restart();
    assert!(rig.timer.release("a").is_err());
    fs::remove_dir(&path).unwrap();
    fs::rename(saved, path).unwrap();
    assert_eq!(rig.pass(MINUTE), ["b two"]);
    assert!(rig.shown.take().is_empty());
}

#[derive(Default)]
struct Delayed(Mutex<Vec<Presentation>>);

impl DueSink for Delayed {
    fn due(&self, _: &str, _: &Due, _: &Notice) {
        panic!("the shell has not accepted this banner");
    }

    fn present(&self, _: &str, due: &Due, _: &Notice, ticket: Presentation) {
        assert_eq!(due.seq, ticket.seq);
        self.0.lock().unwrap().push(ticket);
    }

    fn dismiss(&self, _: &str, _: &str) {}
}

fn delayed(rig: &Rig, shell: &Arc<Delayed>) -> Timer {
    Timer::new(Setup {
        file: Some(rig.dir.join("timer.json")),
        clock: rig.clock.clone(),
        events: rig.events.clone(),
        due: shell.clone(),
        threaded: false,
        #[cfg(windows)]
        messages: None,
    })
}

#[test]
fn a_queued_banner_is_invalid_after_cancel_even_if_the_same_id_rings_again() {
    let rig = Rig::new("timer-queued-cancel");
    let shell = Arc::new(Delayed::default());
    let timer = delayed(&rig, &shell);
    timer.at("a", alert("same", START)).unwrap();
    timer.step();
    assert!(timer.cancel("a", &Cancel { id: "same".into() }).unwrap());
    timer.at("a", alert("same", START)).unwrap();
    timer.step();
    let mut shown = Vec::new();
    for ticket in shell.0.lock().unwrap().drain(..) {
        let seq = ticket.seq;
        ticket.show(|| {
            shown.push(seq);
            true
        });
    }
    assert_eq!(shown, [2]);
}

#[test]
fn an_unheard_button_does_not_block_due_and_can_still_be_delivered_later() {
    let rig = Rig::new("timer-two-streams");
    let streams = Streams::default();
    let timer = Timer::new(Setup {
        file: None,
        clock: rig.clock.clone(),
        events: Arc::new(streams.clone()),
        due: rig.shown.clone(),
        threaded: false,
        #[cfg(windows)]
        messages: None,
    });
    let due = Heard::default();
    let mut listening = streams.listen("a", SERVICE, event::DUE, due.out::<Due>(), || {});
    assert!(begin(&mut listening).is_pending());
    timer.at("a", alert("one", START)).unwrap();
    timer.step();
    timer.acted("a", "one", "open").unwrap();
    timer.at("a", at("two", START)).unwrap();
    timer.step();
    let heard = due.take();
    assert_eq!(heard.len(), 2);
    assert_eq!(heard[1]["id"], "two");
    let acted = Heard::default();
    let mut buttons = streams.listen(
        "a", SERVICE, event::ACTED, acted.out::<fuyu_system_base::timer::Acted>(), || {},
    );
    assert!(begin(&mut buttons).is_pending());
    timer.resume();
    assert_eq!(acted.take()[0]["action"], "open");
}

#[test]
fn every_removes_the_saved_alarm_and_dismisses_the_old_notice() {
    let mut rig = Rig::new("timer-replace-every");
    rig.timer.at("a", alert("future", START + MINUTE)).unwrap();
    rig.timer.at("a", alert("now", START)).unwrap();
    rig.pass(0);
    rig.shown.take();
    rig.timer.every("a", repeat("now")).unwrap();
    assert_eq!(rig.shown.take(), ["dismiss a now"]);
    rig.timer.every("a", repeat("future")).unwrap();
    assert_eq!(rig.pass(1_000).len(), 2);
    rig.restart();
    assert!(rig.pass(MINUTE).is_empty());
    assert!(rig.timer.acted("a", "now", "open").is_err());
}

#[test]
fn unconfirmed_banners_recover_the_same_sequence_without_sending_due_twice() {
    let rig = Rig::new("timer-confirm");
    let shell = Arc::new(Delayed::default());
    let timer = delayed(&rig, &shell);
    timer.at("a", alert("tea", START)).unwrap();
    timer.step();
    timer.step();
    let first = shell.0.lock().unwrap().pop().unwrap();
    assert!(first.first);
    assert_eq!(rig.events.take()[0].body["seq"], first.seq);
    drop(timer);
    let timer = delayed(&rig, &shell);
    timer.step();
    let retry = shell.0.lock().unwrap().pop().unwrap();
    assert_eq!(retry.seq, first.seq);
    assert!(!retry.first);
    first.show(|| panic!("a ticket from the previous run is stale"));
    retry.show(|| false);
    timer.step();
    let accepted = shell.0.lock().unwrap().pop().unwrap();
    assert!(!accepted.first);
    accepted.show(|| true);
    timer.step();
    drop(timer);
    delayed(&rig, &shell).step();
    assert!(shell.0.lock().unwrap().is_empty());
    assert!(rig.events.take().is_empty());
}

#[test]
fn a_due_slip_is_saved_before_sound_and_delivery_and_retried_once() {
    let mut rig = Rig::new("timer-save-before-show");
    rig.timer.at("a", alert("tea", START)).unwrap();
    let blocked = rig.dir.join("timer.json.tmp");
    fs::create_dir(&blocked).unwrap();
    assert!(rig.pass(0).is_empty());
    assert!(rig.shown.take().is_empty());
    fs::remove_dir(blocked).unwrap();
    assert_eq!(rig.pass(1), ["a tea"]);
    assert_eq!(rig.shown.take(), ["show a tea tea"]);
    rig.restart();
    assert!(rig.pass(1).is_empty());
    assert!(rig.shown.take().is_empty());
}

#[test]
fn recovery_deduplicates_a_sequence_and_does_not_show_an_expired_notice() {
    let mut rig = Rig::new("timer-seq-recovery");
    let mut slip = alert("stale", START);
    slip.notice.as_mut().unwrap().expires_after_ms = Some(100);
    rig.timer.at("a", slip).unwrap();
    rig.events.refuse(true);
    rig.timer.step();
    rig.shown.take();
    let path = rig.dir.join("timer.json");
    let mut saved: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    let waiting = saved["waiting"].as_array_mut().unwrap();
    waiting.push(waiting[0].clone());
    let legacy = saved["ringing"][0].as_object_mut().unwrap();
    legacy.remove("shown");
    legacy.remove("announced");
    legacy.remove("due");
    fs::write(&path, serde_json::to_vec(&saved).unwrap()).unwrap();
    rig.clock.pass(MINUTE);
    rig.events.refuse(false);
    rig.restart();
    rig.timer.step();
    assert!(rig.shown.take().is_empty());
    let told = rig.events.take();
    assert_eq!(told.len(), 1);
    assert_eq!(told[0].body["missed"], true);
}
