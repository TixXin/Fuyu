use std::{
    fs::{self, File},
    io::Write,
    mem,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

use app_system_base::{
    Code, Error, Result,
    blob::Blobs,
    contract::{Out, Parts},
    flow::begin,
    place::Places,
    subscription::Subscription,
    test_dir::TestDir,
    trace::silent,
};
use fuyu_system_capture::{
    record::{
        Cancel, Ended, MAX_BYTES, Pause, Progress, Start, Stop, StopReason, Target,
    },
    screen::Rect,
};

use super::{
    Backend, EventSink, Finalized, OpenedSession, RecordEvent, ScreenRecorder, SessionControl,
    SessionSpec, SleepCallback,
    format::{
        AudioAssembler, CHECK_EVERY_TICKS, KEEP_FREE_BYTES, LimitWatch, NANOS_PER_SECOND, Pacer,
        SOFT_MAX_BYTES, Step, TICKS_PER_SECOND, Timeline, audio_frames_at, even, fit,
    },
};

fn mp4_box(fourcc: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    let total = u32::try_from(8 + payload.len()).expect("box fits u32");
    let mut out = Vec::with_capacity(total as usize);
    out.extend_from_slice(&total.to_be_bytes());
    out.extend_from_slice(fourcc);
    out.extend_from_slice(payload);
    out
}

fn fmp4_init_segment() -> Vec<u8> {
    let mut seg = mp4_box(b"ftyp", b"isom\x00\x00\x02\x00isomiso6mp41");
    seg.extend_from_slice(&mp4_box(b"moov", &[0u8; 32]));
    seg
}

fn fmp4_media_fragment(seq: u32) -> Vec<u8> {
    let mut frag = mp4_box(b"moof", &seq.to_be_bytes());
    frag.extend_from_slice(&mp4_box(b"mdat", &[0xAA; 64]));
    frag
}

fn parse_mp4_boxes(bytes: &[u8]) -> Vec<[u8; 4]> {
    let mut pos = 0;
    let mut names = Vec::new();
    while pos + 8 <= bytes.len() {
        let len = u32::from_be_bytes(bytes[pos..pos + 4].try_into().unwrap()) as usize;
        if len < 8 || pos + len > bytes.len() {
            break;
        }
        let name: [u8; 4] = bytes[pos + 4..pos + 8].try_into().unwrap();
        names.push(name);
        pos += len;
    }
    names
}

struct FakeSession {
    file: Mutex<Option<File>>,
    path: PathBuf,
    paused: AtomicBool,
    elapsed_ms: AtomicU64,
    aborted: AtomicBool,
    active_counter: Arc<AtomicUsize>,
    sink: EventSink,
    fragments: AtomicU64,
}

impl FakeSession {
    fn push_fragment(&self, delta_ms: u64) {
        if self.aborted.load(Ordering::Acquire) || self.paused.load(Ordering::Acquire) {
            return;
        }
        let seq = self.fragments.fetch_add(1, Ordering::SeqCst) + 1;
        if let Some(file) = self.file.lock().unwrap().as_mut() {
            file.write_all(&fmp4_media_fragment(seq as u32)).unwrap();
            file.flush().unwrap();
        }
        let now_ms = self.elapsed_ms.fetch_add(delta_ms, Ordering::SeqCst) + delta_ms;
        (self.sink)(RecordEvent::Progress { elapsed_ms: now_ms });
    }

    fn trigger_end(&self, reason: StopReason, error: Option<String>) {
        (self.sink)(RecordEvent::Ended { reason, error });
    }
}

impl SessionControl for FakeSession {
    fn set_paused(&self, paused: bool) -> Result<u64> {
        self.paused.store(paused, Ordering::SeqCst);
        Ok(self.elapsed_ms.load(Ordering::SeqCst))
    }

    fn is_paused(&self) -> bool {
        self.paused.load(Ordering::SeqCst)
    }

    fn elapsed_ms(&self) -> u64 {
        self.elapsed_ms.load(Ordering::SeqCst)
    }

    fn finalize(&self) -> Result<Finalized> {
        let mut guard = self.file.lock().unwrap();
        if let Some(mut file) = guard.take() {
            let seq = self.fragments.fetch_add(1, Ordering::SeqCst) + 1;
            file.write_all(&fmp4_media_fragment(seq as u32))
                .and_then(|()| file.flush())
                .map_err(|e| Error::failed(e.to_string()))?;
            self.active_counter.fetch_sub(1, Ordering::SeqCst);
        }
        let _ = &self.path;
        Ok(Finalized {
            duration_ms: self.elapsed_ms.load(Ordering::SeqCst).max(500),
        })
    }

    fn abort(&self) {
        self.aborted.store(true, Ordering::SeqCst);
        if self.file.lock().unwrap().take().is_some() {
            self.active_counter.fetch_sub(1, Ordering::SeqCst);
        }
    }
}

struct MockBackend {
    unsupported: AtomicBool,
    audio_unsupported: AtomicBool,
    active_streams: Arc<AtomicUsize>,
    sessions: Mutex<Vec<Arc<FakeSession>>>,
}

impl MockBackend {
    fn new() -> Self {
        Self {
            unsupported: AtomicBool::new(false),
            audio_unsupported: AtomicBool::new(false),
            active_streams: Arc::new(AtomicUsize::new(0)),
            sessions: Mutex::new(Vec::new()),
        }
    }

    fn latest(&self) -> Arc<FakeSession> {
        self.sessions
            .lock()
            .unwrap()
            .last()
            .cloned()
            .expect("session opened")
    }
}

impl Backend for MockBackend {
    fn open(&self, spec: SessionSpec, sink: EventSink) -> Result<OpenedSession> {
        if self.unsupported.load(Ordering::SeqCst) {
            return Err(Error::unsupported("screen recording unsupported"));
        }
        if spec.system_audio && self.audio_unsupported.load(Ordering::SeqCst) {
            return Err(Error::unsupported("system audio loopback unsupported"));
        }
        let (width, height) = match &spec.target {
            Target::Region(area) => fit(area.width as u32, area.height as u32),
            Target::Window(_) => (1280, 720),
            _ => return Err(Error::invalid("unknown target")),
        };
        let mut file = File::create(&spec.path).map_err(|e| Error::failed(e.to_string()))?;
        file.write_all(&fmp4_init_segment())
            .and_then(|()| file.flush())
            .map_err(|e| Error::failed(e.to_string()))?;
        self.active_streams.fetch_add(1, Ordering::SeqCst);
        let session = Arc::new(FakeSession {
            file: Mutex::new(Some(file)),
            path: spec.path,
            paused: AtomicBool::new(false),
            elapsed_ms: AtomicU64::new(0),
            aborted: AtomicBool::new(false),
            active_counter: Arc::clone(&self.active_streams),
            sink,
            fragments: AtomicU64::new(0),
        });
        self.sessions.lock().unwrap().push(Arc::clone(&session));
        Ok(OpenedSession {
            width,
            height,
            system_audio: spec.system_audio,
            control: session,
        })
    }
}

fn setup(name: &str) -> (TestDir, Blobs, Arc<MockBackend>, ScreenRecorder) {
    let dir = TestDir::new(name);
    let data = dir.join("data");
    let places = Places::new(Arc::new(move |plugin: &str| data.join(plugin)), silent());
    let blobs = Blobs::new(dir.join("blobs"), places);
    let backend = Arc::new(MockBackend::new());
    let recorder = ScreenRecorder::new(
        Arc::clone(&backend) as _,
        dir.join("recordings"),
        blobs.clone(),
    );
    (dir, blobs, backend, recorder)
}

fn collect_out<T: serde::Serialize + serde::de::DeserializeOwned + Send + 'static>() -> (
    Out<T>,
    mpsc::Receiver<T>,
) {
    let (tx, rx) = mpsc::channel();
    let out = Out::new(Parts::new(Arc::new(move |raw| {
        if let Ok(item) = serde_json::from_slice::<T>(&raw) {
            let _ = tx.send(item);
        }
    })));
    (out, rx)
}

