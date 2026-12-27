use std::sync::Mutex;

use app_shell_core::bar::gestures::{BarGestures, WHEEL_GAP_MS, WheelGesture};
use fuyu_api::BoxFuture;
use fuyu_system_sound::audio::{Mute, Volume};
use tokio::sync::oneshot;

use super::*;

#[derive(Debug, PartialEq)]
enum Call {
    Read,
    Write(SetVolume),
    Press(Key),
}

use Call::{Read, Write};

#[derive(Default)]
struct Output {
    volume: Mutex<Option<Volume>>,
    calls: Mutex<Vec<Call>>,
    hold: Mutex<Option<oneshot::Receiver<()>>>,
    no_player: bool,
}

impl Output {
    fn services(self: &Arc<Self>) -> Services {
        Services { audio: Some(self.clone()), media: Some(self.clone()) }
    }

    fn record(&self, caller: Caller, call: Call) {
        assert!(caller.by_user && caller.plugin().is_none());
        self.calls.lock().unwrap().push(call);
    }

    fn take(&self) -> Vec<Call> {
        std::mem::take(&mut *self.calls.lock().unwrap())
    }
}

impl Audio for Output {
    fn volume(&self, caller: Caller, (): ()) -> BoxFuture<'_, Result<Volume, Failure>> {
        self.record(caller, Read);
        let now = *self.volume.lock().unwrap();
        Box::pin(async move { now.ok_or_else(|| Failure::new(Failure::NOT_FOUND, "no device")) })
    }

    fn set_volume(&self, caller: Caller, request: SetVolume) -> BoxFuture<'_, Result<(), Failure>> {
        self.record(caller, Write(request));
        let hold = self.hold.lock().unwrap().take();
        Box::pin(async move {
            if let Some(hold) = hold {
                hold.await.map_err(|_| Failure::new(Failure::PEER_GONE, "output disconnected"))?;
            }
            self.volume.lock().unwrap().as_mut().unwrap().level = request.level;
            Ok(())
        })
    }

    fn mute(&self, _: Caller, _: Mute) -> BoxFuture<'_, Result<(), Failure>> {
        panic!("only the audio service decides whether to unmute")
    }
}

impl MediaSession for Output {
    fn press(&self, caller: Caller, request: Press) -> BoxFuture<'_, Result<(), Failure>> {
        self.record(caller, Call::Press(request.key));
        Box::pin(async move {
            if self.no_player {
                return Err(Failure::new(Failure::UNSUPPORTED, "no current player"));
            }
            Ok(())
        })
    }
}

fn action(gesture: &Gesture) -> Action {
    let mut action = None;
    route(gesture, |_, _| panic!("unexpected command"), |one| action = Some(one));
    action.unwrap()
}

fn write(from: f32, level: f32) -> Call {
    Write(SetVolume::new(level).with_from(Some(from)))
}

#[test]
fn unbound_and_local_actions_do_nothing_and_each_plugin_command_goes_once() {
    let mut commands = Vec::new();
    let bindings = BarGestures::default();
    for gesture in [
        bindings.double_click, bindings.middle_click, bindings.wheel_up, bindings.wheel_down,
        Gesture::Toggle, Gesture::Search, Gesture::Screenshot, Gesture::from_name("unknown"),
        Gesture::from_name("command:rust/p:run"), Gesture::from_name("command:node/p:go:now"),
    ] {
        route(&gesture, |plugin, id| commands.push(format!("{plugin} {id}")), |_| panic!("unexpected media"));
    }
    assert_eq!(commands, ["rust/p run", "node/p go:now"]);
}

#[tokio::test]
async fn limits_and_muting_use_the_actual_starting_level() {
    let output = Arc::new(Output::default());
    let services = output.services();
    for (level, muted, gesture, expected) in [
        (0.98, false, Gesture::VolumeUp, Some(1.0)),
        (0.02, false, Gesture::VolumeDown, Some(0.0)),
        (1.0, false, Gesture::VolumeUp, None),
        (0.0, false, Gesture::VolumeDown, None),
        (0.50, true, Gesture::VolumeUp, Some(0.55)),
        (0.55, true, Gesture::VolumeDown, Some(0.50)),
        (1.0, true, Gesture::VolumeUp, Some(1.0)),
    ] {
        *output.volume.lock().unwrap() = Some(Volume::new(level, muted, false));
        services.execute(action(&gesture)).await.unwrap();
        let mut calls = vec![Read];
        calls.extend(expected.map(|target| write(level, target)));
        assert_eq!(output.take(), calls);
    }
}

