//! Turns the person's choice in the panel into the text each agent expects
//! back from its hook.

use crate::proto::Reply;
use serde_json::{json, Map, Value};

#[derive(Clone, Debug, PartialEq)]
pub enum Decision {
    /// Let this one action run.
    Allow,
    /// The person's request to "Allow and remember". The store turns it into `Remember` with the
    /// ticked entries; on its own it carries no rules, so it can never send unchosen ones.
    AllowAlways,
    /// Let it run and remember exactly these entries of the agent's own suggestions, unchanged.
    Remember(Vec<Value>),
    /// Do not run it; the text is passed to the agent as the reason.
    Deny(String),
    /// Answers to the agent's questions, as (question text, chosen answer).
    Answer(Vec<(String, String)>),
    /// Say nothing; the agent shows its own prompt as if we were not here.
    PassThrough,
}

fn claude_style(payload: &Value, decision: &Decision) -> String {
    let body = match decision {
        Decision::PassThrough => return String::new(),
        Decision::Allow => json!({"behavior": "allow"}),
        Decision::AllowAlways => json!({"behavior": "allow"}),
        Decision::Remember(entries) => {
            let mut d = Map::new();
            d.insert("behavior".into(), json!("allow"));
            if !entries.is_empty() {
                d.insert("updatedPermissions".into(), Value::Array(entries.clone()));
            }
            Value::Object(d)
        }
        Decision::Deny(reason) => {
            let reason = if reason.trim().is_empty() { "Denied from Code Alert".to_string() } else { reason.clone() };
            json!({"behavior": "deny", "message": reason})
        }
        Decision::Answer(pairs) => {
            // The question tool takes its answers as part of its own input.
            let mut input = payload.get("tool_input").and_then(Value::as_object).cloned().unwrap_or_default();
            let mut answers = Map::new();
            for (q, a) in pairs {
                answers.insert(q.clone(), json!(a));
            }
            input.insert("answers".into(), Value::Object(answers));
            json!({"behavior": "allow", "updatedInput": Value::Object(input)})
        }
    };
    json!({
        "hookSpecificOutput": {
            "hookEventName": "PermissionRequest",
            "decision": body,
        }
    })
    .to_string()
}

fn cursor_style(decision: &Decision) -> String {
    match decision {
        Decision::Allow | Decision::AllowAlways | Decision::Remember(_) | Decision::Answer(_) => json!({"permission": "allow"}).to_string(),
        Decision::Deny(reason) => {
            let reason = if reason.trim().is_empty() { "Denied from Code Alert".to_string() } else { reason.clone() };
            json!({"permission": "deny", "userMessage": reason, "agentMessage": reason}).to_string()
        }
        Decision::PassThrough => String::new(),
    }
}

/// Builds the reply for one held event.
pub fn reply_for(source: &str, event: &str, payload: &Value, decision: &Decision) -> Reply {
    let stdout = match (source, event) {
        ("cursor", _) => cursor_style(decision),
        (_, "PermissionRequest") => claude_style(payload, decision),
        _ => String::new(),
    };
    Reply { stdout, exit_code: 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(r: &Reply) -> Value {
        serde_json::from_str(&r.stdout).unwrap()
    }

    #[test]
    fn allow_and_deny_for_claude() {
        let p = json!({"tool_name":"Bash","tool_input":{"command":"rm -rf build"}});
        let a = parse(&reply_for("claude", "PermissionRequest", &p, &Decision::Allow));
        assert_eq!(a["hookSpecificOutput"]["hookEventName"], "PermissionRequest");
        assert_eq!(a["hookSpecificOutput"]["decision"]["behavior"], "allow");
        let d = parse(&reply_for("claude", "PermissionRequest", &p, &Decision::Deny("not that folder".into())));
        assert_eq!(d["hookSpecificOutput"]["decision"]["behavior"], "deny");
        assert_eq!(d["hookSpecificOutput"]["decision"]["message"], "not that folder");
    }

    #[test]
    fn remembering_hands_back_only_the_entries_it_was_given() {
        let kept = json!({"type":"addRules","rules":[{"toolName":"Bash","ruleContent":"npm test:*"}],"behavior":"allow","destination":"localSettings"});
        let p = json!({"tool_name":"Bash","permission_suggestions":[kept, {"type":"setMode","mode":"x","destination":"session"}]});
        let a = parse(&reply_for("claude", "PermissionRequest", &p, &Decision::Remember(vec![kept.clone()])));
        assert_eq!(a["hookSpecificOutput"]["decision"]["updatedPermissions"], json!([kept]));
        // Without chosen entries nothing is remembered, whatever the agent suggested.
        let a = parse(&reply_for("claude", "PermissionRequest", &p, &Decision::AllowAlways));
        assert!(a["hookSpecificOutput"]["decision"].get("updatedPermissions").is_none());
    }

    #[test]
    fn answers_travel_inside_the_tool_input() {
        let p = json!({"tool_name":"AskUserQuestion","tool_input":{"questions":[{"question":"Which database?"}]}});
        let a = parse(&reply_for("claude", "PermissionRequest", &p, &Decision::Answer(vec![("Which database?".into(), "SQLite".into())])));
        let input = &a["hookSpecificOutput"]["decision"]["updatedInput"];
        assert_eq!(input["answers"]["Which database?"], "SQLite");
        assert!(input["questions"].is_array());
    }

    #[test]
    fn pass_through_prints_nothing() {
        let r = reply_for("claude", "PermissionRequest", &json!({}), &Decision::PassThrough);
        assert_eq!(r, Reply { stdout: String::new(), exit_code: 0 });
        assert_eq!(reply_for("cursor", "beforeShellExecution", &json!({}), &Decision::PassThrough).stdout, "");
    }

    #[test]
    fn cursor_shape() {
        let a = parse(&reply_for("cursor", "beforeShellExecution", &json!({}), &Decision::Allow));
        assert_eq!(a["permission"], "allow");
        let d = parse(&reply_for("cursor", "beforeShellExecution", &json!({}), &Decision::Deny(String::new())));
        assert_eq!(d["permission"], "deny");
    }
}
