use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use fuyu_contracts_media::media::{COVER_SECONDS, Can, Clock, Cover, Media, Now, Player, Seek, Target};
use fuyu_plugin::api::{BoxFuture, Caller};
use fuyu_plugin::{Failure, Handle};
use fuyu_system_base::blob::Lend;
use fuyu_system_sound::media_session::Target as Session;

use crate::Act;
use crate::control::{Command, give};
use crate::source::Route;
use crate::uses::{Blob, MediaSession};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Entry {
    pub player: Player,
    pub can: Can,
    pub route: Route,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Snapshot {
    pub now: Now,
    pub players: Vec<Entry>,
    pub artwork: Option<(String, String)>,
    pub cover: Option<(String, u64)>,
}

#[derive(Clone, Default)]
pub struct Shared(Arc<Mutex<Snapshot>>);

impl Shared {
    pub fn lock(&self) -> MutexGuard<'_, Snapshot> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn find(&self, player: Option<&str>) -> Result<Entry, Failure> {
        let held = self.lock();
        let wanted = player.or(held.now.player.as_ref().map(|player| player.id.as_str()));
        let found = held.players.iter().find(|entry| Some(entry.player.id.as_str()) == wanted);
        found.cloned().ok_or_else(|| Failure::new(Failure::NOT_FOUND, "no such player"))
    }
}

pub struct Service {
    pub handle: Handle<Act>,
    pub shared: Shared,
    pub sessions: Arc<dyn MediaSession>,
    pub blob: Arc<dyn Blob>,
}

impl Service {
    fn give(&self, player: Option<String>, command: Command) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async move {
            let entry = self.shared.find(player.as_deref())?;
            if !command.allowed(entry.can) {
                return Err(Failure::new(Failure::UNSUPPORTED, "this player does not take that"));
            }
            let id = entry.player.id;
            self.handle.post(Act::Expect(id.clone(), command));
            let done = give(self.sessions.clone(), entry.route, command).await;
            if done.is_err() {
                self.handle.post(Act::Missed(id));
            }
            done
        })
    }

    async fn picture(&self) -> Result<Option<u64>, Failure> {
        let (artwork, cover) = {
            let held = self.shared.lock();
            (held.artwork.clone(), held.cover.clone())
        };
        let Some((id, key)) = artwork else { return Ok(None) };
        if let Some((_, blob)) = cover.filter(|(held, _)| *held == key) {
            return Ok(Some(blob));
        }
        let Some(found) = self.sessions.artwork(Caller::default(), Session { id }).await? else { return Ok(None) };
        self.handle.post(Act::Lent(key, found.blob));
        Ok(Some(found.blob))
    }
}

impl Media for Service {
    fn now(&self, _: Caller, _: ()) -> BoxFuture<'_, Result<Now, Failure>> {
        Box::pin(async { Ok(self.shared.lock().now.clone()) })
    }

    fn players(&self, _: Caller, _: ()) -> BoxFuture<'_, Result<Vec<Player>, Failure>> {
        Box::pin(async { Ok(self.shared.lock().players.iter().map(|entry| entry.player.clone()).collect()) })
    }

    fn play_pause(&self, _: Caller, target: Target) -> BoxFuture<'_, Result<(), Failure>> {
        self.give(target.player, Command::PlayPause)
    }

    fn next(&self, _: Caller, target: Target) -> BoxFuture<'_, Result<(), Failure>> {
        self.give(target.player, Command::Next)
    }

    fn previous(&self, _: Caller, target: Target) -> BoxFuture<'_, Result<(), Failure>> {
        self.give(target.player, Command::Previous)
    }

    fn seek(&self, _: Caller, seek: Seek) -> BoxFuture<'_, Result<(), Failure>> {
        self.give(seek.player, Command::Seek(seek.position_ms))
    }

    fn align(&self, _: Caller, seek: Seek) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async move {
            let id = self.shared.find(seek.player.as_deref())?.player.id;
            {
                let held = self.shared.lock();
                let shown = held.now.player.as_ref().is_some_and(|player| player.id == id);
                if !shown || held.now.song.is_none() || held.now.place.clock != Clock::Counted {
                    return Err(Failure::new(Failure::UNSUPPORTED, "the player tells its position itself"));
                }
            }
            self.handle.post(Act::Align(id, seek.position_ms));
            Ok(())
        })
    }

    fn cover(&self, caller: Caller, _: ()) -> BoxFuture<'_, Result<Option<Cover>, Failure>> {
        Box::pin(async move {
            let Some(blob) = self.picture().await? else { return Ok(None) };
            if let Some(plugin) = caller.plugin() {
                let lend = Lend { id: blob, plugin: plugin.to_owned(), seconds: COVER_SECONDS };
                self.blob.lend(Caller::default(), lend).await?;
            }
            Ok(Some(Cover { blob }))
        })
    }
}
