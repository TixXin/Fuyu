use std::sync::Arc;

use fuyu_plugin::Failure;
use fuyu_plugin::api::Caller;
use fuyu_system_base::blob::{Blob, Read as ReadBlob, with_owned};
use fuyu_system_desktop::apps::Apps;
use fuyu_system_image::ocr::{Look, Ocr};
use fuyu_system_image::{Bytes, Code, Source};
use fuyu_system_input::clipboard::{Clipboard, Data, Kind, Read};

use crate::places::may_use_the_clipboard;
use crate::secrets::looks_like_secret;

const MAX_BYTES: u64 = 256 * 1024;

#[derive(Clone)]
pub struct Reader {
    pub clipboard: Arc<dyn Clipboard>,
    pub blob: Arc<dyn Blob>,
    pub ocr: Arc<dyn Ocr>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Found {
    Text(String),
    Nothing,
    NoLanguage,
    Failed(String),
}

impl Found {
    fn of(result: Result<String, Failure>) -> Self {
        match result {
            Ok(text) if text.trim().is_empty() => Self::Nothing,
            Ok(text) => Self::Text(text),
            Err(failure) if failure.is(Code::Unsupported.as_str()) => Self::NoLanguage,
            Err(failure) => Self::Failed(failure.code),
        }
    }
}

fn held(data: &Option<Data>) -> Option<u64> {
    match data {
        Some(Data::Blob(id)) => Some(*id),
        _ => None,
    }
}

impl Reader {
    async fn words(&self, data: Data) -> Result<String, Failure> {
        match data {
            Data::Inline(text) => Ok(text),
            Data::Path(_) => Ok(String::new()),
            Data::Blob(id) => {
                let read = self.blob.read(Caller::default(), ReadBlob::new(id).with_offset(0).with_length(Some(MAX_BYTES))).await;
                let bytes = read?.0;
                let text = String::from_utf8_lossy(&bytes);
                Ok(text.trim_end_matches(char::REPLACEMENT_CHARACTER).to_owned())
            }
        }
    }

    async fn look(&self, source: Source) -> Result<String, Failure> {
        self.ocr.recognize(Caller::default(), Look::new(source).with_region(None)).await.map(|seen| seen.text)
    }

    pub async fn picture(&self, blob: u64) -> Found {
        Found::of(with_owned(&*self.blob, [blob], self.look(Source::Blob(blob))).await)
    }

    async fn any(&self, include_private: bool) -> Result<String, Failure> {
        let read = Read::new().with_kinds(vec![Kind::Text, Kind::Image]).with_include_private(include_private).with_seq(None);
        let current = self.clipboard.read(Caller::default(), read).await?;
        let (text, image) = (current.content.text, current.content.image);
        let ids = [held(&text), held(&image)].into_iter().flatten();
        with_owned(&*self.blob, ids, async move {
            if current.private && !include_private {
                return Ok(String::new());
            }
            let text = match text {
                Some(data) => self.words(data).await?,
                None => String::new(),
            };
            if !text.trim().is_empty() {
                return Ok(text);
            }
            let source = match image {
                None => return Ok(String::new()),
                Some(Data::Blob(id)) => Source::Blob(id),
                Some(Data::Path(path)) => Source::Path(path),
                Some(Data::Inline(text)) => Source::Bytes(Bytes::from_base64(&text)?),
            };
            self.look(source).await
        }).await
    }

    pub async fn copied(&self, include_private: bool) -> Found {
        Found::of(self.any(include_private).await)
    }

    pub async fn instead_of_a_selection(&self, apps: &dyn Apps) -> Found {
        let front = apps.front(Caller::default(), ()).await.ok().flatten();
        if !may_use_the_clipboard(front.as_ref()) {
            return Found::Nothing;
        }
        let read = Read::new().with_kinds(vec![Kind::Text]);
        let text = match self.clipboard.read(Caller::default(), read).await {
            Ok(current) => {
                let ids = held(&current.content.text);
                with_owned(&*self.blob, ids, async move {
                    match current.content.text {
                        Some(data) if !current.private => self.words(data).await,
                        _ => Ok(String::new()),
                    }
                }).await
            }
            Err(failure) => Err(failure),
        };
        match Found::of(text) {
            Found::Text(text) if !looks_like_secret(&text) => Found::Text(text),
            _ => Found::Nothing,
        }
    }
}
