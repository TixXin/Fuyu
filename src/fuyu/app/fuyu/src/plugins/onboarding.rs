use std::collections::BTreeSet;

use app_kernel::{Plugin, Preferences, Status};
use app_shell_ui::board::welcome::Step;
use fuyu_api::Point;
use gpui::{AnyElement, App, AppContext, IntoElement, ParentElement, SharedString, Styled, Window, div};

use super::{
    bridge::{At, Bridge},
    convert,
};

pub(super) const HEIGHT: u32 = 240;
pub(super) const PART: &str = "onboarding_done";

pub(super) struct Steps {
    pub done: BTreeSet<String>,
    pub store: Preferences,
}

fn waiting(plugins: &[Plugin], done: &BTreeSet<String>, locale: &str) -> Vec<Step> {
    let up = plugins.iter().filter(|plugin| !matches!(plugin.status, Status::Off { .. } | Status::Broken { .. }));
    let mut steps: Vec<Step> = up.flat_map(|plugin| {
        plugin.manifest.iter().flat_map(move |manifest| {
            let points = manifest.points.iter().filter(|point| point.kind == Point::Onboarding);
            points.take(app_kernel::most(Point::Onboarding)).map(move |point| Step {
                key: convert::key(&plugin.id, &point.id),
                title: point.title.get(locale).to_owned().into(),
                maker: manifest.title.get(locale).to_owned().into(),
                left: 0,
            })
        })
    })
    .filter(|step| !done.contains(step.key.as_ref()))
    .collect();
    let left = steps.len();
    steps.iter_mut().for_each(|step| step.left = left);
    steps
}

impl Bridge {
    pub(super) fn sync_step(&self, cx: &mut App) {
        let Some(kernel) = self.kernel() else { return };
        self.sync_step_of(&kernel.plugins(), cx);
    }

    pub(super) fn sync_step_of(&self, plugins: &[Plugin], cx: &mut App) {
        let found = self.home.borrow().as_ref().and_then(|home| {
            home.steps.as_ref().map(|steps| (home.board.clone(), waiting(plugins, &steps.done, self.locale()), home.seen))
        });
        let Some((board, mut steps, seen)) = found else { return };
        let step = (!steps.is_empty()).then(|| steps.swap_remove(0));
        let at = step.as_ref().and_then(|step| At::of(Point::Onboarding, &step.key));
        board.update(cx, |board, cx| board.set_step(step, cx));
        let now = at.filter(|_| seen && board.read(cx).shows_step());
        let gone: Vec<At> = self.shown.borrow().iter()
            .filter(|at| at.surface.point == Point::Onboarding && now.as_ref() != Some(at))
            .cloned()
            .collect();
        for at in &gone {
            self.surface_seen(at, false, cx);
        }
        if let Some(at) = now
            && !self.shown.borrow().contains(&at)
        {
            self.surface_seen(&at, true, cx);
        }
    }

    pub(super) fn step_done(&self, key: &SharedString, cx: &mut App) {
        let kept = self.home.borrow_mut().as_mut().and_then(|home| {
            let steps = home.steps.as_mut()?;
            steps.done.insert(key.to_string()).then(|| (steps.store.clone(), steps.done.clone()))
        });
        if let Some((store, done)) = kept {
            cx.background_spawn(async move {
                if let Err(error) = store.set(PART, &done) {
                    log::warn!("plugins: a finished setup step was not saved: {error}");
                }
            })
            .detach();
        }
        self.sync_step(cx);
    }

    pub(super) fn step_view(&self, key: &SharedString, window: &mut Window, cx: &mut App) -> AnyElement {
        let at = At::of(Point::Onboarding, key);
        if let Some(at) = &at {
            self.bind_window(at, window.window_handle(), cx);
        }
        let inside = at.and_then(|at| self.element(&at));
        div().w_full().children(inside).into_any_element()
    }
}
