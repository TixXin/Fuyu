use windows::{
    Win32::{
        Graphics::{
            Direct2D::{
                Common::{D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT},
                D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_SOFTWARE, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE, D2D1CreateFactory, ID2D1Factory,
            },
            DirectWrite::{DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_METRICS, DWriteCreateFactory, IDWriteFactory},
            Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
            Imaging::{CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICImagingFactory, WICBitmapCacheOnLoad},
        },
        System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx},
    },
    core::{HSTRING, Result, w},
};
use windows_numerics::Vector2;

use super::{Letters, MAX_SIDE, Mask};

struct Tools {
    images: IWICImagingFactory,
    drawing: ID2D1Factory,
    letters: IDWriteFactory,
}

pub struct DirectWrite {
    family: HSTRING,
    tools: Option<Tools>,
}

impl DirectWrite {
    pub fn new(family: &str) -> Self {
        Self { family: HSTRING::from(family), tools: Tools::new().ok() }
    }

    fn draw(&self, tools: &Tools, text: &str, size: f32) -> Result<Mask> {
        unsafe {
            let format = tools.letters.CreateTextFormat(&self.family, None, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, w!("zh-cn"))?;
            let layout = tools.letters.CreateTextLayout(&text.encode_utf16().collect::<Vec<u16>>(), &format, f32::MAX, f32::MAX)?;
            let mut metrics = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut metrics)?;
            let width = (metrics.widthIncludingTrailingWhitespace.min(MAX_SIDE).ceil() as u32 + 4).max(1);
            let height = (metrics.height.min(MAX_SIDE).ceil() as u32 + 2).max(1);
            let bitmap = tools.images.CreateBitmap(width, height, &GUID_WICPixelFormat32bppPBGRA, WICBitmapCacheOnLoad)?;
            let kind = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                dpiX: 96.0,
                dpiY: 96.0,
                ..Default::default()
            };
            let target = tools.drawing.CreateWicBitmapRenderTarget(&bitmap, &kind)?;
            target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let white = D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };
            let brush = target.CreateSolidColorBrush(&white, None)?;
            target.BeginDraw();
            target.Clear(None);
            target.DrawTextLayout(Vector2 { X: 2.0, Y: 1.0 }, &layout, &brush, D2D1_DRAW_TEXT_OPTIONS_NONE);
            target.EndDraw(None, None)?;
            let mut pixels = vec![0u8; (width * height * 4) as usize];
            bitmap.CopyPixels(std::ptr::null(), width * 4, &mut pixels)?;
            Ok(Mask { width, height, cover: pixels.as_chunks::<4>().0.iter().map(|pixel| pixel[3]).collect() })
        }
    }
}

impl Tools {
    fn new() -> Result<Self> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            Ok(Self {
                images: CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?,
                drawing: D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?,
                letters: DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?,
            })
        }
    }
}

impl Letters for DirectWrite {
    fn mask(&self, text: &str, size: f32) -> Option<Mask> {
        self.draw(self.tools.as_ref()?, text, size.clamp(1.0, 1024.0)).ok()
    }
}