#[test]
fn start_pause_resume_and_stop_deliver_playable_fmp4_blob_and_duration() {
    let (_dir, blobs, backend, recorder) = setup("screen-record-lifecycle");
    let (progress_out, progress_rx) = collect_out::<Option<Progress>>();
    let mut flow = recorder.watch_progress("@a/rec", progress_out);
    assert!(begin(&mut flow).is_pending());
    assert_eq!(progress_rx.recv_timeout(Duration::from_secs(1)).unwrap(), None);

    let req = Start::new(Target::Region(Rect::new(0, 0, 1921, 1081)))
        .with_fps(Some(30))
        .with_system_audio(true);
    let started = recorder.start("@a/rec", req).expect("started");
    assert_eq!((started.width, started.height), (1920, 1080));
    assert!(started.system_audio);
    assert_eq!(backend.active_streams.load(Ordering::SeqCst), 1);
    assert_eq!(
        progress_rx.recv_timeout(Duration::from_secs(1)).unwrap(),
        Some(Progress::new(started.id, 0, false))
    );

    let session = backend.latest();
    session.push_fragment(600);
    assert_eq!(
        progress_rx.recv_timeout(Duration::from_secs(1)).unwrap(),
        Some(Progress::new(started.id, 600, false))
    );

    let paused = recorder
        .pause("@a/rec", Pause::new(started.id, true))
        .expect("paused");
    assert!(paused.paused);
    assert_eq!(paused.elapsed_ms, 600);
    assert_eq!(
        progress_rx.recv_timeout(Duration::from_secs(1)).unwrap(),
        Some(Progress::new(started.id, 600, true))
    );

    session.push_fragment(1_000);
    assert_eq!(
        recorder.status("@a/rec"),
        Some(Progress::new(started.id, 600, true))
    );

    let resumed = recorder
        .pause("@a/rec", Pause::new(started.id, false))
        .expect("resumed");
    assert!(!resumed.paused);
    let _ = progress_rx.recv_timeout(Duration::from_secs(1)).unwrap();

    session.push_fragment(900);
    let recorded = recorder
        .stop("@a/rec", Stop::new(started.id))
        .expect("stopped");
    assert_eq!(backend.active_streams.load(Ordering::SeqCst), 0);
    assert_eq!(recorded.duration_ms, 1_500);
    assert_eq!((recorded.width, recorded.height), (1920, 1080));
    assert!(recorded.system_audio);
    assert_eq!(recorded.reason, StopReason::Requested);
    assert!(recorded.size <= MAX_BYTES);

    let bytes = blobs.read("@a/rec", recorded.blob, 0, None).expect("mp4 bytes");
    assert_eq!(bytes.len() as u64, recorded.size);
    let boxes = parse_mp4_boxes(&bytes);
    assert_eq!(&boxes[..2], &[*b"ftyp", *b"moov"]);
    assert!(boxes.contains(b"moof"));
    assert!(boxes.contains(b"mdat"));
}

