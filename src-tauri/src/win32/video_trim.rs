use std::path::Path;

use windows::{
    core::{GUID, HSTRING},
    Win32::{
        Foundation::E_FAIL,
        Media::MediaFoundation::{
            eAVEncCommonRateControlMode_UnconstrainedVBR, eAVEncH264VProfile_High, IMFAttributes, IMFMediaType,
            IMFSample, IMFSinkWriter, IMFSourceReader, MFCreateAttributes, MFCreateMediaType,
            MFCreateSinkWriterFromURL, MFCreateSourceReaderFromURL, MFMediaType_Audio,
            MFMediaType_Video, MFAudioFormat_AAC, MFAudioFormat_PCM, MFShutdown, MFStartup,
            MFTranscodeContainerType_MPEG4, MFVideoFormat_H264, MFVideoFormat_RGB32, MFVideoInterlace_Progressive,
            CODECAPI_AVEncCommonRateControlMode, CODECAPI_AVEncMPVGOPSize, MFSTARTUP_FULL,
            MF_MT_AUDIO_AVG_BYTES_PER_SECOND, MF_MT_AUDIO_BITS_PER_SAMPLE, MF_MT_AUDIO_BLOCK_ALIGNMENT,
            MF_MT_AUDIO_NUM_CHANNELS, MF_MT_AUDIO_SAMPLES_PER_SECOND, MF_MT_AVG_BITRATE, MF_MT_DEFAULT_STRIDE,
            MF_MT_FRAME_RATE, MF_MT_FRAME_SIZE, MF_MT_INTERLACE_MODE, MF_MT_MAJOR_TYPE, MF_MT_MPEG2_PROFILE,
            MF_MT_PIXEL_ASPECT_RATIO, MF_MT_SUBTYPE, MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS,
            MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED, MF_SOURCE_READERF_ENDOFSTREAM,
            MF_SOURCE_READER_ALL_STREAMS, MF_SOURCE_READER_ANY_STREAM, MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING,
            MF_SOURCE_READER_FIRST_AUDIO_STREAM, MF_SOURCE_READER_FIRST_VIDEO_STREAM, MF_TRANSCODE_CONTAINERTYPE,
            MF_VERSION,
        },
        System::Com::StructuredStorage::PROPVARIANT,
    },
};

use super::{
    audio_capture::{CHANNELS, SAMPLE_RATE},
    com::WinRtApartment,
};

const TICKS_PER_SECOND: f64 = 10_000_000.0;
const AAC_BYTES_PER_SECOND: u32 = 24_000;
const ALL_STREAMS: u32 = MF_SOURCE_READER_ALL_STREAMS.0 as u32;
const ANY_STREAM: u32 = MF_SOURCE_READER_ANY_STREAM.0 as u32;
const FIRST_VIDEO: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
const FIRST_AUDIO: u32 = MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32;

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

fn pair(high: u32, low: u32) -> u64 {
    (u64::from(high) << 32) | u64::from(low)
}

fn split_pair(value: u64) -> (u32, u32) {
    ((value >> 32) as u32, value as u32)
}

fn attributes(count: u32) -> windows::core::Result<IMFAttributes> {
    let mut made = None;
    unsafe { MFCreateAttributes(&mut made, count) }?;
    made.ok_or_else(|| E_FAIL.into())
}

fn rgb32_request_type() -> windows::core::Result<IMFMediaType> {
    let made = unsafe { MFCreateMediaType() }?;
    unsafe {
        made.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        made.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)?;
    }
    Ok(made)
}

fn pcm_request_type() -> windows::core::Result<IMFMediaType> {
    let made = unsafe { MFCreateMediaType() }?;
    let block = u32::from(CHANNELS) * 2;
    unsafe {
        made.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
        made.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM)?;
        made.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, SAMPLE_RATE)?;
        made.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, u32::from(CHANNELS))?;
        made.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
        made.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, block)?;
        made.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, SAMPLE_RATE * block)?;
    }
    Ok(made)
}

fn aac_output_type() -> windows::core::Result<IMFMediaType> {
    let made = unsafe { MFCreateMediaType() }?;
    unsafe {
        made.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
        made.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_AAC)?;
        made.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, SAMPLE_RATE)?;
        made.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, u32::from(CHANNELS))?;
        made.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
        made.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, AAC_BYTES_PER_SECOND)?;
    }
    Ok(made)
}

