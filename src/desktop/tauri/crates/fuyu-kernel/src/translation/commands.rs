use std::{future::Future, sync::Arc};

use serde::Deserialize;

use crate::commands::{CommandError, CommandTable};
use crate::runtime::KernelHooks;

use super::{ask, local_models, provider::find_provider, provider_models, translate};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TranslateParams {
    text: String,
    direction: String,
    provider: Option<String>,
    base_url: Option<String>,
    model: Option<String>,
    reasoning_effort: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct EndpointParams {
    provider: Option<String>,
    base_url: Option<String>,
    model: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProviderParams {
    provider: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct EmptyParams {}

fn wait<T>(future: impl Future<Output = T>) -> Result<T, CommandError> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map(|runtime| runtime.block_on(future))
        .map_err(|error| CommandError::failed(format!("could not start the translation runtime: {error}")))
}

pub fn register(table: &mut CommandTable, hooks: Arc<dyn KernelHooks>) -> Result<(), String> {
    let shared = Arc::clone(&hooks);
    table.register_typed("translate_text", move |params: TranslateParams, _| {
        let translated = wait(translate::translate(
            &shared,
            params.text,
            params.direction,
            params.provider,
            params.base_url,
            params.model,
            params.reasoning_effort,
        ))??;
        Ok(translated.text)
    })?;

    let shared = Arc::clone(&hooks);
    table.register_typed("ai_status", move |params: EndpointParams, _| {
        Ok(wait(ask::ai_status(&shared, params.provider, params.base_url, params.model))??)
    })?;

    let shared = Arc::clone(&hooks);
    table.register_typed("has_translation_secret", move |params: ProviderParams, _| {
        let provider = find_provider(params.provider.as_deref())?;
        Ok(shared.has_translation_secret(provider.id)?)
    })?;

    let shared = Arc::clone(&hooks);
    table.register_typed("list_provider_models", move |params: EndpointParams, _| {
        Ok(wait(provider_models::list_provider_models(&shared, params.provider, params.base_url))??)
    })?;

    table.register_typed("detect_local_models", |_: EmptyParams, _| Ok(wait(local_models::detect_local_models())??))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use serde_json::json;

    use crate::commands::CommandTable;
    use crate::runtime::KernelHooks;

    use super::register;

    struct Keyed;

    impl KernelHooks for Keyed {
        fn has_translation_secret(&self, provider_id: &str) -> Result<bool, fuyu_base::user_error::UserError> {
            Ok(provider_id == "deepseek")
        }
    }

    fn table() -> CommandTable {
        let mut table = CommandTable::new();
        register(&mut table, Arc::new(Keyed)).unwrap();
        table
    }

    #[test]
    fn the_translation_commands_are_registered_and_ask_the_hooks_for_secrets() {
        let table = table();
        for name in ["translate_text", "ai_status", "has_translation_secret", "list_provider_models", "detect_local_models"] {
            assert!(table.has(name), "{name}");
        }
        assert_eq!(table.call("has_translation_secret", json!({ "provider": "deepseek" })).unwrap(), json!(true));
        assert_eq!(table.call("has_translation_secret", json!({ "provider": "openai" })).unwrap(), json!(false));
        assert_eq!(table.call("has_translation_secret", json!({ "provider": "baidu" })).unwrap_err().code, "translation.provider");
    }

    #[test]
    fn translating_without_text_is_refused_before_any_request() {
        let error = table().call("translate_text", json!({ "text": "  ", "direction": "auto" })).unwrap_err();
        assert_eq!(error.code, "translation.empty");
    }

    #[test]
    fn readiness_reflects_the_hook_secret_without_reaching_the_engine() {
        let table = table();
        assert_eq!(table.call("ai_status", json!({ "provider": "deepseek" })).unwrap()["ready"], json!(true));
        assert_eq!(table.call("ai_status", json!({ "provider": "openai", "model": "m" })).unwrap()["ready"], json!(false));
    }
}
