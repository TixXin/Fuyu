use std::{path::Path, sync::Arc};

use app_system_base::{Error, Result};
use fuyu_system_capture::screen::Rect;
use windows::{
    Foundation::{TimeSpan, TypedEventHandler},
    Graphics::{
        Capture::{Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession},
        DirectX::{Direct3D11::IDirect3DDevice, DirectXPixelFormat},
        SizeInt32,
    },
    Win32::{
        Foundation::{E_FAIL, FreeLibrary, HMODULE, HWND, POINT, RECT},
        Graphics::{
            Direct3D::D3D_DRIVER_TYPE_HARDWARE,
            Direct3D11::{
                D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_BOX,
                D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
                D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, D3D11CreateDevice,
                ID3D11Device, ID3D11DeviceContext, ID3D11Multithread, ID3D11RenderTargetView,
                ID3D11Texture2D,
            },
            Dxgi::{
                Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC},
                IDXGIDevice,
            },
            Gdi::{GetMonitorInfoW, HMONITOR, MONITOR_DEFAULTTONULL, MONITORINFO, MonitorFromPoint},
        },
        Media::MediaFoundation::{
            CODECAPI_AVEncCommonRateControlMode, CODECAPI_AVEncMPVGOPSize, IMF2DBuffer,
            IMFAttributes, IMFDXGIDeviceManager, IMFMediaType, IMFSinkWriter, MFAudioFormat_AAC,
            MFAudioFormat_PCM, MFCreateAttributes, MFCreateDXGIDeviceManager,
            MFCreateDXGISurfaceBuffer, MFCreateMediaType, MFCreateMemoryBuffer, MFCreateSample,
            MFCreateSinkWriterFromURL, MFMediaType_Audio, MFMediaType_Video, MFSTARTUP_FULL,
            MFShutdown, MFStartup, MFTranscodeContainerType_FMPEG4, MF_MT_AUDIO_AVG_BYTES_PER_SECOND,
            MF_MT_AUDIO_BITS_PER_SAMPLE, MF_MT_AUDIO_BLOCK_ALIGNMENT, MF_MT_AUDIO_NUM_CHANNELS,
            MF_MT_AUDIO_SAMPLES_PER_SECOND, MF_MT_AVG_BITRATE, MF_MT_DEFAULT_STRIDE,
            MF_MT_FRAME_RATE, MF_MT_FRAME_SIZE, MF_MT_INTERLACE_MODE, MF_MT_MAJOR_TYPE,
            MF_MT_MPEG2_PROFILE, MF_MT_PIXEL_ASPECT_RATIO, MF_MT_SUBTYPE,
            MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, MF_SINK_WRITER_D3D_MANAGER,
            MF_TRANSCODE_CONTAINERTYPE, MF_VERSION, MFVideoFormat_H264, MFVideoFormat_RGB32,
            MFVideoInterlace_Progressive, eAVEncCommonRateControlMode_UnconstrainedVBR,
            eAVEncH264VProfile_High,
        },
        Storage::FileSystem::GetDiskFreeSpaceExW,
        System::{
            LibraryLoader::{LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW},
            Performance::{QueryPerformanceCounter, QueryPerformanceFrequency},
            WinRT::{
                Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess},
                Graphics::Capture::IGraphicsCaptureItemInterop,
            },
        },
    },
    core::{GUID, HSTRING, Interface, factory, w},
};

use crate::record::format::{AUDIO_CHANNELS, AUDIO_SAMPLE_RATE, even, fit};

const AAC_BYTES_PER_SECOND: u32 = 20_000;
const D3D11_MAX_SIDE: u32 = 16_384;

pub(super) fn ensure_supported() -> Result<()> {
    let wgc_ok = GraphicsCaptureSession::IsSupported().unwrap_or(false);
    if !wgc_ok {
        return Err(Error::unsupported(
            "Windows Graphics Capture is unavailable on this system",
        ));
    }
    for dll in [w!("mfplat.dll"), w!("mfreadwrite.dll")] {
        match unsafe { LoadLibraryExW(dll, None, LOAD_LIBRARY_SEARCH_SYSTEM32) } {
            Ok(module) => {
                let _ = unsafe { FreeLibrary(module) };
            }
            Err(_) => {
                return Err(Error::unsupported(
                    "Media Foundation is unavailable on this Windows edition",
                ));
            }
        }
    }
    Ok(())
}

