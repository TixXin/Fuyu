use std::mem::size_of;

use windows::{
    Win32::{
        Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0},
        Media::Audio::{
            CALLBACK_EVENT, HWAVEOUT, WAVE_MAPPER, WAVEFORMATEX, WAVEHDR,
            WHDR_DONE, waveOutClose, waveOutOpen, waveOutPrepareHeader, waveOutReset,
            waveOutUnprepareHeader, waveOutWrite,
        },
        System::Threading::{CreateEventW, INFINITE, SetEvent, WaitForSingleObject},
    },
    core::PSTR,
};

use super::{Playback, wav::Pcm};

#[path = "win/frames.rs"]
mod frames;
use frames::{BUFFERS, Frames};

const PCM_TAG: u16 = 1;
const HEADER_SIZE: u32 = size_of::<WAVEHDR>() as u32;

pub struct Player {
    out: HWAVEOUT,
    frames: Frames,
    buffers: Vec<Buffer>,
    next: usize,
    pending: usize,
}

#[repr(C, align(8))]
struct Header(WAVEHDR);

struct Buffer {
    header: Box<Header>,
    samples: Vec<u8>,
}

impl Buffer {
    fn prepare(out: HWAVEOUT, size: usize) -> Result<Self, String> {
        let mut samples = vec![0; size];
        let mut header = Box::new(Header(WAVEHDR {
            lpData: PSTR(samples.as_mut_ptr()),
            dwBufferLength: u32::try_from(size).map_err(|_| "The buffer is too long.")?,
            ..WAVEHDR::default()
        }));
        check("waveOutPrepareHeader", unsafe {
            waveOutPrepareHeader(out, &mut header.0, HEADER_SIZE)
        })?;
        Ok(Self { header, samples })
    }

    fn done(&self) -> bool {
        let flags = unsafe { std::ptr::addr_of!(self.header.0.dwFlags).read_volatile() };
        flags & WHDR_DONE != 0
    }

    fn submit(&mut self, out: HWAVEOUT, frames: &mut Frames) -> Result<bool, String> {
        let written = frames.fill(&mut self.samples);
        if written == 0 {
            return Ok(false);
        }
        self.header.0.dwBufferLength = written as u32;
        self.header.0.dwFlags &= !WHDR_DONE;
        check("waveOutWrite", unsafe {
            waveOutWrite(out, &mut self.header.0, HEADER_SIZE)
        })?;
        Ok(true)
    }
}

unsafe impl Send for Player {}

impl Player {
    pub fn start(pcm: Pcm, playback: Playback, done: HANDLE) -> Result<Self, String> {
        let mut format = WAVEFORMATEX {
            wFormatTag: PCM_TAG,
            nChannels: pcm.channels,
            nSamplesPerSec: pcm.sample_rate,
            nAvgBytesPerSec: 0,
            nBlockAlign: pcm.block(),
            wBitsPerSample: pcm.bits,
            cbSize: 0,
        };
        let frames = Frames::new(pcm, playback)?;
        format.nAvgBytesPerSec = frames.bytes_per_second;
        let mut out = HWAVEOUT::default();
        check("waveOutOpen", unsafe {
            waveOutOpen(
                Some(&mut out),
                WAVE_MAPPER,
                &format,
                Some(done.0 as usize),
                None,
                CALLBACK_EVENT,
            )
        })?;
        let mut player = Self {
            out,
            frames,
            buffers: Vec::with_capacity(BUFFERS),
            next: 0,
            pending: 0,
        };
        for index in 0..BUFFERS {
            player.buffers.push(Buffer::prepare(out, player.frames.buffer_size)?);
            if !player.buffers[index].submit(out, &mut player.frames)? {
                break;
            }
            player.pending += 1;
        }
        Ok(player)
    }

    pub fn advance(&mut self) -> Result<bool, String> {
        for _ in 0..self.pending {
            let buffer = &mut self.buffers[self.next];
            if !buffer.done() {
                break;
            }
            if !buffer.submit(self.out, &mut self.frames)? {
                self.pending -= 1;
            }
            self.next = (self.next + 1) % self.buffers.len();
        }
        Ok(self.pending != 0)
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        unsafe {
            waveOutReset(self.out);
            for buffer in &mut self.buffers {
                waveOutUnprepareHeader(self.out, &mut buffer.header.0, HEADER_SIZE);
            }
            waveOutClose(self.out);
        }
    }
}

pub struct Signal(HANDLE);

unsafe impl Send for Signal {}
unsafe impl Sync for Signal {}

impl Signal {
    pub fn new() -> Result<Self, String> {
        unsafe { CreateEventW(None, false, false, None) }
            .map(Self)
            .map_err(|error| error.to_string())
    }

    pub fn handle(&self) -> HANDLE {
        self.0
    }

    pub fn set(&self) {
        let _ = unsafe { SetEvent(self.0) };
    }

    pub fn wait(&self, remaining: Option<std::time::Duration>) -> bool {
        let timeout = remaining.map_or(INFINITE, |left| {
            left.as_nanos().div_ceil(1_000_000).min(u128::from(INFINITE - 1)) as u32
        });
        timeout != 0 && (unsafe { WaitForSingleObject(self.0, timeout) }) == WAIT_OBJECT_0
    }
}

impl Drop for Signal {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

fn check(call: &str, code: u32) -> Result<(), String> {
    if code == 0 {
        Ok(())
    } else {
        Err(format!("{call} failed with code {code}."))
    }
}
