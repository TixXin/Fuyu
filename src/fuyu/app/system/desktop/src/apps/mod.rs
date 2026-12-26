pub mod installed;
mod service;

#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use win::System;
#[cfg(windows)]
pub(crate) use win::{cloaked, process_of, program_of};

#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
pub use mac::System;
#[cfg(target_os = "macos")]
pub(crate) use mac::{front_process, program};

use std::{sync::Arc, time::Duration};

use app_system_base::{
    contract::{BoxFuture, Caller, Out},
    flow::{Flow, Latest, hold},
    poll::Poller,
};
use fuyu_system_desktop::apps::App;

pub use service::AppsService;

const FRONT_POLL: Duration = Duration::from_millis(250);

pub trait Programs: Send + Sync + 'static {
    fn front(&self) -> Option<App>;

    fn follow(self: Arc<Self>) -> Box<dyn Fn() -> Option<App> + Send> {
        Box::new(move || self.front())
    }
}

pub type Icon = Arc<dyn Fn(Caller, String) -> BoxFuture<'static, Option<u64>> + Send + Sync>;

pub struct Apps {
    icon: Option<Icon>,
    programs: Arc<dyn Programs>,
    poller: Poller,
}

impl Apps {
    pub fn new(programs: Arc<dyn Programs>, poller: Poller) -> Self {
        Self { programs, poller, icon: None }
    }

    pub fn with_icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn front(&self) -> Option<App> {
        self.programs.front()
    }

    pub fn watch_front(&self, out: Out<Option<App>>) -> Flow {
        let programs = Arc::clone(&self.programs);
        let poller = self.poller.clone();
        hold(move || {
            let front = programs.follow();
            let latest = Latest::new(out);
            latest.publish(front());
            Ok(poller.add(FRONT_POLL, move || {
                latest.publish(front());
                Some(FRONT_POLL)
            }))
        })
    }
}

pub fn app_at(path: &str, own: bool) -> Option<App> {
    let file = path
        .trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()?;
    let name = file
        .rsplit_once('.')
        .filter(|(stem, end)| {
            !stem.is_empty() && (end.eq_ignore_ascii_case("exe") || end.eq_ignore_ascii_case("app"))
        })
        .map_or(file, |(stem, _)| stem);
    (!file.is_empty()).then(|| App {
        name: name.to_owned(),
        file: file.to_owned(),
        path: path.to_owned(),
        own,
    })
}

#[cfg(test)]
mod tests;