pub(super) fn qpc_now() -> i64 {
    let (mut count, mut frequency) = (0i64, 0i64);
    unsafe {
        let _ = QueryPerformanceCounter(&mut count);
        let _ = QueryPerformanceFrequency(&mut frequency);
    }
    if frequency <= 0 {
        return 0;
    }
    (i128::from(count) * 10_000_000 / i128::from(frequency)) as i64
}

pub(super) fn free_disk_bytes(path: &Path) -> Option<u64> {
    let folder = path.parent()?;
    let wide = HSTRING::from(folder.as_os_str());
    let mut free = 0u64;
    unsafe { GetDiskFreeSpaceExW(&wide, Some(&mut free), None, None) }
        .ok()
        .map(|()| free)
}

#[derive(Clone)]
pub(super) struct Gpu {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    direct3d: IDirect3DDevice,
}

unsafe impl Send for Gpu {}
unsafe impl Sync for Gpu {}

#[derive(Clone)]
pub(super) struct GpuFrame(ID3D11Texture2D);

unsafe impl Send for GpuFrame {}

impl GpuFrame {
    pub fn texture(&self) -> &ID3D11Texture2D {
        &self.0
    }
}

impl Gpu {
    pub fn create() -> windows::core::Result<Self> {
        let (mut device, mut context) = (None, None);
        let flags = D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT;
        let created = unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                flags,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )
        };
        if created.is_err() {
            unsafe {
                D3D11CreateDevice(
                    None,
                    D3D_DRIVER_TYPE_HARDWARE,
                    HMODULE::default(),
                    D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                    None,
                    D3D11_SDK_VERSION,
                    Some(&mut device),
                    None,
                    Some(&mut context),
                )
            }?;
        }
        let (device, context) = device
            .zip(context)
            .ok_or_else(|| windows::core::Error::from(E_FAIL))?;
        let _ = unsafe {
            device
                .cast::<ID3D11Multithread>()?
                .SetMultithreadProtected(true)
        };
        let dxgi: IDXGIDevice = device.cast()?;
        let direct3d = unsafe { CreateDirect3D11DeviceFromDXGIDevice(&dxgi) }?.cast()?;
        Ok(Self {
            device,
            context,
            direct3d,
        })
    }

    pub fn device(&self) -> &ID3D11Device {
        &self.device
    }

    fn copy_subregion(
        &self,
        source: &ID3D11Texture2D,
        crop: (u32, u32, u32, u32),
        canvas: (u32, u32),
    ) -> windows::core::Result<Option<GpuFrame>> {
        let mut described = D3D11_TEXTURE2D_DESC::default();
        unsafe { source.GetDesc(&mut described) };
        if crop.0 >= described.Width || crop.1 >= described.Height {
            return Ok(None);
        }
        let copy_w = crop.2.min(described.Width - crop.0).min(canvas.0);
        let copy_h = crop.3.min(described.Height - crop.1).min(canvas.1);
        if copy_w == 0 || copy_h == 0 {
            return Ok(None);
        }
        let wanted = D3D11_TEXTURE2D_DESC {
            Width: canvas.0,
            Height: canvas.1,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: (D3D11_BIND_SHADER_RESOURCE.0 | D3D11_BIND_RENDER_TARGET.0) as u32,
            CPUAccessFlags: 0,
            MiscFlags: 0,
        };
        let mut texture = None;
        unsafe {
            self.device
                .CreateTexture2D(&wanted, None, Some(&mut texture))
        }?;
        let texture = texture.ok_or_else(|| windows::core::Error::from(E_FAIL))?;
        if (copy_w, copy_h) != canvas {
            let mut rtv: Option<ID3D11RenderTargetView> = None;
            if unsafe {
                self.device
                    .CreateRenderTargetView(&texture, None, Some(&mut rtv))
            }
            .is_ok()
                && let Some(view) = rtv
            {
                unsafe {
                    self.context
                        .ClearRenderTargetView(&view, &[0.0, 0.0, 0.0, 1.0])
                };
            }
        }
        let region = D3D11_BOX {
            left: crop.0,
            top: crop.1,
            front: 0,
            right: crop.0 + copy_w,
            bottom: crop.1 + copy_h,
            back: 1,
        };
        unsafe {
            self.context
                .CopySubresourceRegion(&texture, 0, 0, 0, 0, source, 0, Some(&region))
        };
        Ok(Some(GpuFrame(texture)))
    }
}

