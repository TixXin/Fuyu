use std::{
    sync::{mpsc, Arc, Condvar, Mutex, PoisonError},
    time::{Duration, Instant},
};

use windows::{
    core::{factory, Interface, Result},
    Foundation::{TimeSpan, TypedEventHandler},
    Graphics::{
        Capture::{Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession},
        DirectX::{Direct3D11::IDirect3DDevice, DirectXPixelFormat},
    },
    Win32::{
        Foundation::{E_FAIL, HMODULE, HWND, POINT, RECT},
        Graphics::{
            Direct3D::D3D_DRIVER_TYPE_HARDWARE,
            Direct3D11::{
                D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Multithread, ID3D11Texture2D,
                D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_BOX, D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                D3D11_CREATE_DEVICE_VIDEO_SUPPORT, D3D11_CPU_ACCESS_READ, D3D11_MAPPED_SUBRESOURCE, D3D11_MAP_READ, D3D11_SDK_VERSION,
                D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, D3D11_USAGE_STAGING,
            },
            Dxgi::{
                Common::{DXGI_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_R16G16B16A16_FLOAT, DXGI_SAMPLE_DESC},
                IDXGIDevice,
            },
            Gdi::{GetMonitorInfoW, MonitorFromPoint, HMONITOR, MONITORINFO, MONITOR_DEFAULTTONULL},
        },
        System::{
            Performance::{QueryPerformanceCounter, QueryPerformanceFrequency},
            WinRT::{
                Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess},
                Graphics::Capture::IGraphicsCaptureItemInterop,
            },
        },
    },
};

#[derive(Clone)]
pub(crate) struct Gpu {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    direct3d: IDirect3DDevice,
}

unsafe impl Send for Gpu {}
unsafe impl Sync for Gpu {}

