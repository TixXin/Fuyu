use crate::bar::{
    fit::{ContentParts, content_need},
    room::{AUTO_WING_MAX, BarRoom, MAX_FITTED_WIDTH, MAX_TEXT_WIDTH, MIN_TEXT_WIDTH, WidthMode},
    width::{
        BarWidth, MAX_NOTICE_WIDTH, MIN_BARE_WIDTH, MainLine, align_width, bar_width, mode_width,
        notice_width, text_width,
    },
};

const TODO: MainLine = MainLine {
    measure: Some("3 个待办"),
    extra: 0.0,
    beside_center: false,
};

fn room(scale: f64, width_extra: f64, screen_width: f64) -> BarRoom {
    BarRoom {
        scale,
        width_extra,
        on_taskbar: false,
        screen_width,
    }
}

fn widened(width_extra: f64) -> BarRoom {
    room(1.0, width_extra, 820.0)
}

fn stage_for(width: f64, scale: f64) -> f64 {
    ((width + 24.0) * scale + 4.0).ceil()
}

#[test]
fn an_empty_bar_hugs_its_items_instead_of_the_old_280px_floor() {
    let width = bar_width(&BarWidth {
        content: 168.0,
        items: 128.0,
        ..BarWidth::default()
    });
    assert!((168.0..=172.0).contains(&width), "{width}");
    assert!(width < MIN_TEXT_WIDTH - 60.0);
}

#[test]
fn a_bare_bar_with_items_behind_the_chip_stays_at_the_cap() {
    let input = BarWidth {
        content: 80.0,
        items: 408.0,
        overflow_held: true,
        room: widened(180.0),
        ..BarWidth::default()
    };
    assert_eq!(bar_width(&input), 520.0);
    let plain = BarWidth {
        content: 180.0,
        room: widened(0.0),
        ..input
    };
    assert_eq!(bar_width(&plain), 520.0);
}

#[test]
fn a_line_a_title_a_preview_an_alert_or_a_notice_keep_their_width() {
    let base = BarWidth::default();
    let inputs = [
        BarWidth {
            line: Some(TODO),
            ..base
        },
        BarWidth {
            title: Some("Fuyu"),
            ..base
        },
        BarWidth {
            peeking: true,
            ..base
        },
        BarWidth {
            alerted: true,
            ..base
        },
        BarWidth {
            notice: Some("已复制"),
            ..base
        },
    ];
    for input in inputs {
        let measured = BarWidth {
            content: 150.0,
            ..input
        };
        assert_eq!(bar_width(&measured), bar_width(&input));
    }
}

#[test]
fn before_the_bar_has_been_measured_the_text_width_is_used() {
    assert!(bar_width(&BarWidth::default()) >= MIN_TEXT_WIDTH);
}

#[test]
fn the_width_setting_widens_a_bare_bar_but_never_cuts_into_its_items() {
    let bare = |content, extra| {
        bar_width(&BarWidth {
            content,
            room: widened(extra),
            ..BarWidth::default()
        })
    };
    assert!(bare(160.0, 60.0) >= bare(160.0, 0.0) + 56.0);
    assert!(bare(160.0, -60.0) >= 160.0);
    assert!(bare(20.0, 0.0) >= MIN_BARE_WIDTH);
}

#[test]
fn pixel_alignment_only_nudges_a_bare_bar_wider() {
    for pixel_ratio in [1.0, 1.25, 1.5, 1.75] {
        for content in 100..200 {
            let content = f64::from(content);
            let width = bar_width(&BarWidth {
                content,
                pixel_ratio,
                ..BarWidth::default()
            });
            assert!(width >= content, "{content} at {pixel_ratio}");
        }
    }
}

#[test]
fn a_centred_item_needs_the_wider_side_mirrored_around_it() {
    let parts = ContentParts {
        pad_start: 18.0,
        pad_end: 18.0,
        left: 40.0,
        right: 100.0,
        open: 0.0,
        center: 60.0,
    };
    assert_eq!(content_need(parts), 60.0 + 2.0 * 118.0);
    let plain = ContentParts {
        open: 8.0,
        center: 0.0,
        ..parts
    };
    assert_eq!(content_need(plain), 184.0);
}

#[test]
fn without_plugin_items_the_width_stops_at_340() {
    let input = BarWidth {
        side: 200.0,
        ..BarWidth::default()
    };
    assert_eq!(bar_width(&input), MAX_TEXT_WIDTH);
}

