//! Where a Codex session really runs.
//!
//! Codex can keep one server in the background that runs the sessions of every Codex window, and
//! their hooks with them. What such a hook finds in its environment says where that server was first
//! started, which may be another terminal, or a pane long gone. So for a hook run by a shared server
//! the bridge looks for the Codex window the session is in, and reports that window's terminal.
//! When it cannot tell which window that is, it reports none: no name is better than a wrong one.
//!
//! The ChatGPT app runs Codex too, with a server of its own that is not told which app it belongs
//! to. So a hook with that app among its parents reports the app, and the thread to open in it.

use crate::jump::{is_thread_id, CODEX_APP, CODEX_THREAD};
use crate::proto::{BridgeContext, ENV_KEYS};
use serde_json::Value;
use std::path::Path;

/// What is read about a running program.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Program {
    pub pid: u32,
    pub parent: u32,
    pub args: Vec<String>,
    /// Only the variables named in `ENV_KEYS`.
    pub env: Vec<(String, String)>,
    /// Its terminal device, or empty when it has none.
    pub tty: String,
    pub cwd: String,
    /// When it started, in milliseconds since 1970.
    pub started: u64,
}

/// How long before its session was made a new window can have been opened.
const OPENING: u64 = 15_000;

/// Codex commands that show no window of their own.
const NO_WINDOW: &[&str] = &["app-server", "exec", "e", "exec-server", "mcp", "mcp-server", "remote-control", "review"];

/// Whether this is a Codex server that several windows share. One that an editor runs for itself has
/// no `--listen`, or listens only to the program that started it (`stdio://`), and its environment
/// does say where its sessions are.
fn is_shared_server(p: &Program) -> bool {
    let place = p.args.iter().enumerate().find_map(|(i, a)| match a.strip_prefix("--listen") {
        Some("") => Some(p.args.get(i + 1).map(String::as_str).unwrap_or("")),
        Some(rest) => rest.strip_prefix('='),
        None => None,
    });
    p.args.iter().any(|a| a == "app-server") && place.is_some_and(|v| !v.starts_with("stdio"))
}

/// Whether this is the ChatGPT app, or the Codex app as it was called before. Both have the same
/// name for macOS (`CODEX_APP`).
fn is_codex_app(p: &Program) -> bool {
    p.args.first().is_some_and(|a| a.ends_with("/ChatGPT.app/Contents/MacOS/ChatGPT") || a.ends_with("/Codex.app/Contents/MacOS/Codex"))
}

fn is_window(p: &Program) -> bool {
    !p.tty.is_empty() && !p.args.iter().skip(1).any(|a| NO_WINDOW.contains(&a.as_str()))
}

/// When a session was made, in milliseconds since 1970: its id starts with the time (UUID version 7).
fn made_at(session: &str) -> Option<u64> {
    if !is_thread_id(session) || session.as_bytes()[14] != b'7' {
        return None;
    }
    u64::from_str_radix(&session[..13].replace('-', ""), 16).ok()
}

/// The window a session is in, when exactly one fits.
fn window_of<'a>(programs: &'a [Program], session: &str, cwd: &str) -> Option<&'a Program> {
    fn only<'a>(v: &[&'a Program]) -> Option<&'a Program> {
        if v.len() == 1 { Some(v[0]) } else { None }
    }
    let windows: Vec<&Program> = programs.iter().filter(|p| is_window(p)).collect();
    // One that was told to open this very session.
    let named: Vec<&Program> = windows.iter().copied().filter(|p| !session.is_empty() && p.args.iter().any(|a| a == session)).collect();
    if !named.is_empty() {
        return only(&named);
    }
    // Otherwise one in the session's folder that was not told to open another.
    let here: Vec<&Program> = windows
        .into_iter()
        .filter(|p| !cwd.is_empty() && p.cwd == cwd && !p.args.iter().any(|a| is_thread_id(a)))
        .collect();
    if here.len() < 2 {
        return only(&here);
    }
    // Several: the one opened just before the session was made.
    let made = made_at(session)?;
    only(&here.into_iter().filter(|p| p.started <= made && made - p.started <= OPENING).collect::<Vec<_>>())
}

