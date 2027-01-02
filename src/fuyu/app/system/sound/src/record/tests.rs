use std::{
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc,
    },
    time::Duration,
};

use app_system_base::{
    Code, Error, Result,
    blob::Blobs,
    flow::{Heard, begin},
    place::Places,
    subscription::Subscription,
    test_dir::TestDir,
};
use fuyu_system_sound::record::{
    BITS_PER_SAMPLE, CHANNELS, Cancel, DEFAULT_MAX_SECONDS, Ended, Level, MAX_SECONDS, PERMISSION,
    SAMPLE_RATE, Start, Stop, StopReason,
};

use super::{Backend, CaptureEvent, Recorder, SampleSink, SleepCallback, SleepDetector, SleepWatch};

struct Harness {
    _dir: TestDir,
    blobs: Blobs,
}

impl Harness {
    fn new(name: &str) -> Self {
        let dir = TestDir::new(name);
        let root = dir.path().to_path_buf();
        let places = Places::new(Arc::new(move |plugin: &str| root.join(plugin)), Arc::new(|_| {}));
        let blobs = Blobs::new(dir.join("blobs"), places);
        Self { _dir: dir, blobs }
    }
}

#[derive(Default)]
struct FakeBackend {
    fail: Mutex<Option<Error>>,
    sinks: Mutex<Vec<mpsc::Sender<CaptureEvent>>>,
    opened: AtomicUsize,
}

impl FakeBackend {
    fn fail_with(&self, error: Error) {
        *self.fail.lock().unwrap_or_else(PoisonError::into_inner) = Some(error);
    }

    fn push(&self, index: usize, event: CaptureEvent) {
        let sender = self
            .sinks
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(index)
            .cloned()
            .expect("session sender");
        let _ = sender.send(event);
    }

    fn opened(&self) -> usize {
        self.opened.load(Ordering::SeqCst)
    }
}

impl Backend for FakeBackend {
    fn open(&self, mut sink: SampleSink) -> Result<Subscription> {
        if let Some(error) = self
            .fail
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
        {
            return Err(error);
        }
        let (tx, rx) = mpsc::channel::<CaptureEvent>();
        self.sinks
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(tx.clone());
        self.opened.fetch_add(1, Ordering::SeqCst);
        let stop = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&stop);
        let thread = std::thread::spawn(move || {
            while !flag.load(Ordering::Acquire) {
                match rx.recv_timeout(Duration::from_millis(10)) {
                    Ok(event) => {
                        if !sink(event) {
                            break;
                        }
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }
            }
        });
        Ok(Subscription::new(move || {
            stop.store(true, Ordering::SeqCst);
            drop(tx);
            if thread.thread().id() != std::thread::current().id() {
                let _ = thread.join();
            }
        }))
    }
}

struct CountingBackend {
    inner: FakeBackend,
    active_streams: Arc<AtomicUsize>,
}

impl CountingBackend {
    fn new() -> Self {
        Self {
            inner: FakeBackend::default(),
            active_streams: Arc::new(AtomicUsize::new(0)),
        }
    }

    fn active_streams(&self) -> usize {
        self.active_streams.load(Ordering::SeqCst)
    }
}

impl Backend for CountingBackend {
    fn open(&self, sink: SampleSink) -> Result<Subscription> {
        let sub = self.inner.open(sink)?;
        self.active_streams.fetch_add(1, Ordering::SeqCst);
        let active = Arc::clone(&self.active_streams);
        Ok(Subscription::new(move || {
            drop(sub);
            active.fetch_sub(1, Ordering::SeqCst);
        }))
    }
}

#[derive(Default)]
struct FakeSleepWatch {
    active: Arc<AtomicUsize>,
    callbacks: Arc<Mutex<Vec<SleepCallback>>>,
}

impl FakeSleepWatch {
    fn trigger(&self) {
        let list: Vec<_> = {
            let guard = self.callbacks.lock().unwrap_or_else(PoisonError::into_inner);
            (0..guard.len()).collect()
        };
        let guard = self.callbacks.lock().unwrap_or_else(PoisonError::into_inner);
        for idx in list {
            if let Some(cb) = guard.get(idx) {
                cb();
            }
        }
    }

    fn active(&self) -> usize {
        self.active.load(Ordering::SeqCst)
    }
}

