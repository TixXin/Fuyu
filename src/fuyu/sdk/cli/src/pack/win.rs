use std::fs::Metadata;
use std::os::windows::fs::MetadataExt;

pub(super) fn reparse_point(meta: &Metadata) -> bool {
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
    meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
}
