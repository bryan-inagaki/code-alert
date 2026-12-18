//! Turns each agent's hook events into one common shape the panel understands.

use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    SessionStart,
    SessionEnd,
    /// The person sent a prompt.
    Prompt,
    ToolStart,
    ToolEnd,
    ToolFailed,
    /// The agent wants a yes or no before it runs something.
    Permission,
    /// The agent says it needs attention (text only, nothing to answer here).
    Notice,
    /// The agent finished its turn.
    Done,
    /// The turn ended with an error.
    Failed,
    SubagentStart,
    SubagentStop,
    CompactStart,
    CompactEnd,
    /// Something happened that only proves the session is alive.
    Activity,
}

/// What kind of answer a permission request needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    Approval,
    Question,
    Plan,
}

#[derive(Clone, Debug)]
pub struct Norm {
    pub kind: Kind,
    pub session_id: String,
    pub cwd: Option<String>,
    pub tool: Option<String>,
    pub tool_input: Value,
    pub prompt: Option<String>,
    pub message: Option<String>,
    pub transcript: Option<String>,
    pub model: Option<String>,
    pub ask: Ask,
    /// Set when the event came from inside a subagent of the session.
    pub agent_id: Option<String>,
    /// The subagent's kind as the agent names it, e.g. "Explore".
    pub agent_type: Option<String>,
    /// What the subagent was asked to do, when the event says so.
    pub agent_task: Option<String>,
}

fn s(v: &Value, keys: &[&str]) -> Option<String> {
    for k in keys {
        let mut cur = v;
        let mut ok = true;
        for part in k.split('.') {
            match cur.get(part) {
                Some(next) => cur = next,
                None => {
                    ok = false;
                    break;
                }
            }
        }
        if ok {
            if let Some(t) = cur.as_str() {
                if !t.is_empty() {
                    return Some(t.to_string());
                }
            }
        }
    }
    None
}

fn kind_for(source: &str, event: &str, payload: &Value) -> Kind {
    use Kind::*;
    // Names shared by Claude Code and the agents that follow its layout.
    match event {
        "SessionStart" | "sessionStart" | "session_start" | "session.created" | "agentSpawn" => return SessionStart,
        "SessionEnd" | "sessionEnd" | "session_end" | "session.deleted" => return SessionEnd,
        "UserPromptSubmit" | "userPromptSubmit" | "userPromptSubmitted" | "beforeSubmitPrompt" | "BeforeAgent"
        | "pre_user_prompt" | "message_submit" => return Prompt,
        "PreToolUse" | "preToolUse" | "BeforeTool" | "beforeShellExecution" | "beforeMCPExecution" | "beforeReadFile"
        | "pre_run_command" | "pre_read_code" | "pre_write_code" | "pre_mcp_tool_use" | "tool.execute.before"
        | "tool_call_before" => return ToolStart,
        "PostToolUse" | "postToolUse" | "AfterTool" | "afterShellExecution" | "afterMCPExecution" | "afterFileEdit"
        | "post_run_command" | "post_read_code" | "post_write_code" | "post_mcp_tool_use" | "tool.execute.after"
        | "tool_call_after" => return ToolEnd,
        "PostToolUseFailure" | "postToolUseFailure" => return ToolFailed,
        "PermissionRequest" | "permissionRequest" | "permission.asked" | "permission.updated" => return Permission,
        "Notification" | "notification" | "TeammateIdle" => return Notice,
        "Stop" | "stop" | "agentStop" | "AfterAgent" | "afterAgentResponse" | "post_cascade_response" | "session.idle"
        | "turn_end" => return Done,
        "StopFailure" | "errorOccurred" | "session.error" | "on_error" => return Failed,
        "SubagentStart" | "subagentStart" | "subagent_start" => return SubagentStart,
        "SubagentStop" | "subagentStop" | "subagent_stop" => return SubagentStop,
        "PreCompact" | "preCompact" | "pre_compact" => return CompactStart,
        "PostCompact" | "post_compact" => return CompactEnd,
        _ => {}
    }
    if source == "opencode" && event == "session.status" {
        return match s(payload, &["status"]).as_deref() {
            Some("idle") => Done,
            Some("busy") | Some("retry") => Activity,
            _ => Activity,
        };
    }
    Activity
}