/// Puts the session's own terminal in `ctx` when a shared server runs this hook, or the ChatGPT app
/// when that does. `hook_parent` is the
/// bridge's parent; `look` reads one program and `all` every Codex program of this person.
fn correct(ctx: &mut BridgeContext, payload: &Value, hook_parent: u32, look: impl Fn(u32) -> Option<Program>, all: impl Fn() -> Vec<Program>) {
    // Between the server and the bridge there can be a shell or two.
    let mut pid = hook_parent;
    let mut shared = false;
    for _ in 0..8 {
        let Some(p) = look(pid).filter(|_| pid > 1) else { break };
        if is_codex_app(&p) {
            // The app may itself have been started from a terminal; that is not where the session is.
            ctx.env.clear();
            ctx.tty.clear();
            ctx.env.insert("__CFBundleIdentifier".into(), CODEX_APP.into());
            if let Some(id) = payload.get("session_id").and_then(Value::as_str).filter(|id| is_thread_id(id)) {
                ctx.env.insert(CODEX_THREAD.into(), id.into());
            }
            return;
        }
        if is_shared_server(&p) {
            shared = true;
            break;
        }
        pid = p.parent;
    }
    if !shared {
        return;
    }
    ctx.env.clear();
    ctx.tty.clear();
    let get = |k: &str| payload.get(k).and_then(Value::as_str).unwrap_or("");
    // The same folder can be reached by two names; a program's own is the one without links.
    let cwd = Path::new(get("cwd")).canonicalize().map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|_| get("cwd").to_string());
    if let Some(w) = window_of(&all(), get("session_id"), &cwd) {
        ctx.tty = w.tty.clone();
        ctx.env.extend(w.env.iter().filter(|(k, v)| ENV_KEYS.contains(&k.as_str()) && !v.is_empty()).cloned());
    }
}

/// See the top of this file. Does nothing for any other agent.
pub fn correct_context(source: &str, ctx: &mut BridgeContext, payload: &Value) {
    if source == "codex" {
        correct(ctx, payload, ctx.ppid, system::program, system::codex_programs);
    }
}

#[cfg(not(target_os = "macos"))]
mod system {
    use super::Program;
    pub fn program(_: u32) -> Option<Program> {
        None
    }
    pub fn codex_programs() -> Vec<Program> {
        vec![]
    }
}

#[cfg(target_os = "macos")]
mod system {
    use super::{Program, ENV_KEYS};
    use std::ffi::{c_void, CStr};
    use std::mem::{size_of, zeroed};

    fn info<T>(pid: u32, flavor: libc::c_int) -> Option<T> {
        let size = size_of::<T>() as libc::c_int;
        // SAFETY: only called with the plain C structs that belong to `flavor`, for which all zeros is
        // a valid value; the kernel writes at most `size` bytes.
        unsafe {
            let mut out: T = zeroed();
            let n = libc::proc_pidinfo(pid as libc::c_int, flavor, 0, &mut out as *mut T as *mut c_void, size);
            (n == size).then_some(out)
        }
    }

    /// The arguments and environment of a program, as macOS hands them out for one's own programs:
    /// a count, the program's path, some zeros, then the arguments and the variables.
    pub fn split(raw: &[u8]) -> Option<(Vec<String>, Vec<(String, String)>)> {
        let count = i32::from_ne_bytes(raw.get(..4)?.try_into().ok()?).max(0) as usize;
        let rest = &raw[4..];
        let path = rest.iter().position(|b| *b == 0)?;
        let start = path + rest[path..].iter().position(|b| *b != 0)?;
        let mut parts = rest[start..].split(|b| *b == 0).map(|p| String::from_utf8_lossy(p).into_owned());
        let args: Vec<String> = parts.by_ref().take(count).collect();
        let env = parts
            .take_while(|p| !p.is_empty())
            .filter_map(|p| p.split_once('=').map(|(k, v)| (k.to_string(), v.to_string())))
            .filter(|(k, _)| ENV_KEYS.contains(&k.as_str()))
            .collect();
        Some((args, env))
    }

