use std::{sync::Arc, time::Duration};

use gpui::{App, EntityId};

use super::{At, Bindings, Bridge, Key, Point, Watcher};

pub(super) struct Input {
    pub(super) at: At,
    entity: EntityId,
    binding: u64,
    pub(super) writer: Arc<str>,
    pub(super) from: Option<f32>,
    pub(super) value: f64,
    pub(super) finished: bool,
}

enum Next {
    Wait,
    Write(Input),
}

#[derive(Default)]
pub(super) struct Pending {
    id: u64,
    writing: bool,
    immediate: Option<Input>,
    last: Option<Input>,
    moving: Vec<Input>,
}

impl Pending {
    fn push(&mut self, input: Input) {
        if input.finished {
            self.last = Some(input);
            self.moving.clear();
        } else {
            self.moving.retain(|prior| prior.at != input.at || !Arc::ptr_eq(&prior.writer, &input.writer));
            self.moving.push(input);
        }
    }

    fn has_final(&self) -> bool {
        self.immediate.is_some() || self.last.is_some()
    }

    pub(super) fn retain(&mut self, keep: impl Fn(&Input) -> bool) -> bool {
        self.immediate = self.immediate.take().filter(&keep);
        self.last = self.last.take().filter(&keep);
        self.moving.retain(keep);
        self.writing || self.has_final() || !self.moving.is_empty()
    }
}

impl Bridge {
    fn current_watcher(&self, at: &At, watcher: &Watcher) -> bool {
        if at.surface.point == Point::Settings {
            return self.active(at) && watcher.page.upgrade().is_some();
        }
        self.face(at).is_some_and(|(page, _)| page.entity_id() == watcher.page.entity_id())
    }

    pub(super) fn input(&self, at: &At, channel: &Key, writer: Arc<str>, value: f64, finished: bool, cx: &mut App) -> Option<Input> {
        let bindings = self.bindings.borrow();
        let source = bindings.channels.get(channel)?;
        let watcher = source.watchers.get(at).filter(|watcher| self.current_watcher(at, watcher))?;
        let Some(live) = source.writable() else {
            source.show(&channel.1, cx);
            return None;
        };
        if *writer != channel.1 || !watcher.page.upgrade()?.read(cx).writers().accepts(&writer) {
            return None;
        }
        Some(Input {
            at: at.clone(),
            entity: watcher.page.entity_id(),
            binding: watcher.binding,
            writer,
            from: live.value.map(|value| value as f32),
            value,
            finished,
        })
    }

    fn take_input(&self, channel: &Key, id: u64, waited: bool, cx: &App) -> Option<Next> {
        let mut bindings = self.bindings.borrow_mut();
        let Bindings { channels, pending, .. } = &mut *bindings;
        let queue = pending.get_mut(channel).filter(|queue| queue.id == id)?;
        if !waited && !queue.has_final() {
            return Some(Next::Wait);
        }
        let input = queue.immediate.take().or_else(|| queue.last.take()).or_else(|| {
            let source = channels.get(channel)?;
            source.writable()?;
            queue.moving.drain(..).rfind(|input| {
                source.watchers.get(&input.at).is_some_and(|watcher| {
                    watcher.binding == input.binding
                        && watcher.page.entity_id() == input.entity
                        && self.current_watcher(&input.at, watcher)
                        && watcher.page.upgrade().is_some_and(|page| page.read(cx).writers().accepts(&input.writer))
                })
            })
        });
        let Some(input) = input else {
            pending.remove(channel);
            return None;
        };
        queue.writing = true;
        Some(Next::Write(input))
    }

    pub(super) fn queue(
        &self,
        channel: Key,
        input: Input,
        cx: &mut App,
        write: impl AsyncFn(&Key, Input) -> bool + 'static,
    ) {
        let mut bindings = self.bindings.borrow_mut();
        if let Some(queue) = bindings.pending.get_mut(&channel) {
            queue.push(input);
            return;
        }
        bindings.clock += 1;
        let id = bindings.clock;
        let mut wait = !input.finished;
        let mut queue = Pending { id, ..Pending::default() };
        if wait {
            queue.push(input);
        } else {
            queue.immediate = Some(input);
        }
        bindings.pending.insert(channel.clone(), queue);
        drop(bindings);
        let host = self.me.clone();
        cx.spawn(async move |cx| {
            loop {
                if wait {
                    cx.background_executor().timer(Duration::from_millis(16)).await;
                }
                let Some(next) = cx.update(|cx| host.upgrade().and_then(|bridge| bridge.take_input(&channel, id, wait, cx))) else { return };
                let Next::Write(input) = next else {
                    wait = true;
                    continue;
                };
                let succeeded = write(&channel, input).await;
                let Some(bridge) = host.upgrade() else { return };
                let mut bindings = bridge.bindings.borrow_mut();
                let Some(queue) = bindings.pending.get_mut(&channel).filter(|queue| queue.id == id) else { return };
                queue.writing = false;
                wait = !queue.has_final();
                let done = wait && queue.moving.is_empty();
                if done {
                    bindings.pending.remove(&channel);
                }
                drop(bindings);
                if !succeeded {
                    cx.update(|cx| {
                        if let Some(source) = bridge.bindings.borrow().channels.get(&channel) {
                            source.show(&channel.1, cx);
                        }
                    });
                }
                if done {
                    return;
                }
            }
        }).detach();
    }
}