#[derive(Clone, Copy)]
pub(super) struct MonitorRegion {
    pub monitor: isize,
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

fn monitor_rect(monitor: HMONITOR) -> Option<RECT> {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    unsafe { GetMonitorInfoW(monitor, &mut info) }
        .as_bool()
        .then_some(info.rcMonitor)
}

impl MonitorRegion {
    pub fn screen_size(&self) -> Option<(u32, u32)> {
        let _physical = crate::screen::gdi::Physical::enter();
        let RECT {
            left,
            top,
            right,
            bottom,
        } = monitor_rect(HMONITOR(self.monitor as *mut _))?;
        Some((right.abs_diff(left), bottom.abs_diff(top)))
    }
}

pub(super) fn resolve_region(area: Rect) -> Result<MonitorRegion> {
    let centre = POINT {
        x: area.x.saturating_add(area.width / 2),
        y: area.y.saturating_add(area.height / 2),
    };
    let monitor = unsafe { MonitorFromPoint(centre, MONITOR_DEFAULTTONULL) };
    if monitor.is_invalid() {
        return Err(Error::not_found("the region is not on any display"));
    }
    let RECT {
        left,
        top,
        right,
        bottom,
    } = monitor_rect(monitor).ok_or_else(|| Error::not_found("the display is unavailable"))?;
    if left >= right || top >= bottom {
        return Err(Error::not_found("the display has invalid bounds"));
    }
    let start_x = area.x.clamp(left, right);
    let start_y = area.y.clamp(top, bottom);
    let end_x = area.x.saturating_add(area.width).clamp(left, right);
    let end_y = area.y.saturating_add(area.height).clamp(top, bottom);
    let raw_w = (end_x - start_x).max(0) as u32;
    let raw_h = (end_y - start_y).max(0) as u32;
    if raw_w < 2 || raw_h < 2 {
        return Err(Error::invalid(
            "the region inside the display is too small to record",
        ));
    }
    let monitor_w = right.abs_diff(left);
    let monitor_h = bottom.abs_diff(top);
    let rel_x = start_x.abs_diff(left);
    let rel_y = start_y.abs_diff(top);
    let width = even(raw_w).min(monitor_w.saturating_sub(rel_x) & !1);
    let height = even(raw_h).min(monitor_h.saturating_sub(rel_y) & !1);
    if width < 2 || height < 2 {
        return Err(Error::invalid(
            "the region inside the display is too small to record",
        ));
    }
    if width > D3D11_MAX_SIDE || height > D3D11_MAX_SIDE {
        return Err(Error::invalid("the region is too large to record"));
    }
    Ok(MonitorRegion {
        monitor: monitor.0 as isize,
        x: rel_x,
        y: rel_y,
        width,
        height,
    })
}

pub(super) enum TargetGeometry {
    Region {
        region: MonitorRegion,
        input: (u32, u32),
        output: (u32, u32),
    },
    Window {
        hwnd: isize,
        input: (u32, u32),
        output: (u32, u32),
    },
}

impl TargetGeometry {
    pub fn input(&self) -> (u32, u32) {
        match self {
            Self::Region { input, .. } | Self::Window { input, .. } => *input,
        }
    }

