use std::sync::{Arc, Weak};

use app_shell_settings::Desk;
use app_shell_ui::{Island, restoration::{Item, Notice, Plan, Respond, Runtime, State, Subscription}};
use futures::{StreamExt, channel::mpsc::UnboundedSender, stream};
use fuyu_api::PluginRuntime;
use gpui::{App, WindowHandle};
use tokio::sync::watch;

use super::{Event, First, restore};
use crate::plugins::Bridge;

type Feed = watch::Receiver<restore::Notice>;

impl First {
    pub(in crate::app) fn begin_home(
        &self, desk: &Arc<Desk>, bridge: &Bridge, island: WindowHandle<Island>,
        begins_at: Option<String>, events: UnboundedSender<Event>, cx: &mut App,
    ) {
        self.connect(desk, bridge);
        let guide = events.clone();
        drop(island.update(cx, |island, window, cx| {
            bridge.begin_home(move |action| drop(guide.unbounded_send(Event::Guide(action))), island, window, cx);
            window.observe_window_appearance(move |_, _| drop(events.unbounded_send(Event::Look))).detach();
            island.remember_last_page(begins_at.map(Into::into));
        }));
    }

    fn connect(&self, desk: &Arc<Desk>, bridge: &Bridge) {
        let feed = Arc::downgrade(&self.restoration);
        let owner = Arc::downgrade(desk);
        desk.restoration_ready(move || subscribe(&feed, owner.clone()));
        let feed = Arc::downgrade(&self.restoration);
        bridge.on_restoration(move |owner| subscribe(&feed, owner));
    }
}

fn subscribe<T: Send + Sync + 'static>(source: &Weak<Feed>, owner: Weak<T>) -> Option<Subscription> {
    let mut feed = source.upgrade()?.as_ref().clone();
    let live = Arc::new(());
    let listening = Arc::downgrade(&live);
    let source = source.clone();
    let active = move || source.strong_count() > 0 && owner.strong_count() > 0 && listening.strong_count() > 0;
    let read = move |feed: &mut Feed| {
        if !active() {
            return None;
        }
        let current = feed.borrow_and_update().clone();
        Some(notice(current, active.clone()))
    };
    let initial = read(&mut feed)?;
    let changes = stream::unfold((feed, read, live), |(mut feed, read, live)| async move {
        feed.changed().await.ok()?;
        let next = read(&mut feed)?;
        Some((next, (feed, read, live)))
    }).boxed();
    Some(Subscription { initial, changes })
}

fn notice(current: restore::Notice, active: impl Fn() -> bool + Clone + Send + Sync + 'static) -> Notice {
    let state = match current.state {
        restore::State::Starting => State::Starting,
        restore::State::Safe => State::Safe,
        restore::State::Storage => State::Storage,
        restore::State::Pending => State::Pending,
        restore::State::Missing => State::Missing,
        restore::State::Damaged => State::Damaged,
        restore::State::Skipped => State::Skipped,
        restore::State::WaitingForMarket => State::WaitingForMarket,
        restore::State::Complete => State::Complete,
        restore::State::Ready(plan) => {
            let items = plan.items.iter().map(|item| Item {
                id: item.id.clone(),
                label: item.label.clone(),
                runtime: match item.runtime {
                    PluginRuntime::Rust => Runtime::Rust,
                    PluginRuntime::Node => Runtime::Node,
                },
            }).collect();
            State::Ready(Arc::new(Plan { items, manual: plan.manual }))
        }
    };
    let guarded = |respond: Respond| -> Respond {
        let active = active.clone();
        Arc::new(move || {
            if active() {
                respond();
            }
        })
    };
    Notice { state, confirm: current.confirm.map(guarded), skip: current.skip.map(guarded) }
}

#[cfg(test)]
mod tests {
    use app_kernel::Preferences;
    use app_shell_settings::Source;
    use futures::{FutureExt, channel::mpsc::unbounded};

    use super::*;
    use super::super::Input;

    fn ready(label: &str) -> restore::State {
        let mut plan = restore::Plan::default();
        for (id, runtime) in [("@one/timer", PluginRuntime::Rust), ("@two/timer", PluginRuntime::Node)] {
            plan.items.push(restore::Item { id: id.into(), label: label.into(), runtime });
        }
        plan.manual = 3;
        restore::State::Ready(Arc::new(plan))
    }

