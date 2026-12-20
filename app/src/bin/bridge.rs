//! code-alert-bridge: the small helper every hook entry starts.
//!
//! It reads the agent's hook message from standard input, adds a few facts
//! about where it runs (folder, terminal), and hands the lot to the app over
//! a local socket. For events that need a decision it waits for the app's
//! answer and prints it for the agent.
//!
//! The one rule above all others: never get in the agent's way. Any problem
//! (app not running, bad input, broken pipe) ends with exit code 0 and no
//! output, which every agent treats as "no opinion".

use code_alert::normalize::wants_reply;
use code_alert::paths;
use code_alert::proto::{BridgeContext, Envelope, Reply, ENV_KEYS, WIRE_VERSION};
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::time::Duration;

/// Largest hook message forwarded whole (2 MB). A bigger one has its longest texts cut, and says
/// so, so that the request still reaches the panel but cannot be allowed there unseen.
const MAX_INPUT: usize = 2 * 1024 * 1024;
/// Largest hook message read at all (64 MB). Past this nothing is sent and the agent asks by itself.
const MAX_READ: u64 = 64 * 1024 * 1024;

fn arg_value(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned()
}

fn tty_name() -> String {
    // The hook's own stdin and stdout are pipes, so look at stderr first and
    // then at the controlling terminal.
    for fd in [2, 0, 1] {
        unsafe {
            let p = libc::ttyname(fd);
            if !p.is_null() {
                return std::ffi::CStr::from_ptr(p).to_string_lossy().into_owned();
            }
        }
    }
    String::new()
}

fn event_name(payload: &serde_json::Value) -> Option<String> {
    for key in ["hook_event_name", "hookEventName", "event", "agent_action_name", "type"] {
        if let Some(s) = payload.get(key).and_then(|v| v.as_str()) {
            if !s.is_empty() {
                return Some(s.to_string());
            }
        }
    }
    None
}

fn run() -> Option<Reply> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--version") {
        println!("code-alert-bridge {}", env!("CARGO_PKG_VERSION"));
        return None;
    }
    let source = arg_value(&args, "--source")?;

    let mut raw = String::new();
    std::io::stdin().take(MAX_READ).read_to_string(&mut raw).ok()?;
    let mut payload: serde_json::Value = if raw.trim().is_empty() {
        serde_json::Value::Object(Default::default())
    } else {
        serde_json::from_str(&raw).ok()?
    };
    let cut = if raw.len() > MAX_INPUT { code_alert::proto::shrink(&mut payload, MAX_INPUT) } else { 0 };
    // Still too large with its long texts cut (a great many small values, say): nothing is sent,
    // and the agent asks by itself, as it does when the app is not running.
    if raw.len() > MAX_INPUT && serde_json::to_string(&payload).map(|s| s.len() > MAX_INPUT).unwrap_or(true) {
        return None;
    }
    drop(raw);

    let event = arg_value(&args, "--event").or_else(|| event_name(&payload))?;

    let mut ctx = BridgeContext {
        cwd: std::env::current_dir().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default(),
        tty: tty_name(),
        ppid: unsafe { libc::getppid() } as u32,
        cut,
        ..Default::default()
    };
    for key in ENV_KEYS {
        if let Ok(v) = std::env::var(key) {
            if !v.is_empty() {
                ctx.env.insert((*key).to_string(), v);
            }
        }
    }

    code_alert::shared_server::correct_context(&source, &mut ctx, &payload);

    ctx.auto_review = code_alert::codex_review::decides(&source, &event, &payload);

    // The agent's reviewer starts only once this helper is done, so it does not wait.
    let wait = wants_reply(&source, &event) && !ctx.auto_review;
    let envelope = Envelope { v: WIRE_VERSION, source, event, payload, ctx, wait };

    // No home folder, no socket: the agent goes on as if the app were not running.
    let socket = paths::socket_path(&paths::real_home()?);
    let mut stream = UnixStream::connect(socket).ok()?;
    stream.set_write_timeout(Some(Duration::from_secs(2))).ok();
    let mut line = serde_json::to_string(&envelope).ok()?;
    line.push('\n');
    stream.write_all(line.as_bytes()).ok()?;
    stream.flush().ok();
    if !wait {
        return None;
    }

    // Wait for the person. The agent's own hook timeout is the upper limit;
    // if the agent gives up first it stops this process and the app sees the
    // connection close.
    let mut answer = String::new();
    BufReader::new(stream).read_line(&mut answer).ok()?;
    serde_json::from_str::<Reply>(answer.trim()).ok()
}

fn main() {
    let code = match run() {
        Some(reply) => {
            if !reply.stdout.is_empty() {
                let out = std::io::stdout();
                let mut out = out.lock();
                let _ = out.write_all(reply.stdout.as_bytes());
                let _ = out.write_all(b"\n");
                let _ = out.flush();
            }
            reply.exit_code
        }
        None => 0,
    };
    std::process::exit(code);
}
