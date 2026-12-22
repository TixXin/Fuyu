use std::{
    ptr::NonNull,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, Mutex, PoisonError,
    },
    thread::JoinHandle,
    time::Duration,
};

use block2::RcBlock;
use objc2::{
    rc::Retained,
    runtime::{AnyClass, AnyObject, Bool},
};
use objc2_avf_audio::{
    AVAudioApplication, AVAudioApplicationRecordPermission, AVAudioEngine,
    AVAudioEngineConfigurationChangeNotification, AVAudioPCMBuffer, AVAudioTime,
};

const TAP_FRAMES: u32 = 4096;
const ASK_TIMEOUT: Duration = Duration::from_secs(120);
const STOP_POLL: Duration = Duration::from_millis(40);

pub enum MicrophoneError {
    Denied,
    Failed(String),
}

fn ensure_permission() -> Result<(), MicrophoneError> {
    let application = unsafe { AVAudioApplication::sharedInstance() };
    let permission = unsafe { application.recordPermission() };
    if permission == AVAudioApplicationRecordPermission::Granted {
        return Ok(());
    }
    if permission == AVAudioApplicationRecordPermission::Denied {
        return Err(MicrophoneError::Denied);
    }
    let (sender, receiver) = mpsc::channel();
    let answer = RcBlock::new(move |granted: Bool| {
        let _ = sender.send(granted.as_bool());
    });
    unsafe { AVAudioApplication::requestRecordPermissionWithCompletionHandler(&answer) };
    match receiver.recv_timeout(ASK_TIMEOUT) {
        Ok(true) => Ok(()),
        _ => Err(MicrophoneError::Denied),
    }
}

pub struct Microphone {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

fn first_channel(buffer: NonNull<AVAudioPCMBuffer>) -> Option<Vec<f32>> {
    let buffer = unsafe { buffer.as_ref() };
    let frames = usize::try_from(unsafe { buffer.frameLength() }).ok()?;
    let channels = unsafe { buffer.floatChannelData() };
    if channels.is_null() || frames == 0 {
        return None;
    }
    let first = unsafe { *channels };
    Some(unsafe { std::slice::from_raw_parts(first.as_ptr(), frames) }.to_vec())
}

fn run<F>(on_samples: F, stop: &AtomicBool, ready: &mpsc::Sender<Result<u32, MicrophoneError>>)
where
    F: FnMut(&[f32]) + Send + 'static,
{
    let engine = unsafe { AVAudioEngine::new() };
    let input = unsafe { engine.inputNode() };
    let format = unsafe { input.outputFormatForBus(0) };
    let rate = unsafe { format.sampleRate() };
    if !(rate.is_finite() && rate >= 1.0) || unsafe { format.channelCount() } == 0 {
        let _ = ready.send(Err(MicrophoneError::Failed("No microphone is available.".to_string())));
        return;
    }
    let sink = Arc::new(Mutex::new(Some(on_samples)));
    let tap_sink = Arc::clone(&sink);
    let tap = RcBlock::new(move |buffer: NonNull<AVAudioPCMBuffer>, _when: NonNull<AVAudioTime>| {
        if let (Some(samples), Ok(mut sink)) = (first_channel(buffer), tap_sink.lock()) {
            if let Some(on_samples) = sink.as_mut() {
                on_samples(&samples);
            }
        }
    });
    unsafe { input.installTapOnBus_bufferSize_format_block(0, TAP_FRAMES, Some(&format), RcBlock::as_ptr(&tap)) };
    let changed = Arc::new(AtomicBool::new(false));
    let _observer = observe_config_change(&engine, Arc::clone(&changed));
    if let Err(error) = unsafe { engine.startAndReturnError() } {
        unsafe { input.removeTapOnBus(0) };
        let _ = ready.send(Err(MicrophoneError::Failed(error.localizedDescription().to_string())));
        return;
    }
    let _ = ready.send(Ok(rate.round() as u32));
    wait_while_running(stop, &changed, || unsafe { engine.isRunning() });
    unsafe {
        input.removeTapOnBus(0);
        engine.stop();
    }
    let finished = sink.lock().unwrap_or_else(PoisonError::into_inner).take();
    drop(finished);
}

struct ConfigObserver {
    center: Retained<AnyObject>,
    observer: Retained<AnyObject>,
}

impl Drop for ConfigObserver {
    fn drop(&mut self) {
        unsafe {
            let _: () = objc2::msg_send![&*self.center, removeObserver: &*self.observer];
        }
    }
}

fn observe_config_change(engine: &AVAudioEngine, changed: Arc<AtomicBool>) -> Option<ConfigObserver> {
    let center_cls = AnyClass::get(c"NSNotificationCenter")?;
    let center: Option<Retained<AnyObject>> = unsafe { objc2::msg_send![center_cls, defaultCenter] };
    let center = center?;
    let name = unsafe { AVAudioEngineConfigurationChangeNotification };
    let handler = RcBlock::new(move |_note: *mut AnyObject| {
        changed.store(true, Ordering::SeqCst);
    });
    let observer: Option<Retained<AnyObject>> = unsafe {
        objc2::msg_send![
            &*center,
            addObserverForName: name,
            object: engine,
            queue: std::ptr::null::<AnyObject>(),
            usingBlock: &*handler
        ]
    };
    Some(ConfigObserver { center, observer: observer? })
}

fn wait_while_running(stop: &AtomicBool, changed: &AtomicBool, is_running: impl Fn() -> bool) {
    while !stop.load(Ordering::SeqCst) && !changed.load(Ordering::SeqCst) && is_running() {
        std::thread::sleep(STOP_POLL);
    }
}

impl Microphone {
    pub fn start<F>(on_samples: F) -> Result<(Self, u32), MicrophoneError>
    where
        F: FnMut(&[f32]) + Send + 'static,
    {
        ensure_permission()?;
        let stop = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&stop);
        let (ready, started) = mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("fuyu-voice-input-mic".into())
            .spawn(move || run(on_samples, &flag, &ready))
            .map_err(|error| MicrophoneError::Failed(error.to_string()))?;
        match started.recv() {
            Ok(Ok(rate)) => Ok((Self { stop, thread: Some(thread) }, rate)),
            Ok(Err(error)) => {
                let _ = thread.join();
                Err(error)
            }
            Err(_) => {
                let _ = thread.join();
                Err(MicrophoneError::Failed("The microphone thread stopped.".to_string()))
            }
        }
    }
}

