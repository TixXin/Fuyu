use std::path::Path;

use super::panic_log::{append_capped, now_text, sanitize_single_line};

pub const FILE_NAME: &str = "island-zorder.log";
const MAX_CLASS_CHARS: usize = 96;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZOrderEvent<'a> {
    LayerChange {
        front: bool,
    },
    LayerApply {
        front: bool,
        ok: bool,
    },
    TopmostLost {
        ex_style: u32,
    },
    TopmostRestore {
        ok: bool,
        ex_style: u32,
    },
    TopmostGaveUp {
        attempts: u32,
        window_secs: u64,
        ex_style: u32,
    },
    CoverRaise {
        ok: bool,
        class_name: &'a str,
        ex_style: u32,
    },
    CoverGaveUp {
        attempts: u32,
        class_name: &'a str,
        ex_style: u32,
    },
}

fn layer_target(front: bool) -> &'static str {
    if front {
        "front"
    } else {
        "bottom"
    }
}

fn format_class(raw: &str) -> String {
    let kind = raw.split('[').next().unwrap_or_default();
    sanitize_single_line(kind, MAX_CLASS_CHARS).replace(' ', "_")
}

pub fn format_line(time: &str, version: &str, event: ZOrderEvent<'_>) -> String {
    match event {
        ZOrderEvent::LayerChange { front } => {
            format!("{time} v{version} event=layer-change target={}\n", layer_target(front))
        }
        ZOrderEvent::LayerApply { front, ok } => {
            format!("{time} v{version} event=layer-apply target={} ok={ok}\n", layer_target(front))
        }
        ZOrderEvent::TopmostLost { ex_style } => {
            format!("{time} v{version} event=topmost-lost ex_style=0x{ex_style:08x}\n")
        }
        ZOrderEvent::TopmostRestore { ok, ex_style } => {
            format!("{time} v{version} event=topmost-restore ok={ok} ex_style=0x{ex_style:08x}\n")
        }
        ZOrderEvent::TopmostGaveUp {
            attempts,
            window_secs,
            ex_style,
        } => {
            format!(
                "{time} v{version} event=topmost-gave-up attempts={attempts} window_secs={window_secs} ex_style=0x{ex_style:08x}\n"
            )
        }
        ZOrderEvent::CoverRaise { ok, class_name, ex_style } => {
            format!(
                "{time} v{version} event=cover-raise ok={ok} class={} ex_style=0x{ex_style:08x}\n",
                format_class(class_name)
            )
        }
        ZOrderEvent::CoverGaveUp { attempts, class_name, ex_style } => {
            format!(
                "{time} v{version} event=cover-gave-up attempts={attempts} class={} ex_style=0x{ex_style:08x}\n",
                format_class(class_name)
            )
        }
    }
}

pub fn record(home: &Path, version: &str, event: ZOrderEvent<'_>) {
    let line = format_line(&now_text(), version, event);
    append_capped(&home.join(FILE_NAME), &line);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn formats_all_zorder_state_change_events_without_window_titles() {
        let t = "2026-12-20 10:00:00+08:00";
        assert_eq!(
            format_line(t, "0.3.17", ZOrderEvent::LayerChange { front: false }),
            "2026-12-20 10:00:00+08:00 v0.3.17 event=layer-change target=bottom\n"
        );
        assert_eq!(
            format_line(t, "0.3.17", ZOrderEvent::LayerApply { front: true, ok: true }),
            "2026-12-20 10:00:00+08:00 v0.3.17 event=layer-apply target=front ok=true\n"
        );
        assert_eq!(
            format_line(t, "0.3.17", ZOrderEvent::TopmostLost { ex_style: 0x0008_0080 }),
            "2026-12-20 10:00:00+08:00 v0.3.17 event=topmost-lost ex_style=0x00080080\n"
        );
        assert_eq!(
            format_line(t, "0.3.17", ZOrderEvent::TopmostRestore { ok: false, ex_style: 0x0008_0080 }),
            "2026-12-20 10:00:00+08:00 v0.3.17 event=topmost-restore ok=false ex_style=0x00080080\n"
        );
        assert_eq!(
            format_line(
                t,
                "0.3.17",
                ZOrderEvent::TopmostGaveUp {
                    attempts: 5,
                    window_secs: 60,
                    ex_style: 0x0008_0088,
                }
            ),
            "2026-12-20 10:00:00+08:00 v0.3.17 event=topmost-gave-up attempts=5 window_secs=60 ex_style=0x00080088\n"
        );
        assert_eq!(
            format_line(
                t,
                "0.3.17",
                ZOrderEvent::CoverRaise {
                    ok: true,
                    class_name: "Chrome WidgetWin\n1[report.exe;;1]",
                    ex_style: 0x0000_0008,
                }
            ),
            "2026-12-20 10:00:00+08:00 v0.3.17 event=cover-raise ok=true class=Chrome_WidgetWin_1 ex_style=0x00000008\n"
        );
        assert_eq!(
            format_line(
                t,
                "0.3.17",
                ZOrderEvent::CoverGaveUp {
                    attempts: 5,
                    class_name: "  ",
                    ex_style: 0x0008_0008,
                }
            ),
            "2026-12-20 10:00:00+08:00 v0.3.17 event=cover-gave-up attempts=5 class=- ex_style=0x00080008\n"
        );
    }

    #[test]
    fn record_writes_and_rotates_island_zorder_log_when_capped() {
        let dir = std::env::temp_dir().join(format!("fuyu-zorder-log-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join(FILE_NAME);
        let filler = "2026-12-20 10:00:00+08:00 v0.3.17 event=topmost-lost ex_style=0x00080080\n";
        fs::write(&path, filler.repeat(1100)).unwrap();
        assert!(fs::metadata(&path).unwrap().len() > 64 * 1024);

        record(&dir, "0.3.17", ZOrderEvent::TopmostRestore { ok: true, ex_style: 0x0008_0088 });
        let text = fs::read_to_string(&path).unwrap();
        assert!((text.len() as u64) < 64 * 1024);
        assert!(text.ends_with("event=topmost-restore ok=true ex_style=0x00080088\n"));

        let _ = fs::remove_dir_all(&dir);
    }
}