    pub fn output(&self) -> (u32, u32) {
        match self {
            Self::Region { output, .. } | Self::Window { output, .. } => *output,
        }
    }

    pub fn screen_size(&self) -> Option<(u32, u32)> {
        match self {
            Self::Region { region, .. } => region.screen_size(),
            Self::Window { .. } => None,
        }
    }
}

fn visible_window_crop(hwnd: HWND, width: u32, height: u32) -> (u32, u32, u32, u32) {
    let _physical = crate::screen::gdi::Physical::enter();
    crate::screen::shown::outer(hwnd)
        .zip(crate::screen::shown::frame(hwnd))
        .and_then(|(outer, inner)| {
            let left = (inner.left - outer.left).max(0) as u32;
            let top = (inner.top - outer.top).max(0) as u32;
            let cw = (inner.right - inner.left).max(0) as u32;
            let ch = (inner.bottom - inner.top).max(0) as u32;
            (cw >= 2 && ch >= 2 && left + cw <= width && top + ch <= height)
                .then_some((left, top, cw, ch))
        })
        .unwrap_or((0, 0, width, height))
}

pub(super) fn resolve_window(window_id: &str) -> Result<TargetGeometry> {
    let hwnd = crate::screen::shown::parse(window_id)?;
    if crate::screen::shown::barred(hwnd) {
        return Err(Error::failed("this window forbids screen capture"));
    }
    if crate::screen::shown::minimized(hwnd) {
        return Err(Error::failed("the window is minimized"));
    }
    let interop = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()
        .map_err(|error| Error::failed(format!("cannot initialize window capture: {error}")))?;
    let item: GraphicsCaptureItem = unsafe { interop.CreateForWindow(hwnd) }
        .map_err(|_| Error::failed("this window cannot be captured"))?;
    let size = item
        .Size()
        .map_err(|_| Error::gone("the window is closed"))?;
    if size.Width < 2 || size.Height < 2 {
        return Err(Error::invalid("the window is too small to record"));
    }
    if size.Width > D3D11_MAX_SIDE as i32 || size.Height > D3D11_MAX_SIDE as i32 {
        return Err(Error::invalid("the window is too large to record"));
    }
    let (_, _, vis_w, vis_h) = visible_window_crop(hwnd, size.Width as u32, size.Height as u32);
    let input = (even(vis_w), even(vis_h));
    let output = fit(input.0, input.1);
    Ok(TargetGeometry::Window {
        hwnd: hwnd.0 as isize,
        input,
        output,
    })
}

pub(super) struct ActiveCapture {
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    item: GraphicsCaptureItem,
    frame_token: i64,
    closed_token: Option<i64>,
}

impl ActiveCapture {
    pub fn start(
        gpu: &Gpu,
        geometry: &TargetGeometry,
        buffers: u32,
        interval_ticks: i64,
        on_frame: impl Fn(GpuFrame, i64) + Send + Sync + 'static,
        on_closed: impl Fn() + Send + Sync + 'static,
    ) -> Result<Self> {
        let interop = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()
            .map_err(|error| Error::failed(format!("cannot open graphics capture: {error}")))?;
        let item: GraphicsCaptureItem = match geometry {
            TargetGeometry::Region { region, .. } => {
                unsafe { interop.CreateForMonitor(HMONITOR(region.monitor as *mut _)) }
                    .map_err(|error| Error::failed(format!("cannot capture display: {error}")))?
            }
            TargetGeometry::Window { hwnd, .. } => {
                unsafe { interop.CreateForWindow(HWND(*hwnd as *mut _)) }
                    .map_err(|error| Error::failed(format!("cannot capture window: {error}")))?
            }
        };
        let initial_size = item
            .Size()
            .map_err(|error| Error::failed(format!("cannot query capture size: {error}")))?;
        if initial_size.Width <= 0 || initial_size.Height <= 0 {
            return Err(Error::gone("capture target has no area"));
        }
        let buffer_count = buffers.clamp(1, 4) as i32;
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
            &gpu.direct3d,
            DirectXPixelFormat::B8G8R8A8UIntNormalized,
            buffer_count,
            initial_size,
        )
        .map_err(|error| Error::failed(format!("cannot create frame pool: {error}")))?;