#[test]
fn unsupported_platform_and_unsupported_system_audio_never_pretend_to_succeed() {
    let (dir, _blobs, backend, recorder) = setup("screen-record-unsupported");

    backend.unsupported.store(true, Ordering::SeqCst);
    let err = recorder
        .start("@a/rec", Start::new(Target::Window("12".into())))
        .expect_err("platform unsupported");
    assert_eq!(err.code, Code::Unsupported);
    assert_eq!(recorder.active_count(), 0);

    backend.unsupported.store(false, Ordering::SeqCst);
    backend.audio_unsupported.store(true, Ordering::SeqCst);
    let audio_err = recorder
        .start(
            "@a/rec",
            Start::new(Target::Window("12".into())).with_system_audio(true),
        )
        .expect_err("audio unsupported");
    assert_eq!(audio_err.code, Code::Unsupported);
    assert_eq!(recorder.active_count(), 0);
    let leftover = fs::read_dir(dir.join("recordings")).map_or(0, Iterator::count);
    assert_eq!(leftover, 0);

    let video_only = recorder
        .start("@a/rec", Start::new(Target::Window("12".into())))
        .expect("video-only succeeds");
    assert!(!video_only.system_audio);
    assert!(recorder.cancel("@a/rec", Cancel::new(video_only.id)).unwrap());
    assert_eq!(backend.active_streams.load(Ordering::SeqCst), 0);
    assert_eq!(
        fs::read_dir(dir.join("recordings")).map_or(0, Iterator::count),
        0
    );
}

#[test]
fn plugin_disabled_mid_recording_stops_capture_and_removes_temp_files() {
    let (dir, _blobs, backend, recorder) = setup("screen-record-release");

    let first = recorder
        .start("@a/one", Start::new(Target::Window("10".into())))
        .expect("first");
    let second = recorder
        .start("@a/two", Start::new(Target::Window("20".into())))
        .expect("second");
    assert_eq!(backend.active_streams.load(Ordering::SeqCst), 2);

    recorder.release("@a/one");
    assert_eq!(backend.active_streams.load(Ordering::SeqCst), 1);
    assert_eq!(recorder.status("@a/one"), None);
    assert_eq!(
        recorder
            .stop("@a/one", Stop::new(first.id))
            .unwrap_err()
            .code,
        Code::NotFound
    );

    let rec2 = recorder
        .stop("@a/two", Stop::new(second.id))
        .expect("second still stops cleanly");
    assert_eq!(rec2.id, second.id);
    assert_eq!(backend.active_streams.load(Ordering::SeqCst), 0);
    assert_eq!(
        fs::read_dir(dir.join("recordings")).map_or(0, Iterator::count),
        0
    );
}

