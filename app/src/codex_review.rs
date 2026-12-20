//! Who decides a Codex request: the person, or Codex's own automatic reviewer.
//!
//! Codex runs its permission hook first and only then asks its reviewer ("Approve for me"), and the
//! hook message does not say that a reviewer is there. Codex does write it in the session's own
//! file: a `turn_context` line at the start of each turn, and a `thread_settings_applied` line when
//! a setting changes. The bridge looks there, so that the panel does not ask the person for an
//! answer nobody wants from them, and does not hold up the reviewer by waiting for one.
//!
//! Any doubt means the person is asked, as before.

use serde_json::Value;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::time::{Duration, Instant};

/// How much is read at a time, from the end of the file backwards.
const CHUNK: usize = 1024 * 1024;
/// How far back to look. One turn with many pictures in it can take up tens of megabytes.
const MAX_BACK: u64 = 256 * 1024 * 1024;
/// How long to look. The agent is waiting meanwhile.
const MAX_TIME: Duration = Duration::from_millis(500);
/// In every line that says who reviews. Inside a text the quotes are escaped, so it does not match.
const MARK: &[u8] = b"\"approvals_reviewer\"";

/// Whether Codex's reviewer, and not the person, decides this request.
pub fn decides(source: &str, event: &str, payload: &Value) -> bool {
    if source != "codex" || event != "PermissionRequest" {
        return false;
    }
    let get = |k: &str| payload.get(k).and_then(Value::as_str).filter(|t| !t.is_empty());
    let (Some(path), Some(turn)) = (get("transcript_path"), get("turn_id")) else { return false };
    turn_is_reviewed(Path::new(path), turn, CHUNK).unwrap_or(false)
}

/// What one line of the file says.
enum Says {
    Nothing,
    /// This turn's own line, and whether it names the reviewer.
    Turn(bool),
    /// A change of settings, and whether it names the reviewer.
    Settings(bool),
}

/// Codex hands a request to its reviewer only under these two policies; under any other it asks
/// the person, whatever the reviewer is set to.
fn reviewer_set(v: &Value) -> bool {
    let reviewer = matches!(v.get("approvals_reviewer").and_then(Value::as_str), Some("auto_review" | "guardian_subagent"));
    let policy = v.get("approval_policy");
    let asks = policy.and_then(Value::as_str) == Some("on-request") || policy.map(|p| p.get("granular").is_some()).unwrap_or(false);
    reviewer && asks
}

fn read_line(line: &[u8], turn: &str) -> Says {
    if !line.windows(MARK.len()).any(|w| w == MARK) {
        return Says::Nothing;
    }
    let Ok(v) = serde_json::from_slice::<Value>(line) else { return Says::Nothing };
    let Some(p) = v.get("payload") else { return Says::Nothing };
    match v.get("type").and_then(Value::as_str) {
        Some("turn_context") if p.get("turn_id").and_then(Value::as_str) == Some(turn) => Says::Turn(reviewer_set(p)),
        Some("event_msg") if p.get("type").and_then(Value::as_str) == Some("thread_settings_applied") => {
            Says::Settings(p.get("thread_settings").map(reviewer_set).unwrap_or(false))
        }
        _ => Says::Nothing,
    }
}

