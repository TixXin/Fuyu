use std::{fs, path::Path};

use app_system_base::{Error, OsResultExt, Result};
use fuyu_system_sound::audio::MAX_SOUND_BYTES;
use windows::{
    Win32::{
        Foundation::{E_FAIL, FreeLibrary, HMODULE},
        Media::MediaFoundation::{
            IMFMediaType, IMFSourceReader, MF_MT_AUDIO_BITS_PER_SAMPLE, MF_MT_AUDIO_NUM_CHANNELS,
            MF_MT_AUDIO_SAMPLES_PER_SECOND, MF_MT_MAJOR_TYPE, MF_MT_SUBTYPE,
            MF_SOURCE_READER_ALL_STREAMS, MF_SOURCE_READER_FIRST_AUDIO_STREAM,
            MF_SOURCE_READERF_ENDOFSTREAM, MF_VERSION, MFAudioFormat_PCM, MFCreateMediaType,
            MFCreateSourceReaderFromURL, MFMediaType_Audio, MFSTARTUP_FULL, MFShutdown, MFStartup,
        },
        System::{
            Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize},
            LibraryLoader::{LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW},
        },
    },
    core::HSTRING,
};

use super::wav::Pcm;

const ALL_STREAMS: u32 = MF_SOURCE_READER_ALL_STREAMS.0 as u32;
const FIRST_AUDIO: u32 = MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32;
const MEDIA_LIBRARIES: [&str; 2] = ["mfplat.dll", "mfreadwrite.dll"];

struct Library(HMODULE);

impl Library {
    fn load(name: &str) -> Result<Self> {
        unsafe { LoadLibraryExW(&HSTRING::from(name), None, LOAD_LIBRARY_SEARCH_SYSTEM32) }
            .map(Self)
            .map_err(|error| {
                Error::unsupported(format!(
                    "only WAV sounds play without the Windows media components ({name}: {error})"
                ))
            })
    }
}

impl Drop for Library {
    fn drop(&mut self) {
        let _ = unsafe { FreeLibrary(self.0) };
    }
}

struct Media {
    uninitialize: bool,
    _libraries: [Library; 2],
}

impl Media {
    fn start() -> Result<Self> {
        let [platform, reader] = MEDIA_LIBRARIES;
        let libraries = [Library::load(platform)?, Library::load(reader)?];
        let uninitialize = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
        if let Err(error) = unsafe { MFStartup(MF_VERSION, MFSTARTUP_FULL) } {
            if uninitialize {
                unsafe { CoUninitialize() };
            }
            return Err(error).os();
        }
        Ok(Self {
            uninitialize,
            _libraries: libraries,
        })
    }
}

impl Drop for Media {
    fn drop(&mut self) {
        let _ = unsafe { MFShutdown() };
        if self.uninitialize {
            unsafe { CoUninitialize() };
        }
    }
}

pub fn decode(path: &Path) -> Result<Pcm> {
    let meta = fs::metadata(path)
        .map_err(|error| Error::not_found(format!("cannot read the sound file: {error}")))?;
    if !meta.is_file() {
        return Err(Error::not_found("cannot read the sound file"));
    }
    if meta.len() > MAX_SOUND_BYTES as u64 {
        return Err(too_large());
    }
    let bytes = fs::read(path)
        .map_err(|error| Error::failed(format!("cannot read the sound file: {error}")))?;
    if let Some(pcm) = Pcm::parse(&bytes)
        && direct(&pcm)
    {
        return Ok(pcm);
    }
    let _media = Media::start()?;
    decode_with_media_foundation(path)
}

fn direct(pcm: &Pcm) -> bool {
    pcm.channels <= 2 && matches!(pcm.bits, 8 | 16)
}

fn too_large() -> Error {
    Error::invalid("the sound is too large")
}

fn open(path: &Path) -> windows::core::Result<(IMFSourceReader, u32, u32)> {
    let url = HSTRING::from(path.as_os_str());
    unsafe {
        let reader: IMFSourceReader = MFCreateSourceReaderFromURL(&url, None)?;
        reader.SetStreamSelection(ALL_STREAMS, false)?;
        reader.SetStreamSelection(FIRST_AUDIO, true)?;
        let request: IMFMediaType = MFCreateMediaType()?;
        request.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
        request.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM)?;
        request.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
        reader.SetCurrentMediaType(FIRST_AUDIO, None, &request)?;
        let actual = reader.GetCurrentMediaType(FIRST_AUDIO)?;
        let rate = actual.GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND)?;
        let channels = actual.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS)?;
        Ok((reader, rate, channels))
    }
}

fn next_block(
    reader: &IMFSourceReader,
    channels: u16,
    carry: &mut Vec<u8>,
    into: &mut Vec<u8>,
) -> windows::core::Result<bool> {
    let mut flags = 0u32;
    let mut sample = None;
    unsafe {
        reader.ReadSample(
            FIRST_AUDIO,
            0,
            None,
            Some(&mut flags),
            None,
            Some(&mut sample),
        )?;
        if let Some(sample) = sample {
            let buffer = sample.ConvertToContiguousBuffer()?;
            let mut start = std::ptr::null_mut();
            let mut length = 0u32;
            buffer.Lock(&mut start, None, Some(&mut length))?;
            let fits = if start.is_null() || length == 0 {
                into.len() <= MAX_SOUND_BYTES
            } else {
                let raw = std::slice::from_raw_parts(start, length as usize);
                Pcm::append_16bit_as_stereo(channels, raw, carry, into, MAX_SOUND_BYTES)
            };
            buffer.Unlock()?;
            if !fits {
                return Err(E_FAIL.into());
            }
        }
    }
    Ok(flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 == 0)
}

fn decode_with_media_foundation(path: &Path) -> Result<Pcm> {
    let unreadable =
        |error: windows::core::Error| Error::invalid(format!("cannot decode the sound: {error}"));
    let (reader, sample_rate, channels) = open(path).map_err(unreadable)?;
    let channels = u16::try_from(channels)
        .ok()
        .filter(|&count| count > 0)
        .ok_or_else(|| Error::invalid("too many channels"))?;
    let mut carry = Vec::new();
    let mut data = Vec::new();
    while next_block(&reader, channels, &mut carry, &mut data).map_err(unreadable)? {}
    if data.is_empty() {
        return Err(Error::invalid("the sound is empty"));
    }
    Ok(Pcm {
        sample_rate,
        channels: channels.min(2),
        bits: 16,
        data,
    })
}

#[cfg(test)]
mod tests {
    use app_system_base::Code;

    use super::*;

    #[test]
    fn a_missing_media_library_is_unsupported() {
        let error = Library::load("fuyu-missing-media.dll").err();
        assert_eq!(error.map(|error| error.code), Some(Code::Unsupported));
    }

    #[test]
    fn the_program_loads_every_media_library_late() {
        let script = include_str!("../../../../../fuyu/build.rs");
        for name in MEDIA_LIBRARIES {
            assert!(script.contains(&format!("\"{name}\"")), "{name}");
        }
        assert!(script.contains("/DELAYLOAD:"));
        assert!(script.contains("delayimp.lib"));
    }

    #[test]
    fn only_standard_stereo_8_or_16_bit_pcm_bypasses_media_foundation() {
        let pcm = |channels, bits| Pcm {
            sample_rate: 44_100,
            channels,
            bits,
            data: vec![0; 16],
        };
        assert!(direct(&pcm(1, 8)));
        assert!(direct(&pcm(2, 16)));
        assert!(!direct(&pcm(1, 24)));
        assert!(!direct(&pcm(2, 32)));
        assert!(!direct(&pcm(6, 16)));
    }
}
