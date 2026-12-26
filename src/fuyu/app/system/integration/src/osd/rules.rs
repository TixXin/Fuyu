use super::{Candidate, Kind, Record};

pub const CLASSIC_CLASS: &str = "NativeHWNDHost";
pub const XAML_CLASS: &str = "XamlExplorerHostIslandWindow";

pub fn is_host_process(path: &str) -> bool {
    let name = base_name(path);
    name.eq_ignore_ascii_case("explorer.exe")
        || name.eq_ignore_ascii_case("shellexperiencehost.exe")
}

fn base_name(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path).trim()
}

pub fn classify(window: &Candidate) -> Option<Kind> {
    if window.hwnd == 0 || window.pid == 0 || !is_host_process(&window.process_name) {
        return None;
    }
    let title = window.title.trim();
    let size = (window.width, window.height);
    match window.class_name.as_str() {
        CLASSIC_CLASS => {
            let small = (0..=640).contains(&size.0) && (0..=480).contains(&size.1);
            (title.is_empty() && window.direct_ui_child.is_some() && small)
                .then_some(Kind::ClassicNativeHost)
        }
        XAML_CLASS => {
            let titled = title.is_empty() || title.eq_ignore_ascii_case("HardwareConfirmator");
            let small = (40..=520).contains(&size.0) && (24..=260).contains(&size.1);
            (titled
                && window.has_xaml_bridge_child
                && window.is_no_activate
                && window.is_topmost
                && small)
                .then_some(Kind::XamlExplorerIsland)
        }
        _ => None,
    }
}

pub fn record_of(window: &Candidate) -> Option<Record> {
    let kind = classify(window)?;
    Some(Record {
        hwnd: window.hwnd,
        child_hwnd: (kind == Kind::ClassicNativeHost)
            .then_some(window.direct_ui_child)
            .flatten(),
        kind,
        class_name: window.class_name.clone(),
        pid: window.pid,
        process_name: base_name(&window.process_name).to_ascii_lowercase(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flyout() -> Candidate {
        Candidate {
            hwnd: 1,
            pid: 2,
            process_name: "C:\\Windows\\Explorer.EXE".into(),
            class_name: XAML_CLASS.into(),
            width: 192,
            height: 48,
            is_topmost: true,
            is_no_activate: true,
            has_xaml_bridge_child: true,
            ..Candidate::default()
        }
    }

    #[test]
    fn only_the_system_flyouts_are_recognised() {
        assert_eq!(classify(&flyout()), Some(Kind::XamlExplorerIsland));
        let classic = Candidate {
            class_name: CLASSIC_CLASS.into(),
            direct_ui_child: Some(9),
            width: 0,
            height: 0,
            ..flyout()
        };
        let record = record_of(&classic).unwrap();
        assert_eq!(
            (record.child_hwnd, record.process_name.as_str()),
            (Some(9), "explorer.exe")
        );
        let others = [
            Candidate {
                process_name: "other.exe".into(),
                ..flyout()
            },
            Candidate {
                title: "Task View".into(),
                ..flyout()
            },
            Candidate {
                width: 1920,
                ..flyout()
            },
            Candidate {
                is_topmost: false,
                ..flyout()
            },
            Candidate {
                has_xaml_bridge_child: false,
                ..flyout()
            },
            Candidate {
                direct_ui_child: None,
                ..classic.clone()
            },
            Candidate {
                width: 800,
                height: 600,
                ..classic
            },
        ];
        for other in others {
            assert_eq!(classify(&other), None, "{other:?}");
        }
    }
}
