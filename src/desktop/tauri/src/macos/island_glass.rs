use std::cell::RefCell;
use std::collections::HashMap;

use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject};
use objc2::{define_class, msg_send, sel, AnyThread, ClassType, MainThreadOnly};
use objc2_app_kit::{
    NSAppearance, NSAppearanceCustomization, NSAppearanceNameVibrantDark,
    NSAppearanceNameVibrantLight, NSColor, NSImage, NSImageResizingMode, NSPanel, NSView,
    NSVisualEffectBlendingMode, NSVisualEffectMaterial, NSVisualEffectState, NSVisualEffectView,
    NSWindow, NSWindowOrderingMode, NSWorkspace,
};
use objc2_core_foundation::CFData;
use objc2_core_graphics::{
    CGBitmapInfo, CGColorRenderingIntent, CGColorSpace, CGDataProvider, CGImage, CGImageAlphaInfo,
};
use objc2_foundation::{MainThreadMarker, NSEdgeInsets, NSObject, NSObjectProtocol, NSPoint, NSRect, NSSize};
use tauri::WebviewWindow;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GlassEdge {
    Top,
    Bottom,
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GlassCornerShape {
    Round,
    Squircle,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NativeGlassSpec {
    pub enabled: bool,
    pub notch_collapsed: bool,
    pub tucked_hidden: bool,
    pub stage_height: f64,
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
    pub top_radius: f64,
    pub bottom_radius: f64,
    pub fillet_radius: f64,
    pub corner_shape: GlassCornerShape,
    pub edge: Option<GlassEdge>,
    pub light: bool,
    pub tint_rgba: Option<(u8, u8, u8, u8)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NativeGlassDecision {
    Disabled,
    CssFallback,
    GlassEffectView,
    VisualEffectView,
}

impl NativeGlassDecision {
    pub fn state_name(self) -> &'static str {
        match self {
            Self::Disabled => "disabled",
            Self::CssFallback => "css-fallback",
            Self::GlassEffectView | Self::VisualEffectView => "active",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EffectBox {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MaskKey {
    pub logical_width_tenths: u32,
    pub logical_height_tenths: u32,
    pub top_radius_tenths: u32,
    pub bottom_radius_tenths: u32,
    pub fillet_tenths: u32,
    pub scale_tenths: u32,
    pub corner_shape: GlassCornerShape,
    pub edge: Option<GlassEdge>,
    pub stretchable: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MaskPlan {
    pub key: MaskKey,
    pub logical_width: f64,
    pub logical_height: f64,
    pub pixel_width: u32,
    pub pixel_height: u32,
    pub top_cap: f64,
    pub left_cap: f64,
    pub bottom_cap: f64,
    pub right_cap: f64,
    pub top_radius: f64,
    pub bottom_radius: f64,
    pub fillet: f64,
    pub corner_shape: GlassCornerShape,
    pub edge: Option<GlassEdge>,
}

const STRETCH_CENTER_PT: f64 = 2.0;
const SUPERSAMPLES: usize = 4;
const MAX_CACHED_MASKS: usize = 32;

define_class!(
    #[unsafe(super(NSView, objc2_app_kit::NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "FuyuIslandGlassHostView"]
    struct IslandGlassHostView;

    unsafe impl NSObjectProtocol for IslandGlassHostView {}

    impl IslandGlassHostView {
        #[unsafe(method(hitTest:))]
        fn hit_test(&self, _point: NSPoint) -> *mut NSView {
            std::ptr::null_mut()
        }
    }
);

struct MountedGlass {
    host: Retained<IslandGlassHostView>,
    visual: Retained<NSVisualEffectView>,
    glass: Option<Retained<NSView>>,
    masks: Vec<(MaskKey, Retained<NSImage>)>,
    applied_mask: Option<MaskKey>,
    visual_light: Option<bool>,
    visual_visible: bool,
    glass_look: Option<GlassLook>,
}

#[derive(Clone, Copy, PartialEq)]
struct GlassLook {
    radius: f64,
    light: bool,
    tint_rgba: Option<(u8, u8, u8, u8)>,
}

thread_local! {
    static MOUNTED: RefCell<HashMap<isize, MountedGlass>> = RefCell::new(HashMap::new());
}

pub fn has_glass_effect_view() -> bool {
    AnyClass::get(c"NSGlassEffectView").is_some()
}

pub fn should_reduce_transparency() -> bool {
    NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceTransparency()
}

pub fn choose_backend(
    spec: &NativeGlassSpec,
    reduce_transparency: bool,
    glass_effect_available: bool,
) -> NativeGlassDecision {
    if !spec.enabled || spec.notch_collapsed || spec.tucked_hidden {
        return NativeGlassDecision::Disabled;
    }
    if reduce_transparency {
        return NativeGlassDecision::CssFallback;
    }
    if spec.edge.is_none() && glass_effect_available {
        return NativeGlassDecision::GlassEffectView;
    }
    NativeGlassDecision::VisualEffectView
}

pub fn effect_box_in_view(spec: &NativeGlassSpec, content_height: f64, content_is_flipped: bool) -> EffectBox {
    let fillet = if spec.edge.is_some() { spec.fillet_radius.max(0.0) } else { 0.0 };
    let (left, top, width, height) = match spec.edge {
        Some(GlassEdge::Top | GlassEdge::Bottom) => (
            spec.left - fillet,
            spec.top,
            (spec.width + 2.0 * fillet).max(1.0),
            spec.height.max(1.0),
        ),
        Some(GlassEdge::Left | GlassEdge::Right) => (
            spec.left,
            spec.top - fillet,
            spec.width.max(1.0),
            (spec.height + 2.0 * fillet).max(1.0),
        ),
        None => (spec.left, spec.top, spec.width.max(1.0), spec.height.max(1.0)),
    };
    let y = if content_is_flipped {
        top
    } else {
        content_height - top - height
    };
    EffectBox { x: left, y, width, height }
}

fn tenths(value: f64) -> u32 {
    (value.max(0.0) * 10.0).round() as u32
}

fn half_points(value: f64) -> f64 {
    (value.max(0.0) * 2.0).round() / 2.0
}

pub fn build_mask_plan(spec: &NativeGlassSpec, box_width: f64, box_height: f64, backing_scale: f64) -> MaskPlan {
    let scale = backing_scale.clamp(1.0, 3.0);
    let fillet = if spec.edge.is_some() { spec.fillet_radius.max(0.0) } else { 0.0 };
    let top_radius = if spec.edge.is_some() { 0.0 } else { half_points(spec.top_radius) };
    let bottom_radius = half_points(spec.bottom_radius);

    let along_cap = (fillet + bottom_radius).ceil() + 1.0;
    let away_cap = fillet.max(bottom_radius).ceil() + 1.0;
    let (cap_h, cap_w) = match spec.edge {
        Some(GlassEdge::Top | GlassEdge::Bottom) => (away_cap, along_cap),
        Some(GlassEdge::Left | GlassEdge::Right) => (along_cap, away_cap),
        None => {
            let cap = top_radius.max(bottom_radius).ceil() + 1.0;
            (cap, cap)
        }
    };

    let min_stretch_w = 2.0 * cap_w + STRETCH_CENTER_PT;
    let min_stretch_h = 2.0 * cap_h + STRETCH_CENTER_PT;
    let stretch_w = box_width >= min_stretch_w;
    let stretch_h = box_height >= min_stretch_h;
    let logical_width = if stretch_w { min_stretch_w } else { box_width.max(2.0) };
    let logical_height = if stretch_h { min_stretch_h } else { box_height.max(2.0) };
    let pixel_width = ((logical_width * scale).round() as u32).max(2);
    let pixel_height = ((logical_height * scale).round() as u32).max(2);

    let key = MaskKey {
        logical_width_tenths: tenths(logical_width),
        logical_height_tenths: tenths(logical_height),
        top_radius_tenths: tenths(top_radius),
        bottom_radius_tenths: tenths(bottom_radius),
        fillet_tenths: tenths(fillet),
        scale_tenths: tenths(scale),
        corner_shape: spec.corner_shape,
        edge: spec.edge,
        stretchable: stretch_w || stretch_h,
    };

    MaskPlan {
        key,
        logical_width,
        logical_height,
        pixel_width,
        pixel_height,
        top_cap: if stretch_h { cap_h } else { 0.0 },
        left_cap: if stretch_w { cap_w } else { 0.0 },
        bottom_cap: if stretch_h { cap_h } else { 0.0 },
        right_cap: if stretch_w { cap_w } else { 0.0 },
        top_radius,
        bottom_radius,
        fillet,
        corner_shape: spec.corner_shape,
        edge: spec.edge,
    }
}

struct SampleGrid {
    pixels: usize,
    per_unit: f64,
}

impl SampleGrid {
    fn cover(&self, deltas: &mut [i32], from: f64, to: f64) {
        let last = (self.pixels * SUPERSAMPLES) as f64 - 1.0;
        let first_sample = (from * self.per_unit - 0.5).ceil().max(0.0);
        let last_sample = (to * self.per_unit - 0.5).floor().min(last);
        if last_sample < first_sample {
            return;
        }
        let (start, end) = (first_sample as usize, last_sample as usize + 1);
        add_boundary(deltas, start, 1);
        add_boundary(deltas, end, -1);
    }
}

fn add_boundary(deltas: &mut [i32], sample: usize, sign: i32) {
    let (pixel, offset) = (sample / SUPERSAMPLES, (sample % SUPERSAMPLES) as i32);
    deltas[pixel] += sign * (SUPERSAMPLES as i32 - offset);
    deltas[pixel + 1] += sign * offset;
}

fn corner_inset(shape: GlassCornerShape, radius: f64, depth: f64) -> f64 {
    if radius <= 0.0 || depth <= 0.0 {
        return 0.0;
    }
    let reach = match shape {
        GlassCornerShape::Round => (radius * radius - depth * depth).max(0.0).sqrt(),
        GlassCornerShape::Squircle => (radius.powi(4) - depth.powi(4)).max(0.0).sqrt().sqrt(),
    };
    radius - reach
}

pub fn rasterize_mask_alpha(plan: &MaskPlan) -> Vec<u8> {
    let (width, height) = (plan.pixel_width as usize, plan.pixel_height as usize);
    let sideways = matches!(plan.edge, Some(GlassEdge::Left | GlassEdge::Right));
    let (along_px, away_px) = if sideways { (height, width) } else { (width, height) };
    let (along, away) = if sideways {
        (plan.logical_height, plan.logical_width)
    } else {
        (plan.logical_width, plan.logical_height)
    };
    let fillet = if plan.edge.is_some() { plan.fillet } else { 0.0 };
    let body = (along - 2.0 * fillet).max(0.0);
    let tallest = if plan.edge.is_some() { away } else { away / 2.0 };
    let top_radius = plan.top_radius.min(body / 2.0).min(tallest);
    let bottom_radius = plan.bottom_radius.min(body / 2.0).min(tallest);
    let grid = SampleGrid {
        pixels: along_px,
        per_unit: (along_px * SUPERSAMPLES) as f64 / along,
    };
    let away_step = away / (away_px * SUPERSAMPLES) as f64;
    let full = (SUPERSAMPLES * SUPERSAMPLES) as i32;
    let mut alpha = vec![0u8; width * height];
    let mut deltas = vec![0i32; along_px + 2];
    for row in 0..away_px {
        deltas.fill(0);
        for sub in 0..SUPERSAMPLES {
            let depth = ((row * SUPERSAMPLES + sub) as f64 + 0.5) * away_step;
            if fillet > 0.0 && depth <= fillet {
                let wing = (fillet * fillet - (fillet - depth).powi(2)).max(0.0).sqrt();
                grid.cover(&mut deltas, wing, fillet);
                grid.cover(&mut deltas, along - fillet, along - wing);
            }
            let inset = corner_inset(plan.corner_shape, top_radius, top_radius - depth)
                .max(corner_inset(plan.corner_shape, bottom_radius, depth - (away - bottom_radius)));
            grid.cover(&mut deltas, fillet + inset, along - fillet - inset);
        }
        let mut covered = 0;
        for (column, delta) in deltas[..along_px].iter().enumerate() {
            covered += delta;
            let value = (covered.min(full) * 255 / full) as u8;
            let index = match plan.edge {
                Some(GlassEdge::Bottom) => (height - 1 - row) * width + column,
                Some(GlassEdge::Left) => column * width + row,
                Some(GlassEdge::Right) => column * width + (width - 1 - row),
                Some(GlassEdge::Top) | None => row * width + column,
            };
            alpha[index] = value;
        }
    }
    alpha
}

fn build_mask_nsimage(plan: &MaskPlan) -> Option<Retained<NSImage>> {
    let alpha = rasterize_mask_alpha(plan);
    let mut pixels = vec![0u8; alpha.len() * 4];
    for (pixel, value) in pixels.as_chunks_mut::<4>().0.iter_mut().zip(&alpha) {
        pixel[3] = *value;
    }
    let data = CFData::from_bytes(&pixels);
    let provider = CGDataProvider::with_cf_data(Some(&data))?;
    let space = CGColorSpace::new_device_rgb()?;
    let (width, height) = (plan.pixel_width as usize, plan.pixel_height as usize);
    let bitmap = unsafe {
        CGImage::new(
            width,
            height,
            8,
            32,
            width * 4,
            Some(&space),
            CGBitmapInfo(CGImageAlphaInfo::PremultipliedLast.0),
            Some(&provider),
            std::ptr::null(),
            false,
            CGColorRenderingIntent::RenderingIntentDefault,
        )
    }?;
    let size = NSSize::new(plan.logical_width, plan.logical_height);
    let image = NSImage::initWithCGImage_size(NSImage::alloc(), &bitmap, size);
    if plan.key.stretchable {
        image.setCapInsets(NSEdgeInsets {
            top: plan.top_cap,
            left: plan.left_cap,
            bottom: plan.bottom_cap,
            right: plan.right_cap,
        });
        image.setResizingMode(NSImageResizingMode::Stretch);
    }
    Some(image)
}

fn create_glass_effect_view(frame: NSRect) -> Option<Retained<NSView>> {
    let cls = AnyClass::get(c"NSGlassEffectView")?;
    let raw: *mut AnyObject = unsafe { msg_send![cls, alloc] };
    if raw.is_null() {
        return None;
    }
    let initialized: *mut NSView = unsafe { msg_send![raw, initWithFrame: frame] };
    unsafe { Retained::from_raw(initialized) }
}

fn apply_view_appearance(view: &NSView, light: bool) {
    let appearance_name = unsafe {
        if light {
            NSAppearanceNameVibrantLight
        } else {
            NSAppearanceNameVibrantDark
        }
    };
    if let Some(appearance) = NSAppearance::appearanceNamed(appearance_name) {
        view.setAppearance(Some(&appearance));
    }
}

fn configure_glass_effect_view(
    view: &NSView,
    look: GlassLook,
    previous: Option<GlassLook>,
) {
    if previous.is_none_or(|item| item.light != look.light) {
        apply_view_appearance(view, look.light);
    }
    if previous.is_none() {
        let has_style: bool = unsafe { msg_send![view, respondsToSelector: sel!(setStyle:)] };
        if has_style {
            let clear_style: isize = 1;
            let _: () = unsafe { msg_send![view, setStyle: clear_style] };
        }
    }
    let has_radius: bool = unsafe { msg_send![view, respondsToSelector: sel!(setCornerRadius:)] };
    if has_radius {
        let _: () = unsafe { msg_send![view, setCornerRadius: look.radius.max(0.0)] };
    }
    if previous.is_some_and(|item| item.tint_rgba == look.tint_rgba) {
        return;
    }
    let has_tint: bool = unsafe { msg_send![view, respondsToSelector: sel!(setTintColor:)] };
    if has_tint {
        let color = look.tint_rgba.map(|(r, g, b, a)| {
            NSColor::colorWithSRGBRed_green_blue_alpha(
                f64::from(r) / 255.0,
                f64::from(g) / 255.0,
                f64::from(b) / 255.0,
                f64::from(a) / 255.0,
            )
        });
        let ptr: Option<&NSColor> = color.as_deref();
        let _: () = unsafe { msg_send![view, setTintColor: ptr] };
    }
}

fn ensure_mounted(window: &NSWindow, mtm: MainThreadMarker) -> Option<()> {
    let window_number = window.windowNumber();
    let content_view = window.contentView()?;
    MOUNTED.with(|slot| {
        let mut mounted = slot.borrow_mut();
        mounted.retain(|number, item| *number == window_number || unsafe { item.host.superview() }.is_some());
        if mounted.get(&window_number).is_some_and(|item| unsafe { item.host.superview() }.is_some()) {
            return Some(());
        }
        if let Some(previous) = mounted.remove(&window_number) {
            previous.host.removeFromSuperview();
        }
        let zero = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(1.0, 1.0));
        let host: Option<Retained<IslandGlassHostView>> = unsafe { msg_send![IslandGlassHostView::alloc(mtm), initWithFrame: zero] };
        let host = host?;
        host.setHidden(true);

        let visual = NSVisualEffectView::initWithFrame(NSVisualEffectView::alloc(mtm), zero);
        visual.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
        visual.setState(NSVisualEffectState::Active);
        visual.setMaterial(NSVisualEffectMaterial::HUDWindow);
        visual.setHidden(true);
        host.addSubview(&visual);

        let glass = create_glass_effect_view(zero);
        if let Some(ref glass_view) = glass {
            glass_view.setHidden(true);
            host.addSubview(glass_view);
        }

        let subviews = content_view.subviews();
        if let Some(first) = subviews.firstObject() {
            content_view.addSubview_positioned_relativeTo(&host, NSWindowOrderingMode::Below, Some(&first));
        } else {
            content_view.addSubview(&host);
        }

        mounted.insert(window_number, MountedGlass {
            host,
            visual,
            glass,
            masks: Vec::new(),
            applied_mask: None,
            visual_light: None,
            visual_visible: false,
            glass_look: None,
        });
        Some(())
    })
}

pub fn sync_webview_window(
    window: &WebviewWindow,
    spec: &NativeGlassSpec,
    mtm: MainThreadMarker,
) -> NativeGlassDecision {
    let Ok(raw) = window.ns_window() else {
        return NativeGlassDecision::CssFallback;
    };
    let Some(ns_window) = (unsafe { raw.cast::<NSWindow>().as_ref() }) else {
        return NativeGlassDecision::CssFallback;
    };
    sync_window_glass(ns_window, spec, mtm)
}

pub fn detach_window_glass(window: &NSWindow, _mtm: MainThreadMarker) {
    let mounted: Vec<MountedGlass> = MOUNTED.with(|slot| {
        let is_on = |item: &MountedGlass| item.host.window().is_some_and(|host| std::ptr::eq(&*host, window));
        slot.borrow_mut().extract_if(|_, item| is_on(item)).map(|(_, item)| item).collect()
    });
    for item in mounted {
        item.host.removeFromSuperview();
    }
}

pub fn detach_webview_window_glass(window: &WebviewWindow, mtm: MainThreadMarker) {
    let Ok(raw) = window.ns_window() else {
        return;
    };
    if let Some(ns_window) = unsafe { raw.cast::<NSWindow>().as_ref() } {
        detach_window_glass(ns_window, mtm);
    }
}

pub fn sync_window_glass(window: &NSWindow, spec: &NativeGlassSpec, mtm: MainThreadMarker) -> NativeGlassDecision {
    let decision = choose_backend(spec, should_reduce_transparency(), has_glass_effect_view());
    if matches!(decision, NativeGlassDecision::Disabled | NativeGlassDecision::CssFallback) {
        let window_number = window.windowNumber();
        MOUNTED.with(|slot| {
            if let Some(mounted) = slot.borrow_mut().get_mut(&window_number) {
                mounted.host.setHidden(true);
                mounted.visual.setHidden(true);
                mounted.visual_visible = false;
                mounted.glass_look = None;
                if let Some(ref glass) = mounted.glass {
                    glass.setHidden(true);
                }
                if !spec.enabled {
                    mounted.masks.clear();
                }
            }
        });
        return decision;
    }

    if !window.isKindOfClass(NSPanel::class()) || ensure_mounted(window, mtm).is_none() {
        return NativeGlassDecision::CssFallback;
    }

    let Some(content_view) = window.contentView() else {
        return NativeGlassDecision::CssFallback;
    };
    let bounds = content_view.bounds();
    let content_h = if bounds.size.height > 1.0 { bounds.size.height } else { spec.stage_height };
    let effect_box = effect_box_in_view(spec, content_h, content_view.isFlipped());
    let host_frame = NSRect::new(
        NSPoint::new(effect_box.x, effect_box.y),
        NSSize::new(effect_box.width, effect_box.height),
    );
    let inner_frame = NSRect::new(
        NSPoint::new(0.0, 0.0),
        NSSize::new(effect_box.width, effect_box.height),
    );
    let backing_scale = window.backingScaleFactor();
    let window_number = window.windowNumber();

    MOUNTED.with(|slot| {
        let mut borrow = slot.borrow_mut();
        let Some(mounted) = borrow.get_mut(&window_number) else {
            return NativeGlassDecision::CssFallback;
        };
        mounted.host.setFrame(host_frame);
        mounted.host.setHidden(false);

        match decision {
            NativeGlassDecision::GlassEffectView => {
                if let Some(ref glass) = mounted.glass {
                    mounted.visual.setHidden(true);
                    mounted.visual_visible = false;
                    glass.setFrame(inner_frame);
                    let radius = spec.bottom_radius.min(effect_box.width / 2.0).min(effect_box.height / 2.0);
                    let look = GlassLook { radius, light: spec.light, tint_rgba: spec.tint_rgba };
                    if mounted.glass_look != Some(look) {
                        configure_glass_effect_view(glass, look, mounted.glass_look);
                        mounted.glass_look = Some(look);
                    }
                    glass.setHidden(false);
                    return NativeGlassDecision::GlassEffectView;
                }
                apply_visual_effect(mounted, spec, inner_frame, effect_box, backing_scale)
            }
            NativeGlassDecision::VisualEffectView => {
                mounted.glass_look = None;
                if let Some(ref glass) = mounted.glass {
                    glass.setHidden(true);
                }
                apply_visual_effect(mounted, spec, inner_frame, effect_box, backing_scale)
            }
            other => other,
        }
    })
}

fn cached_mask(masks: &mut Vec<(MaskKey, Retained<NSImage>)>, plan: &MaskPlan) -> Option<Retained<NSImage>> {
    if let Some(index) = masks.iter().position(|(key, _)| *key == plan.key) {
        let entry = masks.remove(index);
        let image = entry.1.clone();
        masks.push(entry);
        return Some(image);
    }
    let image = build_mask_nsimage(plan)?;
    if masks.len() >= MAX_CACHED_MASKS {
        masks.remove(0);
    }
    masks.push((plan.key, image.clone()));
    Some(image)
}

fn apply_visual_effect(
    mounted: &mut MountedGlass,
    spec: &NativeGlassSpec,
    inner_frame: NSRect,
    effect_box: EffectBox,
    backing_scale: f64,
) -> NativeGlassDecision {
    let appearance_changed = mounted.visual_light != Some(spec.light);
    if appearance_changed {
        mounted.visual.setMaterial(if spec.light {
            NSVisualEffectMaterial::Popover
        } else {
            NSVisualEffectMaterial::HUDWindow
        });
        apply_view_appearance(&mounted.visual, spec.light);
        mounted.visual_light = Some(spec.light);
    }
    mounted.visual.setFrame(inner_frame);
    let plan = build_mask_plan(spec, effect_box.width, effect_box.height, backing_scale);
    let needs_reassert = !mounted.visual_visible || appearance_changed;
    if needs_reassert || mounted.applied_mask != Some(plan.key) {
        if let Some(image) = cached_mask(&mut mounted.masks, &plan) {
            mounted.visual.setMaskImage(Some(&image));
            mounted.applied_mask = Some(plan.key);
        }
    }
    if !mounted.visual_visible {
        mounted.visual.setHidden(false);
        mounted.visual.setNeedsDisplay(true);
        mounted.visual_visible = true;
    }
    NativeGlassDecision::VisualEffectView
}

#[cfg(test)]
#[path = "island_glass_tests.rs"]
mod tests;
