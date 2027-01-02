use std::{
    ffi::c_void,
    fs::File,
    io::Write,
    path::Path,
    ptr::{null, null_mut},
    sync::{
        Arc, Mutex, OnceLock, PoisonError,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::Duration,
};

use app_system_base::{Error, Result};

use super::objc::{
    AssocSlot, AudioBuffer, AudioBufferList, AudioStreamBasicDescription, CMSampleTimingInfo,
    CMTime, CfOwned, CMAudioFormatDescriptionCreate,
    CMAudioFormatDescriptionGetStreamBasicDescription,
    CMAudioSampleBufferCreateReadyWithPacketDescriptions, CMBlockBufferCreateWithMemoryBlock,
    CMBlockBufferReplaceDataBytes, CMSampleBufferCreateCopyWithNewTiming,
    CMSampleBufferGetAudioBufferListWithRetainedBlockBuffer, CMSampleBufferGetFormatDescription,
    CMSampleBufferGetSampleTimingInfoArray, Id, Obj, Pool, Ref, class, class_addMethod,
    class_addProtocol, error_text, flag, guarded, instances_respond, msg_send_fn, nsdictionary,
    nsnumber_f64, nsnumber_i64, nsstring, objc_allocateClassPair, objc_getProtocol,
    objc_registerClassPair, once_zero, responds, sel, send_bool, send_id, send_isize, send_usize,
    super_dealloc, truthy,
};

const FINISH_TIMEOUT: Duration = Duration::from_secs(20);
const WRITING_STATUS: isize = 1;
const COMPLETED_STATUS: isize = 2;
const AAC_FOURCC: i64 = 0x6161_6320;
const LINEAR_PCM: u32 = 0x6C70_636D;
const IS_FLOAT: u32 = 1;
const IS_SIGNED_INTEGER: u32 = 1 << 2;
const IS_PACKED: u32 = 1 << 3;
const IS_NON_INTERLEAVED: u32 = 1 << 5;
const ASSURE_16_BYTE_ALIGNMENT: u32 = 1;
const AUDIO_RATE: f64 = 48_000.0;
const AUDIO_CHANNELS: u32 = 2;
const AUDIO_BITRATE: i64 = 160_000;
const MAX_TIMING_ENTRIES: usize = 64;

static SEGMENT_CTX_KEY: u8 = 0;

struct SegmentSink {
    file: Mutex<File>,
    bytes_written: Arc<AtomicU64>,
    failed: Arc<AtomicBool>,
}

unsafe extern "C" fn on_segment_data(
    this: Id,
    _cmd: Id,
    _writer: Id,
    segment_data: Id,
    _segment_type: isize,
) {
    let _pool = Pool::enter();
    if segment_data.is_null() {
        return;
    }
    let Some(sink) = (unsafe { AssocSlot::<SegmentSink>::get(this, &raw const SEGMENT_CTX_KEY) })
    else {
        return;
    };
    let len = send_usize(segment_data, c"length");
    if len == 0 {
        return;
    }
    let bytes_fn: unsafe extern "C-unwind" fn(Id, Id) -> *const u8 = unsafe { msg_send_fn() };
    let ptr = unsafe { bytes_fn(segment_data, sel(c"bytes")) };
    if ptr.is_null() {
        return;
    }
    let slice = unsafe { std::slice::from_raw_parts(ptr, len) };
    let mut guard = sink.file.lock().unwrap_or_else(PoisonError::into_inner);
    if guard.write_all(slice).and_then(|()| guard.flush()).is_ok() {
        sink.bytes_written.fetch_add(len as u64, Ordering::Relaxed);
    } else {
        sink.failed.store(true, Ordering::Relaxed);
    }
}

unsafe extern "C" fn on_segment_dealloc(this: Id, _cmd: Id) {
    unsafe {
        AssocSlot::<SegmentSink>::release_in_dealloc(this, &raw const SEGMENT_CTX_KEY);
        super_dealloc(this);
    }
}

struct DelegateClass(Id);
unsafe impl Send for DelegateClass {}
unsafe impl Sync for DelegateClass {}

fn segment_delegate_class() -> Option<Id> {
    static CLS: OnceLock<Option<DelegateClass>> = OnceLock::new();
    CLS.get_or_init(|| {
        let base = class(c"NSObject")?;
        let cls = unsafe { objc_allocateClassPair(base, c"FuyuNextRecordSegDelegate".as_ptr(), 0) };
        if cls.is_null() {
            return class(c"FuyuNextRecordSegDelegate").map(DelegateClass);
        }
        let proto = unsafe { objc_getProtocol(c"AVAssetWriterDelegate".as_ptr()) };
        if !proto.is_null() {
            let _ = unsafe { class_addProtocol(cls, proto) };
        }
        let added = truthy(unsafe {
            class_addMethod(
                cls,
                sel(c"assetWriter:didOutputSegmentData:segmentType:"),
                on_segment_data as *const c_void,
                c"v@:@@q".as_ptr(),
            )
        }) && truthy(unsafe {
            class_addMethod(
                cls,
                sel(c"dealloc"),
                on_segment_dealloc as *const c_void,
                c"v@:".as_ptr(),
            )
        });
        if !added {
            return None;
        }
        unsafe { objc_registerClassPair(cls) };
        Some(DelegateClass(cls))
    })
    .as_ref()
    .map(|c| c.0)
}

pub(super) fn check_writer_support() -> Result<()> {
    let Some(uttype) = class(c"UTType") else {
        return Err(Error::unsupported("UTType is unavailable on this macOS"));
    };
    let Some(writer) = class(c"AVAssetWriter") else {
        return Err(Error::unsupported(
            "AVAssetWriter is unavailable on this macOS",
        ));
    };
    let Some(input) = class(c"AVAssetWriterInput") else {
        return Err(Error::unsupported(
            "AVAssetWriterInput is unavailable on this macOS",
        ));
    };
    let ok = responds(uttype, c"typeWithIdentifier:")
        && instances_respond(writer, c"initWithContentType:")
        && instances_respond(writer, c"setOutputFileTypeProfile:")
        && instances_respond(writer, c"setPreferredOutputSegmentInterval:")
        && instances_respond(writer, c"setInitialSegmentStartTime:")
        && instances_respond(writer, c"setDelegate:")
        && instances_respond(input, c"initWithMediaType:outputSettings:")
        && segment_delegate_class().is_some();
    if !ok {
        return Err(Error::unsupported(
            "fragmented MP4 AVAssetWriter is unavailable on this macOS",
        ));
    }
    Ok(())
}

pub(crate) struct VideoSpec {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub bitrate: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Appended {
    Written,
    Busy,
    Failed,
}

pub(crate) struct FragmentedWriter {
    writer: Obj,
    video_input: Obj,
    audio_input: Option<Obj>,
    _delegate: Obj,
    sink_slot: AssocSlot<SegmentSink>,
    bytes_written: Arc<AtomicU64>,
    write_failed: Arc<AtomicBool>,
    last_video_pts: Option<i64>,
    audio_next_frame: Option<i64>,
}

unsafe impl Send for FragmentedWriter {}

impl Drop for FragmentedWriter {
    fn drop(&mut self) {
        let set_del: unsafe extern "C-unwind" fn(Id, Id, Id) = unsafe { msg_send_fn() };
        unsafe { set_del(self.writer.0, sel(c"setDelegate:"), null_mut()) };
        self.sink_slot.clear();
    }
}

fn build_video_settings(spec: &VideoSpec) -> Option<Obj> {
    let bitrate = nsnumber_i64(i64::from(spec.bitrate))?;
    let fps = nsnumber_i64(i64::from(spec.fps.max(1)))?;
    let gop = nsnumber_i64(i64::from(spec.fps.max(1)))?;
    let profile = nsstring("H264_High_AutoLevel")?;
    let compression = nsdictionary(&[
        ("AverageBitRate", &bitrate),
        ("ExpectedFrameRate", &fps),
        ("MaxKeyFrameInterval", &gop),
        ("ProfileLevel", &profile),
    ])?;
    let codec = nsstring("avc1")?;
    let width = nsnumber_i64(i64::from(spec.width))?;
    let height = nsnumber_i64(i64::from(spec.height))?;
    nsdictionary(&[
        ("AVVideoCodecKey", &codec),
        ("AVVideoWidthKey", &width),
        ("AVVideoHeightKey", &height),
        ("AVVideoCompressionPropertiesKey", &compression),
    ])
}

fn build_audio_settings() -> Option<Obj> {
    let format = nsnumber_i64(AAC_FOURCC)?;
    let rate = nsnumber_f64(AUDIO_RATE)?;
    let channels = nsnumber_i64(i64::from(AUDIO_CHANNELS))?;
    let bitrate = nsnumber_i64(AUDIO_BITRATE)?;
    nsdictionary(&[
        ("AVFormatIDKey", &format),
        ("AVSampleRateKey", &rate),
        ("AVNumberOfChannelsKey", &channels),
        ("AVEncoderBitRateKey", &bitrate),
    ])
}

fn make_input(media_type: &str, settings: &Obj) -> Option<Obj> {
    let cls = class(c"AVAssetWriterInput")?;
    let media = nsstring(media_type)?;
    let allocated = send_id(cls, c"alloc");
    let init: unsafe extern "C-unwind" fn(Id, Id, Id, Id) -> Id = unsafe { msg_send_fn() };
    let input = Obj::owned(unsafe {
        init(
            allocated,
            sel(c"initWithMediaType:outputSettings:"),
            media.0,
            settings.0,
        )
    })?;
    let set_rt: unsafe extern "C-unwind" fn(Id, Id, super::objc::ObjcBool) = unsafe { msg_send_fn() };
    unsafe { set_rt(input.0, sel(c"setExpectsMediaDataInRealTime:"), flag(true)) };
    Some(input)
}

fn retime_sample(sbuf: Ref, offset_nanos: i64) -> Option<(CfOwned, i64)> {
    let zero = CMTime::zero();
    let mut timing = [CMSampleTimingInfo {
        duration: zero,
        presentation_time_stamp: zero,
        decode_time_stamp: zero,
    }; MAX_TIMING_ENTRIES];
    let mut count = 0isize;
    let status = unsafe {
        CMSampleBufferGetSampleTimingInfoArray(
            sbuf,
            MAX_TIMING_ENTRIES as isize,
            timing.as_mut_ptr(),
            &mut count,
        )
    };
    if status != 0 || count <= 0 {
        return None;
    }
    let mut first_pts = None;
    for entry in &mut timing[..count as usize] {
        if let Some(pts) = entry.presentation_time_stamp.to_nanos() {
            let shifted = (pts - offset_nanos).max(0);
            first_pts.get_or_insert(shifted);
            entry.presentation_time_stamp = CMTime::make(shifted, 1_000_000_000);
        }
        if let Some(dts) = entry.decode_time_stamp.to_nanos() {
            entry.decode_time_stamp = CMTime::make((dts - offset_nanos).max(0), 1_000_000_000);
        }
    }
    let first_pts = first_pts?;
    let mut out: Ref = null();
    let status =
        unsafe { CMSampleBufferCreateCopyWithNewTiming(null(), sbuf, count, timing.as_ptr(), &mut out) };
    if status != 0 {
        return None;
    }
    Some((CfOwned::from_create(out)?, first_pts))
}

impl FragmentedWriter {
    pub fn create(path: &Path, spec: &VideoSpec, with_audio: bool) -> Result<Self> {
        guarded("cannot set up the MP4 writer", || {
            Self::create_unguarded(path, spec, with_audio)
        })
    }

    fn create_unguarded(path: &Path, spec: &VideoSpec, with_audio: bool) -> Result<Self> {
        let _pool = Pool::enter();
        check_writer_support()?;
        let file = File::create(path)
            .map_err(|error| Error::failed(format!("cannot create MP4 file: {error}")))?;
        let bytes_written = Arc::new(AtomicU64::new(0));
        let write_failed = Arc::new(AtomicBool::new(false));

        let del_cls = segment_delegate_class()
            .ok_or_else(|| Error::unsupported("cannot register AVAssetWriterDelegate"))?;
        let delegate = Obj::owned(send_id(del_cls, c"new"))
            .ok_or_else(|| Error::failed("cannot allocate segment delegate"))?;

        let uttype_cls = class(c"UTType").unwrap();
        let mpeg4_str = nsstring("public.mpeg-4")
            .ok_or_else(|| Error::failed("cannot allocate UTType identifier"))?;
        let type_fn: unsafe extern "C-unwind" fn(Id, Id, Id) -> Id = unsafe { msg_send_fn() };
        let content_type = Obj::retain(unsafe {
            type_fn(uttype_cls, sel(c"typeWithIdentifier:"), mpeg4_str.0)
        })
        .ok_or_else(|| Error::unsupported("public.mpeg-4 UTType is unavailable"))?;

        let writer_cls = class(c"AVAssetWriter").unwrap();
        let init_ct: unsafe extern "C-unwind" fn(Id, Id, Id) -> Id = unsafe { msg_send_fn() };
        let writer = Obj::owned(unsafe {
            init_ct(
                send_id(writer_cls, c"alloc"),
                sel(c"initWithContentType:"),
                content_type.0,
            )
        })
        .ok_or_else(|| Error::failed("cannot initialize AVAssetWriter"))?;

        let profile = nsstring("MPEG4AppleHLS")
            .ok_or_else(|| Error::failed("cannot allocate profile string"))?;
        let set_obj: unsafe extern "C-unwind" fn(Id, Id, Id) = unsafe { msg_send_fn() };
        let set_time: unsafe extern "C-unwind" fn(Id, Id, CMTime) = unsafe { msg_send_fn() };
        unsafe {
            set_obj(writer.0, sel(c"setOutputFileTypeProfile:"), profile.0);
            set_time(
                writer.0,
                sel(c"setPreferredOutputSegmentInterval:"),
                CMTime::make(1, 1),
            );
            set_time(
                writer.0,
                sel(c"setInitialSegmentStartTime:"),
                CMTime::zero(),
            );
        }

        let v_settings = build_video_settings(spec)
            .ok_or_else(|| Error::failed("cannot build H.264 settings"))?;
        let video_input = make_input("vide", &v_settings)
            .ok_or_else(|| Error::failed("cannot create H.264 video input"))?;
        let can_add: unsafe extern "C-unwind" fn(Id, Id, Id) -> super::objc::ObjcBool =
            unsafe { msg_send_fn() };
        let add_in: unsafe extern "C-unwind" fn(Id, Id, Id) = unsafe { msg_send_fn() };
        if !truthy(unsafe { can_add(writer.0, sel(c"canAddInput:"), video_input.0) }) {
            return Err(Error::failed("H.264 encoder rejected video dimensions"));
        }
        unsafe { add_in(writer.0, sel(c"addInput:"), video_input.0) };

        let audio_input = if with_audio {
            let a_settings = build_audio_settings()
                .ok_or_else(|| Error::unsupported("cannot build AAC audio settings"))?;
            let input = make_input("soun", &a_settings)
                .ok_or_else(|| Error::unsupported("cannot create AAC audio input"))?;
            if !truthy(unsafe { can_add(writer.0, sel(c"canAddInput:"), input.0) }) {
                return Err(Error::unsupported(
                    "AAC audio track cannot be added to MP4 writer",
                ));
            }
            unsafe { add_in(writer.0, sel(c"addInput:"), input.0) };
            Some(input)
        } else {
            None
        };

        let sink_slot = AssocSlot::attach(
            delegate.0,
            &raw const SEGMENT_CTX_KEY,
            SegmentSink {
                file: Mutex::new(file),
                bytes_written: Arc::clone(&bytes_written),
                failed: Arc::clone(&write_failed),
            },
        );
        unsafe {
            set_obj(writer.0, sel(c"setDelegate:"), delegate.0);
        }

        let this = Self {
            writer,
            video_input,
            audio_input,
            _delegate: delegate,
            sink_slot,
            bytes_written,
            write_failed,
            last_video_pts: None,
            audio_next_frame: None,
        };

        if !send_bool(this.writer.0, c"startWriting") {
            let err = send_id(this.writer.0, c"error");
            return Err(Error::failed(format!(
                "cannot start MP4 writing: {}",
                error_text(err)
            )));
        }
        unsafe {
            set_time(
                this.writer.0,
                sel(c"startSessionAtSourceTime:"),
                CMTime::zero(),
            );
        }
        Ok(this)
    }

    pub fn bytes_written(&self) -> u64 {
        self.bytes_written.load(Ordering::Relaxed)
    }

    pub fn has_failed(&self) -> bool {
        self.write_failed.load(Ordering::Relaxed)
    }

    pub fn append_video(&mut self, sbuf: Ref, offset_nanos: i64) -> Appended {
        if self.has_failed() {
            return Appended::Failed;
        }
        let Some((retimed, pts_nanos)) = retime_sample(sbuf, offset_nanos) else {
            return Appended::Failed;
        };
        if self.last_video_pts.is_some_and(|prev| pts_nanos <= prev) {
            return Appended::Busy;
        }
        let appended = append_sample(self.writer.0, self.video_input.0, retimed.0);
        if appended == Appended::Written {
            self.last_video_pts = Some(pts_nanos);
        }
        appended
    }

    pub fn append_audio(&mut self, sbuf: Ref, offset_nanos: i64, raw_stamp_nanos: i64) -> Appended {
        let Some(audio_in) = &self.audio_input else {
            return Appended::Written;
        };
        if self.last_video_pts.is_none() {
            return Appended::Busy;
        }
        if self.has_failed() {
            return Appended::Failed;
        }
        let Some(pcm) = extract_pcm(sbuf) else {
            return Appended::Written;
        };
        let stereo = to_stereo_48k(&pcm.samples, pcm.channels, pcm.rate);
        let total_frames = stereo.len() / AUDIO_CHANNELS as usize;
        if total_frames == 0 {
            return Appended::Written;
        }
        let pts_nanos = (raw_stamp_nanos - offset_nanos).max(0);
        let raw_frame = (i128::from(pts_nanos) * 48_000 / 1_000_000_000) as i64;
        let (start_frame, slice) = match self.audio_next_frame {
            Some(next) if (raw_frame - next).abs() <= 480 => (next, &stereo[..]),
            Some(next) if raw_frame < next => {
                let skip = (next - raw_frame) as usize;
                if skip >= total_frames {
                    return Appended::Written;
                }
                (next, &stereo[skip * AUDIO_CHANNELS as usize..])
            }
            _ => (raw_frame.max(0), &stereo[..]),
        };
        let kept_frames = (slice.len() / AUDIO_CHANNELS as usize) as i64;
        let Some(audio_buf) = make_stereo_sample_buffer(slice, CMTime::make(start_frame, 48_000))
        else {
            return Appended::Failed;
        };
        let appended = append_sample(self.writer.0, audio_in.0, audio_buf.0);
        if appended == Appended::Written {
            self.audio_next_frame = Some(start_frame + kept_frames);
        }
        appended
    }

    pub fn cancel(&mut self) {
        let _pool = Pool::enter();
        let cancel_fn: unsafe extern "C-unwind" fn(Id, Id) = unsafe { msg_send_fn() };
        if let Err(error) = guarded("cannot cancel the MP4 writer", || {
            unsafe { cancel_fn(self.writer.0, sel(c"cancelWriting")) };
            Ok(())
        }) {
            log::warn!("{error}");
        }
    }

    pub fn finish(mut self, duration_nanos: i64) -> Result<()> {
        let _pool = Pool::enter();
        let Some(last_v) = self.last_video_pts else {
            self.cancel();
            return Err(Error::failed("no video frames were recorded"));
        };
        let audio_end_ns = self
            .audio_next_frame
            .map_or(0, |f| (i128::from(f) * 1_000_000_000 / 48_000) as i64);
        let end_nanos = duration_nanos.max(last_v + 1_000_000).max(audio_end_ns);
        let end_fn: unsafe extern "C-unwind" fn(Id, Id, CMTime) = unsafe { msg_send_fn() };
        let mark_fn: unsafe extern "C-unwind" fn(Id, Id) = unsafe { msg_send_fn() };
        let finish_fn: unsafe extern "C-unwind" fn(Id, Id, *const c_void) = unsafe { msg_send_fn() };
        let (block, rx) = once_zero();
        if send_isize(self.writer.0, c"status") != WRITING_STATUS {
            return Err(self.why_it_stopped());
        }
        guarded("cannot finish the MP4 file", || unsafe {
            end_fn(
                self.writer.0,
                sel(c"endSessionAtSourceTime:"),
                CMTime::make(end_nanos, 1_000_000_000),
            );
            mark_fn(self.video_input.0, sel(c"markAsFinished"));
            if let Some(audio) = &self.audio_input {
                mark_fn(audio.0, sel(c"markAsFinished"));
            }
            finish_fn(
                self.writer.0,
                sel(c"finishWritingWithCompletionHandler:"),
                block2::RcBlock::as_ptr(&block).cast(),
            );
            Ok(())
        })?;
        rx.recv_timeout(FINISH_TIMEOUT)
            .map_err(|_| Error::timeout("finalizing MP4 file timed out"))?;
        if self.has_failed() {
            return Err(Error::failed("failed to flush MP4 segments to disk"));
        }
        if send_isize(self.writer.0, c"status") == COMPLETED_STATUS {
            Ok(())
        } else {
            Err(self.why_it_stopped())
        }
    }

    fn why_it_stopped(&self) -> Error {
        let why = send_id(self.writer.0, c"error");
        Error::failed(format!("MP4 writer did not complete: {}", error_text(why)))
    }
}

fn append_sample(writer: Id, input: Id, sbuf: Ref) -> Appended {
    if send_isize(writer, c"status") != WRITING_STATUS {
        return Appended::Failed;
    }
    if !send_bool(input, c"isReadyForMoreMediaData") {
        return Appended::Busy;
    }
    let append_fn: unsafe extern "C-unwind" fn(Id, Id, Ref) -> super::objc::ObjcBool =
        unsafe { msg_send_fn() };
    match guarded("cannot append to the MP4 file", || {
        Ok(truthy(unsafe { append_fn(input, sel(c"appendSampleBuffer:"), sbuf) }))
    }) {
        Ok(true) => Appended::Written,
        Ok(false) => Appended::Failed,
        Err(error) => {
            log::warn!("{error}");
            Appended::Failed
        }
    }
}

struct PcmChunk {
    rate: f64,
    channels: usize,
    samples: Vec<f32>,
}

fn decode_channel_buffer(buf: &AudioBuffer, is_float: bool) -> Vec<f32> {
    if buf.data.is_null() || buf.data_byte_size == 0 {
        return Vec::new();
    }
    let bytes = unsafe { std::slice::from_raw_parts(buf.data.cast::<u8>(), buf.data_byte_size as usize) };
    if is_float {
        bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| {
                let v = f32::from_ne_bytes(*c);
                if v.is_finite() { v.clamp(-1.0, 1.0) } else { 0.0 }
            })
            .collect()
    } else {
        bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| f32::from(i16::from_ne_bytes(*c)) / 32_768.0)
            .collect()
    }
}

