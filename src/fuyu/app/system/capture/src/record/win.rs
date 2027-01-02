mod audio;
mod video;

use std::{
    fs,
    marker::PhantomData,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, SyncSender},
    },
    thread::{self, JoinHandle},
    time::Duration,
};

use app_system_base::{Error, Result};
use fuyu_system_capture::record::{StopReason, Target};
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize};

use super::{
    Backend, EventSink, Finalized, OpenedSession, RecordEvent, SessionControl, SessionSpec,
    format::{
        CHECK_EVERY_TICKS, LimitWatch, Pacer, START_FREE_BYTES, Step, TICKS_PER_SECOND, bitrate,
        capture_buffers, fit,
    },
};
use audio::LoopbackAudio;
use video::{
    ActiveCapture, Gpu, GpuFrame, TargetGeometry, VideoFormat, VideoWriter, ensure_supported,
    free_disk_bytes, qpc_now, resolve_region, resolve_window,
};

const FRAME_QUEUE_CAPACITY: usize = 6;
const AUDIO_PUMP_TICKS: i64 = TICKS_PER_SECOND / 100;

struct WinRtGuard(bool, PhantomData<*const ()>);

impl WinRtGuard {
    fn enter() -> Self {
        Self(
            unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_ok(),
            PhantomData,
        )
    }
}

impl Drop for WinRtGuard {
    fn drop(&mut self) {
        if self.0 {
            unsafe { RoUninitialize() };
        }
    }
}

pub struct System;

enum FrameSignal {
    Frame(GpuFrame, i64),
    Wake,
    TargetClosed,
}

struct SharedState {
    pacer: Pacer<GpuFrame>,
    stop_requested: bool,
    abort_requested: bool,
}

struct WinControl {
    shared: Arc<Mutex<SharedState>>,
    wake: SyncSender<FrameSignal>,
    aborted: AtomicBool,
    worker: Mutex<Option<JoinHandle<Result<Finalized>>>>,
}

impl SessionControl for WinControl {
    fn set_paused(&self, paused: bool) -> Result<u64> {
        let elapsed = {
            let mut state = self.shared.lock().unwrap_or_else(PoisonError::into_inner);
            let now = qpc_now();
            if paused {
                state.pacer.pause(now);
            } else {
                state.pacer.resume(now);
            }
            state.pacer.elapsed_ms(now)
        };
        let _ = self.wake.try_send(FrameSignal::Wake);
        Ok(elapsed)
    }

    fn is_paused(&self) -> bool {
        self.shared
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pacer
            .is_paused()
    }

    fn elapsed_ms(&self) -> u64 {
        let state = self.shared.lock().unwrap_or_else(PoisonError::into_inner);
        state.pacer.elapsed_ms(qpc_now())
    }

    fn finalize(&self) -> Result<Finalized> {
        {
            let mut state = self.shared.lock().unwrap_or_else(PoisonError::into_inner);
            state.stop_requested = true;
        }
        let _ = self.wake.try_send(FrameSignal::Wake);
        let handle = self
            .worker
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
            .ok_or_else(|| Error::failed("recording worker was already joined"))?;
        handle
            .join()
            .map_err(|_| Error::failed("screen recording worker thread panicked"))?
    }

    fn abort(&self) {
        self.aborted.store(true, Ordering::SeqCst);
        {
            let mut state = self.shared.lock().unwrap_or_else(PoisonError::into_inner);
            state.abort_requested = true;
            state.stop_requested = true;
        }
        let _ = self.wake.try_send(FrameSignal::Wake);
        if let Some(handle) = self
            .worker
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
        {
            let _ = handle.join();
        }
    }
}

impl Drop for WinControl {
    fn drop(&mut self) {
        if !self.aborted.load(Ordering::Acquire) {
            let mut state = self.shared.lock().unwrap_or_else(PoisonError::into_inner);
            state.abort_requested = true;
            state.stop_requested = true;
        }
        let _ = self.wake.try_send(FrameSignal::Wake);
        if let Some(handle) = self
            .worker
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
        {
            let _ = handle.join();
        }
    }
}

