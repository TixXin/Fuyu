use fuyu_plugin::sort_few;
use fuyu_system_relay::{Asked, Reply, Respond};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::hook::{Body, readable, tool_text};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Choice {
    pub label: String,
    pub description: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Question {
    pub question: String,
    pub header: String,
    pub multi: bool,
    pub options: Vec<Choice>,
    pub picked: Vec<usize>,
    pub typed: String,
}

impl Question {
    pub fn answer(&self) -> Option<String> {
        let typed = self.typed.trim();
        if !typed.is_empty() {
            return Some(typed.to_owned());
        }
        let labels: Vec<&str> = self.picked.iter().filter_map(|at| self.options.get(*at)).map(|one| one.label.as_str()).collect();
        (!labels.is_empty()).then(|| labels.join(", "))
    }

    fn chosen(&self) -> Option<Vec<String>> {
        let typed = self.typed.trim();
        if !typed.is_empty() {
            return Some(vec![typed.to_owned()]);
        }
        let picked = self.picked.iter().filter_map(|at| self.options.get(*at)).map(|one| one.label.clone());
        let labels: Vec<String> = picked.collect();
        (!labels.is_empty()).then_some(labels)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    Tool,
    Plan,
    Question(Vec<Question>),
}

/// The answer a button on a card stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Verdict {
    /// Let it run once.
    Allow,
    /// Let it run and add the rules the card lists.
    Always,
    /// Approve the plan and accept edits.
    AcceptEdits,
    /// Refuse, with the typed reason.
    Deny,
    /// Leave it to the terminal.
    HandBack,
    /// Send the answers to the questions.
    Answers,
}

#[derive(Debug, Clone)]
pub struct Card {
    pub asked: Asked,
    pub body: Body,
    pub kind: Kind,
    pub feedback: String,
    pub sending: bool,
    pub reason: bool,
    pub name: &'static str,
    pub own: bool,
}

impl Card {
    pub fn read(asked: Asked, parse: fn(&str) -> Option<Body>) -> Option<Card> {
        let body = parse(&asked.body)?;
        if body.session_id.is_empty() || body.tool_name.is_empty() {
            return None;
        }
        let question = body.tool_name == "AskUserQuestion";
        let kind = match asked.channel.as_str() {
            "ask" if question => Kind::Question(questions(&body.tool_input)?),
            "approval" if body.tool_name == "ExitPlanMode" => Kind::Plan,
            "approval" if !question => Kind::Tool,
            _ => return None,
        };
        Some(Card { asked, body, kind, feedback: String::new(), sending: false, reason: false, name: "", own: false })
    }

    pub fn pick(&mut self, question: usize, option: usize) -> bool {
        let Kind::Question(questions) = &mut self.kind else { return false };
        let alone = questions.len() == 1;
        let Some(one) = questions.get_mut(question) else { return false };
        one.typed.clear();
        if !one.multi {
            one.picked = vec![option];
        } else if let Some(at) = one.picked.iter().position(|picked| *picked == option) {
            one.picked.remove(at);
        } else {
            one.picked.push(option);
            sort_few(&mut one.picked, Ord::cmp);
        }
        alone && !one.multi
    }

    pub fn respond(&self, verdict: Verdict) -> Option<Respond> {
        let reply = match verdict {
            Verdict::HandBack => Reply::HandBack,
            _ if self.own => Reply::Answer(self.plain(verdict)?),
            Verdict::Allow => Reply::Allow,
            Verdict::Deny => Reply::Deny(Some(self.feedback.trim().to_owned()).filter(|reason| !reason.is_empty())),
            Verdict::Always | Verdict::AcceptEdits | Verdict::Answers => Reply::Answer(self.answer(verdict)?),
        };
        Some(Respond { id: self.asked.id.clone(), digest: self.asked.digest.clone(), reply })
    }

    fn plain(&self, verdict: Verdict) -> Option<String> {
        let answer = match verdict {
            Verdict::Allow => json!({ "reply": "once" }),
            Verdict::Deny => json!({ "reply": "reject", "message": self.feedback.trim() }),
            Verdict::Answers => {
                let Kind::Question(questions) = &self.kind else { return None };
                let answers: Option<Vec<Vec<String>>> = questions.iter().map(Question::chosen).collect();
                json!({ "answers": answers? })
            }
            Verdict::Always => {
                self.always()?;
                json!({ "reply": "always" })
            }
            Verdict::AcceptEdits | Verdict::HandBack => return None,
        };
        Some(answer.to_string())
    }

    pub fn seal(&self, verdict: Verdict) -> String {
        self.respond(verdict).filter(|respond| respond.reply.allows()).map(|respond| respond.seal()).unwrap_or_default()
    }

    pub fn seal_of_pick(&self, question: usize, option: usize) -> String {
        let mut picked = self.clone();
        if picked.pick(question, option) { picked.seal(Verdict::Answers) } else { String::new() }
    }

    pub fn text(&self) -> String {
        tool_text(&self.body.tool_name, &self.body.tool_input)
    }

    pub fn rules(&self) -> Vec<(String, String)> {
        let entries = self.always().unwrap_or_default();
        entries
            .iter()
            .flat_map(|entry| entry["rules"].as_array().into_iter().flatten())
            .map(|rule| {
                let text = |key: &str| rule[key].as_str().unwrap_or_default().to_owned();
                (text("toolName"), text("ruleContent"))
            })
            .collect()
    }

    pub fn has_rules(&self) -> bool {
        self.kind == Kind::Tool && self.always().is_some() && (!self.own || self.rules().len() == self.listed())
    }

    fn listed(&self) -> usize {
        let entries = self.body.permission_suggestions.as_array().into_iter().flatten();
        entries.filter_map(|entry| entry["rules"].as_array()).map(Vec::len).sum()
    }

    fn always(&self) -> Option<Vec<Value>> {
        let entries: Vec<Value> = self.body.permission_suggestions.as_array()?.iter().filter_map(allow_entry).collect();
        (!entries.is_empty()).then_some(entries)
    }

    pub fn answer(&self, verdict: Verdict) -> Option<String> {
        let reply = match verdict {
            Verdict::Always => permission(json!({ "behavior": "allow", "updatedPermissions": self.always()? })),
            Verdict::AcceptEdits => permission(json!({
                "behavior": "allow",
                "updatedInput": self.body.tool_input,
                "updatedPermissions": [{ "type": "setMode", "mode": "acceptEdits", "destination": "session" }],
            })),
            Verdict::Answers => {
                let Kind::Question(questions) = &self.kind else { return None };
                let mut answers = Map::new();
                for one in questions {
                    answers.insert(one.question.clone(), Value::String(one.answer()?));
                }
                let mut input = self.body.tool_input.as_object().cloned().unwrap_or_default();
                input.insert("answers".into(), Value::Object(answers));
                json!({ "hookSpecificOutput": {
                    "hookEventName": "PreToolUse",
                    "permissionDecision": "allow",
                    "updatedInput": input,
                } })
            }
            Verdict::Allow | Verdict::Deny | Verdict::HandBack => return None,
        };
        Some(reply.to_string())
    }
}

fn permission(decision: Value) -> Value {
    json!({ "hookSpecificOutput": { "hookEventName": "PermissionRequest", "decision": decision } })
}

fn allow_entry(entry: &Value) -> Option<Value> {
    if entry["type"] != "addRules" || entry["behavior"] != "allow" {
        return None;
    }
    let rules: Vec<Value> = entry["rules"].as_array()?.iter().filter_map(readable_rule).collect();
    (!rules.is_empty()).then(|| json!({ "type": "addRules", "rules": rules, "behavior": "allow", "destination": "session" }))
}

fn readable_rule(rule: &Value) -> Option<Value> {
    let text = |value: &Value| value.as_str().filter(|text| readable(text)).map(str::to_owned);
    let tool = text(&rule["toolName"])?;
    match rule.get("ruleContent") {
        None => Some(json!({ "toolName": tool })),
        Some(content) => Some(json!({ "toolName": tool, "ruleContent": text(content)? })),
    }
}

fn questions(input: &Value) -> Option<Vec<Question>> {
    let list = input["questions"].as_array()?;
    if list.is_empty() || list.len() > 8 {
        return None;
    }
    list.iter().map(question).collect()
}

fn question(value: &Value) -> Option<Question> {
    let question = value["question"].as_str().filter(|text| !text.trim().is_empty())?.to_owned();
    let options: Vec<Choice> = value["options"]
        .as_array()?
        .iter()
        .map(|option| {
            Some(Choice {
                label: option["label"].as_str().filter(|text| !text.trim().is_empty())?.to_owned(),
                description: option["description"].as_str().unwrap_or_default().to_owned(),
            })
        })
        .collect::<Option<_>>()?;
    if options.len() > 16 {
        return None;
    }
    Some(Question {
        question,
        header: value["header"].as_str().unwrap_or_default().to_owned(),
        multi: value["multiSelect"].as_bool().unwrap_or_default(),
        options,
        picked: Vec::new(),
        typed: String::new(),
    })
}
