use std::{
    collections::BTreeMap,
    path::Path,
    rc::Rc,
    time::Duration,
};

use app_kit::Theme;
use app_shell_core::{
    arbiter::desk::{Desk, Wishes},
    open::{collapse::CollapseMode, session::OpenedBy},
    pages::size::PanelSize,
    settings::{IslandForm, IslandSettings},
};
use app_shell_native::{Pixels as NativePixels, Screen};
use app_shell_ui::{Ground, Island, PageEntry, Room, Word};
use gpui::{
    App, AppContext, AsyncApp, Bounds, QuitMode, SharedString, WindowBackgroundAppearance,
    WindowBounds, WindowHandle, WindowKind, WindowOptions, point, px, size,
};

use crate::{
    Done,
    cases::{Case, Flow, select},
    fake::{ControlKind, PAGE_WITH_ACTIONS, PAGE_WITHOUT_ACTIONS, ProbeHost, pages_for},
    inspect::{BoxRect, click_at, draw, format_rect, inspect_layout, scroll_at, send_key, snapshot_a11y},
};

const CANVAS_W: f64 = 920.0;
const CANVAS_H: f64 = 460.0;
const NOTCH_W: f32 = 200.0;
const NOTCH_H: f32 = 34.0;

fn hidden_window() -> WindowOptions {
    let dimensions = size(px(CANVAS_W as f32), px(CANVAS_H as f32));
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(
            point(px(0.0), px(0.0)),
            dimensions,
        ))),
        titlebar: None,
        show: false,
        focus: false,
        kind: WindowKind::PopUp,
        is_resizable: false,
        window_min_size: Some(dimensions),
        window_background: WindowBackgroundAppearance::Transparent,
        ..WindowOptions::default()
    }
}

fn ground_for(notch: bool) -> Ground {
    let w = CANVAS_W as i32;
    let h = CANVAS_H as i32;
    let area = NativePixels::new(0, 0, w, h);
    let cutout = notch.then(|| NativePixels::new(w / 2 - 100, 0, NOTCH_W as i32, NOTCH_H as i32));
    Ground {
        screens: Rc::new(move || {
            vec![Screen {
                id: "probe".to_owned(),
                area,
                work: area,
                primary: true,
                scale: 1.0,
                notch: cutout,
            }]
        }),
        cursor: Rc::new(|| None),
    }
}

fn settings_for(width: f64, height: f64, notch: bool, pages: &[PageEntry]) -> IslandSettings {
    let mut settings = IslandSettings {
        collapse: CollapseMode::Manual,
        form: if notch { IslandForm::Notch } else { IslandForm::Top },
        panel: PanelSize {
            width,
            height: height.max(320.0),
        },
        ..IslandSettings::default()
    };
    for page in pages {
        settings
            .page_sizes
            .insert(page.key.to_string(), PanelSize { width, height });
    }
    settings
}

fn to_rgba(picture: gpui::BgraImage) -> Done<image::RgbaImage> {
    let size = picture.size();
    let (width, height) = (u32::try_from(size.width.0)?, u32::try_from(size.height.0)?);
    let mut bytes = picture.into_bytes();
    for pixel in bytes.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
        let solid = u32::from(pixel[3]);
        for (part, under) in pixel.iter_mut().zip([110_u32, 140, 170]) {
            *part = ((u32::from(*part) * solid + under * (255 - solid)) / 255) as u8;
        }
        pixel[3] = 255;
    }
    image::RgbaImage::from_raw(width, height, bytes)
        .ok_or_else(|| "the picture has the wrong length".into())
}

fn capture(island: &WindowHandle<Island>, cx: &mut App) -> Done<image::RgbaImage> {
    draw(island, cx)?;
    let picture = island.update(cx, |_, window, _| window.render_to_image())??;
    to_rgba(picture)
}

fn save_rgba(image: &image::RgbaImage, file: &Path) -> Done<()> {
    image.save(file)?;
    Ok(())
}

