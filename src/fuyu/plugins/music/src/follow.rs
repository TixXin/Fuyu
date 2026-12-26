use fuyu_contracts_island::Stay;
use fuyu_contracts_media::media::{MediaV1, Now, Place, Player, Song};
use fuyu_plugin::api::Caller;
use fuyu_plugin::view::{Level, Trail};
use fuyu_plugin::{Cx, Env, Failure, Surface};
use fuyu_system_base::timer::Wait;
use fuyu_system_sound::media_session::{MediaSessionV1, Sessions};

use crate::clock::{Clock, Heard};
use crate::control::{Command, Intent, give};
use crate::pick::{Candidate, Last, choose, keep_book, key};
use crate::players::{Custom, custom_id, name, names_process, same_player};
use crate::serve;
use crate::source::{Source, sources};
use crate::{ADD, Act, Music, PAGE, PLAYING, notice, widget};
use crate::uses::{IslandCalls, SessionCalls, TimerCalls, WindowCalls};

const JUMP_MS: u64 = 1_000;
const MARGIN_MS: u64 = 20;
const WAITING_MS: u64 = 5_000;

fn candidates(sources: &[Source]) -> Vec<Candidate<'_>> {
    sources.iter().map(|source| Candidate { id: &source.id, app: &source.app, playing: source.playing }).collect()
}

pub fn clock<'a>(clocks: &'a mut [(String, Clock)], id: &str) -> Option<&'a mut Clock> {
    clocks.iter_mut().find(|(held, _)| held == id).map(|(_, clock)| clock)
}

fn same_place(old: &Now, new: &Now, now_ms: u64) -> bool {
    let at = |now: &Now| {
        let playing = now.player.as_ref().is_some_and(|player| player.playing);
        now.place.at(i64::try_from(now_ms).unwrap_or(i64::MAX), playing, now.song.as_ref().map_or(0, |song| song.duration_ms))
    };
    let kind = |place: &Place| (place.clock, place.from_start, place.rate.to_bits());
    kind(&old.place) == kind(&new.place) && at(old).abs_diff(at(new)) < JUMP_MS
}

pub fn reason(failure: &Failure, env: &Env) -> String {
    match failure.code.as_str() {
        Failure::NOT_FOUND => env.t("problem.gone").to_owned(),
        Failure::UNSUPPORTED => env.t("problem.refused").to_owned(),
        _ => env.tf("problem.failed", &[("why", &failure.message)]),
    }
}

impl Music {
    pub(crate) fn enabled(env: &Env) -> bool {
        env.setting::<bool>("musicEnabled")
    }

    pub(crate) fn switch(&mut self, cx: &mut Cx<Act>) {
        let on = Self::enabled(cx);
        if on && self.watch.is_none() {
            self.watch = Some(cx.watch(MediaSessionV1::sessions(), (), Act::Sessions));
        } else if !on && let Some(watch) = self.watch.take() {
            cx.unwatch(watch);
            self.known = false;
            self.listened = false;
            self.emptied = false;
            self.pending = false;
            self.sessions.clear();
            self.clocks.clear();
            self.was_playing.clear();
            (self.intent, self.waiting, self.picked, self.problem) = (None, None, None, None);
            self.showing = None;
            self.notice.forget();
            cx.hide_banner(crate::SONG);
        }
    }

    pub(crate) fn told(&mut self, sessions: Sessions, cx: &mut Cx<Act>) {
        if self.watch.is_none() || !sessions.known {
            return;
        }
        let first = !std::mem::replace(&mut self.known, true);
        self.sessions = sessions.sessions;
        if !first {
            self.listen(cx);
        }
    }

    fn remember(&mut self, now_ms: u64) {
        let there = candidates(&self.sources);
        if there.is_empty() {
            self.emptied |= self.known && self.listened;
            return;
        }
        if std::mem::take(&mut self.emptied) {
            self.last = None;
        }
        let custom = &self.custom;
        keep_book(&mut self.book, &there, |app| custom.iter().any(|one| one.id == app), now_ms);
    }

