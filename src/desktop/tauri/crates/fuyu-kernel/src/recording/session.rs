use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TrySendError},
        Arc,
    },
    thread::JoinHandle,
    time::Duration,
};

use fuyu_platform::win32::{
    com::WinRtApartment,
    graphics_capture::{monitor_area, now, Gpu, GpuFrame, MonitorArea, MonitorCapture},
    video_writer::{VideoFormat, VideoWriter},
};

use super::{
    audio::Audio,
    early_stop::{self, EarlyStop, Watch, CHECK_EVERY},
    format,
    gif::{GifOutput, Rgba},
    pacing::{Pacer, Step, TICKS_PER_SECOND},
};

const QUEUE: usize = 6;
const AUDIO_TICK: i64 = TICKS_PER_SECOND / 100;

pub struct Options {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub high_quality: bool,
    pub system_audio: bool,
    pub microphone: bool,
    pub own_windows: bool,
    pub path: PathBuf,
    pub gif: Option<PathBuf>,
}

#[derive(Clone, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub path: String,
    pub width: u32,
    pub height: u32,
    pub seconds: f64,
    pub frames: u64,
    pub repeats: u64,
    pub dropped: u64,
    pub hardware: bool,
    pub system_audio: bool,
    pub microphone: bool,
    pub stopped: Option<EarlyStop>,
}

enum Message {
    Frame(GpuFrame, i64),
    Pause(bool),
    Stop,
}

#[derive(Clone, Copy, Default)]
struct Opened {
    microphone_missing: bool,
}

type Ready = mpsc::Sender<Result<Opened, String>>;

pub struct Recording {
    opened: Opened,
    control: SyncSender<Message>,
    thread: JoinHandle<Result<Summary, String>>,
    ended: Option<Receiver<()>>,
}

impl Recording {
    pub fn start(options: Options) -> Result<Self, String> {
        Self::spawn(move |frames, messages, ready| run(options, frames, messages, ready))
    }

    fn spawn<W>(work: W) -> Result<Self, String>
    where
        W: FnOnce(SyncSender<Message>, Receiver<Message>, Ready) -> Result<Summary, String> + Send + 'static,
    {
        let (control, messages) = mpsc::sync_channel(QUEUE);
        let (ready, started) = mpsc::channel();
        let (running, ended) = mpsc::channel::<()>();
        let frames = control.clone();
        let thread = std::thread::Builder::new()
            .name("fuyu-recording".into())
            .spawn(move || {
                let _running = running;
                work(frames, messages, ready)
            })
            .map_err(|error| error.to_string())?;
        match started.recv() {
            Ok(Ok(opened)) => Ok(Self { opened, control, thread, ended: Some(ended) }),
            Ok(Err(error)) => {
                let _ = thread.join();
                Err(error)
            }
            Err(_) => Err(thread.join().map_or_else(|_| "The recording thread stopped.".to_string(), |result| result.err().unwrap_or_default())),
        }
    }

    pub fn take_ended(&mut self) -> Option<Receiver<()>> {
        self.ended.take()
    }

    pub fn microphone_missing(&self) -> bool {
        self.opened.microphone_missing
    }

    pub fn pause(&self, paused: bool) {
        let _ = self.control.send(Message::Pause(paused));
    }

    pub fn stop(self) -> Result<Summary, String> {
        let _ = self.control.send(Message::Stop);
        self.thread.join().map_err(|_| "The recording thread crashed.".to_string())?
    }
}

struct Pipeline {
    area: MonitorArea,
    writer: VideoWriter,
    capture: MonitorCapture,
    audio: Audio,
    gif: Option<GifOutput<GpuFrame>>,
    summary: Summary,
    dropped: Arc<AtomicU64>,
}

fn gif_reader(gpu: &Gpu) -> impl FnMut(GpuFrame) -> Result<Rgba, String> + Send + 'static {
    let gpu = gpu.clone();
    move |frame| gpu.read_rgba(&frame).map(|(width, height, pixels)| Rgba { width, height, pixels }).map_err(|error| error.to_string())
}

