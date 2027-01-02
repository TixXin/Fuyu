use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use app_system_base::{Code, Error, Result, os_error, subscription::Subscription};
use fuyu_system_sound::record::{PERMISSION, SAMPLE_RATE, StopReason};
use windows::{
    Win32::{
        Foundation::{
            CloseHandle, E_ACCESSDENIED, E_NOINTERFACE, ERROR_NOT_FOUND, HANDLE, PROPERTYKEY,
            WAIT_OBJECT_0,
        },
        Media::Audio::{
            AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_E_DEVICE_INVALIDATED,
            AUDCLNT_E_SERVICE_NOT_RUNNING, AUDCLNT_E_UNSUPPORTED_FORMAT, AUDCLNT_SHAREMODE_SHARED,
            AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, AUDCLNT_STREAMFLAGS_EVENTCALLBACK,
            AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, DEVICE_STATE, EDataFlow, ERole,
            IAudioCaptureClient, IAudioClient, IMMDevice, IMMDeviceEnumerator,
            IMMNotificationClient, IMMNotificationClient_Impl, MMDeviceEnumerator, WAVEFORMATEX,
            eCapture, eConsole, eMultimedia,
        },
        System::{
            Com::{
                CLSCTX_ALL, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance,
                CoInitializeEx, CoTaskMemFree, CoUninitialize,
            },
            Threading::{CreateEventW, SetEvent, WaitForSingleObject},
        },
    },
    core::{HRESULT, PCWSTR, PWSTR},
};
use windows_core::implement;

use super::{Backend, CaptureEvent, SampleSink, SleepDetector};

const BUFFER_HNS: i64 = 1_000_000;
const WAIT_MS: u32 = 40;
const POLL_SLEEP: Duration = Duration::from_millis(10);
const RECOVER_WINDOW: Duration = Duration::from_millis(1_500);
const RECOVER_STEP: Duration = Duration::from_millis(150);
const WAVE_FORMAT_PCM_TAG: u16 = 1;
const WAVE_FORMAT_IEEE_FLOAT_TAG: u16 = 3;
const WAVE_FORMAT_EXTENSIBLE_TAG: u16 = 0xFFFE;
const CLASS_NOT_REGISTERED: HRESULT = HRESULT(0x8004_0154u32 as i32);
const SUBTYPE_PCM: [u8; 16] = [
    0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x10, 0x00, 0x80, 0x00, 0x00, 0xAA, 0x00, 0x38, 0x9B, 0x71,
];
const SUBTYPE_IEEE_FLOAT: [u8; 16] = [
    0x03, 0x00, 0x00, 0x00, 0x00, 0x00, 0x10, 0x00, 0x80, 0x00, 0x00, 0xAA, 0x00, 0x38, 0x9B, 0x71,
];

struct Apartment(bool);

impl Apartment {
    fn enter() -> Self {
        Self(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok())
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() };
        }
    }
}

struct EventHandle(HANDLE);

unsafe impl Send for EventHandle {}
unsafe impl Sync for EventHandle {}

impl EventHandle {
    fn create() -> windows::core::Result<Self> {
        let handle = unsafe { CreateEventW(None, false, false, None) }?;
        Ok(Self(handle))
    }

    fn signal(&self) {
        let _ = unsafe { SetEvent(self.0) };
    }

    fn wait(&self, millis: u32) -> bool {
        unsafe { WaitForSingleObject(self.0, millis) == WAIT_OBJECT_0 }
    }
}

