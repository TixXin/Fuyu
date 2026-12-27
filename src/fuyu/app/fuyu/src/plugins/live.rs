use std::{collections::HashMap, sync::Arc, time::Duration};

use app_kernel::{Kernel, Listening};
use app_kit::Live;
use app_render::Page;
use fuyu_api::{Caller, LiveValue};
use fuyu_system_capture::screen::{ScreenV1, SetBrightness};
use fuyu_system_sound::audio::{AudioV1, SetVolume};
use gpui::{App, Entity, WeakEntity};

use super::bridge::{At, Bridge, Msg};

const AUDIO: &str = "audio.volume";
const SCREEN: &str = "screen.brightness";

type Key = (Arc<str>, String);

fn key(plugin: &Arc<str>, channel: &str) -> Key {
    let owner = match channel {
        AUDIO | SCREEN => Arc::from(""),
        _ => plugin.clone(),
    };
    (owner, channel.to_owned())
}

pub(super) struct Level {
    name: &'static str,
    generation: u64,
    value: Option<f32>,
    writable: bool,
}

fn unknown() -> Live {
    Live { unknown: true, read_only: true, ..Live::default() }
}

fn reading(value: LiveValue) -> Option<Live> {
    match value {
        LiveValue::Number(value) if value.is_finite() => Some(Live::number(value)),
        LiveValue::Progress { value, at, rate } if value.is_finite() && rate.is_finite() => Some(Live::walking(value, at, rate)),
        LiveValue::Samples(samples) if !samples.is_empty() && samples.len() <= 1024 && samples.iter().all(|v| v.is_finite()) => {
            let samples: Vec<_> = samples.into_iter().map(|sample| sample.clamp(0.0, 1.0) as f32).collect();
            Some(Live { samples: Some(samples.into()), read_only: true, ..Live::default() })
        }
        LiveValue::Unknown => Some(unknown()),
        _ => None,
    }
}

#[derive(Default)]
struct Source {
    seq: Option<u64>,
    now: Option<Live>,
    watchers: HashMap<At, WeakEntity<Page>>,
    listening: Option<Listening>,
    generation: u64,
}

impl Source {
    fn put(&mut self, seq: u64, value: LiveValue) -> bool {
        if self.seq.is_some_and(|last| last >= seq) {
            return false;
        }
        let Some(live) = reading(value) else { return false };
        self.seq = Some(seq);
        self.now = Some(live);
        true
    }

    fn show(&self, name: &str, cx: &mut App) {
        let live = self.now.clone().unwrap_or_else(unknown);
        for watcher in self.watchers.values() {
            let _ = watcher.update(cx, |page, cx| page.set_live(name, live.clone(), cx));
        }
    }
}

#[derive(Default)]
struct Pending {
    id: u64,
    last: Option<f64>,
    moving: Option<f64>,
}

impl Pending {
    fn push(&mut self, value: f64, finished: bool) {
        if finished {
            self.last = Some(value);
            self.moving = None;
        } else {
            self.moving = Some(value);
        }
    }

    fn next(&mut self) -> Option<(f64, bool)> {
        self.last.take().map(|value| (value, true)).or_else(|| self.moving.take().map(|value| (value, false)))
    }
}

#[derive(Default)]
pub(super) struct Bindings {
    channels: HashMap<Key, Source>,
    clock: u64,
    pending: HashMap<Key, Pending>,
}

impl Bindings {
    fn retain(&mut self, at: &At, names: &[String]) {
        self.channels.retain(|(owner, name), source| {
            if !names.contains(name) {
                source.watchers.remove(at);
            }
            !source.watchers.is_empty() || (!owner.is_empty() && source.seq.is_some())
        });
    }
}

impl Bridge {
    pub(super) fn active(&self, at: &At) -> bool {
        match at.surface.point {
            fuyu_api::Point::Widget => self.face(at).is_some(),
            fuyu_api::Point::Banner => self.banner_visible.borrow().as_ref() == Some(at),
            _ => self.shown.borrow().contains(at),
        }
    }

