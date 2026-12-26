use std::collections::BTreeMap;
use std::sync::Arc;

use fuyu_contracts_agents::approvals::code::{CHANGED, NOT_USER, SETTLED, UNKNOWN, UNSUPPORTED};
use fuyu_contracts_agents::approvals::{Decide, Grant, Kind, Verdict};
use fuyu_plugin::api::{Caller, Failure};
use fuyu_system_relay::code::{NOT_SHIPPED, TOO_LONG};
use serde_json::{Value, json};

use crate::calls::answers_of;
use crate::phone::{MAX_INPUT, always, can_answer, decision};
use crate::rpc::{Params, Refused, Reply, whole};
use crate::services::Approvals;
use crate::state::Numbered;

const MAX_ANSWERS: usize = 32;
const MAX_MESSAGE: usize = 500;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    pub number: u64,
    pub verdict: Verdict,
    pub message: String,
    pub answers: BTreeMap<String, String>,
    pub scope: String,
}

impl Choice {
    pub fn read(params: &Params) -> Result<Choice, Refused> {
        let number = params.maybe_integer("id", 0, (1 << 53) - 1)?;
        let number = number.ok_or_else(|| Refused::params("id must be an integer from 0 to 9007199254740991"))?;
        let verdict = match params.raw("decision").and_then(Value::as_str) {
            Some("allow") => Verdict::Allow,
            Some("deny") => Verdict::Deny,
            Some("allowSession") => Verdict::Always,
            Some("answer") => Verdict::Answers,
            _ => return Err(Refused::params("decision must be allow, deny, allowSession or answer")),
        };
        if verdict != Verdict::Always && params.raw("sessionAllowId").is_some() {
            return Err(Refused::params("sessionAllowId is only valid for allowSession"));
        }
        if verdict == Verdict::Answers {
            if params.raw("message").is_some() {
                return Err(Refused::params("message is not accepted when decision is answer"));
            }
            let answers = answers_of(params.raw("answers"), MAX_ANSWERS)?;
            return Ok(Choice { number, verdict, message: String::new(), answers, scope: String::new() });
        }
        if params.raw("answers").is_some() {
            return Err(Refused::params("answers is only valid for answer"));
        }
        let message = params.maybe_text("message", 2000)?.unwrap_or_default();
        if message.chars().count() > MAX_MESSAGE {
            return Err(Refused::params("Approval message must be at most 500 characters."));
        }
        let message: String = message.chars().filter(|letter| !letter.is_control()).collect();
        let mut scope = String::new();
        if verdict == Verdict::Always {
            params.text("sessionAllowId", 256)?.trim().clone_into(&mut scope);
            if scope.is_empty() || scope.chars().any(char::is_control) {
                return Err(Refused::params("sessionAllowId must be non-empty printable text"));
            }
        }
        Ok(Choice { number, verdict, message: message.trim().to_owned(), answers: BTreeMap::new(), scope })
    }
}

pub fn may(verdict: Verdict, grant: Grant) -> Result<(), Refused> {
    let needs = match verdict {
        Verdict::Deny => Grant::Deny,
        Verdict::Allow => Grant::Allow,
        Verdict::Always | Verdict::Answers => Grant::Always,
        _ => return Err(Refused::new("NOT_PERMITTED", "Unknown decision.")),
    };
    if grant <= Grant::None {
        return Err(Refused::new("PERMISSION_DENIED", "Phone remote is not authorized to decide agent approvals."));
    }
    if grant >= needs {
        return Ok(());
    }
    let message = match verdict {
        Verdict::Answers => "Questions are answered at the computer.",
        Verdict::Always => "This plugin is not authorized to approve actions for the whole session.",
        _ => "This plugin is only authorized to deny agent approvals.",
    };
    Err(Refused::new("NOT_PERMITTED", message))
}

pub async fn decide(approvals: Arc<dyn Approvals>, known: Numbered, choice: Choice) -> Reply {
    let grant = approvals.grant(Caller::default(), ()).await.map_err(refused)?;
    may(choice.verdict, grant)?;
    let listed = approvals.list(Caller::default(), ()).await.map_err(refused)?;
    let one = listed.iter().find(|one| one.id == known.id && one.digest == known.digest);
    let one = one.ok_or_else(|| Refused::new("NOT_FOUND", "This approval request has already closed."))?;
    let answers = choice.verdict == Verdict::Answers;
    let fits = if one.kind == Kind::Question { answers && can_answer(one) } else { !answers && one.can_decide && one.input.len() <= MAX_INPUT };
    if !fits {
        return Err(Refused::new("UNSUPPORTED_KIND", "This approval request cannot be decided from a phone."));
    }
    if choice.verdict == Verdict::Always && always(one).is_none_or(|always| always.id != choice.scope) {
        return Err(Refused::new("SCOPE_MISMATCH", "The approval scope no longer matches the active request."));
    }
    let said = Decide::new(known.id, known.digest, choice.verdict).with_message(choice.message).with_answers(choice.answers);
    approvals.decide(Caller::default(), said).await.map_err(refused)?;
    whole(&json!({ "accepted": true, "id": choice.number, "decision": decision(choice.verdict) }))
}

fn refused(failure: Failure) -> Refused {
    let code = match failure.code.as_str() {
        UNKNOWN | CHANGED | "not-found" => "NOT_FOUND",
        SETTLED => "ALREADY_DECIDED",
        NOT_USER | "permission-denied" => "PERMISSION_DENIED",
        "not-permitted" => "NOT_PERMITTED",
        "rate-limited" => "RATE_LIMITED",
        Failure::BAD_PARAMS => "BAD_PARAMS",
        UNSUPPORTED | TOO_LONG | NOT_SHIPPED => "UNSUPPORTED_KIND",
        _ => "FAILED",
    };
    let message = match failure.code.as_str() {
        NOT_USER => "This phone may not allow requests. Tick it at the computer first, in Fuyu's settings under Plugin settings, Answering approvals.".to_owned(),
        NOT_SHIPPED => "The plugin that asks is not the one that came with Fuyu. Answer it at the computer.".to_owned(),
        TOO_LONG => "This request is too long to allow from a phone. Answer it at the computer.".to_owned(),
        _ => failure.message,
    };
    Refused::new(code, message)
}
