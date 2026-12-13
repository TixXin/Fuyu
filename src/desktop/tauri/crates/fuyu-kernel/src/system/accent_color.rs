pub fn accent_hex(abgr: u32) -> String {
    let red = abgr & 0xff;
    let green = (abgr >> 8) & 0xff;
    let blue = (abgr >> 16) & 0xff;
    format!("#{red:02x}{green:02x}{blue:02x}")
}

#[cfg(target_os = "macos")]
pub fn macos_accent_color() -> Option<String> {
    fuyu_platform::macos::appearance::accent_color()
}

#[cfg(test)]
mod tests {
    use super::accent_hex;

    #[test]
    fn abgr_turns_into_rgb_hex() {
        assert_eq!(accent_hex(0xffd4_7800), "#0078d4");
        assert_eq!(accent_hex(0x0000_00ff), "#ff0000");
    }
}
