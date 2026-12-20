//! The message the bridge helper sends to the app, and the answer it gets back.
//!
//! One connection carries one message: a single line of JSON, then (only when
//! `wait` is true) a single line of JSON back. If the app goes away the
//! connection closes and the bridge exits quietly, so the agent carries on
//! exactly as if Code Alert was not installed.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const WIRE_VERSION: u32 = 1;

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct BridgeContext {
    /// Folder the hook was started in.
    #[serde(default)]
    pub cwd: String,
    /// Terminal device of the agent, for example `/dev/ttys004`.
    #[serde(default)]
    pub tty: String,
    /// Process id of the bridge's parent (the agent or its shell).
    #[serde(default)]
    pub ppid: u32,
    /// A few environment variables that say which terminal the agent runs in.
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    /// How many characters the bridge cut out of a hook message too large to send whole. The
    /// request is then one the person has not seen in full.
    #[serde(default)]
    pub cut: u64,
    /// The agent's own automatic reviewer decides this request, so nobody is to be asked.
    #[serde(default)]
    pub auto_review: bool,
}

/// Shortens the longest texts in `payload` until it takes at most `limit` bytes as JSON, and says
/// how many characters were cut. Names and short values, which say what the message is, are kept.
pub fn shrink(payload: &mut serde_json::Value, limit: usize) -> u64 {
    fn cut(v: &mut serde_json::Value, most: usize, gone: &mut u64) {
        match v {
            serde_json::Value::String(s) => {
                let total = s.chars().count();
                if total > most {
                    *s = s.chars().take(most).collect();
                    *gone += (total - most) as u64;
                }
            }
            serde_json::Value::Array(a) => a.iter_mut().for_each(|x| cut(x, most, gone)),
            serde_json::Value::Object(o) => o.values_mut().for_each(|x| cut(x, most, gone)),
            _ => {}
        }
    }
    let size = |v: &serde_json::Value| serde_json::to_string(v).map(|s| s.len()).unwrap_or(usize::MAX);
    let mut gone = 0;
    let mut most = 262_144;
    while size(payload) > limit && most >= 16 {
        cut(payload, most, &mut gone);
        most /= 4;
    }
    gone
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Envelope {
    pub v: u32,
    /// Agent id, as given by `--source`.
    pub source: String,
    /// Event name in the agent's own spelling.
    pub event: String,
    /// The hook payload exactly as the agent sent it.
    pub payload: serde_json::Value,
    #[serde(default)]
    pub ctx: BridgeContext,
    /// True when the bridge keeps the connection open for an answer.
    #[serde(default)]
    pub wait: bool,
}

/// What the bridge should print for the agent and how it should exit.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Reply {
    #[serde(default)]
    pub stdout: String,
    #[serde(default)]
    pub exit_code: i32,
}

/// Environment variables the bridge passes along. They only identify the
/// terminal or editor, so the app can bring the right window forward.
pub const ENV_KEYS: &[&str] = &[
    "TERM_PROGRAM",
    "TERM_SESSION_ID",
    "ITERM_SESSION_ID",
    "__CFBundleIdentifier",
    "TMUX",
    "TMUX_PANE",
    "KITTY_WINDOW_ID",
    "KITTY_LISTEN_ON",
    "WEZTERM_PANE",
    "GHOSTTY_RESOURCES_DIR",
    "WARP_IS_LOCAL_SHELL_SESSION",
    "VSCODE_INJECTION",
    "CURSOR_TRACE_ID",
    "ZED_TERM",
    "REX_BLOCK",
    "REX_SERVER",
    "T3CODE_THREAD_ID",
    "SSH_CONNECTION",
];

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_message_too_large_to_send_keeps_what_says_what_it_is() {
        let mut small = json!({"hook_event_name": "PermissionRequest", "tool_input": {"command": "ls"}});
        assert_eq!(shrink(&mut small, 1000), 0);
        assert_eq!(small["tool_input"]["command"], "ls");

        let mut big = json!({"hook_event_name": "PermissionRequest", "session_id": "s1", "tool_name": "Write",
            "tool_input": {"file_path": "/w/a.txt", "content": "x".repeat(3_000_000)}, "notes": ["y".repeat(900_000), "short"]});
        let gone = shrink(&mut big, 1_000_000);
        assert!(serde_json::to_string(&big).unwrap().len() <= 1_000_000);
        assert_eq!(big["session_id"], "s1");
        assert_eq!(big["tool_name"], "Write");
        assert_eq!(big["tool_input"]["file_path"], "/w/a.txt");
        assert_eq!(big["notes"][1], "short");
        let left = big["tool_input"]["content"].as_str().unwrap().len() + big["notes"][0].as_str().unwrap().len();
        assert_eq!(gone as usize, 3_900_000 - left);
    }
}
