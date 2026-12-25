use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use fuyu_plugin::Failure;
use fuyu_plugin::api::Caller;
use fuyu_system_data::fs::{At, Kind, Remove, Rename, Stat, State, Status};

use crate::model::{
    Breadcrumb, ClipboardItem, ExternalDrive, OpError, SortBy, StorageEntry, classify_kind, is_hidden_entry,
    sort_entries,
};
use crate::paths::{
    ancestors_between, base_name, build_breadcrumbs, find_owning_drive, is_case_only_rename, is_inside_root,
    is_same_path, join_path, normalize_path, parent_dir, pick_unique_name, validate_new_name,
};
use crate::services::{Fs, Pace, Timer};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DirectoryView {
    pub entries: Vec<StorageEntry>,
    pub current_path: String,
    pub can_go_up: bool,
    pub breadcrumbs: Vec<Breadcrumb>,
    pub safe_for_drag: bool,
    pub truncated: bool,
    pub fell_back_from: Option<String>,
}

pub struct MoveRequest {
    pub clipboard: ClipboardItem,
    pub dest_dir: String,
    pub drives: Vec<ExternalDrive>,
    pub windows: bool,
}

fn cancelled(flag: &AtomicBool) -> bool {
    flag.load(Ordering::Relaxed)
}

fn map_failure(failure: Failure) -> OpError {
    match failure.code.as_str() {
        Failure::NOT_FOUND => OpError::NotFound,
        _ => OpError::Other(failure.message),
    }
}

pub async fn check_ancestors_not_links(
    fs: &dyn Fs,
    dir: &str,
    drive: &ExternalDrive,
    windows: bool,
) -> Result<(), OpError> {
    let ancestors = ancestors_between(dir, &drive.root, windows);
    if ancestors.is_empty() {
        return Ok(());
    }
    let expected = ancestors.len();
    let statuses = fs
        .stat(Caller::default(), Stat { paths: ancestors })
        .await
        .map_err(map_failure)?;
    if statuses.len() != expected {
        return Err(OpError::DriveChanged);
    }
    for status in statuses {
        if status.link {
            return Err(OpError::OutsideDrive);
        }
        if status.state != State::Present {
            return Err(OpError::DriveChanged);
        }
        if status.kind != Some(Kind::Dir) {
            return Err(OpError::OutsideDrive);
        }
    }
    Ok(())
}

pub async fn list_directory(
    fs: &dyn Fs,
    timer: Arc<dyn Timer>,
    drive: &ExternalDrive,
    requested: &str,
    show_hidden: bool,
    sort_by: SortBy,
    windows: bool,
) -> DirectoryView {
    let root = normalize_path(&drive.root, windows);
    let target = if !requested.is_empty() && is_inside_root(requested, &root, windows) {
        normalize_path(requested, windows)
    } else {
        root.clone()
    };
    let mut pace = Pace::new(timer);
    if let Ok((entries, truncated)) = read_dir_entries(fs, &mut pace, &target, show_hidden, sort_by, windows).await {
        let safe = check_ancestors_not_links(fs, &target, drive, windows).await.is_ok();
        return DirectoryView {
            entries,
            can_go_up: !is_same_path(&target, &root, windows),
            breadcrumbs: build_breadcrumbs(drive, &target, windows),
            current_path: target,
            safe_for_drag: safe,
            truncated,
            fell_back_from: None,
        };
    }
    let failed_name = if is_same_path(&target, &root, windows) {
        drive.name.clone()
    } else {
        base_name(&target).to_owned()
    };
    if !is_same_path(&target, &root, windows)
        && let Ok((entries, truncated)) = read_dir_entries(fs, &mut pace, &root, show_hidden, sort_by, windows).await
    {
        return DirectoryView {
            entries,
            current_path: root.clone(),
            can_go_up: false,
            breadcrumbs: build_breadcrumbs(drive, &root, windows),
            safe_for_drag: true,
            truncated,
            fell_back_from: Some(failed_name),
        };
    }
    DirectoryView {
        entries: Vec::new(),
        current_path: root.clone(),
        can_go_up: false,
        breadcrumbs: build_breadcrumbs(drive, &root, windows),
        safe_for_drag: true,
        truncated: false,
        fell_back_from: Some(failed_name),
    }
}

