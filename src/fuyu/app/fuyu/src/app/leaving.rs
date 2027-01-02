use std::{
    cell::{Cell, OnceCell},
    rc::Rc,
    sync::{Arc, mpsc::{self, RecvTimeoutError}},
    time::Duration,
};

use app_sandbox::Sandbox;
use futures::{FutureExt, channel::oneshot, future::{Either, Shared, select}};
use gpui::{App, AsyncApp, BackgroundExecutor, Task};

use super::Running;
use crate::{
    again::Again,
    goodbye::{Goodbye, Step, do_not_linger, say_and_see_it_end},
    settings::Settings,
    toasts::Slips,
};

const FLUSH_TIMEOUT: Duration = Duration::from_secs(2);
const QUIT_FLUSH_TIMEOUT: Duration = Duration::from_millis(120);
const QUIT_GOODBYE_TIMEOUT: Duration = Duration::from_secs(5);

pub(super) fn goodbye(shut: Option<Step>, engine: &Running, sandbox: &Arc<Sandbox>, restart: &Arc<Again>, slips: &Arc<Slips>, recording: crate::plugins::recovery::Recording) -> Arc<Goodbye> {
    let guard = Arc::clone(sandbox);
    let on_purpose = move || guard.stand_down();
    let (asked, restart) = (Arc::clone(engine), Arc::clone(restart));
    let questions = move || {
        if let Some(engine) = asked.get().filter(|_| !restart.is_wanted()) {
            engine.hand_back();
        }
    };
    let (engine, sandbox) = (Arc::clone(engine), Arc::clone(sandbox));
    let plugins = move || {
        if let Some(engine) = engine.get() {
            engine.close();
        }
    };
    let slips = Arc::clone(slips);
    let notifications = move || slips.finish();
    let guard = move || {
        sandbox.close();
        log::info!("said goodbye");
        log::logger().flush();
    };
    let steps: [Step; 6] = [Box::new(crate::update::closes_by_itself), Box::new(on_purpose), Box::new(questions), Box::new(plugins), Box::new(notifications), Box::new(guard)];
    let stop: Step = Box::new(move || recording.stop());
    Arc::new(Goodbye::new(std::iter::once(stop).chain(shut).chain(steps).collect()))
}

pub(super) fn join(
    first: Option<Shared<Task<()>>>,
    second: Option<Shared<Task<()>>>,
    cx: &mut App,
) -> Option<Shared<Task<()>>> {
    match (first, second) {
        (None, None) => None,
        (Some(task), None) | (None, Some(task)) => Some(task),
        (Some(first), Some(second)) => Some(cx.background_executor().spawn(async move {
            futures::future::join(first, second).await;
        }).shared()),
    }
}

async fn wait_for_flush(flush: Option<Shared<Task<()>>>, clock: BackgroundExecutor, limit: Duration) {
    let Some(flush) = flush else { return };
    if matches!(select(flush, clock.timer(limit)).await, Either::Right(_)) {
        log::warn!("settings flush timed out after {limit:?} before shutdown");
    }
}

pub(super) async fn wait_and_leave(
    flush: Option<Shared<Task<()>>>,
    goodbye: Arc<Goodbye>,
    restart: Arc<Again>,
    cx: &mut AsyncApp,
) {
    let clock = cx.background_executor().clone();
    wait_for_flush(flush, clock, FLUSH_TIMEOUT).await;
    let (said, heard) = oneshot::channel::<()>();
    let open = Arc::clone(&restart);
    say_and_see_it_end(goodbye, move || drop(said), move || open.open_if_wanted());
    _ = heard.await;
    cx.update(|cx| cx.quit());
}

pub(super) fn leave(
    flush: Option<Shared<Task<()>>>,
    goodbye: Arc<Goodbye>,
    restart: Arc<Again>,
    cx: &mut AsyncApp,
) {
    cx.spawn(async move |cx| wait_and_leave(flush, goodbye, restart, cx).await).detach();
}

