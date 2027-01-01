use std::sync::{Arc, Mutex};

use fuyu_api::{
    Inbound, Outbound, PluginRuntime::{self, Node, Rust}, Point, Surface, raw,
    view::{Action, Amount, Trail},
};
use serde_json::json;
use tokio::time::{Duration, Instant, advance};

use crate::{
    AnswerOutcome, Kernel, Placed, PluginRecord, Running, Status, TrailStamp, lock,
    unit::{Msg, Phase, Unit, pump::tests::setup},
};

mod lifecycle;

const FIVE: Duration = Duration::from_secs(5);

fn at(id: &str) -> Surface {
    Surface::new(Point::Collapsed, id)
}

fn post(runtime: PluginRuntime, surface: &Surface, ttl: Option<u64>) -> Outbound {
    let content = if runtime == Node {
        let mut value = json!({"name": "进度", "on": "false"});
        if let Some(ms) = ttl {
            value["ttl_ms"] = json!(ms);
        }
        raw(&value)
    } else {
        let trail = Trail::new().with_name("进度".into()).with_on(Action::of(&false));
        raw(&match ttl {
            Some(ms) => trail.with_ttl_ms(ms),
            None => trail,
        })
    };
    Outbound::Put { surface: surface.clone(), content: content.unwrap() }
}

async fn send(u: &mut Unit, batch: &[Outbound]) {
    u.hear(Msg::Answer {
        run: u.run, bytes: serde_json::to_vec(batch).unwrap(), last: true, consumed: None,
    }).await;
}

fn row(k: &Kernel, surface: &Surface) -> (Placed, TrailStamp) {
    k.placed_trails().into_iter().find(|(placed, _)| &placed.surface == surface).unwrap()
}

#[tokio::test(start_paused = true)]
async fn five_seconds_hide_the_old_target_even_before_the_idle_unit_takes_its_turn() {
    for runtime in [Rust, Node] {
        let (k, mut u, mail) = setup(runtime);
        let (a, b, c) = (at("a"), at("b"), at("c"));
        let started = Instant::now();
        send(&mut u, &[post(runtime, &a, Some(5000)), post(runtime, &b, Some(0))]).await;
        assert_eq!(u.next_deadline(), Some(started + FIVE));
        let (old, held) = row(&k, &a);
        advance(Duration::from_millis(4999)).await;
        u.tick().await;
        send(&mut u, &[post(runtime, &c, Some(1))]).await;
        assert_eq!(k.placed(Point::Collapsed).len(), 2);
        assert_eq!(row(&k, &a).0.revision, old.revision);
        assert!(row(&k, &a).1.same_action(&held));
        assert!(!k.placed_trails().iter().any(|(item, _)| item.surface == c));
        advance(Duration::from_millis(1)).await;
        assert!(!k.placed_trails().iter().any(|(_, stamp)| stamp.same_presence(&held)));
        assert_eq!(k.placed(Point::Collapsed)[0].surface, b);
        u.tick().await;
        assert_eq!(k.0.board.remove(&u.id, &a), None);
        send(&mut u, &[post(runtime, &c, None)]).await;
        advance(Duration::from_secs(3600)).await;
        u.tick().await;
        assert_eq!(k.placed_trails().len(), 2);
        assert_eq!(u.next_deadline(), None);
        assert!(matches!(u.phase, Phase::Idle) && u.beginning.is_none());
        assert!(u.calm() && !u.wants_to_run() && mail.is_empty());
    }
}

#[tokio::test(start_paused = true)]
async fn same_bytes_and_progress_refresh_the_clock_without_changing_the_action() {
    for runtime in [Rust, Node] {
        let (k, mut u, _mail) = setup(runtime);
        let a = at("download");
        send(&mut u, &[post(runtime, &a, Some(5000))]).await;
        let (first, held) = row(&k, &a);
        let stale = k.0.board.next_trail(&u.id).unwrap();
        advance(Duration::from_secs(4)).await;
        send(&mut u, &[post(runtime, &a, Some(5000))]).await;
        let (again, current) = row(&k, &a);
        assert_ne!(again.revision, first.revision);
        assert!(held.same_action(&current));
        advance(Duration::from_secs(2)).await;
        u.tick().await;
        let update = serde_json::from_str::<Trail>(row(&k, &a).0.content.get()).unwrap()
            .with_progress(Some(Amount::Value(0.5))).with_ttl_ms(1000);
        send(&mut u, &[Outbound::Put { surface: a.clone(), content: raw(&update).unwrap() }]).await;
        let (latest, stamp) = row(&k, &a);
        assert!(held.same_presence(&stamp) && held.same_action(&stamp));
        assert_eq!(u.next_deadline(), Some(Instant::now() + Duration::from_secs(1)));
        advance(Duration::from_secs(1)).await;
        assert!(k.0.board.expire_trail(stale, Instant::now()).is_none());
        assert_eq!(k.0.board.remove(&u.id, &a), Some((latest.revision, false)));
    }
}