#[test]
fn abnormal_termination_leaves_already_flushed_fmp4_fragments_openable_on_disk() {
    let dir = TestDir::new("screen-record-crash-recovery");
    let rec_dir = dir.join("recordings");
    let data = dir.join("data");
    let places = Places::new(Arc::new(move |plugin: &str| data.join(plugin)), silent());
    let blobs = Blobs::new(dir.join("blobs"), places);
    let backend = Arc::new(MockBackend::new());
    let recorder = ScreenRecorder::new(Arc::clone(&backend) as _, rec_dir.clone(), blobs);

    let _started = recorder
        .start("@a/crash", Start::new(Target::Window("99".into())))
        .expect("started");
    let session = backend.latest();
    session.push_fragment(1_000);
    session.push_fragment(1_000);
    let written_path = session.path.clone();

    mem::forget(session);
    mem::forget(recorder);
    mem::forget(backend);

    let surviving = fs::read(&written_path).expect("named fMP4 survives abnormal exit");
    let boxes = parse_mp4_boxes(&surviving);
    assert_eq!(
        boxes,
        vec![*b"ftyp", *b"moov", *b"moof", *b"mdat", *b"moof", *b"mdat"]
    );
}

#[test]
fn sleep_and_auto_end_finalize_recording_and_preserve_delivered_blobs() {
    let (_dir, blobs, backend, recorder) = setup("screen-record-auto-end");
    let sleep_trigger: Arc<Mutex<Option<SleepCallback>>> = Arc::new(Mutex::new(None));
    let slot = Arc::clone(&sleep_trigger);
    let recorder = recorder.with_sleep_watch(Arc::new(move |cb: SleepCallback| {
        *slot.lock().unwrap() = Some(cb);
        let clear = Arc::clone(&slot);
        Ok(Subscription::new(move || {
            *clear.lock().unwrap() = None;
        }))
    }));

    let (ended_out, ended_rx) = collect_out::<Ended>();
    let mut flow = recorder.watch_ended("@a/rec", ended_out);
    assert!(begin(&mut flow).is_pending());

    let s1 = recorder
        .start("@a/rec", Start::new(Target::Window("1".into())))
        .expect("s1");
    backend.latest().push_fragment(800);
    let sleep_cb = sleep_trigger
        .lock()
        .unwrap()
        .as_ref()
        .expect("sleep watched while recording")
        .as_ref() as *const dyn Fn();
    let _ = sleep_cb;
    recorder.handle_sleep();

    let event = ended_rx.recv_timeout(Duration::from_secs(3)).expect("ended event");
    assert_eq!(event.id, s1.id);
    assert_eq!(event.reason, StopReason::Sleep);
    let first_blob = event.recorded.expect("recorded on sleep").blob;
    let until = Instant::now() + Duration::from_secs(2);
    while sleep_trigger.lock().unwrap().is_some() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(
        sleep_trigger.lock().unwrap().is_none(),
        "sleep watch unsubscribed when idle"
    );

    let s2 = recorder
        .start("@a/rec", Start::new(Target::Window("2".into())))
        .expect("s2");
    assert!(
        blobs.size("@a/rec", first_blob).is_ok(),
        "delivered blob stays owned by plugin across subsequent start"
    );
    backend
        .latest()
        .trigger_end(StopReason::TargetLost, None);
    let event2 = ended_rx.recv_timeout(Duration::from_secs(3)).expect("target lost");
    assert_eq!(event2.id, s2.id);
    assert_eq!(event2.reason, StopReason::TargetLost);
    let claimed = recorder.stop("@a/rec", Stop::new(s2.id)).expect("stop returns auto-finished once");
    assert_eq!(claimed.reason, StopReason::TargetLost);
}