#[tokio::test]
async fn turns_wait_for_the_previous_write_and_keep_media_keys_in_order() {
    let output = Arc::new(Output::default());
    *output.volume.lock().unwrap() = Some(Volume::new(0.5, false, false));
    let (release, hold) = oneshot::channel();
    *output.hold.lock().unwrap() = Some(hold);
    let services = output.services();
    let bindings = BarGestures {
        wheel_up: Gesture::VolumeUp,
        wheel_down: Gesture::VolumeDown,
        ..BarGestures::default()
    };
    let (send, receive) = mpsc::channel(CAPACITY);
    let mut wheel = WheelGesture::default();
    for (delta, time) in [(-20.0, 0.0), (-20.0, 10.0), (-20.0, WHEEL_GAP_MS)] {
        if let Some(gesture) = wheel.turned(delta, &bindings, time) {
            send.try_send(action(gesture)).unwrap();
        }
    }
    for gesture in [Gesture::PlayPause, Gesture::PreviousTrack, Gesture::NextTrack] {
        send.try_send(action(&gesture)).unwrap();
    }
    let down = wheel.turned(20.0, &bindings, 2.0 * WHEEL_GAP_MS).unwrap();
    send.try_send(action(down)).unwrap();
    drop(send);
    let mut work = std::pin::pin!(services.process(receive));
    assert!(futures::poll!(&mut work).is_pending());
    assert_eq!(output.take(), [Read, write(0.5, 0.55)]);
    release.send(()).unwrap();
    work.await;
    assert_eq!(output.take(), [
        Read, write(0.55, 0.60),
        Call::Press(Key::PlayPause), Call::Press(Key::Previous), Call::Press(Key::Next),
        Read, write(0.60, 0.55),
    ]);
}

#[tokio::test]
async fn a_failed_write_is_not_retried_or_used_as_the_next_start() {
    let output = Arc::new(Output::default());
    *output.volume.lock().unwrap() = Some(Volume::new(0.55, false, false));
    let (release, hold) = oneshot::channel();
    *output.hold.lock().unwrap() = Some(hold);
    drop(release);
    let (send, receive) = mpsc::channel(CAPACITY);
    send.try_send(action(&Gesture::VolumeUp)).unwrap();
    send.try_send(action(&Gesture::VolumeDown)).unwrap();
    drop(send);
    output.services().process(receive).await;
    assert_eq!(output.take(), [Read, write(0.55, 0.60), Read, write(0.55, 0.50)]);
}

#[tokio::test]
async fn unavailable_or_bad_readings_never_write_and_missing_services_never_fall_back() {
    let output = Arc::new(Output::default());
    let services = output.services();
    for volume in [None, Some(Volume::UNAVAILABLE), Some(Volume::new(f32::NAN, false, false))] {
        *output.volume.lock().unwrap() = volume;
        assert!(services.execute(action(&Gesture::VolumeUp)).await.is_err());
        assert_eq!(output.take(), [Read]);
    }
    let missing = Services { audio: None, media: None };
    for gesture in [Gesture::VolumeDown, Gesture::NextTrack] {
        let error = missing.execute(action(&gesture)).await.unwrap_err();
        assert!(error.is(Failure::NOT_READY));
    }
}

#[tokio::test]
async fn a_missing_player_returns_the_key_error_without_retrying() {
    let output = Arc::new(Output { no_player: true, ..Output::default() });
    let error = output.services().execute(action(&Gesture::PlayPause)).await.unwrap_err();
    assert!(error.is(Failure::UNSUPPORTED));
    assert_eq!(error.message, "no current player");
    assert_eq!(output.take(), [Call::Press(Key::PlayPause)]);
}