impl Drop for EventHandle {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

#[derive(Clone, Copy)]
enum SampleEncoding {
    Float32,
    Pcm16,
    Pcm24,
    Pcm32,
}

#[derive(Clone, Copy)]
struct StreamFormat {
    rate: f64,
    channels: usize,
    encoding: SampleEncoding,
}

fn target_wave_format() -> WAVEFORMATEX {
    WAVEFORMATEX {
        wFormatTag: WAVE_FORMAT_IEEE_FLOAT_TAG,
        nChannels: 1,
        nSamplesPerSec: SAMPLE_RATE,
        nAvgBytesPerSec: SAMPLE_RATE * 4,
        nBlockAlign: 4,
        wBitsPerSample: 32,
        cbSize: 0,
    }
}

fn parse_wave_format(raw: *const WAVEFORMATEX) -> Option<StreamFormat> {
    let header = unsafe { raw.as_ref()? };
    let channels = usize::from(header.nChannels);
    let rate = f64::from(header.nSamplesPerSec);
    if channels == 0 || rate < 1.0 {
        return None;
    }
    let bits = header.wBitsPerSample;
    let bytes_per_sample = match bits {
        16 => 2usize,
        24 => 3usize,
        32 => 4usize,
        _ => return None,
    };
    if usize::from(header.nBlockAlign) != channels.checked_mul(bytes_per_sample)? {
        return None;
    }
    let encoding = match header.wFormatTag {
        WAVE_FORMAT_IEEE_FLOAT_TAG if bits == 32 => SampleEncoding::Float32,
        WAVE_FORMAT_PCM_TAG if bits == 16 => SampleEncoding::Pcm16,
        WAVE_FORMAT_PCM_TAG if bits == 24 => SampleEncoding::Pcm24,
        WAVE_FORMAT_PCM_TAG if bits == 32 => SampleEncoding::Pcm32,
        WAVE_FORMAT_EXTENSIBLE_TAG if header.cbSize >= 22 => {
            let ext = unsafe {
                std::slice::from_raw_parts(
                    raw.cast::<u8>().add(size_of::<WAVEFORMATEX>()),
                    22,
                )
            };
            let subtype = &ext[6..22];
            if subtype == SUBTYPE_IEEE_FLOAT && bits == 32 {
                SampleEncoding::Float32
            } else if subtype == SUBTYPE_PCM {
                match bits {
                    16 => SampleEncoding::Pcm16,
                    24 => SampleEncoding::Pcm24,
                    32 => SampleEncoding::Pcm32,
                    _ => return None,
                }
            } else {
                return None;
            }
        }
        _ => return None,
    };
    Some(StreamFormat {
        rate,
        channels,
        encoding,
    })
}

fn decode_samples(
    data: *const u8,
    frames: usize,
    format: StreamFormat,
    silent: bool,
) -> Vec<f32> {
    let count = frames.saturating_mul(format.channels);
    if count == 0 {
        return Vec::new();
    }
    if silent || data.is_null() {
        return vec![0.0; count];
    }
    match format.encoding {
        SampleEncoding::Float32 => {
            let bytes = unsafe { std::slice::from_raw_parts(data, count * 4) };
            bytes
                .as_chunks::<4>()
                .0
                .iter()
                .map(|chunk| f32::from_le_bytes(*chunk))
                .collect()
        }
        SampleEncoding::Pcm16 => {
            let bytes = unsafe { std::slice::from_raw_parts(data, count * 2) };
            bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|chunk| f32::from(i16::from_le_bytes(*chunk)) / 32_768.0)
                .collect()
        }
        SampleEncoding::Pcm24 => {
            let bytes = unsafe { std::slice::from_raw_parts(data, count * 3) };
            bytes
                .as_chunks::<3>()
                .0
                .iter()
                .map(|chunk| {
                    let sign = if chunk[2] & 0x80 != 0 { 0xFF } else { 0x00 };
                    let value = i32::from_le_bytes([chunk[0], chunk[1], chunk[2], sign]);
                    value as f32 / 8_388_608.0
                })
                .collect()
        }
        SampleEncoding::Pcm32 => {
            let bytes = unsafe { std::slice::from_raw_parts(data, count * 4) };
            bytes
                .as_chunks::<4>()
                .0
                .iter()
                .map(|chunk| {
                    let value = i32::from_le_bytes(*chunk);
                    (f64::from(value) / 2_147_483_648.0) as f32
                })
                .collect()
        }
    }
}

fn map_open_error(error: windows::core::Error) -> Error {
    let code = error.code();
    if code == E_ACCESSDENIED {
        Error::os_permission(PERMISSION, "microphone permission was denied by Windows")
    } else if code == HRESULT::from_win32(ERROR_NOT_FOUND.0) {
        Error::not_found("no microphone is available")
    } else if code == E_NOINTERFACE
        || code == CLASS_NOT_REGISTERED
        || code == AUDCLNT_E_SERVICE_NOT_RUNNING
    {
        Error::unsupported("Windows audio capture is unavailable")
    } else {
        os_error(error)
    }
}

fn enumerator() -> windows::core::Result<IMMDeviceEnumerator> {
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_INPROC_SERVER) }
}

