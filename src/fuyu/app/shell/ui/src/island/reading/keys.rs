use futures::{FutureExt, StreamExt};
use gpui::{Context, Task};

use super::Island;
use crate::{
    CardKeyChanges, CardKeyStatus, CardKeyTarget,
    banner::{AnswerKey, local_keys},
    host::Host,
};

#[derive(Default)]
pub(super) struct Published {
    serial: Option<u64>,
    pub targets: Vec<(usize, CardKeyTarget)>,
    pub measured: bool,
    managed: bool,
    watch: Option<Task<()>>,
}

impl Published {
    fn read(&mut self, host: &dyn Host, count: usize) -> Vec<AnswerKey> {
        let mut keys = vec![AnswerKey::None; count];
        for (index, target) in &self.targets {
            let status = host.card_key_status(target);
            self.managed |= status.is_some();
            keys[*index] = AnswerKey::system(target.key(), status);
        }
        if !self.managed {
            local_keys(self.targets.iter().map(|(index, key)| (*index, key.key())), &mut keys);
        }
        keys
    }

    pub fn accepts(&self, host: &dyn Host, target: &CardKeyTarget, key: Option<&AnswerKey>) -> bool {
        match host.card_key_status(target) {
            Some(status) => status == CardKeyStatus::Registered,
            None => !self.managed && matches!(key, Some(AnswerKey::Window(_))),
        }
    }
}

impl Island {
    pub(super) fn publish_targets(&mut self, cx: &mut Context<Self>) {
        if self.picture.is_some() {
            return;
        }
        let Some(banner) = self.visible_banner() else {
            self.withdraw_targets(cx);
            return;
        };
        let serial = self.shown.scroll.serial;
        if Some(serial) == self.shown.published.serial {
            return;
        }
        let count = banner.buttons.len();
        let mut targets = Vec::new();
        for (index, button) in banner.buttons.iter().enumerate() {
            if !button.disabled && !button.busy && !button.shortcut.is_empty() {
                targets.push((index, CardKeyTarget::new(banner, serial, index)));
            }
        }
        let previous = &mut self.shown.published;
        previous.watch = None;
        if !targets.is_empty() || !previous.targets.is_empty() {
            let offered: Vec<_> = targets.iter().map(|(_, target)| target.clone()).collect();
            let keys_changed = previous.targets.iter().map(|(_, target)| target.key())
                .ne(offered.iter().map(CardKeyTarget::key));
            self.host.card_targets(&offered, keys_changed, cx);
        }
        let mut published = Published {
            serial: Some(serial), targets, managed: previous.managed, ..Published::default()
        };
        self.shown.scroll.keys.clear();
        if !published.targets.is_empty() {
            let mut changes = self.host.card_key_changes();
            if changes.next().now_or_never() != Some(None) {
                published.managed = true;
                published.watch = Some(Self::watch_card_keys(serial, changes, cx));
            }
            self.shown.scroll.keys = published.read(self.host.as_ref(), count);
        }
        self.shown.published = published;
    }

    fn withdraw_targets(&mut self, cx: &mut Context<Self>) {
        let shown = &mut self.shown;
        if shown.published.serial.is_none() {
            return;
        }
        if !shown.published.targets.is_empty() {
            self.host.card_targets(&[], true, cx);
        }
        shown.published = Published { managed: shown.published.managed, ..Published::default() };
        shown.scroll.keys.clear();
        if shown.of.is_some() {
            shown.scroll.serial = shown.scroll.serial.wrapping_add(1);
            shown.unlock = None;
        }
        shown.asking = None;
        shown.asked_at = None;
        shown.forget = None;
    }

    fn watch_card_keys(serial: u64, changes: CardKeyChanges, cx: &mut Context<Self>) -> Task<()> {
        let weak = cx.weak_entity();
        let closed = cx.on_window_closed(move |cx, id| {
            drop(weak.update(cx, |island, cx| {
                if island.window.get().is_some_and(|window| window.window_id() == id)
                    && island.shown.published.serial == Some(serial)
                {
                    island.withdraw_targets(cx);
                }
            }));
        });
        cx.spawn(async move |island, cx| {
            let _closed = closed;
            let mut changes = changes.ready_chunks(64);
            while changes.next().await.is_some() {
                let current = island.update(cx, |island, cx| {
                    let Some(banner) = island.visible_banner() else { return false };
                    if island.shown.published.serial != Some(serial)
                        || island.shown.scroll.serial != serial || !island.shown.same_request(banner)
                    {
                        return false;
                    }
                    let count = banner.buttons.len();
                    let shown = &mut island.shown;
                    let keys = shown.published.read(island.host.as_ref(), count);
                    if keys != shown.scroll.keys {
                        shown.scroll.keys = keys;
                        cx.notify();
                    }
                    true
                });
                if !matches!(current, Ok(true)) {
                    break;
                }
            }
        })
    }
}
