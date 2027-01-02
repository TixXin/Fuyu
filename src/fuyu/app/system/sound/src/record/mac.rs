use std::{
    ffi::{c_char, c_void},
    panic::AssertUnwindSafe,
    ptr::NonNull,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, RecvTimeoutError, SyncSender},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use app_system_base::{Error, Result, subscription::Subscription};
use block2::RcBlock;
use fuyu_system_sound::record::{PERMISSION, StopReason};
use objc2::{
    exception::catch,
    msg_send,
    rc::{Allocated, Retained, autoreleasepool},
    runtime::{AnyClass, AnyObject, Bool},
};
use objc2_core_audio::{
    AudioObjectGetPropertyData, AudioObjectGetPropertyDataSize, AudioObjectHasProperty,
    AudioObjectID, AudioObjectPropertyAddress, kAudioDevicePropertyStreams,
    kAudioObjectPropertyElementMain, kAudioObjectPropertyScopeGlobal,
    kAudioObjectPropertyScopeInput, kAudioObjectSystemObject,
};
use objc2_foundation::NSString;

use super::{Backend, CaptureEvent, SampleSink, SleepDetector};

#[link(name = "AVFAudio", kind = "framework")]
unsafe extern "C" {
    static AVAudioEngineConfigurationChangeNotification: *const AnyObject;
}

#[link(name = "CoreAudio", kind = "framework")]
unsafe extern "C" {
    fn AudioObjectAddPropertyListenerBlock(
        object: AudioObjectID,
        address: NonNull<AudioObjectPropertyAddress>,
        dispatch_queue: *mut c_void,
        listener: *const c_void,
    ) -> i32;
    fn AudioObjectRemovePropertyListenerBlock(
        object: AudioObjectID,
        address: NonNull<AudioObjectPropertyAddress>,
        dispatch_queue: *mut c_void,
        listener: *const c_void,
    ) -> i32;
}

unsafe extern "C" {
    fn dispatch_queue_create(label: *const c_char, attr: *const c_void) -> *mut c_void;
    fn dispatch_release(object: *mut c_void);
}

const QUEUE_LABEL: &std::ffi::CStr = c"com.tixxin.fuyu.mic-record";
const DEFAULT_INPUT_SELECTOR: u32 = u32::from_be_bytes(*b"dIn ");
const PERM_UNDETERMINED: isize = 0x756E_6474;
const PERM_DENIED: isize = 0x6465_6E79;
const PERM_GRANTED: isize = 0x6772_6E74;
const TAP_FRAMES: u32 = 4096;
const TAP_CAPACITY: usize = 64;
const ASK_TIMEOUT: Duration = Duration::from_secs(120);
const POLL: Duration = Duration::from_millis(40);
const RECOVER_WINDOW: Duration = Duration::from_millis(1_500);
const RECOVER_STEP: Duration = Duration::from_millis(150);

const DEFAULT_INPUT_ADDRESS: AudioObjectPropertyAddress = AudioObjectPropertyAddress {
    mSelector: DEFAULT_INPUT_SELECTOR,
    mScope: kAudioObjectPropertyScopeGlobal,
    mElement: kAudioObjectPropertyElementMain,
};

struct TapChunk {
    rate: f64,
    samples: Vec<f32>,
}

fn system_object() -> AudioObjectID {
    kAudioObjectSystemObject as AudioObjectID
}

fn default_input_device() -> Option<AudioObjectID> {
    let mut id: AudioObjectID = 0;
    let mut size = size_of::<AudioObjectID>() as u32;
    let mut address = DEFAULT_INPUT_ADDRESS;
    let status = unsafe {
        AudioObjectGetPropertyData(
            system_object(),
            NonNull::from(&mut address),
            0,
            std::ptr::null(),
            NonNull::from(&mut size),
            NonNull::from(&mut id).cast::<c_void>(),
        )
    };
    if status != 0 || id == 0 {
        return None;
    }
    let mut streams = AudioObjectPropertyAddress {
        mSelector: kAudioDevicePropertyStreams,
        mScope: kAudioObjectPropertyScopeInput,
        mElement: kAudioObjectPropertyElementMain,
    };
    let mut stream_size = 0u32;
    let ok = unsafe {
        AudioObjectGetPropertyDataSize(
            id,
            NonNull::from(&mut streams),
            0,
            std::ptr::null(),
            NonNull::from(&mut stream_size),
        )
    };
    (ok == 0 && stream_size > 0).then_some(id)
}