fn extract_pcm(sbuf: Ref) -> Option<PcmChunk> {
    let format = unsafe { CMSampleBufferGetFormatDescription(sbuf) };
    if format.is_null() {
        return None;
    }
    let desc_ptr = unsafe { CMAudioFormatDescriptionGetStreamBasicDescription(format) };
    if desc_ptr.is_null() {
        return None;
    }
    let desc = unsafe { *desc_ptr };
    let is_float = desc.format_flags & IS_FLOAT != 0;
    let valid_depth = (is_float && desc.bits_per_channel == 32)
        || (desc.format_flags & IS_SIGNED_INTEGER != 0 && desc.bits_per_channel == 16);
    let channels = desc.channels_per_frame as usize;
    if desc.format_id != LINEAR_PCM || !valid_depth || channels == 0 || desc.sample_rate <= 0.0 {
        return None;
    }
    let interleaved = desc.format_flags & IS_NON_INTERLEAVED == 0;
    let mut needed = 0usize;
    unsafe {
        CMSampleBufferGetAudioBufferListWithRetainedBlockBuffer(
            sbuf,
            &mut needed,
            null_mut(),
            0,
            null(),
            null(),
            ASSURE_16_BYTE_ALIGNMENT,
            null_mut(),
        );
    }
    if needed < size_of::<AudioBufferList>() {
        return None;
    }
    let mut storage = vec![0u128; needed.div_ceil(size_of::<u128>())];
    let list = storage.as_mut_ptr().cast::<AudioBufferList>();
    let mut block: Ref = null();
    let status = unsafe {
        CMSampleBufferGetAudioBufferListWithRetainedBlockBuffer(
            sbuf,
            null_mut(),
            list,
            needed,
            null(),
            null(),
            ASSURE_16_BYTE_ALIGNMENT,
            &mut block,
        )
    };
    let _block = CfOwned::from_create(block);
    if status != 0 {
        return None;
    }
    let count = unsafe { (*list).number_buffers } as usize;
    if count == 0 {
        return None;
    }
    let buffers =
        unsafe { std::slice::from_raw_parts((&raw const (*list).buffers).cast::<AudioBuffer>(), count) };
    if interleaved {
        let samples = decode_channel_buffer(&buffers[0], is_float);
        (!samples.is_empty()).then_some(PcmChunk {
            rate: desc.sample_rate,
            channels,
            samples,
        })
    } else {
        let used = count.min(channels);
        let planes: Vec<Vec<f32>> = buffers[..used]
            .iter()
            .map(|b| decode_channel_buffer(b, is_float))
            .collect();
        let frames = planes.iter().map(Vec::len).min().unwrap_or(0);
        if frames == 0 || used == 0 {
            return None;
        }
        let mut samples = Vec::with_capacity(frames * used);
        for f in 0..frames {
            for plane in &planes {
                samples.push(plane[f]);
            }
        }
        Some(PcmChunk {
            rate: desc.sample_rate,
            channels: used,
            samples,
        })
    }
}