async fn read_dir_entries(
    fs: &dyn Fs,
    pace: &mut Pace,
    dir: &str,
    show_hidden: bool,
    sort_by: SortBy,
    windows: bool,
) -> Result<(Vec<StorageEntry>, bool), Failure> {
    let listing = fs.list(Caller::default(), At { path: dir.to_owned() }).await?;
    let truncated = listing.truncated;
    let mut entries = Vec::with_capacity(listing.entries.len());
    for raw in listing.entries {
        pace.spend(raw.name.len() + 64).await;
        if !show_hidden && is_hidden_entry(&raw.name) {
            continue;
        }
        let is_dir = raw.kind == Kind::Dir;
        let is_link = raw.kind == Kind::Link;
        let path = join_path(dir, &raw.name, windows);
        let kind = classify_kind(&raw.name, is_dir);
        entries.push(StorageEntry {
            name: raw.name,
            path,
            is_dir,
            is_link,
            size: if is_dir { 0 } else { raw.size },
            modified_ms: raw.modified_ms.unwrap_or(0),
            kind,
        });
    }
    sort_entries(&mut entries, sort_by);
    Ok((entries, truncated))
}

async fn require_own_entry<'a>(
    fs: &dyn Fs,
    target: &str,
    drives: &'a [ExternalDrive],
    windows: bool,
) -> Result<(String, &'a ExternalDrive, Status), OpError> {
    let drive = find_owning_drive(target, drives, windows).ok_or(OpError::OutsideDrive)?;
    let full = normalize_path(target, windows);
    if is_same_path(&full, &drive.root, windows) {
        return Err(OpError::CannotModifyRoot);
    }
    let statuses = fs
        .stat(Caller::default(), Stat { paths: vec![full.clone()] })
        .await
        .map_err(map_failure)?;
    let Some(status) = statuses.into_iter().next() else {
        return Err(OpError::NotFound);
    };
    if status.state == State::Unreachable {
        return Err(OpError::DriveChanged);
    }
    if status.state != State::Present && !status.link {
        return Err(OpError::NotFound);
    }
    let parent = parent_dir(&full, windows).ok_or(OpError::CannotModifyRoot)?;
    check_ancestors_not_links(fs, &parent, drive, windows).await?;
    Ok((full, drive, status))
}

async fn require_target_missing(fs: &dyn Fs, target: &str) -> Result<(), OpError> {
    let statuses = fs
        .stat(Caller::default(), Stat { paths: vec![target.to_owned()] })
        .await
        .map_err(map_failure)?;
    let Some(status) = statuses.first() else {
        return Err(OpError::DriveChanged);
    };
    if status.link || status.state == State::Present {
        return Err(OpError::AlreadyExists);
    }
    if status.state != State::Missing {
        return Err(OpError::DriveChanged);
    }
    Ok(())
}

pub async fn rename_entry(
    fs: &dyn Fs,
    drives: &[ExternalDrive],
    target: &str,
    new_name: &str,
    windows: bool,
) -> Result<String, OpError> {
    let (full, drive, _) = require_own_entry(fs, target, drives, windows).await?;
    let clean = validate_new_name(new_name)?;
    let parent = parent_dir(&full, windows).ok_or(OpError::CannotModifyRoot)?;
    let next = join_path(&parent, &clean, windows);
    if !is_inside_root(&next, &drive.root, windows) {
        return Err(OpError::OutsideDrive);
    }
    if full == next {
        return Ok(next);
    }
    let listing = fs.list(Caller::default(), At { path: parent }).await.map_err(map_failure)?;
    if listing.truncated {
        return Err(OpError::DirectoryTooLarge);
    }
    let current_name = base_name(&full);
    let clean_lower = clean.to_lowercase();
    let case_only = is_case_only_rename(&full, &next, windows);
    if case_only {
        if listing
            .entries
            .iter()
            .any(|entry| entry.name != current_name && entry.name.to_lowercase() == clean_lower)
        {
            return Err(OpError::AlreadyExists);
        }
    } else {
        if listing
            .entries
            .iter()
            .any(|entry| entry.name.to_lowercase() == clean_lower)
        {
            return Err(OpError::AlreadyExists);
        }
        require_target_missing(fs, &next).await?;
    }
    fs.rename(Caller::default(), Rename { from: full, to: next.clone(), replace: false })
        .await
        .map_err(map_failure)?;
    Ok(next)
}