impl Drop for Microphone {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{
        sync::{
            atomic::{AtomicBool, Ordering},
            Arc,
        },
        time::Duration,
    };

    use objc2::{
        rc::Retained,
        runtime::{AnyClass, AnyObject},
    };
    use objc2_avf_audio::{AVAudioEngine, AVAudioEngineConfigurationChangeNotification};

    use super::{observe_config_change, wait_while_running};

    fn post_config_change(engine: &AVAudioEngine) {
        let cls = AnyClass::get(c"NSNotificationCenter").unwrap();
        let center: Option<Retained<AnyObject>> = unsafe { objc2::msg_send![cls, defaultCenter] };
        let center = center.unwrap();
        let name = unsafe { AVAudioEngineConfigurationChangeNotification };
        let _: () = unsafe { objc2::msg_send![&*center, postNotificationName: name, object: engine] };
    }

    #[test]
    fn configuration_change_for_the_active_engine_marks_it_stopped() {
        let engine = unsafe { AVAudioEngine::new() };
        let other = unsafe { AVAudioEngine::new() };
        let changed = Arc::new(AtomicBool::new(false));
        let observer = observe_config_change(&engine, Arc::clone(&changed));
        post_config_change(&other);
        assert!(!changed.load(Ordering::SeqCst));
        post_config_change(&engine);
        assert!(changed.load(Ordering::SeqCst));
        drop(observer);
        changed.store(false, Ordering::SeqCst);
        post_config_change(&engine);
        assert!(!changed.load(Ordering::SeqCst));
    }

    #[test]
    fn waiting_exits_when_the_engine_stops_or_reconfigures() {
        for by_config in [false, true] {
            let stop = Arc::new(AtomicBool::new(false));
            let changed = Arc::new(AtomicBool::new(false));
            let running = Arc::new(AtomicBool::new(true));
            let timed_out = Arc::new(AtomicBool::new(false));
            let stop_guard = Arc::clone(&stop);
            let changed_trigger = Arc::clone(&changed);
            let running_trigger = Arc::clone(&running);
            let timed_out_flag = Arc::clone(&timed_out);
            let driver = std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(30));
                if by_config {
                    changed_trigger.store(true, Ordering::SeqCst);
                } else {
                    running_trigger.store(false, Ordering::SeqCst);
                }
                std::thread::sleep(Duration::from_millis(200));
                if !stop_guard.load(Ordering::SeqCst) {
                    timed_out_flag.store(true, Ordering::SeqCst);
                    stop_guard.store(true, Ordering::SeqCst);
                }
            });
            wait_while_running(&stop, &changed, || running.load(Ordering::SeqCst));
            stop.store(true, Ordering::SeqCst);
            driver.join().unwrap();
            assert!(!timed_out.load(Ordering::SeqCst), "wait loop stuck (by_config={by_config})");
        }
    }
}
