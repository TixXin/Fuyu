use std::sync::{Arc, Weak};

use fuyu_api::Failure;

use super::{Ask, Question, Queued, Unit, not_ready};
use crate::{
    Package, PluginState, lock,
    shared::{Book, Shared, UnitHandle},
};

#[derive(Clone)]
pub(crate) struct RenderOwner(Weak<Package>);

impl RenderOwner {
    pub(crate) fn stale() -> Failure {
        Failure::new(Failure::PEER_GONE, "the original render target is no longer available")
    }

    pub(crate) fn capture(
        shared: &Shared,
        plugin: &str,
        expected: Option<&PluginState>,
    ) -> Result<(Arc<str>, Self), Failure> {
        let book = lock(&shared.book);
        let package = book.packages.get(plugin).ok_or_else(|| match expected {
            Some(_) => Self::stale(),
            None => not_ready(plugin, "is not installed"),
        })?;
        let entry = book.roster.plugins.get(plugin).ok_or_else(Self::stale)?;
        let manifest = &package.manifest;
        if package.id.as_ref() != plugin
            || manifest.id != plugin
            || manifest.version != entry.version
            || manifest.runtime != entry.runtime
            || package.folder != shared.packages().join(&entry.folder)
            || expected.is_some_and(|state| state.matches_manifest(manifest) != Some(true))
        {
            return Err(Self::stale());
        }
        Ok((Arc::clone(&package.id), Self(Arc::downgrade(package))))
    }

    fn matches(&self, active: Option<&Arc<Package>>) -> bool {
        active.is_some_and(|now| self.0.ptr_eq(&Arc::downgrade(now)))
    }

    pub(crate) fn current<'a>(&self, book: &'a Book, plugin: &str) -> Result<&'a UnitHandle, Failure> {
        if !self.matches(book.packages.get(plugin)) {
            return Err(Self::stale());
        }
        if !book.roster.on(plugin) {
            return Err(not_ready(plugin, "is off"));
        }
        book.units.get(plugin).filter(|unit| !unit.tx.is_closed()).ok_or_else(Self::stale)
    }
}

impl Question {
    pub(crate) fn render_owner(&self) -> Option<&RenderOwner> {
        match self {
            Self::Render { owner, .. } | Self::Rows { owner, .. } => Some(owner),
            Self::SettingsAction(_) | Self::SettingsOptions { .. } | Self::Command { .. } => None,
        }
    }
}

impl Unit {
    pub(super) fn check_render(&self, ask: &Ask) -> Result<(), Failure> {
        let Some(owner) = ask.question.render_owner() else { return Ok(()) };
        if ask.reply.is_closed() || self.is_closing() || !owner.matches(self.package.as_ref()) {
            return Err(RenderOwner::stale());
        }
        let book = lock(&self.shared.book);
        if !owner.current(&book, &self.id)?.tx.same_channel(&self.tx) {
            return Err(RenderOwner::stale());
        }
        Ok(())
    }

