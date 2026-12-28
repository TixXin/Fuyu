use std::{
    collections::VecDeque,
    sync::{Arc, Weak},
};

use fuyu_api::{Caller, Click};
use tokio::time::{Duration, Instant};

const REMEMBERED: usize = 1024;
const BY_USER_FOR: Duration = Duration::from_secs(10);

tokio::task_local! {
    pub(crate) static SYSTEM_USER_AT: Option<Instant>;
    static SYSTEM_WINDOW: Option<WindowSource>;
}

#[derive(Debug, Default)]
pub struct WindowIdentity(Arc<()>);

impl WindowIdentity {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn source(&self) -> WindowSource {
        WindowSource(Arc::downgrade(&self.0))
    }
}

#[derive(Debug, Clone)]
pub struct WindowSource(Weak<()>);

impl PartialEq for WindowSource {
    fn eq(&self, other: &Self) -> bool {
        self.0.ptr_eq(&other.0)
    }
}

impl Eq for WindowSource {}

impl WindowSource {
    pub fn is_alive(&self) -> bool {
        self.0.strong_count() != 0
    }

    pub fn current() -> Option<Self> {
        SYSTEM_WINDOW.try_with(Clone::clone).ok().flatten()
    }
}

pub(crate) fn user_at(by_user: bool) -> Option<Instant> {
    if !by_user {
        return None;
    }
    SYSTEM_USER_AT.try_with(|at| *at).unwrap_or_else(|_| Some(Instant::now()))
}

pub(crate) fn recent(at: Option<Instant>) -> bool {
    at.is_some_and(|at| at.elapsed() <= BY_USER_FOR)
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Cause {
    pub path: Vec<Arc<str>>,
    pub deadline: Option<Instant>,
    pub by_user: Option<Instant>,
    pub click: Option<Click>,
    pub window: Option<WindowSource>,
}

impl Cause {
    pub fn by_the_user() -> Self {
        Self {
            by_user: Some(Instant::now()),
            ..Self::default()
        }
    }

    pub fn by_a_press(seal: String) -> Self {
        Self {
            click: (!seal.is_empty()).then(|| Click::new(seal)),
            ..Self::by_the_user()
        }
    }

    pub fn caller(self) -> Caller {
        let by_user = self.is_by_user();
        let direct = by_user && self.path.len() == 1;
        Caller::new().with_by_user(by_user).with_click(self.click.filter(|_| direct)).with_path(self.path)
    }

    pub async fn in_system<F: Future>(mut self, call: impl FnOnce(Caller) -> F) -> F::Output {
        let at = self.by_user;
        let window = self.window.take();
        let caller = self.caller();
        let window = window.filter(|_| caller.by_user && caller.path.len() == 1);
        let work = SYSTEM_WINDOW.scope(window, async move { call(caller).await });
        SYSTEM_USER_AT.scope(at, work).await
    }

    pub fn is_by_user(&self) -> bool {
        recent(self.by_user)
    }

    pub fn by(&self, plugin: &Arc<str>) -> Self {
        let mut next = self.clone();
        next.path.push(Arc::clone(plugin));
        next
    }

    pub fn until(mut self, limit: Instant) -> Self {
        self.deadline = Some(self.deadline.map_or(limit, |earlier| earlier.min(limit)));
        self
    }

    pub fn names(&self) -> Vec<String> {
        self.path.iter().map(|name| name.to_string()).collect()
    }

    pub fn circle(&self) -> String {
        let mut seen: Vec<&str> = Vec::new();
        for name in &self.path {
            if !seen.contains(&&**name) {
                seen.push(name);
            }
        }
        seen.join(" → ")
    }
}

#[derive(Default)]
pub(crate) struct Causes(VecDeque<(u64, Cause)>);

impl Causes {
    pub fn remember(&mut self, id: u64, cause: Cause) {
        if self.0.len() == REMEMBERED {
            self.0.pop_front();
        }
        self.0.push_back((id, cause));
    }

    pub fn of(&self, during: Option<u64>) -> Cause {
        during
            .and_then(|id| self.0.iter().rev().find(|(known, _)| *known == id))
            .map(|(_, cause)| cause.clone())
            .unwrap_or_default()
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }
}

#[cfg(test)]
mod tests {
    use std::task::{Context, Poll, Waker};

    use super::*;

    fn press(window: &WindowIdentity) -> Cause {
        Cause { window: Some(window.source()), ..Cause::by_a_press("pick".into()) }
    }

    async fn observe(cause: Cause) -> (bool, bool, Option<WindowSource>) {
        cause.in_system(|caller| async move {
            (caller.by_user, caller.click.is_some(), WindowSource::current())
        }).await
    }

    #[test]
    fn moving_a_pending_service_between_threads_restores_both_threads() {
        let window = WindowIdentity::new();
        let cause = press(&window).by(&Arc::from("sender"));
        let (resume, wait) = tokio::sync::oneshot::channel();
        let mut request = Box::pin(cause.in_system(move |_| async move {
            let first = WindowSource::current();
            wait.await.unwrap();
            (first, WindowSource::current())
        }));
        let mut cx = Context::from_waker(Waker::noop());
        assert!(request.as_mut().poll(&mut cx).is_pending());
        assert_eq!(WindowSource::current(), None);
        resume.send(()).unwrap();
        let result = std::thread::spawn(move || {
            let mut cx = Context::from_waker(Waker::noop());
            let result = request.as_mut().poll(&mut cx);
            assert_eq!(WindowSource::current(), None);
            result
        }).join().unwrap();
        assert_eq!(result, Poll::Ready((Some(window.source()), Some(window.source()))));
    }

    #[tokio::test(start_paused = true)]
    async fn timeouts_do_not_leak_a_window_or_refresh_the_user_action() {
        let window = WindowIdentity::new();
        let direct = press(&window).by(&Arc::from("sender"));
        let pending = direct.clone().in_system(|_| async {
            assert_eq!(WindowSource::current(), Some(window.source()));
            let other = tokio::spawn(async { WindowSource::current() });
            assert_eq!(other.await.unwrap(), None);
            std::future::pending::<()>().await
        });
        assert!(tokio::time::timeout(Duration::from_secs(1), pending).await.is_err());
        assert_eq!(WindowSource::current(), None);
        assert_eq!(observe(direct.clone()).await, (true, true, Some(window.source())));
        tokio::time::advance(Duration::from_secs(10)).await;
        assert_eq!(observe(direct).await, (false, false, None));
    }

    #[tokio::test(start_paused = true)]
    async fn only_an_existing_direct_action_can_supply_a_source() {
        let window = WindowIdentity::new();
        let mut causes = Causes::default();
        let plugin = Arc::from("sender");
        causes.remember(1, press(&window));
        let direct = causes.of(Some(1)).by(&plugin);
        let forwarded = direct.by(&Arc::from("other"));
        assert_eq!(observe(forwarded).await, (true, false, None));
        let background = Cause { window: Some(window.source()), ..Cause::default() };
        assert_eq!(observe(background.by(&plugin)).await, (false, false, None));
        assert_eq!(observe(Cause::by_the_user().by(&plugin)).await, (true, false, None));
        assert_eq!(observe(causes.of(None).by(&plugin)).await, (false, false, None));
        for id in 2..=REMEMBERED as u64 + 1 {
            causes.remember(id, Cause::by_the_user());
        }
        assert_eq!(observe(causes.of(Some(1)).by(&plugin)).await, (false, false, None));
        assert_eq!(observe(direct).await, (true, true, Some(window.source())));
    }
}
