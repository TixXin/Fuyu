mod dock;
mod known;
mod marks;
mod others;
mod post;
mod service;
mod watchers;

#[cfg(windows)]
mod win;

#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
pub use post::notification_access;
pub use post::Plugins;

use std::sync::{Arc, Mutex, TryLockError};

use app_system_base::{
    Error, Result,
    contract::Out,
    flow::{Flow, hold},
    main_thread::MainThread,
    subscription::Subscription,
    trace::{Tracer, What, record},
};
use fuyu_system_integration::notify::{
    Access, Allowed, Badges, Icons, MAX_RULES, Notices, Rule, Sender, Wanted,
};

pub use dock::Dock;
pub use marks::{Icon, Label};
pub use others::{Center, Key, Shown};
pub use service::NotifyService;

use dock::DockWatch;
use others::Others;

const NAMES_NOTED: usize = 20;

pub struct Notifications {
    posts: Option<post::Posting>,
    others: Option<Arc<Others>>,
    dock: Option<Arc<DockWatch>>,
    asking: Mutex<()>,
    tracer: Tracer,
}

impl Notifications {
    pub fn new(
        center: Option<Arc<dyn Center>>,
        dock: Option<Arc<dyn Dock>>,
        tracer: Tracer,
    ) -> Self {
        Self {
            posts: None,
            others: center.map(|center| Others::new(center, others::EVERY)),
            dock: dock.map(|dock| DockWatch::new(dock, dock::EVERY)),
            asking: Mutex::new(()),
            tracer,
        }
    }

    #[cfg(windows)]
    pub fn system(main: MainThread, tracer: Tracer, plugins: Arc<dyn Plugins>) -> Self {
        let mut system = Self::new(Some(Arc::new(win::System::new(main.clone()))), None, tracer);
        system.posts = Some(post::Posting::system(main, plugins));
        system
    }

    #[cfg(target_os = "macos")]
    pub fn system(main: MainThread, tracer: Tracer, plugins: Arc<dyn Plugins>) -> Self {
        let mut system = Self::new(None, Some(Arc::new(mac::System::new(main.clone()))), tracer);
        system.posts = Some(post::Posting::system(main, plugins));
        system
    }

    fn posting(&self) -> Result<&post::Posting> {
        self.posts.as_ref().ok_or_else(|| Error::unsupported("notifications unavailable"))
    }

    pub fn watch_pressed(&self, owner: &str, out: Out<fuyu_system_integration::notify::Pressed>) -> Flow {
        match self.posting() {
            Ok(posts) => posts.watch(owner, out),
            Err(error) => Box::pin(async move { Err(error.into()) }),
        }
    }

    pub fn release(&self, owner: &str) {
        if let Some(posts) = &self.posts {
            posts.release(owner);
        }
    }

    pub fn access(&self) -> Result<Allowed> {
        Ok(Allowed::new()
            .with_others(match &self.others {
                Some(others) => others.access()?,
                None => Access::Unsupported,
            })
            .with_badges(match &self.dock {
                Some(dock) => dock.access(),
                None => Access::Unsupported,
            }))
    }

    pub fn ask(&self) -> Result<Allowed> {
        let _only_one = match self.asking.try_lock() {
            Ok(held) => held,
            Err(TryLockError::Poisoned(held)) => held.into_inner(),
            Err(TryLockError::WouldBlock) => {
                return Err(Error::busy("the user is being asked already"));
            }
        };
        Ok(Allowed::new()
            .with_others(match &self.others {
                Some(others) => others.ask()?,
                None => Access::Unsupported,
            })
            .with_badges(match &self.dock {
                Some(dock) => dock.ask()?,
                None => Access::Unsupported,
            }))
    }

    pub fn senders(&self) -> Result<Vec<Sender>> {
        match &self.others {
            Some(others) => others.senders(),
            None => Ok(Vec::new()),
        }
    }

    pub fn watch_others(&self, plugin: &str, wanted: Wanted, out: Out<Notices>) -> Flow {
        let others = self.others.clone();
        let (tracer, plugin) = (Arc::clone(&self.tracer), plugin.to_owned());
        hold(move || {
            not_too_many(wanted.from.len())?;
            let Some(others) = others else {
                let _ = out.send(&Notices::default());
                return Ok(nothing_to_end());
            };
            record(&tracer, &plugin, What::Notifications, noted(&wanted.from));
            Ok(others.watch(wanted.from, out))
        })
    }

    pub fn watch_badges(&self, icons: Icons, out: Out<Badges>) -> Flow {
        let dock = self.dock.clone();
        hold(move || {
            not_too_many(icons.apps.len())?;
            let Some(dock) = dock else {
                let _ = out.send(&Badges::default());
                return Ok(nothing_to_end());
            };
            Ok(dock.watch(icons.apps, out))
        })
    }
}

fn noted(rules: &[Rule]) -> String {
    let words = rules.iter().take(NAMES_NOTED).map(|rule| match rule {
        Rule::Id(words) | Rule::Name(words) => words.clone(),
        Rule::IdStart(words) => format!("{words}*"),
        Rule::IdPart(words) => format!("*{words}*"),
    });
    let mut line = words.collect::<Vec<_>>().join(", ");
    if rules.len() > NAMES_NOTED {
        line.push_str(&format!(" +{}", rules.len() - NAMES_NOTED));
    }
    line
}

fn not_too_many(count: usize) -> Result<()> {
    if count > MAX_RULES {
        return Err(Error::invalid(format!(
            "at most {MAX_RULES} programs can be named"
        )));
    }
    Ok(())
}

fn nothing_to_end() -> Subscription {
    Subscription::new(|| {})
}

#[cfg(test)]
mod tests;
