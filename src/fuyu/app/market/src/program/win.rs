use std::{fs::Metadata, os::windows::fs::MetadataExt};

pub(super) fn reparse(info: &Metadata) -> bool {
    info.file_attributes() & 0x400 != 0
}
