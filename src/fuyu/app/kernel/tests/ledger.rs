mod fake;

use std::sync::{Arc, Mutex};

use app_kernel::{Kernel, Which, Why};
use fake::{World, crash, lock, plain, quiet};
use fuyu_api::Inbound;
use serde_json::json;

type Undone = Arc<Mutex<Vec<String>>>;

fn notes(kernel: &Kernel, undone: &Undone) {
    let undone = Arc::clone(undone);
    let system = kernel.system(
        "notes",
        |_| {},
        move |ctx| {
            ctx.undoes(move |plugin, what, how| {
                if how == "stuck" {
                    return Err("it is stuck".into());
                }
                lock(&undone).push(format!("{plugin} {what}"));
                Ok(())
            });
            Ok(())
        },
    );
    system.unwrap();
}

fn owe(world: &World, plugin: &str, what: &str, until_off: bool, how: &str) {
    let ledger = world.kernel.ledger();
    ledger
        .owe(plugin, "notes", what, until_off, json!(how))
        .unwrap();
}

fn taken(undone: &Undone) -> Vec<String> {
    std::mem::take(&mut *lock(undone))
}

async fn started() -> (World, Undone) {
    let (world, undone) = (World::new(), Undone::default());
    notes(&world.kernel, &undone);
    world.fakes.script("quiet", quiet);
    world.kernel.start(Which::All).await;
    for id in ["@a/one", "@a/two"] {
        world.install(id, "quiet", "").await;
        owe(&world, id, "hooks", true, "");
        owe(&world, id, "sound", false, "");
    }
    (world, undone)
}

#[tokio::test]
async fn turning_a_plugin_off_or_removing_it_puts_everything_back() {
    let (world, undone) = started().await;
    world.kernel.turn_off("@a/one", Why::User).await.unwrap();
    assert_eq!(taken(&undone), ["@a/one sound", "@a/one hooks"]);
    assert_eq!(world.kernel.ledger().owed("@a/one", "notes", "hooks"), None);
    world.kernel.uninstall("@a/two", true).await.unwrap();
    let mut both = taken(&undone);
    both.sort();
    assert_eq!(both, ["@a/two hooks", "@a/two sound"]);
}

#[tokio::test]
async fn a_pause_puts_back_only_what_was_for_a_moment() {
    let (world, undone) = started().await;
    world.kernel.turn_off("@a/one", Why::Paused).await.unwrap();
    assert_eq!(taken(&undone), ["@a/one sound"]);
    assert!(
        world
            .kernel
            .ledger()
            .owed("@a/one", "notes", "hooks")
            .is_some()
    );
    world.kernel.close().await;
    assert_eq!(taken(&undone), ["@a/two sound"]);
    world.kernel.put_everything_back().await;
    assert_eq!(taken(&undone), ["@a/two hooks", "@a/one hooks"]);
}

#[tokio::test]
async fn a_plugin_that_keeps_crashing_loses_only_what_was_for_a_moment() {
    let (world, undone) = started().await;
    world.fakes.script("bad", || {
        plain(&[], |message, _| match message {
            Inbound::Start(_) => crash(),
            _ => Ok(()),
        })
    });
    owe(&world, "@a/bad", "hooks", true, "");
    owe(&world, "@a/bad", "sound", false, "");
    let folder = world.package("@a/bad", "1.0.0", "bad", "");
    let _ = world
        .kernel
        .install(folder, false, app_kernel::Patience::User)
        .await;
    world
        .until(|_| lock(&undone).iter().any(|one| one == "@a/bad sound"))
        .await;
    assert!(!taken(&undone).contains(&"@a/bad hooks".to_owned()));
}