async fn settle(island: &WindowHandle<Island>, rest: Duration, cx: &mut AsyncApp) -> Done<()> {
    for _ in 0..2 {
        cx.update(|cx| draw(island, cx))?;
        cx.background_executor().timer(rest).await;
    }
    cx.update(|cx| draw(island, cx))
}

fn print_report(
    tag: &str,
    host: &ProbeHost,
    report: &crate::inspect::LayoutReport,
    extra: &str,
) {
    let header_boxes: Vec<String> = report
        .headers
        .iter()
        .map(|(key, rect)| {
            format!(
                "{}={:.1},{:.1}({:.1}x{:.1})",
                key,
                rect.left,
                rect.top,
                rect.width(),
                rect.height()
            )
        })
        .collect();
    println!(
        "PROBE [{tag}] a11y={} missing={} panel={} gap={:?} after_hdr_room={:?} overflow={:?} more_dist={:?} seen_calls={} seen={:?} clicked={:?} squeezed={:?} notch_hit={:?} focus={:?} btns[mp={} ma={} fs={} set={} tuck={} fold={}] headers=[{}] {extra}",
        report.a11y_available,
        report.missing_metrics,
        format_rect(report.panel),
        report.remaining_gap.map(|v| (v * 10.0).round() / 10.0),
        report.room_after_headers.map(|v| (v * 10.0).round() / 10.0),
        report.right_overflow.map(|v| (v * 10.0).round() / 10.0),
        report.more_distance.map(|v| (v * 10.0).round() / 10.0),
        host.seen_call_count(),
        host.last_seen(),
        host.activated(),
        report.squeezed_controls,
        report.notch_intrusions,
        report.focus_label,
        format_rect(report.more_pages),
        format_rect(report.more_actions),
        format_rect(report.fresh_settings),
        format_rect(report.settings),
        format_rect(report.tuck),
        format_rect(report.fold),
        header_boxes.join(" "),
    );
}

fn click_visible_headers(
    island: &WindowHandle<Island>,
    host: &ProbeHost,
    panel: Option<BoxRect>,
    cx: &mut App,
) -> Done<Vec<SharedString>> {
    host.clear_activated();
    let Some(panel_box) = panel else {
        return Ok(Vec::new());
    };
    let mut targets: Vec<(SharedString, BoxRect)> = host
        .drawn_bounds()
        .into_iter()
        .map(|(key, bounds)| (key, BoxRect::from_bounds(bounds)))
        .filter(|(_, rect)| rect.top < panel_box.top + 46.0 && rect.width() > 0.0)
        .collect();
    targets.sort_by(|a, b| a.1.left.total_cmp(&b.1.left));
    for (key, rect) in targets {
        let center = rect.center();
        let x = f32::from(center.x);
        if x <= panel_box.left || x >= panel_box.right {
            continue;
        }
        let is_menu = matches!(
            host.action_spec(&key).map(|spec| &spec.kind),
            Some(ControlKind::Menu { .. })
        );
        click_at(island, center, cx)?;
        if is_menu {
            send_key(island, "escape", cx)?;
        }
    }
    Ok(host.activated())
}

fn more_actions_point(
    report: &crate::inspect::LayoutReport,
    font_scale: f32,
    notch: bool,
) -> Option<gpui::Point<gpui::Pixels>> {
    if let Some(box_rect) = report.more_actions {
        return Some(box_rect.center());
    }
    let panel = report.panel?;
    let scale = font_scale.max(1.0);
    let btn = 24.0 * scale;
    let gap = 2.0 * scale;
    let inline_right = report
        .headers
        .values()
        .filter(|rect| rect.top < panel.top + 46.0 && rect.width() > 0.0)
        .map(|rect| rect.right)
        .reduce(f32::max);
    let y = if notch {
        panel.top + NOTCH_H / 2.0
    } else {
        panel.top + 10.0 + 17.0 * scale
    };
    let x = match inline_right {
        Some(right) => right + gap + btn / 2.0,
        None => {
            let from_right = panel.right - 20.0 - 4.0 * btn - 4.0 * gap - btn / 2.0;
            if notch {
                let right_wing =
                    (panel.left + panel.right) / 2.0 + NOTCH_W / 2.0 + 8.0 + gap + btn / 2.0;
                from_right.max(right_wing)
            } else {
                from_right
            }
        }
    };
    (x > panel.left && x < panel.right).then(|| point(px(x), px(y)))
}