fn open(options: &Options, frames: SyncSender<Message>) -> Result<Pipeline, String> {
    let gpu = Gpu::create().map_err(|error| format!("Could not open the graphics card: {error}"))?;
    let area = monitor_area(options.x, options.y, options.width, options.height).ok_or_else(|| "The area is not on a screen.".to_string())?;
    if area.width < 2 || area.height < 2 {
        return Err("The area is too small to record.".to_string());
    }
    let area = area.with_size(format::even(area.width), format::even(area.height));
    let input = (area.width, area.height);
    let output = format::fit(area.width, area.height);
    let video = VideoFormat { input, output, fps: options.fps, bitrate: format::bitrate(output.0, output.1, options.fps, options.high_quality) };
    let audio = Audio::start(options.system_audio, options.microphone);
    let with_audio = audio.is_on();
    let (writer, hardware) = match VideoWriter::create(&gpu, &options.path, &video, true, with_audio) {
        Ok(writer) => (writer, true),
        Err(_) => (VideoWriter::create(&gpu, &options.path, &video, false, with_audio).map_err(|error| format!("Could not start the video encoder: {error}"))?, false),
    };
    let gif = options.gif.clone().map(|path| GifOutput::start(path, TICKS_PER_SECOND, gif_reader(&gpu))).transpose()?;
    let dropped = Arc::new(AtomicU64::new(0));
    let counter = Arc::clone(&dropped);
    let interval = TICKS_PER_SECOND / i64::from(options.fps);
    let capture = MonitorCapture::start(&gpu, area, format::capture_buffers(options.fps), interval, true, move |frame, time| {
        if let Err(TrySendError::Full(_)) = frames.try_send(Message::Frame(frame, time)) {
            counter.fetch_add(1, Ordering::Relaxed);
        }
    })
    .map_err(|error| format!("Could not capture the screen: {error}"))?;
    let summary = Summary {
        path: options.gif.as_ref().unwrap_or(&options.path).display().to_string(),
        width: output.0,
        height: output.1,
        seconds: 0.0,
        frames: 0,
        repeats: 0,
        dropped: 0,
        hardware,
        system_audio: audio.system,
        microphone: audio.microphone,
        stopped: None,
    };
    Ok(Pipeline { area, writer, capture, audio, gif, summary, dropped })
}

fn outcome(encoded: Result<(), String>, finished: Result<(), String>, frames: u64) -> Result<(), String> {
    match (encoded, finished) {
        (Err(error), Ok(())) if frames > 0 => {
            eprintln!("the recording ended early and keeps what was written: {error}");
            Ok(())
        }
        (encoded, finished) => encoded.and(finished),
    }
}