/// Works out the common shape of one event. `fallback_session` is used when the
/// payload carries no session id of its own.
pub fn normalize(source: &str, event: &str, payload: &Value, fallback_session: &str, fallback_cwd: &str) -> Norm {
    let kind = kind_for(source, event, payload);
    let about_subagent = matches!(kind, Kind::SubagentStart | Kind::SubagentStop);
    // A subagent event belongs to the session that started it, when the agent names that session.
    let parent = if about_subagent {
        s(payload, &["parent_session_id", "parentSessionId", "parent_conversation_id", "parentConversationId"])
    } else {
        None
    };
    let session_id = parent
        .or_else(|| {
            s(
                payload,
                &["session_id", "sessionId", "conversation_id", "trajectory_id", "thread_id", "tool_info.trajectory_id"],
            )
        })
        .unwrap_or_else(|| fallback_session.to_string());

    let cwd = s(payload, &["cwd", "workspace_roots.0", "working_directory", "workspaceDir", "directory"])
        .or_else(|| {
            payload
                .get("workspace_roots")
                .and_then(Value::as_array)
                .and_then(|a| a.first())
                .and_then(Value::as_str)
                .map(str::to_string)
        })
        .or_else(|| if fallback_cwd.is_empty() { None } else { Some(fallback_cwd.to_string()) });

    let mut tool = s(payload, &["tool_name", "toolName", "tool", "tool_info.tool_name"]);
    let mut tool_input = payload
        .get("tool_input")
        .or_else(|| payload.get("toolArgs"))
        .or_else(|| payload.get("tool_args"))
        .or_else(|| payload.get("tool_info"))
        .cloned()
        .unwrap_or(Value::Null);
    // Copilot sends its tool arguments as a JSON string.
    if let Value::String(text) = &tool_input {
        if let Ok(parsed) = serde_json::from_str::<Value>(text) {
            tool_input = parsed;
        }
    }

    // Agents that name the action in the event rather than in a tool field.
    if tool.is_none() {
        tool = match event {
            "beforeShellExecution" | "afterShellExecution" | "pre_run_command" | "post_run_command" => Some("Bash".into()),
            "beforeReadFile" | "pre_read_code" | "post_read_code" => Some("Read".into()),
            "afterFileEdit" | "pre_write_code" | "post_write_code" => Some("Edit".into()),
            "beforeMCPExecution" | "afterMCPExecution" | "pre_mcp_tool_use" | "post_mcp_tool_use" => Some("MCP".into()),
            _ => None,
        };
        if tool_input.is_null() {
            let mut m = serde_json::Map::new();
            if let Some(c) = s(payload, &["command", "tool_info.command_line"]) {
                m.insert("command".into(), Value::String(c));
            }
            if let Some(f) = s(payload, &["file_path", "tool_info.file_path"]) {
                m.insert("file_path".into(), Value::String(f));
            }
            if !m.is_empty() {
                tool_input = Value::Object(m);
            }
        }
    }

    let prompt = if kind == Kind::Prompt {
        s(payload, &["prompt", "user_prompt", "userPrompt", "tool_info.user_prompt", "message"])
    } else {
        None
    };
    let message = s(
        payload,
        &["last_assistant_message", "message", "text", "response", "prompt_response", "reason", "error", "error.message", "detail", "title"],
    );

    let ask = match tool.as_deref() {
        Some("AskUserQuestion") => Ask::Question,
        Some("ExitPlanMode") => Ask::Plan,
        _ => Ask::Approval,
    };

    Norm {
        kind,
        session_id,
        cwd,
        tool,
        tool_input,
        prompt,
        message,
        transcript: s(payload, &["transcript_path", "transcriptPath"]),
        model: s(payload, &["model", "model.id", "model.display_name"]),
        ask,
        agent_id: s(payload, &["agent_id", "agentId", "subagent_id", "subagentId"]),
        agent_type: s(payload, &["agent_type", "agentType", "subagent_type", "subagentType"]),
        agent_task: if about_subagent { s(payload, &["description", "task", "agent_description"]) } else { None },
    }
}

/// True when the bridge should keep the connection open and wait for the
/// app's answer before it lets the agent continue.
pub fn wants_reply(source: &str, event: &str) -> bool {
    match event {
        "PermissionRequest" => true,
        "beforeShellExecution" | "beforeMCPExecution" => source == "cursor",
        _ => false,
    }
}