fn more_pages_point(
    report: &crate::inspect::LayoutReport,
    notch: bool,
) -> Option<gpui::Point<gpui::Pixels>> {
    if let Some(box_rect) = report.more_pages {
        return Some(box_rect.center());
    }
    let panel = report.panel?;
    let y = if notch {
        panel.top + NOTCH_H / 2.0
    } else {
        panel.top + 10.0 + 17.0
    };
    let first_header = report
        .headers
        .values()
        .filter(|rect| rect.top < panel.top + 46.0 && rect.width() > 0.0)
        .map(|rect| rect.left)
        .reduce(f32::min)
        .unwrap_or(panel.right - 20.0 - 104.0);
    let room = (first_header - (panel.left + 20.0) - 2.0).max(0.0);
    let visible = ((room / 36.0).floor() as usize).saturating_sub(1);
    let x = panel.left + 20.0 + (visible as f32) * 36.0 + 18.0;
    (x > panel.left && x < panel.right).then(|| point(px(x), px(y)))
}

async fn run_case(
    case: Case,
    folder: &Path,
    compares: &mut BTreeMap<&'static str, Vec<(String, image::RgbaImage)>>,
    cx: &mut AsyncApp,
) -> Done<()> {
    let spec = case.style.spec();
    let lang = spec.lang;
    let notch_dim = case.notch.then_some((NOTCH_W, NOTCH_H));
    cx.update(|cx| {
        cx.set_reduce_motion(true);
        Theme::new(&spec).install(cx);
    });
    let host = ProbeHost::new(lang, case.dataset);
    let pages = pages_for(lang, case.pages, Some(case.height));
    let initial_settings = settings_for(case.width, case.height, case.notch, &pages);
    let entries = host.entries();
    let opening = cx.update(|cx| {
        let host = Rc::clone(&host);
        let pages = pages.clone();
        let entries = entries.clone();
        let settings = initial_settings.clone();
        cx.open_window(hidden_window(), move |window, cx| {
            cx.new(|cx| {
                let desk = Desk::new(Wishes::default(), []);
                let room = Room {
                    width: CANVAS_W,
                    height: CANVAS_H,
                };
                let mut island = Island::new(host, settings, desk, room);
                island.set_ground(ground_for(case.notch), cx);
                island.set_pages(pages, cx);
                island.set_headers(entries, cx);
                island.open_at(Some(PAGE_WITH_ACTIONS), OpenedBy::Click, window, cx);
                island
            })
        })
    });
    let rest = cx.update(|cx| Theme::of(cx).motion.fast);
    let island = opening.await?;
    host.set_stage_note("frame-1-empty");
    settle(&island, rest, cx).await?;

    let empty_report = cx.update(|cx| inspect_layout(&island, &host, lang, notch_dim, cx))?;
    let calls_before_repeat = host.seen_call_count();
    cx.update(|cx| {
        for _ in 0..3 {
            draw(&island, cx)?;
        }
        Done::Ok(())
    })?;
    let calls_after_repeat = host.seen_call_count();
    let repeat_note = format!("repeat_delta={}", calls_after_repeat - calls_before_repeat);
    let empty_tag = format!("{}-{}-{}-empty", case.style.name(), case.form_tag(), case.id);
    print_report(&empty_tag, &host, &empty_report, &repeat_note);

    let save_empty = matches!(
        case.flow,
        Flow::AsyncPair { save_empty: true, .. } | Flow::OpenMore { save_empty: true, .. }
    );
    if save_empty {
        let img = cx.update(|cx| capture(&island, cx))?;
        save_rgba(&img, &folder.join(case.filename("empty")))?;
    }

    let delivered = host.deliver_pending();
    host.set_stage_note(format!("frame-2-loaded({})", delivered.len()));
    settle(&island, rest, cx).await?;
    let loaded_report = cx.update(|cx| inspect_layout(&island, &host, lang, notch_dim, cx))?;
    let loaded_img = cx.update(|cx| capture(&island, cx))?;
    let loaded_tag = format!("{}-{}-{}-loaded", case.style.name(), case.form_tag(), case.id);
    let clicked_inline = cx.update(|cx| click_visible_headers(&island, &host, loaded_report.panel, cx))?;
    print_report(
        &loaded_tag,
        &host,
        &loaded_report,
        &format!("delivered={delivered:?} inline_clicked={clicked_inline:?}"),
    );

    if let Some(group) = case.compare_group
        && !matches!(case.flow, Flow::NarrowSwitchRestore { .. })
    {
        compares
            .entry(group)
            .or_default()
            .push((case.id.to_owned(), loaded_img.clone()));
    }

    match case.flow {
        Flow::AsyncPair { save_loaded, .. } => {
            if save_loaded {
                save_rgba(&loaded_img, &folder.join(case.filename("loaded")))?;
            }
        }
        Flow::OpenMore {
            scroll_bottom,
            save_loaded,
            save_more,
            save_esc,
            ..
        } => {
            if save_loaded {
                save_rgba(&loaded_img, &folder.join(case.filename("loaded")))?;
            }
            host.clear_activated();
            if let Some(more_spot) = more_actions_point(&loaded_report, spec.font_scale, case.notch) {
                let before_seen = host.last_seen().len();
                cx.update(|cx| click_at(&island, more_spot, cx))?;
                settle(&island, rest, cx).await?;
                let opened = host.last_seen().len() > before_seen;
                let late_in_more = host.deliver_pending();
                if !late_in_more.is_empty() {
                    settle(&island, rest, cx).await?;
                }
                let more_report = cx.update(|cx| inspect_layout(&island, &host, lang, notch_dim, cx))?;
                let opened_actions_count = host.activated().len();
                let last_key = host.actions.last().map(|action| SharedString::from(action.key));
                if scroll_bottom && opened {
                    let sheet_spot = more_report.panel.and_then(|panel| {
                        let visible = more_report
                            .headers
                            .values()
                            .copied()
                            .filter(|rect| {
                                rect.top >= panel.top + 44.0 && rect.bottom <= panel.bottom - 12.0
                            })
                            .min_by(|a, b| a.top.total_cmp(&b.top));
                        visible.or(Some(BoxRect {
                            left: panel.right - 140.0,
                            top: panel.top + 70.0,
                            right: panel.right - 40.0,
                            bottom: panel.top + 130.0,
                        }))
                    });
                    if let Some(spot) = sheet_spot {
                        for _ in 0..12 {
                            cx.update(|cx| scroll_at(&island, spot.center(), -140.0, cx))?;
                        }
                        settle(&island, rest, cx).await?;
                    }
                }
                host.set_stage_note(if scroll_bottom {
                    "popover-scrolled-bottom"
                } else {
                    "popover-open"
                });
                let after_scroll = cx.update(|cx| inspect_layout(&island, &host, lang, notch_dim, cx))?;
                let mut tail_clicked = false;
                if opened
                    && let Some(last) = &last_key
                    && let Some(rect) = after_scroll.headers.get(last).copied()
                {
                    let clickable = after_scroll.panel.is_some_and(|panel| {
                        let c = rect.center();
                        let x = f32::from(c.x);
                        let y = f32::from(c.y);
                        x > panel.left && x < panel.right && y > panel.top + 40.0 && y < panel.bottom - 8.0
                    });
                    if clickable {
                        cx.update(|cx| click_at(&island, rect.center(), cx))?;
                        settle(&island, rest, cx).await?;
                        tail_clicked = host.activated().contains(last);
                    }
                }
                let more_img = cx.update(|cx| capture(&island, cx))?;
                if save_more {
                    let suffix = if scroll_bottom { "more-bottom" } else { "more" };
                    save_rgba(&more_img, &folder.join(case.filename(suffix)))?;
                }
                let more_tag = format!("{}-{}-{}-more", case.style.name(), case.form_tag(), case.id);
                print_report(
                    &more_tag,
                    &host,
                    &after_scroll,
                    &format!(
                        "more_opened={opened} open_spurious_actions={opened_actions_count} tail_key={last_key:?} tail_clicked={tail_clicked}"
                    ),
                );
                host.set_stage_note("after-esc");
                let before_esc_actions = host.activated().len();
                cx.update(|cx| send_key(&island, "escape", cx))?;
                settle(&island, rest, cx).await?;
                let esc_report = cx.update(|cx| inspect_layout(&island, &host, lang, notch_dim, cx))?;
                let after_esc_actions = host.activated().len();
                let face = cx.update(|cx| island.update(cx, |island, _, _| island.face()))?;
                let trigger_word = Word::MoreHeaders.text(lang);
                let returned_to_trigger = esc_report.focus_label.as_deref() == Some(trigger_word);
                let esc_tag = format!("{}-{}-{}-esc", case.style.name(), case.form_tag(), case.id);
                print_report(
                    &esc_tag,
                    &host,
                    &esc_report,
                    &format!(
                        "face={face:?} esc_returned={returned_to_trigger} esc_spurious_actions={}",
                        after_esc_actions - before_esc_actions
                    ),
                );
                if save_esc {
                    let esc_img = cx.update(|cx| capture(&island, cx))?;
                    save_rgba(&esc_img, &folder.join(case.filename("esc")))?;
                }
            } else {
                let tag = format!("{}-{}-{}-more-missing", case.style.name(), case.form_tag(), case.id);
                print_report(&tag, &host, &loaded_report, "more_actions_button=clipped_or_missing");
            }
        }
        Flow::BothMoreButtons => {
            host.clear_activated();
            host.set_stage_note("more-pages-open");
            let seen_before = host.seen_call_count();
            if let Some(pages_spot) = more_pages_point(&loaded_report, case.notch) {
                cx.update(|cx| click_at(&island, pages_spot, cx))?;
                settle(&island, rest, cx).await?;
            }
            let seen_delta = host.seen_call_count() - seen_before;
            let spurious = host.activated().len();
            let report = cx.update(|cx| inspect_layout(&island, &host, lang, notch_dim, cx))?;
            let tree = cx.update(|cx| snapshot_a11y(&island, cx))?;
            let img = cx.update(|cx| capture(&island, cx))?;
            save_rgba(&img, &folder.join(case.filename("pages")))?;
            let tag = format!("{}-{}-{}-pages", case.style.name(), case.form_tag(), case.id);
            print_report(
                &tag,
                &host,
                &report,
                &format!(
                    "a11y_nodes={} more_pages_seen_delta={seen_delta} spurious_actions={spurious}",
                    tree.nodes.len()
                ),
            );
        }
        Flow::NarrowSwitchRestore {
            save_narrow_p2,
            save_restore_p1,
        } => {
            host.clear_activated();
            host.load_all();
            let narrow_pages = pages_for(lang, case.pages, Some(240.0));
            let narrow_settings = settings_for(480.0, 240.0, case.notch, &narrow_pages);
            cx.update(|cx| {
                island.update(cx, |island, _, cx| {
                    island.set_settings(narrow_settings, cx);
                })
            })?;
            host.set_stage_note("narrow-480x240-page-1");
            settle(&island, rest, cx).await?;
            let narrow_p1 = cx.update(|cx| inspect_layout(&island, &host, lang, notch_dim, cx))?;
            print_report(
                &format!("{}-480x240-narrow-p1", case.style.name()),
                &host,
                &narrow_p1,
                "step=shrink-800-to-480",
            );

            cx.update(|cx| {
                island.update(cx, |island, window, cx| {
                    island.go(PAGE_WITHOUT_ACTIONS, window, cx);
                })
            })?;
            host.set_stage_note("narrow-480x240-page-2-no-own-actions");
            settle(&island, rest, cx).await?;
            let narrow_p2 = cx.update(|cx| inspect_layout(&island, &host, lang, notch_dim, cx))?;
            let narrow_p2_img = cx.update(|cx| capture(&island, cx))?;
            print_report(
                &format!("{}-480x240-narrow-switch-p2", case.style.name()),
                &host,
                &narrow_p2,
                "step=switch-to-page-2-global-only",
            );
            if save_narrow_p2 {
                let file = folder.join(format!("{}-480x240-mixed12-narrow-switch-p2.png", case.style.name()));
                save_rgba(&narrow_p2_img, &file)?;
            }
            if let Some(group) = case.compare_group {
                compares
                    .entry(group)
                    .or_default()
                    .push(("narrow-switch-p2".to_owned(), narrow_p2_img));
            }

            let wide_settings = settings_for(800.0, 320.0, case.notch, &pages);
            cx.update(|cx| {
                island.update(cx, |island, window, cx| {
                    island.set_settings(wide_settings, cx);
                    island.go(PAGE_WITH_ACTIONS, window, cx);
                })
            })?;
            host.set_stage_note("restored-800x320-page-1");
            settle(&island, rest, cx).await?;
            let restored = cx.update(|cx| inspect_layout(&island, &host, lang, notch_dim, cx))?;
            let restored_img = cx.update(|cx| capture(&island, cx))?;
            print_report(
                &format!("{}-800x320-restore-wide-p1", case.style.name()),
                &host,
                &restored,
                "step=restore-480-to-800-page-1",
            );
            if save_restore_p1 {
                let file = folder.join(format!("{}-800x320-mixed12-restore-wide-p1.png", case.style.name()));
                save_rgba(&restored_img, &file)?;
            }
            if let Some(group) = case.compare_group {
                compares
                    .entry(group)
                    .or_default()
                    .push(("restore-wide-p1".to_owned(), restored_img));
            }
        }
    }

    cx.update(|cx| island.update(cx, |_, window, _| window.remove_window()))?;
    Ok(())
}

