use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, SyncSender},
    },
    thread::{self, JoinHandle},
    time::Duration,
};

use app_system_base::{Error, Result};
use windows::Win32::{
    Media::Audio::{
        AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
        AUDCLNT_STREAMFLAGS_LOOPBACK, AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
        IAudioCaptureClient, IAudioClient, IAudioRenderClient, IMMDeviceEnumerator,
        MMDeviceEnumerator, WAVEFORMATEX, eConsole, eRender,
    },
    System::Com::{
        CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
        CoUninitialize,
    },
};

use super::video::VideoWriter;
use crate::record::format::{Pacer, TICKS_PER_SECOND};

pub(super) const AUDIO_SAMPLE_RATE: u32 = 48_000;
pub(super) const AUDIO_CHANNELS: u16 = 2;

const BUFFER_HNS: i64 = 2_000_000;
const WAVE_FORMAT_IEEE_FLOAT: u16 = 3;
const POLL_INTERVAL: Duration = Duration::from_millis(5);
const AUDIO_QUEUE_PACKETS: usize = 128;
const MAX_GAP_FRAMES: i64 = AUDIO_SAMPLE_RATE as i64 * 2;
const JITTER_FRAMES: i64 = (AUDIO_SAMPLE_RATE as i64 * 10) / 1_000;

struct ComGuard(bool);

impl ComGuard {
    fn enter() -> Self {
        Self(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok())
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() };
        }
    }
}

fn float_stereo_format() -> WAVEFORMATEX {
    let block = AUDIO_CHANNELS * 4;
    WAVEFORMATEX {
        wFormatTag: WAVE_FORMAT_IEEE_FLOAT,
        nChannels: AUDIO_CHANNELS,
        nSamplesPerSec: AUDIO_SAMPLE_RATE,
        nAvgBytesPerSec: AUDIO_SAMPLE_RATE * u32::from(block),
        nBlockAlign: block,
        wBitsPerSample: 32,
        cbSize: 0,
    }
}

struct SilenceRender {
    client: IAudioClient,
    render: IAudioRenderClient,
    size: u32,
}

impl SilenceRender {
    fn open(devices: &IMMDeviceEnumerator) -> windows::core::Result<Self> {
        let device = unsafe { devices.GetDefaultAudioEndpoint(eRender, eConsole) }?;
        let client: IAudioClient = unsafe { device.Activate(CLSCTX_ALL, None) }?;
        let mix = unsafe { client.GetMixFormat() }?;
        let initialized =
            unsafe { client.Initialize(AUDCLNT_SHAREMODE_SHARED, 0, BUFFER_HNS, 0, mix, None) };
        unsafe { CoTaskMemFree(Some(mix.cast())) };
        initialized?;
        let render: IAudioRenderClient = unsafe { client.GetService() }?;
        let size = unsafe { client.GetBufferSize() }?;
        let silence = Self {
            client,
            render,
            size,
        };
        silence.fill()?;
        unsafe { silence.client.Start() }?;
        Ok(silence)
    }

    fn fill(&self) -> windows::core::Result<()> {
        let free = self
            .size
            .saturating_sub(unsafe { self.client.GetCurrentPadding() }?);
        if free == 0 {
            return Ok(());
        }
        unsafe {
            let _ = self.render.GetBuffer(free)?;
            self.render
                .ReleaseBuffer(free, AUDCLNT_BUFFERFLAGS_SILENT.0 as u32)
        }
    }
}

impl Drop for SilenceRender {
    fn drop(&mut self) {
        let _ = unsafe { self.client.Stop() };
    }
}

struct LoopbackStream {
    client: IAudioClient,
    capture: IAudioCaptureClient,
    silence: SilenceRender,
}

impl LoopbackStream {
    fn open() -> windows::core::Result<Self> {
        let devices: IMMDeviceEnumerator =
            unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }?;
        let device = unsafe { devices.GetDefaultAudioEndpoint(eRender, eConsole) }?;
        let client: IAudioClient = unsafe { device.Activate(CLSCTX_ALL, None) }?;
        let format = float_stereo_format();
        let flags = AUDCLNT_STREAMFLAGS_LOOPBACK
            | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
            | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
        unsafe {
            client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                flags,
                BUFFER_HNS,
                0,
                &format,
                None,
            )
        }?;
        let capture: IAudioCaptureClient = unsafe { client.GetService() }?;
        let silence = SilenceRender::open(&devices)?;
        unsafe { client.Start() }?;
        Ok(Self {
            client,
            capture,
            silence,
        })
    }

    fn drain(&self, sender: &SyncSender<(Vec<f32>, i64)>) -> windows::core::Result<()> {
        self.silence.fill()?;
        while unsafe { self.capture.GetNextPacketSize() }? > 0 {
            let (mut data, mut frames, mut flags, mut qpc) =
                (std::ptr::null_mut(), 0u32, 0u32, 0u64);
            unsafe {
                self.capture.GetBuffer(
                    &mut data,
                    &mut frames,
                    &mut flags,
                    None,
                    Some(&mut qpc),
                )
            }?;
            let count = frames as usize * usize::from(AUDIO_CHANNELS);
            let silent = flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0;
            let samples = if silent || data.is_null() {
                vec![0.0; count]
            } else {
                unsafe { std::slice::from_raw_parts(data.cast::<f32>(), count) }.to_vec()
            };
            unsafe { self.capture.ReleaseBuffer(frames) }?;
            if frames > 0 {
                let _ = sender.try_send((samples, qpc as i64));
            }
        }
        Ok(())
    }
}

