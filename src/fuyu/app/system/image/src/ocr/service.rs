use std::{sync::Arc, time::Duration};

use app_system_base::{
    contract::{BoxFuture, Caller, Failure},
    reply::{owner, within_time},
};
use fuyu_system_image::ocr::{Codes, Look, Ocr as Contract, Recognized};

use super::Reader;

const TEXT: Duration = Duration::from_secs(30);
const CODES: Duration = Duration::from_secs(15);

pub struct OcrService(pub Arc<Reader>);

type Answer<'a, T> = BoxFuture<'a, Result<T, Failure>>;

impl Contract for OcrService {
    fn recognize(&self, caller: Caller, request: Look) -> Answer<'_, Recognized> {
        let (reader, who) = (Arc::clone(&self.0), owner(&caller).to_owned());
        within_time(TEXT, move || reader.recognize(&who, request))
    }

    fn read_qr(&self, caller: Caller, request: Look) -> Answer<'_, Codes> {
        let (reader, who) = (Arc::clone(&self.0), owner(&caller).to_owned());
        within_time(CODES, move || reader.read_qr(&who, request))
    }
}