pub async fn move_entry(fs: &dyn Fs, request: &MoveRequest) -> Result<String, OpError> {
    let clipboard = &request.clipboard;
    let drives = &request.drives;
    let windows = request.windows;
    let src_drive = find_owning_drive(&clipboard.path, drives, windows).ok_or(OpError::OutsideDrive)?;
    let dest_drive = find_owning_drive(&request.dest_dir, drives, windows).ok_or(OpError::OutsideDrive)?;
    if src_drive.id != dest_drive.id {
        return Err(OpError::CrossDriveUnsupported);
    }
    let (src, _, _) = require_own_entry(fs, &clipboard.path, drives, windows).await?;
    let dir = normalize_path(&request.dest_dir, windows);
    check_ancestors_not_links(fs, &dir, dest_drive, windows).await?;
    if clipboard.is_dir && is_inside_root(&dir, &src, windows) {
        return Err(OpError::IntoSelf);
    }
    let item_name = base_name(&src).to_owned();
    let direct = join_path(&dir, &item_name, windows);
    if is_same_path(&src, &direct, windows) {
        return Ok(src);
    }
    let listing = fs.list(Caller::default(), At { path: dir.clone() }).await.map_err(map_failure)?;
    if listing.truncated {
        return Err(OpError::DirectoryTooLarge);
    }
    let existing: Vec<String> = listing.entries.into_iter().map(|entry| entry.name).collect();
    let dest_name = pick_unique_name(&existing, &item_name, clipboard.is_dir)?;
    let target = join_path(&dir, &dest_name, windows);
    require_target_missing(fs, &target).await?;
    fs.rename(Caller::default(), Rename { from: src, to: target.clone(), replace: false })
        .await
        .map_err(map_failure)?;
    Ok(target)
}

pub async fn delete_entry(
    fs: &dyn Fs,
    timer: Arc<dyn Timer>,
    drives: &[ExternalDrive],
    target: &str,
    windows: bool,
    cancel: &AtomicBool,
) -> Result<(), OpError> {
    let (full, _, status) = require_own_entry(fs, target, drives, windows).await?;
    if !status.link && status.kind == Some(Kind::Dir) {
        inspect_delete_tree(fs, timer, &full, windows, cancel).await?;
    }
    if cancelled(cancel) {
        return Err(OpError::Cancelled);
    }
    fs.remove(Caller::default(), Remove { path: full, recursive: true, permanent: true })
        .await
        .map_err(map_failure)
}

async fn inspect_delete_tree(
    fs: &dyn Fs,
    timer: Arc<dyn Timer>,
    root: &str,
    windows: bool,
    cancel: &AtomicBool,
) -> Result<(), OpError> {
    let mut pace = Pace::new(timer);
    let mut pending = vec![root.to_owned()];
    while let Some(dir) = pending.pop() {
        if cancelled(cancel) {
            return Err(OpError::Cancelled);
        }
        let listing = fs
            .list(Caller::default(), At { path: dir.clone() })
            .await
            .map_err(|_| OpError::UnreadableSubtree)?;
        if listing.truncated {
            return Err(OpError::UnreadableSubtree);
        }
        for entry in listing.entries {
            pace.spend(entry.name.len() + 64).await;
            if entry.kind == Kind::Dir {
                pending.push(join_path(&dir, &entry.name, windows));
            }
        }
    }
    Ok(())
}