fn says_why_it_records() -> bool {
    let Some(bundle) = AnyClass::get(c"NSBundle") else {
        return false;
    };
    let main: Option<Retained<AnyObject>> = unsafe { msg_send![bundle, mainBundle] };
    let key = NSString::from_str("NSMicrophoneUsageDescription");
    main.is_some_and(|main| {
        let words: Option<Retained<AnyObject>> =
            unsafe { msg_send![&*main, objectForInfoDictionaryKey: &*key] };
        words.is_some()
    })
}

fn ensure_permission() -> Result<()> {
    autoreleasepool(|_| {
        let Some(cls) = AnyClass::get(c"AVAudioApplication") else {
            return Err(Error::unsupported("AVAudioEngine is unavailable"));
        };
        let app: Option<Retained<AnyObject>> = unsafe { msg_send![cls, sharedInstance] };
        let Some(app) = app else {
            return Err(Error::unsupported("AVAudioEngine is unavailable"));
        };
        let permission: isize = unsafe { msg_send![&*app, recordPermission] };
        if permission == PERM_GRANTED {
            return Ok(());
        }
        if permission == PERM_DENIED {
            return Err(Error::os_permission(
                PERMISSION,
                "microphone permission was denied",
            ));
        }
        if permission != PERM_UNDETERMINED {
            return Err(Error::os_permission(
                PERMISSION,
                "microphone permission is unavailable",
            ));
        }
        if default_input_device().is_none() {
            return Err(Error::not_found("no microphone is available"));
        }
        if !says_why_it_records() {
            return Err(Error::unsupported(
                "this build of Fuyu cannot ask for the microphone",
            ));
        }
        let (tx, rx) = mpsc::sync_channel(1);
        let answer = RcBlock::new(move |granted: Bool| {
            let _ = tx.try_send(granted.as_bool());
        });
        let _: () = unsafe {
            msg_send![cls, requestRecordPermissionWithCompletionHandler: &*answer]
        };
        match rx.recv_timeout(ASK_TIMEOUT) {
            Ok(true) => Ok(()),
            _ => Err(Error::os_permission(
                PERMISSION,
                "microphone permission was denied",
            )),
        }
    })
}

fn read_pcm_mono(buffer: *mut AnyObject) -> Option<TapChunk> {
    if buffer.is_null() {
        return None;
    }
    let buffer = unsafe { &*buffer };
    let frames: u32 = unsafe { msg_send![buffer, frameLength] };
    let frames = usize::try_from(frames).ok()?;
    if frames == 0 {
        return None;
    }
    let format: Option<Retained<AnyObject>> = unsafe { msg_send![buffer, format] };
    let format = format?;
    let rate: f64 = unsafe { msg_send![&*format, sampleRate] };
    let channels: u32 = unsafe { msg_send![&*format, channelCount] };
    let channels = usize::try_from(channels).ok()?;
    if !(rate.is_finite() && rate >= 1.0) || channels == 0 {
        return None;
    }
    let interleaved: bool = unsafe { msg_send![&*format, isInterleaved] };
    let stride: usize = unsafe { msg_send![buffer, stride] };
    let data: *const *const f32 = unsafe { msg_send![buffer, floatChannelData] };
    if data.is_null() {
        return None;
    }
    let mut mono = Vec::with_capacity(frames);
    if !interleaved {
        let step = stride.max(1);
        let plane_len = frames.checked_mul(step)?;
        let mut planes = Vec::with_capacity(channels);
        for channel in 0..channels {
            let plane = unsafe { *data.add(channel) };
            if !plane.is_null() {
                planes.push(unsafe { std::slice::from_raw_parts(plane, plane_len) });
            }
        }
        if planes.is_empty() {
            return None;
        }
        if planes.len() == 1 && step == 1 {
            mono.extend_from_slice(planes[0]);
        } else {
            let scale = 1.0 / planes.len() as f32;
            for frame in 0..frames {
                let offset = frame * step;
                let sum: f32 = planes.iter().map(|plane| plane[offset]).sum();
                mono.push(sum * scale);
            }
        }
    } else {
        if stride != 0 && stride < channels {
            return None;
        }
        let step = stride.max(channels);
        let total = frames.checked_mul(step)?;
        let base = unsafe { *data };
        if base.is_null() {
            return None;
        }
        let slice = unsafe { std::slice::from_raw_parts(base, total) };
        let scale = 1.0 / channels as f32;
        for frame in slice.chunks_exact(step) {
            let sum: f32 = frame[..channels].iter().copied().sum();
            mono.push(sum * scale);
        }
    }
    Some(TapChunk { rate, samples: mono })
}

