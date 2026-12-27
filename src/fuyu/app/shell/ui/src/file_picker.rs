use std::path::{Path, PathBuf};

use futures::future::BoxFuture;
use gpui::{App, PathPromptOptions};

#[derive(Debug, PartialEq, Eq)]
pub enum FilePicker {
    Files { multiple: bool },
    Folder,
    Save { name: String },
}

#[derive(Debug, PartialEq, Eq)]
pub enum PickError {
    Disconnected,
    Failed,
}

pub type Selection = Result<Option<Vec<PathBuf>>, PickError>;

impl FilePicker {
    pub fn prompt(self, cx: &App) -> BoxFuture<'static, Selection> {
        match self {
            Self::Save { name } => {
                let answer = cx.prompt_for_new_path(Path::new(""), Some(&name));
                Box::pin(async move {
                    let path = answer.await.map_err(|_| PickError::Disconnected)?
                        .map_err(|_| PickError::Failed)?;
                    Ok(path.map(|path| vec![path]))
                })
            }
            Self::Files { .. } | Self::Folder => {
                let answer = cx.prompt_for_paths(PathPromptOptions {
                    files: matches!(self, Self::Files { .. }),
                    directories: self == Self::Folder,
                    multiple: matches!(self, Self::Files { multiple: true }),
                    prompt: None,
                });
                Box::pin(async move {
                    answer.await.map_err(|_| PickError::Disconnected)?
                        .map_err(|_| PickError::Failed)
                })
            }
        }
    }
}
