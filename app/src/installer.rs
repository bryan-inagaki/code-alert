//! Adds, checks and removes Code Alert's hook entries in each agent's own
//! settings file.
//!
//! Rules this file keeps:
//! * Only entries whose command mentions our launcher are ever touched.
//!   Hooks that belong to the person or to other tools stay as they are.
//! * A settings file that cannot be read as valid data is left alone and
//!   reported, never overwritten.
//! * Every existing file is copied to the backups folder before it changes.
//! * Files are replaced in one step (write a new file, then rename it), so a
//!   crash can never leave half a settings file behind.
//! * Every function takes the home folder as an argument, so the tests run
//!   against a temporary folder and never see real settings.

use crate::agents::{AgentSpec, CommandStyle, Format, AGENTS};
use crate::paths::{self, HOOK_MARKER};
use serde_json::{json, Map, Value};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    /// The agent's folder does not exist on this Mac.
    NotDetected,
    /// The agent is here but none of our entries are.
    Missing,
    /// Every entry is in place and current.
    Installed,
    /// Some entries are missing or out of date (another tool may have rewritten the file).
    Partial(Vec<String>),
    /// The settings file exists but cannot be understood; it was not changed.
    Broken(String),
}

#[derive(Clone, Debug, Default)]
pub struct Outcome {
    pub changed: bool,
    pub files: Vec<PathBuf>,
    pub note: Option<String>,
}

const TOML_START: &str = "# >>> code-alert hooks (managed; delete this block to turn them off)";
const TOML_END: &str = "# <<< code-alert hooks";
const PLUGIN_HEADER: &str = "// code-alert plugin v1 (managed by Code Alert; edits are replaced on update)";

// ---------------------------------------------------------------------------
// Command lines
// ---------------------------------------------------------------------------

fn sh_single_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// The command line written into a hook entry.
pub fn command_for(spec: &AgentSpec, home: &Path, event: &str) -> String {
    let launcher = paths::launcher_path(home);
    let launcher = launcher.to_string_lossy();
    let mut args = format!("--source {}", spec.id);
    if spec.pass_event {
        args.push_str(" --event ");
        args.push_str(event);
    }
    match spec.style {
        CommandStyle::Guarded => format!(
            "/bin/sh -c 'b=\"$HOME/{marker}\"; [ -x \"$b\" ] && \"$b\" {args}; exit 0'",
            marker = HOOK_MARKER,
            args = args
        ),
        CommandStyle::Quoted => format!("{} {}", sh_single_quote(&launcher), args),
        CommandStyle::Plain => {
            if launcher.contains(|c: char| c.is_whitespace() || c == '\'' || c == '"') {
                format!("{} {}", sh_single_quote(&launcher), args)
            } else {
                format!("{} {}", launcher, args)
            }
        }
    }
}

fn is_ours(command: &str) -> bool {
    command.contains(HOOK_MARKER)
}

// ---------------------------------------------------------------------------
// The launcher script
// ---------------------------------------------------------------------------

/// Writes `~/.code-alert/bin/code-alert-bridge`: a few lines of shell that
/// start the real helper only when the app is running. With the app closed a
/// hook costs one `[ -S … ]` test and returns at once.
pub fn write_launcher(home: &Path, bridge_binary: &Path) -> std::io::Result<PathBuf> {
    let dir = paths::bin_dir(home);
    fs::create_dir_all(&dir)?;
    fs::create_dir_all(paths::run_dir(home))?;
    let path = paths::launcher_path(home);
    let script = format!(
        "#!/bin/sh\n\
         # Code Alert launcher. Rewritten every time the app starts; do not edit.\n\
         BIN={bin}\n\
         SOCK={sock}\n\
         [ -x \"$BIN\" ] || exit 0\n\
         [ -S \"$SOCK\" ] || exit 0\n\
         exec \"$BIN\" \"$@\"\n",
        bin = sh_single_quote(&bridge_binary.to_string_lossy()),
        sock = sh_single_quote(&paths::run_dir(home).join("code-alert.sock").to_string_lossy()),
    );
    let current = fs::read_to_string(&path).unwrap_or_default();
    if current != script {
        atomic_write(&path, script.as_bytes(), Some(0o755))?;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o755));
        let _ = fs::set_permissions(paths::support_dir(home), fs::Permissions::from_mode(0o700));
    }
    Ok(path)
}

// ---------------------------------------------------------------------------
// File helpers
// ---------------------------------------------------------------------------