#[test]
fn plugin_items_widen_the_island_past_340_up_to_the_shared_cap() {
    let plain = bar_width(&BarWidth::default());
    let widened_bar = bar_width(&BarWidth {
        items: 136.0,
        ..BarWidth::default()
    });
    assert!(widened_bar > MAX_TEXT_WIDTH && (widened_bar - plain - 136.0).abs() <= 4.0);
    let full = BarWidth {
        side: 200.0,
        items: 600.0,
        ..BarWidth::default()
    };
    assert_eq!(bar_width(&full), MAX_FITTED_WIDTH);
    let long = "x".repeat(200);
    let notice = BarWidth {
        notice: Some(&long),
        room: widened(180.0),
        ..BarWidth::default()
    };
    assert!(bar_width(&notice) <= MAX_FITTED_WIDTH);
}

#[test]
fn the_shared_cap_never_exceeds_what_the_stage_window_can_show() {
    for scale in [0.75, 1.0, 1.4, 2.0, 3.0] {
        let cap = room(scale, 0.0, 820.0).cap(WidthMode::Auto);
        assert!(
            cap <= MAX_FITTED_WIDTH && cap * scale <= 820.0,
            "{scale} {cap}"
        );
    }
}

#[test]
fn without_widening_the_bar_plugin_items_stop_at_520_even_on_a_wide_display() {
    for extra in [-60.0, 0.0, 60.0, 180.0] {
        for screen in [1366.0, 1920.0, 3840.0] {
            assert_eq!(
                room(0.89, extra, screen).cap(WidthMode::Auto),
                MAX_FITTED_WIDTH
            );
        }
    }
}

#[test]
fn a_widened_bar_lets_plugin_items_grow_up_to_what_the_display_fits() {
    let wide = room(1.0, 600.0, 1920.0);
    let cap = wide.cap(WidthMode::Auto);
    assert_eq!(cap, MAX_TEXT_WIDTH + 600.0);
    let of = |items| {
        bar_width(&BarWidth {
            items,
            room: wide,
            stage_width: 1920.0,
            ..BarWidth::default()
        })
    };
    assert_eq!(of(900.0), cap);
    assert!((of(40.0) - of(0.0) - 40.0).abs() <= 4.0 && of(40.0) < cap);
    for (scale, screen) in [
        (0.75, 1280.0),
        (0.89, 1920.0),
        (1.0, 1366.0),
        (1.25, 2560.0),
        (1.4, 3840.0),
        (1.4, 820.0),
    ] {
        let room = room(scale, 7340.0, screen);
        let widest = room.cap(WidthMode::Auto);
        assert!(widest > MAX_FITTED_WIDTH && stage_for(widest, scale) <= screen);
        assert_eq!(MAX_TEXT_WIDTH + room.max_width_extra(), widest);
        let width = bar_width(&BarWidth {
            items: 400.0,
            room,
            stage_width: screen,
            ..BarWidth::default()
        });
        assert!(width <= widest);
    }
}

#[test]
fn the_cap_matches_the_window_clamp() {
    assert_eq!(room(0.89, 5000.0, 1920.0).cap(WidthMode::Auto), 2128.0);
    assert_eq!(room(1.0, 5000.0, 2560.0).cap(WidthMode::Auto), 2532.0);
}

#[test]
fn on_the_taskbar_the_bar_keeps_520_whatever_the_setting_says() {
    for width_extra in [0.0, 180.0, 600.0, 5000.0] {
        let room = BarRoom {
            on_taskbar: true,
            ..room(0.89, width_extra, 3840.0)
        };
        assert_eq!(room.cap(WidthMode::Auto), MAX_FITTED_WIDTH);
        assert_eq!(room.max_width_extra(), MAX_FITTED_WIDTH - MAX_TEXT_WIDTH);
    }
}

#[test]
fn a_smaller_display_only_clamps_what_is_drawn() {
    let small = room(1.0, 1500.0, 1280.0).cap(WidthMode::Auto);
    assert!(small < MAX_TEXT_WIDTH + 1500.0 && stage_for(small, 1.0) <= 1280.0);
}

