use std::{rc::Rc, sync::Arc};

use app_shell_native::{Desk, Screen};
use app_shell_ui::desktop::{Desks, Eyes};
use gpui::{App, Task};
use tokio::sync::{mpsc, watch};

pub(super) struct WorkAreas {
    screens: Rc<dyn Fn() -> Vec<Screen>>,
    current: watch::Sender<Vec<Screen>>,
    _checks: Task<()>,
}

impl WorkAreas {
    pub(super) fn refresh(&self) {
        self.current.send_replace((self.screens)());
    }
}

pub(super) fn attach(
    mut eyes: Eyes,
    screens: impl Fn() -> Vec<Screen> + 'static,
    look: impl Fn(&mut App) + 'static,
    cx: &mut App,
) -> (Eyes, Option<WorkAreas>) {
    if !eyes.points {
        return (eyes, None);
    }
    let screens = Rc::new(move || {
        let mut found = screens();
        found.sort_unstable_by(|a, b| a.id.cmp(&b.id));
        found
    });
    let (current, snapshot) = watch::channel(screens());
    let (check, mut checks) = mpsc::channel(1);
    eyes.desks = corrected(eyes.desks, snapshot, check);
    let (read, latest) = (screens.clone(), current.clone());
    let task = cx.spawn(async move |cx| {
        let mut resampling = false;
        while checks.recv().await.is_some() {
            if std::mem::take(&mut resampling) {
                continue;
            }
            let now = read();
            if *latest.borrow() != now {
                latest.send_replace(now);
                resampling = true;
                cx.update(&look);
            }
        }
    });
    (eyes, Some(WorkAreas { screens, current, _checks: task }))
}

fn corrected(read: Desks, current: watch::Receiver<Vec<Screen>>, check: mpsc::Sender<()>) -> Desks {
    Arc::new(move || {
        let mut sample = current.clone();
        let screens = sample.borrow_and_update().clone();
        let _ = check.try_send(());
        let desks = with_work(read(), screens);
        if matches!(sample.has_changed(), Ok(false)) { desks } else { Vec::new() }
    })
}

fn with_work(mut desks: Vec<Desk>, mut screens: Vec<Screen>) -> Vec<Desk> {
    if desks.len() != screens.len() {
        return Vec::new();
    }
    for desk in &mut desks {
        let screen = &mut desk.screen;
        let mut matches = screens.iter().enumerate().filter(|(_, one)| {
            one.id == screen.id && one.area == screen.area && one.primary == screen.primary
        });
        let Some((at, _)) = matches.next() else { return Vec::new() };
        if screen.id.is_empty() || matches.next().is_some() {
            return Vec::new();
        }
        let visible = screens.swap_remove(at);
        if screen.work == screen.area {
            screen.work = visible.work;
        }
        if screen.area.overlap(&screen.work) != Some(screen.work) {
            return Vec::new();
        }
    }
    desks
}

#[cfg(test)]
mod tests;
