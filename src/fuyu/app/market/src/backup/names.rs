use std::collections::HashSet;

pub const FOLDER: &str = "backups";
const ENGINE: &str = "engine";
const SOUNDS: &str = "sounds";
const BUNDLED: &str = "bundled";
const FOLDERS: [&str; 7] = [
    "packages",
    "kept",
    "data",
    "trail",
    "tapes",
    "snapshots",
    "clipboard",
];
const NOTES: [&str; 6] = ["roster", "keys", "hunt", "settings", "board", "timers"];
const ABOUT_THE_COMPUTER: [&str; 2] = ["undo", "plugin-secrets"];
const VOLUME_FLYOUT: &str = "native-osd-state";
const DEVICES: [&str; 6] = ["con", "prn", "aux", "nul", "conin$", "conout$"];

fn is_note_of(name: &str, stem: &str) -> bool {
    let rest = name.trim_start_matches('.').strip_prefix(stem);
    rest.is_some_and(|rest| rest.starts_with('.'))
}

pub fn is_ours(path: &str) -> bool {
    let path = path.to_lowercase();
    let parts: Vec<&str> = path.split('/').collect();
    match parts.as_slice() {
        [ENGINE | SOUNDS] => true,
        [note] => is_note_of(note, BUNDLED),
        [SOUNDS, sound] => sound.ends_with(".wav"),
        [ENGINE, "packages", ".staging", ..] => false,
        [ENGINE, "data", note] if is_note_of(note, VOLUME_FLYOUT) => false,
        [ENGINE, name] if NOTES.iter().any(|stem| is_note_of(name, stem)) => true,
        [ENGINE, name, ..] => FOLDERS.contains(name),
        _ => false,
    }
}

pub fn is_about_the_computer(path: &str) -> bool {
    let path = path.to_lowercase();
    match path.split('/').collect::<Vec<_>>().as_slice() {
        [ENGINE, "data", note] => is_note_of(note, VOLUME_FLYOUT),
        [ENGINE, note] => ABOUT_THE_COMPUTER.iter().any(|stem| is_note_of(note, stem)),
        _ => false,
    }
}

fn is_device(part: &str) -> bool {
    let stem = part.split('.').next().unwrap_or_default().trim_end();
    let numbered = ["com", "lpt"].iter().any(|port| {
        let rest = stem.strip_prefix(port).unwrap_or_default();
        rest.chars().count() == 1 && rest.chars().all(|digit| "123456789¹²³".contains(digit))
    });
    numbered || DEVICES.contains(&stem)
}

pub fn is_sound(path: &str) -> bool {
    let sound = |part: &str| {
        !part.is_empty()
            && !part.ends_with(['.', ' '])
            && !part.contains(['\\', ':', '<', '>', '"', '|', '?', '*'])
            && !part.chars().any(char::is_control)
            && !is_device(&part.to_lowercase())
    };
    path.split('/').all(sound)
}

pub fn first_clash<'a>(paths: impl Iterator<Item = &'a str> + Clone) -> Option<&'a str> {
    let mut files = HashSet::new();
    for path in paths.clone() {
        if !files.insert(path.to_lowercase()) {
            return Some(path);
        }
    }
    paths.into_iter().find(|path| {
        let path = path.to_lowercase();
        let mut ends = path.match_indices('/').map(|(at, _)| &path[..at]);
        ends.any(|folder| files.contains(folder))
    })
}

pub fn of(made_ms: i64, version: &str) -> String {
    let at = jiff::Timestamp::from_millisecond(made_ms).unwrap_or_default();
    let version: String = version
        .chars()
        .map(|letter| if is_plain(letter) { letter } else { '-' })
        .collect();
    let version = version.trim_end_matches('.');
    let version = if version.is_empty() { "0" } else { version };
    format!("{}Z-{version}", at.strftime("%Y%m%dT%H%M%S%3f"))
}

fn is_plain(letter: char) -> bool {
    letter.is_ascii_alphanumeric() || ".-+".contains(letter)
}