        let canvas = geometry.input();
        let (region_origin, window_hwnd) = match geometry {
            TargetGeometry::Region { region, .. } => ((region.x, region.y), None),
            TargetGeometry::Window { hwnd, .. } => ((0, 0), Some(*hwnd)),
        };
        let pool_size = std::sync::Mutex::new(initial_size);
        let gpu_shared = gpu.clone();
        let frame_token = pool
            .FrameArrived(&TypedEventHandler::<Direct3D11CaptureFramePool, _>::new(
                move |pool_arg, _| {
                    let source = pool_arg.ok()?;
                    let frame = source.TryGetNextFrame()?;
                    let content_size = frame.ContentSize().unwrap_or(initial_size);
                    let time = frame.SystemRelativeTime()?.Duration;
                    let access: IDirect3DDxgiInterfaceAccess = frame.Surface()?.cast()?;
                    let texture: ID3D11Texture2D = unsafe { access.GetInterface() }?;
                    let (crop_x, crop_y) = match window_hwnd {
                        Some(raw) => {
                            let (wx, wy, _, _) = visible_window_crop(
                                HWND(raw as *mut _),
                                content_size.Width.max(0) as u32,
                                content_size.Height.max(0) as u32,
                            );
                            (wx, wy)
                        }
                        None => region_origin,
                    };
                    let crop = (crop_x, crop_y, canvas.0, canvas.1);
                    if let Some(copy) = gpu_shared.copy_subregion(&texture, crop, canvas)? {
                        on_frame(copy, time);
                    }
                    let _ = frame.Close();
                    if window_hwnd.is_some()
                        && content_size.Width > 0
                        && content_size.Height > 0
                        && let Ok(mut last_size) = pool_size.lock()
                        && (last_size.Width != content_size.Width
                            || last_size.Height != content_size.Height)
                    {
                        let next = SizeInt32 {
                            Width: content_size.Width,
                            Height: content_size.Height,
                        };
                        if source
                            .Recreate(
                                &gpu_shared.direct3d,
                                DirectXPixelFormat::B8G8R8A8UIntNormalized,
                                buffer_count,
                                next,
                            )
                            .is_ok()
                        {
                            *last_size = next;
                        }
                    }
                    Ok(())
                },
            ))
            .map_err(|error| Error::failed(format!("cannot subscribe to frames: {error}")))?;

        let closed_cb = Arc::new(on_closed);
        let closed_token = item
            .Closed(&TypedEventHandler::new(move |_, _| {
                closed_cb();
                Ok(())
            }))
            .ok();

        let session = match pool.CreateCaptureSession(&item) {
            Ok(session) => session,
            Err(error) => {
                let _ = pool.RemoveFrameArrived(frame_token);
                if let Some(tok) = closed_token {
                    let _ = item.RemoveClosed(tok);
                }
                let _ = pool.Close();
                return Err(Error::failed(format!(
                    "cannot create capture session: {error}"
                )));
            }
        };
        let _ = session.SetIsCursorCaptureEnabled(true);
        let _ = session.SetIsBorderRequired(false);
        let _ = session.SetMinUpdateInterval(TimeSpan {
            Duration: interval_ticks,
        });
        if let Err(error) = session.StartCapture() {
            let _ = pool.RemoveFrameArrived(frame_token);
            if let Some(tok) = closed_token {
                let _ = item.RemoveClosed(tok);
            }
            let _ = session.Close();
            let _ = pool.Close();
            return Err(Error::failed(format!(
                "cannot start screen capture: {error}"
            )));
        }
        Ok(Self {
            pool,
            session,
            item,
            frame_token,
            closed_token,
        })
    }
}

impl Drop for ActiveCapture {
    fn drop(&mut self) {
        let _ = self.pool.RemoveFrameArrived(self.frame_token);
        if let Some(tok) = self.closed_token.take() {
            let _ = self.item.RemoveClosed(tok);
        }
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }
}