fn atomic_write(path: &Path, bytes: &[u8], mode: Option<u32>) -> std::io::Result<()> {
    // Follow a symlink (dotfile managers link settings files) so the link survives.
    let real = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    if let Some(parent) = real.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = real.with_extension(format!(
        "{}.code-alert-tmp",
        real.extension().and_then(|e| e.to_str()).unwrap_or("new")
    ));
    // The copy is made private first and only then given the file's own mode, so a settings file
    // kept to its owner (it can hold keys) is never readable by others on the way.
    #[cfg(unix)]
    let wanted = {
        use std::os::unix::fs::PermissionsExt;
        mode.or_else(|| fs::metadata(&real).ok().map(|m| m.permissions().mode() & 0o777))
    };
    {
        let mut options = fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let _ = fs::remove_file(&tmp);
        let mut f = options.open(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all().ok();
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(wanted.unwrap_or(0o644)));
    }
    #[cfg(not(unix))]
    let _ = mode;
    fs::rename(&tmp, &real)
}

/// Copies `file` aside before it is changed. A file that could not be copied is not changed: the
/// caller stops on the error.
fn backup(home: &Path, spec: &AgentSpec, file: &Path) -> Result<(), String> {
    if !file.is_file() {
        return Ok(());
    }
    let failed = |e: std::io::Error| format!("could not back up {} first, so it was left as it is: {e}", file.display());
    let dir = paths::backups_dir(home).join(spec.id);
    fs::create_dir_all(&dir).map_err(failed)?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let name = file.file_name().and_then(|n| n.to_str()).unwrap_or("settings");
    fs::copy(file, dir.join(format!("{name}.{stamp}.bak"))).map_err(failed)?;
    // Keep the ten newest copies.
    if let Ok(rd) = fs::read_dir(&dir) {
        let mut all: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
        all.sort();
        while all.len() > 10 {
            let _ = fs::remove_file(all.remove(0));
        }
    }
    Ok(())
}

fn read_json_object(path: &Path) -> Result<Option<(Map<String, Value>, String)>, String> {
    match fs::read_to_string(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("could not read {}: {e}", path.display())),
        Ok(text) => {
            if text.trim().is_empty() {
                return Ok(Some((Map::new(), text)));
            }
            match serde_json::from_str::<Value>(&text) {
                Ok(Value::Object(m)) => Ok(Some((m, text))),
                Ok(_) => Err(format!("{} is not a settings object", path.display())),
                Err(e) => Err(format!("{} is not valid JSON ({e})", path.display())),
            }
        }
    }
}

fn to_pretty(root: &Map<String, Value>, original: &str) -> String {
    let mut s = serde_json::to_string_pretty(&Value::Object(root.clone())).unwrap_or_else(|_| "{}".into());
    if original.is_empty() || original.ends_with('\n') {
        s.push('\n');
    }
    s
}

fn write_json(home: &Path, spec: &AgentSpec, path: &Path, root: &Map<String, Value>, original: &str) -> Result<bool, String> {
    let text = to_pretty(root, original);
    if text == original {
        return Ok(false);
    }
    backup(home, spec, path)?;
    atomic_write(path, text.as_bytes(), None).map_err(|e| format!("could not write {}: {e}", path.display()))?;
    Ok(true)
}

// ---------------------------------------------------------------------------
// Entry shapes
// ---------------------------------------------------------------------------

fn nested_group(spec: &AgentSpec, home: &Path, e: &crate::agents::EventSpec) -> Value {
    let mut hook = Map::new();
    hook.insert("type".into(), json!("command"));
    hook.insert("command".into(), json!(command_for(spec, home, e.name)));
    if let Some(t) = e.timeout {
        hook.insert("timeout".into(), json!(t));
    }
    let mut group = Map::new();
    if let Some(m) = e.matcher {
        group.insert("matcher".into(), json!(m));
    }
    group.insert("hooks".into(), Value::Array(vec![Value::Object(hook)]));
    Value::Object(group)
}

fn flat_entry(spec: &AgentSpec, home: &Path, e: &crate::agents::EventSpec) -> Value {
    let mut entry = Map::new();
    entry.insert("command".into(), json!(command_for(spec, home, e.name)));
    if spec.format == Format::FlatQuiet {
        entry.insert("show_output".into(), json!(false));
    }
    Value::Object(entry)
}

fn bash_entry(spec: &AgentSpec, home: &Path, e: &crate::agents::EventSpec) -> Value {
    json!({
        "type": "command",
        "bash": command_for(spec, home, e.name),
        "timeoutSec": e.timeout.unwrap_or(5),
    })
}

/// True when a hook entry (in any of the layouts) was written by us.
fn entry_is_ours(entry: &Value) -> bool {
    let Some(obj) = entry.as_object() else { return false };
    for key in ["command", "bash"] {
        if obj.get(key).and_then(Value::as_str).map(is_ours).unwrap_or(false) {
            return true;
        }
    }
    // Nested layout: ours when every inner hook is ours.
    if let Some(inner) = obj.get("hooks").and_then(Value::as_array) {
        return !inner.is_empty() && inner.iter().all(entry_is_ours);
    }
    false
}