struct ConfigObserver {
    center: Retained<AnyObject>,
    observer: Retained<AnyObject>,
}

impl Drop for ConfigObserver {
    fn drop(&mut self) {
        autoreleasepool(|_| unsafe {
            let _: () = msg_send![&*self.center, removeObserver: &*self.observer];
        });
    }
}

fn observe_config_change(engine: &AnyObject, changed: Arc<AtomicBool>) -> Option<ConfigObserver> {
    let center_cls = AnyClass::get(c"NSNotificationCenter")?;
    let center: Option<Retained<AnyObject>> = unsafe { msg_send![center_cls, defaultCenter] };
    let center = center?;
    let fallback = NSString::from_str("AVAudioEngineConfigurationChangeNotification");
    let raw_name = unsafe { AVAudioEngineConfigurationChangeNotification };
    let name = if raw_name.is_null() {
        (&*fallback as *const NSString).cast::<AnyObject>()
    } else {
        raw_name
    };
    let handler = RcBlock::new(move |_note: *mut AnyObject| {
        changed.store(true, Ordering::SeqCst);
    });
    let observer: Option<Retained<AnyObject>> = unsafe {
        msg_send![
            &*center,
            addObserverForName: name,
            object: engine,
            queue: std::ptr::null::<AnyObject>(),
            usingBlock: &*handler
        ]
    };
    Some(ConfigObserver {
        center,
        observer: observer?,
    })
}

type CoreAudioBlock = RcBlock<dyn Fn(u32, *const c_void)>;

struct DefaultInputObserver {
    queue: *mut c_void,
    block: CoreAudioBlock,
    installed: bool,
}

impl DefaultInputObserver {
    fn new(changed: Arc<AtomicBool>) -> Self {
        let block: CoreAudioBlock = RcBlock::new(move |_count: u32, _raw: *const c_void| {
            changed.store(true, Ordering::SeqCst);
        });
        let queue = unsafe { dispatch_queue_create(QUEUE_LABEL.as_ptr(), std::ptr::null()) };
        let mut address = DEFAULT_INPUT_ADDRESS;
        let installed = !queue.is_null()
            && unsafe { AudioObjectHasProperty(system_object(), NonNull::from(&mut address)) }
            && unsafe {
                AudioObjectAddPropertyListenerBlock(
                    system_object(),
                    NonNull::from(&mut address),
                    queue,
                    RcBlock::as_ptr(&block).cast(),
                )
            } == 0;
        Self {
            queue,
            block,
            installed,
        }
    }
}

impl Drop for DefaultInputObserver {
    fn drop(&mut self) {
        if self.installed {
            let mut address = DEFAULT_INPUT_ADDRESS;
            unsafe {
                AudioObjectRemovePropertyListenerBlock(
                    system_object(),
                    NonNull::from(&mut address),
                    self.queue,
                    RcBlock::as_ptr(&self.block).cast(),
                );
            }
        }
        if !self.queue.is_null() {
            unsafe {
                dispatch_release(self.queue);
            }
        }
    }
}

