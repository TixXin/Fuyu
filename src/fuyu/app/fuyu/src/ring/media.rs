use std::{cell::OnceCell, sync::Arc};

use app_kernel::Kernel;
use app_shell_core::bar::gestures::Gesture;
use fuyu_api::{Caller, Failure};
use fuyu_system_sound::{
    audio::{self, Audio, AudioV1, SetVolume},
    media_session::{self, Key, MediaSession, MediaSessionV1, Press},
};
use gpui::{App, Task};
use tokio::sync::mpsc::{self, Receiver, Sender};

use crate::engine::Engine;

const STEP: f32 = 0.05;
const CAPACITY: usize = 8;

#[derive(Debug, Clone, Copy)]
enum Action {
    Volume(f32),
    Press(Key),
}

fn route(gesture: &Gesture, command: impl FnOnce(&str, &str), send: impl FnOnce(Action)) {
    match gesture {
        Gesture::Nothing | Gesture::Toggle => {}
        Gesture::Command { plugin, command: id } => command(plugin, id),
        Gesture::VolumeUp => send(Action::Volume(STEP)),
        Gesture::VolumeDown => send(Action::Volume(-STEP)),
        Gesture::PlayPause => send(Action::Press(Key::PlayPause)),
        Gesture::PreviousTrack => send(Action::Press(Key::Previous)),
        Gesture::NextTrack => send(Action::Press(Key::Next)),
        Gesture::Search | Gesture::Screenshot => log::info!("nothing answers the gesture {gesture:?}"),
    }
}

#[derive(Default)]
pub(super) struct Queue(OnceCell<Worker>);

struct Worker {
    sender: Sender<Action>,
    _task: Task<()>,
}

impl Queue {
    pub(super) fn dispatch(&self, gesture: &Gesture, engine: Option<&Engine>, cx: &App) {
        let Some(engine) = engine else {
            return log::warn!("bar gesture {gesture:?} skipped because the engine is not ready");
        };
        route(gesture, |plugin, command| engine.bar_gesture(plugin, command), |action| {
            let worker = self.0.get_or_init(|| {
                let (sender, receiver) = mpsc::channel(CAPACITY);
                let kernel = engine.kernel();
                let task = cx.background_executor().spawn(async move {
                    Services::new(&kernel).process(receiver).await;
                });
                Worker { sender, _task: task }
            });
            if let Err(error) = worker.sender.try_send(action) {
                log::warn!("bar gesture {action:?} skipped: {error}");
            }
        });
    }
}

struct Services {
    audio: Option<Arc<dyn Audio>>,
    media: Option<Arc<dyn MediaSession>>,
}

impl Services {
    fn new(kernel: &Kernel) -> Self {
        Self {
            audio: kernel.offers(audio::SERVICE).then(|| kernel.service::<AudioV1>()),
            media: kernel.offers(media_session::SERVICE).then(|| kernel.service::<MediaSessionV1>()),
        }
    }

    async fn process(&self, mut receiver: Receiver<Action>) {
        while let Some(action) = receiver.recv().await {
            if let Err(error) = self.execute(action).await {
                log::warn!("bar gesture {action:?} failed: {error}");
            }
        }
    }

    async fn execute(&self, action: Action) -> Result<(), Failure> {
        let caller = Caller::new().with_by_user(true);
        match action {
            Action::Press(key) => {
                let media = self.media.as_ref().ok_or_else(|| {
                    Failure::new(Failure::NOT_READY, "the media key service is unavailable")
                })?;
                media.press(caller, Press::new(key)).await
            }
            Action::Volume(delta) => {
                let audio = self.audio.as_ref().ok_or_else(|| {
                    Failure::new(Failure::NOT_READY, "the volume service is unavailable")
                })?;
                let current = audio.volume(caller.clone(), ()).await?;
                if current.unavailable {
                    return Err(Failure::new(Failure::UNSUPPORTED, "the output has no volume control"));
                }
                if !(0.0..=1.0).contains(&current.level) {
                    return Err(Failure::new(Failure::BAD_RESULT, "invalid output volume"));
                }
                let level = (current.level + delta).clamp(0.0, 1.0);
                if level == current.level && !(current.muted && delta > 0.0) {
                    return Ok(());
                }
                let request = SetVolume::new(level).with_from(Some(current.level));
                audio.set_volume(caller, request).await
            }
        }
    }
}

#[cfg(test)]
mod tests;