    fn target(&mut self) -> Option<Source> {
        let there = candidates(&self.sources);
        let playing: Vec<String> = there.iter().filter(|one| one.playing).map(|one| one.id.to_owned()).collect();
        let picked = self.picked.take().filter(|picked| there.iter().any(|one| one.id == picked));
        let other = playing.iter().any(|id| Some(id) != picked.as_ref() && !self.was_playing.contains(id));
        self.was_playing = playing;
        self.picked = picked.filter(|_| !other);
        let index = match &self.picked {
            Some(picked) => there.iter().position(|one| one.id == picked),
            None => choose(&there, &self.book, self.last.as_ref()),
        }?;
        let source = self.sources[index].clone();
        if source.playing {
            self.last = Some(Last { id: source.id.clone(), app: key(&source.app, &source.id) });
        }
        Some(source)
    }

    fn intent_of(&self, id: &str, now_ms: u64) -> Option<&Intent> {
        self.intent.as_ref().filter(|intent| intent.id == id && now_ms < intent.until_ms)
    }

    fn run_clocks(&mut self, now_ms: u64) {
        let sources = std::mem::take(&mut self.sources);
        self.clocks.retain(|(id, _)| sources.iter().any(|source| source.id == *id));
        for source in &sources {
            let intent = self.intent_of(&source.id, now_ms);
            let playing = intent.map_or(source.playing, |intent| intent.playing);
            let held = intent.is_some_and(|intent| intent.skipped.is_none());
            let heard = Heard { song: &source.song(), timeline: source.timeline, playing, held };
            match clock(&mut self.clocks, &source.id) {
                Some(clock) => clock.hear(heard, now_ms),
                None => {
                    let mut clock = Clock::default();
                    clock.hear(heard, now_ms);
                    self.clocks.push((source.id.clone(), clock));
                }
            }
        }
        self.sources = sources;
    }

    fn player(&self, source: &Source, now_ms: u64) -> Player {
        Player::new()
            .with_id(source.id.clone())
            .with_name(source.name.clone())
            .with_app(source.app.clone())
            .with_browser(source.browser)
            .with_playing(self.intent_of(&source.id, now_ms).map_or(source.playing, |intent| intent.playing))
    }

    fn look(&self, target: Option<&Source>, now_ms: u64) -> Now {
        let Some(source) = target else { return Now::default() };
        let song = (!source.title.is_empty()).then(|| Song::new()
            .with_title(source.title.clone())
            .with_artist(source.artist.clone())
            .with_album(source.album.clone())
            .with_duration_ms(source.timeline.map_or(0, |timeline| timeline.duration_ms))
            .with_track(source.track.clone()));
        Now::new()
            .with_player(Some(self.player(source, now_ms)))
            .with_song(song)
            .with_place(self.clocks.iter().find(|(id, _)| *id == source.id).map(|(_, clock)| clock.place(now_ms)).unwrap_or_default())
            .with_can(source.can)
            .with_cover(source.artwork.is_some())
    }

    pub(crate) fn update(&mut self, moved: bool, cx: &mut Cx<Act>) {
        self.look_again(moved, cx);
        if self.follow_sounds(cx) {
            self.look_again(false, cx);
        }
        if let Some((command, until_ms)) = self.waiting.take_if(|_| self.known)
            && cx.now_ms() < until_ms
        {
            self.press(command, cx);
            self.look_again(false, cx);
        }
        if self.showing.take_if(|_| self.known).is_some_and(|until_ms| cx.now_ms() < until_ms) {
            self.show(cx);
        }
    }

    pub(crate) fn show(&mut self, cx: &mut Cx<Act>) {
        if self.watch.is_some() && !self.known {
            self.showing = Some(cx.now_ms() + WAITING_MS);
        } else {
            cx.banner(crate::SONG, &notice::banner(&self.now, self.covers.current(), cx));
        }
    }

