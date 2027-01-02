use std::{
    fs::File,
    io::Write,
    sync::{
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
        Mutex,
    },
    time::{Duration, Instant},
};

use app_system_base::{Code, Result as SysResult, place::DataDir, test_dir::TestDir};
use app_system_capture::record::{
    EventSink, Finalized, OpenedSession, RecordEvent, SessionControl, SessionSpec,
};
use fuyu_system_base::{
    Caller,
    blob::{BlobV1, Id},
};
use fuyu_system_capture::{
    record::{Pause, Start, Stop, StopReason, Target},
    screen::Rect,
};

use super::*;
use crate::{
    base_tests::{QuietRunner, install_quiet, kernel, kernel_with},
    blob,
};

struct StubControl {
    file: Mutex<Option<File>>,
    paused: AtomicBool,
    elapsed_ms: AtomicU64,
    active: Arc<AtomicUsize>,
}

impl SessionControl for StubControl {
    fn set_paused(&self, paused: bool) -> SysResult<u64> {
        self.paused.store(paused, Ordering::SeqCst);
        Ok(self.elapsed_ms.load(Ordering::SeqCst))
    }

    fn is_paused(&self) -> bool {
        self.paused.load(Ordering::SeqCst)
    }

    fn elapsed_ms(&self) -> u64 {
        self.elapsed_ms.load(Ordering::SeqCst)
    }

    fn finalize(&self) -> SysResult<Finalized> {
        if let Some(mut file) = self.file.lock().unwrap().take() {
            file.write_all(b"\x00\x00\x00\x10moof\x00\x00\x00\x01\x00\x00\x00\x04\x00\x00\x00\x10mdat01234567")
                .and_then(|()| file.flush())
                .map_err(|e| Error::failed(e.to_string()))?;
            self.active.fetch_sub(1, Ordering::SeqCst);
        }
        Ok(Finalized {
            duration_ms: self.elapsed_ms.load(Ordering::SeqCst),
        })
    }

    fn abort(&self) {
        if self.file.lock().unwrap().take().is_some() {
            self.active.fetch_sub(1, Ordering::SeqCst);
        }
    }
}

struct MockCaptureBackend {
    unsupported: AtomicBool,
    streams: Arc<AtomicUsize>,
}

impl MockCaptureBackend {
    fn new() -> Self {
        Self {
            unsupported: AtomicBool::new(false),
            streams: Arc::new(AtomicUsize::new(0)),
        }
    }
}

impl RecordBackend for MockCaptureBackend {
    fn open(&self, spec: SessionSpec, sink: EventSink) -> SysResult<OpenedSession> {
        if self.unsupported.load(Ordering::SeqCst) {
            return Err(Error::unsupported("screen recording unavailable"));
        }
        let mut file = File::create(&spec.path).map_err(|e| Error::failed(e.to_string()))?;
        file.write_all(b"\x00\x00\x00\x14ftypisom\x00\x00\x02\x00mp41\x00\x00\x00\x08moov")
            .and_then(|()| file.flush())
            .map_err(|e| Error::failed(e.to_string()))?;
        self.streams.fetch_add(1, Ordering::SeqCst);
        sink(RecordEvent::Progress { elapsed_ms: 1_200 });
        let control = Arc::new(StubControl {
            file: Mutex::new(Some(file)),
            paused: AtomicBool::new(false),
            elapsed_ms: AtomicU64::new(1_200),
            active: Arc::clone(&self.streams),
        });
        Ok(OpenedSession {
            width: 1280,
            height: 720,
            system_audio: spec.system_audio,
            control,
        })
    }
}

