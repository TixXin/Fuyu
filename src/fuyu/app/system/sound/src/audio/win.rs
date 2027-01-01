use std::{
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};

use app_system_base::{Error, Result, os_error, subscription::Subscription};
use fuyu_system_sound::audio::{Output, Volume};
use windows::{Win32::Foundation::ERROR_NOT_FOUND, core::HRESULT};

use super::{
    Device, Finished, OutputsReport, Playback, Report, decode, endpoint, outputs,
    player::{Player, Signal},
};

pub struct System;

impl Device for System {
    fn read(&self) -> Result<Volume> {
        endpoint::read().map_err(device_error)
    }

    fn set_level(&self, level: f32) -> Result<()> {
        endpoint::set_level(level).map_err(device_error)
    }

    fn set_muted(&self, muted: bool) -> Result<()> {
        endpoint::set_muted(muted).map_err(device_error)
    }

    fn watch(&self, report: Report) -> Result<Subscription> {
        let watch = endpoint::watch(report).map_err(Error::failed)?;
        Ok(Subscription::new(move || drop(watch)))
    }

    fn outputs(&self) -> Result<Vec<Output>> {
        outputs::win::outputs()
    }

    fn set_output(&self, id: &str) -> Result<()> {
        outputs::win::set_output(id)
    }

    fn watch_outputs(&self, report: OutputsReport) -> Result<Subscription> {
        outputs::win::watch_outputs(report)
    }

    fn play(&self, path: &Path, volume: f32, looping: bool, finished: Finished) -> Result<Subscription> {
        self.play_with(path, Playback::plain(volume, looping), finished)
    }

    fn play_with(
        &self,
        path: &Path,
        playback: Playback,
        finished: Finished,
    ) -> Result<Subscription> {
        let pcm = decode::decode(path)?;
        let signal = Arc::new(Signal::new().map_err(Error::failed)?);
        let mut player = Player::start(pcm, playback, signal.handle()).map_err(Error::failed)?;
        let started = std::time::Instant::now();
        let stopped = Arc::new(AtomicBool::new(false));
        let (theirs, wake) = (Arc::clone(&stopped), Arc::clone(&signal));
        let thread = thread::Builder::new()
            .name("fuyu-sound".into())
            .spawn(move || {
                while !theirs.load(Ordering::SeqCst) {
                    let left = playback.limit.map(|limit| limit.saturating_sub(started.elapsed()));
                    if !wake.wait(left) || theirs.load(Ordering::SeqCst) {
                        break;
                    }
                    if !matches!(player.advance(), Ok(true)) {
                        break;
                    }
                }
                drop(player);
                if !theirs.load(Ordering::SeqCst) {
                    finished();
                }
            })
            .map_err(|error| Error::failed(error.to_string()))?;
        Ok(Subscription::new(move || {
            stopped.store(true, Ordering::SeqCst);
            signal.set();
            if thread.thread().id() != thread::current().id() {
                let _ = thread.join();
            }
        }))
    }
}

fn device_error(error: windows::core::Error) -> Error {
    if error.code() == HRESULT::from_win32(ERROR_NOT_FOUND.0) {
        Error::not_found("there is no output device")
    } else {
        os_error(error)
    }
}
