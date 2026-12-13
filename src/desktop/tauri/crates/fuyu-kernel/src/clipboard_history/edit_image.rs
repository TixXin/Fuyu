use std::fs;

use super::edit::Edit;
use super::store::hash_bytes;
use super::{ClipboardHistoryImage, ClipboardHistoryItem, ClipboardHistoryItemKind};

pub fn image_hash(width: usize, height: usize, rgba: &[u8]) -> String {
    let mut input = Vec::with_capacity(16 + rgba.len());
    input.extend_from_slice(&width.to_le_bytes());
    input.extend_from_slice(&height.to_le_bytes());
    input.extend_from_slice(rgba);
    hash_bytes(&input)
}

pub fn editable(item: &ClipboardHistoryItem) -> Result<(), String> {
    if item.kind == ClipboardHistoryItemKind::Image && item.image.is_some() {
        Ok(())
    } else {
        Err("Only image entries can be edited as images.".to_string())
    }
}

pub fn apply_image_edit(items: &mut [ClipboardHistoryItem], id: &str, image: ClipboardHistoryImage, hash: String, now: i64) -> Result<Option<Edit>, String> {
    let item = items.iter_mut().find(|item| item.id == id).ok_or_else(|| "That clipboard entry is gone.".to_string())?;
    editable(item)?;
    if item.hash == hash {
        return Ok(None);
    }
    let edit = Edit::new(item.clone(), hash.clone(), now);
    *item = ClipboardHistoryItem {
        preview: format!("{} x {} image", image.width, image.height),
        image: Some(image),
        hash,
        ocr_text: None,
        edited_at: Some(now),
        ..item.clone()
    };
    Ok(Some(edit))
}

pub fn remove_unused(items: &[ClipboardHistoryItem], image: &ClipboardHistoryImage) -> bool {
    let used = items.iter().filter_map(|item| item.image.as_ref()).any(|kept| kept.original_path == image.original_path);
    if !used {
        let _ = fs::remove_file(&image.original_path);
        let _ = fs::remove_file(&image.thumbnail_path);
    }
    !used
}

#[cfg(test)]
#[path = "edit_image_tests.rs"]
mod tests;