    fn args_and_env(pid: u32) -> Option<(Vec<String>, Vec<(String, String)>)> {
        let mut raw = vec![0u8; 1024 * 1024];
        let mut size = raw.len();
        let mut name = [libc::CTL_KERN, libc::KERN_PROCARGS2, pid as libc::c_int];
        // SAFETY: `size` is the length of `raw`, and the kernel sets it to what it wrote.
        let ok = unsafe { libc::sysctl(name.as_mut_ptr(), 3, raw.as_mut_ptr() as *mut c_void, &mut size, std::ptr::null_mut(), 0) };
        if ok != 0 {
            return None;
        }
        split(raw.get(..size)?)
    }

    fn tty(device: u32) -> String {
        extern "C" {
            fn devname(dev: libc::dev_t, kind: libc::mode_t) -> *mut libc::c_char;
        }
        if device == 0 || device == u32::MAX {
            return String::new();
        }
        // SAFETY: the answer is null or a C string that lives until the next call on this thread.
        unsafe {
            let name = devname(device as libc::dev_t, libc::S_IFCHR);
            if name.is_null() { String::new() } else { format!("/dev/{}", CStr::from_ptr(name).to_string_lossy()) }
        }
    }

    pub fn program(pid: u32) -> Option<Program> {
        let basic: libc::proc_bsdinfo = info(pid, libc::PROC_PIDTBSDINFO)?;
        // Never a program of another person on this Mac.
        if basic.pbi_uid != unsafe { libc::getuid() } {
            return None;
        }
        let (args, env) = args_and_env(pid)?;
        let cwd = info::<libc::proc_vnodepathinfo>(pid, libc::PROC_PIDVNODEPATHINFO)
            .map(|v| {
                let path = &v.pvi_cdir.vip_path;
                // SAFETY: the path is a fixed block of bytes inside `v`.
                let bytes = unsafe { std::slice::from_raw_parts(path.as_ptr() as *const u8, std::mem::size_of_val(path)) };
                String::from_utf8_lossy(bytes.split(|b| *b == 0).next().unwrap_or_default()).into_owned()
            })
            .unwrap_or_default();
        let started = basic.pbi_start_tvsec * 1000 + basic.pbi_start_tvusec / 1000;
        Some(Program { pid, parent: basic.pbi_ppid, args, env, tty: tty(basic.e_tdev), cwd, started })
    }