#[tokio::test]
async fn what_plugins_keep_is_on_the_disk_before_anything_is_put_back() {
    let world = World::new();
    let (began, begins) = std::sync::mpsc::channel::<()>();
    let (free, frees) = std::sync::mpsc::channel::<()>();
    let frees = Mutex::new(frees);
    let undo = move |ctx: &mut app_kernel::Ctx| {
        ctx.undoes(move |_, _, _| {
            began.send(()).unwrap();
            lock(&frees).recv().unwrap();
            Ok(())
        });
        Ok(())
    };
    world.kernel.system("notes", |_| {}, undo).unwrap();
    world.fakes.script("keeps", || {
        plain(&[], |message, out| {
            if let Inbound::Start(_) = message {
                out.state = json!("handed over at the end");
            }
            Ok(())
        })
    });
    world.kernel.start(Which::All).await;
    world.install("@a/one", "keeps", "").await;
    world.up("@a/one").await;
    owe(&world, "@a/one", "sound", false, "");
    let kernel = Arc::clone(&world.kernel);
    let closing = tokio::spawn(async move { kernel.close().await });
    tokio::task::spawn_blocking(move || begins.recv().unwrap())
        .await
        .unwrap();
    let state = std::fs::read_to_string(world.inside("kept/@a/one/state.json"));
    free.send(()).unwrap();
    closing.await.unwrap();
    assert_eq!(state.unwrap(), "\"handed over at the end\"");
}

#[tokio::test]
async fn what_could_not_be_put_back_is_tried_again_at_the_next_start() {
    let (world, undone) = started().await;
    owe(&world, "@a/one", "more", true, "stuck");
    world.kernel.turn_off("@a/one", Why::User).await.unwrap();
    assert!(world.trouble("it is stuck"));
    assert_eq!(taken(&undone), ["@a/one sound", "@a/one hooks"]);
    let ledger = world.kernel.ledger();
    assert!(ledger.owed("@a/one", "notes", "more").is_some());
    let file = std::fs::read_to_string(world.inside("undo.json")).unwrap();
    std::fs::write(world.inside("undo.json"), file.replace("stuck", "free")).unwrap();
    let world = World::at(
        Arc::clone(&world.home),
        Arc::clone(&world.fakes),
        fake::quick(),
    );
    notes(&world.kernel, &undone);
    world.kernel.start(Which::Nothing).await;
    assert_eq!(taken(&undone), ["@a/one more", "@a/two sound"]);
}

#[tokio::test]
async fn owing_again_while_an_old_debt_is_being_undone_keeps_the_new_debt() {
    let world = World::new();
    let (entered_tx, entered_rx) = std::sync::mpsc::channel();
    let (proceed_tx, proceed_rx) = std::sync::mpsc::channel();
    let entered = Mutex::new(Some(entered_tx));
    let proceed = Mutex::new(Some(proceed_rx));
    world
        .kernel
        .system(
            "notes",
            |_| {},
            move |ctx| {
                ctx.undoes(move |_, what, _| {
                    if what == "hooks"
                        && let Some(tx) = lock(&entered).take()
                    {
                        let _ = tx.send(());
                        if let Some(rx) = lock(&proceed).take() {
                            let _ = rx.recv_timeout(std::time::Duration::from_secs(2));
                        }
                    }
                    Ok(())
                });
                Ok(())
            },
        )
        .unwrap();
    world.fakes.script("quiet", quiet);
    world.kernel.start(Which::All).await;
    world.install("@a/one", "quiet", "").await;
    owe(&world, "@a/one", "hooks", true, "old");
    let kernel = Arc::clone(&world.kernel);
    let turning_off = tokio::spawn(async move { kernel.turn_off("@a/one", Why::User).await });
    tokio::task::spawn_blocking(move || entered_rx.recv().unwrap())
        .await
        .unwrap();
    owe(&world, "@a/one", "hooks", true, "new");
    let _ = proceed_tx.send(());
    turning_off.await.unwrap().unwrap();
    assert_eq!(
        world.kernel.ledger().owed("@a/one", "notes", "hooks"),
        Some(json!("new"))
    );
}
