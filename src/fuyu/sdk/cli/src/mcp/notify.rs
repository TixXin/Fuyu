use serde_json::{Value, json};

use super::args::{Answer, Args, Refused};
use super::caller::Caller;
use crate::local_api::{LocalApi, Needs};

const LONGEST_TITLE: usize = 120;
const LONGEST_BODY: usize = 500;

pub fn schema() -> Value {
    json!({
        "name": "notify",
        "title": "Show a message on the Fuyu island",
        "description": "Show a short message on the Fuyu floating island, for example when a long task finishes. Needs \"Allow messages\" in Fuyu > Settings > Local API.",
        "inputSchema": {
            "type": "object",
            "required": ["title"],
            "properties": {
                "title": { "type": "string", "maxLength": LONGEST_TITLE, "description": "Message title (up to 120 characters)." },
                "body": { "type": "string", "maxLength": LONGEST_BODY, "description": "Optional message body (up to 500 characters)." },
                "durationMs": { "type": "integer", "minimum": 1000, "maximum": 30000, "description": "How long it stays, in milliseconds (default 5000)." }
            }
        }
    })
}

fn body(args: &Args, caller: &Caller) -> Result<Value, Refused> {
    let mut body = json!({ "source": caller.source, "name": caller.name, "title": args.needed_text("title", LONGEST_TITLE)? });
    if let Some(words) = args.text("body", LONGEST_BODY)? {
        body["body"] = json!(words);
    }
    if let Some(stay) = args.whole("durationMs", 1000..=30000)? {
        body["durationMs"] = json!(stay);
    }
    Ok(body)
}

pub fn call(api: &LocalApi, args: &Args, caller: &Caller) -> Answer {
    let data = api.call("POST", "/v1/notify", Some(&body(args, caller)?), Needs::Notify).map_err(Refused::Failed)?;
    if data["shown"] == true {
        return Ok("Shown on the Fuyu island.".to_owned());
    }
    Ok(format!("Fuyu received the message but did not show it: the source \"{}\" is muted in Fuyu > Settings > Local API, or Do Not Disturb or game mode is on.", caller.name))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mcp::tests::{caller, invalid, with};

    #[test]
    fn a_message_goes_out_under_the_name_of_the_caller() {
        let sent = body(&with(json!({ "title": " Build passed ", "body": " ", "durationMs": 8000 })), &caller()).unwrap();
        assert_eq!(sent, json!({ "source": "mcp-claude-code", "name": "Claude Code", "title": "Build passed", "durationMs": 8000 }));
    }

    #[test]
    fn a_message_that_cannot_be_shown_is_not_sent() {
        for (args, why) in [
            (json!({}), "title must be a non-empty string"),
            (json!({ "title": "  " }), "title must be a non-empty string"),
            (json!({ "title": 3 }), "title must be a non-empty string"),
            (json!({ "title": "好".repeat(121) }), "title is longer than 120 characters"),
            (json!({ "title": "x", "body": ["y"] }), "body must be a non-empty string"),
            (json!({ "title": "x", "durationMs": 10 }), "durationMs must be a whole number from 1000 to 30000"),
            (json!({ "title": "x", "durationMs": 2000.5 }), "durationMs must be a whole number from 1000 to 30000"),
        ] {
            assert_eq!(invalid(body(&with(args), &caller())), why);
        }
    }
}
