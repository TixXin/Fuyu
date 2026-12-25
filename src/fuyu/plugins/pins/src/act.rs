mod choose;

use fuyu_plugin::api::Caller;
use fuyu_plugin::view::{Banner, Tone};
use fuyu_plugin::{Cx, Failure};
use fuyu_system_capture::pin_window::{Hide, Id, Listed, MAX_WINDOWS, PinEvent, PinWindowV1, Show, Shown, Update};
use fuyu_system_data::fs::{At, FsV1, Kind, Listing, Remove};

use crate::intake::{Added, parse_file_name};
use crate::menu::{self, Command};
use crate::{Act, Made, Pin, Pins, intake, number, window_id};

const NOTICE: &str = "notice";
const NOTICE_MS: u64 = 4_000;

fn actual(zoom: f32) -> bool {
    (zoom - 1.0).abs() < 1e-3
}

pub(crate) fn removal(file: String) -> Remove {
    Remove { path: file, recursive: false, permanent: true }
}

impl Pins {
    fn index(&self, n: u64) -> Option<usize> {
        self.pins.iter().position(|pin| pin.n == n)
    }

    fn entries(pin: &Pin, cx: &Cx<Act>) -> Vec<fuyu_system_capture::pin_window::MenuEntry> {
        menu::entries(pin.folded, actual(pin.zoom), |key| cx.tf(key, &[]))
    }

    fn show_of(pin: &Pin, focus: bool, cx: &Cx<Act>) -> Show {
        Show {
            id: window_id(pin.n),
            path: intake::file_name(pin.n, pin.rev),
            name: cx.tf("pin.name", &[]),
            at: pin.at,
            zoom: pin.zoom,
            opacity: pin.opacity,
            folded: pin.folded,
            focus,
            menu: Self::entries(pin, cx),
        }
    }

    fn apply(&mut self, shown: &Shown) -> bool {
        let Some(at) = number(&shown.id).and_then(|n| self.index(n)) else {
            return false;
        };
        let pin = &mut self.pins[at];
        let changed = pin.folded != shown.folded || actual(pin.zoom) != actual(shown.zoom);
        pin.at = Some(shown.at);
        pin.zoom = shown.zoom;
        pin.opacity = shown.opacity;
        pin.folded = shown.folded;
        pin.scale = shown.scale;
        changed
    }

    pub(crate) fn moved(&mut self, shown: &Shown, cx: &mut Cx<Act>) {
        if !self.apply(shown) {
            return;
        }
        let Some(pin) = number(&shown.id).and_then(|n| self.index(n)).map(|at| &self.pins[at]) else {
            return;
        };
        let update = Update { id: shown.id.clone(), menu: Some(Self::entries(pin, cx)), ..Update::default() };
        let windows = cx.service::<PinWindowV1>();
        cx.send(async move { windows.update(Caller::default(), update).await.map(drop) });
    }

    fn arrived(&mut self, shown: &Shown, cx: &mut Cx<Act>) {
        if number(&shown.id).and_then(|n| self.index(n)).is_some() {
            self.moved(shown, cx);
        } else {
            let (windows, id) = (cx.service::<PinWindowV1>(), shown.id.clone());
            cx.send(async move { windows.close(Caller::default(), Id { id }).await.map(drop) });
        }
    }

    pub(crate) fn add(&mut self, added: Added, cx: &mut Cx<Act>) {
        let evicted = (self.pins.len() >= MAX_WINDOWS).then(|| self.pins.remove(0));
        self.next = self.next.max(added.n);
        self.kept = true;
        let pin = Pin { n: added.n, at: added.at, zoom: 1.0, opacity: 1.0, ..Pin::default() };
        let show = Self::show_of(&pin, true, cx);
        self.pins.push(pin);
        let unhide = std::mem::take(&mut self.hidden) || !std::mem::replace(&mut self.known, true);
        self.asked = false;
        let (windows, fs, n) = (cx.service::<PinWindowV1>(), cx.service::<FsV1>(), added.n);
        cx.run(
            async move {
                if let Some(old) = evicted {
                    windows.close(Caller::default(), Id { id: window_id(old.n) }).await?;
                    if let Err(failure) = fs.remove(Caller::default(), removal(intake::file_name(old.n, old.rev))).await {
                        eprintln!("an old picture was not removed: {}", failure.code);
                    }
                }
                if unhide {
                    windows.hide(Caller::default(), Hide { hidden: false }).await?;
                }
                windows.show(Caller::default(), show).await
            },
            move |result| Act::Opened(n, result),
        );
    }

    pub(crate) fn opened(&mut self, n: u64, result: Result<Shown, Failure>, cx: &mut Cx<Act>) {
        match result {
            Ok(shown) => self.arrived(&shown, cx),
            Err(failure) => {
                eprintln!("the picture was not pinned: {}", failure.code);
                self.close(n, cx);
                self.notice("banner.failed", cx);
            }
        }
    }

    pub(crate) fn listed(&mut self, listed: Listed, cx: &mut Cx<Act>) {
        self.knows(listed.hidden, cx);
        for shown in &listed.pins {
            self.arrived(shown, cx);
        }
        let missing: Vec<u64> = self
            .pins
            .iter()
            .filter(|pin| pin.n <= self.before && !listed.pins.iter().any(|shown| number(&shown.id) == Some(pin.n)))
            .map(|pin| pin.n)
            .collect();
        if !cx.setting::<bool>("restorePins") {
            missing.into_iter().for_each(|n| self.close(n, cx));
            return;
        }
        let shows: Vec<(u64, Show)> = self
            .pins
            .iter()
            .filter(|pin| missing.contains(&pin.n))
            .map(|pin| (pin.n, Self::show_of(pin, false, cx)))
            .collect();
        if shows.is_empty() {
            return;
        }
        let windows = cx.service::<PinWindowV1>();
        cx.run(
            async move {
                let mut results = Vec::with_capacity(shows.len());
                for (n, show) in shows {
                    results.push((n, windows.show(Caller::default(), show).await));
                }
                results
            },
            Act::Restored,
        );
    }

