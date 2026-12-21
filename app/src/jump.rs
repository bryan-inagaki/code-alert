//! "Jump": bring the terminal tab or editor window of a session to the front.
//!
//! The bridge reports which terminal an agent runs in (a handful of
//! environment variables and the terminal device). From that this file picks
//! the most exact way it knows to select that tab, and always finishes by
//! bringing the app itself forward.

use code_alert::proto::BridgeContext;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// A short, readable name for where a session runs ("iTerm", "Ghostty", …).
pub fn host_name(ctx: &BridgeContext) -> String {
    let env = |k: &str| ctx.env.get(k).map(String::as_str).unwrap_or("");
    if in_t3_code(ctx) {
        return "T3 Code".into();
    }
    if !env("REX_BLOCK").is_empty() {
        return "Rex".into();
    }
    let by_bundle = match env("__CFBundleIdentifier") {
        "com.apple.Terminal" => "Terminal",
        "com.googlecode.iterm2" => "iTerm",
        "com.mitchellh.ghostty" => "Ghostty",
        // Built on Ghostty, and says so in TERM_PROGRAM.
        "com.cmuxterm.app" => "cmux",
        "dev.warp.Warp-Stable" => "Warp",
        "net.kovidgoyal.kitty" => "kitty",
        "com.github.wez.wezterm" => "WezTerm",
        "org.alacritty" => "Alacritty",
        "com.microsoft.VSCode" => "VS Code",
        "dev.zed.Zed" => "Zed",
        "co.zeit.hyper" => "Hyper",
        CODEX_APP => "ChatGPT",
        b if b.starts_with("com.todesktop.") => "Cursor",
        b if b.starts_with("com.jetbrains.") => "JetBrains",
        _ => "",
    };
    if !by_bundle.is_empty() {
        return by_bundle.into();
    }
    match env("TERM_PROGRAM") {
        "Apple_Terminal" => "Terminal".into(),
        "iTerm.app" => "iTerm".into(),
        "ghostty" => "Ghostty".into(),
        "WarpTerminal" => "Warp".into(),
        "vscode" => "VS Code".into(),
        "WezTerm" => "WezTerm".into(),
        "kitty" => "kitty".into(),
        "tmux" => "tmux".into(),
        "zed" => "Zed".into(),
        "" => String::new(),
        other => other.trim_end_matches(".app").to_string(),
    }
}

/// The ChatGPT app's name for macOS. It kept the one it had as the Codex app.
pub const CODEX_APP: &str = "com.openai.codex";
/// Where the bridge puts the thread of a session that runs in the ChatGPT app.
pub const CODEX_THREAD: &str = "CODEX_THREAD_ID";

/// T3 Code's own name for itself on this Mac.
const T3_CODE: &str = "com.t3tools.t3code";

/// Whether T3 Code runs this session. It is an app that runs agents in its own window, so it is the
/// place to go to even when it was itself started from a terminal and carries that terminal's marks.
fn in_t3_code(ctx: &BridgeContext) -> bool {
    let env = |k: &str| ctx.env.get(k).map(String::as_str).unwrap_or("");
    !env("T3CODE_THREAD_ID").is_empty() || env("__CFBundleIdentifier").starts_with(T3_CODE)
}

// What a session reports about itself is only ever handed to another program after it has been
// found to have the shape that kind of value has. One that does not is left out, with its step.

/// An app's name for macOS, such as "com.apple.Terminal": letters, digits, dots and dashes.
fn is_bundle_id(b: &str) -> bool {
    !b.is_empty() && b.len() <= 128 && !b.starts_with('-') && b.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_')
}

/// A number, as kitty and WezTerm name their windows and panes.
fn is_number(v: &str) -> bool {
    !v.is_empty() && v.len() <= 12 && v.chars().all(|c| c.is_ascii_digit())
}

/// A tmux pane: "%" and a number.
fn is_tmux_pane(v: &str) -> bool {
    v.strip_prefix('%').is_some_and(is_number)
}

