use serde_json::json;
use teleprompter::model::{
    BarStyle, FONT_MAX, FONT_MIN, LineHeightMode, MAX_BODY_CHARS, MAX_SCRIPTS, MAX_TITLE_CHARS, PrompterSettings,
    SPEED_MAX, SPEED_MIN, TextAlignMode, active_script, advance_scroll, build_timeline, clean_body, clean_title,
    count_script_units, estimate_duration_sec, estimate_scroll_px, fits_without_scrolling, format_duration,
    format_percent, move_script, normalize_settings, normalize_stored, place_script, sample_scripts,
    scroll_duration_sec, step_font_size, step_speed, viewport_height_px,
};

#[test]
fn normalize_settings_clamps_bounds_and_fills_defaults() {
    let defaults = PrompterSettings::default();
    let partial_val = json!({ "speed": 500, "fontSize": 4, "showInBar": true });
    let partial = normalize_settings(partial_val.as_object(), &defaults);
    assert_eq!(partial.speed, SPEED_MAX);
    assert_eq!(partial.font_size, FONT_MIN);
    assert!(partial.show_in_bar);
    assert_eq!(partial.pause_on_hover, defaults.pause_on_hover);
    assert_eq!(partial.visible_lines, defaults.visible_lines);
    assert_eq!(partial.align, defaults.align);

    let low_val = json!({
        "speed": -10,
        "fontSize": 99,
        "visibleLines": 99,
        "lineHeight": "huge",
        "countdownSec": 9,
        "barStyle": "unknown",
        "align": "right"
    });
    let low = normalize_settings(low_val.as_object(), &defaults);
    assert_eq!(low.speed, SPEED_MIN);
    assert_eq!(low.font_size, FONT_MAX);
    assert_eq!(low.visible_lines, defaults.visible_lines);
    assert_eq!(low.line_height, LineHeightMode::Normal);
    assert_eq!(low.countdown_sec, defaults.countdown_sec);
    assert_eq!(low.bar_style, BarStyle::Percent);
    assert_eq!(low.align, TextAlignMode::Center);

    assert_eq!(step_speed(SPEED_MIN, -1), SPEED_MIN);
    assert_eq!(step_speed(SPEED_MAX, 1), SPEED_MAX);
    assert_eq!(step_speed(32, 1), 38);
    assert_eq!(step_speed(32, -1), 26);
    assert_eq!(step_font_size(FONT_MIN, -1), FONT_MIN);
    assert_eq!(step_font_size(FONT_MAX, 1), FONT_MAX);
    assert_eq!(step_font_size(16, 1), 17);
}

#[test]
fn advance_scroll_handles_subpixel_spikes_end_and_loop() {
    let slow = advance_scroll(0.0, 400.0, 12, 8.0, false);
    assert!(slow.position_px > 0.0 && slow.position_px < 0.2);
    assert!(!slow.reached_end);

    let spiked = advance_scroll(10.0, 1000.0, 40, 5000.0, false);
    assert!((spiked.position_px - 20.0).abs() < 1e-6);
    assert!(!spiked.reached_end);

    let stop_end = advance_scroll(98.0, 100.0, 40, 100.0, false);
    assert!((stop_end.position_px - 100.0).abs() < 1e-6);
    assert!((stop_end.progress - 1.0).abs() < 1e-6);
    assert!(stop_end.reached_end);

    let looped = advance_scroll(98.0, 100.0, 40, 100.0, true);
    assert!(!looped.reached_end);
    assert!(looped.position_px >= 0.0 && looped.position_px < 10.0);

    let empty = advance_scroll(0.0, 0.0, 32, 16.0, false);
    assert_eq!(empty.position_px, 0.0);
    assert!(empty.reached_end);
}

fn seconds_to_scroll(distance_px: u32, speed: u32) -> f64 {
    let mut position_px = 0.0;
    let mut ms = 16u64;
    loop {
        let step = advance_scroll(position_px, f64::from(distance_px), speed, 16.0, false);
        if step.reached_end {
            return ms as f64 / 1000.0;
        }
        position_px = step.position_px;
        ms += 16;
    }
}