#[tokio::test(start_paused = true)]
async fn rejected_reposts_leave_the_current_revision_action_and_time_untouched() {
    for runtime in [Rust, Node] {
        let (k, mut u, _mail) = setup(runtime);
        let a = at("job");
        send(&mut u, &[post(runtime, &a, None)]).await;
        let (permanent, _) = row(&k, &a);
        send(&mut u, &[Outbound::Put {
            surface: a.clone(), content: raw(&json!({"name":"坏期限", "ttl_ms":"5000"})).unwrap(),
        }]).await;
        assert_eq!(row(&k, &a).0.revision, permanent.revision);
        assert_eq!(u.next_deadline(), None);
        let end = Instant::now() + FIVE;
        send(&mut u, &[post(runtime, &a, Some(5000))]).await;
        let (old, held) = row(&k, &a);
        advance(Duration::from_secs(3)).await;
        for bad in [
            json!({"name":"坏期限", "ttl_ms":-1}),
            json!({"name":"坏内容", "text":false, "ttl_ms":0}),
            json!({"name":"坏动作", "on":"[", "ttl_ms":50000}),
            json!({"name":"太长", "text":"x".repeat(fuyu_api::view::BYTE_LIMIT)}),
        ] {
            send(&mut u, &[Outbound::Put { surface: a.clone(), content: raw(&bad).unwrap() }]).await;
            let (item, stamp) = row(&k, &a);
            assert_eq!(item.revision, old.revision);
            assert!(stamp.same_action(&held));
            assert_eq!(u.next_deadline(), Some(end));
        }
        advance(Duration::from_secs(2)).await;
        u.tick().await;
        assert!(k.placed_trails().is_empty() && u.next_deadline().is_none());
    }
}

#[tokio::test(start_paused = true)]
async fn zero_and_omission_cancel_and_withdrawal_breaks_the_binding() {
    for runtime in [Rust, Node] {
        for permanent in [None, Some(0)] {
            let (k, mut u, _mail) = setup(runtime);
            let a = at("job");
            send(&mut u, &[post(runtime, &a, Some(5000))]).await;
            let (_, first) = row(&k, &a);
            advance(Duration::from_secs(1)).await;
            send(&mut u, &[post(runtime, &a, permanent)]).await;
            assert_eq!(u.next_deadline(), None);
            advance(FIVE).await;
            u.tick().await;
            assert!(first.same_action(&row(&k, &a).1));
            send(&mut u, &[post(runtime, &a, Some(2000))]).await;
            send(&mut u, &[Outbound::Remove { surface: a.clone() }]).await;
            assert_eq!(u.next_deadline(), None);
            send(&mut u, &[post(runtime, &a, Some(5000))]).await;
            advance(Duration::from_secs(2)).await;
            u.tick().await;
            assert!(!first.same_presence(&row(&k, &a).1));
            advance(Duration::from_secs(3)).await;
            u.tick().await;
            assert!(k.placed_trails().is_empty());
        }
    }
}

#[tokio::test(start_paused = true)]
async fn either_instance_can_expire_first_and_the_survivor_gets_its_own_binding() {
    let plain = at("job");
    let named = at("job").with_instance(Some("one#two".into()));
    for runtime in [Rust, Node] {
        for (a, b) in [(&plain, &named), (&named, &plain)] {
            let (k, mut u, _mail) = setup(runtime);
            send(&mut u, &[post(runtime, a, Some(5000))]).await;
            let (old, held) = row(&k, a);
            advance(Duration::from_secs(1)).await;
            send(&mut u, &[post(runtime, b, Some(2000))]).await;
            assert!(k.placed_trails().iter().all(|(_, stamp)| !stamp.is_unique()));
            advance(Duration::from_secs(2)).await;
            u.tick().await;
            let (item, stamp) = row(&k, a);
            assert_eq!(k.placed_trails().len(), 1);
            assert_eq!(item.revision, old.revision);
            assert!(stamp.is_unique() && !stamp.same_action(&held) && !stamp.same_presence(&held));
            advance(Duration::from_secs(2)).await;
            u.tick().await;
            assert!(k.placed_trails().is_empty() && u.next_deadline().is_none());
        }
    }
}

