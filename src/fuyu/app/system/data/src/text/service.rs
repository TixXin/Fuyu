use app_system_base::reply::in_background;
use fuyu_system_base::{BoxFuture, Caller, Failure};
use fuyu_system_data::text::{Spelling, Text as Contract, Texts};

use super::spell_all;

pub struct TextService;

impl Contract for TextService {
    fn pinyin(
        &self,
        _caller: Caller,
        request: Texts,
    ) -> BoxFuture<'_, Result<Vec<Spelling>, Failure>> {
        in_background(move || spell_all(&request.texts))
    }
}