#[test]
fn estimated_duration_matches_actual_scroll_time() {
    for speed in [SPEED_MIN, 32, 68, SPEED_MAX] {
        for distance in [90, 240, 2400] {
            let est = f64::from(scroll_duration_sec(distance, speed));
            let actual = seconds_to_scroll(distance, speed);
            assert!((est - actual).abs() <= 0.6, "{distance} px at {speed} px/s: est={est}, actual={actual}");
        }
    }

    let intro = &sample_scripts(true, 0)[0];
    let base = PrompterSettings::default();
    let base_sec = estimate_duration_sec(&intro.body, &base);
    assert!((6..=10).contains(&base_sec), "estimated {base_sec}");

    let slow_sec = estimate_duration_sec(&intro.body, &PrompterSettings { speed: SPEED_MIN, ..base.clone() });
    assert!((17..=26).contains(&slow_sec), "slow estimated {slow_sec}");

    let big_sec = estimate_duration_sec(&intro.body, &PrompterSettings { font_size: 22, ..base.clone() });
    assert!(f64::from(big_sec) > f64::from(base_sec) * 1.3);

    assert_eq!(estimate_scroll_px("  \n ", base.font_size, base.line_height, base.visible_lines), 0);
    assert_eq!(scroll_duration_sec(0, 32), 0);
}

#[test]
fn fits_without_scrolling_distinguishes_short_empty_and_long() {
    let base = PrompterSettings::default();
    let fits = |body: &str, settings: &PrompterSettings| {
        fits_without_scrolling(body, estimate_duration_sec(body, settings))
    };
    assert!(fits("大家好，欢迎来到今天的分享。", &base));
    let eighty = "字".repeat(80);
    assert!(fits(&eighty, &base));
    assert!(!fits(&eighty, &PrompterSettings { font_size: FONT_MAX, ..base.clone() }));
    assert!(!fits(&sample_scripts(true, 0)[0].body, &base));
    assert!(!fits("  \n ", &base));
}

#[test]
fn metrics_cleaning_reordering_and_stored_normalization() {
    assert_eq!(count_script_units("大家好 Hello world 2026"), 6);
    assert_eq!(count_script_units("don't cross-check"), 2);
    assert_eq!(count_script_units("   "), 0);
    assert_eq!(format_duration(75), "1:15");
    assert_eq!(format_percent(0.426), "43%");
    assert!(viewport_height_px(16, LineHeightMode::Normal, 4) > 100);

    assert_eq!(clean_title("  Hello\r\n\nWorld  "), "Hello World");
    assert_eq!(clean_title(&"a".repeat(200)).chars().count(), MAX_TITLE_CHARS);
    assert_eq!(clean_body("A\r\nB\rC"), "A\nB\nC");
    assert_eq!(clean_body(&"x".repeat(MAX_BODY_CHARS + 50)).chars().count(), MAX_BODY_CHARS);

    let stored = normalize_stored(
        &json!({
            "scripts": [
                { "id": "a", "title": "First", "body": "Line 1\r\nLine 2" },
                { "id": "a", "title": "Duplicate", "body": "ignored" },
                { "id": "empty", "title": "   ", "body": "\n  " },
                { "id": "b", "title": "Second", "body": "Body" }
            ],
            "activeId": "missing"
        }),
        1000,
    )
    .expect("stored");
    let ids: Vec<&str> = stored.scripts.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(ids, ["a", "b"]);
    assert_eq!(stored.scripts[0].body, "Line 1\nLine 2");
    assert_eq!(stored.active_id.as_deref(), Some("a"));
    assert_eq!(active_script(&stored.scripts, Some("b")).map(|s| s.id.as_str()), Some("b"));

    let moved = move_script(&stored.scripts, "b", 0);
    assert_eq!(moved.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["b", "a"]);

    let placed = place_script(&moved, "b", None);
    assert_eq!(placed.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["a", "b"]);
    assert_eq!(MAX_SCRIPTS, 50);
}

#[test]
fn timeline_caps_json_budget_for_huge_line_count() {
    let settings = PrompterSettings::default();
    let many_lines = "a\n".repeat(10_000);
    let timeline = build_timeline(&many_lines, &settings);
    assert!(timeline.truncated);
    assert!(!timeline.lines.is_empty());
    let serialized = serde_json::to_vec(&timeline.timed_lines()).expect("json");
    assert!(serialized.len() < 200 * 1024, "serialized size {}", serialized.len());
}