#[tokio::test(start_paused = true)]
async fn a_put_winning_the_race_with_the_timeout_frees_space_and_cannot_extend_the_old_action() {
    for runtime in [Rust, Node] {
        let (k, mut u, _mail) = setup(runtime);
        let (a, b, c) = (at("a"), at("b"), at("c"));
        send(&mut u, &[post(runtime, &a, Some(5000)), post(runtime, &b, Some(5000))]).await;
        let (_, held) = row(&k, &a);
        advance(FIVE).await;
        send(&mut u, &[post(runtime, &c, None), post(runtime, &a, Some(5000))]).await;
        u.tick().await;
        assert_eq!(k.placed_trails().len(), 2);
        assert_eq!(k.0.board.remove(&u.id, &b), None);
        let (_, fresh) = row(&k, &a);
        assert!(!fresh.same_presence(&held) && !fresh.same_action(&held));
        assert_eq!(u.next_deadline(), Some(Instant::now() + FIVE));
        advance(FIVE).await;
        u.tick().await;
        assert_eq!(k.placed(Point::Collapsed).len(), 1);
        assert_eq!(k.placed(Point::Collapsed)[0].surface, c);
    }
}

#[tokio::test(start_paused = true)]
async fn maximum_milliseconds_do_not_overflow_expire_early_or_spin() {
    for runtime in [Rust, Node] {
        let (k, mut u, mail) = setup(runtime);
        let a = at("long");
        send(&mut u, &[post(runtime, &a, Some(u64::MAX)), post(runtime, &at("short"), Some(5000))]).await;
        advance(FIVE).await;
        u.tick().await;
        let (old, _) = row(&k, &a);
        assert_eq!(k.placed_trails().len(), 1);
        for _ in 0..2 {
            let wait = u.next_deadline().unwrap().duration_since(Instant::now());
            assert!(wait >= Duration::from_secs(86400));
            advance(wait).await;
            u.tick().await;
            assert_eq!(row(&k, &a).0.revision, old.revision);
            assert!(u.calm() && mail.is_empty());
        }
    }
}

#[derive(Default)]
struct Recorder(Mutex<Vec<Inbound>>);

impl Running for Recorder {
    fn stop(&self) {}

    fn turn(&self, _: u32, batch: Vec<u8>) {
        lock(&self.0).extend(serde_json::from_slice::<Vec<Inbound>>(&batch).unwrap());
    }
}

#[tokio::test(start_paused = true)]
async fn the_live_action_can_be_queued_and_expiry_neither_replays_it_nor_sends_closed() {
    for runtime in [Rust, Node] {
        let (k, mut u, mut mail) = setup(runtime);
        let a = at("job");
        let log = Arc::new(Recorder::default());
        u.copy = Some(log.clone());
        u.phase = Phase::Running;
        u.show(Status::Running);
        send(&mut u, &[post(runtime, &a, Some(5000))]).await;
        let (_, held) = row(&k, &a);
        let Some(PluginRecord::Installed(state)) = k.plugin_states().remove(&*u.id) else { panic!() };
        let receipt = k.submit_trail(&u.id, &state, a.clone(), Action::of(&false)).unwrap();
        u.hear(mail.try_recv().unwrap()).await;
        assert_eq!(receipt.await, AnswerOutcome::Queued);
        u.pump();
        send(&mut u, &[]).await;
        advance(FIVE).await;
        assert!(!k.placed_trails().iter().any(|(_, stamp)| stamp.same_action(&held)));
        u.tick().await;
        u.pump();
        assert!(matches!(&lock(&log.0)[..], [Inbound::Act { surface, act, .. }]
            if *surface == a && act.action == Action::of(&false)));
        assert!(mail.is_empty() && u.calm());
    }
}
