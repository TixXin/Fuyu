use std::{
    fs,
    path::Path,
    sync::{Mutex, PoisonError},
};

use windows::{
    core::{HSTRING, PCWSTR},
    Win32::{
        Foundation::E_FAIL,
        Media::{
            Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT, SND_PURGE},
            MediaFoundation::{
                IMFMediaType, IMFSourceReader, MFCreateMediaType, MFCreateSourceReaderFromURL,
                MFMediaType_Audio, MFAudioFormat_PCM, MFShutdown, MFStartup, MFSTARTUP_FULL,
                MF_MT_AUDIO_BITS_PER_SAMPLE, MF_MT_AUDIO_NUM_CHANNELS, MF_MT_AUDIO_SAMPLES_PER_SECOND,
                MF_MT_MAJOR_TYPE, MF_MT_SUBTYPE, MF_SOURCE_READERF_ENDOFSTREAM,
                MF_SOURCE_READER_ALL_STREAMS, MF_SOURCE_READER_FIRST_AUDIO_STREAM, MF_VERSION,
            },
        },
    },
};

use crate::sound_wav::{encode_pcm_wav, scale_pcm_wav};

use super::com::WinRtApartment;

const MAX_DECODED_BYTES: usize = 32 * 1024 * 1024;
const ALL_STREAMS: u32 = MF_SOURCE_READER_ALL_STREAMS.0 as u32;
const FIRST_AUDIO: u32 = MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32;

static PLAYING: Mutex<Option<Vec<u8>>> = Mutex::new(None);

struct MediaFoundation;

impl MediaFoundation {
    fn start() -> windows::core::Result<Self> {
        unsafe { MFStartup(MF_VERSION, MFSTARTUP_FULL) }?;
        Ok(Self)
    }
}

impl Drop for MediaFoundation {
    fn drop(&mut self) {
        let _ = unsafe { MFShutdown() };
    }
}

pub fn play(wav: &'static [u8]) -> Result<(), String> {
    play_bytes(wav, 1.0)
}

pub fn play_bytes(wav: &[u8], volume: f32) -> Result<(), String> {
    let scaled = scale_pcm_wav(wav, volume);
    let mut guard = PLAYING.lock().unwrap_or_else(PoisonError::into_inner);
    let _ = unsafe { PlaySoundW(PCWSTR::null(), None, SND_PURGE) };
    *guard = Some(scaled);
    let Some(buffer) = guard.as_deref() else {
        return Err("Windows could not play the sound.".into());
    };
    let started = unsafe { PlaySoundW(PCWSTR(buffer.as_ptr().cast()), None, SND_MEMORY | SND_ASYNC | SND_NODEFAULT) };
    if started.as_bool() {
        Ok(())
    } else {
        *guard = None;
        Err("Windows could not play the sound.".into())
    }
}

fn decode_with_media_foundation(path: &Path) -> windows::core::Result<Vec<u8>> {
    let _apartment = WinRtApartment::multithreaded()?;
    let _media = MediaFoundation::start()?;
    let url = HSTRING::from(path.as_os_str());
    let reader: IMFSourceReader = unsafe { MFCreateSourceReaderFromURL(&url, None) }?;
    unsafe {
        reader.SetStreamSelection(ALL_STREAMS, false)?;
        reader.SetStreamSelection(FIRST_AUDIO, true)?;
    }
    let request: IMFMediaType = unsafe { MFCreateMediaType() }?;
    unsafe {
        request.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
        request.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM)?;
        request.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
        reader.SetCurrentMediaType(FIRST_AUDIO, None, &request)?;
    }
    let actual = unsafe { reader.GetCurrentMediaType(FIRST_AUDIO) }?;
    let sample_rate = unsafe { actual.GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND) }?;
    let channels = u16::try_from(unsafe { actual.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS) }?).map_err(|_| E_FAIL)?;
    let mut pcm = Vec::new();
    loop {
        let mut flags = 0u32;
        let mut sample = None;
        unsafe { reader.ReadSample(FIRST_AUDIO, 0, None, Some(&mut flags), None, Some(&mut sample)) }?;
        if let Some(sample) = sample {
            let buffer = unsafe { sample.ConvertToContiguousBuffer() }?;
            let mut ptr = std::ptr::null_mut();
            let mut len = 0u32;
            unsafe { buffer.Lock(&mut ptr, None, Some(&mut len)) }?;
            let result: windows::core::Result<()> = if !ptr.is_null() && len > 0 {
                let slice = unsafe { std::slice::from_raw_parts(ptr, len as usize) };
                if pcm.len().saturating_add(slice.len()) <= MAX_DECODED_BYTES {
                    pcm.extend_from_slice(slice);
                    Ok(())
                } else {
                    Err(E_FAIL.into())
                }
            } else {
                Ok(())
            };
            let _ = unsafe { buffer.Unlock() };
            result?;
        }
        if (flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32) != 0 {
            break;
        }
    }
    Ok(encode_pcm_wav(sample_rate, channels, &pcm))
}

pub fn play_file(path: &Path, volume: f32) -> Result<(), String> {
    let is_wav = path
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("wav"));
    if is_wav {
        let bytes = fs::read(path).map_err(|error| format!("Could not read sound file: {error}"))?;
        return play_bytes(&bytes, volume);
    }
    let wav = decode_with_media_foundation(path).map_err(|error| format!("Windows could not decode the sound: {error}"))?;
    play_bytes(&wav, volume)
}