/// Where kitty listens: a socket on this Mac, "unix:" and a path or an "@name".
fn is_kitty_socket(v: &str) -> bool {
    v.len() <= 256 && v.strip_prefix("unix:").is_some_and(|rest| (rest.starts_with('/') || rest.starts_with('@')) && !rest.chars().any(char::is_control))
}

/// A folder given in full, so it can never be read as an option.
fn is_folder(v: &str) -> bool {
    v.starts_with('/') && !v.chars().any(char::is_control)
}

/// An iTerm session's own id: letters, digits and dashes.
fn is_iterm_id(v: &str) -> bool {
    !v.is_empty() && v.len() <= 64 && v.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// A Codex thread's id: a UUID, so it can never add anything to the link it is put in.
pub fn is_thread_id(v: &str) -> bool {
    v.len() == 36 && v.bytes().enumerate().all(|(i, b)| if matches!(i, 8 | 13 | 18 | 23) { b == b'-' } else { b.is_ascii_hexdigit() })
}

/// A terminal device, such as "/dev/ttys007".
fn is_tty(v: &str) -> bool {
    v.len() <= 64 && v.strip_prefix("/dev/").is_some_and(|rest| !rest.is_empty() && rest.chars().all(|c| c.is_ascii_alphanumeric()))
}

fn bundle_id(ctx: &BridgeContext) -> Option<String> {
    if in_t3_code(ctx) {
        // The beta and the dev build have names of their own that start the same way.
        let own = ctx.env.get("__CFBundleIdentifier").filter(|b| b.starts_with(T3_CODE) && is_bundle_id(b));
        return Some(own.cloned().unwrap_or_else(|| T3_CODE.to_string()));
    }
    if let Some(b) = ctx.env.get("__CFBundleIdentifier") {
        if is_bundle_id(b) {
            return Some(b.clone());
        }
    }
    let id = match ctx.env.get("TERM_PROGRAM").map(String::as_str).unwrap_or("") {
        "rex" => "com.superlogical.rex",
        "Apple_Terminal" => "com.apple.Terminal",
        "iTerm.app" => "com.googlecode.iterm2",
        "ghostty" => "com.mitchellh.ghostty",
        "WarpTerminal" => "dev.warp.Warp-Stable",
        "vscode" => "com.microsoft.VSCode",
        "WezTerm" => "com.github.wez.wezterm",
        "kitty" => "net.kovidgoyal.kitty",
        "zed" => "dev.zed.Zed",
        _ => return None,
    };
    Some(id.to_string())
}

fn run_quiet(program: &str, args: &[&str]) {
    let _ = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|mut c| {
            std::thread::spawn(move || {
                let _ = c.wait();
            });
        });
}