fn h264_output_type(width: u32, height: u32, fps_num: u32, fps_den: u32, bitrate: u32) -> windows::core::Result<IMFMediaType> {
    let made = unsafe { MFCreateMediaType() }?;
    unsafe {
        made.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        made.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264)?;
        made.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
        made.SetUINT64(&MF_MT_FRAME_SIZE, pair(width, height))?;
        made.SetUINT64(&MF_MT_FRAME_RATE, pair(fps_num, fps_den))?;
        made.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pair(1, 1))?;
        made.SetUINT32(&MF_MT_AVG_BITRATE, bitrate)?;
        made.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_High.0 as u32)?;
    }
    Ok(made)
}

#[derive(Clone, Copy)]
struct VideoOutputSpec {
    width: u32,
    height: u32,
    fps_num: u32,
    fps_den: u32,
    bitrate: u32,
    hardware: bool,
}

fn create_sink_writer(
    destination: &Path,
    video_input: &IMFMediaType,
    audio_input: Option<&IMFMediaType>,
    spec: VideoOutputSpec,
) -> windows::core::Result<(IMFSinkWriter, u32, Option<u32>)> {
    let settings = attributes(2)?;
    unsafe {
        settings.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, u32::from(spec.hardware))?;
        settings.SetGUID(&MF_TRANSCODE_CONTAINERTYPE, &MFTranscodeContainerType_MPEG4)?;
    }
    let writer = unsafe { MFCreateSinkWriterFromURL(&HSTRING::from(destination.as_os_str()), None, &settings) }?;
    let video_out = h264_output_type(spec.width, spec.height, spec.fps_num, spec.fps_den, spec.bitrate)?;
    let video_stream = unsafe { writer.AddStream(&video_out) }?;
    let fps = (spec.fps_num / spec.fps_den.max(1)).clamp(1, 60);
    let encoding = attributes(2)?;
    unsafe {
        encoding.SetUINT32(&CODECAPI_AVEncCommonRateControlMode, eAVEncCommonRateControlMode_UnconstrainedVBR.0 as u32)?;
        encoding.SetUINT32(&CODECAPI_AVEncMPVGOPSize, fps * 2)?;
        writer.SetInputMediaType(video_stream, video_input, &encoding)?;
    }
    let audio_stream = if let Some(audio_in) = audio_input {
        let audio_out = aac_output_type()?;
        let stream = unsafe { writer.AddStream(&audio_out) }?;
        unsafe { writer.SetInputMediaType(stream, audio_in, None) }?;
        Some(stream)
    } else {
        None
    };
    unsafe { writer.BeginWriting() }?;
    Ok((writer, video_stream, audio_stream))
}

fn read_video_geometry(media_type: &IMFMediaType) -> Result<(u32, u32, i32), String> {
    let size = unsafe { media_type.GetUINT64(&MF_MT_FRAME_SIZE) }.map_err(|error| error.to_string())?;
    let (width, height) = split_pair(size);
    if width < 2 || height < 2 {
        return Err("Invalid video frame size.".to_string());
    }
    let default_stride = (width * 4) as i32;
    let stride = unsafe { media_type.GetUINT32(&MF_MT_DEFAULT_STRIDE) }
        .map(|raw| raw as i32)
        .unwrap_or(default_stride);
    Ok((width, height, if stride == 0 { default_stride } else { stride }))
}

fn read_fps(media_type: &IMFMediaType) -> (u32, u32) {
    unsafe { media_type.GetUINT64(&MF_MT_FRAME_RATE) }
        .map(split_pair)
        .ok()
        .filter(|&(num, den)| num > 0 && den > 0)
        .unwrap_or((30, 1))
}

fn open_reader(source: &Path) -> Result<IMFSourceReader, String> {
    let settings = attributes(1).map_err(|error| error.to_string())?;
    unsafe { settings.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1) }.map_err(|error| error.to_string())?;
    unsafe { MFCreateSourceReaderFromURL(&HSTRING::from(source.as_os_str()), &settings) }
        .or_else(|_| unsafe { MFCreateSourceReaderFromURL(&HSTRING::from(source.as_os_str()), None) })
        .map_err(|error| format!("Could not open source video: {error}"))
}