fn default_capture_device(devices: &IMMDeviceEnumerator) -> windows::core::Result<IMMDevice> {
    unsafe { devices.GetDefaultAudioEndpoint(eCapture, eConsole) }
        .or_else(|_| unsafe { devices.GetDefaultAudioEndpoint(eCapture, eMultimedia) })
}

struct CoWide(PWSTR);

impl Drop for CoWide {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { CoTaskMemFree(Some(self.0.0.cast())) };
        }
    }
}

fn device_id(device: &IMMDevice) -> Option<Vec<u16>> {
    let raw = CoWide(unsafe { device.GetId() }.ok()?);
    (!raw.0.is_null()).then(|| unsafe { raw.0.as_wide() }.to_vec())
}

fn should_reopen_for_default(
    current_id: Option<&[u16]>,
    next_default: Option<Option<&[u16]>>,
) -> bool {
    match (current_id, next_default) {
        (Some(current), Some(Some(next))) => current != next,
        _ => true,
    }
}

struct CaptureStream {
    client: IAudioClient,
    capture: IAudioCaptureClient,
    format: StreamFormat,
    device_id: Option<Vec<u16>>,
    event_driven: bool,
}

struct MixFormat(*mut WAVEFORMATEX);

impl Drop for MixFormat {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { CoTaskMemFree(Some(self.0.cast())) };
        }
    }
}

impl CaptureStream {
    fn open(devices: &IMMDeviceEnumerator, wake: &EventHandle) -> Result<Self> {
        let device = default_capture_device(devices).map_err(map_open_error)?;
        let id = device_id(&device);
        let mut stream = match Self::init_target(&device, wake) {
            Ok(stream) => stream,
            Err(error) if error.code == Code::OsPermission => return Err(error),
            Err(_) => Self::init_mix(&device, wake)?,
        };
        stream.device_id = id;
        Ok(stream)
    }

    fn activate(device: &IMMDevice) -> Result<IAudioClient> {
        unsafe { device.Activate(CLSCTX_ALL, None) }.map_err(map_open_error)
    }

