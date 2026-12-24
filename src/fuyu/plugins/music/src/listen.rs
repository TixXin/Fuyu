use std::sync::atomic::Ordering;

use fuyu_plugin::{Cx, Surface};
use fuyu_system_base::timer::TimerV1;
use fuyu_system_desktop::windows::{Window, WindowsV1};
use fuyu_system_sound::media_session::{MediaSessionV1, Playback};

use crate::sounds::{Listener, Sounds, could_play};
use crate::source::SOUND;
use crate::{Act, Music, PAGE};

const SEEN_MS: u64 = 3_000;
const UNSEEN_MS: u64 = 5_000;
const SILENT_MS: u64 = 30_000;
const FRONT_MS: u64 = 30_000;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Listening {
    #[default]
    Off,
    Once,
    Every(u64),
}

impl Music {
    fn wanted_listening(&self, cx: &Cx<Act>) -> Listening {
        let on = self.watch.is_some() && self.known;
        if !on || self.sessions.iter().any(|session| session.playback == Playback::Playing) {
            return Listening::Off;
        }
        if cx.is_visible(&Surface::page(PAGE)) {
            return Listening::Every(SEEN_MS);
        }
        match &self.now.player {
            Some(player) if player.id.starts_with(SOUND) => Listening::Every(if player.playing { UNSEEN_MS } else { SILENT_MS }),
            _ => Listening::Once,
        }
    }

    pub(crate) fn follow_sounds(&mut self, cx: &mut Cx<Act>) -> bool {
        let wanted = self.wanted_listening(cx);
        if wanted == self.listening {
            return false;
        }
        let was = std::mem::replace(&mut self.listening, wanted);
        if wanted == Listening::Off {
            self.turns.fetch_add(1, Ordering::Relaxed);
            self.listened = false;
            if let Some(front) = self.front.take() {
                cx.unwatch(front);
            }
            return std::mem::take(&mut self.sounds) != Sounds::default();
        }
        if self.front.is_none() {
            self.front = Some(cx.watch(WindowsV1::front(), (), Act::Front));
        }
        if was == Listening::Off || wanted != Listening::Once {
            self.listen(cx);
        } else {
            self.turns.fetch_add(1, Ordering::Relaxed);
        }
        false
    }

    fn listener(&self, cx: &Cx<Act>) -> Listener {
        Listener {
            sessions: cx.service::<MediaSessionV1>(),
            windows: cx.service::<WindowsV1>(),
            timer: cx.service::<TimerV1>(),
            custom: self.custom.clone(),
            turn: self.turns.fetch_add(1, Ordering::Relaxed) + 1,
            turns: self.turns.clone(),
        }
    }

    pub(crate) fn listen(&mut self, cx: &mut Cx<Act>) {
        if self.listening == Listening::Off {
            return;
        }
        let listener = self.listener(cx);
        let turn = listener.turn;
        cx.run(listener.once(), move |sounds| Act::Sounds(turn, sounds));
    }

    pub(crate) fn heard(&mut self, turn: u64, sounds: Option<Sounds>, cx: &mut Cx<Act>) {
        if turn != self.turns.load(Ordering::Relaxed) {
            return;
        }
        self.listened = true;
        let Some(sounds) = sounds else { return };
        self.sounds = sounds;
        if let Listening::Every(millis) = self.listening {
            let listener = self.listener(cx);
            let turn = listener.turn;
            cx.run(listener.until_changed(self.sounds.clone(), millis), move |sounds| Act::Sounds(turn, sounds));
        }
    }

    pub(crate) fn fronted(&mut self, window: Option<&Window>, cx: &mut Cx<Act>) {
        if self.listening != Listening::Once {
            return;
        }
        let now = cx.now_ms();
        let likely = window.is_some_and(|window| could_play(window, &self.custom));
        if likely || now.saturating_sub(self.front_ms) >= FRONT_MS {
            self.front_ms = now;
            self.listen(cx);
        }
    }
}
