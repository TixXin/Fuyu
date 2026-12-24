use std::path::Path;

use super::panic_log::{append_capped, now_text, sanitize_single_line};

pub const FILE_NAME: &str = "island-visibility.log";
const MAX_CLASS_CHARS: usize = 96;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    OnScreen,
    OffScreen,
    Empty,
    Unknown,
}

impl Place {
    fn name(self) -> &'static str {
        match self {
            Self::OnScreen => "on-screen",
            Self::OffScreen => "off-screen",
            Self::Empty => "empty",
            Self::Unknown => "unknown",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VisibilityEvent<'a> {
    Fullscreen {
        active: bool,
        covers_island: bool,
        shell: bool,
        window: bool,
        front_is_fuyu: bool,
        front_class: &'a str,
    },
    Island {
        shown: bool,
        cloaked: bool,
        hidden_by_user: bool,
        tucked: bool,
        game: bool,
        tuck_style: &'static str,
        expanded: bool,
        place: Place,
        rect: (i32, i32, i32, i32),
    },
    Taskbar {
        docked: bool,
        placed: bool,
        reason: &'static str,
        widest_class: &'a str,
        widest_width: i32,
        bar_width: i32,
    },
}

fn class_label(class: &str) -> String {
    let kind = class.split('[').next().unwrap_or_default();
    sanitize_single_line(kind, MAX_CLASS_CHARS).replace(' ', "_")
}

pub fn format_line(time: &str, version: &str, event: VisibilityEvent<'_>) -> String {
    match event {
        VisibilityEvent::Fullscreen { active, covers_island, shell, window, front_is_fuyu, front_class } => {
            let front = if front_is_fuyu { "fuyu".to_string() } else { class_label(front_class) };
            format!(
                "{time} v{version} event=fullscreen active={active} covers_island={covers_island} shell={shell} window={window} front={front}\n"
            )
        }
        VisibilityEvent::Island { shown, cloaked, hidden_by_user, tucked, game, tuck_style, expanded, place, rect } => {
            let (left, top, width, height) = rect;
            format!(
                "{time} v{version} event=island shown={shown} cloaked={cloaked} hidden_by_user={hidden_by_user} tucked={tucked} game={game} tuck_style={tuck_style} expanded={expanded} place={} rect={left},{top},{width},{height}\n",
                place.name()
            )
        }
        VisibilityEvent::Taskbar { docked, placed, reason, widest_class, widest_width, bar_width } => {
            format!(
                "{time} v{version} event=taskbar docked={docked} placed={placed} reason={reason} widest={} widest_width={widest_width} bar_width={bar_width}\n",
                class_label(widest_class)
            )
        }
    }
}

pub fn record(home: &Path, version: &str, event: VisibilityEvent<'_>) {
    append_capped(&home.join(FILE_NAME), &format_line(&now_text(), version, event));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_says_what_was_taken_for_fullscreen_and_how_the_island_was_left() {
        let fullscreen = VisibilityEvent::Fullscreen {
            active: true,
            covers_island: true,
            shell: false,
            window: true,
            front_is_fuyu: false,
            front_class: "Some Window\nClass[report.exe;;1]",
        };
        assert_eq!(
            format_line("t", "0.4.0", fullscreen),
            "t v0.4.0 event=fullscreen active=true covers_island=true shell=false window=true front=Some_Window_Class\n"
        );
        let island = VisibilityEvent::Island {
            shown: true,
            cloaked: false,
            hidden_by_user: false,
            tucked: true,
            game: true,
            tuck_style: "hidden",
            expanded: false,
            place: Place::OffScreen,
            rect: (1402, -34, 340, 34),
        };
        assert_eq!(
            format_line("t", "0.4.0", island),
            "t v0.4.0 event=island shown=true cloaked=false hidden_by_user=false tucked=true game=true tuck_style=hidden expanded=false place=off-screen rect=1402,-34,340,34\n"
        );
        let taskbar = VisibilityEvent::Taskbar {
            docked: true,
            placed: false,
            reason: "no-room",
            widest_class: "Quote Bar[quotes.exe;;1]",
            widest_width: 1490,
            bar_width: 1920,
        };
        assert_eq!(
            format_line("t", "0.4.3", taskbar),
            "t v0.4.3 event=taskbar docked=true placed=false reason=no-room widest=Quote_Bar widest_width=1490 bar_width=1920\n"
        );
    }
}