pub(super) fn say_goodbye(
    cx: &App,
    goodbye: &Arc<Goodbye>,
    restart: &Arc<Again>,
    drained: Task<()>,
    settings: &Rc<OnceCell<Settings>>,
) {
    let (goodbye, restart, settings) = (Arc::clone(goodbye), Arc::clone(restart), Rc::clone(settings));
    let drained = Cell::new(Some(drained));
    cx.on_app_quit(move |cx| {
        if !goodbye.is_said() {
            let (settings_flush, plugins_flush) = match settings.get() {
                Some(settings) => (
                    settings.flush_for_quit(cx),
                    settings.plugins().and_then(|plugins| plugins.flush_for_quit(cx)),
                ),
                None => (None, None),
            };
            let limit = if plugins_flush.is_some() { FLUSH_TIMEOUT } else { QUIT_FLUSH_TIMEOUT };
            let flush = join(settings_flush, plugins_flush, cx);
            let clock = cx.background_executor().clone();
            cx.foreground_executor().block_on(wait_for_flush(flush, clock, limit));
            say_before_returning(&goodbye, QUIT_GOODBYE_TIMEOUT);
        }
        let (drained, restart) = (drained.take(), Arc::clone(&restart));
        async move {
            if let Some(drained) = drained { drained.await; }
            restart.open_if_wanted();
            log::info!("closed");
            log::logger().flush();
            do_not_linger();
        }
    })
    .detach();
}

fn say_before_returning(goodbye: &Arc<Goodbye>, limit: Duration) {
    let (said, heard) = mpsc::channel::<()>();
    let speaking = Arc::clone(goodbye);
    let spawned = std::thread::Builder::new().name("goodbye".into()).spawn(move || {
        speaking.say();
        drop(said);
    });
    match spawned {
        Ok(_) => {
            if heard.recv_timeout(limit) == Err(RecvTimeoutError::Timeout) {
                log::warn!("the goodbye was not done after {limit:?}, closing anyway");
            }
        }
        Err(error) => {
            log::error!("nobody can say goodbye: {error}");
            goodbye.say();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use gpui::TestAppContext;

    use super::*;

    #[gpui::test]
    fn flush_completes_before_goodbye_runs(cx: &mut TestAppContext) {
        let order = Arc::new(Mutex::new(Vec::new()));
        let goodbye_order = Arc::clone(&order);
        let step: Step = Box::new(move || goodbye_order.lock().unwrap().push("goodbye"));
        let goodbye = Arc::new(Goodbye::new(vec![step]));
        let (release, waited) = oneshot::channel::<()>();
        let flush_order = Arc::clone(&order);
        let flush = cx.update(|cx| {
            cx.spawn(async move |_| {
                let _ = waited.await;
                flush_order.lock().unwrap().push("flush");
            }).shared()
        });
        let clock = cx.update(|cx| cx.background_executor().clone());
        let running = Arc::clone(&goodbye);
        let done = cx.update(|cx| {
            cx.spawn(async move |_| {
                wait_for_flush(Some(flush), clock, Duration::from_secs(2)).await;
                running.say();
            })
        });
        cx.run_until_parked();
        assert!(order.lock().unwrap().is_empty());
        release.send(()).unwrap();
        cx.run_until_parked();
        drop(done);
        assert_eq!(*order.lock().unwrap(), ["flush", "goodbye"]);
    }

    #[test]
    fn a_slow_goodbye_is_finished_before_the_quit_handler_returns() {
        let done = Arc::new(Mutex::new(false));
        let said = Arc::clone(&done);
        let step: Step = Box::new(move || {
            std::thread::sleep(Duration::from_millis(400));
            *said.lock().unwrap() = true;
        });
        say_before_returning(&Arc::new(Goodbye::new(vec![step])), Duration::from_secs(5));
        assert!(*done.lock().unwrap());
    }

    #[gpui::test]
    fn stalled_flush_times_out_before_goodbye_runs(cx: &mut TestAppContext) {
        let order = Arc::new(Mutex::new(Vec::new()));
        let goodbye_order = Arc::clone(&order);
        let step: Step = Box::new(move || goodbye_order.lock().unwrap().push("goodbye"));
        let goodbye = Arc::new(Goodbye::new(vec![step]));
        let (_hold, never) = oneshot::channel::<()>();
        let flush = cx.update(|cx| {
            cx.spawn(async move |_| {
                let _ = never.await;
            }).shared()
        });
        let clock = cx.update(|cx| cx.background_executor().clone());
        let running = Arc::clone(&goodbye);
        let done = cx.update(|cx| {
            cx.spawn(async move |_| {
                wait_for_flush(Some(flush), clock, Duration::from_millis(50)).await;
                running.say();
            })
        });
        cx.run_until_parked();
        assert!(order.lock().unwrap().is_empty());
        cx.executor().advance_clock(Duration::from_millis(60));
        cx.run_until_parked();
        drop(done);
        assert_eq!(*order.lock().unwrap(), ["goodbye"]);
    }
}