    fn is_codex(pid: libc::c_int) -> bool {
        let mut path = vec![0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
        // SAFETY: the kernel writes at most the length given.
        let n = unsafe { libc::proc_pidpath(pid, path.as_mut_ptr() as *mut c_void, path.len() as u32) };
        let path = String::from_utf8_lossy(&path[..n.max(0) as usize]).into_owned();
        let name = path.rsplit('/').next().unwrap_or_default();
        name == "codex" || name.starts_with("codex-")
    }

    pub fn codex_programs() -> Vec<Program> {
        // SAFETY: the first call only asks how many there are; the second writes at most what is given.
        let pids = unsafe {
            let room = libc::proc_listallpids(std::ptr::null_mut(), 0).max(0) as usize + 64;
            let mut pids = vec![0 as libc::c_int; room];
            let n = libc::proc_listallpids(pids.as_mut_ptr() as *mut c_void, (room * size_of::<libc::c_int>()) as libc::c_int);
            pids.truncate(n.max(0) as usize);
            pids
        };
        pids.into_iter().filter(|p| *p > 1 && is_codex(*p)).filter_map(|p| program(p as u32)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Made 2 seconds after a window of `window` opens.
    const SESSION: &str = "019b34e2-562d-7b62-baf1-9a768187f673";
    const MADE: u64 = 0x019b34e2562d;
    const OTHER: &str = "019b0000-0000-7b62-baf1-9a768187f673";

    fn program(pid: u32, parent: u32, args: &[&str]) -> Program {
        Program { pid, parent, args: args.iter().map(|a| a.to_string()).collect(), ..Default::default() }
    }

    fn window(pid: u32, term: &str, cwd: &str, args: &[&str]) -> Program {
        let env = vec![("TERM_PROGRAM".to_string(), term.to_string()), ("SECRET".to_string(), "x".to_string())];
        Program { env, tty: format!("/dev/ttys{pid:03}"), cwd: cwd.into(), started: MADE - 2000, ..program(pid, 1, args) }
    }

    fn server() -> Program {
        program(50, 1, &["/x/bin/codex", "app-server", "--listen", "unix://", "--managed-daemon"])
    }

    #[test]
    fn a_session_in_the_chatgpt_app_reports_the_app_and_its_thread() {
        let app = |path: &str| program(40, 1, &[path]);
        let chain = |path: &str| {
            let own = program(50, 45, &["/Applications/ChatGPT.app/Contents/Resources/codex-cli/bin/codex", "app-server"]);
            [program(60, 50, &["/bin/zsh", "-lc", "hook"]), own, program(45, 40, &["/x/Codex (Aperitif)", "--type=utility"]), app(path)]
        };
        for path in ["/Applications/ChatGPT.app/Contents/MacOS/ChatGPT", "/Users/sam/Applications/Codex.app/Contents/MacOS/Codex"] {
            let c = reported(&chain(path), &[], SESSION);
            assert_eq!(c.tty, "");
            let env: Vec<_> = c.env.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
            assert_eq!(env, [("CODEX_THREAD_ID", SESSION), ("__CFBundleIdentifier", "com.openai.codex")]);
            // An id of another shape is left out, and the app is still known.
            let c = reported(&chain(path), &[], "../new?prompt=x");
            assert_eq!(c.env.keys().collect::<Vec<_>>(), ["__CFBundleIdentifier"]);
        }
        // Any other app keeps what the hook found in its own environment.
        assert_eq!(term(&reported(&chain("/Applications/Other.app/Contents/MacOS/Other"), &[], SESSION)), "ghostty");
    }

    #[test]
    fn a_server_that_listens_only_to_its_parent_is_not_shared() {
        for (args, shared) in [
            (vec!["codex", "app-server", "--listen", "unix://"], true),
            (vec!["codex", "app-server", "--listen=ws://127.0.0.1:1"], true),
            (vec!["codex", "app-server", "--listen", "stdio://"], false),
            (vec!["codex", "app-server", "--listen=stdio://"], false),
            (vec!["codex", "app-server"], false),
        ] {
            assert_eq!(is_shared_server(&program(50, 1, &args)), shared, "{args:?}");
        }
    }

    /// What is reported for a hook whose own environment says Ghostty.
    fn reported(chain: &[Program], windows: &[Program], session: &str) -> BridgeContext {
        let mut ctx = BridgeContext { tty: "/dev/ttys099".into(), ppid: 60, ..Default::default() };
        ctx.env.insert("TERM_PROGRAM".into(), "ghostty".into());
        let payload = json!({"session_id": session, "cwd": "/no/such/work"});
        correct(&mut ctx, &payload, 60, |pid| chain.iter().find(|p| p.pid == pid).cloned(), || windows.to_vec());
        ctx
    }

    fn term(ctx: &BridgeContext) -> &str {
        ctx.env.get("TERM_PROGRAM").map(String::as_str).unwrap_or("")
    }

    #[test]
    fn a_session_of_a_shared_server_is_in_its_own_window_and_not_where_the_server_started() {
        let chain = [program(60, 50, &["sh", "-c", "hook"]), server()];
        let here = "/no/such/work";
        let c = reported(&chain, &[server(), window(1, "Apple_Terminal", here, &["codex"]), window(2, "rex", "/elsewhere", &["codex"])], SESSION);
        assert_eq!((term(&c), c.tty.as_str()), ("Apple_Terminal", "/dev/ttys001"));
        assert!(!c.env.contains_key("SECRET"), "only the variables that name a terminal");

        // No window in that folder, or only one that shows nothing: no terminal rather than a wrong one.
        let none = |c: &BridgeContext| c.env.is_empty() && c.tty.is_empty();
        assert!(none(&reported(&chain, &[server()], SESSION)));
        assert!(none(&reported(&chain, &[window(2, "rex", "/elsewhere", &["codex"])], SESSION)));
        assert!(none(&reported(&chain, &[window(2, "rex", here, &["codex", "exec", "go"])], SESSION)));
        let no_tty = Program { tty: String::new(), ..window(2, "rex", here, &["codex"]) };
        assert!(none(&reported(&chain, &[no_tty], SESSION)));
    }

    #[test]
    fn of_several_windows_in_one_folder_the_one_that_fits_is_taken_or_none() {
        let chain = [program(60, 50, &["sh"]), server()];
        let here = "/no/such/work";
        let new = window(1, "Apple_Terminal", here, &["codex"]);
        let old = Program { started: MADE - 600_000, ..window(2, "rex", here, &["codex"]) };
        assert_eq!(term(&reported(&chain, &[old.clone(), new.clone()], SESSION)), "Apple_Terminal");
        // Opened after the session was made, so it cannot be the one that made it.
        let later = Program { started: MADE + 1000, ..new.clone() };
        assert_eq!(term(&reported(&chain, &[old.clone(), later], SESSION)), "");
        assert_eq!(term(&reported(&chain, &[new.clone(), Program { pid: 3, ..new.clone() }], SESSION)), "");
        assert_eq!(term(&reported(&chain, &[old.clone(), new.clone()], "not-an-id")), "");

        // A window told to open a session is in that one, wherever it was started, and in no other.
        let resumed = window(3, "iTerm.app", "/elsewhere", &["codex", "resume", SESSION]);
        assert_eq!(term(&reported(&chain, &[new.clone(), resumed], SESSION)), "iTerm.app");
        let busy = window(3, "iTerm.app", here, &["codex", "resume", OTHER]);
        assert_eq!(term(&reported(&chain, &[busy, old], SESSION)), "rex");
    }

    #[test]
    fn a_hook_no_shared_server_runs_keeps_what_its_environment_says() {
        let windows = [window(1, "Apple_Terminal", "/no/such/work", &["codex"])];
        // Run by the window itself, by the server an editor keeps to itself, or by something unreadable.
        for parent in [program(50, 1, &["codex"]), program(50, 1, &["codex", "app-server"])] {
            let c = reported(&[program(60, 50, &["sh"]), parent], &windows, SESSION);
            assert_eq!((term(&c), c.tty.as_str()), ("ghostty", "/dev/ttys099"));
        }
        assert_eq!(term(&reported(&[], &windows, SESSION)), "ghostty");
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_running_program_can_be_read() {
        let folder = std::env::temp_dir().canonicalize().unwrap();
        let mut child = std::process::Command::new("/bin/sleep").arg("30").current_dir(&folder).spawn().unwrap();
        let p = system::program(child.id());
        child.kill().ok();
        child.wait().ok();
        let p = p.expect("one's own program can be read");
        assert_eq!(p.parent, std::process::id());
        assert_eq!(p.args.last().unwrap(), "30");
        assert_eq!(p.cwd, folder.to_string_lossy());
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64;
        assert!(now.abs_diff(p.started) < 60_000);
        assert!(system::program(1).is_none(), "another person's program is not read");
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn arguments_and_variables_are_told_apart() {
        let mut raw = 2i32.to_ne_bytes().to_vec();
        raw.extend_from_slice(b"/x/codex\0\0\0\0codex\0TERM_PROGRAM=fake\0TERM_PROGRAM=rex\0API_KEY=secret\0REX_BLOCK=block:01\0\0junk=1\0");
        let (args, env) = system::split(&raw).unwrap();
        assert_eq!(args, ["codex", "TERM_PROGRAM=fake"]);
        assert_eq!(env, [("TERM_PROGRAM".to_string(), "rex".to_string()), ("REX_BLOCK".to_string(), "block:01".to_string())]);
        assert!(system::split(&[1, 0]).is_none() && system::split(&1i32.to_ne_bytes()).is_none());
    }
}
