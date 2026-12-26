use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use fuyu_api::{BoxFuture, Caller, Failure};
use fuyu_system_base::blob::FakeBlob;

use super::{Format, IconOf, Image, Info, Made, Output, Probe, Run, Thumbnail};
use crate::{Bytes, Error, Source};

const PICTURE: &[u8] = b"\x89PNG\r\n\x1a\n";

#[derive(Default)]
struct State {
    info: Option<Info>,
    failure: Option<Error>,
    runs: Vec<Run>,
    thumbnails: Vec<Thumbnail>,
    icons: Vec<IconOf>,
    blobs: u64,
}

/// An image service for plugin tests. It draws nothing: it remembers what was asked and answers
/// with the size set by [`FakeImage::set_info`], 100 by 100 without it.
#[derive(Default)]
pub struct FakeImage {
    store: Option<Arc<FakeBlob>>,
    state: Mutex<State>,
}

impl FakeImage {
    /// Put the blobs it makes into `store`, so the plugin can read and release them.
    pub fn keeping(store: Arc<FakeBlob>) -> Self {
        Self {
            store: Some(store),
            state: Mutex::default(),
        }
    }

    /// What every picture is from here on.
    pub fn set_info(&self, info: Info) {
        self.lock().info = Some(info);
    }

    /// Every call fails with this from here on; `None` lets them work again.
    pub fn set_failure(&self, failure: Option<Error>) {
        self.lock().failure = failure;
    }

    /// Every `run` asked for so far, oldest first.
    pub fn runs(&self) -> Vec<Run> {
        self.lock().runs.clone()
    }

    /// Every thumbnail asked for so far.
    pub fn thumbnails(&self) -> Vec<Thumbnail> {
        self.lock().thumbnails.clone()
    }

    /// Every icon asked for so far.
    pub fn icons(&self) -> Vec<IconOf> {
        self.lock().icons.clone()
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn info_now(&self) -> Result<Info, Failure> {
        let state = self.lock();
        match &state.failure {
            Some(failure) => Err(failure.clone().into()),
            None => Ok(state.info.unwrap_or(Info {
                width: 100,
                height: 100,
                format: Format::Png,
                size: PICTURE.len() as u64,
            })),
        }
    }

    fn made(&self, caller: &Caller, format: Format, output: &Output) -> Result<Made, Failure> {
        let info = self.info_now()?;
        let mut made = Made {
            width: info.width,
            height: info.height,
            format,
            size: PICTURE.len() as u64,
            ..Made::default()
        };
        match output {
            Output::Blob => {
                made.blob = Some(match &self.store {
                    Some(store) => store.put(caller.plugin().unwrap_or(""), PICTURE.to_vec()),
                    None => {
                        let mut state = self.lock();
                        state.blobs += 1;
                        state.blobs
                    }
                });
            }
            Output::File(path) => made.path = Some(path.clone()),
            Output::Inline => made.bytes = Some(Bytes(PICTURE.to_vec())),
        }
        Ok(made)
    }
}

fn done<'a, T: Send + 'a>(result: Result<T, Failure>) -> BoxFuture<'a, Result<T, Failure>> {
    Box::pin(async move { result })
}

impl Image for FakeImage {
    fn info(&self, _caller: Caller, request: Probe) -> BoxFuture<'_, Result<Info, Failure>> {
        let info = self.info_now().map(|mut info| {
            if let Source::Bytes(bytes) = &request.source {
                info.size = bytes.0.len() as u64;
            }
            info
        });
        done(info)
    }

    fn run(&self, caller: Caller, request: Run) -> BoxFuture<'_, Result<Made, Failure>> {
        let format = request.format.unwrap_or_default();
        let made = self.made(&caller, format, &request.output);
        self.lock().runs.push(request);
        done(made)
    }

    fn thumbnail(
        &self,
        caller: Caller,
        request: Thumbnail,
    ) -> BoxFuture<'_, Result<Made, Failure>> {
        let made = self.made(&caller, Format::Png, &request.output);
        self.lock().thumbnails.push(request);
        done(made)
    }

    fn icon_of(&self, caller: Caller, request: IconOf) -> BoxFuture<'_, Result<Made, Failure>> {
        let made = self.made(&caller, Format::Png, &request.output);
        self.lock().icons.push(request);
        done(made)
    }
}