    pub(super) fn bind(&self, at: &At, page: &Entity<Page>, cx: &mut App) {
        let Some(kernel) = self.kernel().filter(|_| self.active(at)) else { return };
        let names = page.read(cx).channels();
        let mut bindings = self.bindings.borrow_mut();
        bindings.retain(at, &names);
        for name in names {
            let channel = key(&at.plugin, &name);
            bindings.clock += 1;
            let generation = bindings.clock;
            let source = bindings.channels.entry(channel).or_default();
            source.watchers.insert(at.clone(), page.downgrade());
            if source.listening.is_none() && matches!(name.as_str(), AUDIO | SCREEN) {
                source.generation = generation;
                let inbox = self.inbox.clone();
                let send = move |name, value, writable| {
                    drop(inbox.unbounded_send(Msg::Level(Level { name, generation, value, writable })));
                };
                source.listening = if name == AUDIO {
                    kernel.listen(AudioV1::volume(), &(), move |volume| {
                        send(AUDIO, (!volume.unavailable).then_some(volume.level), !volume.unavailable);
                    })
                } else {
                    kernel.listen(ScreenV1::brightness(), &(), move |brightness| {
                        send(SCREEN, brightness.now.map(|now| now.level), brightness.now.is_some_and(|now| now.settable));
                    })
                }.ok();
            }
            let live = source.now.clone().unwrap_or_else(unknown);
            page.update(cx, |page, cx| page.set_live(&name, live, cx));
        }
    }

    pub(super) fn unbind(&self, at: &At, _: &mut App) {
        self.bindings.borrow_mut().retain(at, &[]);
    }

    pub(super) fn reset_sources(&self, plugin: &Arc<str>, cx: &mut App) {
        let mut bindings = self.bindings.borrow_mut();
        bindings.pending.retain(|(owner, _), _| owner != plugin);
        bindings.channels.retain(|(owner, name), source| {
            if owner != plugin {
                return true;
            }
            source.seq = None;
            source.now = None;
            source.show(name, cx);
            !source.watchers.is_empty()
        });
    }

    pub(super) fn stop_live(&self, plugin: &Arc<str>, _: &mut App) {
        let mut bindings = self.bindings.borrow_mut();
        bindings.channels.retain(|(owner, _), source| {
            source.watchers.retain(|at, _| at.plugin != *plugin);
            owner != plugin && (!owner.is_empty() || !source.watchers.is_empty())
        });
        bindings.pending.retain(|(owner, _), _| owner != plugin);
    }

    pub(super) fn live_put(&self, plugin: Arc<str>, name: String, seq: u64, value: LiveValue, cx: &mut App) {
        if name.is_empty() || name.len() > 256 || matches!(name.as_str(), AUDIO | SCREEN) {
            return;
        }
        let mut bindings = self.bindings.borrow_mut();
        let channel = key(&plugin, &name);
        if !bindings.channels.contains_key(&channel) && bindings.channels.keys().filter(|(owner, _)| owner == &plugin).count() >= 256 {
            return;
        }
        let source = bindings.channels.entry(channel).or_default();
        if source.put(seq, value) {
            source.show(&name, cx);
        }
    }

    pub(super) fn level(&self, level: Level, cx: &mut App) {
        let mut bindings = self.bindings.borrow_mut();
        let Some(source) = bindings.channels.get_mut(&(Arc::from(""), level.name.to_owned())) else { return };
        if source.generation != level.generation {
            return;
        }
        let live = level.value.filter(|v| v.is_finite()).map(|value| Live {
            read_only: !level.writable,
            ..Live::number(f64::from(value))
        });
        source.now = Some(live.unwrap_or_else(unknown));
        source.show(level.name, cx);
    }