    fn look_again(&mut self, moved: bool, cx: &mut Cx<Act>) {
        let now_ms = cx.now_ms();
        self.sources = sources(&self.sessions, &self.sounds, &self.custom, cx.locale());
        self.remember(now_ms);
        let target = self.target();
        self.run_clocks(now_ms);
        let now = self.look(target.as_ref(), now_ms);
        let same = |old: &Now| (&old.player, &old.song, old.can, old.cover) == (&now.player, &now.song, now.can, now.cover);
        let changed = moved || !same(&self.now) || !same_place(&self.now, &now, now_ms);
        let id = |now: &Now| now.player.as_ref().map(|player| player.id.clone());
        if id(&self.now) != id(&now) || self.now.song.as_ref().map(notice::key) != now.song.as_ref().map(notice::key) {
            self.problem = None;
        }
        if changed {
            self.now = now;
            cx.publish(MediaV1::now(), &self.now);
        }
        let artwork = target.as_ref().and_then(|source| Some((source.id.clone(), source.cover_key()?)));
        let playing = self.now.player.as_ref().is_some_and(|player| player.playing) && self.now.song.is_some();
        let shown = playing || widget::is_seen(cx);
        self.covers.follow(artwork.clone(), shown, cx);
        let looking = self.choosing && cx.is_visible(&Surface::page(PAGE));
        let listed = |source: &Source| Some((source.id.clone(), source.cover_key()?));
        let wanted: Vec<_> = self.sources.iter().filter(|_| looking).filter_map(listed).collect();
        self.gallery.follow(&wanted, cx);
        self.share(artwork, now_ms);
        self.show_trail(cx);
        self.hold_island(cx);
        self.tell(cx);
    }

    fn share(&self, artwork: Option<(String, String)>, now_ms: u64) {
        let entry = |source: &Source| serve::Entry { player: self.player(source, now_ms), can: source.can, route: source.route.clone() };
        let players = self.sources.iter().map(entry).collect();
        *self.shared.lock() = serve::Snapshot { now: self.now.clone(), players, artwork, cover: self.covers.held() };
    }

    fn show_trail(&mut self, cx: &mut Cx<Act>) {
        let playing = self.now.player.as_ref().is_some_and(|player| player.playing);
        let trail = self.now.song.as_ref().filter(|_| playing).map(|song| Trail::new()
            .with_icon(Some(notice::icon(self.covers.current())))
            .with_text(song.title.clone())
            .with_level(Level::Active)
            .with_name(if song.artist.is_empty() {
                cx.tf("trail.title", &[("title", &song.title)])
            } else {
                cx.tf("trail.name", &[("title", &song.title), ("artist", &song.artist)])
            }));
        if trail == self.trail {
            return;
        }
        match &trail {
            Some(trail) => cx.trail(PLAYING, trail),
            None => cx.hide_trail(PLAYING),
        }
        self.trail = trail;
    }

    fn hold_island(&mut self, cx: &mut Cx<Act>) {
        let playing = self.now.player.as_ref().is_some_and(|player| player.playing);
        let on = playing && cx.setting::<bool>("autoTuckHoldMusic");
        if std::mem::replace(&mut self.holding, on) != on {
            let island = cx.service::<IslandCalls>();
            cx.send(async move { island.stay(Caller::default(), Stay::new(on)).await });
        }
    }

    fn tell(&mut self, cx: &mut Cx<Act>) {
        let playing = self.now.player.as_ref().is_some_and(|player| player.playing);
        if !self.known || !(playing || self.listened) {
            return;
        }
        let Some(turn) = self.notice.follow(&self.now) else { return };
        let Some(player) = self.now.player.clone().filter(|player| notice::wanted(player, cx)) else { return };
        let rests = cx.setting::<bool>("lastOnly");
        let looks = cx.setting::<bool>("skipFrontmost");
        let (timer, windows) = (cx.service::<TimerCalls>(), cx.service::<WindowCalls>());
        let mac = cx.system() == "macos";
        let in_front = async move {
            if rests {
                let _ = timer.wait(Caller::default(), Wait::new(notice::REST_MS)).await;
            }
            if !looks {
                return false;
            }
            let front = windows.front(Caller::default(), ()).await.ok().flatten().and_then(|window| window.app);
            front.is_some_and(|front| {
                let named = [&front.file, &front.path, &front.name].iter().any(|program| names_process(&player.app, program));
                named || (mac && same_player(&player.app, &front.file))
            })
        };
        cx.run(in_front, move |in_front| Act::Announce(turn, in_front));
    }