/// Removes our inner hooks from groups that mix ours with someone else's.
fn strip_mixed(entry: &mut Value) {
    if let Some(inner) = entry.get_mut("hooks").and_then(Value::as_array_mut) {
        inner.retain(|h| !entry_is_ours(h));
    }
}

/// Makes `hooks[event]` contain exactly one current entry of ours, after
/// everything that was already there.
fn upsert(hooks: &mut Map<String, Value>, event: &str, desired: Value) -> Result<(), String> {
    let slot = hooks.entry(event.to_string()).or_insert_with(|| Value::Array(vec![]));
    let Some(arr) = slot.as_array_mut() else {
        return Err(format!("the \"{event}\" hook list has an unexpected shape"));
    };
    let ours: Vec<usize> = arr.iter().enumerate().filter(|(_, v)| entry_is_ours(v)).map(|(i, _)| i).collect();
    if ours.len() == 1 && arr[ours[0]] == desired {
        return Ok(());
    }
    arr.retain(|v| !entry_is_ours(v));
    arr.iter_mut().for_each(strip_mixed);
    arr.push(desired);
    Ok(())
}

/// Removes every entry of ours from a `hooks` object. Returns true if it changed.
fn strip_all(hooks: &mut Map<String, Value>) -> bool {
    let mut changed = false;
    let keys: Vec<String> = hooks.keys().cloned().collect();
    for k in keys {
        let mut now_empty = false;
        if let Some(arr) = hooks.get_mut(&k).and_then(Value::as_array_mut) {
            let before = arr.clone();
            arr.retain(|v| !entry_is_ours(v));
            // A group is dropped only when taking our hooks out is what emptied it: one the person
            // left empty is theirs.
            let empty = |v: &Value| v.get("hooks").and_then(Value::as_array).map(|h| h.is_empty()).unwrap_or(false);
            let theirs: Vec<bool> = arr.iter().map(empty).collect();
            arr.iter_mut().for_each(strip_mixed);
            let mut was_empty = theirs.into_iter();
            arr.retain(|v| was_empty.next().unwrap_or(false) || !empty(v));
            if *arr != before {
                changed = true;
                now_empty = arr.is_empty();
            }
        }
        if now_empty {
            hooks.remove(&k);
        }
    }
    changed
}

fn hooks_object<'a>(root: &'a mut Map<String, Value>) -> Result<&'a mut Map<String, Value>, String> {
    let slot = root.entry("hooks".to_string()).or_insert_with(|| Value::Object(Map::new()));
    slot.as_object_mut().ok_or_else(|| "the \"hooks\" section has an unexpected shape".to_string())
}

fn desired_for(spec: &AgentSpec, home: &Path, e: &crate::agents::EventSpec) -> Value {
    match spec.format {
        Format::Nested | Format::OwnFileNested => nested_group(spec, home, e),
        Format::OwnFileBash => bash_entry(spec, home, e),
        _ => flat_entry(spec, home, e),
    }
}

fn missing_events(spec: &AgentSpec, home: &Path, root: &Map<String, Value>) -> (Vec<String>, usize) {
    let hooks = root.get("hooks").and_then(Value::as_object);
    let mut missing = vec![];
    let mut present = 0;
    for e in spec.events {
        let want = desired_for(spec, home, e);
        let found = hooks
            .and_then(|h| h.get(e.name))
            .and_then(Value::as_array)
            .map(|arr| arr.iter().any(|v| *v == want))
            .unwrap_or(false);
        if found {
            present += 1;
        } else {
            missing.push(e.name.to_string());
        }
    }
    (missing, present)
}

fn any_of_ours(root: &Map<String, Value>) -> bool {
    root.get("hooks")
        .and_then(Value::as_object)
        .map(|h| h.values().filter_map(Value::as_array).flatten().any(entry_is_ours))
        .unwrap_or(false)
}

// ---------------------------------------------------------------------------
// Whole files of our own
// ---------------------------------------------------------------------------

/// Whether a file the app keeps whole for an agent was written by the app: the plugin starts with
/// the app's header, and a hooks file calls the app's launcher.
fn own_file_is_ours(spec: &AgentSpec, text: &str) -> bool {
    match spec.format {
        Format::PluginFile => text.starts_with(PLUGIN_HEADER),
        _ => text.contains(HOOK_MARKER),
    }
}

fn own_file_text(spec: &AgentSpec, home: &Path) -> String {
    let mut hooks = Map::new();
    for e in spec.events {
        hooks.insert(e.name.to_string(), Value::Array(vec![desired_for(spec, home, e)]));
    }
    let mut root = Map::new();
    root.insert("version".into(), json!(1));
    root.insert("hooks".into(), Value::Object(hooks));
    to_pretty(&root, "")
}