impl Gpu {
    pub(crate) fn create() -> Result<Self> {
        let mut device = None;
        let mut context = None;
        unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )
        }?;
        let (device, context) = device.zip(context).ok_or_else(|| windows::core::Error::from(E_FAIL))?;
        let _ = unsafe { device.cast::<ID3D11Multithread>()?.SetMultithreadProtected(true) };
        let dxgi: IDXGIDevice = device.cast()?;
        let direct3d = unsafe { CreateDirect3D11DeviceFromDXGIDevice(&dxgi) }?.cast()?;
        Ok(Self { device, context, direct3d })
    }

    pub(crate) fn device(&self) -> &ID3D11Device {
        &self.device
    }

    pub(crate) fn read_rgba(&self, frame: &GpuFrame) -> Result<(u32, u32, Vec<u8>)> {
        let mut described = D3D11_TEXTURE2D_DESC::default();
        unsafe { frame.0.GetDesc(&mut described) };
        let staging_desc = D3D11_TEXTURE2D_DESC {
            Usage: D3D11_USAGE_STAGING,
            BindFlags: 0,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            MiscFlags: 0,
            ..described
        };
        let mut staging = None;
        unsafe { self.device.CreateTexture2D(&staging_desc, None, Some(&mut staging)) }?;
        let staging: ID3D11Texture2D = staging.ok_or_else(|| windows::core::Error::from(E_FAIL))?;
        unsafe { self.context.CopyResource(&staging, &frame.0) };
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        unsafe { self.context.Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped)) }?;
        let (width, height) = (described.Width as usize, described.Height as usize);
        let pitch = mapped.RowPitch as usize;
        let rgba = if mapped.pData.is_null() {
            None
        } else {
            pitch.checked_mul(height).and_then(|len| {
                let bytes = unsafe { std::slice::from_raw_parts(mapped.pData.cast::<u8>(), len) };
                bgra_pitch_to_rgba(bytes, width, height, pitch)
            })
        };
        unsafe { self.context.Unmap(&staging, 0) };
        let rgba = rgba.ok_or_else(|| windows::core::Error::from(E_FAIL))?;
        Ok((described.Width, described.Height, rgba))
    }

    fn create_hdr_staging(&self, width: u32, height: u32) -> Result<ID3D11Texture2D> {
        let staging_desc = D3D11_TEXTURE2D_DESC {
            Width: width,
            Height: height,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_R16G16B16A16_FLOAT,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_STAGING,
            BindFlags: 0,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            MiscFlags: 0,
        };
        let mut staging = None;
        unsafe { self.device.CreateTexture2D(&staging_desc, None, Some(&mut staging)) }?;
        staging.ok_or_else(|| windows::core::Error::from(E_FAIL))
    }

    fn read_hdr_into_staging(
        &self,
        frame: &GpuFrame,
        staging: &ID3D11Texture2D,
        width: u32,
        height: u32,
        white_scale: f32,
    ) -> Result<Vec<u8>> {
        let mut described = D3D11_TEXTURE2D_DESC::default();
        unsafe { frame.0.GetDesc(&mut described) };
        if described.Format != DXGI_FORMAT_R16G16B16A16_FLOAT
            || described.Width != width
            || described.Height != height
        {
            return Err(E_FAIL.into());
        }
        unsafe { self.context.CopyResource(staging, &frame.0) };
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        unsafe { self.context.Map(staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped)) }?;
        let pitch = mapped.RowPitch as usize;
        let converted = if mapped.pData.is_null() {
            None
        } else {
            let bytes = unsafe {
                std::slice::from_raw_parts(mapped.pData.cast::<u8>(), pitch.saturating_mul(height as usize))
            };
            crate::screenshot::hdr::scrgb_fp16_to_rgba(bytes, width as usize, height as usize, pitch, white_scale)
        };
        unsafe { self.context.Unmap(staging, 0) };
        converted.ok_or_else(|| windows::core::Error::from(E_FAIL))
    }

    fn read_hdr_window_rgba(
        &self,
        frame: &GpuFrame,
        (crop_x, crop_y, crop_w, crop_h): (u32, u32, u32, u32),
        white_scale: f32,
        reference: Option<(u32, u32, &[u8])>,
    ) -> Result<(u32, u32, Vec<u8>)> {
        let mut described = D3D11_TEXTURE2D_DESC::default();
        unsafe { frame.0.GetDesc(&mut described) };
        if described.Format != DXGI_FORMAT_R16G16B16A16_FLOAT {
            return Err(E_FAIL.into());
        }
        let staging = self.create_hdr_staging(described.Width, described.Height)?;
        unsafe { self.context.CopyResource(&staging, &frame.0) };
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        unsafe { self.context.Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped)) }?;
        let height = described.Height as usize;
        let pitch = mapped.RowPitch as usize;
        let converted = if mapped.pData.is_null() {
            None
        } else {
            let bytes = unsafe { std::slice::from_raw_parts(mapped.pData.cast::<u8>(), pitch.saturating_mul(height)) };
            let view = crate::screenshot::hdr::Fp16View {
                bytes,
                row_pitch: pitch,
                x: crop_x as usize,
                y: crop_y as usize,
                width: crop_w as usize,
                height: crop_h as usize,
            };
            let scale = crate::screenshot::hdr::resolve_window_white_scale(view, white_scale, reference);
            crate::screenshot::hdr::scrgb_fp16_rect_to_rgba(view, scale)
        };
        unsafe { self.context.Unmap(&staging, 0) };
        let rgba = converted.ok_or_else(|| windows::core::Error::from(E_FAIL))?;
        Ok((crop_w, crop_h, rgba))
    }

    fn copy_with_format(&self, source: &ID3D11Texture2D, area: &MonitorArea, format: DXGI_FORMAT) -> Result<Option<GpuFrame>> {
        let mut described = D3D11_TEXTURE2D_DESC::default();
        unsafe { source.GetDesc(&mut described) };
        let (right, bottom) = (area.x + area.width, area.y + area.height);
        if right > described.Width || bottom > described.Height {
            return Ok(None);
        }
        let wanted = D3D11_TEXTURE2D_DESC {
            Width: area.width,
            Height: area.height,
            MipLevels: 1,
            ArraySize: 1,
            Format: format,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: (D3D11_BIND_SHADER_RESOURCE.0 | D3D11_BIND_RENDER_TARGET.0) as u32,
            CPUAccessFlags: 0,
            MiscFlags: 0,
        };
        let mut texture = None;
        unsafe { self.device.CreateTexture2D(&wanted, None, Some(&mut texture)) }?;
        let texture = texture.ok_or_else(|| windows::core::Error::from(E_FAIL))?;
        let region = D3D11_BOX { left: area.x, top: area.y, front: 0, right, bottom, back: 1 };
        unsafe { self.context.CopySubresourceRegion(&texture, 0, 0, 0, 0, source, 0, Some(&region)) };
        Ok(Some(GpuFrame(texture)))
    }
}

