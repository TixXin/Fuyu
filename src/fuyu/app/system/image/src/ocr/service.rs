use std::{sync::Arc, time::Duration};

use app_system_base::{
    contract::{BoxFuture, Caller, Failure},
    reply::{owner, reply, within_time},
    subscription::Subscription,
};
use fuyu_system_image::ocr::{Codes, Languages, Look, Ocr as Contract, Recognized};

use super::{Reader, TEXT};

const CODES: Duration = Duration::from_secs(15);

pub struct OcrService(pub Arc<Reader>);

type Answer<'a, T> = BoxFuture<'a, Result<T, Failure>>;

impl Contract for OcrService {
    fn recognize(&self, caller: Caller, request: Look) -> Answer<'_, Recognized> {
        let reader = Arc::clone(&self.0);
        let job = match reader.reserve(owner(&caller)) {
            Ok(job) => job,
            Err(error) => return reply(Err(error)),
        };
        let running = Arc::downgrade(&job);
        let cancel_reader = Arc::clone(&reader);
        let cancel = Subscription::new(move || {
            if let Some(job) = running.upgrade() {
                cancel_reader.cancel_job(&job);
            }
        });
        let answer = within_time(TEXT, move || reader.run(&job, request));
        Box::pin(async move {
            let _cancel = cancel;
            answer.await
        })
    }

    fn read_qr(&self, caller: Caller, request: Look) -> Answer<'_, Codes> {
        let (reader, who) = (Arc::clone(&self.0), owner(&caller).to_owned());
        self.0.qr_calls.run(owner(&caller), CODES, move |call| {
            reader.read_qr_for(&who, request, &call)
        })
    }

    fn languages(&self, _: Caller, _: ()) -> Answer<'_, Languages> {
        let reader = Arc::clone(&self.0);
        within_time(CODES, move || reader.languages())
    }

    fn open_language_settings(&self, _: Caller, _: ()) -> Answer<'_, ()> {
        let reader = Arc::clone(&self.0);
        within_time(CODES, move || reader.open_language_settings())
    }
}
