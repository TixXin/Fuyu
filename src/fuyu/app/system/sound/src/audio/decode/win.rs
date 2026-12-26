use std::{fs, path::Path};

use app_system_base::{Error, OsResultExt, Result};
use fuyu_system_sound::audio::MAX_SOUND_BYTES;
use windows::{
    Win32::{
        Foundation::E_FAIL,
        Media::MediaFoundation::{
            IMFMediaType, IMFSourceReader, MF_MT_AUDIO_BITS_PER_SAMPLE, MF_MT_AUDIO_NUM_CHANNELS,
            MF_MT_AUDIO_SAMPLES_PER_SECOND, MF_MT_MAJOR_TYPE, MF_MT_SUBTYPE,
            MF_SOURCE_READER_ALL_STREAMS, MF_SOURCE_READER_FIRST_AUDIO_STREAM,
            MF_SOURCE_READERF_ENDOFSTREAM, MF_VERSION, MFAudioFormat_PCM, MFCreateMediaType,
            MFCreateSourceReaderFromURL, MFMediaType_Audio, MFSTARTUP_FULL, MFShutdown, MFStartup,
        },
        System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize},
    },
    core::HSTRING,
};

use super::wav::Pcm;

const ALL_STREAMS: u32 = MF_SOURCE_READER_ALL_STREAMS.0 as u32;
const FIRST_AUDIO: u32 = MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32;

struct Media {
    uninitialize: bool,
}

impl Media {
    fn start() -> windows::core::Result<Self> {
        let uninitialize = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
        if let Err(error) = unsafe { MFStartup(MF_VERSION, MFSTARTUP_FULL) } {
            if uninitialize {
                unsafe { CoUninitialize() };
            }
            return Err(error);
        }
        Ok(Self { uninitialize })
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
    let size = fs::metadata(path)
        .map_err(|error| Error::not_found(format!("cannot read the sound file: {error}")))?
        .len();
    if size > MAX_SOUND_BYTES as u64 {
        return Err(too_large());
    }
    let bytes = fs::read(path)
        .map_err(|error| Error::failed(format!("cannot read the sound file: {error}")))?;
    if let Some(pcm) = Pcm::parse(&bytes) {
        return Ok(pcm);
    }
    let _media = Media::start().os()?;
    decode_with_media_foundation(path)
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

fn next_block(reader: &IMFSourceReader, into: &mut Vec<u8>) -> windows::core::Result<bool> {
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
            let fits = into.len() + length as usize <= MAX_SOUND_BYTES;
            if fits && !start.is_null() {
                into.extend_from_slice(std::slice::from_raw_parts(start, length as usize));
            }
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
    let channels = u16::try_from(channels).map_err(|_| Error::invalid("too many channels"))?;
    let mut data = Vec::new();
    while next_block(&reader, &mut data).map_err(unreadable)? {}
    if data.is_empty() {
        return Err(Error::invalid("the sound is empty"));
    }
    Ok(Pcm {
        sample_rate,
        channels,
        bits: 16,
        data,
    })
}