#[derive(Clone, Copy)]
pub(super) struct VideoFormat {
    pub input: (u32, u32),
    pub output: (u32, u32),
    pub fps: u32,
    pub bitrate: u32,
}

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

pub(super) struct VideoWriter {
    writer: IMFSinkWriter,
    video_stream: u32,
    audio_stream: Option<u32>,
    _manager: IMFDXGIDeviceManager,
    _media: MediaFoundation,
}

unsafe impl Send for VideoWriter {}

fn pair(high: u32, low: u32) -> u64 {
    (u64::from(high) << 32) | u64::from(low)
}

fn attributes(count: u32) -> windows::core::Result<IMFAttributes> {
    let mut made = None;
    unsafe { MFCreateAttributes(&mut made, count) }?;
    made.ok_or_else(|| windows::core::Error::from(E_FAIL))
}

fn audio_type(subtype: &GUID, bytes_per_second: u32) -> windows::core::Result<IMFMediaType> {
    let made = unsafe { MFCreateMediaType() }?;
    unsafe {
        made.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
        made.SetGUID(&MF_MT_SUBTYPE, subtype)?;
        made.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, AUDIO_SAMPLE_RATE)?;
        made.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, u32::from(AUDIO_CHANNELS))?;
        made.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
        made.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, bytes_per_second)?;
    }
    Ok(made)
}

fn video_type(
    subtype: &GUID,
    (width, height): (u32, u32),
    fps: u32,
) -> windows::core::Result<IMFMediaType> {
    let made = unsafe { MFCreateMediaType() }?;
    unsafe {
        made.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        made.SetGUID(&MF_MT_SUBTYPE, subtype)?;
        made.SetUINT32(
            &MF_MT_INTERLACE_MODE,
            MFVideoInterlace_Progressive.0 as u32,
        )?;
        made.SetUINT64(&MF_MT_FRAME_SIZE, pair(width, height))?;
        made.SetUINT64(&MF_MT_FRAME_RATE, pair(fps, 1))?;
        made.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pair(1, 1))?;
    }
    Ok(made)
}

impl VideoWriter {
    pub fn create(
        gpu: &Gpu,
        path: &Path,
        format: &VideoFormat,
        with_audio: bool,
    ) -> Result<Self> {
        Self::open_with_mode(gpu, path, format, true, with_audio).or_else(|_| {
            Self::open_with_mode(gpu, path, format, false, with_audio)
                .map_err(|error| Error::failed(format!("cannot start MP4 video encoder: {error}")))
        })
    }

    fn open_with_mode(
        gpu: &Gpu,
        path: &Path,
        format: &VideoFormat,
        hardware: bool,
        with_audio: bool,
    ) -> windows::core::Result<Self> {
        let _ = std::fs::remove_file(path);
        let media = MediaFoundation::start()?;
        let mut token = 0;
        let mut manager = None;
        unsafe { MFCreateDXGIDeviceManager(&mut token, &mut manager) }?;
        let manager: IMFDXGIDeviceManager =
            manager.ok_or_else(|| windows::core::Error::from(E_FAIL))?;
        unsafe { manager.ResetDevice(gpu.device(), token) }?;

        let settings = attributes(3)?;
        unsafe {
            settings.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, u32::from(hardware))?;
            settings.SetUnknown(&MF_SINK_WRITER_D3D_MANAGER, &manager)?;
            settings.SetGUID(
                &MF_TRANSCODE_CONTAINERTYPE,
                &MFTranscodeContainerType_FMPEG4,
            )?;
        }
        let writer =
            unsafe { MFCreateSinkWriterFromURL(&HSTRING::from(path.as_os_str()), None, &settings) }?;