    pub(super) fn discard_replaced_renders(&mut self) {
        for queued in std::mem::take(&mut self.queue) {
            if let Queued::Ask(ask) = &queued
                && let Some(owner) = ask.question.render_owner()
                && !owner.matches(self.package.as_ref())
            {
                queued.refuse(&RenderOwner::stale());
            } else {
                self.queue.push_back(queued);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{sync::Mutex, task::{Context, Waker}};

    use fuyu_api::{BoxFuture, Frame, Inbound, Parts, PluginRuntime::{Node, Rust}, Surface};
    use tokio::{sync::oneshot, time::Duration};

    use super::*;
    use crate::{PluginRecord, Running, unit::{Phase, pump::tests::setup}};

    fn poll(request: &mut BoxFuture<'static, Result<Vec<u8>, Failure>>) {
        assert!(request.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending());
    }

    #[derive(Default)]
    struct Recorder(Mutex<Vec<Inbound>>);

    impl Running for Recorder {
        fn stop(&self) {}
        fn turn(&self, _: u32, batch: Vec<u8>) {
            lock(&self.0).extend(serde_json::from_slice::<Vec<Inbound>>(&batch).unwrap());
        }
    }

    #[tokio::test]
    async fn no_proof_or_a_different_active_package_fails_before_waking() {
        let (k, mut u, mut rx) = setup(Node);
        let package = lock(&k.0.book).packages.remove(&u.id).unwrap();
        let Some(PluginRecord::Installed(unknown)) = k.plugin_states().remove(&*u.id) else { panic!() };
        lock(&k.0.book).packages.insert(u.id.clone(), package);
        let missing = k.render_for(&u.id, &unknown, Surface::page("doc"), Frame::default());
        assert!(missing.await.unwrap_err().is(Failure::PEER_GONE));
        assert!(rx.is_empty());
        let mut pending = k.render(&u.id, Surface::page("doc"), Frame::default());
        poll(&mut pending);
        u.package = u.package.as_deref().cloned().map(Arc::new);
        u.hear(rx.try_recv().unwrap()).await;
        assert!(pending.await.unwrap_err().is(Failure::PEER_GONE));
        assert!(!u.wants_to_run() && u.waiting.is_empty() && rx.is_empty());
    }

    #[tokio::test]
    async fn a_completed_reply_is_checked_again_before_returning_to_the_host() {
        let (k, mut u, mut rx) = setup(Node);
        let recorder = Arc::new(Recorder::default());
        u.phase = Phase::Running;
        u.copy = Some(recorder.clone());
        let mut pending = k.rows(&u.id, Surface::page("p"), "items".into(), 0, 1);
        poll(&mut pending);
        u.hear(rx.try_recv().unwrap()).await;
        u.pump();
        u.heard(br#"[{"done":{"id":1,"body":["old"]}}]"#, true).await;
        assert!(u.calm());
        let next = Arc::new(u.package.as_deref().unwrap().clone());
        lock(&k.0.book).packages.insert(u.id.clone(), next);
        assert!(pending.await.unwrap_err().is(Failure::PEER_GONE));
        assert_eq!(lock(&recorder.0).len(), 1);
    }

    #[tokio::test]
    async fn deferred_rows_do_not_keep_the_package_alive_or_spend_a_number() {
        let (k, mut u, mut rx) = setup(Rust);
        let original = Arc::downgrade(u.package.as_ref().unwrap());
        let mut pending = k.rows(&u.id, Surface::page("p"), "x".repeat(Parts::BODY_LIMIT), 3, 4);
        poll(&mut pending);
        u.hear(rx.try_recv().unwrap()).await;
        let mut extra = k.render(&u.id, Surface::page("p"), Frame::default());
        poll(&mut extra);
        u.hear(rx.try_recv().unwrap()).await;
        assert!(extra.await.unwrap_err().is("busy"));
        let recorder = Arc::new(Recorder::default());
        u.phase = Phase::Running;
        u.copy = Some(recorder.clone());
        u.say_first(&Inbound::Drive { name: "y".repeat(8192), value: 0.0, final_value: true });
        u.pump();
        assert!(matches!(&lock(&recorder.0)[..], [Inbound::Drive { .. }]));
        assert_eq!((u.next, u.queue.len(), u.waiting.len()), (0, 1, 0));
        u.heard(b"[]", true).await;
        let next = Arc::new(u.package.as_deref().unwrap().clone());
        u.package = Some(next.clone());
        lock(&k.0.book).packages.insert(u.id.clone(), next);
        assert!(original.upgrade().is_none());
        u.pump();
        assert!(pending.await.unwrap_err().is(Failure::PEER_GONE));
        assert!(u.calm() && rx.is_empty());
        let mut fresh = k.rows(&u.id, Surface::page("p"), "items".into(), 5, 9);
        poll(&mut fresh);
        u.hear(rx.try_recv().unwrap()).await;
        u.pump();
        assert!(matches!(&lock(&recorder.0)[..], [Inbound::Drive { .. }, Inbound::Rows { id: 1, from: 5, to: 9, .. }]));
        drop(fresh);
        u.hear(rx.try_recv().unwrap()).await;
        u.heard(b"[]", true).await;
        u.pump();
        assert!(matches!(lock(&recorder.0).last(), Some(Inbound::Cancel { id: 1 })));
        assert!(u.waiting.is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn a_normal_update_drains_but_a_cutoff_keeps_the_unsent_request_bound() {
        for late in [false, true] {
            let (k, mut u, mut rx) = setup(Node);
            let recorder = Arc::new(Recorder::default());
            u.phase = Phase::Running;
            u.copy = Some(recorder.clone());
            let mut pending = k.render(&u.id, Surface::page("doc"), Frame::default());
            poll(&mut pending);
            u.hear(rx.try_recv().unwrap()).await;
            let (done, _rested) = oneshot::channel();
            u.rest(late.then_some(Duration::ZERO), done);
            u.tick().await;
            u.pump();
            if late {
                assert!(matches!(&lock(&recorder.0)[..], [Inbound::Stop { .. }]));
                u.stopped_with(fuyu_api::raw(&())).await;
                assert_eq!(u.queue.len(), 1);
                u.package = u.package.as_deref().cloned().map(Arc::new);
                u.discard_replaced_renders();
                assert!(pending.await.unwrap_err().is(Failure::PEER_GONE));
                assert!(!u.wants_to_run() && u.waiting.is_empty());
            } else {
                assert!(matches!(&lock(&recorder.0)[..], [Inbound::Render { id: 1, .. }]));
                u.heard(br#"[{"done":{"id":1,"body":true}}]"#, true).await;
                u.tick().await;
                u.pump();
                assert_eq!(pending.await.unwrap(), b"true");
                assert!(matches!(&lock(&recorder.0)[..], [Inbound::Render { .. }, Inbound::Stop { .. }]));
            }
        }
    }
}