fn seek_reader(reader: &IMFSourceReader, start_ticks: i64) {
    if start_ticks <= 0 {
        return;
    }
    let position = PROPVARIANT::from(start_ticks);
    let _ = unsafe { reader.SetCurrentPosition(&GUID::zeroed(), &position) };
}

fn to_ticks(seconds: f64) -> i64 {
    (seconds.max(0.0) * TICKS_PER_SECOND).round() as i64
}

pub(crate) fn trim_mp4(source: &Path, destination: &Path, start_sec: f64, end_sec: f64, bitrate: u32) -> Result<(), String> {
    let _apartment = WinRtApartment::multithreaded().map_err(|error| error.to_string())?;
    let _media = MediaFoundation::start().map_err(|error| error.to_string())?;
    let reader = open_reader(source)?;

    unsafe { reader.SetStreamSelection(ALL_STREAMS, false) }.map_err(|error| error.to_string())?;
    unsafe { reader.SetStreamSelection(FIRST_VIDEO, true) }.map_err(|error| error.to_string())?;
    let rgb32 = rgb32_request_type().map_err(|error| error.to_string())?;
    unsafe { reader.SetCurrentMediaType(FIRST_VIDEO, None, &rgb32) }
        .map_err(|error| format!("Could not configure video decoder: {error}"))?;
    let video_in = unsafe { reader.GetCurrentMediaType(FIRST_VIDEO) }.map_err(|error| error.to_string())?;
    let (width, height, _) = read_video_geometry(&video_in)?;
    let (fps_num, fps_den) = read_fps(&video_in);
    let video_reader_index = resolve_stream_index(&reader, FIRST_VIDEO);

    let audio_in = pcm_request_type().ok().and_then(|pcm| {
        let selected = unsafe { reader.SetStreamSelection(FIRST_AUDIO, true) }.is_ok();
        if !selected {
            return None;
        }
        if unsafe { reader.SetCurrentMediaType(FIRST_AUDIO, None, &pcm) }.is_err() {
            let _ = unsafe { reader.SetStreamSelection(FIRST_AUDIO, false) };
            return None;
        }
        unsafe { reader.GetCurrentMediaType(FIRST_AUDIO) }.ok()
    });
    let audio_reader_index = audio_in.as_ref().map(|_| resolve_stream_index(&reader, FIRST_AUDIO));

    let spec = VideoOutputSpec { width, height, fps_num, fps_den, bitrate, hardware: true };
    let (writer, video_out_stream, audio_out_stream) = create_sink_writer(destination, &video_in, audio_in.as_ref(), spec)
        .or_else(|_| {
            create_sink_writer(
                destination,
                &video_in,
                audio_in.as_ref(),
                VideoOutputSpec { hardware: false, ..spec },
            )
        })
        .map_err(|error| format!("Could not start trimmed video writer: {error}"))?;

    let start_ticks = to_ticks(start_sec);
    let end_ticks = to_ticks(end_sec);
    seek_reader(&reader, start_ticks);

    let mut video_done = false;
    let mut audio_done = audio_out_stream.is_none();
    let mut base_time: Option<i64> = None;
    let mut written_video = 0usize;

    while !(video_done && audio_done) {
        let mut actual_stream = 0u32;
        let mut flags = 0u32;
        let mut timestamp = 0i64;
        let mut sample: Option<IMFSample> = None;
        unsafe {
            reader.ReadSample(
                ANY_STREAM,
                0,
                Some(&mut actual_stream),
                Some(&mut flags),
                Some(&mut timestamp),
                Some(&mut sample),
            )
        }
        .map_err(|error| format!("Could not read video sample: {error}"))?;

        let is_video = actual_stream == video_reader_index;
        let is_audio = audio_reader_index == Some(actual_stream);
        if (flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32) != 0 {
            if is_video {
                video_done = true;
            }
            if is_audio {
                audio_done = true;
            }
            if !is_video && !is_audio {
                break;
            }
            continue;
        }
        let Some(sample) = sample else {
            continue;
        };
        if timestamp < start_ticks {
            continue;
        }
        if timestamp > end_ticks {
            if is_video {
                video_done = true;
            }
            if is_audio {
                audio_done = true;
            }
            continue;
        }
        let origin = *base_time.get_or_insert(timestamp);
        let shifted = (timestamp - origin).max(0);
        unsafe { sample.SetSampleTime(shifted) }.map_err(|error| error.to_string())?;
        if is_video {
            unsafe { writer.WriteSample(video_out_stream, &sample) }
                .map_err(|error| format!("Could not write trimmed video frame: {error}"))?;
            written_video += 1;
        } else if let (true, Some(stream)) = (is_audio, audio_out_stream) {
            unsafe { writer.WriteSample(stream, &sample) }
                .map_err(|error| format!("Could not write trimmed audio sample: {error}"))?;
        }
    }

    if written_video == 0 {
        drop(writer);
        let _ = std::fs::remove_file(destination);
        return Err("No video frames fell inside the selected trim range.".to_string());
    }
    unsafe { writer.Finalize() }.map_err(|error| format!("Could not finish trimmed video file: {error}"))
}