fn to_stereo_48k(samples: &[f32], channels: usize, rate: f64) -> Vec<f32> {
    if channels == 0 || samples.len() < channels {
        return Vec::new();
    }
    let in_frames = samples.len() / channels;
    let out_frames = if (rate - AUDIO_RATE).abs() < 0.5 {
        in_frames
    } else {
        ((in_frames as f64) * AUDIO_RATE / rate).round().max(1.0) as usize
    };
    let mut out = Vec::with_capacity(out_frames * 2);
    for i in 0..out_frames {
        let src_idx = if out_frames == in_frames {
            i
        } else {
            ((i as f64) * rate / AUDIO_RATE).floor() as usize
        }
        .min(in_frames - 1);
        let base = src_idx * channels;
        let left = samples[base];
        let right = if channels >= 2 {
            samples[base + 1]
        } else {
            left
        };
        out.push(left);
        out.push(right);
    }
    out
}

fn make_stereo_sample_buffer(samples: &[f32], pts: CMTime) -> Option<CfOwned> {
    let frames = samples.len() / AUDIO_CHANNELS as usize;
    if frames == 0 {
        return None;
    }
    let asbd = AudioStreamBasicDescription {
        sample_rate: AUDIO_RATE,
        format_id: LINEAR_PCM,
        format_flags: IS_FLOAT | IS_PACKED,
        bytes_per_packet: 4 * AUDIO_CHANNELS,
        frames_per_packet: 1,
        bytes_per_frame: 4 * AUDIO_CHANNELS,
        channels_per_frame: AUDIO_CHANNELS,
        bits_per_channel: 32,
        reserved: 0,
    };
    let mut format: Ref = null();
    if unsafe {
        CMAudioFormatDescriptionCreate(null(), &asbd, 0, null(), 0, null(), null(), &mut format)
    } != 0
    {
        return None;
    }
    let format = CfOwned::from_create(format)?;
    let byte_len = frames * (AUDIO_CHANNELS as usize) * size_of::<f32>();
    let mut block: Ref = null();
    if unsafe {
        CMBlockBufferCreateWithMemoryBlock(
            null(),
            null_mut(),
            byte_len,
            null(),
            null(),
            0,
            byte_len,
            0,
            &mut block,
        )
    } != 0
    {
        return None;
    }
    let block = CfOwned::from_create(block)?;
    if unsafe {
        CMBlockBufferReplaceDataBytes(samples.as_ptr().cast(), block.0, 0, byte_len)
    } != 0
    {
        return None;
    }
    let mut sbuf: Ref = null();
    let status = unsafe {
        CMAudioSampleBufferCreateReadyWithPacketDescriptions(
            null(),
            block.0,
            format.0,
            frames as isize,
            pts,
            null(),
            &mut sbuf,
        )
    };
    if status != 0 {
        return None;
    }
    CfOwned::from_create(sbuf)
}