        let output = video_type(&MFVideoFormat_H264, format.output, format.fps)?;
        unsafe {
            output.SetUINT32(&MF_MT_AVG_BITRATE, format.bitrate)?;
            output.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_High.0 as u32)?;
        }
        let video_stream = unsafe { writer.AddStream(&output) }?;

        let input = video_type(&MFVideoFormat_RGB32, format.input, format.fps)?;
        unsafe { input.SetUINT32(&MF_MT_DEFAULT_STRIDE, format.input.0 * 4) }?;
        let encoding = attributes(2)?;
        unsafe {
            encoding.SetUINT32(
                &CODECAPI_AVEncCommonRateControlMode,
                eAVEncCommonRateControlMode_UnconstrainedVBR.0 as u32,
            )?;
            encoding.SetUINT32(&CODECAPI_AVEncMPVGOPSize, format.fps.max(1))?;
            writer.SetInputMediaType(video_stream, &input, &encoding)?;
        }

        let audio_stream = if with_audio {
            let out_audio = audio_type(&MFAudioFormat_AAC, AAC_BYTES_PER_SECOND)?;
            let stream = unsafe { writer.AddStream(&out_audio) }?;
            let block = u32::from(AUDIO_CHANNELS) * 2;
            let in_audio = audio_type(&MFAudioFormat_PCM, AUDIO_SAMPLE_RATE * block)?;
            unsafe {
                in_audio.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, block)?;
                writer.SetInputMediaType(stream, &in_audio, None)?;
            }
            Some(stream)
        } else {
            None
        };

        unsafe { writer.BeginWriting() }?;
        Ok(Self {
            writer,
            video_stream,
            audio_stream,
            _manager: manager,
            _media: media,
        })
    }

    pub fn write_video(&self, frame: &GpuFrame, time: i64, duration: i64) -> windows::core::Result<()> {
        let buffer = unsafe {
            MFCreateDXGISurfaceBuffer(&ID3D11Texture2D::IID, frame.texture(), 0, false)
        }?;
        let length = unsafe { buffer.cast::<IMF2DBuffer>()?.GetContiguousLength() }?;
        let sample = unsafe { MFCreateSample() }?;
        unsafe {
            buffer.SetCurrentLength(length)?;
            sample.AddBuffer(&buffer)?;
            sample.SetSampleTime(time)?;
            sample.SetSampleDuration(duration)?;
            self.writer.WriteSample(self.video_stream, &sample)
        }
    }

    pub fn write_audio(&self, samples: &[f32], time: i64, duration: i64) -> windows::core::Result<()> {
        let Some(stream) = self.audio_stream else {
            return Ok(());
        };
        if samples.is_empty() {
            return Ok(());
        }
        let mut bytes = Vec::with_capacity(samples.len() * 2);
        for &sample in samples {
            let clamped = if sample.is_finite() {
                sample.clamp(-1.0, 1.0)
            } else {
                0.0
            };
            let pcm = (clamped * 32_767.0).round().clamp(-32_768.0, 32_767.0) as i16;
            bytes.extend_from_slice(&pcm.to_le_bytes());
        }
        let length =
            u32::try_from(bytes.len()).map_err(|_| windows::core::Error::from(E_FAIL))?;
        let buffer = unsafe { MFCreateMemoryBuffer(length) }?;
        let mut data = std::ptr::null_mut();
        unsafe {
            buffer.Lock(&mut data, None, None)?;
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), data, bytes.len());
            buffer.Unlock()?;
            buffer.SetCurrentLength(length)?;
        }
        let sample = unsafe { MFCreateSample() }?;
        unsafe {
            sample.AddBuffer(&buffer)?;
            sample.SetSampleTime(time)?;
            sample.SetSampleDuration(duration)?;
            self.writer.WriteSample(stream, &sample)
        }
    }

    pub fn finish(self) -> windows::core::Result<()> {
        unsafe { self.writer.Finalize() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_handles_fall_back_cleanly_in_physical_dpi_context() {
        assert_eq!(visible_window_crop(HWND::default(), 640, 360), (0, 0, 640, 360));
        let region = MonitorRegion {
            monitor: 0,
            x: 0,
            y: 0,
            width: 320,
            height: 240,
        };
        assert_eq!(region.screen_size(), None);
    }
}