fn resolve_stream_index(reader: &IMFSourceReader, selector: u32) -> u32 {
    if selector == FIRST_VIDEO {
        for index in 0..8 {
            if let Ok(mt) = unsafe { reader.GetNativeMediaType(index, 0) } {
                if unsafe { mt.GetGUID(&MF_MT_MAJOR_TYPE) }.ok() == Some(MFMediaType_Video) {
                    return index;
                }
            }
        }
        0
    } else {
        for index in 0..8 {
            if let Ok(mt) = unsafe { reader.GetNativeMediaType(index, 0) } {
                if unsafe { mt.GetGUID(&MF_MT_MAJOR_TYPE) }.ok() == Some(MFMediaType_Audio) {
                    return index;
                }
            }
        }
        1
    }
}

fn bgra_to_rgba(raw: &[u8], width: u32, height: u32, stride: i32) -> Result<Vec<u8>, String> {
    let row_bytes = (width as usize) * 4;
    let abs_stride = stride.unsigned_abs() as usize;
    if abs_stride < row_bytes {
        return Err("Decoded frame stride is narrower than the image width.".to_string());
    }
    let required = abs_stride.saturating_mul(height as usize);
    if raw.len() < required {
        return Err("Decoded frame buffer is smaller than expected.".to_string());
    }
    let mut out = vec![0u8; row_bytes * (height as usize)];
    let bottom_up = stride < 0;
    for y in 0..(height as usize) {
        let src_y = if bottom_up { (height as usize) - 1 - y } else { y };
        let src_row = &raw[src_y * abs_stride..src_y * abs_stride + row_bytes];
        let dst_row = &mut out[y * row_bytes..(y + 1) * row_bytes];
        for (src, dst) in src_row.as_chunks::<4>().0.iter().zip(dst_row.as_chunks_mut::<4>().0.iter_mut()) {
            dst[0] = src[2];
            dst[1] = src[1];
            dst[2] = src[0];
            dst[3] = 255;
        }
    }
    Ok(out)
}

pub(crate) fn read_mp4_rgba_frames(
    source: &Path,
    start_sec: f64,
    end_sec: f64,
    mut on_frame: impl FnMut(u32, u32, Vec<u8>, i64) -> Result<(), String>,
) -> Result<usize, String> {
    let _apartment = WinRtApartment::multithreaded().map_err(|error| error.to_string())?;
    let _media = MediaFoundation::start().map_err(|error| error.to_string())?;
    let reader = open_reader(source)?;

    unsafe { reader.SetStreamSelection(ALL_STREAMS, false) }.map_err(|error| error.to_string())?;
    unsafe { reader.SetStreamSelection(FIRST_VIDEO, true) }.map_err(|error| error.to_string())?;
    let rgb32 = rgb32_request_type().map_err(|error| error.to_string())?;
    unsafe { reader.SetCurrentMediaType(FIRST_VIDEO, None, &rgb32) }
        .map_err(|error| format!("Could not configure video decoder: {error}"))?;
    let current = unsafe { reader.GetCurrentMediaType(FIRST_VIDEO) }.map_err(|error| error.to_string())?;
    let (mut width, mut height, mut stride) = read_video_geometry(&current)?;

    let start_ticks = to_ticks(start_sec);
    let end_ticks = to_ticks(end_sec);
    seek_reader(&reader, start_ticks);

    let mut count = 0usize;
    loop {
        let mut flags = 0u32;
        let mut timestamp = 0i64;
        let mut sample: Option<IMFSample> = None;
        unsafe {
            reader.ReadSample(
                FIRST_VIDEO,
                0,
                None,
                Some(&mut flags),
                Some(&mut timestamp),
                Some(&mut sample),
            )
        }
        .map_err(|error| format!("Could not read frame for GIF export: {error}"))?;
        if (flags & MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 as u32) != 0 {
            if let Ok(next) = unsafe { reader.GetCurrentMediaType(FIRST_VIDEO) } {
                if let Ok(geom) = read_video_geometry(&next) {
                    (width, height, stride) = geom;
                }
            }
        }
        if (flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32) != 0 {
            break;
        }
        let Some(sample) = sample else {
            continue;
        };
        if timestamp < start_ticks {
            continue;
        }
        if timestamp > end_ticks {
            break;
        }
        let buffer = unsafe { sample.ConvertToContiguousBuffer() }.map_err(|error| error.to_string())?;
        let mut ptr = std::ptr::null_mut();
        let mut len = 0u32;
        unsafe { buffer.Lock(&mut ptr, None, Some(&mut len)) }.map_err(|error| error.to_string())?;
        let converted = if ptr.is_null() {
            Err("Decoded frame buffer was null.".to_string())
        } else {
            let bytes = unsafe { std::slice::from_raw_parts(ptr, len as usize) };
            bgra_to_rgba(bytes, width, height, stride)
        };
        let _ = unsafe { buffer.Unlock() };
        let rgba = converted?;
        on_frame(width, height, rgba, timestamp - start_ticks)?;
        count += 1;
    }
    Ok(count)
}