impl Drop for LoopbackStream {
    fn drop(&mut self) {
        let _ = unsafe { self.client.Stop() };
    }
}

pub(super) struct LoopbackAudio {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    packets: Receiver<(Vec<f32>, i64)>,
    written_frames: i64,
    buffer: Vec<f32>,
}

fn frames_at(ticks: i64) -> i64 {
    (i128::from(ticks) * i128::from(AUDIO_SAMPLE_RATE) / i128::from(TICKS_PER_SECOND)) as i64
}

fn ticks_at(frames: i64) -> i64 {
    (i128::from(frames) * i128::from(TICKS_PER_SECOND) / i128::from(AUDIO_SAMPLE_RATE)) as i64
}

impl LoopbackAudio {
    pub fn start() -> Result<Self> {
        let (packet_tx, packets) = mpsc::sync_channel(AUDIO_QUEUE_PACKETS);
        let (ready_tx, ready_rx) = mpsc::sync_channel(1);
        let stop = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&stop);

        let thread = thread::Builder::new()
            .name("fuyu-record-audio".into())
            .spawn(move || {
                let _com = ComGuard::enter();
                let mut stream = match LoopbackStream::open() {
                    Ok(opened) => {
                        let _ = ready_tx.send(Ok(()));
                        opened
                    }
                    Err(error) => {
                        let _ = ready_tx.send(Err(error.to_string()));
                        return;
                    }
                };
                while !flag.load(Ordering::Relaxed) {
                    if stream.drain(&packet_tx).is_err() {
                        match LoopbackStream::open() {
                            Ok(reopened) => stream = reopened,
                            Err(_) => break,
                        }
                    }
                    thread::sleep(POLL_INTERVAL);
                }
            })
            .map_err(|error| Error::failed(format!("cannot start audio loopback thread: {error}")))?;

        match ready_rx.recv() {
            Ok(Ok(())) => Ok(Self {
                stop,
                thread: Some(thread),
                packets,
                written_frames: 0,
                buffer: Vec::new(),
            }),
            Ok(Err(reason)) => {
                let _ = thread.join();
                Err(Error::unsupported(format!(
                    "system audio loopback is unavailable: {reason}"
                )))
            }
            Err(_) => {
                let _ = thread.join();
                Err(Error::unsupported("system audio loopback is unavailable"))
            }
        }
    }

    fn ingest<T: Clone>(&mut self, pacer: &Pacer<T>) {
        let ch = usize::from(AUDIO_CHANNELS);
        while let Ok((samples, qpc)) = self.packets.try_recv() {
            let Some(at_ticks) = pacer.timeline(qpc) else {
                continue;
            };
            let packet_frame = frames_at(at_ticks);
            let current_end = self.written_frames + (self.buffer.len() / ch) as i64;
            let gap = packet_frame - current_end;
            if gap > JITTER_FRAMES {
                let silence_frames = gap.min(MAX_GAP_FRAMES) as usize;
                self.buffer
                    .resize(self.buffer.len() + silence_frames * ch, 0.0);
            }
            self.buffer.extend_from_slice(&samples);
        }
    }

    fn flush_until(&mut self, target_frames: i64, writer: &VideoWriter) -> windows::core::Result<()> {
        if target_frames <= self.written_frames {
            return Ok(());
        }
        let ch = usize::from(AUDIO_CHANNELS);
        let needed_frames = (target_frames - self.written_frames) as usize;
        let available_frames = self.buffer.len() / ch;
        let take_frames = needed_frames.min(available_frames);
        if take_frames == 0 {
            return Ok(());
        }
        let sample_count = take_frames * ch;
        let start_ticks = ticks_at(self.written_frames);
        let end_ticks = ticks_at(self.written_frames + take_frames as i64);
        writer.write_audio(
            &self.buffer[..sample_count],
            start_ticks,
            (end_ticks - start_ticks).max(1),
        )?;
        self.buffer.drain(..sample_count);
        self.written_frames += take_frames as i64;
        Ok(())
    }

    pub fn pump<T: Clone>(
        &mut self,
        pacer: &Pacer<T>,
        writer: &VideoWriter,
        now_ticks: i64,
    ) -> windows::core::Result<()> {
        self.ingest(pacer);
        if let Some(clock_ticks) = pacer.timeline(now_ticks) {
            self.flush_until(frames_at(clock_ticks), writer)?;
        }
        Ok(())
    }

    pub fn finish<T: Clone>(
        mut self,
        pacer: &Pacer<T>,
        writer: &VideoWriter,
    ) -> windows::core::Result<()> {
        self.stop_thread();
        self.ingest(pacer);
        let end_frames = frames_at(pacer.duration_ticks());
        let ch = usize::from(AUDIO_CHANNELS);
        let current_end = self.written_frames + (self.buffer.len() / ch) as i64;
        if end_frames > current_end {
            let pad = (end_frames - current_end).min(MAX_GAP_FRAMES) as usize;
            self.buffer.resize(self.buffer.len() + pad * ch, 0.0);
        }
        self.flush_until(end_frames, writer)
    }

    fn stop_thread(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for LoopbackAudio {
    fn drop(&mut self) {
        self.stop_thread();
    }
}
