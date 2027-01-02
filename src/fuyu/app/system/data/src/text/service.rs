use app_system_base::reply::in_background;
use fuyu_system_base::{BoxFuture, Caller, Failure};
use fuyu_system_data::text::{Article, HtmlRequest, Spelling, Text as Contract, Texts};
use serde_json::Value;

use super::{read_toml, simplify_all, spell_all, to_traditional_all};

pub struct TextService;

impl Contract for TextService {
    fn pinyin(
        &self,
        _caller: Caller,
        request: Texts,
    ) -> BoxFuture<'_, Result<Vec<Spelling>, Failure>> {
        in_background(move || spell_all(&request.texts))
    }

    fn simplify(
        &self,
        _caller: Caller,
        request: Texts,
    ) -> BoxFuture<'_, Result<Vec<String>, Failure>> {
        in_background(move || simplify_all(&request.texts))
    }

    fn to_traditional(
        &self,
        _caller: Caller,
        request: Texts,
    ) -> BoxFuture<'_, Result<Vec<String>, Failure>> {
        in_background(move || to_traditional_all(&request.texts))
    }

    fn toml(&self, _caller: Caller, document: String) -> BoxFuture<'_, Result<Option<Value>, Failure>> {
        in_background(move || Ok(read_toml(&document)))
    }

    fn html(&self, _caller: Caller, request: HtmlRequest) -> BoxFuture<'_, Result<Article, Failure>> {
        in_background(move || super::html::extract(request))
    }
}
