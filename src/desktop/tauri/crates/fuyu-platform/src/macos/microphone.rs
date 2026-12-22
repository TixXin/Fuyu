use std::{
    panic::AssertUnwindSafe,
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
    exception::catch,
    rc::Retained,
    runtime::{AnyClass, AnyObject, Bool},
};
use objc2_avf_audio::{
    AVAudioApplication, AVAudioApplicationRecordPermission, AVAudioEngine,
    AVAudioEngineConfigurationChangeNotification, AVAudioInputNode, AVAudioPCMBuffer, AVAudioTime,
};

use crate::{
    elapsed::SystemClock,
    microphone_recovery::{keep_listening, Flow, Source},
    sample_rate::RateMatcher,
};

use super::audio_devices::{default_input_uid, has_input};

const TAP_FRAMES: u32 = 4096;
const ASK_TIMEOUT: Duration = Duration::from_secs(120);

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

type Sink<F> = Arc<Mutex<Option<F>>>;

struct Listening {
    engine: Retained<AVAudioEngine>,
    input: Retained<AVAudioInputNode>,
    changed: Arc<AtomicBool>,
    heard: Arc<AtomicBool>,
    _observer: Option<ConfigObserver>,
}

impl Listening {
    fn open<F>(sink: &Sink<F>, wanted_rate: Option<f64>) -> Result<(Self, f64), String>
    where
        F: FnMut(&[f32]) + Send + 'static,
    {
        match catch(AssertUnwindSafe(|| Self::open_unguarded(sink, wanted_rate))) {
            Ok(opened) => opened,
            Err(exception) => Err(exception.map_or_else(|| "The audio engine failed.".to_string(), |exception| exception.to_string())),
        }
    }

    fn open_unguarded<F>(sink: &Sink<F>, wanted_rate: Option<f64>) -> Result<(Self, f64), String>
    where
        F: FnMut(&[f32]) + Send + 'static,
    {
        let engine = unsafe { AVAudioEngine::new() };
        let input = unsafe { engine.inputNode() };
        let format = unsafe { input.outputFormatForBus(0) };
        let rate = unsafe { format.sampleRate() };
        if !(rate.is_finite() && rate >= 1.0) || unsafe { format.channelCount() } == 0 {
            return Err("No microphone is available.".to_string());
        }
        let wanted_rate = wanted_rate.unwrap_or_else(|| rate.round());
        let changed = Arc::new(AtomicBool::new(false));
        let heard = Arc::new(AtomicBool::new(false));
        let observer = observe_config_change(&engine, Arc::clone(&changed));
        let listening = Self { engine, input, changed, heard: Arc::clone(&heard), _observer: observer };
        let sink = Arc::clone(sink);
        let matcher = Mutex::new(RateMatcher::new(rate.round(), wanted_rate));
        let tap = RcBlock::new(move |buffer: NonNull<AVAudioPCMBuffer>, _when: NonNull<AVAudioTime>| {
            let Some(samples) = first_channel(buffer) else { return };
            heard.store(true, Ordering::SeqCst);
            let samples = matcher.lock().unwrap_or_else(PoisonError::into_inner).push(&samples);
            if let Some(on_samples) = sink.lock().unwrap_or_else(PoisonError::into_inner).as_mut() {
                on_samples(&samples);
            }
        });
        unsafe { listening.input.installTapOnBus_bufferSize_format_block(0, TAP_FRAMES, Some(&format), RcBlock::as_ptr(&tap)) };
        unsafe { listening.engine.startAndReturnError() }.map_err(|error| error.localizedDescription().to_string())?;
        Ok((listening, wanted_rate))
    }
}

impl Drop for Listening {
    fn drop(&mut self) {
        attempt_each([&|| unsafe { self.engine.stop() }, &|| unsafe { self.input.removeTapOnBus(0) }]);
    }
}

fn attempt_each(steps: [&dyn Fn(); 2]) {
    for step in steps {
        let _ = catch(AssertUnwindSafe(step));
    }
}

struct MacSource<F> {
    listening: Option<Listening>,
    device: Option<String>,
    rate: f64,
    sink: Sink<F>,
}

impl<F> Source for MacSource<F>
where
    F: FnMut(&[f32]) + Send + 'static,
{
    fn flow(&self) -> Flow {
        match &self.listening {
            Some(listening) if !listening.changed.load(Ordering::SeqCst) && unsafe { listening.engine.isRunning() } => {
                if listening.heard.load(Ordering::SeqCst) {
                    Flow::Hearing
                } else {
                    Flow::Silent
                }
            }
            _ => Flow::Stopped,
        }
    }

    fn device_present(&self) -> bool {
        self.device.as_deref().is_none_or(has_input)
    }

    fn restart(&mut self) {
        self.listening = None;
        self.listening = Listening::open(&self.sink, Some(self.rate)).ok().map(|(listening, _)| listening);
    }
}

fn run<F>(on_samples: F, stop: &AtomicBool, ready: &mpsc::Sender<Result<u32, MicrophoneError>>)
where
    F: FnMut(&[f32]) + Send + 'static,
{
    let device = default_input_uid();
    let sink = Arc::new(Mutex::new(Some(on_samples)));
    match Listening::open(&sink, None) {
        Ok((listening, rate)) => {
            let _ = ready.send(Ok(rate as u32));
            let mut source = MacSource { listening: Some(listening), device, rate, sink: Arc::clone(&sink) };
            keep_listening(stop, &mut source, &SystemClock);
        }
        Err(error) => {
            let _ = ready.send(Err(MicrophoneError::Failed(error)));
        }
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
    use std::sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    };

    use objc2::{
        rc::Retained,
        runtime::{AnyClass, AnyObject},
    };
    use objc2_avf_audio::{AVAudioEngine, AVAudioEngineConfigurationChangeNotification};

    use super::{attempt_each, observe_config_change};

    fn post_config_change(engine: &AVAudioEngine) {
        let cls = AnyClass::get(c"NSNotificationCenter").unwrap();
        let center: Option<Retained<AnyObject>> = unsafe { objc2::msg_send![cls, defaultCenter] };
        let center = center.unwrap();
        let name = unsafe { AVAudioEngineConfigurationChangeNotification };
        let _: () = unsafe { objc2::msg_send![&*center, postNotificationName: name, object: engine] };
    }

    #[test]
    fn a_step_that_throws_does_not_keep_the_next_one_from_running() {
        let ran = AtomicBool::new(false);
        let throws = || {
            let class = AnyClass::get(c"NSArray").unwrap();
            let empty: Option<Retained<AnyObject>> = unsafe { objc2::msg_send![class, array] };
            let _: *mut AnyObject = unsafe { objc2::msg_send![&*empty.unwrap(), objectAtIndex: 0usize] };
            unreachable!("an empty array has no first object");
        };
        attempt_each([&throws, &|| ran.store(true, Ordering::SeqCst)]);
        assert!(ran.load(Ordering::SeqCst));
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
}