fn toml_string(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

fn toml_block(spec: &AgentSpec, home: &Path) -> String {
    let mut out = String::new();
    out.push_str(TOML_START);
    out.push('\n');
    for e in spec.events {
        out.push_str("[[hooks]]\n");
        out.push_str(&format!("event = {}\n", toml_string(e.name)));
        out.push_str(&format!("command = {}\n", toml_string(&command_for(spec, home, e.name))));
        if let Some(m) = e.matcher {
            out.push_str(&format!("matcher = {}\n", toml_string(m)));
        }
        if let Some(t) = e.timeout {
            out.push_str(&format!("timeout = {t}\n"));
        }
        out.push('\n');
    }
    out.push_str(TOML_END);
    out.push('\n');
    out
}

/// Splits a TOML file into (text before our block, our block, text after it).
fn split_toml(text: &str) -> (String, Option<String>, String) {
    let Some(start) = text.find(TOML_START) else {
        return (text.to_string(), None, String::new());
    };
    let Some(end_rel) = text[start..].find(TOML_END) else {
        return (text.to_string(), None, String::new());
    };
    let mut end = start + end_rel + TOML_END.len();
    if text[end..].starts_with('\n') {
        end += 1;
    }
    (text[..start].to_string(), Some(text[start..end].to_string()), text[end..].to_string())
}

/// The plugin that forwards OpenCode's events to the bridge. It only ever
/// starts the helper and hands it a small JSON message; any failure is
/// swallowed so the plugin can never disturb the agent.
fn opencode_plugin(home: &Path) -> String {
    let launcher = paths::launcher_path(home);
    let launcher = serde_json::to_string(&launcher.to_string_lossy()).unwrap_or_else(|_| "\"\"".into());
    format!(
        r#"{header}
import {{ spawn }} from "node:child_process";
import {{ existsSync }} from "node:fs";

const HELPER = {launcher};

function tell(name, body) {{
  try {{
    if (!existsSync(HELPER)) return;
    const child = spawn(HELPER, ["--source", "opencode", "--event", name], {{
      stdio: ["pipe", "ignore", "ignore"],
      detached: true,
    }});
    child.on("error", () => {{}});
    child.stdin.on("error", () => {{}});
    child.stdin.end(JSON.stringify(body));
    child.unref();
  }} catch (_) {{
    // Never let a notification problem reach the agent.
  }}
}}

function sessionOf(props) {{
  if (!props) return undefined;
  return props.sessionID || (props.info && (props.info.sessionID || props.info.id)) || undefined;
}}

export const CodeAlert = async ({{ directory }}) => {{
  const forwarded = new Set([
    "session.created",
    "session.status",
    "session.idle",
    "session.error",
    "session.deleted",
    "permission.asked",
    "permission.updated",
  ]);
  return {{
    event: async ({{ event }}) => {{
      if (!event || !forwarded.has(event.type)) return;
      const props = event.properties || {{}};
      tell(event.type, {{
        session_id: sessionOf(props),
        cwd: directory,
        title: props.info && props.info.title,
        status: props.status && (props.status.type || props.status),
        error: props.error && (props.error.name || String(props.error)),
        detail: props.title || props.pattern,
      }});
    }},
    "tool.execute.before": async (input, output) => {{
      tell("tool.execute.before", {{
        session_id: input && input.sessionID,
        cwd: directory,
        tool_name: input && input.tool,
        tool_input: output && output.args,
      }});
    }},
    "tool.execute.after": async (input) => {{
      tell("tool.execute.after", {{
        session_id: input && input.sessionID,
        cwd: directory,
        tool_name: input && input.tool,
      }});
    }},
  }};
}};
"#,
        header = PLUGIN_HEADER,
        launcher = launcher
    )
}

// ---------------------------------------------------------------------------
// Public operations
// ---------------------------------------------------------------------------

pub fn detected(spec: &AgentSpec, home: &Path) -> bool {
    home.join(spec.detect_dir).is_dir()
}

fn profile_files(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("json") && p.is_file())
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

pub fn status(spec: &AgentSpec, home: &Path) -> Status {
    if !detected(spec, home) {
        return Status::NotDetected;
    }
    let target = home.join(spec.target);
    match spec.format {
        Format::Nested | Format::Flat | Format::FlatQuiet => match read_json_object(&target) {
            Err(e) => Status::Broken(e),
            Ok(None) => Status::Missing,
            Ok(Some((root, _))) => {
                let (missing, present) = missing_events(spec, home, &root);
                if missing.is_empty() {
                    Status::Installed
                } else if present == 0 && !any_of_ours(&root) {
                    Status::Missing
                } else {
                    Status::Partial(missing)
                }
            }
        },
        Format::OwnFileBash | Format::OwnFileNested => match fs::read_to_string(&target) {
            Err(_) => Status::Missing,
            Ok(t) if t == own_file_text(spec, home) => Status::Installed,
            Ok(t) if own_file_is_ours(spec, &t) => Status::Partial(vec!["out of date".into()]),
            Ok(_) => Status::Broken(format!("{} was not written by Code Alert", target.display())),
        },
        Format::PluginFile => match fs::read_to_string(&target) {
            Err(_) => Status::Missing,
            Ok(t) if t == opencode_plugin(home) => Status::Installed,
            Ok(t) if t.starts_with(PLUGIN_HEADER) => Status::Partial(vec!["out of date".into()]),
            Ok(_) => Status::Broken(format!("{} was not written by Code Alert", target.display())),
        },
        Format::TomlBlock => match fs::read_to_string(&target) {
            Err(_) => Status::Missing,
            Ok(t) => match split_toml(&t).1 {
                None => Status::Missing,
                Some(b) if b == toml_block(spec, home) => Status::Installed,
                Some(_) => Status::Partial(vec!["out of date".into()]),
            },
        },
        Format::ProfileFolder => {
            let files = profile_files(&target);
            if files.is_empty() {
                return Status::Missing;
            }
            let mut total_missing = vec![];
            let mut any = false;
            for f in &files {
                match read_json_object(f) {
                    Err(e) => return Status::Broken(e),
                    Ok(None) => {}
                    Ok(Some((root, _))) => {
                        let (missing, present) = missing_events(spec, home, &root);
                        any |= present > 0 || any_of_ours(&root);
                        if !missing.is_empty() {
                            let name = f.file_name().and_then(|n| n.to_str()).unwrap_or("?").to_string();
                            total_missing.push(name);
                        }
                    }
                }
            }
            if total_missing.is_empty() {
                Status::Installed
            } else if !any {
                Status::Missing
            } else {
                Status::Partial(total_missing)
            }
        }
    }
}

fn install_json(spec: &AgentSpec, home: &Path, path: &Path, add_version: bool) -> Result<bool, String> {
    let (mut root, original) = read_json_object(path)?.unwrap_or_default();
    if add_version && !root.contains_key("version") {
        root.insert("version".into(), json!(1));
    }
    {
        let hooks = hooks_object(&mut root)?;
        for e in spec.events {
            upsert(hooks, e.name, desired_for(spec, home, e))?;
        }
    }
    write_json(home, spec, path, &root, &original)
}

pub fn install(spec: &AgentSpec, home: &Path) -> Result<Outcome, String> {
    if !detected(spec, home) {
        return Err(format!("{} was not found on this Mac", spec.name));
    }
    let target = home.join(spec.target);
    let mut out = Outcome::default();
    match spec.format {
        Format::Nested | Format::FlatQuiet => {
            out.changed = install_json(spec, home, &target, false)?;
            out.files.push(target);
        }
        Format::Flat => {
            out.changed = install_json(spec, home, &target, true)?;
            out.files.push(target);
        }
        Format::OwnFileBash | Format::OwnFileNested | Format::PluginFile => {
            let text = if spec.format == Format::PluginFile { opencode_plugin(home) } else { own_file_text(spec, home) };
            let current = fs::read_to_string(&target).ok();
            // A file of this name that someone else wrote is theirs: it is never replaced.
            if let Some(c) = &current {
                if !own_file_is_ours(spec, c) {
                    return Err(format!("{} already exists and was not written by Code Alert", target.display()));
                }
            }
            if current.as_deref() != Some(text.as_str()) {
                backup(home, spec, &target)?;
                atomic_write(&target, text.as_bytes(), Some(0o644)).map_err(|e| format!("could not write {}: {e}", target.display()))?;
                out.changed = true;
            }
            out.files.push(target);
        }
        Format::TomlBlock => {
            let original = fs::read_to_string(&target).unwrap_or_default();
            let (before, _, after) = split_toml(&original);
            let rest = format!("{before}{after}");
            if rest.lines().any(|l| {
                let t = l.trim_start();
                t.starts_with("hooks") && t["hooks".len()..].trim_start().starts_with('=')
            }) {
                return Err(format!(
                    "{} already sets \"hooks\" on one line; add the entries by hand or remove that line",
                    target.display()
                ));
            }
            let mut text = before.clone();
            if !text.is_empty() && !text.ends_with('\n') {
                text.push('\n');
            }
            if !text.is_empty() && !text.ends_with("\n\n") {
                text.push('\n');
            }
            text.push_str(&toml_block(spec, home));
            text.push_str(&after);
            if text != original {
                backup(home, spec, &target)?;
                atomic_write(&target, text.as_bytes(), None).map_err(|e| format!("could not write {}: {e}", target.display()))?;
                out.changed = true;
            }
            out.files.push(target);
        }
        Format::ProfileFolder => {
            let files = profile_files(&target);
            if files.is_empty() {
                out.note = Some(format!("No agent profiles in {} yet; create one in {} and set up again", paths::tilde(home, &target), spec.name));
            }
            for f in files {
                if install_json(spec, home, &f, false)? {
                    out.changed = true;
                }
                out.files.push(f);
            }
        }
    }
    Ok(out)
}

fn uninstall_json(spec: &AgentSpec, home: &Path, path: &Path) -> Result<bool, String> {
    let Some((mut root, original)) = read_json_object(path)? else { return Ok(false) };
    let mut changed = false;
    let mut drop_hooks = false;
    if let Some(hooks) = root.get_mut("hooks").and_then(Value::as_object_mut) {
        changed = strip_all(hooks);
        drop_hooks = changed && hooks.is_empty();
    }
    if drop_hooks {
        root.remove("hooks");
    }
    if !changed {
        return Ok(false);
    }
    write_json(home, spec, path, &root, &original)
}

pub fn uninstall(spec: &AgentSpec, home: &Path) -> Result<Outcome, String> {
    let target = home.join(spec.target);
    let mut out = Outcome::default();
    match spec.format {
        Format::Nested | Format::Flat | Format::FlatQuiet => {
            out.changed = uninstall_json(spec, home, &target)?;
            out.files.push(target);
        }
        Format::OwnFileBash | Format::OwnFileNested | Format::PluginFile => {
            if let Ok(text) = fs::read_to_string(&target) {
                if own_file_is_ours(spec, &text) {
                    backup(home, spec, &target)?;
                    fs::remove_file(&target).map_err(|e| format!("could not remove {}: {e}", target.display()))?;
                    out.changed = true;
                }
            }
            out.files.push(target);
        }
        Format::TomlBlock => {
            if let Ok(original) = fs::read_to_string(&target) {
                let (before, block, after) = split_toml(&original);
                if block.is_some() {
                    let mut text = before.trim_end_matches('\n').to_string();
                    if !text.is_empty() {
                        text.push('\n');
                    }
                    text.push_str(&after);
                    backup(home, spec, &target)?;
                    atomic_write(&target, text.as_bytes(), None).map_err(|e| format!("could not write {}: {e}", target.display()))?;
                    out.changed = true;
                }
            }
            out.files.push(target);
        }
        Format::ProfileFolder => {
            for f in profile_files(&target) {
                if uninstall_json(spec, home, &f)? {
                    out.changed = true;
                }
                out.files.push(f);
            }
        }
    }
    Ok(out)
}

/// Takes our entries out of every agent's settings. Returns one line per agent that changed or failed.
pub fn uninstall_all(home: &Path) -> Vec<(String, Result<bool, String>)> {
    AGENTS
        .iter()
        .filter(|a| detected(a, home))
        .map(|a| (a.name.to_string(), uninstall(a, home).map(|o| o.changed)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::find;

    fn temp_home(tag: &str) -> PathBuf {
        let base = std::env::temp_dir().join(format!("code-alert-test-{}-{}-{:?}", tag, std::process::id(), std::thread::current().id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();
        base
    }

    fn read(p: &Path) -> Value {
        serde_json::from_str(&fs::read_to_string(p).unwrap()).unwrap()
    }

    #[test]
    fn disconnecting_keeps_a_group_the_person_left_empty() {
        let home = temp_home("emptygroup");
        fs::create_dir_all(home.join(".claude")).unwrap();
        let file = home.join(".claude/settings.json");
        fs::write(&file, r#"{"hooks":{"SessionStart":[{"matcher":"mine","hooks":[]}],"Stop":[{"hooks":[]}]}}"#).unwrap();
        let spec = find("claude").unwrap();
        install(spec, &home).unwrap();
        assert!(uninstall(spec, &home).unwrap().changed);
        let v = read(&file);
        assert_eq!(v["hooks"]["SessionStart"], json!([{"matcher":"mine","hooks":[]}]));
        assert_eq!(v["hooks"]["Stop"], json!([{"hooks":[]}]));
        assert!(!fs::read_to_string(&file).unwrap().contains(HOOK_MARKER));
    }

    #[test]
    fn a_hooks_file_someone_else_wrote_is_never_replaced_or_removed() {
        let home = temp_home("theirs");
        for id in ["copilot", "grok"] {
            let spec = find(id).unwrap();
            let file = home.join(spec.target);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            let theirs = r#"{"version":1,"hooks":{"sessionStart":[{"type":"command","bash":"echo mine"}]}}"#;
            fs::write(&file, theirs).unwrap();
            assert!(matches!(status(spec, &home), Status::Broken(_)), "{id}");
            assert!(install(spec, &home).is_err(), "{id}");
            assert!(!uninstall(spec, &home).unwrap().changed, "{id}");
            assert_eq!(fs::read_to_string(&file).unwrap(), theirs, "{id}");
            // The app's own file is still brought up to date and taken away.
            fs::remove_file(&file).unwrap();
            assert!(install(spec, &home).unwrap().changed, "{id}");
            fs::write(&file, fs::read_to_string(&file).unwrap().replace("\"version\": 1", "\"version\": 0")).unwrap();
            assert_eq!(status(spec, &home), Status::Partial(vec!["out of date".into()]), "{id}");
            assert!(install(spec, &home).unwrap().changed, "{id}");
            assert_eq!(status(spec, &home), Status::Installed, "{id}");
            assert!(uninstall(spec, &home).unwrap().changed, "{id}");
            assert!(!file.exists(), "{id}");
        }
    }

    #[test]
    fn a_file_that_cannot_be_backed_up_is_left_as_it_is() {
        let home = temp_home("nobackup");
        fs::create_dir_all(home.join(".claude")).unwrap();
        let file = home.join(".claude/settings.json");
        let before = "{\n  \"model\": \"opus\"\n}\n";
        fs::write(&file, before).unwrap();
        // Something that is not a folder sits where the copies go.
        fs::create_dir_all(paths::support_dir(&home)).unwrap();
        fs::write(paths::backups_dir(&home), "in the way").unwrap();
        let spec = find("claude").unwrap();
        let err = install(spec, &home).unwrap_err();
        assert!(err.contains("could not back up"), "{err}");
        assert_eq!(fs::read_to_string(&file).unwrap(), before);
        // With the way clear the same connect goes through, and so does a disconnect.
        fs::remove_file(paths::backups_dir(&home)).unwrap();
        assert!(install(spec, &home).unwrap().changed);
        fs::remove_dir_all(paths::backups_dir(&home)).unwrap();
        fs::write(paths::backups_dir(&home), "in the way").unwrap();
        let connected = fs::read_to_string(&file).unwrap();
        assert!(uninstall(spec, &home).is_err());
        assert_eq!(fs::read_to_string(&file).unwrap(), connected);
    }

    #[test]
    fn claude_install_keeps_other_hooks_and_is_repeatable() {
        let home = temp_home("claude");
        fs::create_dir_all(home.join(".claude")).unwrap();
        let file = home.join(".claude/settings.json");
        fs::write(
            &file,
            r#"{
  "model": "opus",
  "hooks": {
    "SessionStart": [
      { "hooks": [ { "type": "command", "command": "echo mine", "timeout": 5 } ] }
    ]
  },
  "statusLine": { "type": "command", "command": "node x.js" }
}
"#,
        )
        .unwrap();
        let spec = find("claude").unwrap();
        assert_eq!(status(spec, &home), Status::Missing);
        let out = install(spec, &home).unwrap();
        assert!(out.changed);
        assert_eq!(status(spec, &home), Status::Installed);

        let v = read(&file);
        assert_eq!(v["model"], "opus");
        assert_eq!(v["statusLine"]["command"], "node x.js");
        let start = v["hooks"]["SessionStart"].as_array().unwrap();
        assert_eq!(start.len(), 2);
        assert_eq!(start[0]["hooks"][0]["command"], "echo mine");
        assert_eq!(start[1]["matcher"], "startup|resume|clear");
        let perm = &v["hooks"]["PermissionRequest"][0];
        assert_eq!(perm["hooks"][0]["timeout"], 86400);
        assert!(perm["hooks"][0]["command"].as_str().unwrap().contains("--source claude"));
        assert!(perm["hooks"][0]["command"].as_str().unwrap().ends_with("exit 0'"));
        // key order of the person's own settings is kept
        let keys: Vec<&String> = v.as_object().unwrap().keys().collect();
        assert_eq!(keys, ["model", "hooks", "statusLine"]);

        // a second run changes nothing
        let again = install(spec, &home).unwrap();
        assert!(!again.changed);

        // a backup of the first version exists
        let backups: Vec<_> = fs::read_dir(paths::backups_dir(&home).join("claude")).unwrap().collect();
        assert_eq!(backups.len(), 1);

        // removing puts the file back to what the person had
        let gone = uninstall(spec, &home).unwrap();
        assert!(gone.changed);
        let v = read(&file);
        assert_eq!(v["hooks"]["SessionStart"].as_array().unwrap().len(), 1);
        assert!(v["hooks"].get("PermissionRequest").is_none());
        assert_eq!(status(spec, &home), Status::Missing);
    }

    #[test]
    fn partial_when_another_tool_drops_an_entry() {
        let home = temp_home("partial");
        fs::create_dir_all(home.join(".claude")).unwrap();
        let spec = find("claude").unwrap();
        install(spec, &home).unwrap();
        let file = home.join(".claude/settings.json");
        let mut v = read(&file);
        v["hooks"].as_object_mut().unwrap().remove("Stop");
        fs::write(&file, serde_json::to_string_pretty(&v).unwrap()).unwrap();
        assert_eq!(status(spec, &home), Status::Partial(vec!["Stop".into()]));
        install(spec, &home).unwrap();
        assert_eq!(status(spec, &home), Status::Installed);
    }

    #[test]
    fn broken_file_is_left_alone() {
        let home = temp_home("broken");
        fs::create_dir_all(home.join(".claude")).unwrap();
        let file = home.join(".claude/settings.json");
        fs::write(&file, "{ not json").unwrap();
        let spec = find("claude").unwrap();
        assert!(matches!(status(spec, &home), Status::Broken(_)));
        assert!(install(spec, &home).is_err());
        assert_eq!(fs::read_to_string(&file).unwrap(), "{ not json");
    }

    #[test]
    fn codex_and_cursor_shapes() {
        let home = temp_home("shapes");
        fs::create_dir_all(home.join(".codex")).unwrap();
        fs::create_dir_all(home.join(".cursor")).unwrap();
        install(find("codex").unwrap(), &home).unwrap();
        install(find("cursor").unwrap(), &home).unwrap();

        let codex = read(&home.join(".codex/hooks.json"));
        let perm = &codex["hooks"]["PermissionRequest"][0];
        assert_eq!(perm["hooks"][0]["timeout"], 7200);
        assert!(perm.get("matcher").is_none());
        let cmd = perm["hooks"][0]["command"].as_str().unwrap();
        assert!(cmd.starts_with('\'') && cmd.ends_with("--source codex"));
        assert_eq!(codex["hooks"]["SessionEnd"][0]["hooks"][0]["timeout"], 3);
        assert_eq!(codex["hooks"]["PostToolUse"][0]["matcher"], "");

        let cursor = read(&home.join(".cursor/hooks.json"));
        assert_eq!(cursor["version"], 1);
        assert_eq!(cursor["hooks"].as_object().unwrap().len(), 12);
        let entry = &cursor["hooks"]["beforeShellExecution"][0];
        assert_eq!(entry.as_object().unwrap().len(), 1);
        assert!(entry["command"].as_str().unwrap().ends_with("--source cursor"));

        assert_eq!(status(find("codex").unwrap(), &home), Status::Installed);
        assert_eq!(status(find("cursor").unwrap(), &home), Status::Installed);
        uninstall(find("cursor").unwrap(), &home).unwrap();
        let cursor = read(&home.join(".cursor/hooks.json"));
        assert!(cursor.get("hooks").is_none());
        assert_eq!(cursor["version"], 1);
    }

    #[test]
    fn own_files_toml_profiles_and_plugin() {
        let home = temp_home("others");
        for d in [".copilot", ".kimi", ".kiro/agents", ".config/opencode", ".codeium/windsurf"] {
            fs::create_dir_all(home.join(d)).unwrap();
        }
        fs::write(home.join(".kimi/config.toml"), "model = \"k2\"\n").unwrap();
        fs::write(home.join(".kiro/agents/dev.json"), "{\"name\":\"dev\"}").unwrap();
        for id in ["copilot", "kimi", "kiro", "opencode", "windsurf"] {
            let spec = find(id).unwrap();
            let out = install(spec, &home).unwrap();
            assert!(out.changed, "{id} should change");
            assert_eq!(status(spec, &home), Status::Installed, "{id}");
            assert!(!install(spec, &home).unwrap().changed, "{id} should be repeatable");
        }
        let copilot = read(&home.join(".copilot/hooks/code-alert.json"));
        assert!(copilot["hooks"]["preToolUse"][0]["bash"].as_str().unwrap().ends_with("--source copilot --event preToolUse"));
        let kimi = fs::read_to_string(home.join(".kimi/config.toml")).unwrap();
        assert!(kimi.starts_with("model = \"k2\"\n"));
        assert!(kimi.contains("[[hooks]]\nevent = \"Stop\""));
        let wind = read(&home.join(".codeium/windsurf/hooks.json"));
        assert_eq!(wind["hooks"]["pre_run_command"][0]["show_output"], false);
        let kiro = read(&home.join(".kiro/agents/dev.json"));
        assert_eq!(kiro["name"], "dev");
        assert!(kiro["hooks"]["stop"][0]["command"].as_str().unwrap().contains("--event stop"));

        for (name, result) in uninstall_all(&home) {
            assert_eq!(result, Ok(true), "{name}");
        }
        assert_eq!(fs::read_to_string(home.join(".kimi/config.toml")).unwrap(), "model = \"k2\"\n");
        assert!(!home.join(".copilot/hooks/code-alert.json").exists());
        assert!(!home.join(".config/opencode/plugins/code-alert.js").exists());
        assert!(read(&home.join(".kiro/agents/dev.json")).get("hooks").is_none());
    }

    #[test]
    fn launcher_is_executable_and_quiet_without_the_app() {
        let home = temp_home("launcher");
        let p = write_launcher(&home, Path::new("/nonexistent/code-alert-bridge")).unwrap();
        let text = fs::read_to_string(&p).unwrap();
        assert!(text.starts_with("#!/bin/sh\n"));
        assert!(!text.contains("CODE_ALERT_SOCKET"), "the launcher looks at the app's own socket and no other");
        let status = std::process::Command::new(&p).arg("--source").arg("claude").status().unwrap();
        assert!(status.success());
    }
}