#[test]
fn format_pacer_timeline_and_limits_keep_even_dimensions_and_deduct_pauses() {
    assert_eq!(even(1), 2);
    assert_eq!(even(1921), 1920);
    assert_eq!(fit(7680, 4320), (4096, 2304));

    let mut pacer = Pacer::new(10);
    let step = TICKS_PER_SECOND / 10;
    pacer.push("f1", 100 * step);
    assert_eq!(pacer.next(100 * step), Step::Write("f1", 0));
    assert!(matches!(pacer.next(102 * step), Step::Wait(_)));
    assert_eq!(pacer.next(103 * step), Step::Repeat("f1", step));

    pacer.pause(104 * step);
    pacer.push("ignored", 108 * step);
    pacer.resume(114 * step);
    pacer.push("f2", 115 * step);
    assert_eq!(pacer.next(115 * step), Step::Write("f2", 5 * step));
    assert_eq!(pacer.elapsed_ms(115 * step), 500);

    let mut timeline = Timeline::default();
    assert_eq!(timeline.video(10 * NANOS_PER_SECOND), Some(10 * NANOS_PER_SECOND));
    timeline.pause(12 * NANOS_PER_SECOND);
    assert_eq!(timeline.video(14 * NANOS_PER_SECOND), None);
    timeline.resume(17 * NANOS_PER_SECOND);
    assert_eq!(timeline.video(18 * NANOS_PER_SECOND), Some(15 * NANOS_PER_SECOND));
    assert_eq!(timeline.duration_ms(18 * NANOS_PER_SECOND), 3_000);

    let mut watch = LimitWatch::new(10, Some((1920, 1080)));
    assert_eq!(
        watch.check(0, 10_000, || 0, || Some((1920, 1080)), || Some(KEEP_FREE_BYTES)),
        Some(StopReason::MaxDuration)
    );
    let mut watch = LimitWatch::new(60, Some((1920, 1080)));
    assert_eq!(
        watch.check(0, 100, || SOFT_MAX_BYTES, || Some((1920, 1080)), || Some(KEEP_FREE_BYTES)),
        Some(StopReason::MaxSize)
    );
    assert_eq!(
        watch.check(
            CHECK_EVERY_TICKS,
            200,
            || 100,
            || Some((1920, 1080)),
            || Some(KEEP_FREE_BYTES - 1),
        ),
        Some(StopReason::DiskFull)
    );
}

#[test]
fn timeline_guarantees_strictly_increasing_pts_across_out_of_order_pause_and_resume() {
    let mut timeline = Timeline::default();
    let s = NANOS_PER_SECOND;
    let off0 = timeline.video(10 * s).expect("first frame");
    assert_eq!(10 * s - off0, 0);

    let off1 = timeline.video(12 * s + 5_000_000).expect("second frame");
    let pts1 = (12 * s + 5_000_000) - off1;
    assert_eq!(pts1, 2 * s + 5_000_000);

    timeline.pause(12 * s);
    timeline.resume(20 * s);

    assert_eq!(
        timeline.video(20 * s - 1),
        None,
        "frames captured before resume must be dropped"
    );
    let off2 = timeline.video(20 * s + 2_000_000).expect("resumed frame");
    let pts2 = (20 * s + 2_000_000) - off2;
    assert!(
        pts2 > pts1,
        "PTS after pause/resume must strictly exceed previous PTS ({pts2} <= {pts1})"
    );

    let mut exact = Timeline::default();
    let e0 = exact.video(10 * s).unwrap();
    assert_eq!(10 * s - e0, 0);
    let e1 = exact.video(12 * s).unwrap();
    assert_eq!(12 * s - e1, 2 * s);
    exact.pause(12 * s);
    exact.resume(20 * s);
    assert_eq!(
        exact.video(20 * s),
        None,
        "frame with identical output PTS at exact resume timestamp must be skipped"
    );
    let e2 = exact.video(20 * s + 1).expect("strictly newer frame accepted");
    assert_eq!((20 * s + 1) - e2, 2 * s + 1);
}

#[test]
fn pacer_and_audio_assembler_trim_pre_video_audio_and_reject_stale_post_resume_packets() {
    let mut pacer = Pacer::new(30);
    let mut audio = AudioAssembler::default();
    let origin = 10 * TICKS_PER_SECOND;
    let ten_ms = TICKS_PER_SECOND / 100;

    assert_eq!(pacer.timeline(origin - 30 * ten_ms), None);
    pacer.push("v0", origin);

    let early_ticks = pacer.timeline(origin - 30 * ten_ms).expect("negative pre-origin offset");
    assert!(early_ticks < 0);
    audio.push(early_ticks, &[-1.0f32; 480 * 2]);

    let mut straddling = vec![-1.0f32; 240 * 2];
    straddling.extend(std::iter::repeat_n(0.5f32, 240 * 2));
    let straddle_ticks = pacer.timeline(origin - ten_ms / 2).unwrap();
    audio.push(straddle_ticks, &straddling);

    let active_ticks = pacer.timeline(origin + ten_ms / 2).unwrap();
    audio.push(active_ticks, &[0.75f32; 480 * 2]);

    let (chunk, start_ticks, dur_ticks) = audio
        .take_until(audio_frames_at(2 * ten_ms))
        .expect("aligned audio");
    assert_eq!(start_ticks, 0);
    assert!(dur_ticks > 0);
    assert_eq!(chunk.len(), (240 + 480) * 2);
    assert!(chunk[..240 * 2].iter().all(|&v| (v - 0.5).abs() < f32::EPSILON));
    assert!(chunk[240 * 2..].iter().all(|&v| (v - 0.75).abs() < f32::EPSILON));

    pacer.pause(origin + 5 * ten_ms);
    pacer.resume(origin + 105 * ten_ms);
    assert_eq!(pacer.timeline(origin + 104 * ten_ms), None);
    pacer.push("stale", origin + 104 * ten_ms);
    assert!(matches!(pacer.next(origin + 105 * ten_ms), Step::Wait(_)));
}

