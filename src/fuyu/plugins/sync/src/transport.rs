use crate::order::sort_stably;
use std::sync::Arc;

use fuyu_plugin::{Failure, api::Caller};
use fuyu_system_data::fs::{At, Kind, Remove, Stat, State as FsState};

use crate::{
    config::ErrorInfo,
    services::{Fs, Pace},
    store::{LoadProblem, read_bytes_chunked, write_bytes_atomic},
    webdav::WebdavTransport,
};
pub use crate::webdav_proto::{
    DavEntry, EtagToken, ParsedUrl, RateBudget, WINDOW_DURATION_MS, WINDOW_REQUEST_LIMIT,
    clean_webdav_url, decoded_segments, extract_href_path, is_local_or_private_host,
    normalize_webdav_url, parse_http_url, parse_multistatus, percent_decode_str,
    percent_encode_segment,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransportError {
    Unavailable(ErrorInfo),
    Failed(ErrorInfo),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    pub name: String,
    pub is_dir: bool,
}

pub fn is_safe_path(path: &str) -> bool {
    !path.is_empty()
        && !path.starts_with('/')
        && !path.contains('\\')
        && path
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..")
}

pub fn is_ignored_name(name: &str) -> bool {
    let lower = name.to_lowercase();
    lower.starts_with('.')
        || lower.starts_with("~$")
        || [
            ".tmp",
            ".partial",
            ".crdownload",
            ".icloud",
            ".part",
            ".download",
        ]
        .iter()
        .any(|suffix| lower.ends_with(suffix))
        || ["conflict", "冲突", "衝突"]
            .iter()
            .any(|word| lower.contains(word))
        || has_copy_number(&lower)
}

fn has_copy_number(name: &str) -> bool {
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    let Some(open) = stem.rfind(" (") else {
        return false;
    };
    let inner = &stem[open + 2..];
    inner
        .strip_suffix(')')
        .is_some_and(|digits| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
}

fn placeholder_of(name: &str) -> Option<&str> {
    name.strip_prefix('.')?.strip_suffix(".icloud")
}

fn icloud_placeholder_path(full_path: &str) -> Option<String> {
    let (parent, name) = full_path.rsplit_once('/')?;
    Some(format!("{parent}/.{name}.icloud"))
}

pub struct FolderTransport {
    fs: Arc<dyn Fs>,
    root: String,
}

impl FolderTransport {
    pub fn new(fs: Arc<dyn Fs>, root: &str) -> Self {
        let clean = root.trim().replace('\\', "/");
        let clean = clean.trim_end_matches('/').to_owned();
        Self { fs, root: clean }
    }

    pub fn root(&self) -> &str {
        &self.root
    }

    fn resolve(&self, rel: &str) -> Result<String, TransportError> {
        if !is_safe_path(rel) {
            return Err(TransportError::Failed(ErrorInfo::IoFailed {
                why: format!("invalid sync path: {rel}"),
            }));
        }
        Ok(format!("{}/{rel}", self.root))
    }

    pub async fn check(&self) -> Result<(), TransportError> {
        let statuses = self
            .fs
            .stat(
                Caller::default(),
                Stat {
                    paths: vec![self.root.clone()],
                },
            )
            .await
            .map_err(|_| {
                TransportError::Unavailable(ErrorInfo::FolderMissing {
                    path: self.root.clone(),
                })
            })?;
        match statuses.first() {
            Some(st) if st.state == FsState::Present && st.kind == Some(Kind::Dir) => Ok(()),
            _ => Err(TransportError::Unavailable(ErrorInfo::FolderMissing {
                path: self.root.clone(),
            })),
        }
    }

    pub async fn list(&self, dir: &str) -> Result<Vec<Listed>, TransportError> {
        let full = self.resolve(dir)?;
        let listing = match self
            .fs
            .list(Caller::default(), At { path: full.clone() })
            .await
        {
            Ok(listing) => listing,
            Err(failure) if failure.code == Failure::NOT_FOUND => {
                self.check().await?;
                return Ok(Vec::new());
            }
            Err(failure) => {
                self.check().await?;
                return Err(TransportError::Failed(ErrorInfo::IoFailed {
                    why: failure.message,
                }));
            }
        };
        let mut out: Vec<Listed> = listing
            .entries
            .into_iter()
            .filter_map(|entry| {
                let raw_name = entry.name;
                let mapped = placeholder_of(&raw_name)
                    .map(str::to_owned)
                    .unwrap_or(raw_name);
                let is_dir = entry.kind == Kind::Dir;
                (!is_ignored_name(&mapped)).then_some(Listed {
                    name: mapped,
                    is_dir,
                })
            })
            .collect();
        sort_stably(&mut out, |a, b| a.name.cmp(&b.name));
        out.dedup_by(|a, b| a.name == b.name);
        Ok(out)
    }

    pub async fn read(
        &self,
        path: &str,
        pace: &mut Pace,
    ) -> Result<Option<Vec<u8>>, TransportError> {
        let full = self.resolve(path)?;
        match read_bytes_chunked(&*self.fs, &full, Some(pace)).await {
            Ok(Some(bytes)) => Ok(Some(bytes)),
            Ok(None) => {
                self.check().await?;
                if let Some(holder) = icloud_placeholder_path(&full)
                    && let Ok(st) = self
                        .fs
                        .stat(Caller::default(), Stat { paths: vec![holder] })
                        .await
                    && st.first().is_some_and(|s| s.state == FsState::Present)
                {
                    return Err(TransportError::Failed(ErrorInfo::IoFailed {
                        why: format!("{path} is still an iCloud placeholder"),
                    }));
                }
                Ok(None)
            }
            Err(LoadProblem::TooLarge(_)) => Err(TransportError::Failed(ErrorInfo::FileTooLarge {
                path: path.to_owned(),
            })),
            Err(LoadProblem::Unreadable(why)) | Err(LoadProblem::Damaged(why)) => {
                self.check().await?;
                Err(TransportError::Failed(ErrorInfo::IoFailed { why }))
            }
        }
    }

    pub async fn write(
        &self,
        path: &str,
        bytes: &[u8],
        pace: &mut Pace,
    ) -> Result<(), TransportError> {
        self.check().await?;
        let full = self.resolve(path)?;
        write_bytes_atomic(&*self.fs, &full, bytes, Some(pace))
            .await
            .map_err(|e| TransportError::Failed(ErrorInfo::IoFailed { why: e.message }))
    }

    pub async fn delete(&self, path: &str) -> Result<(), TransportError> {
        let full = self.resolve(path)?;
        if let Some(holder) = icloud_placeholder_path(&full) {
            let _ = self
                .fs
                .remove(
                    Caller::default(),
                    Remove {
                        path: holder,
                        recursive: false,
                        permanent: true,
                    },
                )
                .await;
        }
        match self
            .fs
            .remove(
                Caller::default(),
                Remove {
                    path: full,
                    recursive: false,
                    permanent: true,
                },
            )
            .await
        {
            Ok(()) => Ok(()),
            Err(failure) if failure.code == Failure::NOT_FOUND => Ok(()),
            Err(failure) => Err(TransportError::Failed(ErrorInfo::IoFailed {
                why: failure.message,
            })),
        }
    }
}

pub enum RemoteBackend {
    Folder(FolderTransport),
    Webdav(Box<WebdavTransport>),
}

impl RemoteBackend {
    pub async fn check(&mut self, pace: &mut Pace) -> Result<(), TransportError> {
        match self {
            Self::Folder(folder) => folder.check().await,
            Self::Webdav(dav) => dav.check(pace).await,
        }
    }

    pub async fn list(
        &mut self,
        dir: &str,
        pace: &mut Pace,
    ) -> Result<Vec<Listed>, TransportError> {
        match self {
            Self::Folder(folder) => folder.list(dir).await,
            Self::Webdav(dav) => dav.list(dir, pace).await,
        }
    }

    pub async fn read(
        &mut self,
        path: &str,
        pace: &mut Pace,
    ) -> Result<Option<Vec<u8>>, TransportError> {
        match self {
            Self::Folder(folder) => folder.read(path, pace).await,
            Self::Webdav(dav) => dav.read(path, pace).await,
        }
    }

    pub async fn write(
        &mut self,
        path: &str,
        bytes: &[u8],
        pace: &mut Pace,
    ) -> Result<(), TransportError> {
        match self {
            Self::Folder(folder) => folder.write(path, bytes, pace).await,
            Self::Webdav(dav) => dav.write(path, bytes, pace).await,
        }
    }

    pub async fn delete(&mut self, path: &str, pace: &mut Pace) -> Result<(), TransportError> {
        match self {
            Self::Folder(folder) => folder.delete(path).await,
            Self::Webdav(dav) => dav.delete(path, pace).await,
        }
    }

    pub fn take_budget(&self) -> Option<RateBudget> {
        match self {
            Self::Folder(_) => None,
            Self::Webdav(dav) => Some(dav.budget.clone()),
        }
    }
}
