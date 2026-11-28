use std::sync::mpsc;
use std::time::Duration;

use objc2_foundation::MainThreadMarker;
use tauri::{AppHandle, Manager};

use super::geometry::SideDockEdge;
use super::glass::SideDockGlassFrame;
use crate::macos::island_glass::{sync_window_ptr, GlassCornerShape, GlassEdge, NativeGlassDecision, NativeGlassSpec};

const MAIN_THREAD_WAIT: Duration = Duration::from_millis(200);

pub(super) fn spec_for(frame: Option<SideDockGlassFrame>, stage_height: f64) -> NativeGlassSpec {
    let off = NativeGlassSpec {
        enabled: false,
        notch_collapsed: false,
        tucked_hidden: false,
        stage_height,
        left: 0.0,
        top: 0.0,
        width: 1.0,
        height: 1.0,
        top_radius: 0.0,
        bottom_radius: 0.0,
        fillet_radius: 0.0,
        corner_shape: GlassCornerShape::Round,
        edge: None,
        light: false,
        tint_rgba: None,
    };
    let Some(frame) = frame else {
        return off;
    };
    let radius = frame.radius.max(0.0);
    let tint_alpha = ((frame.intensity.clamp(0.0, 100.0) * 0.18) * 2.55).round() as u8;
    let [r, g, b] = frame.tint;
    NativeGlassSpec {
        enabled: true,
        left: frame.left,
        top: frame.top,
        width: frame.width.max(1.0),
        height: frame.height.max(1.0),
        top_radius: radius,
        bottom_radius: radius,
        corner_shape: if frame.squircle { GlassCornerShape::Squircle } else { GlassCornerShape::Round },
        edge: frame.attached.map(|edge| match edge {
            SideDockEdge::Left => GlassEdge::Left,
            SideDockEdge::Right => GlassEdge::Right,
        }),
        light: frame.light,
        tint_rgba: (tint_alpha > 0).then_some((r, g, b, tint_alpha)),
        ..off
    }
}

pub(super) fn sync(app: &AppHandle, edge: SideDockEdge, frame: Option<SideDockGlassFrame>) -> Result<String, String> {
    let window = app
        .get_webview_window(edge.label())
        .ok_or_else(|| format!("{} is not open", edge.label()))?;
    let stage_height = window
        .inner_size()
        .ok()
        .zip(window.scale_factor().ok())
        .map(|(size, scale)| f64::from(size.height) / scale.max(0.1))
        .unwrap_or(0.0);
    let spec = spec_for(frame, stage_height);
    let ptr = window.ns_window().map_err(|error| error.to_string())? as usize;
    let decision = match MainThreadMarker::new() {
        Some(mtm) => sync_window_ptr(ptr, &spec, mtm),
        None => {
            let (sender, receiver) = mpsc::sync_channel(1);
            window
                .run_on_main_thread(move || {
                    if let Some(mtm) = MainThreadMarker::new() {
                        let _ = sender.send(sync_window_ptr(ptr, &spec, mtm));
                    }
                })
                .map_err(|error| error.to_string())?;
            receiver.recv_timeout(MAIN_THREAD_WAIT).unwrap_or(NativeGlassDecision::CssFallback)
        }
    };
    Ok(decision.state_name().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(attached: Option<SideDockEdge>) -> SideDockGlassFrame {
        SideDockGlassFrame {
            left: 72.0,
            top: 8.0,
            width: 380.0,
            height: 540.0,
            radius: 14.0,
            attached,
            squircle: true,
            light: false,
            tint: [14, 15, 22],
            intensity: 50.0,
        }
    }

    #[test]
    fn no_frame_turns_the_glass_off() {
        let spec = spec_for(None, 560.0);
        assert!(!spec.enabled);
        assert_eq!(spec.stage_height, 560.0);
    }

    #[test]
    fn a_floating_drawer_is_a_rounded_box_where_the_page_drew_it() {
        let spec = spec_for(Some(frame(None)), 560.0);
        assert!(spec.enabled && !spec.notch_collapsed && !spec.tucked_hidden);
        assert_eq!((spec.left, spec.top, spec.width, spec.height), (72.0, 8.0, 380.0, 540.0));
        assert_eq!((spec.top_radius, spec.bottom_radius, spec.fillet_radius), (14.0, 14.0, 0.0));
        assert_eq!(spec.edge, None);
        assert_eq!(spec.corner_shape, GlassCornerShape::Squircle);
        assert_eq!(spec.tint_rgba, Some((14, 15, 22, 23)));
    }

    #[test]
    fn a_drawer_against_the_screen_edge_keeps_square_corners_on_that_side() {
        assert_eq!(spec_for(Some(frame(Some(SideDockEdge::Right))), 560.0).edge, Some(GlassEdge::Right));
        assert_eq!(spec_for(Some(frame(Some(SideDockEdge::Left))), 560.0).edge, Some(GlassEdge::Left));
    }

    #[test]
    fn no_intensity_means_no_tint() {
        let spec = spec_for(Some(SideDockGlassFrame { intensity: 0.0, ..frame(None) }), 560.0);
        assert_eq!(spec.tint_rgba, None);
    }
}