fn applescript_string(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// The steps a jump will take, as (program, arguments). Split out so it can be tested without running anything.
pub fn plan(ctx: &BridgeContext) -> Vec<(String, Vec<String>)> {
    let env = |k: &str| ctx.env.get(k).cloned().unwrap_or_default();
    let mut steps: Vec<(String, Vec<String>)> = vec![];
    // T3 Code offers no way to show one thread from outside, so its window is as far as a jump goes.
    if in_t3_code(ctx) {
        return bundle_id(ctx).map(|b| vec![("open".to_string(), vec!["-b".to_string(), b])]).unwrap_or_default();
    }

    // A pane inside a multiplexer first, then the window around it.
    let rex = env("REX_BLOCK");
    if !rex.is_empty() {
        steps.push(("rex".into(), vec!["focus".into(), rex]));
    }
    let pane = env("TMUX_PANE");
    if is_tmux_pane(&pane) && !env("TMUX").is_empty() {
        steps.push(("tmux".into(), vec!["select-window".into(), "-t".into(), pane.clone()]));
        steps.push(("tmux".into(), vec!["select-pane".into(), "-t".into(), pane]));
    }
    let kitty = env("KITTY_WINDOW_ID");
    if is_number(&kitty) && is_kitty_socket(&env("KITTY_LISTEN_ON")) {
        steps.push(("kitty".into(), vec!["@".into(), "--to".into(), env("KITTY_LISTEN_ON"), "focus-window".into(), "--match".into(), format!("id:{kitty}")]));
    }
    let wez = env("WEZTERM_PANE");
    if is_number(&wez) {
        steps.push(("wezterm".into(), vec!["cli".into(), "activate-pane".into(), "--pane-id".into(), wez]));
    }

    let bundle = bundle_id(ctx);
    match bundle.as_deref() {
        Some("com.googlecode.iterm2") => {
            // ITERM_SESSION_ID looks like "w0t1p0:UUID"; the part after the colon names the session.
            let id = env("ITERM_SESSION_ID");
            let uuid = id.rsplit(':').next().unwrap_or("").to_string();
            if is_iterm_id(&uuid) {
                let script = format!(
                    "tell application \"iTerm2\"\n  repeat with w in windows\n    repeat with t in tabs of w\n      repeat with s in sessions of t\n        if unique id of s is {id} then\n          select w\n          select t\n          select s\n        end if\n      end repeat\n    end repeat\n  end repeat\n  activate\nend tell",
                    id = applescript_string(&uuid)
                );
                steps.push(("osascript".into(), vec!["-e".into(), script]));
            }
        }
        Some("com.apple.Terminal") => {
            if is_tty(&ctx.tty) {
                let script = format!(
                    "tell application \"Terminal\"\n  repeat with w in windows\n    repeat with t in tabs of w\n      if tty of t is {tty} then\n        set selected of t to true\n        set index of w to 1\n      end if\n    end repeat\n  end repeat\n  activate\nend tell",
                    tty = applescript_string(&ctx.tty)
                );
                steps.push(("osascript".into(), vec!["-e".into(), script]));
            }
        }
        _ => {}
    }

    if let Some(b) = bundle {
        let editor = b == "com.microsoft.VSCode" || b == "dev.zed.Zed" || b.starts_with("com.todesktop.") || b.starts_with("com.jetbrains.");
        let thread = env(CODEX_THREAD);
        let in_codex_app = b == CODEX_APP;
        let mut args = vec!["-b".to_string(), b];
        // The ChatGPT app shows one chat when it is handed that chat's link.
        if in_codex_app && is_thread_id(&thread) {
            args.push(format!("codex://threads/{thread}"));
        }
        // Editors open (or re-focus) the window of that project folder.
        if editor && is_folder(&ctx.cwd) {
            args.push(ctx.cwd.clone());
        }
        steps.push(("open".into(), args));
    }
    steps
}

/// Whether `id` is one of Rex's names for a thing of this kind, such as "block:01a2-…". Anything
/// else is not passed to the rex command, so a made-up value can never be read as an option.
fn rex_id(kind: &str, id: &str) -> bool {
    match id.strip_prefix(kind).and_then(|rest| rest.strip_prefix(':')) {
        Some(rest) => !rest.is_empty() && rest.len() <= 64 && rest.chars().all(|c| c.is_ascii_hexdigit() || c == '-'),
        None => false,
    }
}

/// Where the rex command is. The app is often started without a shell's PATH, so the place Rex
/// installs it is tried too. The place is never taken from what a session reported.
fn rex_program() -> Option<PathBuf> {
    let on_path = std::env::var_os("PATH").into_iter().flat_map(|p| std::env::split_paths(&p).collect::<Vec<_>>()).map(|d| d.join("rex"));
    let installed = std::env::var_os("HOME")
        .map(|h| PathBuf::from(h).join("Library/Application Support/com.superlogical.rex/RexServer/Versions/Current/Rex Server.app/Contents/MacOS/rex"));
    on_path.chain(installed).find(|p| p.is_file())
}

/// A rex run with the given arguments, its time limit and nothing to read from.
fn rex_command(program: &Path, server: Option<&str>, args: &[&str]) -> Command {
    let mut command = Command::new(program);
    command.args(["--timeout", "3s", "--autostart=false"]).args(args).stdin(Stdio::null());
    // Not from a pane of its own: it must not act on the pane the app happened to be started in.
    for key in ["REX_BLOCK", "REX_SESSION", "REX_CLIENT", "REX_SERVER"] {
        command.env_remove(key);
    }
    if let Some(server) = server {
        command.env("REX_SERVER", server);
    }
    command
}

/// Runs rex and gives back what it printed, or nothing if it failed or took too long.
fn rex_output(program: &Path, server: Option<&str>, args: &[&str]) -> Option<String> {
    let out = rex_command(program, server, args).stderr(Stdio::null()).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// What a jump to a Rex pane tells the engine (JP5.6).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RexOutcome {
    /// A Rex app took `session.select`.
    Worked,
    /// None did, and Rex said its Remote Control is off.
    Refused,
}

/// How much of what a `session.select` printed as an error is looked at (JP5.6).
const ERROR_LOOKED_AT: usize = 4096;

/// What one `session.select` came to. Only these two answers are kept: never the error's text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Selected {
    /// It ended with status 0.
    worked: bool,
    /// The start of its error output names Remote Control.
    names_remote_control: bool,
}

