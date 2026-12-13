use std::{collections::BTreeMap, fmt, sync::Arc};

use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::{Map, Value};

use fuyu_base::user_error::UserError;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CommandContext {
    pub caller: Option<String>,
}

impl CommandContext {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_caller(caller: impl Into<String>) -> Self {
        Self {
            caller: Some(caller.into()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandError {
    pub code: String,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<u16>,
}

impl CommandError {
    pub fn new(code: impl Into<String>, message: impl Into<String>, status: Option<u16>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
            status,
        }
    }

    pub fn bad_params(message: impl Into<String>) -> Self {
        Self::new("bad-params", message, Some(400))
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new("not-found", message, Some(404))
    }

    pub fn unavailable(message: impl Into<String>) -> Self {
        Self::new("unavailable", message, Some(503))
    }

    pub fn failed(message: impl Into<String>) -> Self {
        Self::new("failed", message, Some(500))
    }

    pub fn status_code(status: u16) -> &'static str {
        match status {
            400 => "bad-params",
            404 => "not-found",
            503 => "inactive",
            _ => "failed",
        }
    }

    pub fn from_status(status: u16, message: impl Into<String>) -> Self {
        Self::new(Self::status_code(status), message, Some(status))
    }
}

impl fmt::Display for CommandError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for CommandError {}

impl From<UserError> for CommandError {
    fn from(error: UserError) -> Self {
        Self::new(error.code().to_owned(), error.to_string(), None)
    }
}

pub type CommandHandler = Arc<dyn Fn(Value, &CommandContext) -> Result<Value, CommandError> + Send + Sync>;

#[derive(Clone, Default)]
pub struct CommandTable {
    handlers: BTreeMap<String, CommandHandler>,
}

impl CommandTable {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(
        &mut self,
        name: impl Into<String>,
        handler: impl Fn(Value, &CommandContext) -> Result<Value, CommandError> + Send + Sync + 'static,
    ) -> Result<&mut Self, String> {
        let name = name.into();
        if self.handlers.contains_key(&name) {
            return Err(format!("the kernel command {name} is registered twice"));
        }
        self.handlers.insert(name, Arc::new(handler));
        Ok(self)
    }

    pub fn register_typed<Req, Res, F>(&mut self, name: impl Into<String>, handler: F) -> Result<&mut Self, String>
    where
        Req: DeserializeOwned,
        Res: Serialize,
        F: Fn(Req, &CommandContext) -> Result<Res, CommandError> + Send + Sync + 'static,
    {
        let name = name.into();
        let label = name.clone();
        self.register(name, move |params, ctx| {
            let normalized = if params.is_null() {
                Value::Object(Map::new())
            } else {
                params
            };
            let request: Req = serde_json::from_value(normalized)
                .map_err(|error| CommandError::bad_params(format!("{label}: {error}")))?;
            let response = handler(request, ctx)?;
            serde_json::to_value(response)
                .map_err(|error| CommandError::failed(format!("{label}: failed to encode response: {error}")))
        })
    }

    pub fn has(&self, name: &str) -> bool {
        self.handlers.contains_key(name)
    }

    pub fn names(&self) -> Vec<&str> {
        self.handlers.keys().map(String::as_str).collect()
    }

    pub fn call(&self, name: &str, params: Value) -> Result<Value, CommandError> {
        self.call_with(name, params, &CommandContext::default())
    }

    pub fn call_with(&self, name: &str, params: Value, ctx: &CommandContext) -> Result<Value, CommandError> {
        let Some(handler) = self.handlers.get(name) else {
            return Err(CommandError::not_found(format!("Unknown command {name}.")));
        };
        handler(params, ctx)
    }
}

#[cfg(test)]
mod tests {
    use serde::{Deserialize, Serialize};
    use serde_json::json;

    use super::{CommandContext, CommandError, CommandTable};

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct EchoReq {
        #[serde(default)]
        text: String,
    }

    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct EchoRes {
        text: String,
        caller: Option<String>,
    }

    #[test]
    fn command_table_dispatches_typed_commands_and_rejects_duplicates() {
        let mut table = CommandTable::new();
        table
            .register_typed("demo.echo", |req: EchoReq, ctx| {
                Ok(EchoRes {
                    text: req.text,
                    caller: ctx.caller.clone(),
                })
            })
            .unwrap();
        assert!(table.register("demo.echo", |_, _| Ok(json!(null))).is_err());

        let out = table
            .call_with("demo.echo", json!({ "text": "hi" }), &CommandContext::with_caller("main"))
            .unwrap();
        assert_eq!(out, json!({ "text": "hi", "caller": "main" }));

        let empty = table.call("demo.echo", serde_json::Value::Null).unwrap();
        assert_eq!(empty, json!({ "text": "", "caller": null }));

        let missing = table.call("demo.missing", json!({})).unwrap_err();
        assert_eq!(missing.code, "not-found");
        assert_eq!(missing.status, Some(404));

        let bad = table.call("demo.echo", json!({ "text": 42 })).unwrap_err();
        assert_eq!(bad.code, "bad-params");
        assert_eq!(bad.status, Some(400));
        assert_eq!(CommandError::from_status(503, "down").code, "inactive");
    }
}
