use windows::{
    System::DispatcherQueueController,
    UI::{
        Composition::{CompositionRoundedRectangleGeometry, Compositor, ContainerVisual, Desktop::DesktopWindowTarget, InsetClip, SpriteVisual},
    },
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        Graphics::Dwm::{DWMWA_USE_HOSTBACKDROPBRUSH, DwmSetWindowAttribute},
        System::{
            LibraryLoader::GetModuleHandleW,
            WinRT::{Composition::ICompositorDesktopInterop, CreateDispatcherQueueController, DQTAT_COM_NONE, DQTYPE_THREAD_CURRENT, DispatcherQueueOptions},
        },
        UI::WindowsAndMessaging::*,
    },
    core::{BOOL, Interface, PCWSTR, Result, w},
};
use windows_numerics::Vector2;

use crate::{screen::Pixels, shape::Outline};

const CLASS: PCWSTR = w!("FuyuGlass");
const TUCK: f32 = 1.0;

pub(super) struct Glass {
    window: HWND,
    shape: CompositionRoundedRectangleGeometry,
    lid: InsetClip,
    root: ContainerVisual,
    shaped: ContainerVisual,
    blur: SpriteVisual,
    _target: DesktopWindowTarget,
    _queue: Option<DispatcherQueueController>,
}

unsafe extern "system" fn answer(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match message {
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        _ => unsafe { DefWindowProcW(window, message, w, l) },
    }
}

struct Bare(HWND);

impl Drop for Bare {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            drop(unsafe { DestroyWindow(self.0) });
        }
    }
}

impl Glass {
    pub(super) fn under() -> Result<Self> {
        unsafe {
            let instance = GetModuleHandleW(None)?;
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(answer), hInstance: instance.into(), lpszClassName: CLASS, ..Default::default() });
            let style = WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOREDIRECTIONBITMAP | WS_EX_TRANSPARENT | WS_EX_LAYERED;
            let mut bare = Bare(CreateWindowExW(style, CLASS, PCWSTR::null(), WS_POPUP, 0, 0, 1, 1, None, None, Some(instance.into()), None)?);
            let window = bare.0;
            let on = BOOL(1);
            DwmSetWindowAttribute(window, DWMWA_USE_HOSTBACKDROPBRUSH, (&raw const on).cast(), size_of::<BOOL>() as u32)?;
            let options = DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_NONE };
            let queue = CreateDispatcherQueueController(options).ok();
            let compositor = Compositor::new()?;
            let target = compositor.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(window, false)?;
            let (root, shaped) = (compositor.CreateContainerVisual()?, compositor.CreateContainerVisual()?);
            let blur = compositor.CreateSpriteVisual()?;
            blur.SetBrush(&compositor.CreateHostBackdropBrush()?)?;
            shaped.Children()?.InsertAtBottom(&blur)?;
            let shape = compositor.CreateRoundedRectangleGeometry()?;
            shaped.SetClip(&compositor.CreateGeometricClipWithGeometry(&shape)?)?;
            let lid = compositor.CreateInsetClip()?;
            root.SetClip(&lid)?;
            root.Children()?.InsertAtTop(&shaped)?;
            target.SetRoot(&root)?;
            bare.0 = HWND::default();
            Ok(Self { window, shape, lid, root, shaped, blur, _target: target, _queue: queue })
        }
    }

    pub(super) fn follow(&self, island: HWND, client: Pixels, shown: bool) -> Result<()> {
        let area = Vector2 { X: client.width() as f32, Y: client.height() as f32 };
        self.root.SetSize(area)?;
        self.shaped.SetSize(area)?;
        self.blur.SetSize(area)?;
        let show = if shown { SWP_SHOWWINDOW } else { SWP_HIDEWINDOW };
        unsafe { SetWindowPos(self.window, Some(island), client.left, client.top, client.width(), client.height(), SWP_NOACTIVATE | show) }
    }

    pub(super) fn fit(&self, outline: Outline, opacity: f32) -> Result<()> {
        self.root.SetOpacity(opacity)?;
        let flush = outline.flush;
        let shown = if flush { &outline.radii[2..] } else { &outline.radii[..] };
        let radius = (outline.circled(shown.iter().copied().fold(0.0, f32::max)) - TUCK).max(0.0);
        let above = if flush { radius } else { -TUCK };
        self.lid.SetTopInset(outline.top.max(0.0))?;
        self.shape.SetOffset(Vector2 { X: outline.left + TUCK, Y: outline.top - above })?;
        self.shape.SetSize(Vector2 { X: (outline.width - 2.0 * TUCK).max(0.0), Y: (outline.height + above - TUCK).max(0.0) })?;
        self.shape.SetCornerRadius(Vector2 { X: radius, Y: radius })
    }
}

impl Drop for Glass {
    fn drop(&mut self) {
        drop(unsafe { DestroyWindow(self.window) });
    }
}
