//! End-to-end checks with the real helper program: a hook message goes in on
//! standard input, crosses the local socket, and the answer comes back out the
//! way the agent expects it.

use code_alert::proto::Reply;
use code_alert::respond::{reply_for, Decision};
use code_alert::server::{Incoming, Server};
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::Duration;

fn socket(tag: &str) -> PathBuf {
    // Socket paths have a short length limit, so keep this one small.
    let dir = std::env::temp_dir().join(format!("ca-{}-{}", tag, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir.join("s.sock")
}

// `CODE_ALERT_SOCKET` is read only by a build with debug assertions, which is what `cargo test`
// makes. Under `cargo test --release` the helper ignores it and these tests cannot pass.
fn bridge(sock: &PathBuf, args: &[&str], input: &str) -> std::process::Child {
    let mut child = Command::new(env!("CARGO_BIN_EXE_code-alert-bridge"))
        .args(args)
        .env("CODE_ALERT_SOCKET", sock)
        .env("TERM_PROGRAM", "TestTerm")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
    child
}

#[test]
fn a_plain_event_arrives_and_the_helper_returns_at_once() {
    let sock = socket("plain");
    let server = Server::start(&sock, Arc::new(|| {})).unwrap();
    let child = bridge(&sock, &["--source", "claude"], r#"{"hook_event_name":"UserPromptSubmit","session_id":"s1","prompt":"hello"}"#);
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    assert!(out.stdout.is_empty());
    match server.rx.recv_timeout(Duration::from_secs(5)).unwrap() {
        Incoming::Message { envelope, .. } => {
            assert_eq!(envelope.source, "claude");
            assert_eq!(envelope.event, "UserPromptSubmit");
            assert_eq!(envelope.payload["prompt"], "hello");
            assert_eq!(envelope.ctx.env.get("TERM_PROGRAM").map(String::as_str), Some("TestTerm"));
            assert!(!envelope.wait);
        }
        _ => panic!("expected a message"),
    }
}

#[test]
fn an_approval_too_large_to_send_whole_still_arrives_and_says_it_was_cut() {
    let sock = socket("big");
    let server = Server::start(&sock, Arc::new(|| {})).unwrap();
    let content = "x".repeat(3 * 1024 * 1024);
    let payload = format!(r#"{{"hook_event_name":"PermissionRequest","session_id":"s1","tool_name":"Write","tool_input":{{"file_path":"/w/a.txt","content":"{content}"}}}}"#);
    let child = bridge(&sock, &["--source", "claude"], &payload);
    let (conn, envelope) = match server.rx.recv_timeout(Duration::from_secs(10)).unwrap() {
        Incoming::Message { conn, envelope } => (conn, envelope),
        _ => panic!("expected a message"),
    };
    assert!(envelope.wait);
    assert_eq!(envelope.event, "PermissionRequest");
    assert_eq!(envelope.payload["tool_input"]["file_path"], "/w/a.txt");
    let kept = envelope.payload["tool_input"]["content"].as_str().unwrap().len();
    assert!(kept < content.len());
    assert_eq!(envelope.ctx.cut as usize, content.len() - kept);
    assert!(server.reply(conn, &Reply::default()));
    assert!(child.wait_with_output().unwrap().status.success());
}

#[test]
fn an_approval_waits_for_the_answer_and_prints_it() {
    let sock = socket("ask");
    let server = Server::start(&sock, Arc::new(|| {})).unwrap();
    let payload = r#"{"hook_event_name":"PermissionRequest","session_id":"s1","tool_name":"Bash","tool_input":{"command":"ls"}}"#;
    let child = bridge(&sock, &["--source", "claude"], payload);
    let (conn, envelope) = match server.rx.recv_timeout(Duration::from_secs(5)).unwrap() {
        Incoming::Message { conn, envelope } => (conn, envelope),
        _ => panic!("expected a message"),
    };
    assert!(envelope.wait);
    let reply = reply_for(&envelope.source, &envelope.event, &envelope.payload, &Decision::Allow);
    assert!(server.reply(conn, &reply));
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    let printed: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(printed["hookSpecificOutput"]["decision"]["behavior"], "allow");
    // Answering twice is not possible.
    assert!(!server.reply(conn, &Reply::default()));
}

#[test]
fn the_app_learns_when_the_agent_stops_waiting() {
    let sock = socket("gone");
    let server = Server::start(&sock, Arc::new(|| {})).unwrap();
    let mut child = bridge(&sock, &["--source", "codex"], r#"{"hook_event_name":"PermissionRequest","session_id":"s9","tool_name":"shell"}"#);
    let conn = match server.rx.recv_timeout(Duration::from_secs(5)).unwrap() {
        Incoming::Message { conn, .. } => conn,
        _ => panic!("expected a message"),
    };
    // The agent gives up on the hook (the person answered in the terminal).
    child.kill().unwrap();
    child.wait().unwrap();
    match server.rx.recv_timeout(Duration::from_secs(5)).unwrap() {
        Incoming::Closed { conn: closed } => assert_eq!(closed, conn),
        _ => panic!("expected the connection to close"),
    }
}

#[test]
fn without_the_app_the_helper_is_silent_and_succeeds() {
    let sock = socket("none");
    let child = bridge(&sock, &["--source", "claude"], r#"{"hook_event_name":"PermissionRequest","session_id":"s1"}"#);
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    assert!(out.stdout.is_empty());
    // Bad input is also never the agent's problem.
    let child = bridge(&sock, &["--source", "claude"], "not json at all");
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    assert!(out.stdout.is_empty());
}

#[test]
fn the_event_name_can_come_from_the_command_line() {
    let sock = socket("arg");
    let server = Server::start(&sock, Arc::new(|| {})).unwrap();
    let child = bridge(&sock, &["--source", "copilot", "--event", "preToolUse"], r#"{"toolName":"bash","toolArgs":"{\"command\":\"ls\"}"}"#);
    assert!(child.wait_with_output().unwrap().status.success());
    match server.rx.recv_timeout(Duration::from_secs(5)).unwrap() {
        Incoming::Message { envelope, .. } => {
            assert_eq!(envelope.event, "preToolUse");
            assert_eq!(envelope.source, "copilot");
        }
        _ => panic!("expected a message"),
    }
}

#[test]
fn a_codex_request_its_own_reviewer_decides_is_not_held() {
    let sock = socket("review");
    let server = Server::start(&sock, Arc::new(|| {})).unwrap();
    let file = sock.with_file_name("rollout-test.jsonl");
    for (reviewer, held) in [("auto_review", false), ("user", true)] {
        let line = format!(r#"{{"type":"turn_context","payload":{{"turn_id":"t1","approval_policy":"on-request","approvals_reviewer":"{reviewer}"}}}}"#);
        std::fs::write(&file, line + "\n").unwrap();
        let payload = format!(
            r#"{{"hook_event_name":"PermissionRequest","session_id":"s1","turn_id":"t1","transcript_path":"{}","tool_name":"Bash","tool_input":{{"command":"ls"}}}}"#,
            file.display()
        );
        let child = bridge(&sock, &["--source", "codex"], &payload);
        let (conn, envelope) = match server.rx.recv_timeout(Duration::from_secs(5)).unwrap() {
            Incoming::Message { conn, envelope } => (conn, envelope),
            _ => panic!("expected a message"),
        };
        assert_eq!((envelope.wait, envelope.ctx.auto_review), (held, !held), "{reviewer}");
        if held {
            assert!(server.reply(conn, &Reply::default()));
        }
        let out = child.wait_with_output().unwrap();
        assert!(out.status.success() && out.stdout.is_empty());
    }
}
