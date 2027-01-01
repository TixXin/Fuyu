use super::*;
use crate::{Patience, fake::{self, World}};

const ID: &str = "@sample/paper";
const POINTS: &str = r#"points = [
    { kind = "island.page/v2", id = "main", title = { zh = "页", en = "Page" } },
    { kind = "island.banner/v2", id = "paper", title = { zh = "纸", en = "Paper" } },
    { kind = "island.banner/v2", id = "body", title = { zh = "正文", en = "Body" } },
    { kind = "island.banner/v2", id = "late", title = { zh = "旧卡", en = "Late" } }
]"#;

#[derive(Debug, PartialEq, Eq)]
enum Seen {
    Start,
    Answer,
    Delivery(u64, DeliveryState),
    Close(String, Closed),
}

use Seen::*;

type Trace = Arc<Mutex<Vec<(&'static str, Seen)>>>;

fn record(trace: &Trace, name: &'static str, message: &Inbound) {
    let event = match message {
        Inbound::Start(_) => Start,
        Inbound::Act { act, .. } => {
            assert_eq!(act.action, Action::of(&"blue"));
            Answer
        }
        Inbound::Delivery { revision, state, .. } => Delivery(*revision, *state),
        Inbound::Closed { surface, why } => Close(surface.id.clone(), *why),
        _ => return,
    };
    lock(trace).push((name, event));
}

fn put(out: &mut fake::Out, id: &str, card: Banner) {
    out.said.push(Outbound::Put { surface: at(id), content: raw(&card).unwrap() });
}

fn script(world: &World, trace: &Trace, name: &'static str, trial: Option<(u64, bool)>) {
    let trace = trace.clone();
    let kernel = Arc::downgrade(&world.kernel);
    world.fakes.script(name, move || {
        let trace = trace.clone();
        let kernel = kernel.clone();
        fake::plain(&[], move |message, out| {
            record(&trace, name, message);
            match message {
                Inbound::Start(_) => {
                    if let Some((old, _)) = trial {
                        kernel.upgrade().unwrap().finish_banner(ID, CARD, old, Closed::HandedBack);
                        put(out, CARD, request());
                        put(out, "body", body());
                    }
                }
                Inbound::Render { id, .. } if matches!(trial, Some((_, true))) => {
                    out.said.pop();
                    out.done(*id, serde_json::Value::Null);
                }
                Inbound::Command { id, command, .. } => {
                    if command == "post" {
                        put(out, CARD, request());
                        put(out, "body", body());
                        put(out, "late", Banner::new().with_title("消息".into()));
                    }
                    out.done(*id, serde_json::Value::Null);
                }
                _ => {}
            }
            Ok(())
        })
    });
}

async fn install(world: &World, runtime: PluginRuntime, name: &str, reject: bool) {
    let more = format!("runtime = \"{}\"\n{POINTS}", runtime.as_str());
    let folder = world.package(ID, "1.0.0", name, &more);
    if runtime == Node {
        std::fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
    }
    let result = world.kernel.install(folder, false, Patience::User).await;
    assert_eq!(result.is_err(), reject);
    world.up(ID).await;
}

async fn original(runtime: PluginRuntime) -> (World, Trace) {
    let world = World::new();
    world.fakes.node.store(true, Ordering::SeqCst);
    let trace = Trace::default();
    script(&world, &trace, "a", None);
    install(&world, runtime, "a", false).await;
    world.kernel.command(ID, "post", None).await.unwrap();
    assert_eq!(std::mem::take(&mut *lock(&trace)), [("a", Start)]);
    (world, trace)
}

#[tokio::test(start_paused = true)]
async fn trial_close_never_reaches_the_candidate_and_rollback_keeps_only_the_unremoved_card() {
    for (from, to) in SWAPS {
        for reject in [false, true] {
            let (world, trace) = original(from).await;
            let k = &world.kernel;
            let old = k.banner_revision(ID, CARD).unwrap();
            let late = k.banner_revision(ID, "late").unwrap();
            let old_body = k.banner_revision(ID, "body").unwrap();
            k.banner_delivery(ID, "body", old_body, DeliveryState::Shown);
            k.command(ID, "sync", None).await.unwrap();
            assert_eq!(std::mem::take(&mut *lock(&trace)), [("a", Delivery(old_body, DeliveryState::Shown))]);
            let owner = lock(&k.0.book).packages[ID].clone();
            script(&world, &trace, "b", Some((old, reject)));
            install(&world, to, "b", reject).await;
            assert_eq!(Arc::ptr_eq(&owner, &lock(&k.0.book).packages[ID]), reject);
            assert_eq!(k.banner_revision(ID, "late"), Some(late));
            let current = k.banner_revision(ID, "body").unwrap();
            assert_eq!(current == old_body, reject);
            k.finish_banner(ID, "body", old_body, Closed::Expired);
            k.finish_banner(ID, "late", late, Closed::Dismissed);
            k.finish_banner(ID, CARD, old, Closed::Acted);
            let mut expected = vec![("b", Start)];
            if reject {
                assert_eq!(k.banner_revision(ID, CARD), None);
                expected.extend([
                    ("a", Start),
                    ("a", Close("body".into(), Closed::Expired)),
                    ("a", Delivery(late, DeliveryState::Unavailable)),
                    ("a", Close("late".into(), Closed::Dismissed)),
                ]);
            } else {
                assert_eq!(k.banner_revision(ID, "body"), Some(current));
                let fresh = k.banner_revision(ID, CARD).unwrap();
                assert_ne!(fresh, old);
                let ticket = k.answer_ticket(ID, CARD, fresh, 0);
                ticket.submit();
                assert_eq!(ticket.wait().await, AnswerOutcome::Queued);
                k.finish_banner(ID, CARD, fresh, Closed::Acted);
                expected.extend([
                    ("b", Answer),
                    ("b", Delivery(fresh, DeliveryState::Unavailable)),
                    ("b", Close(CARD.into(), Closed::Acted)),
                ]);
            }
            k.command(ID, "sync", None).await.unwrap();
            assert_eq!(*lock(&trace), expected, "{from:?} -> {to:?}");
            k.close().await;
        }
    }
}

#[tokio::test(start_paused = true)]
async fn idle_wakes_only_for_dismissal_or_a_missing_delivery_receipt() {
    for runtime in [Rust, Node] {
        let (world, trace) = original(runtime).await;
        let k = &world.kernel;
        let shown = k.banner_revision(ID, CARD).unwrap();
        let queued = k.banner_revision(ID, "body").unwrap();
        let missing = k.banner_revision(ID, "late").unwrap();
        k.banner_delivery(ID, CARD, shown, DeliveryState::Shown);
        k.banner_delivery(ID, "body", queued, DeliveryState::Queued);
        world.until(|w| w.kernel.status(ID) == Some(Status::Idle)).await;
        assert_eq!(std::mem::take(&mut *lock(&trace)), [
            ("a", Delivery(shown, DeliveryState::Shown)), ("a", Delivery(queued, DeliveryState::Queued)),
        ]);
        k.finish_banner(ID, CARD, shown, Closed::Expired);
        k.finish_banner(ID, "body", queued, Closed::Dismissed);
        world.until(|w| w.kernel.status(ID) == Some(Status::Idle) && lock(&trace).len() >= 2).await;
        assert_eq!(std::mem::take(&mut *lock(&trace)), [
            ("a", Start), ("a", Close("body".into(), Closed::Dismissed)),
        ]);
        k.finish_banner(ID, "late", missing, Closed::HandedBack);
        world.until(|w| w.kernel.status(ID) == Some(Status::Idle) && lock(&trace).len() >= 3).await;
        assert_eq!(*lock(&trace), [
            ("a", Start), ("a", Delivery(missing, DeliveryState::Unavailable)),
            ("a", Close("late".into(), Closed::HandedBack)),
        ]);
        assert_eq!(world.fakes.launches.load(Ordering::SeqCst), 3);
        k.close().await;
    }
}

#[tokio::test(start_paused = true)]
async fn uninstall_and_reinstall_do_not_reuse_the_previous_answer_or_close() {
    for (from, to) in SWAPS {
        let (world, trace) = original(from).await;
        let k = &world.kernel;
        let old = k.banner_revision(ID, CARD).unwrap();
        let previous = lock(&k.0.book).units[ID].tx.clone();
        let owner = lock(&k.0.book).packages[ID].clone();
        k.uninstall(ID, false).await.unwrap();
        assert!(k.banner_revision(ID, CARD).is_none());
        assert!(!lock(&k.0.book).units.contains_key(ID));
        script(&world, &trace, "b", None);
        install(&world, to, "b", false).await;
        assert!(!previous.same_channel(&lock(&k.0.book).units[ID].tx));
        assert!(!Arc::ptr_eq(&owner, &lock(&k.0.book).packages[ID]));
        k.command(ID, "post", None).await.unwrap();
        let fresh = k.banner_revision(ID, CARD).unwrap();
        k.finish_banner(ID, CARD, old, Closed::Dismissed);
        assert_eq!(k.banner_revision(ID, CARD), Some(fresh));
        let stale = k.press_banner(ID, CARD, old, Action::of(&"blue"), "paper".into());
        assert_eq!(stale.outcome(), AnswerOutcome::Stale);
        let ticket = k.press_banner(ID, CARD, fresh, Action::of(&"blue"), "paper".into());
        k.finish_banner(ID, CARD, fresh, Closed::Acted);
        assert_eq!(ticket.wait().await, AnswerOutcome::Queued);
        k.command(ID, "sync", None).await.unwrap();
        assert_eq!(*lock(&trace), [
            ("b", Start), ("b", Answer), ("b", Delivery(fresh, DeliveryState::Unavailable)),
            ("b", Close(CARD.into(), Closed::Acted)),
        ]);
        k.close().await;
    }
}
