use super::{
    build_mask_plan, choose_backend, effect_box_in_view, has_glass_effect_view, rasterize_mask_alpha,
    GlassCornerShape, GlassEdge, MaskPlan, NativeGlassDecision, NativeGlassSpec, SUPERSAMPLES,
};

fn inside_corner(shape: GlassCornerShape, dx: f64, dy: f64, radius: f64) -> bool {
    match shape {
        GlassCornerShape::Round => dx * dx + dy * dy <= radius * radius,
        GlassCornerShape::Squircle => dx.powi(4) + dy.powi(4) <= radius.powi(4),
    }
}

fn point_inside_contour(plan: &MaskPlan, x: f64, y: f64) -> bool {
    let (w, h) = (plan.logical_width, plan.logical_height);
    if x < 0.0 || x > w || y < 0.0 || y > h {
        return false;
    }
    let (u, v, along, away, fillet) = match plan.edge {
        None => (x, y, w, h, 0.0),
        Some(GlassEdge::Top) => (x, y, w, h, plan.fillet),
        Some(GlassEdge::Bottom) => (x, h - y, w, h, plan.fillet),
        Some(GlassEdge::Left) => (y, x, h, w, plan.fillet),
        Some(GlassEdge::Right) => (y, w - x, h, w, plan.fillet),
    };
    let wing = u.min(along - u);
    if wing < fillet {
        return v <= fillet && wing * wing + (fillet - v).powi(2) >= fillet * fillet;
    }
    let body = along - 2.0 * fillet;
    let side = (u - fillet).min(along - fillet - u);
    let tallest = if plan.edge.is_some() { away } else { away / 2.0 };
    let top = plan.top_radius.min(body / 2.0).min(tallest);
    let bottom = plan.bottom_radius.min(body / 2.0).min(tallest);
    if v < top && side < top {
        return inside_corner(plan.corner_shape, top - side, top - v, top);
    }
    if v > away - bottom && side < bottom {
        return inside_corner(plan.corner_shape, bottom - side, v - (away - bottom), bottom);
    }
    true
}

fn sampled_alpha(plan: &MaskPlan, px: u32, py: u32) -> u8 {
    let step_x = plan.logical_width / f64::from(plan.pixel_width) / SUPERSAMPLES as f64;
    let step_y = plan.logical_height / f64::from(plan.pixel_height) / SUPERSAMPLES as f64;
    let mut hits = 0;
    for sy in 0..SUPERSAMPLES {
        for sx in 0..SUPERSAMPLES {
            let x = (f64::from(px) * SUPERSAMPLES as f64 + sx as f64 + 0.5) * step_x;
            let y = (f64::from(py) * SUPERSAMPLES as f64 + sy as f64 + 0.5) * step_y;
            hits += usize::from(point_inside_contour(plan, x, y));
        }
    }
    (hits * 255 / (SUPERSAMPLES * SUPERSAMPLES)) as u8
}

fn alpha_at(plan: &MaskPlan, alpha: &[u8], px: u32, py: u32) -> u8 {
    alpha[(py * plan.pixel_width + px) as usize]
}

fn sample_spec() -> NativeGlassSpec {
    NativeGlassSpec {
        enabled: true,
        notch_collapsed: false,
        tucked_hidden: false,
        stage_height: 460.0,
        left: 240.0,
        top: 0.0,
        width: 340.0,
        height: 38.0,
        top_radius: 0.0,
        bottom_radius: 22.0,
        fillet_radius: 8.0,
        corner_shape: GlassCornerShape::Squircle,
        edge: Some(GlassEdge::Top),
        light: false,
        tint_rgba: Some((47, 47, 55, 90)),
    }
}

#[test]
fn decision_honours_notch_collapsed_reduce_transparency_and_macos26_capsule() {
    let docked = sample_spec();
    assert_eq!(choose_backend(&docked, false, true), NativeGlassDecision::VisualEffectView);
    assert_eq!(choose_backend(&docked, true, true), NativeGlassDecision::CssFallback);

    let notch = NativeGlassSpec { notch_collapsed: true, ..docked };
    assert_eq!(choose_backend(&notch, false, true), NativeGlassDecision::Disabled);
    assert_eq!(notch_state(&notch), "disabled");

    let detached = NativeGlassSpec {
        edge: None,
        top: 10.0,
        top_radius: 22.0,
        fillet_radius: 0.0,
        ..docked
    };
    assert_eq!(choose_backend(&detached, false, true), NativeGlassDecision::GlassEffectView);
    assert_eq!(choose_backend(&detached, false, false), NativeGlassDecision::VisualEffectView);
}

fn notch_state(spec: &NativeGlassSpec) -> &'static str {
    choose_backend(spec, false, has_glass_effect_view()).state_name()
}