    fn init_target(device: &IMMDevice, wake: &EventHandle) -> Result<Self> {
        let wave = target_wave_format();
        let convert = AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
        let client = Self::activate(device)?;
        let (client, event_driven) = match unsafe {
            client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                convert | AUDCLNT_STREAMFLAGS_EVENTCALLBACK,
                BUFFER_HNS,
                0,
                &wave,
                None,
            )
        } {
            Ok(()) => {
                let event_driven = unsafe { client.SetEventHandle(wake.0) }.is_ok();
                (client, event_driven)
            }
            Err(error) if error.code() == E_ACCESSDENIED => return Err(map_open_error(error)),
            Err(_) => {
                drop(client);
                let client = Self::activate(device)?;
                unsafe {
                    client.Initialize(
                        AUDCLNT_SHAREMODE_SHARED,
                        convert,
                        BUFFER_HNS,
                        0,
                        &wave,
                        None,
                    )
                }
                .map_err(map_open_error)?;
                (client, false)
            }
        };
        let capture: IAudioCaptureClient = unsafe { client.GetService() }.map_err(map_open_error)?;
        unsafe { client.Start() }.map_err(map_open_error)?;
        Ok(Self {
            client,
            capture,
            format: StreamFormat {
                rate: f64::from(SAMPLE_RATE),
                channels: 1,
                encoding: SampleEncoding::Float32,
            },
            device_id: None,
            event_driven,
        })
    }

    fn init_mix(device: &IMMDevice, wake: &EventHandle) -> Result<Self> {
        let client = Self::activate(device)?;
        let mix = MixFormat(unsafe { client.GetMixFormat() }.map_err(map_open_error)?);
        let parsed = parse_wave_format(mix.0);
        let init_event = unsafe {
            client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_EVENTCALLBACK,
                BUFFER_HNS,
                0,
                mix.0,
                None,
            )
        };
        let (client, event_driven) = match init_event {
            Ok(()) => {
                let event_driven = unsafe { client.SetEventHandle(wake.0) }.is_ok();
                (client, event_driven)
            }
            Err(error) if error.code() == E_ACCESSDENIED => return Err(map_open_error(error)),
            Err(error) if error.code() == AUDCLNT_E_UNSUPPORTED_FORMAT => {
                return Err(Error::unsupported("unsupported microphone audio format"));
            }
            Err(_) => {
                drop(client);
                let client = Self::activate(device)?;
                unsafe {
                    client.Initialize(AUDCLNT_SHAREMODE_SHARED, 0, BUFFER_HNS, 0, mix.0, None)
                }
                .map_err(map_open_error)?;
                (client, false)
            }
        };
        drop(mix);
        let format = parsed.ok_or_else(|| Error::unsupported("unsupported microphone audio format"))?;
        let capture: IAudioCaptureClient = unsafe { client.GetService() }.map_err(map_open_error)?;
        unsafe { client.Start() }.map_err(map_open_error)?;
        Ok(Self {
            client,
            capture,
            format,
            device_id: None,
            event_driven,
        })
    }

    fn drain(&self, sink: &mut SampleSink) -> std::result::Result<bool, windows::core::Error> {
        while unsafe { self.capture.GetNextPacketSize() }? > 0 {
            let mut data = std::ptr::null_mut();
            let mut frames = 0u32;
            let mut flags = 0u32;
            unsafe {
                self.capture
                    .GetBuffer(&mut data, &mut frames, &mut flags, None, None)
            }?;
            let silent = flags & (AUDCLNT_BUFFERFLAGS_SILENT.0 as u32) != 0;
            let samples = decode_samples(data, frames as usize, self.format, silent);
            unsafe { self.capture.ReleaseBuffer(frames) }?;
            if !samples.is_empty()
                && !sink(CaptureEvent::Samples {
                    rate: self.format.rate,
                    channels: self.format.channels,
                    samples,
                })
            {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

impl Drop for CaptureStream {
    fn drop(&mut self) {
        let _ = unsafe { self.client.Stop() };
    }
}

#[implement(IMMNotificationClient)]
struct DeviceListener {
    changed: Arc<AtomicBool>,
    wake: Arc<EventHandle>,
}

impl DeviceListener_Impl {
    fn mark_changed(&self) -> windows::core::Result<()> {
        self.changed.store(true, Ordering::SeqCst);
        self.wake.signal();
        Ok(())
    }
}

impl IMMNotificationClient_Impl for DeviceListener_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> windows::core::Result<()> {
        self.mark_changed()
    }

    fn OnDeviceAdded(&self, _: &PCWSTR) -> windows::core::Result<()> {
        Ok(())
    }

    fn OnDeviceRemoved(&self, _: &PCWSTR) -> windows::core::Result<()> {
        self.mark_changed()
    }

    fn OnDefaultDeviceChanged(
        &self,
        flow: EDataFlow,
        _: ERole,
        _: &PCWSTR,
    ) -> windows::core::Result<()> {
        if flow == eCapture {
            self.mark_changed()
        } else {
            Ok(())
        }
    }

    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> windows::core::Result<()> {
        Ok(())
    }
}

struct NotificationGuard {
    devices: IMMDeviceEnumerator,
    client: IMMNotificationClient,
}

impl Drop for NotificationGuard {
    fn drop(&mut self) {
        let _ = unsafe { self.devices.UnregisterEndpointNotificationCallback(&self.client) };
    }
}

fn reopen(
    devices: &IMMDeviceEnumerator,
    wake: &EventHandle,
    changed: &AtomicBool,
    stop: &AtomicBool,
    sleep: &SleepDetector,
) -> Option<CaptureStream> {
    let deadline = Instant::now() + RECOVER_WINDOW;
    while !stop.load(Ordering::Acquire) {
        if sleep.slept() {
            return None;
        }
        changed.store(false, Ordering::SeqCst);
        if let Ok(stream) = CaptureStream::open(devices, wake) {
            return Some(stream);
        }
        if Instant::now() >= deadline {
            return None;
        }
        thread::sleep(RECOVER_STEP);
    }
    None
}

fn capture_loop(
    mut sink: SampleSink,
    stop: Arc<AtomicBool>,
    wake: Arc<EventHandle>,
    ready: mpsc::Sender<Result<()>>,
) {
    let _apartment = Apartment::enter();
    let devices = match enumerator().map_err(map_open_error) {
        Ok(devices) => devices,
        Err(error) => {
            let _ = ready.send(Err(error));
            return;
        }
    };
    let changed = Arc::new(AtomicBool::new(false));
    let client: IMMNotificationClient = DeviceListener {
        changed: Arc::clone(&changed),
        wake: Arc::clone(&wake),
    }
    .into();
    let _guard = unsafe { devices.RegisterEndpointNotificationCallback(&client) }
        .is_ok()
        .then(|| NotificationGuard {
            devices: devices.clone(),
            client,
        });
    let mut stream = match CaptureStream::open(&devices, &wake) {
        Ok(stream) => stream,
        Err(error) => {
            let _ = ready.send(Err(error));
            return;
        }
    };
    let sleep = SleepDetector::now();
    let _ = ready.send(Ok(()));

    while !stop.load(Ordering::Acquire) {
        if sleep.slept() {
            let _ = sink(CaptureEvent::Ended {
                reason: StopReason::Sleep,
                error: None,
            });
            break;
        }
        let mut need_reopen = match stream.drain(&mut sink) {
            Ok(true) => false,
            Ok(false) => break,
            Err(error) if error.code() == AUDCLNT_E_DEVICE_INVALIDATED => true,
            Err(error) => {
                let _ = sink(CaptureEvent::Ended {
                    reason: StopReason::Failed,
                    error: Some(error.to_string()),
                });
                break;
            }
        };
        if !need_reopen && changed.swap(false, Ordering::SeqCst) {
            let next = default_capture_device(&devices)
                .ok()
                .map(|dev| device_id(&dev));
            need_reopen = should_reopen_for_default(
                stream.device_id.as_deref(),
                next.as_ref().map(Option::as_deref),
            );
        }
        if need_reopen {
            drop(stream);
            if stop.load(Ordering::Acquire) {
                break;
            }
            if sleep.slept() {
                let _ = sink(CaptureEvent::Ended {
                    reason: StopReason::Sleep,
                    error: None,
                });
                break;
            }
            match reopen(&devices, &wake, &changed, &stop, &sleep) {
                Some(next) => {
                    stream = next;
                }
                None => {
                    if !stop.load(Ordering::Acquire) {
                        let reason = if sleep.slept() {
                            StopReason::Sleep
                        } else {
                            StopReason::DeviceLost
                        };
                        let _ = sink(CaptureEvent::Ended {
                            reason,
                            error: None,
                        });
                    }
                    return;
                }
            }
        } else if stream.event_driven {
            wake.wait(WAIT_MS);
        } else {
            thread::sleep(POLL_SLEEP);
        }
    }
}

pub struct System;

fn stopper(
    stop: Arc<AtomicBool>,
    wake: Arc<EventHandle>,
    thread: JoinHandle<()>,
) -> Subscription {
    Subscription::new(move || {
        stop.store(true, Ordering::SeqCst);
        wake.signal();
        if thread.thread().id() != thread::current().id() {
            let _ = thread.join();
        }
    })
}

impl Backend for System {
    fn open(&self, sink: SampleSink) -> Result<Subscription> {
        let wake = Arc::new(EventHandle::create().map_err(map_open_error)?);
        let stop = Arc::new(AtomicBool::new(false));
        let (ready, started) = mpsc::channel();
        let thread = thread::Builder::new()
            .name("fuyu-mic-record".into())
            .spawn({
                let stop = Arc::clone(&stop);
                let wake = Arc::clone(&wake);
                move || capture_loop(sink, stop, wake, ready)
            })
            .map_err(|error| Error::failed(error.to_string()))?;
        match started.recv() {
            Ok(Ok(())) => Ok(stopper(stop, wake, thread)),
            Ok(Err(error)) => {
                stop.store(true, Ordering::SeqCst);
                wake.signal();
                let _ = thread.join();
                Err(error)
            }
            Err(_) => {
                let _ = thread.join();
                Err(Error::failed("microphone capture thread stopped"))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::should_reopen_for_default;

    #[test]
    fn unchanged_default_capture_id_ignores_unrelated_endpoint_notifications() {
        let mic_a = [1u16, 2, 3];
        let mic_b = [1u16, 2, 4];
        assert!(!should_reopen_for_default(Some(&mic_a), Some(Some(&mic_a))));
        assert!(should_reopen_for_default(Some(&mic_a), Some(Some(&mic_b))));
        assert!(should_reopen_for_default(Some(&mic_a), None));
        assert!(should_reopen_for_default(Some(&mic_a), Some(None)));
        assert!(should_reopen_for_default(None, Some(Some(&mic_a))));
    }
}
