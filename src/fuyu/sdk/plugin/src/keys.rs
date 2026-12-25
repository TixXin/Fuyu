const NAMED: [(&str, &str); 9] = [
    ("enter", "↩"),
    ("return", "↩"),
    ("backspace", "⌫"),
    ("delete", "⌦"),
    ("del", "⌦"),
    ("up", "↑"),
    ("down", "↓"),
    ("left", "←"),
    ("right", "→"),
];

fn sign(word: &str) -> Option<usize> {
    Some(match word {
        "ctrl" | "control" => 0,
        "alt" | "option" => 1,
        "shift" => 2,
        "win" | "windows" | "meta" | "cmd" | "command" | "super" => 3,
        _ => return None,
    })
}

pub(crate) fn on_mac(keys: &str) -> String {
    let (mut held, mut pressed) = ([false; 4], Vec::new());
    for word in keys.split('+').map(str::trim).filter(|word| !word.is_empty()) {
        let lower = word.to_ascii_lowercase();
        match sign(&lower) {
            Some(at) => held[at] = true,
            None => pressed.push(NAMED.iter().find(|(name, _)| *name == lower).map_or(word, |(_, sign)| sign)),
        }
    }
    let signs: String = held.into_iter().zip(['⌃', '⌥', '⇧', '⌘']).filter_map(|(on, sign)| on.then_some(sign)).collect();
    signs + &pressed.join("+")
}

#[cfg(test)]
mod tests {
    use super::on_mac;
    use crate::Env;

    #[test]
    fn a_registered_shortcut_is_written_with_the_signs_of_a_mac() {
        for (keys, written) in [
            ("Ctrl+Shift+1", "⌃⇧1"),
            ("Alt+Ctrl+Shift+1", "⌃⌥⇧1"),
            ("Ctrl+Alt+Cmd+Space", "⌃⌥⌘Space"),
            ("Shift+Win+V", "⇧⌘V"),
            ("Control+Alt+Left", "⌃⌥←"),
            ("Ctrl+Enter", "⌃↩"),
            ("F8", "F8"),
            ("", ""),
        ] {
            assert_eq!(on_mac(keys), written, "{keys}");
        }
    }

    #[test]
    fn it_stays_as_it_is_written_on_other_systems() {
        let on = |system: &str| Env { system: system.to_owned(), ..Env::default() }.shortcut("Alt+Shift+S");
        assert_eq!([on("windows"), on("linux"), on("macos")], ["Alt+Shift+S", "Alt+Shift+S", "⌥⇧S"]);
    }
}