#[test]
fn late_ended_event_after_stop_is_ignored_and_concurrent_stop_cancel_never_returns_deleted_blob() {
    struct GatedBackend {
        enter_tx: mpsc::SyncSender<()>,
        proceed_rx: Mutex<Option<mpsc::Receiver<()>>>,
    }

    struct GatedSession {
        file: Mutex<Option<File>>,
        enter_tx: mpsc::SyncSender<()>,
        proceed_rx: Mutex<Option<mpsc::Receiver<()>>>,
    }

    impl SessionControl for GatedSession {
        fn set_paused(&self, _: bool) -> Result<u64> {
            Ok(0)
        }
        fn is_paused(&self) -> bool {
            false
        }
        fn elapsed_ms(&self) -> u64 {
            500
        }
        fn finalize(&self) -> Result<Finalized> {
            if let Some(mut f) = self.file.lock().unwrap().take() {
                f.write_all(&fmp4_media_fragment(1)).unwrap();
                f.flush().unwrap();
            }
            let _ = self.enter_tx.try_send(());
            if let Some(rx) = self.proceed_rx.lock().unwrap().take() {
                let _ = rx.recv_timeout(Duration::from_secs(2));
            }
            Ok(Finalized { duration_ms: 500 })
        }
        fn abort(&self) {
            let _ = self.file.lock().unwrap().take();
        }
    }

    impl Backend for GatedBackend {
        fn open(&self, spec: SessionSpec, _sink: EventSink) -> Result<OpenedSession> {
            let mut file = File::create(&spec.path).unwrap();
            file.write_all(&fmp4_init_segment()).unwrap();
            file.flush().unwrap();
            Ok(OpenedSession {
                width: 640,
                height: 360,
                system_audio: false,
                control: Arc::new(GatedSession {
                    file: Mutex::new(Some(file)),
                    enter_tx: self.enter_tx.clone(),
                    proceed_rx: Mutex::new(self.proceed_rx.lock().unwrap().take()),
                }),
            })
        }
    }

    let (_dir, blobs, backend, recorder) = setup("screen-record-late-end");
    let first = recorder
        .start("@a/rec", Start::new(Target::Window("1".into())))
        .expect("started");
    let first_session = backend.latest();
    first_session.push_fragment(500);
    let stopped = recorder.stop("@a/rec", Stop::new(first.id)).expect("stopped");
    first_session.trigger_end(StopReason::TargetLost, None);

    let second = recorder
        .start("@a/rec", Start::new(Target::Window("2".into())))
        .expect("second");
    assert_eq!(
        recorder.status("@a/rec"),
        Some(Progress::new(second.id, 0, false))
    );
    assert!(blobs.size("@a/rec", stopped.blob).is_ok());
    assert!(recorder.cancel("@a/rec", Cancel::new(second.id)).unwrap());

    let dir2 = TestDir::new("screen-record-stop-cancel-race");
    let data2 = dir2.join("data");
    let places2 = Places::new(Arc::new(move |plugin: &str| data2.join(plugin)), silent());
    let blobs2 = Blobs::new(dir2.join("blobs"), places2);
    let (enter_tx, enter_rx) = mpsc::sync_channel(1);
    let (proceed_tx, proceed_rx) = mpsc::sync_channel(1);
    let gated = Arc::new(GatedBackend {
        enter_tx,
        proceed_rx: Mutex::new(Some(proceed_rx)),
    });
    let rec2 = ScreenRecorder::new(gated, dir2.join("recordings"), blobs2.clone());
    let started = rec2
        .start("@a/race", Start::new(Target::Window("3".into())))
        .expect("race start");
    let rec_stop = rec2.clone();
    let stop_handle = std::thread::spawn(move || rec_stop.stop("@a/race", Stop::new(started.id)));
    enter_rx.recv_timeout(Duration::from_secs(2)).unwrap();

    let rec_cancel = rec2.clone();
    let cancel_handle =
        std::thread::spawn(move || rec_cancel.cancel("@a/race", Cancel::new(started.id)));
    std::thread::sleep(Duration::from_millis(20));
    let _ = proceed_tx.send(());

    let stop_res = stop_handle.join().unwrap();
    let cancel_res = cancel_handle.join().unwrap().unwrap();
    match stop_res {
        Ok(recorded) => {
            assert!(!cancel_res);
            assert!(blobs2.size("@a/race", recorded.blob).is_ok());
        }
        Err(err) => {
            assert_eq!(err.code, Code::Gone);
            assert!(cancel_res);
        }
    }

    {
        use fuyu_system_capture::record::Recorded;

        use super::state::{FinishedEntry, Finishing, Handout};

        let blob = blobs2
            .put("@a/finishing-race", fmp4_init_segment())
            .expect("finishing blob");
        let recorded = Recorded::new(88, blob, 64, 500, (640, 360), StopReason::MaxDuration);
        let finishing = Finishing::new(Arc::new(AtomicBool::new(false)));
        rec2.lock()
            .finishing
            .insert(("@a/finishing-race".to_owned(), 88), Arc::clone(&finishing));

        let (entered_tx, entered_rx) = mpsc::sync_channel(1);
        let stop_rec = rec2.clone();
        let waiter = std::thread::spawn(move || {
            let _ = entered_tx.send(());
            stop_rec.stop("@a/finishing-race", Stop::new(88))
        });
        entered_rx.recv_timeout(Duration::from_secs(2)).unwrap();
        std::thread::sleep(Duration::from_millis(20));

        {
            let mut state = rec2.lock();
            state.finishing.remove(&("@a/finishing-race".to_owned(), 88));
            state.finished.insert(
                "@a/finishing-race".to_owned(),
                FinishedEntry {
                    recorded,
                    handout: Handout::Delivering,
                },
            );
        }
        assert!(rec2.cancel("@a/finishing-race", Cancel::new(88)).unwrap());
        assert!(blobs2.size("@a/finishing-race", blob).is_err());

        finishing.complete(Ok(recorded));
        let err = waiter
            .join()
            .unwrap()
            .expect_err("stop must not return a blob already deleted by cancel");
        assert!(matches!(err.code, Code::NotFound | Code::Gone));
    }
}