fn run(options: Options, frames: SyncSender<Message>, messages: Receiver<Message>, ready: Ready) -> Result<Summary, String> {
    let _apartment = WinRtApartment::multithreaded().map_err(|error| error.to_string())?;
    let Pipeline { area, writer, capture, mut audio, mut gif, mut summary, dropped } = match open(&options, frames) {
        Ok(pipeline) => pipeline,
        Err(error) => {
            let _ = std::fs::remove_file(&options.path);
            if let Some(path) = &options.gif {
                let _ = std::fs::remove_file(path);
            }
            let _ = ready.send(Err(error.clone()));
            return Err(error);
        }
    };
    let _ = ready.send(Ok(Opened { microphone_missing: options.microphone && !summary.microphone }));
    let mut pacer: Pacer<GpuFrame> = Pacer::new(options.fps);
    let interval = pacer.interval();
    let tick = if audio.is_on() { AUDIO_TICK } else { CHECK_EVERY };
    let mut watch = Watch::new(area.screen_size());
    let result = loop {
        let clock = now();
        pacer.skip_sleep(clock);
        summary.stopped = watch.check(clock, || area.screen_size(), || early_stop::room(&options.path, options.gif.as_deref()));
        if summary.stopped.is_some() {
            break Ok(());
        }
        if let Err(error) = audio.pump(&pacer, &writer, clock) {
            break Err(format!("Could not encode the sound: {error}"));
        }
        match pacer.next(now()) {
            Step::Write(frame, stamp) => {
                if let Err(error) = writer.write(&frame, stamp, interval) {
                    break Err(format!("Could not encode the video: {error}"));
                }
                if let Some(gif) = &mut gif {
                    gif.offer(stamp, || Some(frame.clone()));
                }
                summary.frames += 1;
            }
            Step::Repeat(frame, stamp) => {
                if let Err(error) = writer.write(&frame, stamp, interval) {
                    break Err(format!("Could not encode the video: {error}"));
                }
                if let Some(gif) = &mut gif {
                    gif.offer(stamp, || Some(frame.clone()));
                }
                summary.repeats += 1;
            }
            Step::Wait(wait) => {
                let wait = wait.map_or(tick, |wait| wait.min(tick));
                let message = messages.recv_timeout(Duration::from_micros((wait.max(1) / 10) as u64));
                pacer.skip_sleep(now());
                match message {
                    Ok(Message::Frame(frame, time)) => pacer.push(frame, time),
                    Ok(Message::Pause(true)) => pacer.pause(now()),
                    Ok(Message::Pause(false)) => pacer.resume(now()),
                    Ok(Message::Stop) | Err(RecvTimeoutError::Disconnected) => break Ok(()),
                    Err(RecvTimeoutError::Timeout) => {}
                }
            }
        }
    };
    drop(capture);
    let result = result.and_then(|()| match pacer.finish() {
        Some((frame, stamp)) => {
            summary.frames += 1;
            if let Some(gif) = &mut gif {
                gif.offer(stamp, || Some(frame.clone()));
            }
            writer.write(&frame, stamp, interval).map_err(|error| format!("Could not encode the video: {error}"))
        }
        None => Ok(()),
    });
    let result = result.and_then(|()| audio.finish(&pacer, &writer).map_err(|error| format!("Could not encode the sound: {error}")));
    drop(audio);
    let finished = writer.finish().map_err(|error| format!("Could not finish the video file: {error}"));
    let result = outcome(result, finished, summary.frames);
    if let Some(gif) = gif {
        summary.dropped += gif.dropped;
        let encoded = gif.finish();
        let _ = std::fs::remove_file(&options.path);
        let gif_path = options.gif.as_ref().unwrap_or(&options.path);
        if let Err(error) = result.and(encoded) {
            let _ = std::fs::remove_file(gif_path);
            return Err(error);
        }
    } else {
        result?;
    }
    summary.seconds = pacer.duration() as f64 / TICKS_PER_SECOND as f64;
    summary.dropped += dropped.load(Ordering::Relaxed);
    Ok(summary)
}

#[cfg(test)]
mod tests {
    use std::{sync::mpsc::RecvTimeoutError, time::Duration};

    use super::{outcome, Message, Opened, Recording};

    #[test]
    fn a_recording_that_stops_by_itself_says_so_before_anyone_presses_stop() {
        let mut recording = Recording::spawn(|_, messages, ready| {
            let _ = ready.send(Ok(Opened::default()));
            let _ = messages.recv();
            Err("the encoder is gone".to_string())
        })
        .unwrap();
        assert!(!recording.microphone_missing());
        let ended = recording.take_ended().unwrap();
        assert_eq!(ended.recv_timeout(Duration::from_millis(20)), Err(RecvTimeoutError::Timeout));
        recording.control.send(Message::Pause(true)).unwrap();
        assert_eq!(ended.recv_timeout(Duration::from_secs(5)), Err(RecvTimeoutError::Disconnected));
        assert_eq!(recording.stop().unwrap_err(), "the encoder is gone");
    }

    #[test]
    fn a_recording_without_its_microphone_starts_and_says_so() {
        let recording = Recording::spawn(|_, messages, ready| {
            let _ = ready.send(Ok(Opened { microphone_missing: true }));
            let _ = messages.recv();
            Err("done".to_string())
        })
        .unwrap();
        assert!(recording.microphone_missing());
        assert!(recording.stop().is_err());
    }

    #[test]
    fn a_file_that_closed_cleanly_is_kept_even_when_the_recording_was_cut_short() {
        let failed = || Err("lost".to_string());
        assert_eq!(outcome(failed(), Ok(()), 12), Ok(()));
        assert_eq!(outcome(failed(), Ok(()), 0), failed());
        assert_eq!(outcome(failed(), Err("no index".to_string()), 12), failed());
        assert_eq!(outcome(Ok(()), failed(), 12), failed());
        assert_eq!(outcome(Ok(()), Ok(()), 12), Ok(()));
    }
}
