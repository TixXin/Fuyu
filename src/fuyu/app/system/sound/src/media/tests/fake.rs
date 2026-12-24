use std::{
    sync::{MutexGuard, atomic::AtomicBool, atomic::AtomicUsize, atomic::Ordering},
    thread,
    time::Instant,
};

use app_system_base::flow::{Heard, begin};

use super::super::*;

#[derive(Clone)]
pub struct Player {
    pub key: u64,
    pub app: String,
    pub song: Song,
    pub playing: Playing,
    pub picture: Option<Vec<u8>>,
    pub accepts: bool,
}

#[derive(Default)]
pub struct State {
    pub players: Vec<Player>,
    pub current: Option<u64>,
    pub broken: bool,
    pub silent: bool,
    pub hear: Option<Hear>,
    pub opened: Vec<Instant>,
    pub closed: usize,
    pub lists: usize,
    pub done: Vec<(u64, Act)>,
    pub pressed: Vec<Key>,
    pub outputs: Vec<Output>,
    pub programs: Vec<Program>,
    pub crash: bool,
}

#[derive(Clone, Default)]
pub struct Fake {
    state: Arc<Mutex<State>>,
    pub hang: Arc<AtomicBool>,
    pub hung: Arc<AtomicUsize>,
}

impl Fake {
    pub fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn with(players: Vec<Player>) -> Self {
        let fake = Self::default();
        fake.state().players = players;
        fake
    }

    pub fn tell(&self, signal: Signal) {
        let hear = self.state().hear.clone();
        if let Some(hear) = hear {
            hear(signal);
        }
    }

    pub fn change(&self, key: u64, signal: Signal, change: impl FnOnce(&mut Player)) {
        if let Some(player) = self
            .state()
            .players
            .iter_mut()
            .find(|player| player.key == key)
        {
            change(player);
        }
        self.tell(signal);
    }

    fn wait_while_hung(&self) {
        if self.hang.load(Ordering::SeqCst) {
            self.hung.fetch_add(1, Ordering::SeqCst);
            while self.hang.load(Ordering::SeqCst) {
                thread::sleep(Duration::from_millis(2));
            }
        }
    }
}

struct Open(Fake);

impl Drop for Open {
    fn drop(&mut self) {
        let mut state = self.0.state();
        state.closed += 1;
        state.hear = None;
    }
}

impl Open {
    fn player(&self, key: u64) -> std::result::Result<Player, Trouble> {
        let state = self.0.state();
        let found = state.players.iter().find(|player| player.key == key);
        found
            .cloned()
            .ok_or_else(|| Trouble::Refused(Error::not_found("gone")))
    }
}

impl Players for Open {
    fn list(&mut self) -> std::result::Result<Vec<Found>, Trouble> {
        self.0.wait_while_hung();
        let mut state = self.0.state();
        state.lists += 1;
        if std::mem::take(&mut state.crash) {
            drop(state);
            panic!("on purpose");
        }
        if state.broken {
            return Err(Trouble::Lost("the service is gone".into()));
        }
        Ok(state
            .players
            .iter()
            .map(|player| Found {
                key: player.key,
                app: player.app.clone(),
                current: state.current == Some(player.key),
            })
            .collect())
    }

    fn song(&mut self, key: u64) -> std::result::Result<Song, Trouble> {
        self.player(key).map(|player| player.song)
    }

    fn playing(&mut self, key: u64) -> std::result::Result<Playing, Trouble> {
        self.player(key).map(|player| player.playing)
    }

    fn picture(&mut self, key: u64) -> std::result::Result<Option<Vec<u8>>, Trouble> {
        self.player(key).map(|player| player.picture)
    }

    fn act(&mut self, key: u64, act: Act) -> std::result::Result<bool, Trouble> {
        let accepts = self.player(key)?.accepts;
        self.0.state().done.push((key, act));
        Ok(accepts)
    }

    fn silent(&self) -> bool {
        self.0.state().silent
    }
}

impl Device for Fake {
    fn open(&self, hear: Hear) -> std::result::Result<Box<dyn Players>, Trouble> {
        let mut state = self.state();
        state.opened.push(Instant::now());
        if state.broken {
            return Err(Trouble::Lost("the service is gone".into()));
        }
        state.hear = Some(hear);
        drop(state);
        Ok(Box::new(Open(self.clone())))
    }

    fn press(&self, key: Key) -> Result<()> {
        self.state().pressed.push(key);
        Ok(())
    }

    fn outputs(&self) -> Result<Vec<Output>> {
        Ok(self.state().outputs.clone())
    }

    fn programs(&self) -> Result<Vec<Program>> {
        Ok(self.state().programs.clone())
    }
}

pub fn everything() -> Can {
    Can {
        play_pause: true,
        next: true,
        previous: true,
        seek: true,
        shuffle: true,
        repeat: true,
    }
}

pub fn player(key: u64, app: &str, title: &str) -> Player {
    Player {
        key,
        app: app.into(),
        song: Song {
            track: Track {
                title: title.into(),
                artist: "Someone".into(),
                ..Track::default()
            },
            artwork: false,
        },
        playing: Playing {
            playback: Playback::Playing,
            can: everything(),
            shuffle: Some(false),
            repeat: Some(Repeat::Off),
            rate: 1.0,
            timeline: None,
        },
        picture: None,
        accepts: true,
    }
}

pub fn quick() -> Pace {
    Pace {
        coalesce: Duration::from_millis(80),
        first_retry: Duration::from_millis(40),
        longest_retry: Duration::from_millis(160),
        stable: Duration::from_secs(30),
        check: Duration::from_secs(30),
        call: Duration::from_secs(5),
        linger: Duration::from_millis(50),
    }
}

pub fn media(fake: &Fake) -> Media {
    Media::with_pace(Arc::new(fake.clone()), quick())
}

pub fn until(what: &str, check: impl Fn() -> bool) {
    let start = Instant::now();
    while !check() {
        assert!(start.elapsed() < Duration::from_secs(10), "never: {what}");
        thread::sleep(Duration::from_millis(3));
    }
}

pub struct Ear {
    flow: Option<Flow>,
    heard: Heard,
    all: Mutex<Vec<Sessions>>,
}

impl Ear {
    pub fn on(media: &Media) -> Self {
        let heard = Heard::default();
        let mut flow = media.watch(heard.out());
        assert!(begin(&mut flow).is_pending());
        Self {
            flow: Some(flow),
            heard,
            all: Mutex::default(),
        }
    }

    pub fn all(&self) -> Vec<Sessions> {
        let mut all = self.all.lock().unwrap_or_else(PoisonError::into_inner);
        let more = self.heard.take().into_iter();
        all.extend(more.map(|value| serde_json::from_value(value).expect("sessions")));
        all.clone()
    }

    pub fn wait(&self, count: usize) -> Vec<Sessions> {
        until(&format!("{count} states"), || self.all().len() >= count);
        self.all()
    }

    pub fn quiet_at(&self, count: usize) -> Vec<Sessions> {
        self.wait(count);
        thread::sleep(Duration::from_millis(150));
        let all = self.all();
        assert_eq!(all.len(), count, "{all:?}");
        all
    }

    pub fn leave(mut self) {
        drop(self.flow.take());
    }
}