#[cfg(target_os = "macos")]
#[test]
fn macos_fragmented_writer_flushes_real_h264_and_aac_segments_across_pause_resume() {
    use std::ptr::{null, null_mut};

    use super::mac::{
        objc::{
            AudioStreamBasicDescription, CMAudioFormatDescriptionCreate,
            CMAudioSampleBufferCreateReadyWithPacketDescriptions,
            CMBlockBufferCreateWithMemoryBlock, CMBlockBufferReplaceDataBytes, CMSampleTimingInfo,
            CMTime, CfOwned, Pool, Ref,
        },
        writer::{Appended, FragmentedWriter, VideoSpec},
    };

    #[link(name = "CoreVideo", kind = "framework")]
    unsafe extern "C" {
        fn CVPixelBufferCreate(
            allocator: Ref,
            width: usize,
            height: usize,
            pixel_format: u32,
            attrs: Ref,
            out: *mut Ref,
        ) -> i32;
    }

    #[link(name = "CoreMedia", kind = "framework")]
    unsafe extern "C" {
        fn CMVideoFormatDescriptionCreateForImageBuffer(
            allocator: Ref,
            image_buffer: Ref,
            out: *mut Ref,
        ) -> i32;
        fn CMSampleBufferCreateReadyWithImageBuffer(
            allocator: Ref,
            image_buffer: Ref,
            format_description: Ref,
            sample_timing: *const CMSampleTimingInfo,
            out: *mut Ref,
        ) -> i32;
    }

    fn make_video_frame(width: usize, height: usize, pts_nanos: i64) -> CfOwned {
        let mut pix: Ref = null();
        assert_eq!(
            unsafe { CVPixelBufferCreate(null(), width, height, 0x4247_5241, null(), &mut pix) },
            0
        );
        let pix = CfOwned::from_create(pix).expect("pixel buffer");
        let mut desc: Ref = null();
        assert_eq!(
            unsafe { CMVideoFormatDescriptionCreateForImageBuffer(null(), pix.0, &mut desc) },
            0
        );
        let desc = CfOwned::from_create(desc).expect("video format desc");
        let timing = CMSampleTimingInfo {
            duration: CMTime::make(1, 30),
            presentation_time_stamp: CMTime::make(pts_nanos, 1_000_000_000),
            decode_time_stamp: CMTime::default(),
        };
        let mut sbuf: Ref = null();
        assert_eq!(
            unsafe {
                CMSampleBufferCreateReadyWithImageBuffer(null(), pix.0, desc.0, &timing, &mut sbuf)
            },
            0
        );
        CfOwned::from_create(sbuf).expect("video sample buffer")
    }

    fn make_pcm_packet(frames: usize, pts_nanos: i64) -> CfOwned {
        let asbd = AudioStreamBasicDescription {
            sample_rate: 48_000.0,
            format_id: 0x6C70_636D,
            format_flags: 1 | (1 << 3),
            bytes_per_packet: 8,
            frames_per_packet: 1,
            bytes_per_frame: 8,
            channels_per_frame: 2,
            bits_per_channel: 32,
            reserved: 0,
        };
        let mut fmt: Ref = null();
        assert_eq!(
            unsafe {
                CMAudioFormatDescriptionCreate(null(), &asbd, 0, null(), 0, null(), null(), &mut fmt)
            },
            0
        );
        let fmt = CfOwned::from_create(fmt).expect("audio format");
        let samples = vec![0.05f32; frames * 2];
        let byte_len = samples.len() * size_of::<f32>();
        let mut block: Ref = null();
        assert_eq!(
            unsafe {
                CMBlockBufferCreateWithMemoryBlock(
                    null(),
                    null_mut(),
                    byte_len,
                    null(),
                    null(),
                    0,
                    byte_len,
                    0,
                    &mut block,
                )
            },
            0
        );
        let block = CfOwned::from_create(block).expect("block buffer");
        assert_eq!(
            unsafe {
                CMBlockBufferReplaceDataBytes(samples.as_ptr().cast(), block.0, 0, byte_len)
            },
            0
        );
        let mut sbuf: Ref = null();
        assert_eq!(
            unsafe {
                CMAudioSampleBufferCreateReadyWithPacketDescriptions(
                    null(),
                    block.0,
                    fmt.0,
                    frames as isize,
                    CMTime::make(pts_nanos, 1_000_000_000),
                    null(),
                    &mut sbuf,
                )
            },
            0
        );
        CfOwned::from_create(sbuf).expect("audio sample buffer")
    }

    let _pool = Pool::enter();
    let dir = TestDir::new("macos-fmp4-writer");
    let mp4_path = dir.join("live.mp4");
    let spec = VideoSpec {
        width: 128,
        height: 72,
        fps: 30,
        bitrate: 2_000_000,
    };
    let mut writer =
        FragmentedWriter::create(&mp4_path, &spec, true).expect("AVAssetWriter opens");
    let mut timeline = Timeline::default();
    let base = 10 * NANOS_PER_SECOND;
    let frame_step = NANOS_PER_SECOND / 30;

    let push_frame = |writer: &mut FragmentedWriter, timeline: &mut Timeline, stamp: i64| {
        if let Some(offset) = timeline.video(stamp) {
            let deadline = Instant::now() + Duration::from_millis(250);
            loop {
                let v = make_video_frame(128, 72, stamp);
                let status = writer.append_video(v.0, offset);
                assert_ne!(status, Appended::Failed);
                if status == Appended::Written || Instant::now() >= deadline {
                    break;
                }
                std::thread::sleep(Duration::from_millis(2));
            }
        }
        if let Some(offset) = timeline.audio(stamp) {
            let deadline = Instant::now() + Duration::from_millis(250);
            loop {
                let a = make_pcm_packet(1600, stamp);
                let status = writer.append_audio(a.0, offset, stamp);
                assert_ne!(status, Appended::Failed);
                if status == Appended::Written || Instant::now() >= deadline {
                    break;
                }
                std::thread::sleep(Duration::from_millis(2));
            }
        }
        std::thread::sleep(Duration::from_millis(2));
    };

    for i in 0..45 {
        push_frame(&mut writer, &mut timeline, base + i * frame_step);
    }

    let pause_at = base + 44 * frame_step + 5_000_000;
    timeline.pause(pause_at);
    let resume_at = pause_at + 5 * NANOS_PER_SECOND;
    timeline.resume(resume_at);

    for i in 0..35 {
        push_frame(&mut writer, &mut timeline, resume_at + i * frame_step);
    }

    let live_until = Instant::now() + Duration::from_secs(3);
    while writer.bytes_written() == 0 && Instant::now() < live_until {
        std::thread::sleep(Duration::from_millis(20));
    }
    let mid_bytes = fs::read(&mp4_path).expect("mid-recording file exists");
    let mid_boxes = parse_mp4_boxes(&mid_bytes);
    assert!(
        mid_boxes.starts_with(&[*b"ftyp", *b"moov"]),
        "init segment flushed while still recording: {mid_boxes:?}"
    );

    let end_stamp = resume_at + 35 * frame_step;
    writer
        .finish(timeline.duration_nanos(end_stamp))
        .expect("AVAssetWriter finishes cleanly");
    let final_bytes = fs::read(&mp4_path).expect("final MP4");
    let final_boxes = parse_mp4_boxes(&final_bytes);
    assert!(final_boxes.starts_with(&[*b"ftyp", *b"moov"]));
    assert!(final_boxes.contains(b"moof"));
    assert!(final_boxes.contains(b"mdat"));
}
