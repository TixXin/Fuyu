use std::path::{Path, PathBuf};

use crate::system;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

pub fn file() -> Option<PathBuf> {
    system::wallpaper_file()
}

pub fn read(file: &Path, longest: u32) -> Option<Picture> {
    system::wallpaper_picture(file, longest)
}