pub fn is_ours_there(name: &str) -> bool {
    let notes = ["contents", "seen", "wanted", "swap"];
    let is_note = notes.iter().any(|stem| {
        let rest = name.strip_prefix(stem);
        rest.is_some_and(|rest| ["", ".json", ".json.tmp"].contains(&rest))
    });
    let passing = [".making-", ".restoring", "set-aside-"];
    is_note || is_backup(name) || passing.iter().any(|stem| name.starts_with(stem))
}

pub fn is_backup(name: &str) -> bool {
    let Some((stamp, version)) = name.split_once("Z-") else {
        return false;
    };
    let shape = |(at, letter): (usize, u8)| match at {
        8 => letter == b'T',
        _ => letter.is_ascii_digit(),
    };
    stamp.len() == 18
        && stamp.bytes().enumerate().all(shape)
        && !version.is_empty()
        && !version.ends_with('.')
        && version.chars().all(is_plain)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_fuyu_keeps_there_is_taken() {
        for ours in [
            "engine/settings.json",
            "engine/data/@a/x/notes.db",
            "engine/data/@a/x/logs/kept.txt",
            "engine/packages/@a/x/1/plugin.wasm",
            "sounds/done.wav",
            "bundled.json",
        ] {
            assert!(is_ours(ours), "{ours}");
        }
        for other in [
            "holiday.jpg",
            "engine/mine.txt",
            "engine/src/main.rs",
            "sounds/album/song.wav",
            "sounds/notes.txt",
            "engine/data/native-osd-state.json",
            "Documents/work.txt",
            "backups/x/manifest.json",
            "logs/fuyu.log",
            "bin/fuyu.exe",
            "fuyu.lock",
            "open.sock",
            "home.json",
            "crashes.json",
            "relay.json",
            "engine/trash/1",
            "engine/blobs/1",
            "engine/logs/@a/x.log",
            "engine/undo.json",
            "engine/undo.last.json",
            "engine/plugin-secrets.json",
            "Engine/Undo.json",
            "engine/packages/.staging/1/plugin.toml",
        ] {
            assert!(!is_ours(other), "{other}");
        }
    }

    #[test]
    fn a_path_that_could_lead_elsewhere_is_not_sound() {
        for sound in [
            "engine/a.json",
            "engine/data/@a/茶/x y.db-wal",
            "engine/console",
        ] {
            assert!(is_sound(sound), "{sound}");
        }
        for odd in [
            "",
            "/etc/passwd",
            "engine//a",
            "engine/../../a",
            "../a",
            "./a",
            "C:/a",
            "engine/a:stream",
            "engine\\..\\a",
            "\\\\server\\a",
            "engine/nul",
            "engine/NUL.txt",
            "engine/com1",
            "engine/LPT9.log",
            "engine/a.",
            "engine/a ",
            "engine/a\nb",
            "engine/",
        ] {
            assert!(!is_sound(odd), "{odd:?}");
        }
    }

    #[test]
    fn two_names_for_one_place_clash() {
        let clash = |paths: &[&'static str]| first_clash(paths.iter().copied());
        assert_eq!(clash(&["a/b", "a/c", "ab"]), None);
        assert_eq!(clash(&["a/b", "A/B"]), Some("A/B"));
        assert_eq!(clash(&["a/b/c", "a/B"]), Some("a/b/c"));
    }

    #[test]
    fn a_name_is_made_and_known_again() {
        let name = of(1_800_000_000_123, "0.5.0-beta.1");
        assert_eq!(name, "20270115T080000123Z-0.5.0-beta.1");
        for passing in ["contents", "seen.json", "swap.json.tmp", ".making-1", &name] {
            assert!(is_ours_there(passing), "{passing}");
        }
        assert!(!is_ours_there("pre-update-0.4.2-1") && !is_ours_there("seen.txt"));
        assert!(is_backup(&name) && is_backup(&of(0, "")) && is_backup(&of(0, "../x.")));
        for other in [
            "pre-update-0.4.2-1",
            "contents",
            "20270115T080000123Z-",
            "20270115T080000123Z-a/b",
            "2027011ST080000123Z-1",
            ".making-1",
        ] {
            assert!(!is_backup(other), "{other}");
        }
    }
}