impl Backend for System {
    fn open(&self, spec: SessionSpec, sink: EventSink) -> Result<OpenedSession> {
        let _winrt = WinRtGuard::enter();
        ensure_supported()?;
        if free_disk_bytes(&spec.path).is_some_and(|free| free < START_FREE_BYTES) {
            return Err(Error::failed(
                "insufficient free disk space to start screen recording",
            ));
        }
        let geometry = {
            let _physical = crate::screen::gdi::Physical::enter();
            match &spec.target {
                Target::Region(area) => {
                    let region = resolve_region(*area)?;
                    let input = (region.width, region.height);
                    let output = fit(input.0, input.1);
                    TargetGeometry::Region {
                        region,
                        input,
                        output,
                    }
                }
                Target::Window(window_id) => resolve_window(window_id)?,
                _ => return Err(Error::invalid("unknown recording target")),
            }
        };

        let output = geometry.output();
        let shared = Arc::new(Mutex::new(SharedState {
            pacer: Pacer::new(spec.fps),
            stop_requested: false,
            abort_requested: false,
        }));
        let (signal_tx, signal_rx) = mpsc::sync_channel(FRAME_QUEUE_CAPACITY);
        let (ready_tx, ready_rx) = mpsc::sync_channel(1);
        let shared_worker = Arc::clone(&shared);
        let wake_worker = signal_tx.clone();
        let path = spec.path.clone();
        let fps = spec.fps;
        let with_audio = spec.system_audio;
        let max_seconds = spec.max_seconds;

        let worker = thread::Builder::new()
            .name("fuyu-screen-record".into())
            .spawn(move || {
                run_worker(
                    geometry,
                    path,
                    (fps, with_audio, max_seconds),
                    shared_worker,
                    (wake_worker, signal_rx),
                    ready_tx,
                    sink,
                )
            })
            .map_err(|error| Error::failed(format!("cannot spawn recording worker: {error}")))?;

        match ready_rx.recv() {
            Ok(Ok(())) => {
                let control = Arc::new(WinControl {
                    shared,
                    wake: signal_tx,
                    aborted: AtomicBool::new(false),
                    worker: Mutex::new(Some(worker)),
                });
                Ok(OpenedSession {
                    width: output.0,
                    height: output.1,
                    system_audio: with_audio,
                    control,
                })
            }
            Ok(Err(error)) => {
                let _ = worker.join();
                Err(error)
            }
            Err(_) => {
                let _ = worker.join();
                Err(Error::failed("screen recording worker stopped unexpectedly"))
            }
        }
    }
}

struct OpenedPipeline {
    writer: VideoWriter,
    capture: ActiveCapture,
    audio: Option<LoopbackAudio>,
}

fn open_pipeline(
    geometry: &TargetGeometry,
    path: &Path,
    fps: u32,
    with_audio: bool,
    signal_tx: SyncSender<FrameSignal>,
) -> Result<OpenedPipeline> {
    let gpu = Gpu::create()
        .map_err(|error| Error::failed(format!("cannot open Direct3D11 device: {error}")))?;
    let audio = if with_audio {
        Some(LoopbackAudio::start()?)
    } else {
        None
    };
    let input = geometry.input();
    let output = geometry.output();
    let format = VideoFormat {
        input,
        output,
        fps,
        bitrate: bitrate(output.0, output.1, fps),
    };
    let writer = VideoWriter::create(&gpu, path, &format, with_audio)?;
    let interval = TICKS_PER_SECOND / i64::from(fps.max(1));
    let closed_tx = signal_tx.clone();
    let capture = ActiveCapture::start(
        &gpu,
        geometry,
        capture_buffers(fps),
        interval,
        move |frame, stamp| {
            let _ = signal_tx.try_send(FrameSignal::Frame(frame, stamp));
        },
        move || {
            let _ = closed_tx.try_send(FrameSignal::TargetClosed);
        },
    )?;
    Ok(OpenedPipeline {
        writer,
        capture,
        audio,
    })
}

