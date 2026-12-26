use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use fuyu_contracts_clipboard::shelf::Add;
use fuyu_plugin::Cx;
use fuyu_plugin::api::Caller;
use fuyu_system_integration::shell::{Open as ShellOpen, Reveal};

use crate::drives::{eject_external_drive, verify_same_drive};
use crate::model::{BusyKind, BusyState, ClipboardItem, Notice, OpError, PendingDelete};
use crate::ops::{MoveRequest, delete_entry, move_entry, rename_entry};
use crate::paths::{base_name, find_owning_drive, is_same_path, normalize_path};
use crate::services::{FileShelfV1, FsV1, ProcessV1, ShellIntegrationV1, TimerV1, VolumesV1};
use crate::{Act, ExternalStorage};

impl ExternalStorage {
    pub(crate) fn selected_row_path(&self, cx: &Cx<Act>) -> Option<String> {
        if let Some(row) = cx.row() {
            return Some(row.to_owned());
        }
        cx.value::<Vec<String>>().and_then(|mut rows| rows.drain(..).next())
    }

    pub(crate) fn start_cut(&mut self, cx: &mut Cx<Act>) {
        let Some(path) = self.selected_row_path(cx) else {
            return;
        };
        let windows = self.windows();
        let Some(drive) = find_owning_drive(&path, &self.drives, windows) else {
            self.notice = Some(Notice::Error(OpError::OutsideDrive));
            return;
        };
        if drive.id != self.active_drive_id {
            self.notice = Some(Notice::Error(OpError::DriveChanged));
            return;
        }
        let is_dir = self
            .entries
            .iter()
            .find(|entry| is_same_path(&entry.path, &path, windows))
            .is_some_and(|entry| entry.is_dir);
        let name = base_name(&path).to_owned();
        self.clipboard = Some(ClipboardItem {
            drive_id: drive.id.clone(),
            path: normalize_path(&path, windows),
            name: name.clone(),
            is_dir,
        });
        self.notice = Some(Notice::Cut(name));
    }

    pub(crate) fn start_open(&mut self, path: String, cx: &mut Cx<Act>) {
        if self.is_locked() {
            self.notice = Some(Notice::Busy);
            return;
        }
        if find_owning_drive(&path, &self.drives, self.windows()).is_none() {
            self.notice = Some(Notice::Error(OpError::OutsideDrive));
            return;
        }
        self.notice = None;
        let shell = cx.service::<ShellIntegrationV1>();
        cx.run(
            async move { shell.open(Caller::default(), ShellOpen { target: path }).await },
            Act::Opened,
        );
    }

    pub(crate) fn start_reveal(&mut self, path: String, cx: &mut Cx<Act>) {
        if self.is_locked() {
            self.notice = Some(Notice::Busy);
            return;
        }
        if find_owning_drive(&path, &self.drives, self.windows()).is_none() {
            self.notice = Some(Notice::Error(OpError::OutsideDrive));
            return;
        }
        self.notice = None;
        let shell = cx.service::<ShellIntegrationV1>();
        cx.run(
            async move { shell.reveal(Caller::default(), Reveal { paths: vec![path] }).await },
            Act::Revealed,
        );
    }

    pub(crate) fn start_send_to_shelf(&mut self, path: String, cx: &mut Cx<Act>) {
        if self.is_locked() {
            self.notice = Some(Notice::Busy);
            return;
        }
        if find_owning_drive(&path, &self.drives, self.windows()).is_none() {
            self.notice = Some(Notice::Error(OpError::OutsideDrive));
            return;
        }
        self.notice = None;
        let name = base_name(&path).to_owned();
        let shelf = cx.service::<FileShelfV1>();
        cx.run(
            async move { shelf.add(Caller::default(), Add { paths: vec![path] }).await },
            move |result| Act::ShelfAdded { name, result },
        );
    }

    pub(crate) fn start_rename(&mut self, path: String, new_name: String, cx: &mut Cx<Act>) {
        if self.is_locked() {
            self.notice = Some(Notice::Busy);
            return;
        }
        let windows = self.windows();
        let Some(drive) = find_owning_drive(&path, &self.drives, windows).cloned() else {
            self.notice = Some(Notice::Error(OpError::OutsideDrive));
            return;
        };
        if drive.id != self.active_drive_id {
            self.notice = Some(Notice::Error(OpError::DriveChanged));
            self.request_scan(cx);
            return;
        }
        self.op_gen = self.op_gen.wrapping_add(1);
        let seq = self.op_gen;
        self.busy = Some(BusyState {
            kind: BusyKind::Other,
            name: base_name(&path).to_owned(),
            cancel: Arc::new(AtomicBool::new(false)),
        });
        self.notice = None;
        let drives = self.drives.clone();
        let system = self.system.clone();
        let fs = cx.service::<FsV1>();
        let process = cx.service::<ProcessV1>();
        let volumes = cx.service::<VolumesV1>();
        cx.run(
            async move {
                if !verify_same_drive(&drive, &system, &*process, &*volumes).await {
                    return Err(OpError::DriveChanged);
                }
                rename_entry(&*fs, &drives, &path, &new_name, windows).await
            },
            move |result| Act::Renamed { seq, result },
        );
    }