#[test]
fn effect_box_expands_for_fillets_and_flips_appkit_vertical_origin() {
    let top_spec = sample_spec();
    let unflipped = effect_box_in_view(&top_spec, 460.0, false);
    assert_eq!((unflipped.x, unflipped.y, unflipped.width, unflipped.height), (232.0, 422.0, 356.0, 38.0));

    let flipped = effect_box_in_view(&top_spec, 460.0, true);
    assert_eq!((flipped.x, flipped.y), (232.0, 0.0));

    let left_spec = NativeGlassSpec {
        left: 0.0,
        top: 120.0,
        width: 44.0,
        height: 180.0,
        edge: Some(GlassEdge::Left),
        ..top_spec
    };
    let side_box = effect_box_in_view(&left_spec, 460.0, false);
    assert_eq!((side_box.x, side_box.y, side_box.width, side_box.height), (0.0, 152.0, 44.0, 196.0));
}

#[test]
fn top_docked_mask_keeps_flush_top_concave_fillets_and_squircle_bottom() {
    let spec = sample_spec();
    let plan = build_mask_plan(&spec, 356.0, 38.0, 2.0);
    assert!(plan.key.stretchable);
    assert!(point_inside_contour(&plan, plan.logical_width / 2.0, 0.5), "top centre is flush");
    assert!(point_inside_contour(&plan, 6.5, 0.5), "inside top-left reverse fillet wing");
    assert!(!point_inside_contour(&plan, 1.0, 7.0), "under top-left reverse fillet arc is transparent");
    assert!(
        !point_inside_contour(&plan, plan.fillet + 1.0, plan.logical_height - 1.0),
        "outside bottom-left squircle corner is transparent"
    );
    assert!(point_inside_contour(&plan, plan.logical_width / 2.0, plan.logical_height - 1.0));

    let alpha = rasterize_mask_alpha(&plan);
    assert_eq!(alpha.len(), (plan.pixel_width * plan.pixel_height) as usize);
    assert_eq!(alpha_at(&plan, &alpha, plan.pixel_width / 2, 1), 255);
    assert_eq!(alpha_at(&plan, &alpha, 1, plan.pixel_height - 1), 0);
    let fillet_tip_px = 2;
    assert!(
        alpha_at(&plan, &alpha, fillet_tip_px, 0) > 0,
        "top-left concave fillet wing must be at the top row of the mask (y=0)"
    );
    assert_eq!(
        alpha_at(&plan, &alpha, fillet_tip_px, plan.pixel_height - 1),
        0,
        "bottom-left outer corner below the fillet must be transparent at the bottom row of the mask"
    );
    let corner_outer_px = ((plan.fillet + 1.0) * 2.0).round() as u32;
    assert_eq!(
        alpha_at(&plan, &alpha, corner_outer_px, plan.pixel_height - 1),
        0,
        "outside the bottom-left squircle corner must be transparent at the bottom row of the mask"
    );
    assert_eq!(
        alpha_at(&plan, &alpha, corner_outer_px, 1),
        255,
        "top body inside the fillet must be opaque at the top row of the mask"
    );
}

#[test]
fn default_collapsed_scale_top_docked_mask_stays_stretchable_and_aligned() {
    let spec = NativeGlassSpec {
        width: 340.0 * 0.89,
        height: 38.0 * 0.89,
        bottom_radius: 22.0 * 0.89,
        fillet_radius: 7.0,
        ..sample_spec()
    };
    let box_width = spec.width + 2.0 * spec.fillet_radius;
    let plan = build_mask_plan(&spec, box_width, spec.height, 2.0);
    assert!(plan.key.stretchable, "default 0.89 collapsed island should use cached 9-slice stretching");
    assert!(plan.top_cap + plan.bottom_cap < plan.logical_height);
}

#[test]
fn bottom_and_side_docked_masks_mirror_and_rotate_cleanly() {
    let base = sample_spec();
    let bottom = NativeGlassSpec { top: 422.0, edge: Some(GlassEdge::Bottom), ..base };
    let bottom_plan = build_mask_plan(&bottom, 356.0, 38.0, 2.0);
    assert!(
        point_inside_contour(&bottom_plan, 6.5, bottom_plan.logical_height - 0.5),
        "bottom docked reverse fillet sits at bottom edge"
    );
    assert!(!point_inside_contour(&bottom_plan, 1.0, bottom_plan.logical_height - 7.0));
    let bottom_alpha = rasterize_mask_alpha(&bottom_plan);
    assert!(
        alpha_at(&bottom_plan, &bottom_alpha, 2, bottom_plan.pixel_height - 1) > 0,
        "bottom-docked reverse fillet wing must be at the bottom row of the mask"
    );
    assert_eq!(
        alpha_at(&bottom_plan, &bottom_alpha, 2, 0),
        0,
        "top-left outer corner above a bottom-docked fillet must be transparent at the top row of the mask"
    );

    let right = NativeGlassSpec {
        left: 776.0,
        top: 100.0,
        width: 44.0,
        height: 180.0,
        bottom_radius: 22.0,
        edge: Some(GlassEdge::Right),
        ..base
    };
    let right_plan = build_mask_plan(&right, 44.0, 196.0, 2.0);
    assert!(
        point_inside_contour(&right_plan, right_plan.logical_width - 0.5, 6.5),
        "right docked reverse fillet sits along right screen edge"
    );
    assert!(!point_inside_contour(&right_plan, right_plan.logical_width - 7.0, 1.0));
}