    pub(super) fn drive(&self, at: &At, name: String, value: f64, final_value: bool, cx: &mut App) {
        let Some(kernel) = self.kernel().filter(|_| value.is_finite()) else { return };
        let channel = key(&at.plugin, &name);
        let mut bindings = self.bindings.borrow_mut();
        let Some(source) = bindings.channels.get(&channel).filter(|s| s.watchers.contains_key(at)) else { return };
        let Some(live) = source.now.as_ref().filter(|live| !live.read_only) else {
            source.show(&name, cx);
            return;
        };
        let from = live.value.map(|value| value as f32);
        if final_value && !channel.0.is_empty() {
            bindings.pending.remove(&channel);
            kernel.drive(&at.plugin, name, value, true);
            return;
        }
        if let Some(waiting) = bindings.pending.get_mut(&channel) {
            waiting.push(value, final_value);
            return;
        }
        bindings.clock += 1;
        let id = bindings.clock;
        bindings.pending.insert(channel.clone(), Pending { id, ..Pending::default() });
        let host = self.me.clone();
        cx.spawn(async move |cx| {
            let mut next = (value, final_value);
            loop {
                if !next.1 {
                    cx.background_executor().timer(Duration::from_millis(16)).await;
                    let Some(bridge) = host.upgrade() else { return };
                    let mut bindings = bridge.bindings.borrow_mut();
                    let Some(queued) = bindings.pending.get_mut(&channel).filter(|queued| queued.id == id) else { return };
                    next = queued.next().unwrap_or(next);
                }
                let succeeded = write(&kernel, &channel, next, from).await;
                let Some(bridge) = host.upgrade() else { return };
                let mut bindings = bridge.bindings.borrow_mut();
                if !succeeded && let Some(source) = bindings.channels.get(&channel) {
                    cx.update(|cx| source.show(&name, cx));
                }
                let Some(queued) = bindings.pending.get_mut(&channel).filter(|queued| queued.id == id) else { return };
                let Some(more) = queued.next() else {
                    bindings.pending.remove(&channel);
                    return;
                };
                next = more;
            }
        }).detach();
    }
}

async fn write(kernel: &Kernel, channel: &Key, (value, final_value): (f64, bool), from: Option<f32>) -> bool {
    let level = value.clamp(0.0, 1.0) as f32;
    let caller = Caller::new().with_by_user(true);
    match channel.1.as_str() {
        AUDIO => kernel.service::<AudioV1>().set_volume(caller, SetVolume::new(level).with_from(from)).await.is_ok(),
        SCREEN => kernel.service::<ScreenV1>().set_brightness(caller, SetBrightness::new(level)).await.is_ok(),
        _ => {
            kernel.drive(&channel.0, channel.1.clone(), value, final_value);
            true
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finishing_a_drag_keeps_the_last_value_ahead_of_the_next_drag() {
        let mut pending = Pending::default();
        pending.push(0.4, false);
        pending.push(0.5, false);
        pending.push(0.2, true);
        pending.push(0.6, false);
        assert_eq!(pending.next(), Some((0.2, true)));
        assert_eq!(pending.next(), Some((0.6, false)));
        assert_eq!(pending.next(), None);
    }

    #[test]
    fn late_samples_cannot_rewind_or_cross_plugins() {
        let one = key(&Arc::from("one"), "position");
        let two = key(&Arc::from("two"), "position");
        let mut bindings = Bindings::default();
        let channel = bindings.channels.entry(one.clone()).or_default();
        assert!(channel.put(3, LiveValue::Number(7.0)));
        assert!(!channel.put(1, LiveValue::Number(0.0)));
        assert!(!channel.put(4, LiveValue::Samples(vec![0.0; 1025])));
        assert!(bindings.channels.entry(two).or_default().put(1, LiveValue::Number(2.0)));
        assert_eq!(bindings.channels[&one].now, Some(Live::number(7.0)));
    }
}
