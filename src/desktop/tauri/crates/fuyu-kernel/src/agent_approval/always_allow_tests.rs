use serde_json::{json, Value};

use crate::agent_approval::{
    decision::{permission_response, Agent, Decision, HookInput, Kind, AGENTS},
    queue::{Outcome, Queue},
};

fn cases() -> Vec<Value> {
    serde_json::from_str(include_str!("always_allow_cases.json")).unwrap()
}

#[test]
fn always_allow_applies_exactly_the_rules_the_island_lists() {
    for case in cases() {
        let reply: Value = serde_json::from_str(&permission_response(Agent::ClaudeCode, Some(Decision::AllowAlways), None, Some(&case["suggestions"]))).unwrap();
        let decision = &reply["hookSpecificOutput"]["decision"];
        assert_eq!(decision["behavior"], "allow", "{}", case["name"]);
        let updates = decision["updatedPermissions"].as_array().cloned().unwrap_or_default();
        let mut applied = Vec::new();
        for update in &updates {
            assert_eq!((&update["type"], &update["behavior"], &update["destination"]), (&json!("addRules"), &json!("allow"), &json!("session")), "{}", case["name"]);
            assert_eq!(update.as_object().unwrap().len(), 4);
            for rule in update["rules"].as_array().unwrap() {
                let tool = rule["toolName"].as_str().unwrap();
                applied.push(json!(rule["ruleContent"].as_str().map_or(tool.to_owned(), |content| format!("{tool}({content})"))));
            }
        }
        assert_eq!(Value::Array(applied.clone()), case["applied"], "{}", case["name"]);
        assert_eq!(decision.get("updatedPermissions").is_none(), applied.is_empty(), "{}", case["name"]);
    }
}

#[test]
fn always_allow_is_a_single_allow_for_every_other_agent() {
    let suggestions = &cases()[0]["suggestions"];
    let body = json!({ "session_id": "s", "tool_name": "Bash", "tool_input": {}, "permission_suggestions": suggestions });
    for agent in AGENTS {
        let mut queue = Queue::default();
        let input = HookInput::parse(&serde_json::to_vec(&body).unwrap()).unwrap();
        let (request, _) = queue.push(agent, Kind::Permission, input, 1);
        queue.decide(request.id, Outcome::user(Decision::AllowAlways, None, None)).unwrap();
        let decided = queue.outcome(request.id).unwrap().decision;
        assert_eq!(decided, if agent == Agent::ClaudeCode { Decision::AllowAlways } else { Decision::Allow }, "{agent:?}");
        let reply = permission_response(agent, Some(decided), None, Some(suggestions));
        assert_eq!(reply.contains("updatedPermissions"), agent == Agent::ClaudeCode, "{agent:?} {reply}");
    }
}