    fn next(subscription: &mut Subscription) -> Notice {
        subscription.changes.next().now_or_never().unwrap().unwrap()
    }

    #[test]
    fn opening_before_or_after_publication_preserves_the_initial_frame_and_each_cursor() {
        let home = tempfile::tempdir().unwrap();
        let desk = Arc::new(Desk::new(Preferences::open(home.path().join("settings.json")).0));
        let (bridge, _) = Bridge::new(true);
        let (send, mut inbox) = unbounded();
        let send = Arc::new(send);
        let (publish, feed) = restore::channel(Arc::downgrade(&send));
        let first = First { send, restoration: Arc::new(feed) };
        assert!(desk.restoration().is_none());
        first.connect(&desk, &bridge);
        let mut settings = desk.restoration().unwrap();
        assert_eq!(settings.initial.state, State::Starting);
        publish(ready("计时器"));
        let source = Arc::downgrade(&first.restoration);
        let owner = Arc::new(());
        let mut board = subscribe(&source, Arc::downgrade(&owner)).unwrap();
        assert_eq!(next(&mut settings).state, board.initial.state);
        let State::Ready(plan) = &board.initial.state else { panic!() };
        assert_eq!(plan.manual, 3);
        assert_eq!(plan.items, [
            Item { id: "@one/timer".into(), label: "计时器".into(), runtime: Runtime::Rust },
            Item { id: "@two/timer".into(), label: "计时器".into(), runtime: Runtime::Node },
        ]);
        assert!(board.changes.next().now_or_never().is_none());
        publish(ready("Timer"));
        let translated = next(&mut board);
        assert_eq!(next(&mut settings).state, translated.state);
        let State::Ready(plan) = &translated.state else { panic!() };
        assert!(plan.items.iter().all(|item| item.label == "Timer"));
        let late = desk.restoration().unwrap();
        assert_eq!(late.initial.state, translated.state);
        let closed_skip = late.initial.skip.unwrap();
        drop(late.changes);
        closed_skip();
        drop(owner);
        translated.confirm.unwrap()();
        assert!(inbox.try_recv().is_err());
        publish(restore::State::WaitingForMarket);
        assert_eq!(next(&mut settings).state, State::WaitingForMarket);
        assert!(board.changes.next().now_or_never().unwrap().is_none());
        publish(ready("Timer"));
        let now = next(&mut settings);
        now.confirm.unwrap()();
        assert!(matches!(inbox.try_recv(), Ok(Input::Restore(restore::Answer::Confirm(_)))));
        drop(first);
        now.skip.unwrap()();
        assert!(desk.restoration().is_none());
        assert!(inbox.try_recv().is_err());
    }

    #[test]
    fn status_changes_never_offer_buttons_and_manual_only_has_no_confirm() {
        let (send, mut inbox) = unbounded();
        let send = Arc::new(send);
        let (publish, feed) = restore::channel(Arc::downgrade(&send));
        let source = Arc::new(feed);
        let owner = Arc::new(());
        let mut sub = subscribe(&Arc::downgrade(&source), Arc::downgrade(&owner)).unwrap();
        assert!(sub.initial.confirm.is_none() && sub.initial.skip.is_none());
        for (from, expected) in [
            (restore::State::Missing, State::Missing),
            (restore::State::Damaged, State::Damaged),
            (restore::State::Safe, State::Safe),
            (restore::State::Storage, State::Storage),
            (restore::State::WaitingForMarket, State::WaitingForMarket),
            (restore::State::Pending, State::Pending),
            (restore::State::Complete, State::Complete),
            (restore::State::Skipped, State::Skipped),
        ] {
            publish(from);
            let now = next(&mut sub);
            assert_eq!(now.state, expected);
            assert!(now.confirm.is_none() && now.skip.is_none());
        }
        let mut manual = restore::Plan::default();
        manual.manual = 2;
        publish(restore::State::Ready(Arc::new(manual)));
        let now = next(&mut sub);
        assert!(matches!(now.state, State::Ready(plan) if plan.manual == 2 && plan.items.is_empty()));
        assert!(now.confirm.is_none());
        assert!(inbox.try_recv().is_err());
        now.skip.unwrap()();
        assert!(matches!(inbox.try_recv(), Ok(Input::Restore(restore::Answer::Skip(_)))));
        drop(publish);
        assert!(sub.changes.next().now_or_never().unwrap().is_none());
    }
}
