mod filter;
pub(super) mod objc;
pub(super) mod writer;

use std::{
    ffi::c_void,
    path::PathBuf,
    ptr::null_mut,
    sync::{
        Arc, Mutex, OnceLock, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use app_system_base::{Error, Result};
use fuyu_system_capture::record::{PERMISSION, StopReason, Target};

use super::{
    Backend, EventSink, Finalized, OpenedSession, RecordEvent, SessionControl, SessionSpec,
    format::{
        LimitWatch, NANOS_PER_SECOND, START_FREE_BYTES, TICKS_PER_SECOND, Timeline, bitrate,
    },
};
use filter::{cf_i64, fetch_shareable_content, plan_region_filter, plan_window_filter};
use objc::{
    AssocSlot, CFArrayGetCount, CFArrayGetValueAtIndex, CFDictionaryGetTypeID, CFGetTypeID,
    CGPreflightScreenCaptureAccess, CGRect, CMSampleBufferGetImageBuffer,
    CMSampleBufferGetPresentationTimeStamp, CMSampleBufferGetSampleAttachmentsArray, CMTime,
    GcdQueue, Id, Obj, ObjcBool, Pool, Ref, class, class_addMethod, class_addProtocol, error_text,
    flag, free_disk_bytes, guarded, host_now_nanos, instances_respond, load_sck, msg_send_fn,
    objc_allocateClassPair, objc_getProtocol, objc_registerClassPair, once_one, responds, sel,
    send_id, super_dealloc, truthy,
};
use writer::{Appended, FragmentedWriter, VideoSpec, check_writer_support};

const SCK_WAIT: Duration = Duration::from_secs(4);
const PIXEL_FORMAT_BGRA: u32 = 0x4247_5241;
const QUEUE_DEPTH: isize = 6;
const AUDIO_RATE: isize = 48_000;
const AUDIO_CHANNELS: isize = 2;
const OUTPUT_SCREEN: isize = 0;
const OUTPUT_AUDIO: isize = 1;
const FRAME_COMPLETE: i64 = 0;

static STREAM_CTX_KEY: u8 = 0;

pub struct System;

struct StreamState {
    writer: Option<FragmentedWriter>,
    timeline: Timeline,
    watch: LimitWatch,
    path: PathBuf,
    ended_sent: bool,
    aborted: bool,
}

struct CallbackContext {
    state: Arc<Mutex<StreamState>>,
    sink: EventSink,
    frame_status_key: Ref,
}

impl CallbackContext {
    fn handle_sample(&self, sbuf: Ref, kind: isize) {
        if sbuf.is_null() {
            return;
        }
        let Some(stamp) = (unsafe { CMSampleBufferGetPresentationTimeStamp(sbuf) }).to_nanos()
        else {
            return;
        };
        let mut guard = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if guard.aborted || guard.ended_sent {
            return;
        }
        if kind == OUTPUT_SCREEN {
            if !is_complete_frame(sbuf, self.frame_status_key) {
                return;
            }
            let Some(offset) = guard.timeline.video(stamp) else {
                return;
            };
            let Some(writer) = guard.writer.as_mut() else {
                return;
            };
            if writer.append_video(sbuf, offset) == Appended::Failed {
                guard.ended_sent = true;
                drop(guard);
                (self.sink)(RecordEvent::Ended {
                    reason: StopReason::Failed,
                    error: Some("AVAssetWriter failed while encoding video frame".to_owned()),
                });
                return;
            }
        } else if kind == OUTPUT_AUDIO {
            let Some(offset) = guard.timeline.audio(stamp) else {
                return;
            };
            let Some(writer) = guard.writer.as_mut() else {
                return;
            };
            if writer.append_audio(sbuf, offset, stamp) == Appended::Failed {
                guard.ended_sent = true;
                drop(guard);
                (self.sink)(RecordEvent::Ended {
                    reason: StopReason::Failed,
                    error: Some("AVAssetWriter failed while encoding system audio".to_owned()),
                });
                return;
            }
        } else {
            return;
        }

        let elapsed_ms = guard.timeline.duration_ms(stamp);
        let written_bytes = guard.writer.as_ref().map_or(0, FragmentedWriter::bytes_written);
        let now_ticks = stamp / (NANOS_PER_SECOND / TICKS_PER_SECOND);
        let check_path = guard.path.clone();
        if let Some(reason) = guard.watch.check(
            now_ticks,
            elapsed_ms,
            || written_bytes,
            || None,
            || free_disk_bytes(&check_path),
        ) {
            guard.timeline.pause(stamp);
            guard.ended_sent = true;
            drop(guard);
            (self.sink)(RecordEvent::Ended {
                reason,
                error: None,
            });
            return;
        }
        drop(guard);
        (self.sink)(RecordEvent::Progress { elapsed_ms });
    }

    fn handle_stream_stopped(&self, error: Id) {
        let mut guard = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if guard.aborted || guard.ended_sent {
            return;
        }
        guard.timeline.pause(host_now_nanos());
        guard.ended_sent = true;
        let has_frames = guard.timeline.has_started();
        drop(guard);
        if has_frames {
            (self.sink)(RecordEvent::Ended {
                reason: StopReason::TargetLost,
                error: None,
            });
        } else {
            (self.sink)(RecordEvent::Ended {
                reason: StopReason::Failed,
                error: Some(error_text(error)),
            });
        }
    }
}

unsafe extern "C" fn on_stream_sample(
    this: Id,
    _cmd: Id,
    _stream: Id,
    sbuf: Ref,
    kind: isize,
) {
    let _pool = Pool::enter();
    if let Some(ctx) = unsafe { AssocSlot::<CallbackContext>::get(this, &raw const STREAM_CTX_KEY) }
    {
        ctx.handle_sample(sbuf, kind);
    }
}

unsafe extern "C" fn on_stream_stopped(this: Id, _cmd: Id, _stream: Id, error: Id) {
    let _pool = Pool::enter();
    if let Some(ctx) = unsafe { AssocSlot::<CallbackContext>::get(this, &raw const STREAM_CTX_KEY) }
    {
        ctx.handle_stream_stopped(error);
    }
}

unsafe extern "C" fn on_stream_dealloc(this: Id, _cmd: Id) {
    unsafe {
        AssocSlot::<CallbackContext>::release_in_dealloc(this, &raw const STREAM_CTX_KEY);
        super_dealloc(this);
    }
}

struct OutputClass(Id);
unsafe impl Send for OutputClass {}
unsafe impl Sync for OutputClass {}

fn stream_output_class() -> Option<Id> {
    static CLS: OnceLock<Option<OutputClass>> = OnceLock::new();
    CLS.get_or_init(|| {
        let base = class(c"NSObject")?;
        let cls = unsafe { objc_allocateClassPair(base, c"FuyuNextRecordStreamOut".as_ptr(), 0) };
        if cls.is_null() {
            return class(c"FuyuNextRecordStreamOut").map(OutputClass);
        }
        for name in [c"SCStreamOutput", c"SCStreamDelegate"] {
            let proto = unsafe { objc_getProtocol(name.as_ptr()) };
            if !proto.is_null() {
                let _ = unsafe { class_addProtocol(cls, proto) };
            }
        }
        let ok1 = truthy(unsafe {
            class_addMethod(
                cls,
                sel(c"stream:didOutputSampleBuffer:ofType:"),
                on_stream_sample as *const c_void,
                c"v@:@@q".as_ptr(),
            )
        });
        let ok2 = truthy(unsafe {
            class_addMethod(
                cls,
                sel(c"stream:didStopWithError:"),
                on_stream_stopped as *const c_void,
                c"v@:@@".as_ptr(),
            )
        });
        let ok3 = truthy(unsafe {
            class_addMethod(
                cls,
                sel(c"dealloc"),
                on_stream_dealloc as *const c_void,
                c"v@:".as_ptr(),
            )
        });
        if !ok1 || !ok2 || !ok3 {
            return None;
        }
        unsafe { objc_registerClassPair(cls) };
        Some(OutputClass(cls))
    })
    .as_ref()
    .map(|c| c.0)
}

fn is_complete_frame(sbuf: Ref, frame_status_key: Ref) -> bool {
    if unsafe { CMSampleBufferGetImageBuffer(sbuf) }.is_null() {
        return false;
    }
    if frame_status_key.is_null() {
        return true;
    }
    let attachments = unsafe { CMSampleBufferGetSampleAttachmentsArray(sbuf, 0) };
    if attachments.is_null() || unsafe { CFArrayGetCount(attachments) } <= 0 {
        return false;
    }
    let dict = unsafe { CFArrayGetValueAtIndex(attachments, 0) };
    if dict.is_null() || unsafe { CFGetTypeID(dict) != CFDictionaryGetTypeID() } {
        return false;
    }
    cf_i64(dict, frame_status_key) == Some(FRAME_COMPLETE)
}

fn ensure_sck_support(with_audio: bool) -> Result<Ref> {
    let Some(status_key) = load_sck() else {
        return Err(Error::unsupported(
            "ScreenCaptureKit is unavailable on this macOS",
        ));
    };
    check_writer_support()?;
    let Some(content) = class(c"SCShareableContent") else {
        return Err(Error::unsupported("SCShareableContent is unavailable"));
    };
    let Some(filter) = class(c"SCContentFilter") else {
        return Err(Error::unsupported("SCContentFilter is unavailable"));
    };
    let Some(config) = class(c"SCStreamConfiguration") else {
        return Err(Error::unsupported("SCStreamConfiguration is unavailable"));
    };
    let Some(stream) = class(c"SCStream") else {
        return Err(Error::unsupported("SCStream is unavailable"));
    };
    let base_ok = responds(
        content,
        c"getShareableContentExcludingDesktopWindows:onScreenWindowsOnly:completionHandler:",
    ) && instances_respond(
        filter,
        c"initWithDisplay:excludingApplications:exceptingWindows:",
    ) && instances_respond(filter, c"initWithDesktopIndependentWindow:")
        && instances_respond(config, c"setWidth:")
        && instances_respond(config, c"setHeight:")
        && instances_respond(config, c"setMinimumFrameInterval:")
        && instances_respond(config, c"setPixelFormat:")
        && instances_respond(stream, c"initWithFilter:configuration:delegate:")
        && instances_respond(stream, c"addStreamOutput:type:sampleHandlerQueue:error:")
        && instances_respond(stream, c"startCaptureWithCompletionHandler:")
        && instances_respond(stream, c"stopCaptureWithCompletionHandler:")
        && stream_output_class().is_some();
    if !base_ok {
        return Err(Error::unsupported(
            "required ScreenCaptureKit selectors are unavailable",
        ));
    }
    if with_audio {
        let audio_ok = instances_respond(config, c"setCapturesAudio:")
            && instances_respond(config, c"setSampleRate:")
            && instances_respond(config, c"setChannelCount:")
            && instances_respond(config, c"setExcludesCurrentProcessAudio:");
        if !audio_ok {
            return Err(Error::unsupported(
                "system audio capture is unavailable on this macOS version",
            ));
        }
    }
    Ok(status_key)
}

struct RunningStream {
    stream: Obj,
    output_obj: Obj,
    _queue: GcdQueue,
    slot: AssocSlot<CallbackContext>,
    with_audio: bool,
}

unsafe impl Send for RunningStream {}

impl RunningStream {
    fn stop_capture(&mut self) {
        self.slot.clear();
        if let Err(error) = guarded("cannot stop screen recording", || {
            self.stop_unguarded();
            Ok(())
        }) {
            log::warn!("{error}");
        }
    }

    fn stop_unguarded(&self) {
        if responds(self.stream.0, c"removeStreamOutput:type:error:") {
            let rem_out: unsafe extern "C-unwind" fn(Id, Id, Id, isize, *mut Id) -> ObjcBool =
                unsafe { msg_send_fn() };
            let mut kinds = vec![OUTPUT_SCREEN];
            if self.with_audio {
                kinds.push(OUTPUT_AUDIO);
            }
            for kind in kinds {
                let mut err: Id = null_mut();
                let _ = unsafe {
                    rem_out(
                        self.stream.0,
                        sel(c"removeStreamOutput:type:error:"),
                        self.output_obj.0,
                        kind,
                        &raw mut err,
                    )
                };
            }
        }
        let (block, rx) = once_one(|_: Id| ());
        let stop_fn: unsafe extern "C-unwind" fn(Id, Id, *const c_void) = unsafe { msg_send_fn() };
        unsafe {
            stop_fn(
                self.stream.0,
                sel(c"stopCaptureWithCompletionHandler:"),
                block2::RcBlock::as_ptr(&block).cast(),
            );
        }
        let _ = rx.recv_timeout(SCK_WAIT);
    }
}

impl Drop for RunningStream {
    fn drop(&mut self) {
        self.slot.clear();
    }
}

struct MacControl {
    state: Arc<Mutex<StreamState>>,
    running: Mutex<Option<RunningStream>>,
    closed: AtomicBool,
}

impl SessionControl for MacControl {
    fn set_paused(&self, paused: bool) -> Result<u64> {
        let mut guard = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let now = host_now_nanos();
        if paused {
            guard.timeline.pause(now);
        } else {
            guard.timeline.resume(now);
        }
        Ok(guard.timeline.duration_ms(now))
    }

    fn is_paused(&self) -> bool {
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .timeline
            .is_paused()
    }

    fn elapsed_ms(&self) -> u64 {
        let guard = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        guard.timeline.duration_ms(host_now_nanos())
    }

    fn finalize(&self) -> Result<Finalized> {
        self.closed.store(true, Ordering::SeqCst);
        {
            let mut guard = self.state.lock().unwrap_or_else(PoisonError::into_inner);
            let now = host_now_nanos();
            guard.timeline.pause(now);
            guard.ended_sent = true;
        }
        let mut running = self
            .running
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(stream) = &mut running {
            stream.stop_capture();
        }
        drop(running);

        let (writer, duration_nanos, duration_ms) = {
            let mut guard = self.state.lock().unwrap_or_else(PoisonError::into_inner);
            let now = host_now_nanos();
            let dur_ns = guard.timeline.duration_nanos(now);
            let dur_ms = guard.timeline.duration_ms(now);
            (guard.writer.take(), dur_ns, dur_ms)
        };
        let writer =
            writer.ok_or_else(|| Error::failed("MP4 writer was already finalized or closed"))?;
        writer.finish(duration_nanos)?;
        Ok(Finalized {
            duration_ms,
        })
    }

    fn abort(&self) {
        self.closed.store(true, Ordering::SeqCst);
        {
            let mut guard = self.state.lock().unwrap_or_else(PoisonError::into_inner);
            guard.aborted = true;
            guard.ended_sent = true;
        }
        let mut running = self
            .running
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(stream) = &mut running {
            stream.stop_capture();
        }
        drop(running);
        let writer = self
            .state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .writer
            .take();
        if let Some(mut writer) = writer {
            writer.cancel();
        }
    }
}

impl Drop for MacControl {
    fn drop(&mut self) {
        if !self.closed.load(Ordering::Acquire) {
            self.abort();
        }
    }
}

impl Backend for System {
    fn open(&self, spec: SessionSpec, sink: EventSink) -> Result<OpenedSession> {
        guarded("cannot start screen recording", || Self::open_unguarded(&spec, sink))
    }
}

impl System {
    fn open_unguarded(spec: &SessionSpec, sink: EventSink) -> Result<OpenedSession> {
        let _pool = Pool::enter();
        if !unsafe { CGPreflightScreenCaptureAccess() } {
            return Err(Error::os_permission(
                PERMISSION,
                "screen recording permission is not granted",
            ));
        }
        let frame_status_key = ensure_sck_support(spec.system_audio)?;
        if free_disk_bytes(&spec.path).is_some_and(|free| free < START_FREE_BYTES) {
            return Err(Error::failed(
                "insufficient free disk space to start screen recording",
            ));
        }

        let content = fetch_shareable_content(SCK_WAIT)?;
        let plan = match &spec.target {
            Target::Region(area) => plan_region_filter(&content, *area)?,
            Target::Window(win_id) => plan_window_filter(&content, win_id)?,
            _ => return Err(Error::invalid("unknown recording target")),
        };

        let video_spec = VideoSpec {
            width: plan.output.0,
            height: plan.output.1,
            fps: spec.fps,
            bitrate: bitrate(plan.output.0, plan.output.1, spec.fps),
        };
        let writer = FragmentedWriter::create(&spec.path, &video_spec, spec.system_audio)?;

        let config_cls = class(c"SCStreamConfiguration").unwrap();
        let config = Obj::owned(send_id(config_cls, c"new"))
            .ok_or_else(|| Error::failed("cannot allocate SCStreamConfiguration"))?;
        let set_usize: unsafe extern "C-unwind" fn(Id, Id, usize) = unsafe { msg_send_fn() };
        let set_isize: unsafe extern "C-unwind" fn(Id, Id, isize) = unsafe { msg_send_fn() };
        let set_u32: unsafe extern "C-unwind" fn(Id, Id, u32) = unsafe { msg_send_fn() };
        let set_bool: unsafe extern "C-unwind" fn(Id, Id, ObjcBool) = unsafe { msg_send_fn() };
        let set_time: unsafe extern "C-unwind" fn(Id, Id, CMTime) = unsafe { msg_send_fn() };
        let set_rect: unsafe extern "C-unwind" fn(Id, Id, CGRect) = unsafe { msg_send_fn() };
        unsafe {
            if let Some(src_rect) = plan.source_rect {
                set_rect(config.0, sel(c"setSourceRect:"), src_rect);
            } else if responds(config.0, c"setIgnoreShadowsSingleWindow:") {
                set_bool(config.0, sel(c"setIgnoreShadowsSingleWindow:"), flag(true));
            }
            if responds(config.0, c"setCaptureResolution:") {
                set_isize(config.0, sel(c"setCaptureResolution:"), 1);
            }
            set_usize(config.0, sel(c"setWidth:"), plan.output.0 as usize);
            set_usize(config.0, sel(c"setHeight:"), plan.output.1 as usize);
            set_time(
                config.0,
                sel(c"setMinimumFrameInterval:"),
                CMTime::make(1, spec.fps.max(1) as i32),
            );
            set_u32(config.0, sel(c"setPixelFormat:"), PIXEL_FORMAT_BGRA);
            if responds(config.0, c"setShowsCursor:") {
                set_bool(config.0, sel(c"setShowsCursor:"), flag(true));
            }
            if responds(config.0, c"setQueueDepth:") {
                set_isize(config.0, sel(c"setQueueDepth:"), QUEUE_DEPTH);
            }
            if spec.system_audio {
                set_bool(config.0, sel(c"setCapturesAudio:"), flag(true));
                set_isize(config.0, sel(c"setSampleRate:"), AUDIO_RATE);
                set_isize(config.0, sel(c"setChannelCount:"), AUDIO_CHANNELS);
                set_bool(config.0, sel(c"setExcludesCurrentProcessAudio:"), flag(true));
            }
        }

        let state = Arc::new(Mutex::new(StreamState {
            writer: Some(writer),
            timeline: Timeline::default(),
            watch: LimitWatch::new(spec.max_seconds, None),
            path: spec.path.clone(),
            ended_sent: false,
            aborted: false,
        }));

        let out_cls = stream_output_class()
            .ok_or_else(|| Error::unsupported("cannot register SCStreamOutput"))?;
        let output_obj = Obj::owned(send_id(out_cls, c"new"))
            .ok_or_else(|| Error::failed("cannot allocate SCStreamOutput"))?;
        let slot = AssocSlot::attach(
            output_obj.0,
            &raw const STREAM_CTX_KEY,
            CallbackContext {
                state: Arc::clone(&state),
                sink,
                frame_status_key,
            },
        );

        let stream_cls = class(c"SCStream").unwrap();
        let init_stream: unsafe extern "C-unwind" fn(Id, Id, Id, Id, Id) -> Id = unsafe { msg_send_fn() };
        let stream = Obj::owned(unsafe {
            init_stream(
                send_id(stream_cls, c"alloc"),
                sel(c"initWithFilter:configuration:delegate:"),
                plan.filter.0,
                config.0,
                output_obj.0,
            )
        });
        let Some(stream) = stream else {
            slot.clear();
            if let Some(mut w) = state.lock().unwrap_or_else(PoisonError::into_inner).writer.take() {
                w.cancel();
            }
            return Err(Error::failed("cannot initialize SCStream"));
        };

        let Some(queue) = GcdQueue::serial(c"com.tixxin.fuyu.next.screen-record") else {
            slot.clear();
            if let Some(mut w) = state.lock().unwrap_or_else(PoisonError::into_inner).writer.take() {
                w.cancel();
            }
            return Err(Error::failed("cannot create dispatch queue"));
        };

        let mut running = RunningStream {
            stream,
            output_obj,
            _queue: queue,
            slot,
            with_audio: spec.system_audio,
        };

        let add_out: unsafe extern "C-unwind" fn(Id, Id, Id, isize, *mut c_void, *mut Id) -> ObjcBool =
            unsafe { msg_send_fn() };
        let mut kinds = vec![OUTPUT_SCREEN];
        if spec.system_audio {
            kinds.push(OUTPUT_AUDIO);
        }
        for kind in kinds {
            let mut err: Id = null_mut();
            let added = truthy(unsafe {
                add_out(
                    running.stream.0,
                    sel(c"addStreamOutput:type:sampleHandlerQueue:error:"),
                    running.output_obj.0,
                    kind,
                    running._queue.0,
                    &raw mut err,
                )
            });
            if !added {
                let msg = error_text(err);
                if let Some(mut w) =
                    state.lock().unwrap_or_else(PoisonError::into_inner).writer.take()
                {
                    w.cancel();
                }
                drop(running);
                return if kind == OUTPUT_AUDIO {
                    Err(Error::unsupported(format!(
                        "system audio stream output is unavailable: {msg}"
                    )))
                } else {
                    Err(Error::failed(format!(
                        "cannot attach screen stream output: {msg}"
                    )))
                };
            }
        }

        let (start_block, start_rx) = once_one(|err: Id| {
            if err.is_null() {
                Ok(())
            } else {
                Err(error_text(err))
            }
        });
        let start_fn: unsafe extern "C-unwind" fn(Id, Id, *const c_void) = unsafe { msg_send_fn() };
        unsafe {
            start_fn(
                running.stream.0,
                sel(c"startCaptureWithCompletionHandler:"),
                block2::RcBlock::as_ptr(&start_block).cast(),
            );
        }
        let started = match start_rx.recv_timeout(SCK_WAIT) {
            Ok(Ok(())) => Ok(()),
            Ok(Err(msg)) => Err(Error::failed(format!("cannot start screen capture: {msg}"))),
            Err(_) => Err(Error::timeout("ScreenCaptureKit did not start in time")),
        };
        if let Err(error) = started {
            if let Some(mut w) = state.lock().unwrap_or_else(PoisonError::into_inner).writer.take()
            {
                w.cancel();
            }
            running.stop_capture();
            drop(running);
            return Err(error);
        }

        let control = Arc::new(MacControl {
            state,
            running: Mutex::new(Some(running)),
            closed: AtomicBool::new(false),
        });
        Ok(OpenedSession {
            width: plan.output.0,
            height: plan.output.1,
            system_audio: spec.system_audio,
            control,
        })
    }
}
