use std::mem::size_of;

use windows::{
    Win32::{
        Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0},
        Media::Audio::{
            CALLBACK_EVENT, HWAVEOUT, WAVE_MAPPER, WAVEFORMATEX, WAVEHDR, WHDR_BEGINLOOP,
            WHDR_DONE, WHDR_ENDLOOP, waveOutClose, waveOutOpen, waveOutPrepareHeader, waveOutReset,
            waveOutUnprepareHeader, waveOutWrite,
        },
        System::Threading::{CreateEventW, INFINITE, SetEvent, WaitForSingleObject},
    },
    core::PSTR,
};

use super::wav::Pcm;

const PCM_TAG: u16 = 1;
const HEADER_SIZE: u32 = size_of::<WAVEHDR>() as u32;

pub struct Player {
    out: HWAVEOUT,
    header: Box<WAVEHDR>,
    prepared: bool,
    _samples: Vec<u8>,
}

unsafe impl Send for Player {}

impl Player {
    pub fn start(pcm: Pcm, looping: bool, done: HANDLE) -> Result<Self, String> {
        let format = WAVEFORMATEX {
            wFormatTag: PCM_TAG,
            nChannels: pcm.channels,
            nSamplesPerSec: pcm.sample_rate,
            nAvgBytesPerSec: pcm.sample_rate * u32::from(pcm.block()),
            nBlockAlign: pcm.block(),
            wBitsPerSample: pcm.bits,
            cbSize: 0,
        };
        let length = u32::try_from(pcm.data.len()).map_err(|_| "The sound is too long.")?;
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
        let mut samples = pcm.data;
        let header = Box::new(WAVEHDR {
            lpData: PSTR(samples.as_mut_ptr()),
            dwBufferLength: length,
            ..WAVEHDR::default()
        });
        let mut player = Self {
            out,
            header,
            prepared: false,
            _samples: samples,
        };
        check("waveOutPrepareHeader", unsafe {
            waveOutPrepareHeader(player.out, &mut *player.header, HEADER_SIZE)
        })?;
        player.prepared = true;
        if looping {
            player.header.dwFlags |= WHDR_BEGINLOOP | WHDR_ENDLOOP;
            player.header.dwLoops = u32::MAX;
        }
        check("waveOutWrite", unsafe {
            waveOutWrite(player.out, &mut *player.header, HEADER_SIZE)
        })?;
        Ok(player)
    }

    pub fn finished(&self) -> bool {
        let flags = unsafe { std::ptr::addr_of!(self.header.dwFlags).read_volatile() };
        flags & WHDR_DONE != 0
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        unsafe {
            waveOutReset(self.out);
            if self.prepared {
                waveOutUnprepareHeader(self.out, &mut *self.header, HEADER_SIZE);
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

    pub fn wait(&self) -> bool {
        (unsafe { WaitForSingleObject(self.0, INFINITE) }) == WAIT_OBJECT_0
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