/// A short "what is it doing" line for a tool call, e.g. `Running  npm test`.
pub fn tool_summary(tool: &str, input: &Value) -> (String, String) {
    let pick = |keys: &[&str]| s(input, keys).unwrap_or_default();
    let file_name = |p: String| p.rsplit('/').next().unwrap_or("").to_string();
    match tool {
        "Bash" | "shell" | "run_shell_command" | "local_shell" | "exec_command" => {
            ("Running".into(), pick(&["command", "cmd", "command_line"]))
        }
        "Read" | "read_file" | "NotebookRead" => ("Reading".into(), file_name(pick(&["file_path", "path", "absolute_path"]))),
        "Edit" | "MultiEdit" | "NotebookEdit" | "replace" | "apply_patch" => {
            ("Editing".into(), file_name(pick(&["file_path", "path", "notebook_path"])))
        }
        "Write" | "write_file" => ("Writing".into(), file_name(pick(&["file_path", "path"]))),
        "Glob" | "glob" | "LS" | "list_directory" => ("Finding".into(), pick(&["pattern", "path"])),
        "Grep" | "grep" | "search_file_content" => ("Searching".into(), pick(&["pattern", "query"])),
        "WebFetch" | "web_fetch" => ("Fetching".into(), pick(&["url"])),
        "WebSearch" | "google_web_search" | "web_search" => ("Searching the web".into(), pick(&["query"])),
        "Task" | "Agent" | "spawn_agent" => ("Delegating".into(), pick(&["description", "subagent_type", "task"])),
        "Skill" => ("Using skill".into(), pick(&["skill", "name"])),
        "AskUserQuestion" => ("Asking".into(), String::new()),
        "ExitPlanMode" => ("Planning".into(), String::new()),
        "EnterPlanMode" => ("Planning".into(), String::new()),
        other => {
            let label = if let Some(rest) = other.strip_prefix("mcp__") { rest.replace("__", " · ") } else { other.to_string() };
            ("Using".into(), label)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn claude_permission_for_a_question() {
        let p = json!({"session_id":"abc","cwd":"/w/app","hook_event_name":"PermissionRequest","tool_name":"AskUserQuestion","tool_input":{"questions":[]}});
        let n = normalize("claude", "PermissionRequest", &p, "x", "");
        assert_eq!(n.kind, Kind::Permission);
        assert_eq!(n.ask, Ask::Question);
        assert_eq!(n.session_id, "abc");
        assert_eq!(n.cwd.as_deref(), Some("/w/app"));
    }

    #[test]
    fn cursor_shell_event() {
        let p = json!({"conversation_id":"c1","command":"ls -la","workspace_roots":["/w/site"]});
        let n = normalize("cursor", "beforeShellExecution", &p, "x", "");
        assert_eq!(n.kind, Kind::ToolStart);
        assert_eq!(n.session_id, "c1");
        assert_eq!(n.tool.as_deref(), Some("Bash"));
        assert_eq!(n.cwd.as_deref(), Some("/w/site"));
        assert_eq!(tool_summary("Bash", &n.tool_input), ("Running".to_string(), "ls -la".to_string()));
    }

    #[test]
    fn falls_back_when_the_payload_has_no_ids() {
        let n = normalize("kiro", "stop", &json!({}), "kiro-123", "/tmp/x");
        assert_eq!(n.kind, Kind::Done);
        assert_eq!(n.session_id, "kiro-123");
        assert_eq!(n.cwd.as_deref(), Some("/tmp/x"));
    }

    #[test]
    fn events_from_inside_a_subagent_say_which_one() {
        let p = json!({"session_id":"abc","agent_id":"ag-1","agent_type":"Explore","tool_name":"Grep","tool_input":{"pattern":"coupon"}});
        let n = normalize("claude", "PreToolUse", &p, "x", "");
        assert_eq!(n.session_id, "abc");
        assert_eq!(n.agent_id.as_deref(), Some("ag-1"));
        assert_eq!(n.agent_type.as_deref(), Some("Explore"));
        // The main thread carries no subagent id.
        let n = normalize("claude", "PreToolUse", &json!({"session_id":"abc","tool_name":"Grep"}), "x", "");
        assert!(n.agent_id.is_none());
        // A subagent event that names its parent is filed under the parent.
        let p = json!({"conversation_id":"child","parent_conversation_id":"main","subagent_type":"explore","task":"Map the routes"});
        let n = normalize("cursor", "subagentStart", &p, "x", "");
        assert_eq!(n.kind, Kind::SubagentStart);
        assert_eq!(n.session_id, "main");
        assert_eq!(n.agent_task.as_deref(), Some("Map the routes"));
    }

    #[test]
    fn only_decisions_hold_the_agent() {
        assert!(wants_reply("claude", "PermissionRequest"));
        assert!(wants_reply("codex", "PermissionRequest"));
        assert!(wants_reply("cursor", "beforeShellExecution"));
        assert!(!wants_reply("claude", "PreToolUse"));
        assert!(!wants_reply("gemini", "BeforeTool"));
    }
}