/// Reads the file from its end back to the turn's own line. True only when that line names the
/// reviewer and no later change of settings takes it away. `None` when the line was not found.
fn turn_is_reviewed(path: &Path, turn: &str, chunk: usize) -> Option<bool> {
    let name = path.file_name()?.to_str()?;
    // Only a plain file: opening a pipe that nobody writes to would wait for ever.
    if !name.starts_with("rollout-") || !name.ends_with(".jsonl") || !std::fs::metadata(path).ok()?.is_file() {
        return None;
    }
    let began = Instant::now();
    let mut file = File::open(path).ok()?;
    let end = file.metadata().ok()?.len();
    let mut at = end;
    // The start of the line that the last chunk began in the middle of, in pieces, last piece first.
    let mut rest: Vec<Vec<u8>> = vec![];
    let whole = |head: &[u8], rest: &mut Vec<Vec<u8>>| {
        let mut line = head.to_vec();
        rest.drain(..).rev().for_each(|piece| line.extend(piece));
        line
    };
    while at > 0 {
        if end - at >= MAX_BACK || began.elapsed() > MAX_TIME {
            return None;
        }
        let take = at.min(chunk as u64);
        at -= take;
        let mut buf = vec![0; take as usize];
        file.seek(SeekFrom::Start(at)).ok()?;
        file.read_exact(&mut buf).ok()?;
        while let Some(cut) = buf.iter().rposition(|b| *b == b'\n') {
            let line = whole(&buf[cut + 1..], &mut rest);
            buf.truncate(cut);
            match read_line(&line, turn) {
                Says::Turn(yes) => return Some(yes),
                Says::Settings(false) => return Some(false),
                Says::Settings(true) | Says::Nothing => {}
            }
        }
        rest.push(buf);
    }
    match read_line(&whole(&[], &mut rest), turn) {
        Says::Turn(yes) => Some(yes),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::path::PathBuf;

    fn turn(id: &str, reviewer: &str, policy: Value) -> String {
        json!({"type": "turn_context", "payload": {"turn_id": id, "approval_policy": policy, "approvals_reviewer": reviewer}}).to_string()
    }
    fn settings(reviewer: &str) -> String {
        json!({"type": "event_msg", "payload": {"type": "thread_settings_applied",
            "thread_settings": {"approval_policy": "on-request", "approvals_reviewer": reviewer}}})
        .to_string()
    }
    fn file(tag: &str, lines: &[String]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ca-review-{}-{}", tag, std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("rollout-test.jsonl");
        std::fs::write(&path, lines.join("\n") + "\n").unwrap();
        path
    }
    fn ask(path: &Path, turn: &str) -> bool {
        decides("codex", "PermissionRequest", &json!({"transcript_path": path, "turn_id": turn}))
    }

    #[test]
    fn the_reviewer_decides_only_when_the_turn_says_so() {
        let on = || json!("on-request");
        for (i, (reviewer, policy, want)) in [
            ("auto_review", on(), true),
            ("guardian_subagent", on(), true),
            ("auto_review", json!({"granular": {"sandbox_approval": true}}), true),
            ("user", on(), false),
            ("something_new", on(), false),
            ("auto_review", json!("untrusted"), false),
            ("auto_review", json!("never"), false),
        ]
        .into_iter()
        .enumerate()
        {
            let path = file(&format!("says-{i}"), &[settings(reviewer), turn("t1", reviewer, policy), "{\"type\":\"other\"}".into()]);
            assert_eq!(ask(&path, "t1"), want, "case {i}");
        }
    }

    #[test]
    fn any_doubt_asks_the_person() {
        let path = file("doubt", &[turn("t1", "auto_review", json!("on-request"))]);
        assert!(ask(&path, "t1"));
        assert!(!ask(&path, "t2"), "another turn");
        assert!(!ask(&path.with_file_name("rollout-gone.jsonl"), "t1"), "no file");
        assert!(!ask(path.parent().unwrap(), "t1"), "a folder");
        let other = path.with_file_name("notes.jsonl");
        std::fs::copy(&path, &other).unwrap();
        assert!(!ask(&other, "t1"), "not a session file");
        assert!(!decides("codex", "PermissionRequest", &json!({"transcript_path": path})), "no turn");
        assert!(!decides("codex", "PermissionRequest", &json!({"turn_id": "t1", "transcript_path": null})), "no path");
        assert!(!decides("claude", "PermissionRequest", &json!({"transcript_path": path, "turn_id": "t1"})), "another agent");
    }

    #[test]
    fn a_change_in_the_middle_of_a_turn_can_only_bring_the_person_back() {
        let auto = || turn("t1", "auto_review", json!("on-request"));
        assert!(!ask(&file("off", &[auto(), settings("user")]), "t1"));
        assert!(ask(&file("same", &[auto(), settings("auto_review")]), "t1"));
        assert!(!ask(&file("on", &[turn("t1", "user", json!("on-request")), settings("auto_review")]), "t1"));
    }

    #[test]
    fn text_in_the_session_that_looks_like_a_setting_is_not_one() {
        let said = json!({"type": "response_item", "payload": {"type": "message", "text": turn("t1", "auto_review", json!("on-request"))}}).to_string();
        let nested = json!({"type": "response_item", "payload": {"turn_id": "t1", "approval_policy": "on-request", "approvals_reviewer": "auto_review"}}).to_string();
        assert!(!ask(&file("said", &[turn("t1", "user", json!("on-request")), said, nested]), "t1"));
    }

    #[test]
    fn lines_are_put_together_across_chunks_of_any_size() {
        let long = json!({"type": "other", "text": "é".repeat(700)}).to_string();
        let path = file("chunks", &[turn("t1", "auto_review", json!("on-request")), long.clone(), turn("t2", "user", json!("on-request")), long]);
        for chunk in [1, 7, 64, 300, 1000, 100_000] {
            assert_eq!(turn_is_reviewed(&path, "t1", chunk), Some(true), "{chunk}");
            assert_eq!(turn_is_reviewed(&path, "t2", chunk), Some(false), "{chunk}");
            assert_eq!(turn_is_reviewed(&path, "t3", chunk), None, "{chunk}");
        }
    }
}
