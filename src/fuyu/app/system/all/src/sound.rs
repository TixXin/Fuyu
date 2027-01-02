use std::sync::Arc;

use app_kernel::Kernel;
use app_system_base::{
    Error,
    blob::Blobs,
    contract::Out,
    place::DataDir,
    reply::owner,
    subscription::Subscription,
};
use app_system_sound::{
    audio::{Audio, AudioService, System},
    record::{Backend, RecordService, Recorder, SleepCallback, SleepWatch, System as RecordSystem},
};
use fuyu_system_machine::power::PowerV1;
use fuyu_system_sound::{audio::AudioV1, record::AudioRecordV1};

use crate::{levels::Levels, places::places};

pub fn sound(kernel: &Kernel, levels: &Levels) -> Result<Arc<Audio>, String> {
    register(kernel, levels, Audio::new(Arc::new(System)))
}

pub fn sound_in(
    kernel: &Kernel,
    levels: &Levels,
    data_dir: DataDir,
) -> Result<Arc<Audio>, String> {
    let audio = Audio::new(Arc::new(System)).with_places(places(kernel, data_dir));
    register(kernel, levels, audio)
}

pub fn record(kernel: &Arc<Kernel>, blobs: Blobs) -> Result<Recorder, String> {
    register_record(kernel, blobs, Arc::new(RecordSystem))
}

fn sleep_watch(kernel: &Arc<Kernel>) -> Arc<dyn SleepWatch> {
    let weak = Arc::downgrade(kernel);
    Arc::new(move |on_sleep: SleepCallback| {
        let Some(kernel) = weak.upgrade() else {
            return Err(Error::gone("kernel closed"));
        };
        let listening = kernel
            .listen(PowerV1::sleep(), &(), move |()| on_sleep())
            .map_err(|failure| Error::failed(failure.message))?;
        Ok(Subscription::new(move || drop(listening)))
    })
}

fn register_record(
    kernel: &Arc<Kernel>,
    blobs: Blobs,
    backend: Arc<dyn Backend>,
) -> Result<Recorder, String> {
    let recorder = Recorder::new(backend, blobs).with_sleep_watch(sleep_watch(kernel));
    let released = recorder.clone();
    let run_ended = recorder.clone();
    let served = recorder.clone();
    kernel.system(
        "audio-record",
        move |plugin| released.release(plugin),
        move |ctx| {
            ctx.run_ended(move |plugin| run_ended.release(plugin));
            let levels = served.clone();
            let ended = served.clone();
            ctx.provide::<AudioRecordV1>(Arc::new(RecordService(served)))
                .own(AudioRecordV1::level(), move |caller, (), out| {
                    levels.watch_level(owner(&caller), out)
                })
                .own(AudioRecordV1::ended(), move |caller, (), out| {
                    ended.watch_ended(owner(&caller), out)
                });
            Ok(())
        },
    )?;
    Ok(recorder)
}

fn register(kernel: &Kernel, levels: &Levels, audio: Audio) -> Result<Arc<Audio>, String> {
    let audio = Arc::new(audio);
    let levels = levels.clone();
    let (released, served) = (Arc::clone(&audio), Arc::clone(&audio));
    kernel.system(
        "sound",
        move |plugin| released.release(plugin),
        move |ctx| {
            let outputs = Arc::clone(&served);
            ctx.provide::<AudioV1>(Arc::new(AudioService(Arc::clone(&served))))
                .state(AudioV1::volume(), move |_, (), out| {
                    served.watch(Out::new(levels.heard(out.into_parts())))
                })
                .by_user()
                .state(AudioV1::outputs(), move |_, (), out| {
                    outputs.watch_outputs(out)
                })
                .by_user();
            Ok(())
        },
    )?;
    Ok(audio)
}

#[cfg(test)]
mod tests {
    use std::{
        sync::{
            Mutex,
            atomic::{AtomicBool, AtomicUsize, Ordering},
        },
        time::{Duration, Instant},
    };

