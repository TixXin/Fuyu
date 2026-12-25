#[cfg(target_os = "macos")]
mod mac;

#[cfg(target_os = "macos")]
pub use mac::with_latin_letters;

#[cfg(not(target_os = "macos"))]
pub fn with_latin_letters(families: Vec<String>) -> Vec<String> {
    families
}
