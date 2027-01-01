use fuyu_api::{Inbound, LiveValue, Outbound};

use super::*;
use crate::{News, Options, Patience, Why, fake::{self, World}};

const ID: &str = "@demo/level";
const PAGE: &str = r#"points = [{kind="island.page/v2", id="main", title={zh="水位", en="Level"}}]"#;

fn observed() -> World {
    let home = Arc::new(tempfile::tempdir().unwrap());
    let fakes = Arc::default();
    let news = Arc::new(Mutex::new(Vec::new()));
    let sent = news.clone();
    let kernel = Arc::new_cyclic(|kernel: &Weak<Kernel>| {
        let target = kernel.clone();
        Kernel::new(Options {
            home: home.path().join("plugins"),
            runner: Arc::new(fake::FakeRunner(Arc::clone(&fakes))),
            tells: Arc::new(move |message| {
                if let News::Live { plugin, origin, .. } = &message {
                    let kernel = target.upgrade().unwrap();
                    let book = lock(&kernel.0.book);
                    let status = lock(&book.units[plugin].status);
                    let expected = if lock(&sent).iter().any(|n| matches!(n, News::Live { .. })) {
                        Status::Updating
                    } else {
                        Status::Starting
                    };
                    assert_eq!(*status, expected);
                    assert!(origin.is_current(Some(&kernel), plugin));
                    assert!(origin.is_current(None, plugin));
                }
                lock(&sent).push(message);
            }),
            locale: "zh-CN".into(),
            utc_offset_min: Box::new(|| 480),
            fallback: Default::default(),
            limits: fake::quick(),
            runtime: tokio::runtime::Handle::current(),
        })
    });
    World { home, fakes, news, kernel }
}

fn send(seq: u64) -> fake::Act {
    let mut usual = fake::quiet();
    Box::new(move |message, out| {
        if matches!(message, Inbound::Start(_) | Inbound::Stop { .. }) {
            let seq = if matches!(message, Inbound::Stop { .. }) { 99 } else { seq };
            out.said.push(Outbound::LivePut {
                name: "level".into(), seq, value: LiveValue::Number(seq as f64),
            });
        }
        usual(message, out)
    })
}

#[tokio::test]
async fn the_accepted_startup_value_is_current_before_settling_even_with_the_book_and_status_locked() {
    let world = observed();
    world.fakes.script("before", || send(3));
    world.fakes.script("after", || send(1));
    world.install(ID, "before", PAGE).await;
    world.up(ID).await;
    let reader = lock(&world.kernel.0.launched)[ID].clone();
    world.install(ID, "after", PAGE).await;
    world.up(ID).await;
    {
        let news = lock(&world.news);
        let values: Vec<_> = news.iter().filter_map(|n| match n {
            News::Live { origin, seq, .. } => Some((*seq, origin)),
            _ => None,
        }).collect();
        let [(3, old), (1, new)] = values.as_slice() else { panic!("{news:?}") };
        assert!(!old.same_run(new));
        assert!(!old.is_current(Some(&world.kernel), ID));
        assert!(new.is_current(Some(&world.kernel), ID));
        assert!(!new.is_current(Some(&world.kernel), "@demo/other"));
        assert!(old.run.ptr_eq(&Arc::downgrade(&reader)));
    }
    world.kernel.close().await;
}

#[tokio::test]
async fn an_unsuccessful_trial_never_publishes_and_the_restored_package_gets_a_fresh_origin() {
    let world = World::new();
    world.fakes.script("original", || send(1));
    world.fakes.script("rejected", || send(88));
    world.install(ID, "original", PAGE).await;
    world.up(ID).await;
    let folder = world.package(ID, "1.0.0", "rejected", &format!("{PAGE}\nprovides = [\"echo/v1\"]"));
    assert!(world.kernel.install(folder, false, Patience::User).await.is_err());
    world.up(ID).await;
    world.kernel.turn_off(ID, Why::User).await.unwrap();
    world.kernel.turn_on(ID).await.unwrap();
    world.up(ID).await;
    let origins: Vec<_> = lock(&world.news).drain(..).filter_map(|n| match n {
        News::Live { origin, seq: 1, .. } => Some(origin),
        News::Live { .. } => panic!("试装和停止时不能发布读数"),
        _ => None,
    }).collect();
    let [first, restored, restarted] = origins.as_slice() else { panic!("{origins:?}") };
    assert!(!first.same_run(restored));
    assert!(!restored.same_run(restarted));
    assert!(!first.is_current(Some(&world.kernel), ID));
    assert!(!restored.is_current(Some(&world.kernel), ID));
    assert!(restarted.is_current(Some(&world.kernel), ID));
    world.kernel.close().await;
    assert!(!restarted.is_current(None, ID));
}
