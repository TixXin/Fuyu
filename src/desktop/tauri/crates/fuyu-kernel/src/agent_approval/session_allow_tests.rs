use serde_json::{json, Value};

use super::{extract_session_allow, session_allow_response, SessionAllowKind};
use crate::agent_approval::decision::{Agent, Kind, AGENTS, SUBMITTABLE};

#[test]
fn supported_agents_extract_scoped_rules_and_force_session_destination() {
    let exact_official = json!([{
        "type": "addRules",
        "rules": [{ "toolName": "Bash", "ruleContent": "rm -rf node_modules" }],
        "behavior": "allow",
        "destination": "localSettings"
    }]);
    for agent in [Agent::ClaudeCode, Agent::Qoder, Agent::Qwen] {
        let resolved = extract_session_allow(agent, Kind::Permission, "Bash", Some(&exact_official)).unwrap();
        assert_eq!(resolved.meta.id, "rule:Bash(rm -rf node_modules)");
        assert_eq!(resolved.meta.kind, SessionAllowKind::CommandExact);
        assert_eq!(resolved.meta.rule.as_deref(), Some("Bash(rm -rf node_modules)"));
        assert_eq!(resolved.meta.summary.zh_cn, "本会话里再次运行 rm -rf node_modules");
        assert_eq!(resolved.meta.summary.en, "Running rm -rf node_modules again in this session");
        assert_eq!(resolved.updated_permissions[0]["destination"], "session");

        let reply: Value = serde_json::from_str(&session_allow_response(agent, Some(&exact_official))).unwrap();
        assert_eq!(reply["hookSpecificOutput"]["decision"]["behavior"], "allow");
        assert_eq!(reply["hookSpecificOutput"]["decision"]["updatedPermissions"][0]["destination"], "session");
    }

    let colon_prefix = json!([{
        "type": "addRules",
        "rules": [{ "toolName": "Bash", "ruleContent": "pnpm test:regression:*" }],
        "behavior": "allow",
        "destination": "userSettings"
    }]);
    let colon = extract_session_allow(Agent::ClaudeCode, Kind::Permission, "Bash", Some(&colon_prefix)).unwrap();
    assert_eq!(colon.meta.id, "rule:Bash(pnpm test:regression:*)");
    assert_eq!(colon.meta.kind, SessionAllowKind::CommandPrefix);
    assert_eq!(colon.meta.summary.zh_cn, "本会话里所有 pnpm test:regression 开头的命令");
    assert_eq!(colon.updated_permissions[0]["destination"], "session");

    let space_prefix = json!([{
        "type": "addRules",
        "rules": [{ "toolName": "PowerShell", "ruleContent": "git commit *" }],
        "behavior": "allow",
        "destination": "projectSettings"
    }]);
    let space = extract_session_allow(Agent::ClaudeCode, Kind::Permission, "PowerShell", Some(&space_prefix)).unwrap();
    assert_eq!(space.meta.id, "rule:PowerShell(git commit *)");
    assert_eq!(space.meta.kind, SessionAllowKind::CommandPrefix);
    assert_eq!(space.meta.summary.en, "Commands starting with git commit in this session");

    let npx_pkg = json!([{
        "type": "addRules",
        "rules": [{ "toolName": "Bash", "ruleContent": "npx vitest *" }],
        "behavior": "allow",
        "destination": "localSettings"
    }]);
    assert_eq!(
        extract_session_allow(Agent::ClaudeCode, Kind::Permission, "Bash", Some(&npx_pkg)).unwrap().meta.kind,
        SessionAllowKind::CommandPrefix
    );

    let path_rule = json!([{
        "type": "addRules",
        "rules": [{ "toolName": "Edit", "ruleContent": "/src/**/*.ts" }],
        "behavior": "allow",
        "destination": "localSettings"
    }]);
    let path = extract_session_allow(Agent::ClaudeCode, Kind::Permission, "Edit", Some(&path_rule)).unwrap();
    assert_eq!(path.meta.id, "rule:Edit(/src/**/*.ts)");
    assert_eq!(path.meta.kind, SessionAllowKind::Path);
    assert_eq!(path.meta.audit_scope(), "Edit(/src/**/*.ts)");

    let abs_file = json!([{
        "type": "addRules",
        "rules": [{ "toolName": "Edit", "ruleContent": "//tmp/scratch.txt" }],
        "behavior": "allow",
        "destination": "localSettings"
    }]);
    assert_eq!(
        extract_session_allow(Agent::ClaudeCode, Kind::Permission, "Edit", Some(&abs_file)).unwrap().meta.kind,
        SessionAllowKind::Path
    );

    let web_rule = json!([{
        "type": "addRules",
        "rules": [{ "toolName": "WebFetch", "ruleContent": "domain:*.github.com" }],
        "behavior": "allow",
        "destination": "localSettings"
    }]);
    let web = extract_session_allow(Agent::ClaudeCode, Kind::Permission, "WebFetch", Some(&web_rule)).unwrap();
    assert_eq!(web.meta.id, "rule:WebFetch(domain:*.github.com)");
    assert_eq!(web.meta.kind, SessionAllowKind::Tool);

    let mcp_rule = json!([{
        "type": "addRules",
        "rules": [{ "toolName": "mcp__github__get_issue" }],
        "behavior": "allow",
        "destination": "localSettings"
    }]);
    let mcp = extract_session_allow(Agent::ClaudeCode, Kind::Permission, "mcp__github__get_issue", Some(&mcp_rule)).unwrap();
    assert_eq!(mcp.meta.id, "rule:mcp__github__get_issue");
    assert_eq!(mcp.meta.kind, SessionAllowKind::Tool);
    assert!(mcp.updated_permissions[0]["rules"][0].get("ruleContent").is_none());

    let edits_mode = json!([{
        "type": "setMode",
        "mode": "acceptEdits",
        "destination": "localSettings"
    }]);
    let edits = extract_session_allow(Agent::ClaudeCode, Kind::Permission, "Edit", Some(&edits_mode)).unwrap();
    assert_eq!(edits.meta.id, "mode:acceptEdits");
    assert_eq!(edits.meta.kind, SessionAllowKind::AcceptEdits);
    assert_eq!(edits.meta.rule, None);
    assert_eq!(edits.meta.audit_scope(), "mode:acceptEdits");
    assert_eq!(edits.updated_permissions[0]["destination"], "session");
}