#[cfg(test)]
pub(crate) fn write_test_mp4(destination: &Path, width: u32, height: u32, fps: u32, frames: usize) -> Result<(), String> {
    use windows::Win32::Media::MediaFoundation::{MFCreateMemoryBuffer, MFCreateSample};
    let _apartment = WinRtApartment::multithreaded().map_err(|error| error.to_string())?;
    let _media = MediaFoundation::start().map_err(|error| error.to_string())?;
    let input = unsafe { MFCreateMediaType() }.map_err(|error| error.to_string())?;
    unsafe {
        input.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video).map_err(|e| e.to_string())?;
        input.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32).map_err(|e| e.to_string())?;
        input.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32).map_err(|e| e.to_string())?;
        input.SetUINT64(&MF_MT_FRAME_SIZE, pair(width, height)).map_err(|e| e.to_string())?;
        input.SetUINT64(&MF_MT_FRAME_RATE, pair(fps, 1)).map_err(|e| e.to_string())?;
        input.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pair(1, 1)).map_err(|e| e.to_string())?;
        input.SetUINT32(&MF_MT_DEFAULT_STRIDE, width * 4).map_err(|e| e.to_string())?;
    }
    let (writer, stream, _) = create_sink_writer(
        destination,
        &input,
        None,
        VideoOutputSpec { width, height, fps_num: fps, fps_den: 1, bitrate: 2_000_000, hardware: false },
    )
    .map_err(|error| error.to_string())?;
    let duration = (10_000_000i64) / i64::from(fps);
    let byte_len = (width * height * 4) as usize;
    for index in 0..frames {
        let buffer = unsafe { MFCreateMemoryBuffer(byte_len as u32) }.map_err(|e| e.to_string())?;
        let mut ptr = std::ptr::null_mut();
        unsafe { buffer.Lock(&mut ptr, None, None) }.map_err(|e| e.to_string())?;
        let slice = unsafe { std::slice::from_raw_parts_mut(ptr, byte_len) };
        let shade = ((index * 17) % 255) as u8;
        for pixel in slice.as_chunks_mut::<4>().0 {
            pixel[0] = shade;
            pixel[1] = 128;
            pixel[2] = 255 - shade;
            pixel[3] = 255;
        }
        let _ = unsafe { buffer.Unlock() };
        unsafe { buffer.SetCurrentLength(byte_len as u32) }.map_err(|e| e.to_string())?;
        let sample = unsafe { MFCreateSample() }.map_err(|e| e.to_string())?;
        unsafe {
            sample.AddBuffer(&buffer).map_err(|e| e.to_string())?;
            sample.SetSampleTime(index as i64 * duration).map_err(|e| e.to_string())?;
            sample.SetSampleDuration(duration).map_err(|e| e.to_string())?;
            writer.WriteSample(stream, &sample).map_err(|e| e.to_string())?;
        }
    }
    unsafe { writer.Finalize() }.map_err(|e| e.to_string())
}