    pub(crate) fn restored(&mut self, results: Vec<(u64, Result<Shown, Failure>)>, cx: &mut Cx<Act>) {
        for (n, result) in results {
            match result {
                Ok(shown) => self.arrived(&shown, cx),
                Err(failure) if failure.is(Failure::NOT_FOUND) || failure.is(Failure::BAD_PARAMS) => {
                    eprintln!("a kept picture can no longer be shown: {}", failure.code);
                    self.close(n, cx);
                }
                Err(failure) => eprintln!("a pin was not put back: {}", failure.code),
            }
        }
    }

    pub(crate) fn heard(&mut self, event: PinEvent, cx: &mut Cx<Act>) {
        match event {
            PinEvent::Changed(shown) => self.moved(&shown, cx),
            PinEvent::Chosen { id, entry } => {
                if let (Some(n), Some(command)) = (number(&id), Command::of(&entry)) {
                    self.choose(n, command, cx);
                }
            }
            PinEvent::Annotated { id, path } => {
                let name = path.rsplit(['/', '\\']).next().unwrap_or_default();
                if let Some((n, rev)) = parse_file_name(name)
                    && number(&id) == Some(n)
                    && self.index(n).is_some_and(|at| rev > self.pins[at].rev)
                {
                    self.swap(n, rev, cx);
                }
            }
            PinEvent::Closed { id } => {
                if let Some(n) = number(&id) {
                    self.close(n, cx);
                }
            }
        }
    }

    fn swap(&mut self, n: u64, rev: u32, cx: &mut Cx<Act>) {
        let Some(at) = self.index(n) else { return };
        let old = intake::file_name(n, self.pins[at].rev);
        self.pins[at].rev = rev;
        let update = Update { id: window_id(n), path: Some(intake::file_name(n, rev)), ..Update::default() };
        let (windows, fs) = (cx.service::<PinWindowV1>(), cx.service::<FsV1>());
        cx.run(
            async move {
                let shown = windows.update(Caller::default(), update).await;
                if let Err(failure) = fs.remove(Caller::default(), removal(old)).await {
                    eprintln!("an old picture was not removed: {}", failure.code);
                }
                shown
            },
            Act::Updated,
        );
    }

    pub(crate) fn made(&mut self, made: Made, cx: &mut Cx<Act>) {
        let Some(at) = self.index(made.n) else {
            let (fs, file) = (cx.service::<FsV1>(), intake::file_name(made.n, made.rev));
            cx.send(async move { fs.remove(Caller::default(), removal(file)).await });
            return;
        };
        self.pins[at].changing = false;
        match made.done {
            Ok(()) => self.swap(made.n, made.rev, cx),
            Err(failure) => {
                eprintln!("the picture was not changed: {}", failure.code);
                self.say(made.n, "say.changeFailed", cx);
            }
        }
    }

    pub(crate) fn close(&mut self, n: u64, cx: &mut Cx<Act>) {
        let Some(at) = self.index(n) else { return };
        let pin = self.pins.remove(at);
        let (windows, fs) = (cx.service::<PinWindowV1>(), cx.service::<FsV1>());
        cx.send(async move {
            windows.close(Caller::default(), Id { id: window_id(pin.n) }).await?;
            fs.remove(Caller::default(), removal(intake::file_name(pin.n, pin.rev))).await
        });
    }

    pub(crate) fn close_all(&mut self, cx: &mut Cx<Act>) {
        let all: Vec<u64> = self.pins.iter().map(|pin| pin.n).collect();
        all.into_iter().for_each(|n| self.close(n, cx));
    }

    pub(crate) fn knows(&mut self, hidden: bool, cx: &mut Cx<Act>) {
        if !std::mem::replace(&mut self.known, true) {
            self.hidden = hidden;
        }
        if std::mem::take(&mut self.asked) {
            self.toggle(cx);
        }
    }

    pub(crate) fn toggle(&mut self, cx: &mut Cx<Act>) {
        if self.pins.is_empty() {
            return;
        }
        if !self.known {
            self.asked = !self.asked;
            return;
        }
        self.hidden = !self.hidden;
        let (windows, hidden) = (cx.service::<PinWindowV1>(), self.hidden);
        cx.send(async move { windows.hide(Caller::default(), Hide { hidden }).await });
    }

    pub(crate) fn sweep(&mut self, listing: Listing, cx: &mut Cx<Act>) {
        for entry in listing.entries.into_iter().filter(|entry| entry.kind == Kind::File) {
            let Some((n, rev)) = parse_file_name(&entry.name) else { continue };
            if n > self.before || self.index(n).is_some_and(|at| rev >= self.pins[at].rev) {
                continue;
            }
            let (fs, path) = (cx.service::<FsV1>(), At { path: format!("{}/{}", intake::FOLDER, entry.name) });
            cx.send(async move { fs.remove(Caller::default(), removal(path.path)).await });
        }
    }

    pub(crate) fn notice(&mut self, key: &str, cx: &mut Cx<Act>) {
        let banner = Banner { title: cx.tf(key, &[]), tone: Tone::Warn, ttl_ms: NOTICE_MS, ..Banner::default() };
        cx.banner(NOTICE, &banner);
    }
}