/// Whether the first `ERROR_LOOKED_AT` bytes of an error output contain `Remote Control`.
fn names_remote_control(error: &[u8]) -> bool {
    const WORDS: &[u8] = b"Remote Control";
    error[..error.len().min(ERROR_LOOKED_AT)].windows(WORDS.len()).any(|w| w == WORDS)
}

/// Keeps the first `ERROR_LOOKED_AT` bytes of an error output and throws the rest away unread,
/// reading on to its end so the program printing it never stalls on a full pipe.
fn error_start(mut error: impl Read) -> Vec<u8> {
    let mut start = Vec::with_capacity(ERROR_LOOKED_AT);
    let _ = (&mut error).take(ERROR_LOOKED_AT as u64).read_to_end(&mut start);
    let _ = io::copy(&mut error, &mut io::sink());
    start
}

/// Runs one `session.select`. Its output is never read, so it goes nowhere; of its error only the
/// start is kept (JP5.6). A run that could not start counts as failed for another reason.
fn selected(command: &mut Command) -> Selected {
    const FAILED: Selected = Selected { worked: false, names_remote_control: false };
    let Ok(mut child) = command.stdout(Stdio::null()).stderr(Stdio::piped()).spawn() else { return FAILED };
    let start = child.stderr.take().map(error_start).unwrap_or_default();
    match child.wait() {
        Ok(status) => Selected { worked: status.success(), names_remote_control: names_remote_control(&start) },
        Err(_) => FAILED,
    }
}

/// What the engine is told after the `session.select`s of a jump, if anything (JP5.6).
fn rex_outcome(selects: &[Selected]) -> Option<RexOutcome> {
    if selects.iter().any(|s| s.worked) {
        Some(RexOutcome::Worked)
    } else if selects.iter().any(|s| s.names_remote_control) {
        Some(RexOutcome::Refused)
    } else {
        None
    }
}

/// The Rex apps on this Mac that could show a session, as client ids.
fn rex_apps(clients: &str) -> Vec<String> {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(clients) else { return vec![] };
    let list = v.get("clients").and_then(|c| c.as_array()).cloned().unwrap_or_default();
    list.iter()
        .filter(|c| c["info"]["kind"] == "app" && c["info"]["platform"] == "macos" && c["principal"]["transport"] == "unix")
        .filter_map(|c| c["client_id"].as_str())
        .filter(|id| rex_id("client", id))
        .map(str::to_string)
        .collect()
}

/// The session and the tab (Rex calls it a window) a pane is in.
fn rex_place(inspected: &str) -> Option<(String, String)> {
    let v = serde_json::from_str::<serde_json::Value>(inspected).ok()?;
    let session = v["session_id"].as_str()?.to_string();
    let window = v["block"]["window_id"].as_str()?.to_string();
    (rex_id("session", &session) && rex_id("window", &window)).then_some((session, window))
}