fn stack_compare(rows: &[(String, image::RgbaImage)], file: &Path) -> Done<()> {
    if rows.is_empty() {
        return Ok(());
    }
    let width = rows.iter().map(|(_, img)| img.width()).max().unwrap_or(0);
    let gap = 8_u32;
    let strip_heights: Vec<u32> = rows
        .iter()
        .map(|(name, img)| {
            let scale = (img.height() as f32 / CANVAS_H as f32).max(1.0);
            let logical_want = if name.contains("restore") { 344.0 } else { 256.0 };
            let want = (logical_want * scale).round() as u32;
            img.height().min(want)
        })
        .collect();
    let total_height: u32 =
        strip_heights.iter().sum::<u32>() + gap * (rows.len().saturating_sub(1) as u32);
    let mut canvas = image::RgbaImage::from_pixel(width, total_height, image::Rgba([76, 98, 120, 255]));
    let mut y_offset = 0_u32;
    for ((_, img), strip_h) in rows.iter().zip(strip_heights) {
        let x_offset = (width - img.width()) / 2;
        for y in 0..strip_h {
            for x in 0..img.width() {
                canvas.put_pixel(x_offset + x, y_offset + y, *img.get_pixel(x, y));
            }
        }
        y_offset += strip_h + gap;
    }
    canvas.save(file)?;
    println!("COMPARE {} rows={} size={}x{}", file.display(), rows.len(), width, total_height);
    Ok(())
}

pub async fn run(folder: &Path, filters: &[String], cx: &mut AsyncApp) -> Done<()> {
    let cases = select(filters)?;
    std::fs::create_dir_all(folder)?;
    cx.update(|cx| {
        cx.set_reduce_motion(true);
        cx.set_quit_mode(QuitMode::Explicit);
    });
    let mut compares: BTreeMap<&'static str, Vec<(String, image::RgbaImage)>> = BTreeMap::new();
    for case in cases {
        run_case(case, folder, &mut compares, cx).await?;
    }
    for (group, rows) in &compares {
        if rows.len() >= 2 {
            let file = folder.join(format!("{group}-compare-all{}.png", rows.len()));
            stack_compare(rows, &file)?;
        }
    }
    cx.update(|cx| cx.quit());
    Ok(())
}