fn run_worker(
    geometry: TargetGeometry,
    path: PathBuf,
    (fps, with_audio, max_seconds): (u32, bool, u32),
    shared: Arc<Mutex<SharedState>>,
    (signal_tx, signal_rx): (SyncSender<FrameSignal>, Receiver<FrameSignal>),
    ready_tx: SyncSender<Result<()>>,
    sink: EventSink,
) -> Result<Finalized> {
    let _winrt = WinRtGuard::enter();
    let OpenedPipeline {
        writer,
        capture,
        mut audio,
    } = match open_pipeline(&geometry, &path, fps, with_audio, signal_tx) {
        Ok(opened) => {
            let _ = ready_tx.send(Ok(()));
            opened
        }
        Err(error) => {
            let _ = fs::remove_file(&path);
            let _ = ready_tx.send(Err(error.clone()));
            return Err(error);
        }
    };

    let interval = TICKS_PER_SECOND / i64::from(fps.max(1));
    let tick = if audio.is_some() {
        AUDIO_PUMP_TICKS
    } else {
        CHECK_EVERY_TICKS
    };
    let mut watch = LimitWatch::new(max_seconds, geometry.screen_size());
    let mut written_frames = 0u64;
    let mut auto_ended: Option<(StopReason, Option<String>)> = None;

    loop {
        let clock = qpc_now();
        let (stop_requested, abort_requested, elapsed_ms) = {
            let mut state = shared.lock().unwrap_or_else(PoisonError::into_inner);
            state.pacer.skip_sleep(clock);
            (
                state.stop_requested,
                state.abort_requested,
                state.pacer.elapsed_ms(clock),
            )
        };
        if abort_requested {
            drop(capture);
            drop(audio);
            drop(writer);
            return Err(Error::gone("screen recording aborted"));
        }
        if stop_requested {
            break;
        }
        sink(RecordEvent::Progress { elapsed_ms });

        if let Some(reason) = watch.check(
            clock,
            elapsed_ms,
            || fs::metadata(&path).map_or(0, |meta| meta.len()),
            || geometry.screen_size(),
            || free_disk_bytes(&path),
        ) {
            auto_ended = Some((reason, None));
            break;
        }

        if let Some(loopback) = &mut audio {
            let state = shared.lock().unwrap_or_else(PoisonError::into_inner);
            let pumped = loopback.pump(&state.pacer, &writer, clock);
            drop(state);
            if let Err(error) = pumped {
                auto_ended = Some((
                    StopReason::Failed,
                    Some(format!("cannot encode system audio: {error}")),
                ));
                break;
            }
        }

        let step = {
            let mut state = shared.lock().unwrap_or_else(PoisonError::into_inner);
            state.pacer.next(qpc_now())
        };
        match step {
            Step::Write(frame, stamp) | Step::Repeat(frame, stamp) => {
                if let Err(error) = writer.write_video(&frame, stamp, interval) {
                    auto_ended = Some((
                        StopReason::Failed,
                        Some(format!("cannot encode video frame: {error}")),
                    ));
                    break;
                }
                written_frames += 1;
            }
            Step::Wait(wait) => {
                let wait_ticks = wait.map_or(tick, |w| w.min(tick));
                let micros = u64::try_from((wait_ticks.max(10)) / 10).unwrap_or(1_000);
                match signal_rx.recv_timeout(Duration::from_micros(micros)) {
                    Ok(FrameSignal::Frame(frame, stamp)) => {
                        let mut state = shared.lock().unwrap_or_else(PoisonError::into_inner);
                        state.pacer.skip_sleep(qpc_now());
                        state.pacer.push(frame, stamp);
                    }
                    Ok(FrameSignal::TargetClosed) => {
                        auto_ended = Some((StopReason::TargetLost, None));
                        break;
                    }
                    Ok(FrameSignal::Wake) | Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => break,
                }
            }
        }
    }

    drop(capture);

    let abort_now = shared
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .abort_requested;
    if abort_now {
        drop(audio);
        drop(writer);
        return Err(Error::gone("screen recording aborted"));
    }

    if let Some((StopReason::Failed, Some(message))) = &auto_ended {
        let msg = message.clone();
        drop(audio);
        drop(writer);
        sink(RecordEvent::Ended {
            reason: StopReason::Failed,
            error: Some(msg.clone()),
        });
        return Err(Error::failed(msg));
    }

    let trailing = shared
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .pacer
        .finish();
    if let Some((frame, stamp)) = trailing
        && writer.write_video(&frame, stamp, interval).is_ok()
    {
        written_frames += 1;
    }

    if written_frames == 0 {
        drop(audio);
        drop(writer);
        if let Some((_, err)) = auto_ended {
            let detail = err.unwrap_or_else(|| "no video frames were captured".to_owned());
            sink(RecordEvent::Ended {
                reason: StopReason::Failed,
                error: Some(detail.clone()),
            });
            return Err(Error::failed(detail));
        }
        return Err(Error::failed("no video frames were captured"));
    }

    if let Some(loopback) = audio {
        let state = shared.lock().unwrap_or_else(PoisonError::into_inner);
        let _ = loopback.finish(&state.pacer, &writer);
    }

    if let Err(error) = writer.finish() {
        let detail = format!("cannot finalize MP4 file: {error}");
        if auto_ended.is_some() {
            sink(RecordEvent::Ended {
                reason: StopReason::Failed,
                error: Some(detail.clone()),
            });
        }
        return Err(Error::failed(detail));
    }

    let duration_ms = shared
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .pacer
        .duration_ms();
    if let Some((reason, error)) = auto_ended {
        sink(RecordEvent::Ended { reason, error });
    }
    Ok(Finalized { duration_ms })
}