struct EngineSession {
    engine: Retained<AnyObject>,
    input: Retained<AnyObject>,
    _observer: Option<ConfigObserver>,
}

impl EngineSession {
    fn open(tx: &SyncSender<TapChunk>, changed: Arc<AtomicBool>) -> Result<Self> {
        if default_input_device().is_none() {
            return Err(Error::not_found("no microphone is available"));
        }
        autoreleasepool(|_| match catch(AssertUnwindSafe(|| Self::open_unguarded(tx, changed))) {
            Ok(result) => result,
            Err(exception) => Err(Error::failed(exception.map_or_else(
                || "AVAudioEngine failed".to_owned(),
                |value| value.to_string(),
            ))),
        })
    }

    fn open_unguarded(tx: &SyncSender<TapChunk>, changed: Arc<AtomicBool>) -> Result<Self> {
        let Some(engine_cls) = AnyClass::get(c"AVAudioEngine") else {
            return Err(Error::unsupported("AVAudioEngine is unavailable"));
        };
        let engine: Option<Retained<AnyObject>> = unsafe {
            let empty: Allocated<AnyObject> = msg_send![engine_cls, alloc];
            msg_send![empty, init]
        };
        let engine = engine.ok_or_else(|| Error::failed("cannot create AVAudioEngine"))?;
        let input: Option<Retained<AnyObject>> = unsafe { msg_send![&*engine, inputNode] };
        let input = input.ok_or_else(|| Error::not_found("no microphone is available"))?;
        let format: Option<Retained<AnyObject>> =
            unsafe { msg_send![&*input, outputFormatForBus: 0usize] };
        let format = format.ok_or_else(|| Error::not_found("no microphone is available"))?;
        let rate: f64 = unsafe { msg_send![&*format, sampleRate] };
        let channels: u32 = unsafe { msg_send![&*format, channelCount] };
        if !(rate.is_finite() && rate >= 1.0) || channels == 0 {
            return Err(Error::not_found("no microphone is available"));
        }
        let observer = observe_config_change(&engine, changed);
        let session = Self {
            engine,
            input,
            _observer: observer,
        };
        let sender = tx.clone();
        let tap = RcBlock::new(move |buffer: *mut AnyObject, _when: *mut AnyObject| {
            autoreleasepool(|_| {
                if let Some(chunk) = read_pcm_mono(buffer) {
                    let _ = sender.try_send(chunk);
                }
            });
        });
        let _: () = unsafe {
            msg_send![
                &*session.input,
                installTapOnBus: 0usize,
                bufferSize: TAP_FRAMES,
                format: &*format,
                block: &*tap
            ]
        };
        let mut err: *mut AnyObject = std::ptr::null_mut();
        let started: bool =
            unsafe { msg_send![&*session.engine, startAndReturnError: &raw mut err] };
        if !started {
            let message = if !err.is_null() {
                let err_ref = unsafe { &*err };
                let desc: Option<Retained<NSString>> =
                    unsafe { msg_send![err_ref, localizedDescription] };
                desc.map_or_else(
                    || "cannot start AVAudioEngine".to_owned(),
                    |text| text.to_string(),
                )
            } else {
                "cannot start AVAudioEngine".to_owned()
            };
            return Err(Error::failed(message));
        }
        Ok(session)
    }

    fn is_running(&self) -> bool {
        autoreleasepool(|_| unsafe { msg_send![&*self.engine, isRunning] })
    }
}

impl Drop for EngineSession {
    fn drop(&mut self) {
        autoreleasepool(|_| {
            let _ = catch(AssertUnwindSafe(|| unsafe {
                let _: () = msg_send![&*self.engine, stop];
            }));
            let _ = catch(AssertUnwindSafe(|| unsafe {
                let _: () = msg_send![&*self.input, removeTapOnBus: 0usize];
            }));
        });
    }
}