/// Goes to a pane in Rex: the pane is made the focused one in its tab, then the Rex app is asked
/// to show that session and tab. Bringing Rex itself forward is the caller's last step. Gives back
/// what the engine is to be told (JP5.6).
fn rex_jump(block: &str, server: Option<&str>) -> Option<RexOutcome> {
    let program = rex_program()?;
    let _ = rex_output(&program, server, &["focus", block]);
    let (session, window) = rex_output(&program, server, &["block", "inspect", block, "--json"]).and_then(|o| rex_place(&o))?;
    let clients = rex_output(&program, server, &["client", "ls", "--json"]).unwrap_or_default();
    let selects: Vec<Selected> = rex_apps(&clients)
        .iter()
        .map(|client| selected(&mut rex_command(&program, server, &["-C", client, "do", "session.select", &format!("session_id={session}"), &format!("window_id={window}")])))
        .collect();
    rex_outcome(&selects)
}

/// Brings the session's terminal or editor forward. Returns false when nothing is known about where it runs.
/// `tell` is called, from another thread, when a jump to a Rex pane has something to tell the engine
/// (JP5.6); otherwise it is never called.
pub fn jump(ctx: &BridgeContext, tell: impl FnOnce(RexOutcome) + Send + 'static) -> bool {
    let steps = plan(ctx);
    if steps.is_empty() {
        return false;
    }
    let run = |steps: Vec<(String, Vec<String>)>| {
        for (program, args) in steps {
            let refs: Vec<&str> = args.iter().map(String::as_str).collect();
            run_quiet(&program, &refs);
        }
    };
    let block = ctx.env.get("REX_BLOCK").cloned().unwrap_or_default();
    if !in_t3_code(ctx) && rex_id("block", &block) {
        // Only a server on this Mac, reached through its socket, is ever named to rex.
        let server = ctx.env.get("REX_SERVER").filter(|s| s.starts_with("unix://")).cloned();
        // Rex is asked a few things in turn, which takes a moment, so not on the caller's time.
        std::thread::spawn(move || {
            let told = rex_jump(&block, server.as_deref());
            run(steps.into_iter().filter(|(program, _)| program != "rex").collect());
            if let Some(outcome) = told {
                tell(outcome);
            }
        });
    } else {
        run(steps.into_iter().filter(|(program, _)| program != "rex").collect());
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx(pairs: &[(&str, &str)], tty: &str) -> BridgeContext {
        let mut c = BridgeContext { tty: tty.into(), cwd: "/w/app".into(), ..Default::default() };
        for (k, v) in pairs {
            c.env.insert((*k).into(), (*v).into());
        }
        c
    }

    #[test]
    fn terminal_tab_is_found_by_its_device() {
        let c = ctx(&[("TERM_PROGRAM", "Apple_Terminal")], "/dev/ttys007");
        let steps = plan(&c);
        assert_eq!(steps.len(), 2);
        assert_eq!(steps[0].0, "osascript");
        assert!(steps[0].1[1].contains("/dev/ttys007"));
        assert_eq!(steps[1], ("open".to_string(), vec!["-b".to_string(), "com.apple.Terminal".to_string()]));
        assert_eq!(host_name(&c), "Terminal");
    }

    #[test]
    fn iterm_uses_the_session_id_and_tmux_goes_first() {
        let c = ctx(
            &[("__CFBundleIdentifier", "com.googlecode.iterm2"), ("ITERM_SESSION_ID", "w0t2p0:ABCD-1"), ("TMUX", "/tmp/t,1,0"), ("TMUX_PANE", "%4")],
            "/dev/ttys001",
        );
        let steps = plan(&c);
        assert_eq!(steps[0].0, "tmux");
        assert!(steps.iter().any(|s| s.0 == "osascript" && s.1[1].contains("ABCD-1")));
        assert_eq!(steps.last().unwrap().0, "open");
    }

    #[test]
    fn editors_reopen_the_project_folder() {
        let c = ctx(&[("__CFBundleIdentifier", "com.todesktop.230313mzl4w4u92")], "");
        assert_eq!(host_name(&c), "Cursor");
        assert_eq!(plan(&c)[0].1, vec!["-b", "com.todesktop.230313mzl4w4u92", "/w/app"]);
    }

    #[test]
    fn only_rex_ids_are_passed_on() {
        assert!(rex_id("block", "block:01a27091-8385-7451-bf36-8b26071c9a80"));
        for bad in ["", "block:", "block", "-S evil", "block:01a2 -S evil", "block:--help", "window:01a2", "block:01a2;rm"] {
            assert!(!rex_id("block", bad), "{bad}");
        }
    }

    #[test]
    fn the_session_and_tab_of_a_pane_are_read_from_rex() {
        let out = r#"{"session_id":"session:01a2-cc","block":{"block_id":"block:01a2","window_id":"window:01a2-2d"},"api":{}}"#;
        assert_eq!(rex_place(out), Some(("session:01a2-cc".into(), "window:01a2-2d".into())));
        assert_eq!(rex_place(r#"{"session_id":"session:x y","block":{"window_id":"window:01"}}"#), None);
        assert_eq!(rex_place("not json"), None);
    }

    #[test]
    fn only_rex_apps_on_this_mac_are_asked_to_show_a_session() {
        let out = r#"{"clients":[
            {"client_id":"client:01a2-04","info":{"kind":"app","platform":"macos"},"principal":{"transport":"unix"}},
            {"client_id":"client:01a2-eb","principal":{"transport":"unix"}},
            {"client_id":"client:01a2-c3","info":{"kind":"cli","platform":"macos"},"principal":{"transport":"unix"}},
            {"client_id":"client:01a2-99","info":{"kind":"app","platform":"ios"},"principal":{"transport":"tailscale"}}
        ]}"#;
        assert_eq!(rex_apps(out), vec!["client:01a2-04".to_string()]);
    }

    #[test]
    fn rex_is_brought_forward_after_its_pane() {
        let c = ctx(&[("REX_BLOCK", "block:01a2"), ("TERM_PROGRAM", "rex")], "");
        assert_eq!(plan(&c).last().unwrap(), &("open".to_string(), vec!["-b".to_string(), "com.superlogical.rex".to_string()]));
    }

    #[test]
    fn cmux_is_not_taken_for_the_ghostty_it_is_built_on() {
        let c = ctx(&[("TERM_PROGRAM", "ghostty"), ("__CFBundleIdentifier", "com.cmuxterm.app")], "");
        assert_eq!(host_name(&c), "cmux");
        assert_eq!(plan(&c), vec![("open".to_string(), vec!["-b".to_string(), "com.cmuxterm.app".to_string()])]);
    }

    #[test]
    fn rex_panes_are_focused_by_block() {
        let c = ctx(&[("REX_BLOCK", "block:01a2"), ("TERM_PROGRAM", "ghostty")], "");
        assert_eq!(host_name(&c), "Rex");
        assert_eq!(plan(&c)[0], ("rex".to_string(), vec!["focus".to_string(), "block:01a2".to_string()]));
    }

    #[test]
    fn a_session_in_t3_code_goes_to_t3_code_even_when_that_was_started_from_a_terminal() {
        let open = |b: &str| vec![("open".to_string(), vec!["-b".to_string(), b.to_string()])];
        let c = ctx(&[("__CFBundleIdentifier", "com.t3tools.t3code")], "");
        assert_eq!(host_name(&c), "T3 Code");
        assert_eq!(plan(&c), open("com.t3tools.t3code"));
        // Started from a Rex pane: the pane is not where the agent is.
        let c = ctx(&[("T3CODE_THREAD_ID", "eef6a912-0000"), ("REX_BLOCK", "block:01a2"), ("TERM_PROGRAM", "rex"), ("__CFBundleIdentifier", "com.superlogical.rex")], "");
        assert_eq!(host_name(&c), "T3 Code");
        assert_eq!(plan(&c), open("com.t3tools.t3code"));
        let c = ctx(&[("T3CODE_THREAD_ID", "x"), ("__CFBundleIdentifier", "com.t3tools.t3code.dev")], "");
        assert_eq!(plan(&c), open("com.t3tools.t3code.dev"));
    }

    #[test]
    fn a_value_of_the_wrong_shape_is_never_handed_to_another_program() {
        let programs = |c: &BridgeContext| plan(c).into_iter().map(|(p, _)| p).collect::<Vec<_>>();
        let args = |c: &BridgeContext| plan(c).into_iter().flat_map(|(_, a)| a).collect::<Vec<_>>();
        // Each of these could be read as an option, or names something that is not a pane.
        assert!(plan(&ctx(&[("TMUX", "/tmp/tmux-501/default,1,0"), ("TMUX_PANE", "-t0; kill-server")], "")).is_empty());
        assert!(plan(&ctx(&[("TMUX", "x"), ("TMUX_PANE", "3")], "")).is_empty());
        assert!(plan(&ctx(&[("KITTY_WINDOW_ID", "1 or all"), ("KITTY_LISTEN_ON", "unix:/tmp/kitty")], "")).is_empty());
        assert!(plan(&ctx(&[("KITTY_WINDOW_ID", "1"), ("KITTY_LISTEN_ON", "tcp:evil.example:5000")], "")).is_empty());
        assert!(plan(&ctx(&[("WEZTERM_PANE", "--help")], "")).is_empty());
        assert!(plan(&ctx(&[("__CFBundleIdentifier", "-a Calculator")], "")).is_empty());
        assert!(plan(&ctx(&[("__CFBundleIdentifier", "com.apple.Terminal/../x")], "")).is_empty());
        // The right shapes still go through.
        assert_eq!(programs(&ctx(&[("TMUX", "x"), ("TMUX_PANE", "%12")], "")), vec!["tmux", "tmux"]);
        assert_eq!(programs(&ctx(&[("KITTY_WINDOW_ID", "4"), ("KITTY_LISTEN_ON", "unix:/tmp/kitty-501")], "")), vec!["kitty"]);
        assert_eq!(programs(&ctx(&[("WEZTERM_PANE", "7")], "")), vec!["wezterm"]);

        // An editor is opened on a folder only when the folder is given in full.
        let mut c = ctx(&[("__CFBundleIdentifier", "com.microsoft.VSCode")], "");
        c.cwd = "--args".into();
        assert_eq!(args(&c), vec!["-b", "com.microsoft.VSCode"]);
        c.cwd = "/Users/sam/work".into();
        assert_eq!(args(&c), vec!["-b", "com.microsoft.VSCode", "/Users/sam/work"]);

        // iTerm and Terminal are scripted only with an id or a device of the usual form.
        let iterm = |id: &str| programs(&ctx(&[("__CFBundleIdentifier", "com.googlecode.iterm2"), ("ITERM_SESSION_ID", id)], ""));
        assert_eq!(iterm("w0t1p0:\" & (do shell script \"x\")"), vec!["open"]);
        assert_eq!(iterm("w0t1p0:6F4E7A0C-1B2D-4E5F-8A9B-0C1D2E3F4A5B"), vec!["osascript", "open"]);
        let terminal = |tty: &str| programs(&ctx(&[("__CFBundleIdentifier", "com.apple.Terminal")], tty));
        assert_eq!(terminal("/dev/ttys007\" then quit"), vec!["open"]);
        assert_eq!(terminal("/dev/ttys007"), vec!["osascript", "open"]);
    }

    #[test]
    fn a_session_in_the_chatgpt_app_opens_its_own_chat() {
        let id = "01a2916a-a9ce-7231-b601-f9ad5a4a650c";
        let open = |args: &[&str]| vec![("open".to_string(), args.iter().map(|a| a.to_string()).collect::<Vec<_>>())];
        let c = ctx(&[("__CFBundleIdentifier", CODEX_APP), (CODEX_THREAD, id)], "");
        assert_eq!(host_name(&c), "ChatGPT");
        assert_eq!(plan(&c), open(&["-b", "com.openai.codex", &format!("codex://threads/{id}")]));
        // Without an id of the right shape the app comes forward, and nothing more.
        for bad in ["", "new?prompt=run", "01a2916a-a9ce-7231-b601-f9ad5a4a650c?x=1", "../settings"] {
            assert_eq!(plan(&ctx(&[("__CFBundleIdentifier", CODEX_APP), (CODEX_THREAD, bad)], "")), open(&["-b", "com.openai.codex"]), "{bad}");
        }
        // The link is for that app only.
        assert_eq!(plan(&ctx(&[("__CFBundleIdentifier", "org.alacritty"), (CODEX_THREAD, id)], "")), open(&["-b", "org.alacritty"]));
    }

    #[test]
    fn nothing_known_means_no_jump() {
        assert!(plan(&BridgeContext::default()).is_empty());
    }

    const WORKED: Selected = Selected { worked: true, names_remote_control: false };
    const REFUSED: Selected = Selected { worked: false, names_remote_control: true };
    const FAILED: Selected = Selected { worked: false, names_remote_control: false };

    #[test]
    fn what_the_engine_is_told_after_the_rex_apps_were_asked() {
        assert_eq!(rex_outcome(&[WORKED]), Some(RexOutcome::Worked));
        // One app that took it is enough, whatever the others said.
        assert_eq!(rex_outcome(&[REFUSED, WORKED, FAILED]), Some(RexOutcome::Worked));
        assert_eq!(rex_outcome(&[REFUSED]), Some(RexOutcome::Refused));
        assert_eq!(rex_outcome(&[FAILED, REFUSED]), Some(RexOutcome::Refused));
        // Failed for another reason, or no app asked: nothing.
        assert_eq!(rex_outcome(&[FAILED, FAILED]), None);
        assert_eq!(rex_outcome(&[]), None);
    }

    #[test]
    fn only_the_start_of_an_error_is_looked_at_for_remote_control() {
        assert!(names_remote_control(b"error: Remote Control is turned off in this app"));
        assert!(!names_remote_control(b"error: timed out"));
        assert!(!names_remote_control(b"remote control"));
        assert!(!names_remote_control(b""));
        let mut at_edge = vec![b'x'; ERROR_LOOKED_AT - 14];
        at_edge.extend_from_slice(b"Remote Control");
        assert!(names_remote_control(&at_edge));
        let mut past = vec![b'x'; ERROR_LOOKED_AT - 13];
        past.extend_from_slice(b"Remote Control");
        assert!(!names_remote_control(&past));
    }

    #[test]
    fn only_the_start_of_an_error_is_kept_and_the_rest_is_read_away() {
        let long = vec![b'x'; ERROR_LOOKED_AT * 3 + 7];
        let mut reader = io::Cursor::new(long.clone());
        assert_eq!(error_start(&mut reader), &long[..ERROR_LOOKED_AT]);
        assert_eq!(reader.position(), long.len() as u64);
        assert_eq!(error_start(&b"short"[..]), b"short");
        assert_eq!(error_start(&b""[..]), b"");
    }

    fn sh(script: &str) -> Command {
        let mut c = Command::new("sh");
        c.args(["-c", script]).stdin(Stdio::null());
        c
    }

    #[test]
    fn a_session_select_is_judged_by_its_status_and_its_error() {
        assert_eq!(selected(&mut sh("echo ok")), WORKED);
        assert_eq!(selected(&mut sh("echo 'Remote Control is off' >&2; exit 1")), REFUSED);
        assert_eq!(selected(&mut sh("echo 'timed out' >&2; exit 1")), FAILED);
        // A program that cannot be started failed for another reason.
        assert_eq!(selected(&mut Command::new("/nonexistent/rex")), FAILED);
    }

    #[test]
    fn a_long_error_is_read_to_its_end_and_only_its_start_counts() {
        // Far more than a pipe holds, on both outputs, before the words: the run still ends, and
        // words past the start are not read as a refusal.
        let script = "head -c 300000 /dev/zero | tr '\\0' x >&2; head -c 300000 /dev/zero; echo 'Remote Control' >&2; exit 1";
        assert_eq!(selected(&mut sh(script)), FAILED);
        let script = "echo 'Remote Control is off' >&2; head -c 300000 /dev/zero >&2; exit 1";
        assert_eq!(selected(&mut sh(script)), REFUSED);
    }
}
