use std::{mem, sync::Arc, time::Duration};

use tokio::{sync::mpsc, time::timeout};

use super::{ID, Rust, World, paused, running, snapshot, starts_and_ready};
use crate::{Status, Which, Why, lock, unit::Msg};

const LIMIT: Duration = Duration::from_secs(10);

fn replace(world: &World, tx: mpsc::UnboundedSender<Msg>) -> mpsc::UnboundedSender<Msg> {
    let mut book = lock(&world.kernel.0.book);
    mem::replace(&mut book.units.get_mut(ID).unwrap().tx, tx)
}

#[tokio::test(start_paused = true)]
async fn a_failed_request_is_not_a_pause_even_if_the_status_is_broken() {
    let world = running(Rust).await;
    let (tx, rx) = mpsc::unbounded_channel();
    drop(rx);
    let original = replace(&world, tx);
    assert!(world.kernel.begin_hunt().await.is_err());
    let broken = Status::Broken { why: "other failure".into() };
    *lock(&lock(&world.kernel.0.book).units[ID].status) = broken.clone();
    let held = snapshot(&world, ID);
    assert!(held.hunted() && held.saved_on() && !held.paused());
    replace(&world, original);
    world.kernel.end_hunt().await.unwrap();
    assert_eq!(world.kernel.status(ID), Some(broken));
    assert!(!snapshot(&world, ID).paused());
    starts_and_ready(&world, ID, 1);
    world.kernel.close().await;
}

#[tokio::test(start_paused = true)]
async fn only_the_original_pause_can_spend_a_successful_release_receipt() {
    for change in ["none", "package", "unit", "gate", "updating", "user", "safe", "reason", "broken", "closed"] {
        let world = running(Rust).await;
        world.kernel.begin_hunt().await.unwrap();
        let world = world.again().await;
        let shared = &world.kernel.0;
        let (tx, mut rx) = mpsc::unbounded_channel();
        let original = replace(&world, tx);
        let (new, mut other) = mpsc::unbounded_channel();
        if change == "none" {
            let fail = async {
                let Some(Msg::Released(done)) = rx.recv().await else { panic!() };
                done.send(Err("still cleaning".into())).unwrap();
            };
            let (ended, ()) = timeout(LIMIT, async { tokio::join!(world.kernel.end_hunt(), fail) })
                .await.unwrap();
            assert!(ended.unwrap_err().contains("still cleaning"));
            assert!(snapshot(&world, ID).paused());
            assert!(rx.try_recv().is_err());
        }
        let deliver = async {
            let Some(Msg::Released(done)) = rx.recv().await else { panic!() };
            assert_eq!(world.kernel.status(ID), Some(paused()));
            assert!(snapshot(&world, ID).paused());
            {
                let mut book = shared.book.try_lock().unwrap();
                match change {
                    "none" => {}
                    "package" => {
                        let package = book.packages.get_mut(ID).unwrap();
                        *package = Arc::new((**package).clone());
                    }
                    "unit" => book.units.get_mut(ID).unwrap().tx = new,
                    "gate" => book.units.get_mut(ID).unwrap().gate = Arc::default(),
                    "updating" => book.roster.plugins.get_mut(ID).unwrap().updating = Some("update".into()),
                    "user" => book.roster.plugins.get_mut(ID).unwrap().off = Some(Why::User),
                    "safe" => *lock(&shared.started) = Which::Nothing,
                    "reason" => *lock(&book.units[ID].status) = Status::Off { why: Some(Why::User) },
                    "broken" => *lock(&book.units[ID].status) = Status::Broken { why: "other".into() },
                    "closed" => rx.close(),
                    _ => unreachable!(),
                }
            }
            done.send(Ok(())).unwrap();
        };
        let (ended, ()) = timeout(LIMIT, async { tokio::join!(world.kernel.end_hunt(), deliver) })
            .await.unwrap();
        if change == "none" {
            ended.unwrap();
            world.kernel.end_hunt().await.unwrap();
            let Msg::On { package, start: true } = rx.try_recv().unwrap() else { panic!() };
            assert!(Arc::ptr_eq(&package, &lock(&shared.book).packages[ID]));
            assert!(!snapshot(&world, ID).paused());
        } else if matches!(change, "closed" | "broken") {
            assert!(ended.is_err());
            assert!(snapshot(&world, ID).paused());
        }
        assert!(rx.try_recv().is_err(), "{change}");
        assert!(other.try_recv().is_err(), "{change}");
        replace(&world, original);
        world.kernel.close().await;
    }
}
