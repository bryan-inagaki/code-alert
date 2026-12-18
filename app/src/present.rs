//! The words and small decisions every front end shares: what a request is for, which sessions get a
//! full card, how a reply reads without its Markdown.

use crate::agents;
use crate::model::{one_line, Pending, Phase, Session};
use std::time::{Duration, Instant};

/// Most subagent rows a session card shows before it sums up the rest.
pub const SUBAGENT_ROWS: usize = 4;

/// How long ago, for a small tag: "<1m", "5m", "3h", "2d".
pub fn ago(secs: u64) -> String {
    match secs {
        0..=59 => "<1m".into(),
        60..=3599 => format!("{}m", secs / 60),
        3600..=86399 => format!("{}h", secs / 3600),
        _ => format!("{}d", secs / 86400),
    }
}

/// "48s", "5m", "1h 12m".
pub fn elapsed(secs: u64) -> String {
    if secs < 60 {
        format!("{secs}s")
    } else if secs < 3600 {
        format!("{}m", secs / 60)
    } else {
        format!("{}h {}m", secs / 3600, (secs % 3600) / 60)
    }
}

/// The collected answers once every question has one.
pub fn gather_answers(p: &Pending) -> Option<Vec<(String, String)>> {
    let mut out = vec![];
    for (i, q) in p.questions.iter().enumerate() {
        let typed = p.typed.get(i).map(|t| t.trim()).unwrap_or("");
        let mut parts: Vec<String> = p.picked.get(i).map(|v| v.iter().filter_map(|&c| q.choices.get(c)).map(|c| c.label.clone()).collect()).unwrap_or_default();
        if !typed.is_empty() {
            parts.push(typed.to_string());
        }
        if parts.is_empty() {
            return None;
        }
        out.push((q.text.clone(), parts.join(", ")));
    }
    Some(out)
}

/// "run a command", "edit a file": what an approval is for, in plain words.
pub fn request_phrase(tool: &str) -> String {
    match tool {
        "Bash" | "shell" | "run_shell_command" | "local_shell" | "exec_command" => "run a command".into(),
        "Edit" | "MultiEdit" | "NotebookEdit" | "replace" | "apply_patch" => "edit a file".into(),
        "Write" | "write_file" => "create a file".into(),
        "Read" | "read_file" => "read a file".into(),
        "WebFetch" | "web_fetch" => "open a web page".into(),
        "WebSearch" | "web_search" | "google_web_search" => "search the web".into(),
        "Task" | "Agent" => "start a helper agent".into(),
        "MCP" => "use a connected tool".into(),
        other => match other.strip_prefix("mcp__") {
            Some(rest) => format!("use {}", rest.replace("__", " · ")),
            None => format!("use {other}"),
        },
    }
}

/// How the subagent box splits `running` and `finished` subagents into rows: running ones first, then the
/// latest finished ones. Returns how many of each get a row.
pub fn subagent_split(running: usize, finished: usize) -> (usize, usize) {
    let r = running.min(SUBAGENT_ROWS);
    (r, finished.min(SUBAGENT_ROWS - r))
}

/// The agent's name without the words every other one shares: "Claude", "Gemini".
pub fn agent_name(source: &str) -> String {
    agents::display(source).0.trim_end_matches(" Code").trim_end_matches(" CLI").to_string()
}

/// The first lines of a reply as plain text: no Markdown marks, links by their words.
pub fn plain_reply(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(open) = rest.find('[') {
        let link = rest[open..].find("](").and_then(|m| rest[open + m..].find(')').map(|e| (open + m, open + m + e)));
        match link {
            Some((mid, end)) if !rest[open + 1..mid].contains(['[', '\n']) => {
                out.push_str(&rest[..open]);
                out.push_str(&rest[open + 1..mid]);
                rest = &rest[end + 1..];
            }
            _ => {
                out.push_str(&rest[..=open]);
                rest = &rest[open + 1..];
            }
        }
    }
    out.push_str(rest);
    let lines: Vec<&str> = out.lines().map(|l| l.trim().trim_start_matches('#').trim_start()).filter(|l| !l.is_empty()).take(3).collect();
    one_line(&lines.join(" ").replace("**", "").replace('`', ""), 400)
}

/// Sessions quiet for longer than this take one line.
pub const RECENT: Duration = Duration::from_secs(60 * 60);

/// Whether a session shows its prompt and reply, or takes one line: those at work, heard from within the
/// hour, in need of the person or failed unseen do, and the first in the list always does.
pub fn gets_full_card(s: &Session, first: bool, now: Instant) -> bool {
    first
        || s.pending.is_some()
        || s.phase.needs_person()
        || s.phase.working()
        || (s.phase == Phase::Failed && s.unread)
        || now.saturating_duration_since(s.updated) < RECENT
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{demo_store, Phase, Store};
    use crate::settings::Settings;
    use std::time::Duration;

    #[test]
    fn a_quiet_session_takes_one_line_unless_it_is_first_or_matters() {
        let now = Instant::now();
        let later = now + Duration::from_secs(2 * 3600);
        let mut s = demo_store(now).sessions[0].clone();
        assert!(gets_full_card(&s, false, later), "it is asking");
        s.pending = None;
        s.phase = Phase::Tool;
        assert!(gets_full_card(&s, false, later), "it is at work");
        s.phase = Phase::Failed;
        s.unread = true;
        assert!(gets_full_card(&s, false, later), "it failed and nobody looked");
        s.unread = false;
        assert!(!gets_full_card(&s, false, later));
        assert!(gets_full_card(&s, true, later), "the first always does");
        assert!(gets_full_card(&s, false, now), "heard from just now");
    }

    #[test]
    fn running_subagents_get_the_rows_before_finished_ones() {
        assert_eq!(subagent_split(1, 2), (1, 2));
        assert_eq!(subagent_split(3, 5), (3, 1));
        assert_eq!(subagent_split(9, 5), (4, 0));
    }

    #[test]
    fn a_reply_is_shown_without_its_markdown() {
        assert_eq!(plain_reply("## Done\n\n[PR #3](https://x.y/3) is **merged**, see `main`.\n"), "Done PR #3 is merged, see main.");
        assert_eq!(plain_reply("- [ ] one [two"), "- [ ] one [two");
        assert_eq!(plain_reply("é[é](é)é"), "ééé");
    }

    #[test]
    fn answers_need_every_question_filled() {
        let mut store = Store::default();
        let payload = serde_json::json!({"session_id":"s","tool_name":"AskUserQuestion","tool_input":{"questions":[
            {"question":"Color?","options":[{"label":"Red"},{"label":"Blue"}]},
            {"question":"Size?","multiSelect":true,"options":[{"label":"S"},{"label":"M"}]}]}});
        let env = crate::proto::Envelope { v: 1, source: "claude".into(), event: "PermissionRequest".into(), payload, ctx: Default::default(), wait: true };
        store.apply(&env, 1, &Settings::default(), Instant::now());
        let p = store.sessions[0].pending.as_mut().unwrap();
        assert!(gather_answers(p).is_none());
        p.picked[0] = vec![1];
        p.picked[1] = vec![0, 1];
        p.typed[1] = "XL".into();
        assert_eq!(gather_answers(p).unwrap(), vec![("Color?".to_string(), "Blue".to_string()), ("Size?".to_string(), "S, M, XL".to_string())]);
    }
}
