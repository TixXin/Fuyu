use std::{collections::{BTreeMap, HashMap}, sync::Arc};

use app_kernel::{Listening, LiveOrigin};
use app_kit::{Live, slider::SlideId};
use app_render::{DriveValue, Page};
use fuyu_api::{Caller, LiveValue, Point};
use fuyu_system_capture::screen::{ScreenV1, SetBrightness};
use fuyu_system_sound::audio::{AudioV1, SetVolume};
use gpui::{App, Entity, WeakEntity};

use super::bridge::{At, Bridge, Msg};

pub(super) mod drive;
mod owner;
mod queue;
mod reading;
#[cfg(test)]
mod tests;

use owner::{Owner, Owners};
use queue::{Input, Pending, Slide};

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

struct Watcher {
    page: WeakEntity<Page>,
    binding: u64,
    owner: Option<Owner>,
    slides: HashMap<SlideId, Slide>,
    controls: drive::Controls,
}

#[derive(Default)]
struct Source {
    seq: Option<u64>,
    now: Option<Live>,
    watchers: HashMap<At, Watcher>,
    listening: Option<Listening>,
    generation: u64,
}

impl Source {
    fn watch(&mut self, at: &At, page: &Entity<Page>, binding: u64, owner: Option<Owner>) -> bool {
        if let Some(watcher) = self.watchers.get_mut(at).filter(|watcher| watcher.page.entity_id() == page.entity_id()) {
            watcher.owner = owner;
            return false;
        }
        self.watchers.insert(at.clone(), Watcher { page: page.downgrade(), binding, owner, slides: HashMap::new(), controls: Default::default() });
        true
    }

    fn writable(&self) -> Option<&Live> {
        self.now.as_ref().filter(|live| !live.read_only && !live.unknown)
    }

    fn put(&mut self, seq: u64, value: LiveValue) -> bool {
        if self.seq.is_some_and(|last| last >= seq) {
            return false;
        }
        let Some(live) = reading(value) else { return false };
        self.seq = Some(seq);
        self.now = Some(live);
        true
    }

    fn show(&mut self, name: &str, cx: &mut App) {
        let live = self.now.clone().unwrap_or_else(unknown);
        let writable = self.writable().is_some();
        for watcher in self.watchers.values_mut() {
            let _ = watcher.page.update(cx, |page, cx| page.set_live(name, live.clone(), cx));
            if watcher.controls.changed(writable) && let Some(page) = watcher.page.upgrade() {
                watcher.controls.sync(&page, name, writable, cx);
            }
        }
    }
}

#[derive(Default)]
pub(super) struct Bindings {
    channels: BTreeMap<Key, Source>,
    reading_runs: HashMap<Arc<str>, LiveOrigin>,
    owners: Owners,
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
        self.pending.retain(|(_, name), queue| {
            queue.retain(|input| input.finished || input.at != *at || names.contains(name))
        });
    }

    fn forget_inputs(&mut self, plugin: &Arc<str>, keep: impl Fn(&At, &drive::Stamp) -> bool) {
        for source in self.channels.values_mut() {
            for (at, watcher) in &mut source.watchers {
                if at.plugin == *plugin {
                    watcher.slides.retain(|_, slide| slide.stamp.as_ref().is_some_and(|stamp| keep(at, stamp)));
                }
            }
        }
        self.pending.retain(|_, queue| queue.retain(|input| {
            input.at.plugin != *plugin || input.stamp.as_ref().is_some_and(|stamp| keep(&input.at, stamp))
        }));
    }

    fn changed(&mut self, channel: &Key, was_writable: bool, cx: &mut App) {
        let Some(source) = self.channels.get_mut(channel) else { return };
        if source.writable().is_none() {
            for watcher in source.watchers.values_mut() {
                watcher.slides.clear();
            }
            if let Some(queue) = self.pending.get_mut(channel) && !queue.retain(|_| false) {
                self.pending.remove(channel);
            }
        }
        source.show(&channel.1, cx);
        if channel.0.is_empty() && !was_writable && source.writable().is_some() {
            for page in source.watchers.values().filter_map(|watcher| watcher.page.upgrade()) {
                self.owners.remember(&page, &channel.1, cx);
            }
        }
    }
}

impl Bridge {
    pub(super) fn active(&self, at: &At) -> bool {
        match at.surface.point {
            Point::Widget => self.face(at).is_some(),
            Point::Banner => self.banner_visible.borrow().as_ref() == Some(at),
            _ => self.shown.borrow().contains(at),
        }
    }

