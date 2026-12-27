use std::sync::Arc;

use app_sandbox::Sandbox;
use gpui::App;

use super::Running;
use crate::{
    again::Again,
    goodbye::{Goodbye, Step, do_not_linger},
    toasts::Slips,
};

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

pub(super) fn say_goodbye(cx: &App, goodbye: &Arc<Goodbye>, restart: &Arc<Again>, drained: gpui::Task<()>) {
    let (goodbye, restart) = (Arc::clone(goodbye), Arc::clone(restart));
    let drained = std::cell::Cell::new(Some(drained));
    cx.on_app_quit(move |_| {
        goodbye.say();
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