#[test]
fn the_wing_cap_grows_up_to_what_the_display_fits() {
    for (scale, screen, notch) in [
        (0.75, 1280.0, 180.0),
        (1.0, 1512.0, 180.0),
        (1.11, 1512.0, 180.0),
        (1.0, 1920.0, 240.0),
        (1.4, 2560.0, 200.0),
    ] {
        let wing = room(scale, 0.0, screen).max_wing_width(notch);
        assert!(wing > AUTO_WING_MAX);
        let total = (notch / scale).ceil() + 2.0 * wing;
        assert!(stage_for(total, scale) <= screen);
    }
    let small = room(1.0, 0.0, 820.0).max_wing_width(240.0);
    assert!((AUTO_WING_MAX..420.0).contains(&small));
}

#[test]
fn fixed_and_strip_widths_are_clamped_by_the_cap() {
    let of = |mode, fixed, percent, screen, cap| {
        mode_width(mode, fixed, percent, &room(1.0, 0.0, screen), cap)
    };
    assert_eq!(of(WidthMode::Auto, 500.0, 85.0, 1440.0, 1400.0), None);
    assert_eq!(
        of(WidthMode::Fixed, 600.0, 85.0, 1440.0, 1400.0),
        Some(600.0)
    );
    assert_eq!(
        of(WidthMode::Fixed, 2000.0, 85.0, 1440.0, 1200.0),
        Some(1200.0)
    );
    assert_eq!(
        of(WidthMode::Strip, 480.0, 80.0, 1500.0, 1450.0),
        Some(1197.0)
    );
    assert_eq!(
        of(WidthMode::Strip, 480.0, 100.0, 1500.0, 1450.0),
        Some(1450.0)
    );
}

#[test]
fn the_bar_grows_with_its_text_between_the_min_and_max_widths() {
    assert_eq!(text_width("", 0.0, 0.0), MIN_TEXT_WIDTH);
    assert_eq!(text_width(&"x".repeat(200), 0.0, 0.0), MAX_TEXT_WIDTH);
    let mid = text_width("abcdefg", 0.0, 0.0);
    assert!(mid > MIN_TEXT_WIDTH && mid < MAX_TEXT_WIDTH && mid.fract() == 0.0);
}

#[test]
fn extra_width_widens_the_bar_up_to_the_max() {
    assert_eq!(text_width("", 42.0, 0.0), MIN_TEXT_WIDTH + 42.0);
    assert_eq!(text_width("", -10.0, 0.0), MIN_TEXT_WIDTH);
    assert_eq!(text_width("abcdefg", 1000.0, 0.0), MAX_TEXT_WIDTH);
}

#[test]
fn the_width_setting_moves_the_whole_range_and_alignment_stays_inside_it() {
    assert_eq!(text_width("", 0.0, 60.0), MIN_TEXT_WIDTH + 60.0);
    assert_eq!(
        text_width(&"x".repeat(200), 0.0, -40.0),
        MAX_TEXT_WIDTH - 40.0
    );
    assert_eq!(text_width("abcdefg", 1000.0, 100.0), MAX_TEXT_WIDTH + 100.0);
    for extra in [-60.0, 37.0, 180.0] {
        for step in 0..=60 {
            let (min, max) = (MIN_TEXT_WIDTH + extra, MAX_TEXT_WIDTH + extra);
            let aligned = align_width(min + f64::from(step), 820.0, 1.25, min, max);
            assert!((min..=max).contains(&aligned));
        }
    }
}

#[test]
fn the_width_is_nudged_so_the_island_starts_on_a_whole_device_pixel() {
    let align = |width, ratio| align_width(width, 820.0, ratio, MIN_TEXT_WIDTH, MAX_TEXT_WIDTH);
    assert_eq!(align(301.0, 1.0), 300.0);
    assert_eq!(align(300.0, 1.0), 300.0);
    for ratio in [1.0, 1.25, 1.5, 1.75, 2.0] {
        for step in 0..=60 {
            let width = MIN_TEXT_WIDTH + f64::from(step);
            let aligned = align(width, ratio);
            assert!((aligned - width).abs() <= 4.0);
            assert_eq!(((820.0 - aligned) / 2.0 * ratio).fract(), 0.0);
        }
    }
    assert_eq!(align(301.0, 1.13), 301.0);
}

#[test]
fn a_notice_widens_the_island_past_the_usual_cap_up_to_460px() {
    let long = notice_width("Agent 会话显示在这里，点岛看全部", 200.0, 0.0);
    assert!(long > MAX_TEXT_WIDTH && long <= MAX_NOTICE_WIDTH);
    assert_eq!(notice_width("短", 0.0, 0.0), 280.0);
    assert_eq!(notice_width(&"x".repeat(200), 0.0, 12.0), 472.0);
}