    pub(super) fn bind(&self, at: &At, page: &Entity<Page>, cx: &mut App) {
        let Some(kernel) = self.kernel() else { return };
        let active = self.active(at);
        let names = page.read(cx).channels();
        let installed = drive::supported(at).then(|| {
            self.refresh.borrow_mut().drive_source(&kernel, at, page.entity_id())
        }).flatten();
        let mut bindings = self.bindings.borrow_mut();
        if active {
            bindings.expire(&at.plugin, Some(&kernel), cx);
            bindings.retain(at, &names);
        }
        let captured = std::cell::OnceCell::new();
        for name in names {
            let system = matches!(name.as_str(), AUDIO | SCREEN);
            let owner = if system {
                bindings.owners.bind(page, &name, cx, || captured.get_or_init(|| Owner::capture(&kernel, at)).clone())
            } else {
                None
            };
            if !active { continue; }
            let channel = key(&at.plugin, &name);
            bindings.clock += 1;
            let generation = bindings.clock;
            let source = bindings.channels.entry(channel).or_default();
            let mut rebound = source.watch(at, page, generation, owner);
            if !system && let Some(watcher) = source.watchers.get_mut(at)
                && watcher.controls.replace(installed.clone())
            {
                watcher.binding = generation;
                watcher.slides.clear();
                rebound = true;
            }
            if let Some(watcher) = source.watchers.get_mut(at) && !watcher.slides.is_empty() {
                let writers = page.read(cx).writers();
                watcher.slides.retain(|_, slide| writers.accepts(&slide.writer));
            }
            if source.listening.is_none() && system {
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
            let writable = source.writable().is_some();
            page.update(cx, |page, cx| page.bind_live(&name, live, rebound, cx));
            if !system && let Some(watcher) = source.watchers.get_mut(at) {
                watcher.controls.sync(page, &name, writable, cx);
            }
            if system && source.writable().is_some() {
                bindings.owners.remember(page, &name, cx);
            }
        }
        if !active { return; }
        let writers = page.read(cx).writers();
        bindings.pending.retain(|_, queue| {
            queue.retain(|input| input.finished || input.at != *at || writers.accepts(&input.writer))
        });
    }

    pub(super) fn unbind(&self, at: &At, _: &mut App) {
        self.bindings.borrow_mut().retain(at, &[]);
    }

    pub(super) fn reset_sources(&self, plugin: &Arc<str>, cx: &mut App) {
        let mut bindings = self.bindings.borrow_mut();
        bindings.forget_inputs(plugin, |at, stamp| stamp.current(self, at));
        bindings.expire(plugin, self.kernel().as_deref(), cx);
    }

    pub(super) fn stop_live(&self, plugin: &Arc<str>, cx: &mut App) {
        let mut bindings = self.bindings.borrow_mut();
        bindings.expire(plugin, self.kernel().as_deref(), cx);
        let current = bindings.reading_runs.contains_key(plugin);
        bindings.channels.retain(|(owner, _), source| {
            if owner == plugin && current { return true; }
            source.watchers.retain(|at, _| at.plugin != *plugin);
            owner != plugin && (!owner.is_empty() || !source.watchers.is_empty())
        });
        bindings.forget_inputs(plugin, |_, _| false);
    }

    pub(super) fn level(&self, level: Level, cx: &mut App) {
        let mut bindings = self.bindings.borrow_mut();
        let channel = (Arc::from(""), level.name.to_owned());
        let Some(source) = bindings.channels.get_mut(&channel) else { return };
        if source.generation != level.generation {
            return;
        }
        let live = level.value.filter(|v| v.is_finite()).map(|value| Live {
            read_only: !level.writable,
            ..Live::number(f64::from(value))
        });
        let was_writable = source.writable().is_some();
        source.now = Some(live.unwrap_or_else(unknown));
        bindings.changed(&channel, was_writable, cx);
    }

    pub(super) fn drive(&self, at: &At, writer: Arc<str>, value: DriveValue, final_value: bool, cx: &mut App) {
        let Some(kernel) = self.kernel() else { return };
        let channel = key(&at.plugin, &writer);
        if drive::supported(at) && !channel.0.is_empty() { return; }
        let Some(input) = self.input(at, &channel, writer, value, final_value, cx) else { return };
        if channel.0.is_empty() {
            self.queue(channel, input, cx, write);
        } else if input.finished {
            let mut bindings = self.bindings.borrow_mut();
            if bindings.pending.get_mut(&channel).is_some_and(|queue| !queue.retain(|other| other.stamp.is_some())) {
                bindings.pending.remove(&channel);
            }
            drop(bindings);
            kernel.drive(&at.plugin, channel.1, input.value, true);
        } else {
            self.queue_custom(channel, input, cx);
        }
    }
}

async fn write(channel: &Key, input: Input) -> bool {
    let Some(kernel) = input.owner.as_ref().and_then(Owner::kernel) else { return false };
    let level = input.value.clamp(0.0, 1.0) as f32;
    let caller = Caller::new().with_by_user(true);
    match channel.1.as_str() {
        AUDIO => kernel.service::<AudioV1>().set_volume(caller, SetVolume::new(level).with_from(input.from)).await.is_ok(),
        SCREEN => kernel.service::<ScreenV1>().set_brightness(caller, SetBrightness::new(level)).await.is_ok(),
        _ => false,
    }
}