#[test]
fn row_span_mask_matches_sampling_the_contour_point_by_point() {
    let edges = [None, Some(GlassEdge::Top), Some(GlassEdge::Bottom), Some(GlassEdge::Left), Some(GlassEdge::Right)];
    for edge in edges {
        for corner_shape in [GlassCornerShape::Round, GlassCornerShape::Squircle] {
            for (width, height, radius, fillet) in [(340.0, 180.0, 24.0, 8.0), (300.0, 34.0, 23.5, 12.0), (44.0, 180.0, 30.0, 0.0)] {
                let spec = NativeGlassSpec {
                    top_radius: radius,
                    bottom_radius: radius,
                    fillet_radius: fillet,
                    corner_shape,
                    edge,
                    ..sample_spec()
                };
                let plan = build_mask_plan(&spec, width, height, 2.0);
                let alpha = rasterize_mask_alpha(&plan);
                for py in 0..plan.pixel_height {
                    for px in 0..plan.pixel_width {
                        let (fast, sampled) = (alpha_at(&plan, &alpha, px, py), sampled_alpha(&plan, px, py));
                        assert!(fast.abs_diff(sampled) <= 16, "{edge:?} {corner_shape:?} {width}x{height} at {px},{py}: {fast} vs {sampled}");
                    }
                }
            }
        }
    }
}

#[test]
fn an_animated_radius_reuses_a_handful_of_masks() {
    let mut keys: Vec<_> = (0..=200)
        .map(|step| {
            let bottom_radius = 17.6 + (24.0 - 17.6) * f64::from(step) / 200.0;
            let height = 120.0 + f64::from(step);
            build_mask_plan(&NativeGlassSpec { bottom_radius, ..sample_spec() }, 356.0 + f64::from(step), height, 2.0).key
        })
        .collect();
    keys.dedup();
    assert!(keys.len() <= 14, "{} masks for one opening", keys.len());
}

#[test]
fn a_bar_too_short_to_stretch_still_reuses_one_mask_while_its_width_animates() {
    let spec = NativeGlassSpec { bottom_radius: 23.5, fillet_radius: 12.0, ..sample_spec() };
    let narrow = build_mask_plan(&spec, 300.0, 34.0, 2.0);
    let wide = build_mask_plan(&spec, 420.0, 34.0, 2.0);
    assert_eq!(narrow.key, wide.key);
    assert_eq!((narrow.top_cap, narrow.bottom_cap), (0.0, 0.0));
    assert!(narrow.left_cap > 0.0 && narrow.right_cap > 0.0);
}

#[test]
fn a_stretched_mask_keeps_the_whole_corner_whichever_way_appkit_reads_the_caps() {
    for edge in [GlassEdge::Top, GlassEdge::Bottom] {
        let spec = NativeGlassSpec {
            bottom_radius: 32.0,
            fillet_radius: 12.0,
            corner_shape: GlassCornerShape::Round,
            edge: Some(edge),
            ..sample_spec()
        };
        let plan = build_mask_plan(&spec, 824.0, 360.0, 2.0);
        assert!(plan.bottom_cap > 0.0 && plan.top_cap > 0.0);
        let alpha = rasterize_mask_alpha(&plan);
        let row = |index: u32| {
            let start = (index * plan.pixel_width) as usize;
            &alpha[start..start + plan.pixel_width as usize]
        };
        for (first, last) in [(plan.top_cap, plan.bottom_cap), (plan.bottom_cap, plan.top_cap)] {
            let stretched = (first * 2.0) as u32..plan.pixel_height - (last * 2.0) as u32;
            let straight = stretched.clone().all(|index| row(index) == row(stretched.start));
            assert!(straight, "{edge:?}: the stretched rows reach into a corner");
            assert_eq!(row(stretched.start)[24], 255, "{edge:?}: the sides stay flush with the island");
        }
        let outer_row = if edge == GlassEdge::Top { plan.pixel_height - 1 } else { 0 };
        let reach = row(outer_row).iter().position(|value| *value == 255).unwrap_or_default() as f64 / 2.0;
        assert!((36.0..=44.0).contains(&reach), "{edge:?}: a 32pt corner starts {reach}pt from the box edge");
    }
}
