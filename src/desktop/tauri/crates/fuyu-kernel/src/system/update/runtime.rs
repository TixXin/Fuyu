use serde::Serialize;

use fuyu_base::user_error::UserError;

use super::{policy::is_newer, staged::StagedPackage};

pub const STATE_EVENT: &str = "updater-state-changed";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Stage {
    Idle,
    Checking,
    Latest,
    Available,
    Downloading,
    Ready,
    Installing,
    Done,
    Error,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ErrorKind {
    Check,
    Install,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum OperationKind {
    Upgrade,
    Rollback,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateSnapshot {
    pub revision: u64,
    pub stage: Stage,
    pub operation: OperationKind,
    pub next_version: String,
    pub notes: String,
    pub downloaded: usize,
    pub total: u64,
    pub detail: String,
    pub last_checked_at: Option<i64>,
    pub last_attempt_at: Option<i64>,
    pub channel: Option<String>,
    pub started_at: i64,
    pub launched_at_startup: bool,
    pub check_failures: u32,
    pub download_source: Option<String>,
    pub error_kind: Option<ErrorKind>,
}

pub struct Runtime<T> {
    pub snapshot: UpdateSnapshot,
    pub pending: Option<T>,
    pub pending_channel: Option<String>,
    pub ready: Option<StagedPackage>,
    checking_channel: Option<String>,
}

impl<T> Default for Runtime<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> Runtime<T> {
    pub fn new() -> Self {
        Self {
            snapshot: UpdateSnapshot {
                revision: 0,
                stage: Stage::Idle,
                operation: OperationKind::Upgrade,
                next_version: String::new(),
                notes: String::new(),
                downloaded: 0,
                total: 0,
                detail: String::new(),
                last_checked_at: None,
                last_attempt_at: None,
                channel: None,
                started_at: now(),
                launched_at_startup: crate::system::startup_command::launched_at_startup(),
                check_failures: 0,
                download_source: None,
                error_kind: None,
            },
            pending: None,
            pending_channel: None,
            ready: None,
            checking_channel: None,
        }
    }

    fn ensure_idle(&self) -> Result<(), UserError> {
        match self.snapshot.stage {
            Stage::Checking | Stage::Downloading | Stage::Installing => {
                Err(UserError::new("updater.busy", "An update operation is already in progress"))
            }
            Stage::Done => Err("The update has already been installed".into()),
            _ => Ok(()),
        }
    }

    pub fn begin_check(&mut self, channel: &str) -> Result<(), UserError> {
        self.ensure_idle()?;
        if self.snapshot.operation == OperationKind::Rollback {
            self.pending = None;
            self.pending_channel = None;
            self.ready = None;
            self.snapshot.next_version.clear();
            self.snapshot.notes.clear();
            self.snapshot.download_source = None;
        }
        self.snapshot.operation = OperationKind::Upgrade;
        self.snapshot.stage = Stage::Checking;
        self.checking_channel = Some(channel.to_owned());
        self.snapshot.last_attempt_at = Some(now());
        self.snapshot.detail.clear();
        self.snapshot.error_kind = None;
        Ok(())
    }

    pub fn complete_check(&mut self, found: Option<(T, String, String)>, complete: bool) {
        self.snapshot.channel = self.checking_channel.take();
        let keeps_ready = !complete
            && self.ready.is_some()
            && self.pending_channel == self.snapshot.channel
            && found.as_ref().is_none_or(|(_, version, _)| is_newer(version, &self.snapshot.next_version));
        self.snapshot.last_checked_at = Some(now());
        self.snapshot.check_failures = 0;
        self.snapshot.downloaded = 0;
        self.snapshot.total = 0;
        if keeps_ready {
            self.snapshot.stage = Stage::Ready;
        } else if let Some((update, version, notes)) = found {
            let same = self.ready.is_some()
                && version == self.snapshot.next_version
                && self.pending_channel == self.snapshot.channel;
            self.pending = Some(update);
            if !same {
                self.ready = None;
                self.snapshot.download_source = None;
            }
            self.pending_channel.clone_from(&self.snapshot.channel);
            self.snapshot.next_version = version;
            self.snapshot.notes = notes;
            self.snapshot.stage = if self.ready.is_some() { Stage::Ready } else { Stage::Available };
        } else {
            self.pending = None;
            self.pending_channel = None;
            self.ready = None;
            self.snapshot.download_source = None;
            self.snapshot.next_version.clear();
            self.snapshot.notes.clear();
            self.snapshot.stage = Stage::Latest;
        }
    }

    pub fn fail(&mut self, error: &str, check: bool) {
        self.snapshot.stage = Stage::Error;
        self.snapshot.detail = error.chars().take(240).collect();
        self.snapshot.error_kind = Some(if check { ErrorKind::Check } else { ErrorKind::Install });
        if check {
            self.checking_channel = None;
            self.snapshot.check_failures = self.snapshot.check_failures.saturating_add(1);
        }
    }

    pub fn offered(&self) -> Option<(&str, &str)> {
        matches!(self.snapshot.stage, Stage::Available | Stage::Ready)
            .then_some((self.snapshot.next_version.as_str(), self.snapshot.notes.as_str()))
    }

    fn check_target(&self, version: Option<&str>, channel: Option<&str>) -> Result<(), UserError> {
        if version.is_some_and(|v| v != self.snapshot.next_version)
            || channel.is_some_and(|c| Some(c) != self.pending_channel.as_deref())
        {
            return Err(UserError::new(
                "updater.targetChanged",
                "The update target changed. Check the version and try again",
            ));
        }
        Ok(())
    }

    pub fn begin_download(&mut self, version: &str, channel: &str) -> Result<T, UserError> {
        self.ensure_idle()?;
        if self.snapshot.operation != OperationKind::Upgrade {
            return Err(UserError::new(
                "updater.targetChanged",
                "The update target changed. Check the version and try again",
            ));
        }
        self.check_target(Some(version), Some(channel))?;
        if self.ready.is_some() {
            return Err(UserError::new("updater.busy", "The update is already downloaded"));
        }
        let update = self.pending.take().ok_or("No update to download")?;
        self.snapshot.stage = Stage::Downloading;
        self.snapshot.downloaded = 0;
        self.snapshot.total = 0;
        self.snapshot.detail.clear();
        self.snapshot.error_kind = None;
        Ok(update)
    }

    pub fn finish_download(&mut self, update: T, staged: StagedPackage) {
        self.pending = Some(update);
        self.ready = Some(staged);
        self.snapshot.stage = Stage::Ready;
    }

    pub fn download_failed(&mut self, update: T, error: &str) {
        self.pending = Some(update);
        self.snapshot.stage = Stage::Available;
        self.snapshot.detail = error.chars().take(240).collect();
    }

    pub fn begin_install(
        &mut self,
        version: Option<&str>,
        channel: Option<&str>,
    ) -> Result<(T, Option<StagedPackage>), UserError> {
        self.ensure_idle()?;
        if self.snapshot.operation != OperationKind::Upgrade {
            return Err(UserError::new(
                "updater.targetChanged",
                "The update target changed. Check the version and try again",
            ));
        }
        self.check_target(version, channel)?;
        let update = self.pending.take().ok_or("No update to install")?;
        let staged = self.ready.take();
        self.snapshot.stage = if staged.is_some() { Stage::Installing } else { Stage::Downloading };
        self.snapshot.channel.clone_from(&self.pending_channel);
        if staged.is_none() {
            self.snapshot.downloaded = 0;
            self.snapshot.total = 0;
        }
        self.snapshot.detail.clear();
        self.snapshot.error_kind = None;
        Ok((update, staged))
    }

    pub fn begin_rollback_prepare(&mut self, target_version: &str) -> Result<(), UserError> {
        self.ensure_idle()?;
        self.pending = None;
        self.pending_channel = None;
        self.ready = None;
        self.snapshot.operation = OperationKind::Rollback;
        self.snapshot.stage = Stage::Downloading;
        self.snapshot.next_version = target_version.to_owned();
        self.snapshot.notes.clear();
        self.snapshot.downloaded = 0;
        self.snapshot.total = 0;
        self.snapshot.download_source = None;
        self.snapshot.detail.clear();
        self.snapshot.error_kind = None;
        Ok(())
    }

    pub fn finish_rollback_prepare(&mut self, update: T, staged: StagedPackage) {
        self.pending = Some(update);
        self.pending_channel = None;
        self.ready = Some(staged);
        self.snapshot.operation = OperationKind::Rollback;
        self.snapshot.stage = Stage::Ready;
    }

    pub fn begin_rollback_install(&mut self, expected_version: &str) -> Result<(T, StagedPackage), UserError> {
        self.ensure_idle()?;
        if self.snapshot.operation != OperationKind::Rollback || expected_version != self.snapshot.next_version {
            return Err(UserError::new(
                "updater.targetChanged",
                "The update target changed. Check the version and try again",
            ));
        }
        let update = self.pending.take().ok_or("No rollback package is ready to install")?;
        let staged = self.ready.take().ok_or("No rollback package is ready to install")?;
        self.snapshot.stage = Stage::Installing;
        self.snapshot.detail.clear();
        self.snapshot.error_kind = None;
        Ok((update, staged))
    }
}

fn now() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

#[cfg(test)]
#[path = "runtime_tests.rs"]
mod tests;