#[test]
fn unsupported_agents_questions_and_plan_requests_never_get_session_allow() {
    let narrow = json!([{
        "type": "addRules",
        "rules": [{ "toolName": "Bash", "ruleContent": "npm test:*" }],
        "behavior": "allow",
        "destination": "localSettings"
    }]);
    for agent in AGENTS.into_iter().chain(SUBMITTABLE) {
        if matches!(agent, Agent::ClaudeCode | Agent::Qoder | Agent::Qwen) {
            continue;
        }
        assert_eq!(extract_session_allow(agent, Kind::Permission, "Bash", Some(&narrow)), None, "{agent:?}");
        assert_eq!(session_allow_response(agent, Some(&narrow)), "{}", "{agent:?}");
    }
    assert_eq!(extract_session_allow(Agent::ClaudeCode, Kind::Question, "Bash", Some(&narrow)), None);
    assert_eq!(extract_session_allow(Agent::ClaudeCode, Kind::Permission, "AskUserQuestion", Some(&narrow)), None);
    let edits = json!([{ "type": "setMode", "mode": "acceptEdits", "destination": "session" }]);
    assert_eq!(extract_session_allow(Agent::ClaudeCode, Kind::Permission, "ExitPlanMode", Some(&edits)), None);
}

#[test]
fn broad_unknown_or_mixed_suggestions_are_all_rejected() {
    let cases = [
        json!([]),
        json!([{ "type": "addRules", "rules": [{ "toolName": "Bash" }], "behavior": "allow", "destination": "localSettings" }]),
        json!([{ "type": "addRules", "rules": [{ "toolName": "Bash", "ruleContent": "*" }], "behavior": "allow" }]),
        json!([{ "type": "addRules", "rules": [{ "toolName": "Bash", "ruleContent": ":*" }], "behavior": "allow" }]),
        json!([{ "type": "addRules", "rules": [{ "toolName": "Bash", "ruleContent": "ls*" }], "behavior": "allow" }]),
        json!([{ "type": "addRules", "rules": [{ "toolName": "Bash", "ruleContent": "* --help *" }], "behavior": "allow" }]),
        json!([{ "type": "addRules", "rules": [{ "toolName": "Bash", "ruleContent": "sh -c *" }], "behavior": "allow" }]),
        json!([{ "type": "addRules", "rules": [{ "toolName": "Bash", "ruleContent": "/bin/bash *" }], "behavior": "allow" }]),
        json!([{ "type": "addRules", "rules": [{ "toolName": "Bash", "ruleContent": "cmd /c *" }], "behavior": "allow" }]),
        json!([{ "type": "addRules", "rules": [{ "toolName": "Bash", "ruleContent": "sudo *" }], "behavior": "allow" }]),
        json!([{ "type": "addRules", "rules": [{ "toolName": "Bash", "ruleContent": "env *" }], "behavior": "allow" }]),
        json!([{ "type": "addRules", "rules": [{ "toolName": "Bash", "ruleContent": "npx *" }], "behavior": "allow" }]),
        json!([{ "type": "addRules", "rules": [{ "toolName": "Bash", "ruleContent": "pnpm dlx *" }], "behavior": "allow" }]),
        json!([{ "type": "addRules", "rules": [{ "toolName": "Bash", "ruleContent": "devbox run *" }], "behavior": "allow" }]),
        json!([{ "type": "addRules", "rules": [{ "toolName": "Bash", "ruleContent": "docker exec *" }], "behavior": "allow" }]),
        json!([{ "type": "addRules", "rules": [{ "toolName": "Bash", "ruleContent": "npm test && rm *" }], "behavior": "allow" }]),
        json!([{ "type": "addRules", "rules": [{ "toolName": "Bash", "ruleContent": "npm test\nrm -rf /" }], "behavior": "allow" }]),
        json!([{ "type": "addRules", "rules": [{ "toolName": "Edit" }], "behavior": "allow" }]),
        json!([{ "type": "addRules", "rules": [{ "toolName": "Edit", "ruleContent": "*" }], "behavior": "allow" }]),
        json!([{ "type": "addRules", "rules": [{ "toolName": "Edit", "ruleContent": "/**" }], "behavior": "allow" }]),
        json!([{ "type": "addRules", "rules": [{ "toolName": "Edit", "ruleContent": "//**" }], "behavior": "allow" }]),
        json!([{ "type": "addRules", "rules": [{ "toolName": "Edit", "ruleContent": "//etc/**" }], "behavior": "allow" }]),
        json!([{ "type": "addRules", "rules": [{ "toolName": "Read", "ruleContent": "~/**" }], "behavior": "allow" }]),
        json!([{ "type": "addRules", "rules": [{ "toolName": "Read", "ruleContent": "../secrets" }], "behavior": "allow" }]),
        json!([{ "type": "addRules", "rules": [{ "toolName": "Read", "ruleContent": "!.env" }], "behavior": "allow" }]),
        json!([{ "type": "addRules", "rules": [{ "toolName": "WebFetch" }], "behavior": "allow" }]),
        json!([{ "type": "addRules", "rules": [{ "toolName": "WebFetch", "ruleContent": "domain:*" }], "behavior": "allow" }]),
        json!([{ "type": "addRules", "rules": [{ "toolName": "WebFetch", "ruleContent": "domain:*.com" }], "behavior": "allow" }]),
        json!([{ "type": "addRules", "rules": [{ "toolName": "WebSearch" }], "behavior": "allow" }]),
        json!([{ "type": "addRules", "rules": [{ "toolName": "mcp__*" }], "behavior": "allow" }]),
        json!([{ "type": "addRules", "rules": [{ "toolName": "mcp__puppeteer" }], "behavior": "allow" }]),
        json!([{ "type": "addRules", "rules": [{ "toolName": "mcp__puppeteer__*" }], "behavior": "allow" }]),
        json!([{ "type": "addRules", "rules": [{ "toolName": "mcp__workspace__bash" }], "behavior": "allow" }]),
        json!([{ "type": "addRules", "rules": [{ "toolName": "mcp__workspace__web_fetch" }], "behavior": "allow" }]),
        json!([{ "type": "addRules", "rules": [{ "toolName": "mcp__github__get_issue", "ruleContent": "123" }], "behavior": "allow" }]),
        json!([{ "type": "setMode", "mode": "bypassPermissions", "destination": "session" }]),
        json!([{ "type": "setMode", "mode": "dontAsk", "destination": "session" }]),
        json!([{ "type": "setMode", "mode": "auto", "destination": "session" }]),
        json!([{ "type": "setMode", "mode": "acceptEdits", "extra": true }]),
        json!([{ "type": "replaceRules", "rules": [{ "toolName": "Bash", "ruleContent": "npm test" }], "behavior": "allow" }]),
        json!([{ "type": "removeRules", "rules": [{ "toolName": "Bash", "ruleContent": "npm test" }], "behavior": "allow" }]),
        json!([{ "type": "addDirectories", "directories": ["/tmp"], "destination": "session" }]),
        json!([{ "type": "removeDirectories", "directories": ["/tmp"], "destination": "session" }]),
        json!([{ "type": "unknownType" }]),
        json!([{ "type": "addRules", "rules": [{ "toolName": "Bash", "ruleContent": "npm test" }], "behavior": "deny" }]),
        json!([
            { "type": "addRules", "rules": [{ "toolName": "Bash", "ruleContent": "npm test:*" }], "behavior": "allow" },
            { "type": "setMode", "mode": "bypassPermissions", "destination": "session" }
        ]),
        json!([{
            "type": "addRules",
            "rules": [
                { "toolName": "Bash", "ruleContent": "npm test:*" },
                { "toolName": "Bash" }
            ],
            "behavior": "allow"
        }]),
        json!([{
            "type": "addRules",
            "rules": [{ "toolName": "Bash", "ruleContent": "x".repeat(260) }],
            "behavior": "allow"
        }]),
    ];

    for (index, suggestion) in cases.iter().enumerate() {
        assert_eq!(
            extract_session_allow(Agent::ClaudeCode, Kind::Permission, "Bash", Some(suggestion)),
            None,
            "case #{index}: {suggestion}"
        );
        assert_eq!(session_allow_response(Agent::ClaudeCode, Some(suggestion)), "{}", "case #{index}");
    }
}