fn reopen(
    tx: &SyncSender<TapChunk>,
    changed: &Arc<AtomicBool>,
    stop: &AtomicBool,
    sleep: &SleepDetector,
) -> Option<EngineSession> {
    let deadline = Instant::now() + RECOVER_WINDOW;
    while !stop.load(Ordering::Acquire) {
        if sleep.slept() {
            return None;
        }
        changed.store(false, Ordering::SeqCst);
        if let Ok(session) = EngineSession::open(tx, Arc::clone(changed)) {
            return Some(session);
        }
        if Instant::now() >= deadline {
            return None;
        }
        thread::sleep(RECOVER_STEP);
    }
    None
}

fn capture_loop(
    mut sink: SampleSink,
    stop: Arc<AtomicBool>,
    ready: mpsc::Sender<Result<()>>,
) {
    let changed = Arc::new(AtomicBool::new(false));
    let _input_observer = DefaultInputObserver::new(Arc::clone(&changed));
    let (tx, rx) = mpsc::sync_channel::<TapChunk>(TAP_CAPACITY);
    let mut session = match EngineSession::open(&tx, Arc::clone(&changed)) {
        Ok(session) => session,
        Err(error) => {
            let _ = ready.send(Err(error));
            return;
        }
    };
    let sleep = SleepDetector::now();
    let _ = ready.send(Ok(()));

    while !stop.load(Ordering::Acquire) {
        if sleep.slept() {
            let _ = sink(CaptureEvent::Ended {
                reason: StopReason::Sleep,
                error: None,
            });
            break;
        }
        match rx.recv_timeout(POLL) {
            Ok(chunk) => {
                if !sink(CaptureEvent::Samples {
                    rate: chunk.rate,
                    channels: 1,
                    samples: chunk.samples,
                }) {
                    break;
                }
                while let Ok(more) = rx.try_recv() {
                    if !sink(CaptureEvent::Samples {
                        rate: more.rate,
                        channels: 1,
                        samples: more.samples,
                    }) {
                        return;
                    }
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        if stop.load(Ordering::Acquire) {
            break;
        }
        if changed.swap(false, Ordering::SeqCst) || !session.is_running() {
            drop(session);
            if stop.load(Ordering::Acquire) {
                break;
            }
            if sleep.slept() {
                let _ = sink(CaptureEvent::Ended {
                    reason: StopReason::Sleep,
                    error: None,
                });
                break;
            }
            match reopen(&tx, &changed, &stop, &sleep) {
                Some(next) => {
                    session = next;
                }
                None => {
                    if !stop.load(Ordering::Acquire) {
                        let reason = if sleep.slept() {
                            StopReason::Sleep
                        } else {
                            StopReason::DeviceLost
                        };
                        let _ = sink(CaptureEvent::Ended {
                            reason,
                            error: None,
                        });
                    }
                    return;
                }
            }
        }
    }
}

pub struct System;

fn stopper(stop: Arc<AtomicBool>, thread: JoinHandle<()>) -> Subscription {
    Subscription::new(move || {
        stop.store(true, Ordering::SeqCst);
        if thread.thread().id() != thread::current().id() {
            let _ = thread.join();
        }
    })
}

impl Backend for System {
    fn open(&self, sink: SampleSink) -> Result<Subscription> {
        ensure_permission()?;
        let stop = Arc::new(AtomicBool::new(false));
        let (ready, started) = mpsc::channel();
        let thread = thread::Builder::new()
            .name("fuyu-mic-record".into())
            .spawn({
                let stop = Arc::clone(&stop);
                move || capture_loop(sink, stop, ready)
            })
            .map_err(|error| Error::failed(error.to_string()))?;
        match started.recv() {
            Ok(Ok(())) => Ok(stopper(stop, thread)),
            Ok(Err(error)) => {
                stop.store(true, Ordering::SeqCst);
                let _ = thread.join();
                Err(error)
            }
            Err(_) => {
                let _ = thread.join();
                Err(Error::failed("microphone capture thread stopped"))
            }
        }
    }
}