impl SleepWatch for FakeSleepWatch {
    fn watch(&self, on_sleep: SleepCallback) -> Result<Subscription> {
        self.active.fetch_add(1, Ordering::SeqCst);
        self.callbacks
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(on_sleep);
        let active = Arc::clone(&self.active);
        let callbacks = Arc::clone(&self.callbacks);
        Ok(Subscription::new(move || {
            active.fetch_sub(1, Ordering::SeqCst);
            callbacks
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clear();
        }))
    }
}

fn parse_wav_header(bytes: &[u8]) -> (u16, u32, u16, u32) {
    assert!(bytes.len() >= 44);
    assert_eq!(&bytes[0..4], b"RIFF");
    assert_eq!(&bytes[8..12], b"WAVE");
    assert_eq!(&bytes[12..16], b"fmt ");
    assert_eq!(u16::from_le_bytes([bytes[20], bytes[21]]), 1);
    let channels = u16::from_le_bytes([bytes[22], bytes[23]]);
    let rate = u32::from_le_bytes([bytes[24], bytes[25], bytes[26], bytes[27]]);
    let bits = u16::from_le_bytes([bytes[34], bytes[35]]);
    assert_eq!(&bytes[36..40], b"data");
    let data_bytes = u32::from_le_bytes([bytes[40], bytes[41], bytes[42], bytes[43]]);
    assert_eq!(bytes.len(), 44 + data_bytes as usize);
    (channels, rate, bits, data_bytes)
}