    pub(crate) fn start_paste(&mut self, cx: &mut Cx<Act>) {
        if self.is_locked() {
            self.notice = Some(Notice::Busy);
            return;
        }
        let Some(clip) = self.clipboard.clone() else {
            return;
        };
        if self.current_path.is_empty() {
            return;
        }
        let windows = self.windows();
        let Some(src_drive) = find_owning_drive(&clip.path, &self.drives, windows).cloned() else {
            self.notice = Some(Notice::Error(OpError::OutsideDrive));
            return;
        };
        if src_drive.id != clip.drive_id {
            self.clipboard = None;
            self.notice = Some(Notice::Error(OpError::DriveChanged));
            self.request_scan(cx);
            return;
        }
        let Some(dest_drive) = find_owning_drive(&self.current_path, &self.drives, windows).cloned() else {
            self.notice = Some(Notice::Error(OpError::OutsideDrive));
            return;
        };
        if dest_drive.id != self.active_drive_id {
            self.notice = Some(Notice::Error(OpError::DriveChanged));
            self.request_scan(cx);
            return;
        }
        if src_drive.id != dest_drive.id {
            self.notice = Some(Notice::Error(OpError::CrossDriveUnsupported));
            return;
        }
        self.op_gen = self.op_gen.wrapping_add(1);
        let seq = self.op_gen;
        self.busy = Some(BusyState {
            kind: BusyKind::Move,
            name: clip.name.clone(),
            cancel: Arc::new(AtomicBool::new(false)),
        });
        self.notice = None;
        let request = MoveRequest {
            clipboard: clip.clone(),
            dest_dir: self.current_path.clone(),
            drives: self.drives.clone(),
            windows,
        };
        let system = self.system.clone();
        let fs = cx.service::<FsV1>();
        let process = cx.service::<ProcessV1>();
        let volumes = cx.service::<VolumesV1>();
        cx.run(
            async move {
                if !verify_same_drive(&src_drive, &system, &*process, &*volumes).await {
                    return Err(OpError::DriveChanged);
                }
                move_entry(&*fs, &request).await
            },
            move |result| Act::Moved { seq, clip, result },
        );
    }

    pub(crate) fn request_delete(&mut self, path: String, cx: &mut Cx<Act>) {
        if self.is_locked() {
            self.notice = Some(Notice::Busy);
            return;
        }
        let windows = self.windows();
        let Some(drive) = find_owning_drive(&path, &self.drives, windows) else {
            self.notice = Some(Notice::Error(OpError::OutsideDrive));
            return;
        };
        if drive.id != self.active_drive_id {
            self.notice = Some(Notice::Error(OpError::DriveChanged));
            self.request_scan(cx);
            return;
        }
        let full = normalize_path(&path, windows);
        if is_same_path(&full, &drive.root, windows) {
            self.notice = Some(Notice::Error(OpError::CannotModifyRoot));
            return;
        }
        let item = PendingDelete {
            drive_id: drive.id.clone(),
            name: base_name(&full).to_owned(),
            path: full,
        };
        if self.config.confirm_delete {
            self.pending_delete = Some(item);
            self.notice = None;
        } else {
            self.execute_delete(item, cx);
        }
    }

    pub(crate) fn execute_delete(&mut self, target: PendingDelete, cx: &mut Cx<Act>) {
        if self.is_locked() {
            self.notice = Some(Notice::Busy);
            return;
        }
        let windows = self.windows();
        let Some(drive) = find_owning_drive(&target.path, &self.drives, windows).cloned() else {
            self.pending_delete = None;
            self.notice = Some(Notice::Error(OpError::OutsideDrive));
            return;
        };
        if drive.id != target.drive_id {
            self.pending_delete = None;
            self.notice = Some(Notice::Error(OpError::DriveChanged));
            self.request_scan(cx);
            return;
        }
        self.pending_delete = None;
        self.op_gen = self.op_gen.wrapping_add(1);
        let seq = self.op_gen;
        let cancel = Arc::new(AtomicBool::new(false));
        self.busy = Some(BusyState {
            kind: BusyKind::Delete,
            name: target.name.clone(),
            cancel: cancel.clone(),
        });
        self.notice = None;
        let drives = self.drives.clone();
        let system = self.system.clone();
        let path_run = target.path.clone();
        let path_done = target.path;
        let name_done = target.name;
        let fs = cx.service::<FsV1>();
        let timer = cx.service::<TimerV1>();
        let process = cx.service::<ProcessV1>();
        let volumes = cx.service::<VolumesV1>();
        cx.run(
            async move {
                if !verify_same_drive(&drive, &system, &*process, &*volumes).await {
                    return Err(OpError::DriveChanged);
                }
                delete_entry(&*fs, timer, &drives, &path_run, windows, &cancel).await
            },
            move |result| Act::Deleted {
                seq,
                path: path_done,
                name: name_done,
                result,
            },
        );
    }

    pub(crate) fn start_eject(&mut self, drive_id: String, cx: &mut Cx<Act>) {
        if self.is_locked() {
            self.notice = Some(Notice::Busy);
            return;
        }
        let target_id = if drive_id.is_empty() {
            self.active_drive_id.clone()
        } else {
            drive_id
        };
        let Some(drive) = self.drives.iter().find(|d| d.id == target_id).cloned() else {
            return;
        };
        self.ejecting_drive_id = Some(drive.id.clone());
        self.pending_delete = None;
        self.notice = None;
        let system = self.system.clone();
        let process = cx.service::<ProcessV1>();
        let id = drive.id.clone();
        let name = drive.name.clone();
        cx.run(
            async move { eject_external_drive(&drive, &system, &*process).await },
            move |outcome| Act::Ejected { drive_id: id, name, outcome },
        );
    }
}
