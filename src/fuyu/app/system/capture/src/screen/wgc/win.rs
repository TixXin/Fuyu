use std::{marker::PhantomData, sync::mpsc, time::Duration};

use fuyu_system_capture::screen::Rect;
use windows::{
    Foundation::TypedEventHandler,
    Graphics::{
        Capture::{Direct3D11CaptureFramePool, GraphicsCaptureItem},
        DirectX::{Direct3D11::IDirect3DDevice, DirectXPixelFormat},
    },
    Win32::{
        Foundation::{E_FAIL, HMODULE, HWND},
        Graphics::{
            Direct3D::D3D_DRIVER_TYPE_HARDWARE,
            Direct3D11::{
                D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAP_READ,
                D3D11_MAPPED_SUBRESOURCE, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC,
                D3D11_USAGE_STAGING, D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext,
                ID3D11Multithread, ID3D11Texture2D,
            },
            Dxgi::IDXGIDevice,
            Gdi::HMONITOR,
        },
        System::WinRT::{
            Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess},
            Graphics::Capture::IGraphicsCaptureItemInterop,
            RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize,
        },
    },
    core::{Interface, factory},
};

use crate::screen::{
    hdr,
    shot::{MAX_PIXELS, MAX_SIDE, Picture},
};

const WAIT: Duration = Duration::from_millis(800);

pub(crate) fn valid_size(width: i32, height: i32) -> bool {
    width > 0
        && height > 0
        && width <= MAX_SIDE
        && height <= MAX_SIDE
        && i64::from(width) * i64::from(height) <= MAX_PIXELS
}

pub enum Item {
    Display(HMONITOR),
    Window(HWND),
}

struct Apartment(PhantomData<*const ()>);

impl Apartment {
    fn enter() -> windows::core::Result<Self> {
        unsafe { RoInitialize(RO_INIT_MULTITHREADED) }?;
        Ok(Self(PhantomData))
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { RoUninitialize() };
    }
}

struct Gpu {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    direct3d: IDirect3DDevice,
}

struct Frame(ID3D11Texture2D);

unsafe impl Send for Frame {}

impl Gpu {
    fn create() -> windows::core::Result<Self> {
        let (mut device, mut context) = (None, None);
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
        let (device, context) = device.zip(context).ok_or(E_FAIL)?;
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

    fn frame(&self, item: Item, format: DirectXPixelFormat) -> windows::core::Result<Frame> {
        let interop = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
        let item: GraphicsCaptureItem = match item {
            Item::Display(display) => unsafe { interop.CreateForMonitor(display) }?,
            Item::Window(window) => unsafe { interop.CreateForWindow(window) }?,
        };
        let size = item.Size()?;
        if !valid_size(size.Width, size.Height) {
            return Err(E_FAIL.into());
        }
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&self.direct3d, format, 1, size)?;
        let (sender, receiver) = mpsc::sync_channel(1);
        let arrived = TypedEventHandler::<Direct3D11CaptureFramePool, _>::new(move |pool, _| {
            let frame = pool.ok()?.TryGetNextFrame()?;
            let access: IDirect3DDxgiInterfaceAccess = frame.Surface()?.cast()?;
            let texture: ID3D11Texture2D = unsafe { access.GetInterface() }?;
            let _ = sender.try_send(Frame(texture));
            Ok(())
        });
        let token = pool.FrameArrived(&arrived)?;
        let session = pool.CreateCaptureSession(&item)?;
        let _ = session.SetIsCursorCaptureEnabled(false);
        let _ = session.SetIsBorderRequired(false);
        let staged = session
            .StartCapture()
            .and_then(|()| receiver.recv_timeout(WAIT).map_err(|_| E_FAIL.into()))
            .and_then(|frame| self.staged(&frame));
        let _ = pool.RemoveFrameArrived(token);
        let _ = session.Close();
        let _ = pool.Close();
        staged
    }

    fn staged(&self, frame: &Frame) -> windows::core::Result<Frame> {
        let mut described = D3D11_TEXTURE2D_DESC::default();
        unsafe { frame.0.GetDesc(&mut described) };
        let wanted = D3D11_TEXTURE2D_DESC {
            Usage: D3D11_USAGE_STAGING,
            BindFlags: 0,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            MiscFlags: 0,
            ..described
        };
        let mut staging = None;
        unsafe {
            self.device
                .CreateTexture2D(&wanted, None, Some(&mut staging))
        }?;
        let staging = staging.ok_or(E_FAIL)?;
        unsafe { self.context.CopyResource(&staging, &frame.0) };
        Ok(Frame(staging))
    }

    fn read<T>(
        &self,
        frame: &Frame,
        convert: impl FnOnce(&[u8], usize, Rect) -> Option<T>,
    ) -> Option<T> {
        let mut described = D3D11_TEXTURE2D_DESC::default();
        unsafe { frame.0.GetDesc(&mut described) };
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        unsafe {
            self.context
                .Map(&frame.0, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
        }
        .ok()?;
        let pitch = mapped.RowPitch as usize;
        let whole = Rect::new(0, 0, described.Width as i32, described.Height as i32);
        let converted = (!mapped.pData.is_null()).then(|| {
            let length = pitch.saturating_mul(described.Height as usize);
            let bytes = unsafe { std::slice::from_raw_parts(mapped.pData.cast::<u8>(), length) };
            convert(bytes, pitch, whole)
        });
        unsafe { self.context.Unmap(&frame.0, 0) };
        converted.flatten()
    }
}

fn from_bgra(bytes: &[u8], pitch: usize, area: Rect) -> Option<Picture> {
    let left = usize::try_from(area.x).ok()? * 4;
    let top = usize::try_from(area.y).ok()?;
    let width = usize::try_from(area.width)
        .ok()
        .filter(|&width| width > 0)?;
    let height = usize::try_from(area.height)
        .ok()
        .filter(|&height| height > 0)?;
    if pitch < left + width * 4 || bytes.len() < (top + height) * pitch {
        return None;
    }
    let mut rgba = Vec::with_capacity(width * height * 4);
    for row in bytes.chunks_exact(pitch).skip(top).take(height) {
        for dot in row[left..left + width * 4].as_chunks::<4>().0 {
            rgba.extend_from_slice(&[dot[2], dot[1], dot[0], 255]);
        }
    }
    Some(Picture {
        width: width as u32,
        height: height as u32,
        rgba: rgba.into(),
    })
}

pub fn grab(item: Item, white: Option<f32>, cut: impl FnOnce(Rect) -> Rect) -> Option<Picture> {
    let _apartment = Apartment::enter().ok()?;
    let gpu = Gpu::create().ok()?;
    let format = if white.is_some() {
        DirectXPixelFormat::R16G16B16A16Float
    } else {
        DirectXPixelFormat::B8G8R8A8UIntNormalized
    };
    let frame = gpu.frame(item, format).ok()?;
    gpu.read(&frame, |bytes, pitch, whole| {
        let area = cut(whole);
        match white {
            Some(white) => hdr::from_scrgb(bytes, pitch, area, white),
            None => from_bgra(bytes, pitch, area),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oversized_and_empty_capture_items_are_refused() {
        assert!(valid_size(1920, 1080));
        assert!(valid_size(MAX_SIDE, 1));
        assert!(!valid_size(0, 100));
        assert!(!valid_size(-10, 100));
        assert!(!valid_size(MAX_SIDE + 1, 1));
        assert!(!valid_size(1, MAX_SIDE + 1));
        assert!(!valid_size(10_000, 10_000));
    }
}