fn wait_until(mut check: impl FnMut() -> bool) {
    let deadline = std::time::Instant::now() + Duration::from_secs(3);
    while std::time::Instant::now() < deadline {
        if check() {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(check(), "timed out waiting for condition");
}

#[test]
fn records_resamples_reports_levels_and_writes_16khz_mono_wav_blob() {
    let harness = Harness::new("record-success");
    let backend = Arc::new(CountingBackend::new());
    let sleep = Arc::new(FakeSleepWatch::default());
    let recorder = Recorder::new(Arc::clone(&backend) as _, harness.blobs.clone())
        .with_sleep_watch(Arc::clone(&sleep) as _);

    assert_eq!(sleep.active(), 0);
    let heard_levels = Heard::default();
    let mut level_flow = recorder.watch_level("@test/mic", heard_levels.out());
    assert!(begin(&mut level_flow).is_pending());

    let started = recorder.start("@test/mic", Start::new()).unwrap();
    assert_eq!(started.sample_rate, SAMPLE_RATE);
    assert_eq!(started.channels, CHANNELS);
    assert_eq!(started.max_seconds, DEFAULT_MAX_SECONDS);
    assert_eq!(backend.active_streams(), 1);
    assert_eq!(sleep.active(), 1);

    let frames_48k = 24_000;
    let mut stereo = Vec::with_capacity(frames_48k * 2);
    for i in 0..frames_48k {
        let s = (i as f32 / 48_000.0 * 440.0 * std::f32::consts::TAU).sin() * 0.5;
        stereo.push(s);
        stereo.push(s);
    }
    backend.inner.push(
        0,
        CaptureEvent::Samples {
            rate: 48_000.0,
            channels: 2,
            samples: stereo,
        },
    );
    let mono_16k = vec![0.25f32; 8_000];
    backend.inner.push(
        0,
        CaptureEvent::Samples {
            rate: 16_000.0,
            channels: 1,
            samples: mono_16k,
        },
    );

    wait_until(|| {
        let values = heard_levels.take();
        values.iter().any(|value| {
            serde_json::from_value::<Option<Level>>(value.clone())
                .ok()
                .flatten()
                .is_some_and(|level| {
                    level.id == started.id && level.level > 0.1 && level.elapsed_ms >= 950
                })
        })
    });

    let recorded = recorder.stop("@test/mic", Stop::new(started.id)).unwrap();
    assert_eq!(recorded.reason, StopReason::Requested);
    assert_eq!(recorded.sample_rate, SAMPLE_RATE);
    assert_eq!(recorded.channels, CHANNELS);
    assert_eq!(backend.active_streams(), 0);
    assert_eq!(sleep.active(), 0);

    let bytes = harness.blobs.bytes("@test/mic", recorded.blob).unwrap();
    let (channels, rate, bits, data_bytes) = parse_wav_header(&bytes);
    assert_eq!((channels, rate, bits), (CHANNELS, SAMPLE_RATE, BITS_PER_SAMPLE));
    assert_eq!(recorded.size, bytes.len() as u64);
    assert!((30_000..=34_000).contains(&data_bytes), "got {data_bytes}");
    assert!((950..=1_050).contains(&recorded.duration_ms));

    let trailing = heard_levels.take();
    assert!(trailing.iter().any(|value| value.is_null()));
}

#[test]
fn unsupported_and_permission_denied_fail_cleanly_without_leaving_resources() {
    let harness = Harness::new("record-errors");
    let backend = Arc::new(CountingBackend::new());
    let sleep = Arc::new(FakeSleepWatch::default());
    let recorder = Recorder::new(Arc::clone(&backend) as _, harness.blobs.clone())
        .with_sleep_watch(Arc::clone(&sleep) as _);

    assert_eq!(
        recorder
            .start("@test/mic", Start::new().with_max_seconds(Some(0)))
            .unwrap_err()
            .code,
        Code::Invalid
    );
    assert_eq!(
        recorder
            .start("@test/mic", Start::new().with_max_seconds(Some(MAX_SECONDS + 1)))
            .unwrap_err()
            .code,
        Code::Invalid
    );

    backend
        .inner
        .fail_with(Error::unsupported("no audio backend"));
    let unsupported = recorder.start("@test/mic", Start::new()).unwrap_err();
    assert_eq!(unsupported.code, Code::Unsupported);
    assert_eq!(recorder.active_count(), 0);
    assert_eq!(sleep.active(), 0);

    backend
        .inner
        .fail_with(Error::os_permission(PERMISSION, "microphone denied"));
    let denied = recorder.start("@test/mic", Start::new()).unwrap_err();
    assert_eq!(denied.code, Code::OsPermission);
    assert_eq!(denied.permission.as_deref(), Some(PERMISSION));
    assert_eq!(recorder.active_count(), 0);
    assert_eq!(sleep.active(), 0);
}

#[test]
fn plugin_release_stops_only_that_plugin_and_discards_audio() {
    let harness = Harness::new("record-release");
    let backend = Arc::new(CountingBackend::new());
    let sleep = Arc::new(FakeSleepWatch::default());
    let recorder = Recorder::new(Arc::clone(&backend) as _, harness.blobs.clone())
        .with_sleep_watch(Arc::clone(&sleep) as _);

    let ended_a = Heard::default();
    let mut ended_flow = recorder.watch_ended("@test/a", ended_a.out());
    assert!(begin(&mut ended_flow).is_pending());

    let a = recorder.start("@test/a", Start::new()).unwrap();
    let b = recorder.start("@test/b", Start::new()).unwrap();
    assert_eq!(backend.active_streams(), 2);
    assert_eq!(sleep.active(), 1);
    assert_eq!(
        recorder.start("@test/a", Start::new()).unwrap_err().code,
        Code::Busy
    );

    backend.inner.push(
        0,
        CaptureEvent::Samples {
            rate: 16_000.0,
            channels: 1,
            samples: vec![0.3; 3_200],
        },
    );
    backend.inner.push(
        1,
        CaptureEvent::Samples {
            rate: 16_000.0,
            channels: 1,
            samples: vec![0.2; 3_200],
        },
    );

    recorder.release("@test/a");
    assert_eq!(backend.active_streams(), 1);
    assert_eq!(recorder.active_count(), 1);
    assert_eq!(sleep.active(), 1);
    assert!(ended_a.take().is_empty());
    assert_eq!(
        recorder.stop("@test/a", Stop::new(a.id)).unwrap_err().code,
        Code::NotFound
    );

    let recorded_b = recorder.stop("@test/b", Stop::new(b.id)).unwrap();
    assert_eq!(recorded_b.reason, StopReason::Requested);
    assert_eq!(backend.active_streams(), 0);
    assert_eq!(sleep.active(), 0);
}

#[test]
fn cancel_discards_recording_without_creating_blob() {
    let harness = Harness::new("record-cancel");
    let backend = Arc::new(CountingBackend::new());
    let recorder = Recorder::new(Arc::clone(&backend) as _, harness.blobs.clone());

    let started = recorder.start("@test/mic", Start::new()).unwrap();
    backend.inner.push(
        0,
        CaptureEvent::Samples {
            rate: 16_000.0,
            channels: 1,
            samples: vec![0.5; 4_000],
        },
    );
    assert!(!recorder.cancel("@test/other", Cancel::new(started.id)).unwrap());
    assert!(recorder.cancel("@test/mic", Cancel::new(started.id)).unwrap());
    assert!(!recorder.cancel("@test/mic", Cancel::new(started.id)).unwrap());
    assert_eq!(backend.active_streams(), 0);
    assert_eq!(
        recorder
            .stop("@test/mic", Stop::new(started.id))
            .unwrap_err()
            .code,
        Code::NotFound
    );
}

#[test]
fn max_duration_sleep_and_device_loss_finalize_wav_and_emit_ended() {
    let harness = Harness::new("record-auto-finish");
    let backend = Arc::new(CountingBackend::new());
    let sleep = Arc::new(FakeSleepWatch::default());
    let recorder = Recorder::new(Arc::clone(&backend) as _, harness.blobs.clone())
        .with_sleep_watch(Arc::clone(&sleep) as _);

    let heard_ended = Heard::default();
    let mut ended_flow = recorder.watch_ended("@test/mic", heard_ended.out());
    assert!(begin(&mut ended_flow).is_pending());

    let s1 = recorder
        .start("@test/mic", Start::new().with_max_seconds(Some(1)))
        .unwrap();
    backend.inner.push(
        0,
        CaptureEvent::Samples {
            rate: 16_000.0,
            channels: 1,
            samples: vec![0.25; 20_000],
        },
    );
    let mut got = Vec::new();
    wait_until(|| {
        got.extend(heard_ended.take());
        !got.is_empty()
    });
    let ended: Ended = serde_json::from_value(got.remove(0)).unwrap();
    assert_eq!(ended.id, s1.id);
    assert_eq!(ended.reason, StopReason::MaxDuration);
    let rec = ended.recorded.unwrap();
    assert_eq!(rec.duration_ms, 1_000);
    let bytes = harness.blobs.bytes("@test/mic", rec.blob).unwrap();
    let (_, _, _, data_bytes) = parse_wav_header(&bytes);
    assert_eq!(data_bytes, 32_000);
    assert_eq!(
        recorder.stop("@test/mic", Stop::new(s1.id)).unwrap(),
        rec
    );
    assert_eq!(
        recorder.stop("@test/mic", Stop::new(s1.id)).unwrap_err().code,
        Code::NotFound
    );
    assert_eq!(sleep.active(), 0);

    let s2 = recorder.start("@test/mic", Start::new()).unwrap();
    backend.inner.push(
        1,
        CaptureEvent::Samples {
            rate: 16_000.0,
            channels: 1,
            samples: vec![0.1; 3_200],
        },
    );
    wait_until(|| backend.inner.opened() == 2);
    sleep.trigger();
    wait_until(|| {
        got.extend(heard_ended.take());
        !got.is_empty()
    });
    let slept: Ended = serde_json::from_value(got.remove(0)).unwrap();
    assert_eq!(slept.id, s2.id);
    assert_eq!(slept.reason, StopReason::Sleep);
    assert!(slept.recorded.is_some());
    assert_eq!(backend.active_streams(), 0);
    assert_eq!(sleep.active(), 0);

    let s3 = recorder.start("@test/mic", Start::new()).unwrap();
    backend.inner.push(
        2,
        CaptureEvent::Samples {
            rate: 16_000.0,
            channels: 1,
            samples: vec![0.4; 1_600],
        },
    );
    backend.inner.push(
        2,
        CaptureEvent::Ended {
            reason: StopReason::DeviceLost,
            error: None,
        },
    );
    wait_until(|| {
        got.extend(heard_ended.take());
        !got.is_empty()
    });
    let lost: Ended = serde_json::from_value(got.remove(0)).unwrap();
    assert_eq!(lost.id, s3.id);
    assert_eq!(lost.reason, StopReason::DeviceLost);
    let lost_rec = lost.recorded.unwrap();
    assert!(harness.blobs.bytes("@test/mic", lost_rec.blob).is_ok());
    assert_eq!(backend.active_streams(), 0);
}

#[test]
fn sleep_detector_spots_gap_between_steady_and_awake_clocks() {
    let detector = SleepDetector::from_readings(10_000, Duration::from_millis(5_000));
    assert!(!detector.slept_at(12_000, Duration::from_millis(7_000)));
    assert!(!detector.slept_at(13_500, Duration::from_millis(7_000)));
    assert!(detector.slept_at(15_000, Duration::from_millis(7_000)));
}

#[test]
fn next_start_keeps_blob_delivered_via_ended_event_and_reclaims_unclaimed_orphan() {
    let harness = Harness::new("record-blob-ownership");
    let backend = Arc::new(CountingBackend::new());
    let recorder = Recorder::new(Arc::clone(&backend) as _, harness.blobs.clone());

    let orphan_session = recorder
        .start("@test/unclaimed", Start::new().with_max_seconds(Some(1)))
        .unwrap();
    backend.inner.push(
        0,
        CaptureEvent::Samples {
            rate: 16_000.0,
            channels: 1,
            samples: vec![0.3; 18_000],
        },
    );
    wait_until(|| !recorder.is_busy());
    assert!(harness.blobs.bytes("@test/unclaimed", 1).is_ok());
    let next_unclaimed = recorder.start("@test/unclaimed", Start::new()).unwrap();
    assert_eq!(
        harness
            .blobs
            .bytes("@test/unclaimed", 1)
            .unwrap_err()
            .code,
        Code::NotFound
    );
    assert!(
        recorder
            .cancel("@test/unclaimed", Cancel::new(next_unclaimed.id))
            .unwrap()
    );
    let _ = orphan_session;

    let heard_ended = Heard::default();
    let mut ended_flow = recorder.watch_ended("@test/watched", heard_ended.out());
    assert!(begin(&mut ended_flow).is_pending());

    let first = recorder
        .start("@test/watched", Start::new().with_max_seconds(Some(1)))
        .unwrap();
    backend.inner.push(
        2,
        CaptureEvent::Samples {
            rate: 16_000.0,
            channels: 1,
            samples: vec![0.35; 18_000],
        },
    );
    let mut events = Vec::new();
    wait_until(|| {
        events.extend(heard_ended.take());
        !events.is_empty()
    });
    let ended: Ended = serde_json::from_value(events.remove(0)).unwrap();
    assert_eq!(ended.id, first.id);
    let delivered_blob = ended.recorded.unwrap().blob;
    assert!(harness.blobs.bytes("@test/watched", delivered_blob).is_ok());

    let second = recorder.start("@test/watched", Start::new()).unwrap();
    let kept = harness
        .blobs
        .bytes("@test/watched", delivered_blob)
        .expect("blob delivered via ended event must stay alive across next start");
    let (channels, rate, bits, data_bytes) = parse_wav_header(&kept);
    assert_eq!((channels, rate, bits, data_bytes), (CHANNELS, SAMPLE_RATE, BITS_PER_SAMPLE, 32_000));
    assert!(recorder.cancel("@test/watched", Cancel::new(second.id)).unwrap());
}

#[test]
fn synchronous_samples_during_open_are_not_overwritten_by_initial_zero_level() {
    struct EagerBackend {
        samples: Vec<f32>,
    }

    impl Backend for EagerBackend {
        fn open(&self, mut sink: SampleSink) -> Result<Subscription> {
            let _ = sink(CaptureEvent::Samples {
                rate: 16_000.0,
                channels: 1,
                samples: self.samples.clone(),
            });
            Ok(Subscription::new(|| {}))
        }
    }

    let harness = Harness::new("record-eager-open");
    let eager = Arc::new(EagerBackend {
        samples: vec![0.5; 2_000],
    });
    let recorder = Recorder::new(eager, harness.blobs.clone());
    let heard = Heard::default();
    let mut level_flow = recorder.watch_level("@test/mic", heard.out());
    assert!(begin(&mut level_flow).is_pending());
    let _ = heard.take();

    let started = recorder.start("@test/mic", Start::new()).unwrap();
    let readings: Vec<Option<Level>> = heard
        .take()
        .into_iter()
        .map(|v| serde_json::from_value(v).unwrap())
        .collect();
    assert!(!readings.is_empty());
    let last = readings.last().unwrap().expect("active level");
    assert_eq!(last.id, started.id);
    assert!(last.level > 0.4, "got {}", last.level);
    assert!(last.elapsed_ms >= 100, "got {}", last.elapsed_ms);

    let full = Arc::new(EagerBackend {
        samples: vec![0.4; 18_000],
    });
    let fast_recorder = Recorder::new(full, harness.blobs.clone());
    let fast = fast_recorder
        .start("@test/fast", Start::new().with_max_seconds(Some(1)))
        .expect("start succeeds even when max_seconds finishes during open");
    wait_until(|| !fast_recorder.is_busy());
    let finalized = fast_recorder
        .stop("@test/fast", Stop::new(fast.id))
        .expect("stop claims auto-finished recording");
    assert_eq!(finalized.reason, StopReason::MaxDuration);
    assert_eq!(finalized.duration_ms, 1_000);
}

#[test]
fn early_end_during_open_and_finishing_cancel_race_never_return_deleted_blob() {
    use fuyu_system_sound::record::Recorded;

    use super::state::{FinishedEntry, Finishing, Handout};

    struct ImmediateLossBackend {
        active: Arc<AtomicUsize>,
    }

    impl Backend for ImmediateLossBackend {
        fn open(&self, mut sink: SampleSink) -> Result<Subscription> {
            self.active.fetch_add(1, Ordering::SeqCst);
            let _ = sink(CaptureEvent::Ended {
                reason: StopReason::DeviceLost,
                error: None,
            });
            let active = Arc::clone(&self.active);
            Ok(Subscription::new(move || {
                active.fetch_sub(1, Ordering::SeqCst);
            }))
        }
    }

    let harness = Harness::new("record-early-end-and-race");
    let active = Arc::new(AtomicUsize::new(0));
    let recorder = Recorder::new(
        Arc::new(ImmediateLossBackend {
            active: Arc::clone(&active),
        }),
        harness.blobs.clone(),
    );
    let heard_ended = Heard::default();
    let mut ended_flow = recorder.watch_ended("@test/loss", heard_ended.out());
    assert!(begin(&mut ended_flow).is_pending());

    let started = recorder.start("@test/loss", Start::new()).unwrap();
    let mut events = Vec::new();
    wait_until(|| {
        events.extend(heard_ended.take());
        !events.is_empty() && !recorder.is_busy()
    });
    assert_eq!(active.load(Ordering::SeqCst), 0);
    let ended: Ended = serde_json::from_value(events.remove(0)).unwrap();
    assert_eq!((ended.id, ended.reason), (started.id, StopReason::DeviceLost));

    let race_recorder = Recorder::new(Arc::new(CountingBackend::new()), harness.blobs.clone());
    let blob = harness
        .blobs
        .put("@test/race", vec![0u8; 64])
        .expect("race blob");
    let recorded = Recorded::new(
        77,
        blob,
        64,
        200,
        SAMPLE_RATE,
        CHANNELS,
        StopReason::MaxDuration,
    );
    let finishing = Finishing::new(Arc::new(AtomicBool::new(false)));
    race_recorder
        .lock()
        .finishing
        .insert(("@test/race".to_owned(), 77), Arc::clone(&finishing));

    let (entered_tx, entered_rx) = mpsc::channel();
    let stop_rec = race_recorder.clone();
    let stop_thread = std::thread::spawn(move || {
        let _ = entered_tx.send(());
        stop_rec.stop("@test/race", Stop::new(77))
    });
    entered_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    std::thread::sleep(Duration::from_millis(20));

    {
        let mut state = race_recorder.lock();
        state.finishing.remove(&("@test/race".to_owned(), 77));
        state.finished.insert(
            "@test/race".to_owned(),
            FinishedEntry {
                recorded,
                handout: Handout::Delivering,
            },
        );
    }
    assert!(
        race_recorder
            .cancel("@test/race", Cancel::new(77))
            .expect("cancel removes finished entry")
    );
    assert!(harness.blobs.bytes("@test/race", blob).is_err());

    finishing.complete(Ok(recorded));
    let stop_err = stop_thread
        .join()
        .unwrap()
        .expect_err("stop must not return a blob already deleted by cancel");
    assert!(matches!(stop_err.code, Code::NotFound | Code::Gone));
}