#[derive(Clone)]
pub(crate) struct GpuFrame(ID3D11Texture2D);

unsafe impl Send for GpuFrame {}

impl GpuFrame {
    pub(crate) fn texture(&self) -> &ID3D11Texture2D {
        &self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct MonitorArea {
    monitor: isize,
    pub(crate) x: u32,
    pub(crate) y: u32,
    pub(crate) width: u32,
    pub(crate) height: u32,
}

impl MonitorArea {
    pub(crate) fn with_size(self, width: u32, height: u32) -> Self {
        Self { width: width.min(self.width), height: height.min(self.height), ..self }
    }
}

pub(crate) fn monitor_area(x: i32, y: i32, width: u32, height: u32) -> Option<MonitorArea> {
    let centre = POINT { x: x.saturating_add_unsigned(width / 2), y: y.saturating_add_unsigned(height / 2) };
    let monitor = unsafe { MonitorFromPoint(centre, MONITOR_DEFAULTTONULL) };
    if monitor.is_invalid() {
        return None;
    }
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    if !unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool() {
        return None;
    }
    let RECT { left, top, right, bottom } = info.rcMonitor;
    let (area_x, area_y, area_w, area_h) = clamp_monitor_rect(x, y, width, height, (left, top, right, bottom))?;
    Some(MonitorArea {
        monitor: monitor.0 as isize,
        x: area_x,
        y: area_y,
        width: area_w,
        height: area_h,
    })
}

fn bgra_pitch_to_rgba(bytes: &[u8], width: usize, height: usize, pitch: usize) -> Option<Vec<u8>> {
    let row_bytes = width.checked_mul(4)?;
    let needed = pitch.checked_mul(height)?;
    let out_len = row_bytes.checked_mul(height)?;
    if width == 0 || height == 0 || pitch < row_bytes || bytes.len() < needed {
        return None;
    }
    let mut rgba = Vec::with_capacity(out_len);
    for row in bytes.chunks_exact(pitch).take(height) {
        for pixel in row[..row_bytes].as_chunks::<4>().0 {
            rgba.extend_from_slice(&[pixel[2], pixel[1], pixel[0], 255]);
        }
    }
    (rgba.len() == out_len).then_some(rgba)
}

fn clamp_monitor_rect(
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    (left, top, right, bottom): (i32, i32, i32, i32),
) -> Option<(u32, u32, u32, u32)> {
    if left > right || top > bottom {
        return None;
    }
    let start_x = x.clamp(left, right);
    let start_y = y.clamp(top, bottom);
    let end_x = x.saturating_add_unsigned(width).clamp(left, right);
    let end_y = y.saturating_add_unsigned(height).clamp(top, bottom);
    Some((
        start_x.abs_diff(left),
        start_y.abs_diff(top),
        end_x.saturating_sub(start_x).max(0) as u32,
        end_y.saturating_sub(start_y).max(0) as u32,
    ))
}

pub(crate) fn now() -> i64 {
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

#[derive(Clone, Copy)]
enum CaptureFormat {
    Bgra8,
    Rgba16Float,
}

impl CaptureFormat {
    fn pixel_format(self) -> DirectXPixelFormat {
        match self {
            Self::Bgra8 => DirectXPixelFormat::B8G8R8A8UIntNormalized,
            Self::Rgba16Float => DirectXPixelFormat::R16G16B16A16Float,
        }
    }

    fn dxgi_format(self) -> DXGI_FORMAT {
        match self {
            Self::Bgra8 => DXGI_FORMAT_B8G8R8A8_UNORM,
            Self::Rgba16Float => DXGI_FORMAT_R16G16B16A16_FLOAT,
        }
    }
}

pub(crate) struct MonitorCapture {
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    token: i64,
}

impl MonitorCapture {
    pub(crate) fn start<F>(gpu: &Gpu, area: MonitorArea, buffers: u32, interval: i64, cursor: bool, on_frame: F) -> Result<Self>
    where
        F: Fn(GpuFrame, i64) + Send + Sync + 'static,
    {
        Self::start_with_format(gpu, area, (buffers, interval, cursor), CaptureFormat::Bgra8, on_frame)
    }

    fn start_with_format<F>(
        gpu: &Gpu,
        area: MonitorArea,
        (buffers, interval, cursor): (u32, i64, bool),
        format: CaptureFormat,
        on_frame: F,
    ) -> Result<Self>
    where
        F: Fn(GpuFrame, i64) + Send + Sync + 'static,
    {
        let interop = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
        let item: GraphicsCaptureItem = unsafe { interop.CreateForMonitor(HMONITOR(area.monitor as *mut _)) }?;
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
            &gpu.direct3d,
            format.pixel_format(),
            buffers.clamp(1, 4) as i32,
            item.Size()?,
        )?;
        let tex_format = format.dxgi_format();
        let shared = Arc::new((gpu.clone(), area, on_frame));
        let source = pool.clone();
        let token = pool.FrameArrived(&TypedEventHandler::new(move |_, _| {
            let (gpu, area, on_frame) = &*shared;
            let frame = source.TryGetNextFrame()?;
            let time = frame.SystemRelativeTime()?.Duration;
            let access: IDirect3DDxgiInterfaceAccess = frame.Surface()?.cast()?;
            let texture: ID3D11Texture2D = unsafe { access.GetInterface() }?;
            if let Some(copy) = gpu.copy_with_format(&texture, area, tex_format)? {
                on_frame(copy, time);
            }
            frame.Close()
        }))?;
        let session = pool.CreateCaptureSession(&item)?;
        let _ = session.SetIsCursorCaptureEnabled(cursor);
        let _ = session.SetIsBorderRequired(false);
        let _ = session.SetMinUpdateInterval(TimeSpan { Duration: interval });
        session.StartCapture()?;
        Ok(Self { pool, session, token })
    }
}

struct LatestHdrFrame {
    seq: u64,
    frame: Option<GpuFrame>,
}

struct SharedHdrFrame {
    latest: Mutex<LatestHdrFrame>,
    ready: Condvar,
}

pub(crate) struct HdrAreaStream {
    _capture: MonitorCapture,
    shared: Arc<SharedHdrFrame>,
    staging: ID3D11Texture2D,
    gpu: Gpu,
    width: u32,
    height: u32,
    last_seq: u64,
    last_scale_bits: u32,
    last_rgba: Vec<u8>,
    _apartment: super::com::WinRtApartment,
}

impl HdrAreaStream {
    pub(crate) fn open((x, y, width, height): (i32, i32, u32, u32)) -> Option<Self> {
        let apartment = super::com::WinRtApartment::multithreaded().ok()?;
        let gpu = Gpu::create().ok()?;
        let area = monitor_area(x, y, width, height)?;
        if width == 0 || height == 0 || (area.width, area.height) != (width, height) {
            return None;
        }
        let staging = gpu.create_hdr_staging(width, height).ok()?;
        let shared = Arc::new(SharedHdrFrame {
            latest: Mutex::new(LatestHdrFrame { seq: 0, frame: None }),
            ready: Condvar::new(),
        });
        let sink = Arc::clone(&shared);
        let capture = MonitorCapture::start_with_format(
            &gpu,
            area,
            (2, 0, false),
            CaptureFormat::Rgba16Float,
            move |frame, _| {
                let mut state = sink.latest.lock().unwrap_or_else(PoisonError::into_inner);
                state.seq = state.seq.wrapping_add(1);
                state.frame = Some(frame);
                sink.ready.notify_all();
            },
        )
        .ok()?;
        Some(Self {
            _capture: capture,
            shared,
            staging,
            gpu,
            width,
            height,
            last_seq: 0,
            last_scale_bits: 0,
            last_rgba: Vec::new(),
            _apartment: apartment,
        })
    }

    pub(crate) fn grab(&mut self, white_scale: f32, wait: Duration) -> Option<Vec<u8>> {
        let (seq, frame) = {
            let mut state = self.shared.latest.lock().unwrap_or_else(PoisonError::into_inner);
            if state.frame.is_none() {
                let deadline = Instant::now() + wait;
                while state.frame.is_none() {
                    let left = deadline.checked_duration_since(Instant::now())?;
                    state = self.shared.ready.wait_timeout(state, left).unwrap_or_else(PoisonError::into_inner).0;
                }
            }
            (state.seq, state.frame.clone()?)
        };
        let scale_bits = white_scale.to_bits();
        if seq == self.last_seq && scale_bits == self.last_scale_bits && !self.last_rgba.is_empty() {
            return Some(self.last_rgba.clone());
        }
        let rgba = self
            .gpu
            .read_hdr_into_staging(&frame, &self.staging, self.width, self.height, white_scale)
            .ok()?;
        self.last_seq = seq;
        self.last_scale_bits = scale_bits;
        self.last_rgba.clone_from(&rgba);
        Some(rgba)
    }
}

pub(crate) fn grab_screen(x: i32, y: i32, width: u32, height: u32, wait: Duration) -> Option<Vec<u8>> {
    let _apartment = super::com::WinRtApartment::multithreaded().ok()?;
    let gpu = Gpu::create().ok()?;
    let area = monitor_area(x, y, width, height)?;
    if (area.width, area.height) != (width, height) {
        return None;
    }
    let (sender, receiver) = mpsc::sync_channel(1);
    let capture = MonitorCapture::start(&gpu, area, 1, ONE_FRAME_INTERVAL, false, move |frame, _| {
        let _ = sender.try_send(frame);
    })
    .ok()?;
    let frame = receiver.recv_timeout(wait).ok()?;
    drop(capture);
    let (read_width, read_height, rgba) = gpu.read_rgba(&frame).ok()?;
    ((read_width, read_height) == (width, height)).then_some(rgba)
}

pub(crate) fn grab_screen_hdr(
    (x, y, width, height): (i32, i32, u32, u32),
    white_scale: f32,
    wait: Duration,
) -> Option<Vec<u8>> {
    let _apartment = super::com::WinRtApartment::multithreaded().ok()?;
    let gpu = Gpu::create().ok()?;
    let area = monitor_area(x, y, width, height)?;
    if width == 0 || height == 0 || (area.width, area.height) != (width, height) {
        return None;
    }
    let staging = gpu.create_hdr_staging(width, height).ok()?;
    let (sender, receiver) = mpsc::sync_channel(1);
    let capture = MonitorCapture::start_with_format(
        &gpu,
        area,
        (1, ONE_FRAME_INTERVAL, false),
        CaptureFormat::Rgba16Float,
        move |frame, _| {
            let _ = sender.try_send(frame);
        },
    )
    .ok()?;
    let frame = receiver.recv_timeout(wait).ok()?;
    drop(capture);
    gpu.read_hdr_into_staging(&frame, &staging, width, height, white_scale).ok()
}

fn capture_window_frame(gpu: &Gpu, hwnd: HWND, wait: Duration, format: CaptureFormat) -> Option<GpuFrame> {
    let interop = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>().ok()?;
    let item: GraphicsCaptureItem = unsafe { interop.CreateForWindow(hwnd) }.ok()?;
    let size = item.Size().ok()?;
    if size.Width <= 0 || size.Height <= 0 {
        return None;
    }
    let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&gpu.direct3d, format.pixel_format(), 1, size).ok()?;
    let tex_format = format.dxgi_format();
    let (sender, receiver) = mpsc::sync_channel(1);
    let source = pool.clone();
    let gpu_copy = gpu.clone();
    let token = pool
        .FrameArrived(&TypedEventHandler::new(move |_, _| {
            let frame = source.TryGetNextFrame()?;
            let access: IDirect3DDxgiInterfaceAccess = frame.Surface()?.cast()?;
            let texture: ID3D11Texture2D = unsafe { access.GetInterface() }?;
            let mut described = D3D11_TEXTURE2D_DESC::default();
            unsafe { texture.GetDesc(&mut described) };
            let area = MonitorArea { monitor: 0, x: 0, y: 0, width: described.Width, height: described.Height };
            if let Some(copy) = gpu_copy.copy_with_format(&texture, &area, tex_format)? {
                let _ = sender.try_send(copy);
            }
            frame.Close()
        }))
        .ok()?;
    let session = pool.CreateCaptureSession(&item).ok()?;
    let _ = session.SetIsCursorCaptureEnabled(false);
    let _ = session.SetIsBorderRequired(false);
    let started = session.StartCapture();
    let frame = started.ok().and_then(|()| receiver.recv_timeout(wait).ok());
    let _ = pool.RemoveFrameArrived(token);
    let _ = session.Close();
    let _ = pool.Close();
    frame
}

fn window_crop_rect(hwnd: HWND, width: u32, height: u32) -> (u32, u32, u32, u32) {
    super::window::window_rect(hwnd)
        .zip(super::dwm::frame_bounds(hwnd))
        .and_then(|(outer, inner)| {
            let left = (inner.left - outer.left).max(0) as u32;
            let top = (inner.top - outer.top).max(0) as u32;
            let cw = (inner.right - inner.left).max(0) as u32;
            let ch = (inner.bottom - inner.top).max(0) as u32;
            (cw > 0 && ch > 0 && left + cw <= width && top + ch <= height).then_some((left, top, cw, ch))
        })
        .unwrap_or((0, 0, width, height))
}

fn crop_window_frame(hwnd: HWND, width: u32, height: u32, rgba: Vec<u8>) -> (u32, u32, Vec<u8>) {
    let (left, top, cw, ch) = window_crop_rect(hwnd, width, height);
    if (left, top, cw, ch) != (0, 0, width, height) {
        let row = width as usize * 4;
        let mut cut = Vec::with_capacity(cw as usize * ch as usize * 4);
        for y in top..top + ch {
            let start = y as usize * row + left as usize * 4;
            cut.extend_from_slice(&rgba[start..start + cw as usize * 4]);
        }
        return (cw, ch, cut);
    }
    (width, height, rgba)
}

pub(crate) fn grab_window(hwnd: HWND, wait: Duration) -> Option<(u32, u32, Vec<u8>)> {
    let _apartment = super::com::WinRtApartment::multithreaded().ok()?;
    let gpu = Gpu::create().ok()?;
    let frame = capture_window_frame(&gpu, hwnd, wait, CaptureFormat::Bgra8)?;
    let (width, height, rgba) = gpu.read_rgba(&frame).ok()?;
    Some(crop_window_frame(hwnd, width, height, rgba))
}

pub(crate) fn grab_window_hdr(
    hwnd: HWND,
    white_scale: f32,
    reference: Option<(u32, u32, &[u8])>,
    wait: Duration,
) -> Option<(u32, u32, Vec<u8>)> {
    let _apartment = super::com::WinRtApartment::multithreaded().ok()?;
    let gpu = Gpu::create().ok()?;
    let frame = capture_window_frame(&gpu, hwnd, wait, CaptureFormat::Rgba16Float)?;
    let mut described = D3D11_TEXTURE2D_DESC::default();
    unsafe { frame.0.GetDesc(&mut described) };
    let crop = window_crop_rect(hwnd, described.Width, described.Height);
    gpu.read_hdr_window_rgba(&frame, crop, white_scale, reference).ok()
}

const ONE_FRAME_INTERVAL: i64 = 166_667;

impl Drop for MonitorCapture {
    fn drop(&mut self) {
        let _ = self.pool.RemoveFrameArrived(self.token);
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bgra_pitch_to_rgba_rejects_zero_or_narrow_pitch_without_panicking() {
        assert_eq!(bgra_pitch_to_rgba(&[], 0, 0, 0), None);
        assert_eq!(bgra_pitch_to_rgba(&[0u8; 8], 4, 1, 8), None);
        assert_eq!(bgra_pitch_to_rgba(&[10, 20, 30, 0, 99, 99], 1, 1, 6), Some(vec![30, 20, 10, 255]));
    }

    #[test]
    fn clamp_monitor_rect_handles_huge_dimensions_and_inverted_bounds_without_panicking() {
        assert_eq!(clamp_monitor_rect(100, 50, u32::MAX, u32::MAX, (0, 0, 1920, 1080)), Some((100, 50, 1820, 1030)));
        assert_eq!(clamp_monitor_rect(100, 50, 200, 200, (1920, 0, 0, 1080)), None);
    }
}