#[test]
fn screen_record_registers_delivers_mp4_blob_rejects_unsupported_and_releases() {
    let dir = TestDir::new("system-all-screen-record");
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_time()
        .build()
        .expect("a runtime");
    let kernel = Arc::new(kernel(&dir, &runtime));
    let root = dir.path().join("data");
    let folder = root.clone();
    let data_dir: DataDir = Arc::new(move |plugin: &str| folder.join(plugin));
    let blobs = blob(&kernel, root.join("blobs"), data_dir).expect("blobs");
    let backend = Arc::new(MockCaptureBackend::new());
    let recorder = register_screen_record(
        &kernel,
        root.join("recordings"),
        blobs,
        Arc::clone(&backend) as _,
    )
    .expect("screen-record");

    let service = kernel.service::<ScreenRecordV1>();
    let caller = Caller::of(&Arc::from("@test/screen"));
    let req = Start::new(Target::Region(Rect::new(0, 0, 1280, 720))).with_system_audio(true);
    let started = runtime
        .block_on(service.start(caller.clone(), req))
        .expect("start");
    let paused = runtime
        .block_on(service.pause(caller.clone(), Pause::new(started.id, true)))
        .expect("pause");
    assert!(paused.paused);
    assert_eq!(paused.elapsed_ms, 1_200);

    let recorded = runtime
        .block_on(service.stop(caller.clone(), Stop::new(started.id)))
        .expect("stop");
    assert_eq!(recorded.reason, StopReason::Requested);
    assert_eq!(recorded.duration_ms, 1_200);
    assert!(recorded.system_audio);

    let size = runtime
        .block_on(
            kernel
                .service::<BlobV1>()
                .size(caller.clone(), Id::new(recorded.blob)),
        )
        .expect("blob size");
    assert_eq!(size, recorded.size);
    assert!(size > 0);

    let second = runtime
        .block_on(service.start(
            caller.clone(),
            Start::new(Target::Window("7".into())),
        ))
        .expect("second");
    assert_eq!(backend.streams.load(Ordering::SeqCst), 1);
    recorder.release("@test/screen");
    assert_eq!(backend.streams.load(Ordering::SeqCst), 0);
    let missing = runtime
        .block_on(service.stop(caller.clone(), Stop::new(second.id)))
        .expect_err("released");
    assert_eq!(missing.code, "not-found");

    backend.unsupported.store(true, Ordering::SeqCst);
    let unsupported = runtime
        .block_on(service.start(caller, Start::new(Target::Window("7".into()))))
        .expect_err("unsupported");
    assert_eq!(unsupported.code, "unsupported");
}

#[test]
fn active_screen_recording_is_released_when_plugin_run_ends() {
    let dir = TestDir::new("system-all-screen-record-run-ended");
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_time()
        .build()
        .expect("a runtime");
    let runner = Arc::new(QuietRunner::default());
    let kernel = Arc::new(kernel_with(&dir, &runtime, runner.clone()));
    let root = dir.path().join("data");
    let folder = root.clone();
    let data_dir: DataDir = Arc::new(move |plugin: &str| folder.join(plugin));
    let blobs = blob(&kernel, root.join("blobs"), data_dir).expect("blobs");
    let backend = Arc::new(MockCaptureBackend::new());
    let recorder = register_screen_record(
        &kernel,
        root.join("recordings"),
        blobs,
        Arc::clone(&backend) as _,
    )
    .expect("screen-record");
    install_quiet(&dir, &runtime, &kernel, "@a/recorder");

    let ask = || Start::new(Target::Window("1".into()));
    recorder.start("@a/recorder", ask()).expect("start");
    assert_eq!(backend.streams.load(Ordering::SeqCst), 1);
    assert_eq!(recorder.start("@a/recorder", ask()).unwrap_err().code, Code::Busy);

    runner.lose_process();
    let until = Instant::now() + Duration::from_secs(5);
    loop {
        if backend.streams.load(Ordering::SeqCst) == 0 && recorder.start("@a/recorder", ask()).is_ok()
        {
            break;
        }
        assert!(
            Instant::now() < until,
            "screen recording was not released on run_ended"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    recorder.release("@a/recorder");
}