    pub(crate) fn ask(&mut self, command: Command, cx: &mut Cx<Act>) {
        if self.watch.is_some() && !self.known {
            self.waiting = Some((command, cx.now_ms() + WAITING_MS));
        } else if self.now.player.is_none() {
            cx.banner(crate::SONG, &notice::banner(&self.now, None, cx));
        } else {
            self.press(command, cx);
        }
    }

    pub(crate) fn press(&mut self, command: Command, cx: &mut Cx<Act>) {
        let Some(player) = self.now.player.as_ref().filter(|_| !self.pending && command.allowed(self.now.can)) else { return };
        let id = player.id.clone();
        let Some(source) = self.sources.iter().find(|source| source.id == id) else { return };
        let given = give(cx.service::<SessionCalls>(), source.route.clone(), command);
        self.pending = true;
        self.problem = None;
        self.expect(&id, command, cx);
        cx.run(given, move |done| Act::Done(id, done));
    }

    pub(crate) fn expect(&mut self, id: &str, command: Command, cx: &mut Cx<Act>) {
        let now_ms = cx.now_ms();
        let Some(source) = self.sources.iter().find(|source| source.id == id) else { return };
        let playing = self.intent_of(id, now_ms).map_or(source.playing, |intent| intent.playing);
        let until_ms = now_ms + command.hold_ms();
        let intent = |playing, skipped| Some(Intent { id: id.to_owned(), playing, until_ms, skipped });
        match command {
            Command::PlayPause => self.intent = intent(!playing, None),
            Command::Next | Command::Previous => self.intent = intent(playing, Some(source.song())),
            Command::Seek(position_ms) => {
                if let Some(clock) = clock(&mut self.clocks, id) {
                    clock.seek(position_ms, now_ms);
                }
            }
        }
        let timer = cx.service::<TimerCalls>();
        let millis = command.hold_ms() + MARGIN_MS;
        cx.run(async move { timer.wait(Caller::default(), Wait::new(millis)).await }, |_| Act::Settle);
    }

    pub(crate) fn missed(&mut self, id: &str, cx: &Cx<Act>) {
        self.intent = self.intent.take().filter(|intent| intent.id != id);
        if let Some(clock) = clock(&mut self.clocks, id) {
            clock.unseek(cx.now_ms());
        }
    }

    pub(crate) fn skipping(&self, now_ms: u64) -> bool {
        let Some(player) = &self.now.player else { return false };
        let song = self.sources.iter().find(|source| source.id == player.id).map(Source::song);
        self.intent_of(&player.id, now_ms).is_some_and(|intent| intent.skipped.is_some() && intent.skipped == song)
    }

    pub(crate) fn pick(&mut self, app: &str) {
        let found = self.sources.iter().filter(|source| key(&source.app, &source.id) == app);
        let Some(source) = found.max_by_key(|source| source.playing) else { return };
        self.last = Some(Last { id: source.id.clone(), app: app.to_owned() });
        self.picked = Some(source.id.clone());
        self.choosing = false;
    }

    pub(crate) fn remove(&mut self, app: &str, cx: &mut Cx<Act>) {
        self.book.retain(|entry| entry.app != app);
        let before = self.custom.len();
        self.custom.retain(|one| one.id != app);
        if self.custom.len() != before {
            self.listen(cx);
        }
    }

    pub(crate) fn add(&mut self, raw: &str, cx: &mut Cx<Act>) {
        let Some(id) = custom_id(raw) else { return };
        cx.edit(&Surface::page(PAGE), ADD, fuyu_plugin::api::Edit::Clear);
        let named = name(crate::players::file_name(raw), &self.custom, cx.locale());
        if !self.custom.iter().any(|one| one.id == id) {
            self.custom.push(Custom { id: id.clone(), name: named });
        }
        if !self.book.iter().any(|entry| entry.app == id) {
            let file = crate::players::file_name(raw).to_owned();
            self.book.push(crate::pick::Entry { app: id, file, seen_ms: cx.now_ms() });
        }
        self.listen(cx);
    }
}