    use app_system_base::{Code, Result as SysResult, test_dir::TestDir};
    use app_system_sound::record::{CaptureEvent, SampleSink};
    use fuyu_system_base::{Caller, blob::BlobV1, blob::Id};
    use fuyu_system_sound::record::{Start, Stop, StopReason};

    use super::*;
    use crate::{
        base_tests::{QuietRunner, install_quiet, kernel, kernel_with},
        blob,
    };

    struct MockMic {
        unsupported: AtomicBool,
        streams: Arc<AtomicUsize>,
        samples: Mutex<Vec<f32>>,
    }

    impl MockMic {
        fn new(unsupported: bool) -> Self {
            Self {
                unsupported: AtomicBool::new(unsupported),
                streams: Arc::new(AtomicUsize::new(0)),
                samples: Mutex::new(vec![0.25; 1_600]),
            }
        }
    }

    impl Backend for MockMic {
        fn open(&self, mut sink: SampleSink) -> SysResult<Subscription> {
            if self.unsupported.load(Ordering::SeqCst) {
                return Err(Error::unsupported("unsupported platform"));
            }
            self.streams.fetch_add(1, Ordering::SeqCst);
            let active = Arc::clone(&self.streams);
            let chunk = self.samples.lock().unwrap().clone();
            let _ = sink(CaptureEvent::Samples {
                rate: 16_000.0,
                channels: 1,
                samples: chunk,
            });
            Ok(Subscription::new(move || {
                active.fetch_sub(1, Ordering::SeqCst);
            }))
        }
    }

    #[test]
    fn record_registers_produces_wav_blob_handles_unsupported_and_releases() {
        let dir = TestDir::new("system-all-record");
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
        let mic = Arc::new(MockMic::new(false));
        let recorder = register_record(&kernel, blobs, Arc::clone(&mic) as _).expect("record");

        let service = kernel.service::<AudioRecordV1>();
        let caller = Caller::of(&Arc::from("@test/mic"));
        let started = runtime
            .block_on(service.start(caller.clone(), Start::new()))
            .expect("start");
        let recorded = runtime
            .block_on(service.stop(caller.clone(), Stop::new(started.id)))
            .expect("stop");
        assert_eq!(recorded.reason, StopReason::Requested);
        let size = runtime
            .block_on(
                kernel
                    .service::<BlobV1>()
                    .size(caller.clone(), Id::new(recorded.blob)),
            )
            .expect("blob size");
        assert_eq!(size, recorded.size);
        assert_eq!(size, 44 + 3_200);

        let second = runtime
            .block_on(service.start(caller.clone(), Start::new()))
            .expect("start second");
        assert_eq!(mic.streams.load(Ordering::SeqCst), 1);
        recorder.release("@test/mic");
        assert_eq!(mic.streams.load(Ordering::SeqCst), 0);
        let missing = runtime
            .block_on(service.stop(caller.clone(), Stop::new(second.id)))
            .expect_err("released");
        assert_eq!(missing.code, "not-found");

        mic.unsupported.store(true, Ordering::SeqCst);
        let unsupported = runtime
            .block_on(service.start(caller, Start::new()))
            .expect_err("unsupported");
        assert_eq!(unsupported.code, "unsupported");
    }

    #[test]
    fn active_recording_is_released_when_a_plugin_run_ends() {
        let dir = TestDir::new("system-all-record-run-ended");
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
        let mic = Arc::new(MockMic::new(false));
        let recorder = register_record(&kernel, blobs, Arc::clone(&mic) as _).expect("record");
        install_quiet(&dir, &runtime, &kernel, "@a/voice");

        recorder.start("@a/voice", Start::new()).expect("start");
        assert_eq!(mic.streams.load(Ordering::SeqCst), 1);
        assert_eq!(
            recorder.start("@a/voice", Start::new()).unwrap_err().code,
            Code::Busy
        );

        runner.lose_process();
        let until = Instant::now() + Duration::from_secs(5);
        loop {
            if mic.streams.load(Ordering::SeqCst) == 0
                && recorder.start("@a/voice", Start::new()).is_ok()
            {
                break;
            }
            assert!(
                Instant::now() < until,
                "microphone recording was not released on run_ended"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        recorder.release("@a/voice");
    }
}
