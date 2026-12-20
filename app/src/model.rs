//! The list of agent sessions the panel shows, and the rules that move a
//! session from one state to the next as hook events arrive.

use crate::settings::Settings;
use code_alert::agents;
use code_alert::normalize::{normalize, tool_summary, Ask, Kind};
use code_alert::proto::{BridgeContext, Envelope, Reply};
use code_alert::respond::{reply_for, Decision};
use serde_json::Value;
use std::collections::VecDeque;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// Started, nothing asked yet.
    Ready,
    Thinking,
    /// Running a tool; `verb` and `detail` say which.
    Tool,
    /// Its own turn is over, but subagents it started are still running.
    Subagents,
    /// Waiting for allow / deny in the panel.
    NeedsApproval,
    /// Waiting for an answer to its question in the panel.
    Question,
    /// Waiting for a plan to be approved in the panel.
    PlanReview,
    /// Waiting for the person, but only the agent's own window can answer.
    Attention,
    Compacting,
    Done,
    Failed,
}

impl Phase {
    pub fn needs_person(self) -> bool {
        matches!(self, Phase::NeedsApproval | Phase::Question | Phase::PlanReview | Phase::Attention)
    }
    pub fn working(self) -> bool {
        matches!(self, Phase::Thinking | Phase::Tool | Phase::Subagents | Phase::Compacting)
    }
    /// Lower sorts first in the list. A finished session nobody has looked at yet goes above working ones.
    fn rank(self, unread: bool) -> u8 {
        match self {
            Phase::NeedsApproval | Phase::Question | Phase::PlanReview => 0,
            Phase::Attention => 1,
            Phase::Failed => 2,
            Phase::Done if unread => 3,
            Phase::Thinking | Phase::Tool | Phase::Subagents | Phase::Compacting => 4,
            Phase::Done => 5,
            Phase::Ready => 6,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Choice {
    pub label: String,
    pub description: String,
}

#[derive(Clone, Debug)]
pub struct Question {
    pub text: String,
    pub header: String,
    pub choices: Vec<Choice>,
    pub multi: bool,
}

/// Something the agent is held on until the person decides.
#[derive(Clone, Debug)]
pub struct Pending {
    pub conn: u64,
    pub ask: Ask,
    pub event: String,
    pub payload: Value,
    /// When it went on the card; the reminder counts from here.
    pub since: Instant,
    /// When it reached the app. Waiting sessions are listed by this, and it never changes.
    pub arrived: Instant,
    /// The tool the agent wants to use, in the agent's own spelling.
    pub tool: String,
    pub verb: String,
    pub detail: String,
    pub questions: Vec<Question>,
    pub plan: String,
    /// "Always allow" is offered: the reply can carry remembered rules and one suggestion can be sent.
    pub can_always: bool,
    /// What the agent suggested remembering, in the agent's order, with the person's ticks.
    pub suggestions: Vec<Suggestion>,
    /// The "Always allow" list is open on the card.
    pub remember_open: bool,
    /// The action text was cut at the size limit; the request cannot be allowed from the app.
    pub too_large: bool,
    /// The bridge cut text out of this request's hook message, so what the app holds is not all of
    /// it. Whatever it asks, it can only be denied or handed back from the app.
    pub cut: bool,
    /// How many characters of the action text were cut.
    pub not_shown: usize,
    /// The whole action text has been read: it fit in the box, or the box was scrolled to its end.
    /// Set by the code that draws the card.
    pub read: bool,
    // What the person has picked so far:
    pub step: usize,
    pub picked: Vec<Vec<usize>>,
    pub typed: Vec<String>,
    pub feedback: String,
    pub feedback_open: bool,
    pub reminded: bool,
    /// The subagent that asked, when it was not the session itself.
    pub agent_id: Option<String>,
    /// That subagent's name for the card, empty when the session itself asked.
    pub from: String,
}

/// How far a suggested rule reaches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SuggestionKind {
    /// Names a tool and what it may do; starts ticked.
    Narrow,
    /// Reaches wide; shown with a warning and starts unticked.
    Broad,
    /// The app cannot send it; no tick box.
    NotSendable,
}

/// One thing the agent suggested remembering.
#[derive(Clone, Debug)]
pub struct Suggestion {
    /// The agent's own JSON, exactly as received. This is what gets sent back.
    pub entry: Value,
    pub kind: SuggestionKind,
    pub ticked: bool,
}

/// Where a remembered entry is saved, in plain words; `None` for a destination the app does not know.
pub fn save_words(destination: &str) -> Option<&'static str> {
    match destination {
        "session" => Some("until this session ends"),
        "localSettings" => Some("this project, on this Mac only"),
        "projectSettings" => Some("this project, for everyone who uses it"),
        "userSettings" => Some("all your projects"),
        _ => None,
    }
}

/// Commands that run whatever they are handed (shells and interpreters, commands that start
/// another program, runners that fetch a package and run it) or that reach widely by their nature
/// (deleting, copying over, fetching, changing who may do what).
const WIDE_COMMANDS: &[&str] = &[
    "sudo", "su", "doas", "env", "genv", "xargs", "gxargs", "eval", "exec", "source", ".", "sh", "bash", "zsh", "fish", "dash", "ash", "ksh", "mksh", "csh", "tcsh", "pwsh", "nu", "xonsh",
    "busybox", "python", "pythonw", "ipython", "pypy", "node", "nodejs", "ruby", "irb", "perl", "php", "lua", "swift", "java", "rscript", "tclsh", "sqlite3", "osascript", "tsx", "ts-node",
    "find", "gfind", "awk", "gawk", "nawk", "mawk", "nohup", "gnohup", "time", "nice", "gnice", "timeout", "gtimeout", "command", "builtin", "watch", "parallel", "script", "expect", "ssh",
    "open", "xcrun", "arch", "caffeinate", "stdbuf", "setsid", "lockf", "tmux", "screen", "launchctl", "sandbox-exec", "lldb", "vim", "vi", "ex", "nvim", "emacs", "man", "less", "npx",
    "bunx", "pnpx", "uvx", "pipx", "poetry", "pipenv", "bundle", "conda", "dotenv", "direnv", "mise", "nix", "nix-shell", "op", "rm", "dd", "tee", "cp", "mv", "ln", "sed", "tar", "curl",
    "wget", "nc", "scp", "rsync", "chmod", "chown", "kill", "killall", "pkill", "diskutil", "defaults", "security",
];

/// Commands that only look, and not inside files. One of these may end in a wildcard and stay
/// narrow; for any other command nobody listed, what a wildcard would let it take cannot be known.
/// `cat`, `head`, `tail` and `grep` are left out: with a wildcard they read any file there is.
const READ_ONLY: &[&str] =
    &["ls", "pwd", "echo", "wc", "which", "stat", "du", "df", "date", "whoami", "uname", "basename", "dirname", "realpath", "true"];

/// Package and task runners, git and the like. Each runs whatever a project or its settings
/// define, so a rule for one is narrow only when it names an everyday part of it.
const RUNNERS: &[&str] = &["npm", "yarn", "pnpm", "bun", "deno", "make", "just", "cargo", "go", "docker", "podman", "pip", "pip3", "uv", "brew", "git", "gh", "kubectl"];

/// The everyday parts of a runner: first the ones that are narrow written out as a whole command,
/// then the ones that stay narrow with a wildcard on the end. The second list is short because a
/// wildcard also stands for options, and many parts take one that runs a program or writes a file
/// ("git fetch --upload-pack", "npm test --script-shell", "go test -exec", "git diff --output").
fn runner_parts(name: &str) -> (&'static [&'static str], &'static [&'static str]) {
    const LOOK: &[&str] = &["list", "show", "info", "outdated", "version"];
    const CONTAINERS: &[&str] = &["ps", "images", "logs", "version", "info"];
    const CLUSTER: &[&str] = &["get", "describe", "logs", "version"];
    match name {
        "git" => (
            &[
                "status", "diff", "log", "show", "branch", "add", "commit", "fetch", "pull", "push", "checkout", "switch", "stash", "tag", "blame", "remote", "restore", "merge", "rev-parse",
                "ls-files",
            ],
            &["status", "branch", "add", "commit", "checkout", "switch", "tag", "blame", "restore", "rev-parse", "ls-files"],
        ),
        "npm" | "yarn" | "pnpm" | "bun" => {
            (&["test", "lint", "build", "check", "fmt", "format", "typecheck", "version", "outdated", "audit", "list", "ls", "info", "view", "why"], &[])
        }
        "cargo" => (&["test", "build", "check", "fmt", "clippy", "doc", "bench", "run", "version", "tree", "metadata", "audit", "outdated"], &[]),
        "go" => (&["test", "build", "vet", "fmt", "version", "list", "doc"], &[]),
        "deno" => (&["test", "lint", "check", "fmt", "bench", "doc", "info"], &[]),
        "docker" | "podman" => (CONTAINERS, CONTAINERS),
        // Each of these takes an option that names a settings file which runs a program, or a file
        // to write a log to, so none is narrow with a wildcard.
        "kubectl" => (CLUSTER, &[]),
        "pip" | "pip3" | "uv" | "brew" => (LOOK, &[]),
        _ => (&[], &[]),
    }
}

/// Runners whose `run` takes the name of a script the project defines.
const RUN_NEEDS_A_NAME: &[&str] = &["npm", "yarn", "pnpm", "bun"];

/// Runners that take settings on the command line that run anything ("make --eval"), so a rule
/// for one is narrow only when it is the whole command, with no wildcard.
const NO_WILDCARD: &[&str] = &["make", "just"];

/// Tools whose rule is a path.
const FILE_TOOLS: &[&str] = & ["Edit", "Write", "MultiEdit", "NotebookEdit", "Read", "Glob", "Grep", "LS"];

/// Whether a word is plain enough to be read as the name it spells.
fn plain_word(word: &str) -> bool {
    !word.is_empty() && word.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '/' | '+' | '-'))
}

fn bash_rule_is_broad(content: &str) -> bool {
    // More than one command, one command's output run as another, or anything a shell reads as
    // more than the letters written: quotes, backslashes, variables, redirection, subshells, braces.
    const SHELL_MARKS: [char; 20] = [';', '|', '&', '`', '$', '"', '\'', '\\', '<', '>', '(', ')', '{', '}', '!', '?', '[', ']', '\n', '\r'];
    if content.contains(SHELL_MARKS) {
        return true;
    }
    // A rule may end in one wildcard, written ":*" or " *". A wildcard anywhere else can stand for
    // any command or any part of one.
    let trimmed = content.trim();
    let (body, wildcard) = match trimmed.strip_suffix(":*").or_else(|| trimmed.strip_suffix(" *")) {
        Some(body) => (body, true),
        None => (trimmed, false),
    };
    if body.contains('*') {
        return true;
    }
    let mut words = body.split_whitespace();
    let Some(first) = words.next() else { return true };
    if !plain_word(first) {
        return true;
    }
    // The folder a command is in and the capitals in its name do not change what it runs.
    let name = first.rsplit('/').next().unwrap_or(first).to_lowercase();
    let name = name.as_str();
    // Not a command at all: a lone dash, or only dots.
    if name.is_empty() || name.starts_with('-') || name.chars().all(|c| c == '.') {
        return true;
    }
    // Shells and interpreters are also installed under a name with a version on the end
    // ("python3.12", "zsh-5.9").
    let unversioned = name.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.' || c == '-');
    if WIDE_COMMANDS.contains(&name) || (!unversioned.is_empty() && WIDE_COMMANDS.contains(&unversioned)) {
        return true;
    }
    if !RUNNERS.contains(&name) {
        // A command nobody listed is narrow written out as it will run. With a wildcard it is
        // narrow only when it is one that just looks, named without a folder in front.
        return wildcard && (first.contains('/') || !READ_ONLY.contains(&name));
    }
    let Some(part) = words.next() else { return true };
    if !plain_word(part) || part.starts_with('-') {
        return true;
    }
    if NO_WILDCARD.contains(&name) {
        // The whole command is written out: a target of the project's own.
        return wildcard;
    }
    if name == "gh" {
        // Only looking at things: "gh pr view", "gh issue list".
        let looks = words.next().is_some_and(|what| ["view", "list", "status", "diff", "checks"].contains(&what));
        return !(["pr", "issue", "repo", "release", "run"].contains(&part) && looks);
    }
    if (part == "run" || part == "run-script") && RUN_NEEDS_A_NAME.contains(&name) {
        // A script of the project's, named, and nothing a wildcard could add to.
        let named = words.next().is_some_and(|script| !script.starts_with('-') && script.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '/' | '+' | '-' | ':')));
        return wildcard || !named;
    }
    let (whole, with_wildcard) = runner_parts(name);
    !(if wildcard { with_wildcard } else { whole }).contains(&part)
}

/// A path rule is broad when it reaches more than files named in the project: a whole tree or
/// folder, a hidden file or folder, somewhere it climbs to, the home folder or a full address, or
/// any name a wildcard or an escape could stand for. The one wildcard that stays narrow is
/// "every file of one kind in a folder" (`docs/*.md`).
fn path_rule_is_broad(content: &str) -> bool {
    // Space around a path may be dropped by whoever reads the rule, making it another path.
    if content != content.trim() {
        return true;
    }
    if content.contains(['\\', '[', ']', '?', '{', '}']) || content.contains("**") || content.starts_with('~') || content.starts_with("//") {
        return true;
    }
    if content.ends_with('/') || content.split('/').any(|part| part == ".." || (part.len() > 1 && part.starts_with('.'))) {
        return true;
    }
    let mut parts: Vec<&str> = content.split('/').collect();
    let last = parts.pop().unwrap_or("");
    if parts.iter().any(|part| part.contains('*')) {
        return true;
    }
    // The last part names a file: it has an ending, and a wildcard only as the whole name before it.
    let Some((stem, ending)) = last.rsplit_once('.') else { return true };
    let plain_ending = !ending.is_empty() && ending.chars().all(|c| c.is_ascii_alphanumeric());
    // "Every file of one kind" needs a folder in front: by itself it reaches every folder there
    // is, hidden ones included.
    !plain_ending || stem.is_empty() || (stem.contains('*') && (stem != "*" || parts.is_empty()))
}

/// A rule is broad when it has no content, its content is only wildcard and path characters, or
/// it reaches more than one named thing: see `bash_rule_is_broad` and `path_rule_is_broad`. A web
/// rule is broad when its address has a wildcard. What a rule for a tool this code does not know
/// reaches cannot be judged, so it is broad too.
fn rule_is_broad(rule: &Value, tool: &str) -> bool {
    let Some(content) = rule.get("ruleContent").filter(|c| !c.is_null()) else { return true };
    let Some(content) = content.as_str() else { return true };
    if content.chars().all(|c| matches!(c, '*' | ':' | '/' | '~' | '.')) {
        return true;
    }
    match tool {
        "Bash" => bash_rule_is_broad(content),
        "WebFetch" => content.contains('*'),
        "WebSearch" => false,
        t if FILE_TOOLS.contains(&t) => path_rule_is_broad(content),
        _ => true,
    }
}

/// What a suggestion would allow, in plain words. Hidden characters and line breaks in the agent's
/// text are shown as `<U+XXXX>` markers (AP1.3); the entry itself is never changed.
pub fn suggestion_words(entry: &Value) -> String {
    let words = plain_suggestion_words(entry);
    reveal(&words, true, &mut false)
}

fn plain_suggestion_words(entry: &Value) -> String {
    let name = |v: &Value| v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string());
    match entry.get("type").and_then(Value::as_str) {
        Some("addRules") => {
            let rules: Vec<String> = entry
                .get("rules")
                .and_then(Value::as_array)
                .map(|r| {
                    r.iter()
                        .map(|rule| {
                            let tool = rule.get("toolName").map(name).unwrap_or_else(|| "a tool".into());
                            match rule.get("ruleContent").and_then(Value::as_str).filter(|c| !c.is_empty()) {
                                Some(c) => format!("{tool} “{c}”"),
                                None => format!("every {tool} use"),
                            }
                        })
                        .collect()
                })
                .unwrap_or_default();
            format!("Allow {}", rules.join(", "))
        }
        Some("setMode") => format!("Switch to the “{}” mode", entry.get("mode").map(name).unwrap_or_default()),
        Some("addDirectories") => {
            let dirs: Vec<String> = entry.get("directories").and_then(Value::as_array).map(|d| d.iter().map(name).collect()).unwrap_or_default();
            format!("Give access to {}", dirs.join(", "))
        }
        Some(other) => format!("“{other}” suggestion"),
        None => "Unreadable suggestion".into(),
    }
}

/// Sorts one entry of the agent's `permission_suggestions` (AP4.3).
pub fn classify_suggestion(entry: &Value) -> SuggestionKind {
    let known = entry.get("destination").and_then(Value::as_str).and_then(save_words).is_some();
    if !known {
        return SuggestionKind::NotSendable;
    }
    match entry.get("type").and_then(Value::as_str) {
        Some("setMode") | Some("addDirectories") => SuggestionKind::Broad,
        Some("addRules") if entry.get("behavior").and_then(Value::as_str) == Some("allow") => {
            let Some(rules) = entry.get("rules").and_then(Value::as_array).filter(|r| !r.is_empty()) else { return SuggestionKind::NotSendable };
            let mut broad = false;
            for rule in rules {
                match rule.get("toolName").and_then(Value::as_str).filter(|t| !t.is_empty()) {
                    Some(tool) => broad |= rule_is_broad(rule, tool),
                    None => return SuggestionKind::NotSendable,
                }
            }
            if broad {
                SuggestionKind::Broad
            } else {
                SuggestionKind::Narrow
            }
        }
        _ => SuggestionKind::NotSendable,
    }
}

/// The agent's suggestions for a request, when the reply can carry them at all.
fn read_suggestions(source: &str, event: &str, payload: &Value) -> Vec<Suggestion> {
    if source == "cursor" || event != "PermissionRequest" {
        return vec![];
    }
    payload
        .get("permission_suggestions")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .map(|entry| {
                    let kind = classify_suggestion(entry);
                    Suggestion { entry: entry.clone(), kind, ticked: kind == SuggestionKind::Narrow }
                })
                .collect()
        })
        .unwrap_or_default()
}

/// A subagent a session has started and that has not finished yet.
#[derive(Clone, Debug)]
pub struct Subagent {
    pub id: String,
    /// Its kind as the agent names it, e.g. "Explore".
    pub kind: String,
    /// What it was asked to do, when the agent said.
    pub task: String,
    pub verb: String,
    pub detail: String,
    /// The agent said it runs in the background, so it outlives the session's own turn.
    background: bool,
    pub started: Instant,
    pub updated: Instant,
    /// When it finished; `None` while it runs.
    pub ended: Option<Instant>,
}

impl Subagent {
    /// What to call it: its kind with its task, or whichever of the two is known.
    pub fn name(&self) -> String {
        match (self.kind.is_empty(), self.task.is_empty()) {
            (false, false) => format!("{} ({})", self.kind, one_line(&self.task, 60)),
            (true, false) => one_line(&self.task, 60),
            (false, true) => self.kind.clone(),
            (true, true) => "Subagent".into(),
        }
    }

    /// The fewest words that tell it apart, for use inside a sentence.
    fn short_name(&self) -> String {
        if self.task.is_empty() {
            self.name()
        } else {
            one_line(&self.task, 60)
        }
    }

    /// What it is doing right now; a command reads as one typed at a prompt.
    pub fn activity(&self, waiting: bool) -> String {
        if waiting {
            "Needs your approval".into()
        } else if self.verb.is_empty() {
            "Thinking…".into()
        } else if self.verb == "Running" && !self.detail.is_empty() {
            format!("$ {}", one_line(&self.detail, 90))
        } else {
            format!("{} {}", self.verb, one_line(&self.detail, 90)).trim_end().to_string()
        }
    }
}

/// A subagent still running in the background, as Claude Code lists it when a turn ends.
struct Listed {
    id: String,
    kind: String,
    task: String,
    /// One started with a name. Its entry need not carry the id its own events do.
    teammate: bool,
}

/// The list in the event that ends a turn. `None` when the event has no such list.
fn background_subagents(payload: &Value) -> Option<Vec<Listed>> {
    let list = payload.get("background_tasks")?.as_array()?;
    let get = |t: &Value, k: &str| t.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let running = list
        .iter()
        .filter(|t| matches!(get(t, "type").as_str(), "subagent" | "teammate") && get(t, "status") == "running" && !get(t, "id").is_empty())
        .map(|t| Listed { id: get(t, "id"), kind: get(t, "agent_type"), task: get(t, "description"), teammate: get(t, "type") == "teammate" })
        .collect();
    Some(running)
}

/// Claude Code hands a session the reports of its subagents, and messages from other sessions, as prompts.
/// The person did not type those. Notes to the model may stand in front of them.
fn is_task_report(prompt: &str) -> bool {
    let mut text = prompt.trim_start();
    while let Some((_, after)) = text.strip_prefix("<system-reminder>").and_then(|t| t.split_once("</system-reminder>")) {
        text = after.trim_start();
    }
    ["<task-notification>", "<agent-message", "Another Claude session sent a message:"].iter().any(|start| text.starts_with(start))
}


/// Subagents that have sent nothing for this long are taken to be gone.
const SUBAGENT_SILENCE: Duration = Duration::from_secs(30 * 60);

/// The names agents give the tool that starts a subagent.
fn starts_subagent(tool: &str) -> bool {
    matches!(tool, "Task" | "Agent" | "spawn_agent")
}

fn phase_for(ask: Ask) -> Phase {
    match ask {
        Ask::Approval => Phase::NeedsApproval,
        Ask::Question => Phase::Question,
        Ask::Plan => Phase::PlanReview,
    }
}

/// How often a session that already has a name is checked for a new one while it works.
const TITLE_RECHECK: Duration = Duration::from_secs(10);

/// Where a session's title came from; a later kind replaces an earlier one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum TitleFrom {
    Prompt,
    Agent,
    Person,
}

#[derive(Clone, Debug)]
pub struct Session {
    pub key: String,
    pub source: String,
    pub cwd: String,
    pub project: String,
    /// The git worktree it works in, when that is not the project's main folder.
    pub worktree: String,
    /// The name the agent or the person gave the session; until there is one, its first prompt.
    pub title: String,
    title_from: TitleFrom,
    /// When the transcript was last read for a name.
    title_checked: Option<Instant>,
    pub last_prompt: String,
    pub phase: Phase,
    before_compact: Phase,
    pub verb: String,
    pub detail: String,
    /// The agent's last reply, shown when it finishes.
    pub message: String,
    pub model: String,
    /// Subagents this session is running right now, oldest first.
    pub subagents: Vec<Subagent>,
    /// Subagents that finished since the person's last prompt, oldest first.
    pub finished: Vec<Subagent>,
    /// "Start a subagent" calls that have not been matched to a subagent yet: (kind, task).
    launches: Vec<(String, String)>,
    /// The session's own turn ended while subagents were still running in the background.
    turn_over: bool,
    /// When the person's last prompt set it to work; nothing between turns.
    turn_started: Option<Instant>,
    /// How much of the turn it spent waiting for the person.
    waited: Duration,
    /// The subagent whose request the panel could only point at (`Phase::Attention`).
    attention_by: Option<String>,
    auto_seq: u32,
    /// Requests waiting behind the one on the card.
    backlog: VecDeque<Pending>,
    pub started: Instant,
    pub updated: Instant,
    pub phase_since: Instant,
    /// Made up for a preview. The mark, not the key, makes a session a sample.
    pub sample: bool,
    pub ctx: BridgeContext,
    pub pending: Option<Pending>,
    /// Finished and not looked at yet.
    pub unread: bool,
    /// The last turn finished after more work than the person calls long.
    pub long_finish: bool,
}

/// Which session a click or answer is for. The sample mark is part of it, so a sample and a real
/// session with the same key are never mistaken for each other.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionRef {
    pub key: String,
    pub sample: bool,
}

impl SessionRef {
    pub fn of(s: &Session) -> Self {
        Self { key: s.key.clone(), sample: s.sample }
    }
}

/// The request an answer was made for: its session and its connection number.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RequestRef {
    pub session: SessionRef,
    pub conn: u64,
}

impl RequestRef {
    pub fn of(s: &Session, p: &Pending) -> Self {
        Self { session: SessionRef::of(s), conn: p.conn }
    }
}

/// Things the rest of the app should do after an event was applied.
#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    Sound(&'static str),
    /// Open the panel because someone is needed. Carries the session key.
    RevealForAttention(String),
    /// Open the panel briefly because a turn ended. Carries the session key.
    RevealForDone(String),
    /// Answer a waiting bridge right away.
    Reply(u64, Reply),
}

#[derive(Default)]
pub struct Store {
    pub sessions: Vec<Session>,
    /// Requests that left their card (answered, removed, closed or released) within the last
    /// `STEADY`, with when. The cards below one may slide up before the next frame is drawn, so
    /// their one second starts again from here (AP2.3).
    left: Vec<(RequestRef, Instant)>,
}

fn folder_name(path: &str) -> String {
    path.trim_end_matches('/').rsplit('/').next().unwrap_or("").to_string()
}

/// The project a folder belongs to and the git worktree it is in, if any. Agents move around inside a
/// project, so this looks upwards for the repository; outside one, the folder itself is the project.
fn project_and_worktree(cwd: &str) -> (String, String) {
    for dir in std::path::Path::new(cwd).ancestors() {
        let git = dir.join(".git");
        let here = folder_name(&dir.to_string_lossy());
        if git.is_dir() {
            return (here, String::new());
        }
        // In a worktree `.git` is a small file that points into the main repository.
        if git.is_file() {
            let text = std::fs::read_to_string(&git).unwrap_or_default();
            return match text.trim().strip_prefix("gitdir: ").and_then(|p| p.split_once("/.git/worktrees/")) {
                Some((main, _)) => (folder_name(main), here),
                None => (here, String::new()),
            };
        }
    }
    (folder_name(cwd), String::new())
}

pub fn one_line(text: &str, max: usize) -> String {
    let flat: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() > max {
        let cut: String = flat.chars().take(max.saturating_sub(1)).collect();
        format!("{cut}…")
    } else {
        flat
    }
}

fn parse_questions(input: &Value) -> Vec<Question> {
    input
        .get("questions")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .map(|q| Question {
                    text: q.get("question").and_then(Value::as_str).unwrap_or("").to_string(),
                    header: q.get("header").and_then(Value::as_str).unwrap_or("").to_string(),
                    multi: q.get("multiSelect").and_then(Value::as_bool).unwrap_or(false),
                    choices: q
                        .get("options")
                        .and_then(Value::as_array)
                        .map(|opts| {
                            opts.iter()
                                .map(|o| Choice {
                                    label: o.get("label").and_then(Value::as_str).unwrap_or("").to_string(),
                                    description: o.get("description").and_then(Value::as_str).unwrap_or("").to_string(),
                                })
                                .collect()
                        })
                        .unwrap_or_default(),
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Reads the agent's last reply from the end of a Claude-style transcript file
/// (one JSON object per line). Only the tail of the file is read.
pub fn last_reply_from_transcript(path: &str) -> Option<String> {
    let text = transcript_tail(path)?;
    for line in text.lines().rev() {
        let Ok(v) = serde_json::from_str::<Value>(line) else { continue };
        if v.get("type").and_then(Value::as_str) != Some("assistant") {
            continue;
        }
        let content = v.get("message").and_then(|m| m.get("content"))?;
        if let Some(s) = content.as_str() {
            return Some(s.to_string());
        }
        let mut out = String::new();
        for part in content.as_array()? {
            if part.get("type").and_then(Value::as_str) == Some("text") {
                if let Some(t) = part.get("text").and_then(Value::as_str) {
                    if !out.is_empty() {
                        out.push('\n');
                    }
                    out.push_str(t);
                }
            }
        }
        if !out.trim().is_empty() {
            return Some(out);
        }
    }
    None
}

/// "1 subagent", "3 subagents".
pub fn count_subagents(n: usize) -> String {
    format!("{n} subagent{}", if n == 1 { "" } else { "s" })
}

/// The end of a transcript file, as text.
fn transcript_tail(path: &str) -> Option<String> {
    use std::io::{Read, Seek, SeekFrom};
    // Only a plain file: opening a pipe that nobody writes to would wait for ever.
    if !std::fs::metadata(path).ok()?.is_file() {
        return None;
    }
    let mut f = std::fs::File::open(path).ok()?;
    let len = f.metadata().ok()?.len();
    let take = len.min(256 * 1024);
    f.seek(SeekFrom::Start(len - take)).ok()?;
    let mut buf = Vec::with_capacity(take as usize);
    f.take(take).read_to_end(&mut buf).ok()?;
    Some(String::from_utf8_lossy(&buf).into_owned())
}

/// The session's name in a Claude Code transcript: the one the person chose, otherwise the one Claude
/// made up. Claude repeats them as the file grows, so the end of the file is enough.
fn title_from_transcript(path: &str) -> Option<(TitleFrom, String)> {
    let text = transcript_tail(path)?;
    let mut made_up = None;
    for line in text.lines().rev().filter(|l| l.contains("-title\"")) {
        let Ok(v) = serde_json::from_str::<Value>(line) else { continue };
        let get = |k: &str| v.get(k).and_then(Value::as_str).filter(|t| !t.trim().is_empty()).map(str::to_string);
        match v.get("type").and_then(Value::as_str) {
            Some("custom-title") => {
                if let Some(t) = get("customTitle") {
                    return Some((TitleFrom::Person, t));
                }
            }
            // Claude names a session "Empty session" when it had nothing to go on, and keeps saying so.
            Some("ai-title") if made_up.is_none() => made_up = get("aiTitle").filter(|t| !t.trim().eq_ignore_ascii_case("empty session")),
            _ => {}
        }
    }
    made_up.map(|t| (TitleFrom::Agent, t))
}

impl Session {
    fn new(key: String, source: &str, now: Instant) -> Self {
        Self {
            key,
            source: source.to_string(),
            cwd: String::new(),
            project: String::new(),
            worktree: String::new(),
            title: String::new(),
            title_from: TitleFrom::Prompt,
            title_checked: None,
            last_prompt: String::new(),
            phase: Phase::Ready,
            before_compact: Phase::Ready,
            verb: String::new(),
            detail: String::new(),
            message: String::new(),
            model: String::new(),
            subagents: vec![],
            finished: vec![],
            launches: vec![],
            turn_over: false,
            turn_started: None,
            waited: Duration::ZERO,
            attention_by: None,
            auto_seq: 0,
            backlog: VecDeque::new(),
            started: now,
            updated: now,
            phase_since: now,
            sample: false,
            ctx: BridgeContext::default(),
            pending: None,
            unread: false,
            long_finish: false,
        }
    }

    fn set_phase(&mut self, phase: Phase, now: Instant) {
        if self.phase != phase {
            if self.phase.needs_person() {
                self.waited += now.saturating_duration_since(self.phase_since);
            }
            self.phase = phase;
            self.phase_since = now;
        }
    }

    /// Closes the turn and says how long the agent worked on it, without the time it waited for the person.
    fn end_turn(&mut self, now: Instant) -> Duration {
        let took = self.turn_started.take().map(|t| now.saturating_duration_since(t)).unwrap_or_default();
        took.saturating_sub(std::mem::take(&mut self.waited))
    }

    /// What the session goes back to once nobody is asked anything.
    fn resting(&self) -> Phase {
        if self.turn_over && !self.subagents.is_empty() {
            Phase::Subagents
        } else {
            Phase::Thinking
        }
    }

    /// Moves a running subagent to the finished ones.
    fn finish_subagent(&mut self, pos: usize, now: Instant) {
        let mut a = self.subagents.remove(pos);
        a.ended = Some(now);
        self.finished.push(a);
        if self.finished.len() > 50 {
            self.finished.remove(0);
        }
    }

    /// A subagent left the list. When it was the last one a finished turn was waiting for, the session is
    /// finished too. No sound: the agent normally picks up its report and ends another turn right after.
    fn subagent_left(&mut self, now: Instant) {
        if self.phase == Phase::Subagents && self.subagents.is_empty() {
            self.turn_over = false;
            self.set_phase(Phase::Done, now);
        }
    }

    /// The session's turn has ended: settles which of its subagents go on. Returns whether any do.
    fn subagents_after_turn(&mut self, payload: &Value, now: Instant) -> bool {
        // An agent that gives no list says nothing either way: those still running are taken to go on.
        let Some(running) = background_subagents(payload) else {
            self.subagents.iter_mut().for_each(|a| a.background = true);
            return !self.subagents.is_empty();
        };
        let mut named: Vec<String> = running.iter().map(|l| l.id.clone()).collect();
        for l in &running {
            // A teammate listed under an id none of ours has is taken to be the oldest running
            // subagent the list has not named, so that it is not shown twice.
            let known = self.subagents.iter().any(|a| a.id == l.id);
            let stand_in = || self.subagents.iter().find(|a| !named.contains(&a.id)).map(|a| a.id.clone());
            let id = if l.teammate && !known { stand_in().unwrap_or_else(|| l.id.clone()) } else { l.id.clone() };
            named.push(id.clone());
            let a = self.subagent_mut(&id, Some(l.kind.as_str()).filter(|k| !k.is_empty()), Some(l.task.as_str()), now);
            if !l.task.is_empty() {
                a.task = l.task.clone();
            }
            a.background = true;
            a.updated = now;
        }
        // The agent's list is the whole of it: one it does not name has stopped, heard or not.
        while let Some(pos) = self.subagents.iter().position(|a| !named.contains(&a.id)) {
            self.finish_subagent(pos, now);
        }
        !self.subagents.is_empty()
    }

    /// Word from a subagent at work. When the session's own turn is over, the session waits for it,
    /// and what the subagent asks outlives the session's turns.
    fn heard_at_work(&mut self, id: &str, now: Instant) {
        if self.phase == Phase::Done {
            self.turn_over = true;
            self.set_phase(Phase::Subagents, now);
        }
        if self.turn_over {
            if let Some(a) = self.subagents.iter_mut().find(|a| a.id == id) {
                a.background = true;
            }
        }
    }

    /// Finds the subagent an event came from, adding it when this is the first we hear of it.
    fn subagent_mut(&mut self, id: &str, kind: Option<&str>, task: Option<&str>, now: Instant) -> &mut Subagent {
        if let Some(pos) = self.subagents.iter().position(|a| a.id == id) {
            if self.subagents[pos].kind.is_empty() {
                if let Some(k) = kind {
                    self.subagents[pos].kind = k.to_string();
                }
            }
            return &mut self.subagents[pos];
        }
        // One that finished earlier was sent another message: it goes on as the same subagent.
        if let Some(pos) = self.finished.iter().position(|a| a.id == id) {
            let mut a = self.finished.remove(pos);
            a.ended = None;
            a.started = now;
            a.updated = now;
            self.subagents.push(a);
            return self.subagents.last_mut().expect("just pushed");
        }
        let kind = kind.unwrap_or("").to_string();
        let mut task = task.unwrap_or("").to_string();
        // The session said what it was handing over just before the subagent started.
        let launch = self
            .launches
            .iter()
            .position(|l| !kind.is_empty() && l.0.eq_ignore_ascii_case(&kind))
            .or_else(|| self.launches.iter().position(|l| l.0.is_empty() || kind.is_empty()));
        if let Some(pos) = launch {
            let (_, said) = self.launches.remove(pos);
            if task.is_empty() {
                task = said;
            }
        }
        self.subagents.push(Subagent { id: id.to_string(), kind, task, verb: String::new(), detail: String::new(), background: false, started: now, updated: now, ended: None });
        self.subagents.last_mut().expect("just pushed")
    }

    /// True while this subagent has a request waiting for the person.
    pub fn subagent_waiting(&self, id: &str) -> bool {
        self.pending.iter().chain(self.backlog.iter()).any(|p| p.agent_id.as_deref() == Some(id))
    }

    /// How many requests wait behind the one on the card.
    pub fn queued(&self) -> usize {
        self.backlog.len()
    }

    /// Puts the next waiting request on the card. Returns false when there is none.
    fn promote(&mut self, now: Instant) -> bool {
        if self.pending.is_some() {
            return true;
        }
        let Some(mut next) = self.backlog.pop_front() else { return false };
        next.since = now;
        let phase = phase_for(next.ask);
        self.pending = Some(next);
        self.set_phase(phase, now);
        true
    }

    /// The card was settled: show the next request, or go back to work.
    fn after_settled(&mut self, now: Instant) {
        if !self.promote(now) {
            self.verb.clear();
            self.detail.clear();
            self.set_phase(self.resting(), now);
        }
    }

    /// The line under the title: what the session is doing right now.
    pub fn status_text(&self) -> String {
        let text = self.phase_text();
        if self.sample {
            format!("Sample · {text}")
        } else {
            text
        }
    }

    pub fn phase_text(&self) -> String {
        match self.phase {
            Phase::Ready => "Ready".into(),
            Phase::Thinking => "Thinking".into(),
            Phase::Tool => {
                if self.detail.is_empty() {
                    self.verb.clone()
                } else {
                    format!("{} {}", self.verb, one_line(&self.detail, 90))
                }
            }
            Phase::Subagents => format!("Waiting for {}", count_subagents(self.subagents.len())),
            Phase::NeedsApproval => "Needs your approval".into(),
            Phase::Question => "Has a question for you".into(),
            Phase::PlanReview => "Has a plan to review".into(),
            Phase::Attention => {
                if self.detail.is_empty() {
                    "Waiting for you".into()
                } else {
                    one_line(&self.detail, 90)
                }
            }
            Phase::Compacting => "Tidying its memory".into(),
            Phase::Done => "Finished".into(),
            Phase::Failed => {
                if self.detail.is_empty() {
                    "Stopped with an error".into()
                } else {
                    format!("Error: {}", one_line(&self.detail, 80))
                }
            }
        }
    }

    /// How long it has been silent, when it is at work and that is at least `after`. A long command
    /// looks the same as one that hangs: neither says anything until it ends.
    pub fn stalled(&self, after: Duration, now: Instant) -> Option<Duration> {
        let quiet = now.saturating_duration_since(self.updated);
        (!after.is_zero() && self.phase.working() && self.pending.is_none() && quiet >= after).then_some(quiet)
    }

    pub fn display_title(&self) -> String {
        if !self.title.is_empty() {
            one_line(&self.title, 70)
        } else if !self.project.is_empty() {
            self.project.clone()
        } else {
            agents::display(&self.source).0
        }
    }
}

impl Store {
    /// The session `r` names: same key and same sample mark.
    pub fn find(&self, r: &SessionRef) -> Option<&Session> {
        self.sessions.iter().find(|s| s.sample == r.sample && s.key == r.key)
    }

    pub fn find_mut(&mut self, r: &SessionRef) -> Option<&mut Session> {
        self.sessions.iter_mut().find(|s| s.sample == r.sample && s.key == r.key)
    }

    /// The real session with this key; a sample with an equal key is never it.
    fn find_real(&self, key: &str) -> Option<&Session> {
        self.sessions.iter().find(|s| !s.sample && s.key == key)
    }

    fn find_real_mut(&mut self, key: &str) -> Option<&mut Session> {
        self.sessions.iter_mut().find(|s| !s.sample && s.key == key)
    }

    /// Adds the sample sessions of `demo`, replacing any samples already listed. Real sessions stay.
    pub fn show_samples(&mut self, mut demo: Store) {
        self.clear_samples();
        for s in &mut demo.sessions {
            s.sample = true;
        }
        self.sessions.append(&mut demo.sessions);
    }

    /// Removes the sample sessions and nothing else.
    pub fn clear_samples(&mut self) {
        let gone: Vec<RequestRef> = self.sessions.iter().filter(|s| s.sample).filter_map(|s| s.pending.as_ref().map(|p| RequestRef::of(s, p))).collect();
        let now = Instant::now();
        for r in gone {
            self.card_left(r, now);
        }
        self.sessions.retain(|s| !s.sample);
    }

    /// Sets a sample session's state directly: its phase and the request on its card. No event from
    /// an agent ever reaches a sample (AP3.3), so the setup tour moves its own session this way
    /// (Panel PN14.7). Only a sample is ever changed; for a real session, or none, it does nothing
    /// and says so.
    pub fn drive_sample(&mut self, r: &SessionRef, phase: Phase, pending: Option<Pending>, now: Instant) -> bool {
        if !r.sample {
            return false;
        }
        let Some(s) = self.find_mut(r) else { return false };
        let left = s.pending.take().map(|p| RequestRef::of(s, &p));
        s.backlog.clear();
        s.pending = pending.map(|mut p| {
            p.since = now;
            p.arrived = now;
            p
        });
        s.verb.clear();
        s.detail.clear();
        s.set_phase(phase, now);
        s.unread = phase == Phase::Done;
        s.updated = now;
        if let Some(r) = left {
            self.card_left(r, now);
        }
        true
    }

    /// Request `r` left its card at `now`.
    fn card_left(&mut self, r: RequestRef, now: Instant) {
        self.left.retain(|(_, t)| now.saturating_duration_since(*t) < STEADY);
        self.left.push((r, now));
    }

    /// No card drawn above `target` in the last report has lost its request within `STEADY`:
    /// `target` cannot have slid into its place since that report.
    fn nothing_left_above(&self, watch: &OnScreen, target: &RequestRef, now: Instant) -> bool {
        !self.left.iter().any(|(r, t)| now.saturating_duration_since(*t) < STEADY && watch.above(r, target))
    }

    /// Sessions in the order the panel lists them. Those with a request on the card come first,
    /// earliest-arrived request first, so a later request never moves above one already shown.
    /// The rest follow: waiting for you, finished but not looked at, working, finished; newest activity first within each group.
    pub fn ordered(&self) -> Vec<usize> {
        use std::cmp::Ordering;
        let mut idx: Vec<usize> = (0..self.sessions.len()).collect();
        idx.sort_by(|&a, &b| {
            let (sa, sb) = (&self.sessions[a], &self.sessions[b]);
            match (sa.pending.as_ref(), sb.pending.as_ref()) {
                (Some(pa), Some(pb)) => pa.arrived.cmp(&pb.arrived),
                (Some(_), None) => Ordering::Less,
                (None, Some(_)) => Ordering::Greater,
                (None, None) => sa.phase.rank(sa.unread).cmp(&sb.phase.rank(sb.unread)).then(sb.updated.cmp(&sa.updated)),
            }
        });
        idx
    }

    pub fn waiting_count(&self) -> usize {
        self.sessions.iter().filter(|s| s.phase.needs_person()).count()
    }

    pub fn working_count(&self) -> usize {
        self.sessions.iter().filter(|s| s.phase.working()).count()
    }

    /// The session the collapsed pill should describe.
    pub fn headline(&self) -> Option<&Session> {
        self.ordered().first().map(|&i| &self.sessions[i])
    }

    /// Applies one bridge message. `conn` identifies the bridge when it is waiting for an answer.
    pub fn apply(&mut self, env: &Envelope, conn: u64, settings: &Settings, now: Instant) -> Vec<Effect> {
        let mut effects = vec![];
        let fallback = format!("pid-{}", env.ctx.ppid);
        let mut n = normalize(&env.source, &env.event, &env.payload, &fallback, &env.ctx.cwd);
        let key = format!("{}:{}", env.source, n.session_id);
        // A turn that ends inside a subagent ends the subagent, not the session.
        // The same for one that fails there: the session it works for goes on.
        if matches!(n.kind, Kind::Done | Kind::Failed) && n.agent_id.is_some() {
            n.kind = Kind::SubagentStop;
        }
        // Cursor asks through its "before" events; they become approvals only when the person switched that on.
        if n.kind == Kind::ToolStart && env.wait && env.source == "cursor" && settings.cursor_answers {
            n.kind = Kind::Permission;
        }

        if n.kind == Kind::SessionEnd {
            if let Some(pos) = self.sessions.iter().position(|s| !s.sample && s.key == key) {
                let gone = self.sessions.remove(pos);
                if let Some(p) = gone.pending.as_ref() {
                    self.card_left(RequestRef::of(&gone, p), now);
                }
                for p in gone.pending.into_iter().chain(gone.backlog) {
                    effects.push(Effect::Reply(p.conn, reply_for(&gone.source, &p.event, &p.payload, &Decision::PassThrough)));
                }
            }
            return effects;
        }

        let is_new = self.find_real(&key).is_none();
        if is_new {
            self.sessions.push(Session::new(key.clone(), &env.source, now));
        }
        let s = self.find_real_mut(&key).expect("session was just added");
        s.updated = now;
        if !env.ctx.tty.is_empty() || !env.ctx.env.is_empty() || s.ctx.ppid == 0 {
            s.ctx = env.ctx.clone();
        }
        // A subagent may work in its own folder, with its own model; the row describes the session.
        let own = n.agent_id.is_none();
        if let Some(cwd) = n.cwd.as_ref().filter(|_| own || s.cwd.is_empty()) {
            if s.cwd != *cwd {
                s.cwd = cwd.clone();
                (s.project, s.worktree) = project_and_worktree(cwd);
            }
        }
        if let Some(model) = n.model.as_ref().filter(|_| own) {
            s.model = model.clone();
        }
        // Claude names a session shortly after its first prompt; once named, look again only between turns.
        let turn_edge = matches!(n.kind, Kind::Prompt | Kind::Done);
        // A session can be renamed in the middle of a long turn, so a named one is looked at now and then too.
        let tool = matches!(n.kind, Kind::ToolStart | Kind::ToolEnd);
        let due = s.title_checked.map(|t| now.saturating_duration_since(t) >= TITLE_RECHECK).unwrap_or(true);
        let working = tool && (s.title_from == TitleFrom::Prompt || due);
        if env.source == "claude" && own && (turn_edge || working) {
            s.title_checked = Some(now);
            if let Some((from, title)) = n.transcript.as_deref().and_then(title_from_transcript) {
                if from >= s.title_from {
                    s.title = title;
                    s.title_from = from;
                }
            }
        }

        let task_report = n.kind == Kind::Prompt && n.prompt.as_deref().map(is_task_report).unwrap_or(false);
        let goes_on = n.kind == Kind::Done && s.subagents_after_turn(&env.payload, now);

        // A later event from whoever asked means the request was settled elsewhere. Events from the
        // session's other subagents say nothing about it, so the card stays.
        let mut left = None;
        if n.kind != Kind::Permission && n.kind != Kind::Notice && n.kind != Kind::Activity {
            // Nor does the session's own turn say anything about a subagent that runs in the background.
            let turn_change = matches!(n.kind, Kind::Prompt | Kind::Done | Kind::Failed | Kind::SessionStart) && !task_report;
            let background: Vec<String> = s.subagents.iter().filter(|a| a.background).map(|a| a.id.clone()).collect();
            let outlives = |p: &Pending| p.agent_id.as_ref().map(|id| background.contains(id)).unwrap_or(false);
            // A subagent event that does not say which subagent it is about names nobody: it is not
            // word from the session itself, so it settles nothing the session asked.
            let nameless = n.agent_id.is_none() && matches!(n.kind, Kind::SubagentStart | Kind::SubagentStop);
            let settled = |p: &Pending| (p.agent_id == n.agent_id && !nameless) || (turn_change && !outlives(p));
            let mut released = vec![];
            if s.pending.as_ref().map(&settled).unwrap_or(false) {
                left = s.pending.as_ref().map(|p| RequestRef::of(s, p));
                released.extend(s.pending.take());
            }
            let (gone, kept): (Vec<Pending>, Vec<Pending>) = std::mem::take(&mut s.backlog).into_iter().partition(|p| settled(p));
            s.backlog = kept.into();
            released.extend(gone);
            for p in released {
                effects.push(Effect::Reply(p.conn, reply_for(&s.source, &p.event, &p.payload, &Decision::PassThrough)));
            }
            if left.is_some() {
                s.after_settled(now);
            }
            // The same for a request the panel could only point at.
            if s.phase == Phase::Attention && s.attention_by.is_some() && s.attention_by == n.agent_id {
                s.after_settled(now);
            }
        }
        if own && matches!(n.kind, Kind::SessionStart | Kind::Prompt | Kind::ToolStart | Kind::ToolEnd | Kind::ToolFailed | Kind::Failed) {
            s.turn_over = false;
        }

        // Remember what the session hands over, so the subagent that starts next can be named after it.
        if n.kind == Kind::ToolStart && n.tool.as_deref().map(starts_subagent).unwrap_or(false) {
            let get = |k: &str| n.tool_input.get(k).and_then(Value::as_str).unwrap_or("").to_string();
            let task = [get("description"), get("task")].into_iter().find(|t| !t.is_empty()).unwrap_or_default();
            s.launches.push((get("subagent_type"), task));
            if s.launches.len() > 16 {
                s.launches.remove(0);
            }
        }

        match n.kind {
            Kind::SessionStart => {
                s.set_phase(Phase::Ready, now);
                if is_new {
                    effects.push(Effect::Sound("session_start"));
                }
            }
            Kind::Prompt => {
                if let Some(p) = n.prompt.as_ref().filter(|_| !task_report) {
                    s.last_prompt = p.clone();
                    if s.title.is_empty() {
                        s.title = p.clone();
                    }
                }
                s.unread = false;
                s.message.clear();
                s.verb.clear();
                s.detail.clear();
                s.set_phase(Phase::Thinking, now);
                if !task_report {
                    s.launches.clear();
                    s.finished.clear();
                    s.end_turn(now);
                    effects.push(Effect::Sound("prompt_sent"));
                }
            }
            // Work done inside a subagent changes that subagent's line, not the session's.
            Kind::ToolStart if n.agent_id.is_some() => {
                let tool = n.tool.clone().unwrap_or_else(|| "tool".into());
                let (verb, detail) = tool_summary(&tool, &n.tool_input);
                let id = n.agent_id.clone().unwrap_or_default();
                let a = s.subagent_mut(&id, n.agent_type.as_deref(), None, now);
                a.verb = verb;
                a.detail = detail;
                a.updated = now;
                s.unread = false;
                s.heard_at_work(&id, now);
                // Heard of for the first time through its subagent: the session is clearly at work.
                if s.phase == Phase::Ready {
                    s.set_phase(Phase::Thinking, now);
                }
            }
            Kind::ToolEnd | Kind::ToolFailed if n.agent_id.is_some() => {
                let id = n.agent_id.clone().unwrap_or_default();
                let a = s.subagent_mut(&id, n.agent_type.as_deref(), None, now);
                a.verb.clear();
                a.detail.clear();
                a.updated = now;
            }
            Kind::ToolStart => {
                let tool = n.tool.clone().unwrap_or_else(|| "tool".into());
                let (verb, detail) = tool_summary(&tool, &n.tool_input);
                s.verb = verb;
                s.detail = detail;
                s.unread = false;
                s.set_phase(Phase::Tool, now);
            }
            Kind::ToolEnd | Kind::ToolFailed => {
                s.verb.clear();
                s.detail.clear();
                s.set_phase(Phase::Thinking, now);
            }
            // The agent's own reviewer answers this one: a sign of life, and nothing for the person.
            Kind::Permission if env.ctx.auto_review => {
                if let Some(id) = n.agent_id.clone() {
                    s.subagent_mut(&id, n.agent_type.as_deref(), None, now).updated = now;
                    s.heard_at_work(&id, now);
                }
            }
            Kind::Permission => {
                let tool = n.tool.clone().unwrap_or_else(|| "action".into());
                let (verb, detail) = tool_summary(&tool, &n.tool_input);
                if let Some(id) = n.agent_id.clone() {
                    s.subagent_mut(&id, n.agent_type.as_deref(), None, now).updated = now;
                    s.heard_at_work(&id, now);
                }
                // Without a waiting bridge, or when approvals are left to the agent, the panel can only point at it.
                let watch_only = !env.wait || settings.native_approvals;
                if watch_only {
                    s.detail = format!("Waiting for approval: {} {}", verb.to_lowercase(), detail).trim().to_string();
                    s.attention_by = n.agent_id.clone();
                    s.set_phase(Phase::Attention, now);
                    effects.push(Effect::Sound("needs_you"));
                    effects.push(Effect::RevealForAttention(key.clone()));
                } else {
                    let questions = if n.ask == Ask::Question { parse_questions(&n.tool_input) } else { vec![] };
                    let plan = if n.ask == Ask::Plan {
                        n.tool_input.get("plan").and_then(Value::as_str).unwrap_or("").to_string()
                    } else {
                        String::new()
                    };
                    let count = questions.len().max(1);
                    let from = match &n.agent_id {
                        Some(id) => {
                            let a = s.subagent_mut(id, n.agent_type.as_deref(), None, now);
                            a.updated = now;
                            a.short_name()
                        }
                        None => String::new(),
                    };
                    let suggestions = read_suggestions(&env.source, &env.event, &env.payload);
                    let can_always = suggestions.iter().any(|s| s.kind != SuggestionKind::NotSendable);
                    let shown = if n.ask == Ask::Approval {
                        approval_detail(&tool, &n.tool_input, n.cwd.as_deref().unwrap_or(""))
                    } else {
                        ActionText::default()
                    };
                    let request = Pending {
                        conn,
                        ask: n.ask,
                        event: env.event.clone(),
                        payload: env.payload.clone(),
                        since: now,
                        arrived: now,
                        tool: tool.clone(),
                        verb,
                        detail: shown.text,
                        // Text the bridge had to cut was never here to be shown.
                        too_large: shown.too_large || env.ctx.cut > 0,
                        cut: env.ctx.cut > 0,
                        not_shown: shown.not_shown + env.ctx.cut as usize,
                        read: false,
                        questions,
                        plan,
                        can_always,
                        suggestions,
                        remember_open: false,
                        step: 0,
                        picked: vec![vec![]; count],
                        typed: vec![String::new(); count],
                        feedback: String::new(),
                        feedback_open: false,
                        reminded: false,
                        agent_id: n.agent_id.clone(),
                        from,
                    };
                    // One card at a time; a second request waits its turn behind the first.
                    if s.pending.is_some() {
                        s.backlog.push_back(request);
                    } else {
                        s.pending = Some(request);
                        s.set_phase(phase_for(n.ask), now);
                    }
                    effects.push(Effect::Sound("needs_you"));
                    effects.push(Effect::RevealForAttention(key.clone()));
                }
            }
            Kind::Notice => {
                let text = n.message.clone().unwrap_or_default();
                let lower = text.to_lowercase();
                let kind = env.payload.get("notification_type").and_then(Value::as_str).unwrap_or("");
                let wants_permission = kind == "permission_prompt" || lower.contains("permission") || lower.contains("approval");
                if s.pending.is_none() && wants_permission && !s.phase.needs_person() {
                    s.detail = text;
                    s.attention_by = None;
                    s.set_phase(Phase::Attention, now);
                    effects.push(Effect::Sound("needs_you"));
                    effects.push(Effect::RevealForAttention(key.clone()));
                } else if kind == "idle_prompt" || lower.contains("waiting for your input") {
                    effects.push(Effect::Sound("reminder"));
                }
            }
            // The turn is over but its subagents are not: it finishes when the last one has reported back.
            Kind::Done if goes_on => {
                s.turn_over = true;
                s.message = n.message.clone().unwrap_or_default();
                s.verb.clear();
                s.detail.clear();
                s.set_phase(Phase::Subagents, now);
            }
            Kind::Done => {
                s.turn_over = false;
                let reply = n
                    .message
                    .clone()
                    .or_else(|| n.transcript.as_deref().and_then(last_reply_from_transcript))
                    .unwrap_or_default();
                // Agents fire this event for every reply chunk; only the first one after work counts as "finished".
                let was_busy = s.phase != Phase::Done && s.phase != Phase::Ready;
                if !reply.is_empty() {
                    s.message = reply;
                }
                s.verb.clear();
                s.detail.clear();
                s.set_phase(Phase::Done, now);
                let worked = s.end_turn(now);
                if was_busy || is_new {
                    // Set by the finish itself: a repeat of the event has no work to measure.
                    s.long_finish = worked > settings.long_task();
                    s.unread = true;
                    effects.push(Effect::Sound(if worked > settings.long_task() { "finished_long" } else { "finished" }));
                    effects.push(Effect::RevealForDone(key.clone()));
                }
            }
            Kind::Failed => {
                s.detail = n.message.clone().unwrap_or_default();
                s.unread = true;
                s.set_phase(Phase::Failed, now);
                s.end_turn(now);
                effects.push(Effect::Sound("error"));
                effects.push(Effect::RevealForDone(key.clone()));
            }
            Kind::SubagentStart => {
                let id = n.agent_id.clone().unwrap_or_else(|| {
                    s.auto_seq += 1;
                    format!("auto-{}", s.auto_seq)
                });
                let a = s.subagent_mut(&id, n.agent_type.as_deref(), n.agent_task.as_deref(), now);
                a.updated = now;
                s.heard_at_work(&id, now);
                if !s.phase.needs_person() && !s.phase.working() {
                    s.set_phase(Phase::Thinking, now);
                }
            }
            Kind::SubagentStop => {
                // By its id when the agent gives one; otherwise the oldest of that kind, then the oldest.
                let by_id = n.agent_id.as_ref().and_then(|id| s.subagents.iter().position(|a| a.id == *id));
                let by_kind = || n.agent_type.as_ref().and_then(|k| s.subagents.iter().position(|a| a.kind.eq_ignore_ascii_case(k)));
                let oldest = || if n.agent_id.is_none() && !s.subagents.is_empty() { Some(0) } else { None };
                if let Some(pos) = by_id.or_else(by_kind).or_else(oldest) {
                    s.finish_subagent(pos, now);
                    s.subagent_left(now);
                }
            }
            Kind::CompactStart => {
                if s.phase != Phase::Compacting {
                    s.before_compact = s.phase;
                }
                s.set_phase(Phase::Compacting, now);
                if env.payload.get("trigger").and_then(Value::as_str) == Some("auto") {
                    effects.push(Effect::Sound("compacting"));
                }
            }
            Kind::CompactEnd => {
                let back = if s.before_compact.working() { s.resting() } else { s.before_compact };
                s.set_phase(back, now);
            }
            Kind::Activity => {}
            Kind::SessionEnd => unreachable!("handled above"),
        }
        // A turn counts from the prompt, or from the first work seen when there was none.
        if s.phase.working() {
            s.turn_started.get_or_insert(now);
        }
        // While a request is on the card the session is waiting for the person, whatever else it is doing.
        if let Some(ask) = s.pending.as_ref().map(|p| p.ask) {
            s.set_phase(phase_for(ask), now);
        }
        // Safety net: a bridge that is waiting but was not turned into a card must be released at once,
        // otherwise the agent would sit there until its own hook timeout.
        if env.wait {
            let held = self.find_real(&key).map(|s| s.pending.iter().chain(s.backlog.iter()).any(|p| p.conn == conn)).unwrap_or(false);
            if !held {
                effects.push(Effect::Reply(conn, reply_for(&env.source, &env.event, &env.payload, &Decision::PassThrough)));
            }
        }
        if let Some(r) = left {
            self.card_left(r, now);
        }
        effects
    }

    /// A waiting bridge disappeared: the agent got its answer somewhere else.
    pub fn connection_closed(&mut self, conn: u64, now: Instant) {
        let mut left = None;
        // Samples hold no connection; the number is only a label there.
        for s in self.sessions.iter_mut().filter(|s| !s.sample) {
            s.backlog.retain(|p| p.conn != conn);
            if s.pending.as_ref().map(|p| p.conn) == Some(conn) {
                left = s.pending.take().map(|p| RequestRef::of(s, &p));
                s.after_settled(now);
            }
        }
        if let Some(r) = left {
            self.card_left(r, now);
        }
    }

    /// Takes a session off the list and returns the replies that release every bridge it was holding.
    #[cfg(test)]
    pub fn remove(&mut self, r: &SessionRef) -> Vec<(u64, Reply)> {
        self.remove_at(r, Instant::now())
    }

    /// `remove`, at `now`.
    pub fn remove_at(&mut self, r: &SessionRef, now: Instant) -> Vec<(u64, Reply)> {
        let Some(pos) = self.sessions.iter().position(|s| s.sample == r.sample && s.key == r.key) else { return vec![] };
        let gone = self.sessions.remove(pos);
        if let Some(p) = gone.pending.as_ref() {
            self.card_left(RequestRef::of(&gone, p), now);
        }
        if gone.sample {
            return vec![];
        }
        gone.pending
            .into_iter()
            .chain(gone.backlog)
            .map(|p| (p.conn, reply_for(&gone.source, &p.event, &p.payload, &Decision::PassThrough)))
            .collect()
    }

    /// Records the person's decision and returns the reply for the waiting bridge.
    /// Only the request `target` names is answered; nothing is sent and nothing changes otherwise.
    /// The app answers through `press`, which adds the on-screen guards; this is the store's part alone.
    #[cfg(test)]
    pub fn decide(&mut self, target: &RequestRef, decision: Decision, now: Instant) -> Option<(u64, Reply)> {
        match self.settle(target, decision, now) {
            Settled::Send(conn, reply) => Some((conn, reply)),
            Settled::Cleared | Settled::Refused | Settled::Stale => None,
        }
    }

    fn settle(&mut self, target: &RequestRef, decision: Decision, now: Instant) -> Settled {
        let Some(s) = self.find_mut(&target.session) else { return Settled::Stale };
        let Some(p) = s.pending.as_ref().filter(|p| p.conn == target.conn) else { return Settled::Stale };
        // An allow waits until the whole action has been read, and an action too large to show cannot be allowed.
        // A sample sends nothing, so answering it is never held back.
        if !s.sample && goes_ahead(&decision) && p.ask == Ask::Approval && (p.too_large || !p.read) {
            return Settled::Refused;
        }
        // An answer to questions lets the agent go on, so it is taken only for a card that asked
        // some. On an approval or a plan it would be an allow that skipped every guard above.
        if matches!(decision, Decision::Answer(_)) && (p.ask != Ask::Question || p.questions.is_empty()) {
            return Settled::Refused;
        }
        // A request that reached the app with text cut out of it was not seen whole, and an answer
        // built from it would not be whole either. An approval, a plan or a question: it can be
        // denied or handed back, nothing else.
        if !s.sample && p.cut && !matches!(decision, Decision::Deny(_) | Decision::PassThrough) {
            return Settled::Refused;
        }
        // "Allow and remember" sends exactly the ticked entries, so it needs at least one.
        let decision = if decision == Decision::AllowAlways {
            let ticked: Vec<Value> =
                p.suggestions.iter().filter(|x| x.ticked && x.kind != SuggestionKind::NotSendable).map(|x| x.entry.clone()).collect();
            if ticked.is_empty() {
                return Settled::Refused;
            }
            Decision::Remember(ticked)
        } else {
            decision
        };
        let p = s.pending.take().expect("checked above");
        let reply = reply_for(&s.source, &p.event, &p.payload, &decision);
        s.updated = now;
        s.after_settled(now);
        let sample = s.sample;
        self.card_left(target.clone(), now);
        // Nothing is ever sent for a sample; answering it only clears the card.
        if sample {
            return Settled::Cleared;
        }
        Settled::Send(p.conn, reply)
    }

    /// Carries out a click on a card or a shortcut press, with every guard of AP2 applied.
    /// `panel_open` says whether the panel is open (or opening) at all.
    pub fn press(&mut self, watch: &OnScreen, press: Press, panel_open: bool, now: Instant) -> Outcome {
        let (target, decision, held) = match press {
            Press::Click(target, decision) => {
                // Answers that let the agent go ahead need their card on screen for a second; Deny never waits.
                let held = goes_ahead(&decision);
                (target, decision, held)
            }
            Press::AllowKey | Press::DenyKey => {
                if !panel_open {
                    return Outcome::OpenPanel;
                }
                let Some(target) = watch.shortcut_target().cloned() else { return Outcome::Nothing };
                // The Allow shortcut always means "Allow once".
                let decision = if press == Press::AllowKey { Decision::Allow } else { Decision::Deny(String::new()) };
                (target, decision, true)
            }
        };
        let ignored = |target: RequestRef| if watch.on_screen(&target) { Outcome::Flash(target) } else { Outcome::Nothing };
        // A card that may have slid into place because a card above it lost its request gets its own
        // full second too, even before the next frame shows it at its new place.
        if held && !(watch.steady(&target, now) && self.nothing_left_above(watch, &target, now)) {
            return ignored(target);
        }
        match self.settle(&target, decision, now) {
            Settled::Send(conn, reply) => Outcome::Send(conn, reply),
            Settled::Cleared => Outcome::Cleared,
            Settled::Refused => ignored(target),
            Settled::Stale => Outcome::Nothing,
        }
    }

    /// Drops quiet sessions that have had no event for a long time. Returns true if any went.
    pub fn sweep(&mut self, settings: &Settings, now: Instant) -> bool {
        let mut changed = false;
        for s in &mut self.sessions {
            let before = s.subagents.len();
            let waiting: Vec<String> = s.pending.iter().chain(s.backlog.iter()).filter_map(|p| p.agent_id.clone()).collect();
            s.subagents.retain(|a| waiting.contains(&a.id) || now.saturating_duration_since(a.updated) < SUBAGENT_SILENCE);
            if before != s.subagents.len() {
                s.subagent_left(now);
                changed = true;
            }
        }
        if settings.idle_cleanup_minutes == 0 {
            return changed;
        }
        let limit = Duration::from_secs(settings.idle_cleanup_minutes as u64 * 60);
        let before = self.sessions.len();
        // Samples stay until the person removes them: they are there to be looked at.
        self.sessions.retain(|s| s.sample || s.pending.is_some() || now.duration_since(s.updated) < limit);
        changed || before != self.sessions.len()
    }
}

/// An answer that lets the agent go ahead: held to the read, size and one-second guards.
fn goes_ahead(decision: &Decision) -> bool {
    matches!(decision, Decision::Allow | Decision::AllowAlways | Decision::Remember(_))
}

/// What became of an answer inside the store.
enum Settled {
    Send(u64, Reply),
    /// A sample card was answered: cleared, nothing to send.
    Cleared,
    /// Held back by the read or size rule.
    Refused,
    /// No such request is on its session's card any more.
    Stale,
}

/// Something the person did to answer a request.
#[derive(Clone, Debug, PartialEq)]
pub enum Press {
    /// A button on the card drawn for this request.
    Click(RequestRef, Decision),
    /// The global Allow shortcut.
    AllowKey,
    /// The global Deny shortcut.
    DenyKey,
}

/// What the app should do after a press.
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    /// Send this reply to the waiting bridge.
    Send(u64, Reply),
    /// A sample card was answered; nothing to send.
    Cleared,
    /// The press did not take effect; flash this card, which is on screen.
    Flash(RequestRef),
    /// A shortcut was pressed while the panel was closed: open it.
    OpenPanel,
    /// The press did not take effect and there is nothing to show for it.
    Nothing,
}

/// How long a card must stay on screen before an answer that lets the agent go ahead counts.
pub const STEADY: Duration = Duration::from_secs(1);

/// Which cards are on screen, and since when without a break. A plain value: the drawing code
/// reports what it sees each frame, and every question about time takes an explicit `now`.
#[derive(Clone, Debug, Default)]
pub struct OnScreen {
    /// Cards on screen at the last report, top to bottom, with where each is and when it came
    /// on screen at that place.
    cards: Vec<(RequestRef, Ask, Place, Instant)>,
}

/// Where a card is on screen: the top-left corner of its text box and buttons, in points.
pub type Place = [f32; 2];

/// Two places closer than this are the same place.
const SAME_PLACE: f32 = 0.5;

impl OnScreen {
    /// The cards wholly on screen right now, top to bottom, each placed by its order in the list.
    /// A card that is missing from a report, or now at a different place, starts its count again.
    #[cfg(test)]
    pub fn report(&mut self, seen: Vec<(RequestRef, Ask)>, now: Instant) {
        self.report_placed(seen.into_iter().enumerate().map(|(i, (r, ask))| (r, ask, [0.0, i as f32])).collect(), now)
    }

    /// The cards wholly on screen right now, top to bottom, with where each is drawn. A card missing
    /// from a report has left the screen, and its count starts again when it comes back; a card that
    /// moved, or that was below a card that is gone, starts its count again too. Report nothing while
    /// the panel is not fully open.
    pub fn report_placed(&mut self, seen: Vec<(RequestRef, Ask, Place)>, now: Instant) {
        let before = std::mem::take(&mut self.cards);
        let same = |a: Place, b: Place| (a[0] - b[0]).abs() < SAME_PLACE && (a[1] - b[1]).abs() < SAME_PLACE;
        let still: Vec<RequestRef> = seen.iter().map(|(r, ..)| r.clone()).collect();
        // Everything at or below the first card that is gone may have taken another's place.
        let first_gone = before.iter().position(|(b, ..)| !still.contains(b)).unwrap_or(before.len());
        self.cards = seen
            .into_iter()
            .map(|(r, ask, place)| {
                let since = before[..first_gone].iter().find(|(b, _, at, _)| *b == r && same(*at, place)).map(|(.., t)| *t).unwrap_or(now);
                (r, ask, place, since)
            })
            .collect();
    }

    /// `upper` was drawn above `lower` in the last report.
    fn above(&self, upper: &RequestRef, lower: &RequestRef) -> bool {
        let at = |r: &RequestRef| self.cards.iter().position(|(c, ..)| c == r);
        matches!((at(upper), at(lower)), (Some(u), Some(l)) if u < l)
    }

    pub fn on_screen(&self, r: &RequestRef) -> bool {
        self.cards.iter().any(|(c, ..)| c == r)
    }

    /// The card for `r` has been on screen, in one place, without a break for at least `STEADY`.
    pub fn steady(&self, r: &RequestRef, now: Instant) -> bool {
        self.cards.iter().find(|(c, ..)| c == r).map(|(.., t)| now.saturating_duration_since(*t) >= STEADY).unwrap_or(false)
    }

    /// The topmost approval or plan card on screen: what the Allow and Deny shortcuts act on.
    pub fn shortcut_target(&self) -> Option<&RequestRef> {
        self.cards.iter().find(|(_, ask, ..)| *ask != Ask::Question).map(|(r, ..)| r)
    }
}

/// Longest action text a card holds, in Unicode scalar values.
pub const ACTION_LIMIT: usize = 200_000;

/// How long the check on a file to be written may take before the answer is "can't tell".
const WRITE_CHECK_WAIT: Duration = Duration::from_millis(200);

/// What is known about the file a Write would put its content in.
#[derive(Clone, Debug, PartialEq)]
pub enum WriteStatus {
    /// Something exists there; carries the real location when the path is a link.
    Replaces(Option<String>),
    New,
    Unknown,
}

impl WriteStatus {
    fn line(&self) -> &'static str {
        match self {
            WriteStatus::Replaces(_) => "replaces an existing file",
            WriteStatus::New => "new file",
            WriteStatus::Unknown => "can't tell whether this file exists",
        }
    }
}

fn probe_write(full: &std::path::Path) -> WriteStatus {
    use std::fs;
    use std::io::ErrorKind;
    match fs::metadata(full) {
        Ok(_) => {
            let is_link = fs::symlink_metadata(full).map(|m| m.file_type().is_symlink()).unwrap_or(false);
            let real = if is_link { fs::canonicalize(full).ok().map(|p| p.display().to_string()) } else { None };
            WriteStatus::Replaces(real)
        }
        Err(e) if e.kind() == ErrorKind::NotFound => match fs::symlink_metadata(full) {
            // A link that leads nowhere.
            Ok(_) => WriteStatus::Unknown,
            Err(e) if e.kind() == ErrorKind::NotFound => match full.parent().map(fs::metadata) {
                Some(Ok(m)) if m.is_dir() => WriteStatus::New,
                None => WriteStatus::Unknown,
                _ => WriteStatus::Unknown,
            },
            Err(_) => WriteStatus::Unknown,
        },
        Err(_) => WriteStatus::Unknown,
    }
}

/// Most Write checks that may be unanswered at once.
const WRITE_CHECKS_AT_ONCE: usize = 4;

/// Counts the Write checks still running, so a hung filesystem cannot pile up threads.
struct CheckGate {
    busy: std::sync::atomic::AtomicUsize,
    cap: usize,
}

/// One place in a `CheckGate`, given back when dropped.
struct CheckSlot(&'static CheckGate);

impl CheckGate {
    const fn new(cap: usize) -> Self {
        CheckGate { busy: std::sync::atomic::AtomicUsize::new(0), cap }
    }

    /// A place for one more check, or `None` while `cap` checks are still unanswered.
    fn enter(&'static self) -> Option<CheckSlot> {
        use std::sync::atomic::Ordering::SeqCst;
        self.busy.fetch_update(SeqCst, SeqCst, |n| (n < self.cap).then_some(n + 1)).ok().map(|_| CheckSlot(self))
    }

    #[cfg(test)]
    fn busy(&self) -> usize {
        self.busy.load(std::sync::atomic::Ordering::SeqCst)
    }
}

impl Drop for CheckSlot {
    fn drop(&mut self) {
        self.0.busy.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
    }
}

static WRITE_CHECKS: CheckGate = CheckGate::new(WRITE_CHECKS_AT_ONCE);

/// Runs `check` on another thread and gives up on it after `wait`.
fn within<F: FnOnce() -> WriteStatus + Send + 'static>(wait: Duration, check: F) -> WriteStatus {
    within_gate(&WRITE_CHECKS, wait, check)
}

/// `within`, counted in `gate`: while the gate is full the answer is "can't tell" at once,
/// with no wait and no thread started.
fn within_gate<F: FnOnce() -> WriteStatus + Send + 'static>(gate: &'static CheckGate, wait: Duration, check: F) -> WriteStatus {
    let Some(slot) = gate.enter() else { return WriteStatus::Unknown };
    let (tx, rx) = std::sync::mpsc::channel();
    let run = move || {
        let status = check();
        // The place is free before the answer is seen, so a check that answered never counts as unanswered.
        drop(slot);
        drop(tx.send(status));
    };
    if std::thread::Builder::new().name("write-check".into()).spawn(run).is_err() {
        return WriteStatus::Unknown;
    }
    rx.recv_timeout(wait).unwrap_or(WriteStatus::Unknown)
}

/// Whether a Write to `path` replaces a file. A relative path is resolved against `cwd`.
pub fn write_status_within(path: &str, cwd: &str, wait: Duration) -> WriteStatus {
    if path.is_empty() {
        return WriteStatus::Unknown;
    }
    let given = std::path::Path::new(path);
    let full = if given.is_absolute() {
        given.to_path_buf()
    } else if cwd.is_empty() {
        return WriteStatus::Unknown;
    } else {
        std::path::Path::new(cwd).join(given)
    };
    within(wait, move || probe_write(&full))
}

/// Characters that are invisible or change how text reads, other than a line break or a tab.
fn is_hidden_char(c: char) -> bool {
    (c.is_control() && c != '\n' && c != '\t')
        || matches!(c, '\u{00AD}' | '\u{061C}' | '\u{180E}' | '\u{200B}'..='\u{200F}' | '\u{2028}'..='\u{202E}' | '\u{2060}'..='\u{2064}' | '\u{2066}'..='\u{206F}' | '\u{FEFF}'
            | '\u{034F}' | '\u{115F}' | '\u{1160}' | '\u{2800}' | '\u{3164}' | '\u{FFA0}' | '\u{FE00}'..='\u{FE0F}' | '\u{E0000}'..='\u{E007F}' | '\u{E0100}'..='\u{E01EF}')
}

/// Replaces hidden characters with `<U+XXXX>`; with `one_line` a line break goes the same way.
fn reveal(text: &str, one_line: bool, hidden: &mut bool) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if is_hidden_char(c) || (one_line && c == '\n') {
            *hidden = true;
            out.push_str(&format!("<U+{:04X}>", c as u32));
        } else {
            out.push(c);
        }
    }
    out
}

/// The lines of a text; a final line break does not start another line.
fn text_lines(text: &str) -> Vec<&str> {
    if text.is_empty() {
        return vec![];
    }
    let mut v: Vec<&str> = text.split('\n').collect();
    if v.last() == Some(&"") {
        v.pop();
    }
    v
}

/// A field that must be there and be text.
fn need<'a>(input: &'a Value, key: &str) -> Option<&'a str> {
    input.get(key).and_then(Value::as_str)
}

/// A field that may be missing but must be text when it is there.
fn maybe<'a>(input: &'a Value, key: &str) -> Option<Option<&'a str>> {
    match input.get(key) {
        None => Some(None),
        Some(v) => v.as_str().map(Some),
    }
}

/// A field that may be missing but must be true or false when it is there.
fn maybe_flag(input: &Value, key: &str) -> Option<bool> {
    match input.get(key) {
        None => Some(false),
        Some(v) => v.as_bool(),
    }
}

fn prefixed(out: &mut Vec<String>, prefix: &str, text: &str, hidden: &mut bool) {
    for l in text_lines(text) {
        out.push(format!("{prefix}{}", reveal(l, false, hidden)));
    }
}

/// The lines of one edit: removed lines, then added lines.
fn edit_body(out: &mut Vec<String>, old: &str, new: &str, replace_all: bool, hidden: &mut bool) {
    if replace_all {
        out.push("replace_all: every occurrence is replaced".into());
    }
    prefixed(out, "- ", old, hidden);
    prefixed(out, "+ ", new, hidden);
}

/// Every field of `input` that is not in `shown`, one `name: value` line each.
fn other_input(out: &mut Vec<String>, label: &str, input: &Value, shown: &[&str], hidden: &mut bool) {
    let Some(map) = input.as_object() else { return };
    let mut rows = vec![];
    for (k, v) in map.iter().filter(|(k, _)| !shown.contains(&k.as_str())) {
        let value = serde_json::to_string(v).unwrap_or_default();
        rows.push(reveal(&format!("{label}{k}: {value}"), true, hidden));
    }
    if !rows.is_empty() {
        if label.is_empty() {
            out.push("other input:".into());
        }
        out.extend(rows);
    }
}

fn raw_input(input: &Value, hidden: &mut bool) -> String {
    match input {
        Value::Null => String::new(),
        Value::Object(m) if m.is_empty() => String::new(),
        other => reveal(&serde_json::to_string_pretty(other).unwrap_or_default(), false, hidden),
    }
}

/// The card text for a tool that has its own layout; `None` when the input does not fit it.
/// A Bash request that asks to run outside the sandbox.
fn outside_sandbox(tool: &str, input: &Value) -> bool {
    tool == "Bash" && input.get("dangerouslyDisableSandbox").and_then(Value::as_bool) == Some(true)
}

fn layout(tool: &str, input: &Value, cwd: &str, hidden: &mut bool) -> Option<Vec<String>> {
    if !input.is_object() {
        return None;
    }
    let mut out = vec![];
    match tool {
        "Bash" => {
            let command = need(input, "command")?;
            let why = maybe(input, "description")?;
            for l in text_lines(command) {
                out.push(reveal(l, false, hidden));
            }
            if let Some(why) = why.filter(|w| !w.is_empty()) {
                out.push(format!("# {}", reveal(why, false, hidden)));
            }
            let mut shown = vec!["command", "description"];
            if outside_sandbox(tool, input) {
                shown.push("dangerouslyDisableSandbox");
            }
            other_input(&mut out, "", input, &shown, hidden);
        }
        "Edit" => {
            let path = need(input, "file_path")?;
            let (old, new) = (need(input, "old_string")?, need(input, "new_string")?);
            let all = maybe_flag(input, "replace_all")?;
            out.push(reveal(path, true, hidden));
            edit_body(&mut out, old, new, all, hidden);
            other_input(&mut out, "", input, &["file_path", "old_string", "new_string", "replace_all"], hidden);
        }
        "MultiEdit" => {
            let path = need(input, "file_path")?;
            let edits = input.get("edits")?.as_array()?;
            out.push(reveal(path, true, hidden));
            let mut extra = vec![];
            for (i, e) in edits.iter().enumerate() {
                if !e.is_object() {
                    return None;
                }
                let (old, new) = (need(e, "old_string")?, need(e, "new_string")?);
                let all = maybe_flag(e, "replace_all")?;
                out.push(format!("edit {} of {}", i + 1, edits.len()));
                edit_body(&mut out, old, new, all, hidden);
                other_input(&mut extra, &format!("edits[{}].", i + 1), e, &["old_string", "new_string", "replace_all"], hidden);
            }
            let mut rest = vec![];
            other_input(&mut rest, "", input, &["file_path", "edits"], hidden);
            if !extra.is_empty() && rest.is_empty() {
                rest.push("other input:".into());
            }
            out.extend(rest);
            out.extend(extra);
        }
        "Write" => {
            let path = need(input, "file_path")?;
            let content = need(input, "content")?;
            out.push(reveal(path, true, hidden));
            let status = write_status_within(path, cwd, WRITE_CHECK_WAIT);
            out.push(status.line().into());
            if let WriteStatus::Replaces(Some(real)) = &status {
                out.push(format!("real location: {}", reveal(real, true, hidden)));
            }
            prefixed(&mut out, "+ ", content, hidden);
            other_input(&mut out, "", input, &["file_path", "content"], hidden);
        }
        "NotebookEdit" => {
            let path = need(input, "notebook_path")?;
            let source = maybe(input, "new_source")?;
            let (id, kind, mode) = (maybe(input, "cell_id")?, maybe(input, "cell_type")?, maybe(input, "edit_mode")?);
            out.push(reveal(path, true, hidden));
            for (label, value) in [("cell id", id), ("cell type", kind), ("edit mode", mode)] {
                if let Some(v) = value {
                    out.push(format!("{label}: {}", reveal(v, true, hidden)));
                }
            }
            prefixed(&mut out, "+ ", source.unwrap_or(""), hidden);
            other_input(&mut out, "", input, &["notebook_path", "new_source", "cell_id", "cell_type", "edit_mode"], hidden);
        }
        "Read" | "WebFetch" | "WebSearch" => {
            let key = match tool {
                "Read" => "file_path",
                "WebFetch" => "url",
                _ => "query",
            };
            out.push(reveal(need(input, key)?, true, hidden));
            other_input(&mut out, "", input, &[key], hidden);
        }
        _ => return None,
    }
    Some(out)
}

/// What an approval card shows for one request.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ActionText {
    pub text: String,
    /// The text was cut at `ACTION_LIMIT` characters.
    pub too_large: bool,
    /// How many characters were cut.
    pub not_shown: usize,
}

/// The text shown in the box of an approval card: the whole action, with what cannot be shown flagged.
/// `cwd` is the folder a relative path in a Write is resolved against.
pub fn approval_detail(tool: &str, input: &Value, cwd: &str) -> ActionText {
    let mut hidden = false;
    // Said whether or not the layout is used.
    let outside = outside_sandbox(tool, input);
    let body = match layout(tool, input, cwd, &mut hidden) {
        Some(lines) => lines,
        None => {
            let raw = raw_input(input, &mut hidden);
            if raw.is_empty() { vec![] } else { raw.split('\n').map(String::from).collect() }
        }
    };
    let mut lines = vec![];
    if outside {
        lines.push("This command runs outside the sandbox.".to_string());
    }
    if hidden {
        lines.push("This action contains hidden characters.".to_string());
    }
    lines.extend(body);
    let text = lines.join("\n");
    let total = text.chars().count();
    if total > ACTION_LIMIT {
        ActionText { text: text.chars().take(ACTION_LIMIT).collect(), too_large: true, not_shown: total - ACTION_LIMIT }
    } else {
        ActionText { text, too_large: false, not_shown: 0 }
    }
}

// ---------------------------------------------------------------------------
// Sample sessions, for the preview picture and the settings preview
// ---------------------------------------------------------------------------

pub fn demo_store(now: Instant) -> Store {
    use serde_json::json;
    let settings = Settings::default();
    let mut store = Store::default();
    let ctx = |term: &str| {
        let mut c = BridgeContext { cwd: String::new(), tty: "/dev/ttys003".into(), ppid: 4242, ..Default::default() };
        c.env.insert("TERM_PROGRAM".into(), term.into());
        c
    };
    let mut send = |source: &str, event: &str, payload: Value, wait: bool, conn: u64, term: &str| {
        let env = Envelope { v: 1, source: source.into(), event: event.into(), payload, ctx: ctx(term), wait };
        store.apply(&env, conn, &settings, now);
    };

    send("claude", "UserPromptSubmit", json!({"session_id":"a1","cwd":"/Users/sam/work/storefront","prompt":"Add a coupon field to checkout"}), false, 0, "iTerm.app");
    // Two subagents at work for that session; the second one is the one asking.
    send("claude", "PreToolUse", json!({"session_id":"a1","tool_name":"Agent","tool_input":{"description":"Find where coupons are applied","subagent_type":"Explore"}}), false, 0, "iTerm.app");
    send("claude", "SubagentStart", json!({"session_id":"a1","agent_id":"h1","agent_type":"Explore"}), false, 0, "iTerm.app");
    send("claude", "PreToolUse", json!({"session_id":"a1","agent_id":"h1","agent_type":"Explore","tool_name":"Grep","tool_input":{"pattern":"applyCoupon"}}), false, 0, "iTerm.app");
    send("claude", "PreToolUse", json!({"session_id":"a1","tool_name":"Agent","tool_input":{"description":"Check the checkout tests","subagent_type":"general-purpose"}}), false, 0, "iTerm.app");
    send("claude", "SubagentStart", json!({"session_id":"a1","agent_id":"h2","agent_type":"general-purpose"}), false, 0, "iTerm.app");
    send(
        "claude",
        "PermissionRequest",
        json!({"session_id":"a1","agent_id":"h2","agent_type":"general-purpose","cwd":"/Users/sam/work/storefront","tool_name":"Bash","tool_input":{"command":"npm run test -- checkout","description":"Run the checkout tests"},"permission_suggestions":[{"type":"addRules","rules":[{"toolName":"Bash","ruleContent":"npm run test:*"}],"behavior":"allow","destination":"localSettings"}]}),
        true,
        1,
        "iTerm.app",
    );

    send("codex", "UserPromptSubmit", json!({"session_id":"b2","cwd":"/Users/sam/work/api-server","prompt":"Speed up the nightly report query"}), false, 0, "ghostty");
    send("codex", "PostToolUse", json!({"session_id":"b2","cwd":"/Users/sam/work/api-server"}), false, 0, "ghostty");

    send("cursor", "beforeSubmitPrompt", json!({"conversation_id":"c3","workspace_roots":["/Users/sam/work/landing-page"],"prompt":"Make the hero image load faster"}), false, 0, "Cursor");
    send("cursor", "afterFileEdit", json!({"conversation_id":"c3","workspace_roots":["/Users/sam/work/landing-page"],"file_path":"/Users/sam/work/landing-page/src/Hero.tsx"}), false, 0, "Cursor");
    send("cursor", "beforeReadFile", json!({"conversation_id":"c3","workspace_roots":["/Users/sam/work/landing-page"],"file_path":"/Users/sam/work/landing-page/src/images.ts"}), false, 0, "Cursor");

    send("gemini", "BeforeAgent", json!({"session_id":"d4","cwd":"/Users/sam/work/notes-app","prompt":"Write release notes for 2.4"}), false, 0, "Apple_Terminal");
    send(
        "gemini",
        "AfterAgent",
        json!({"session_id":"d4","cwd":"/Users/sam/work/notes-app","prompt_response":"Release notes are in CHANGELOG.md: three new features, five fixes, and one note about the sync change."}),
        false,
        0,
        "Apple_Terminal",
    );

    // Spread the start times so the elapsed labels differ.
    for (i, s) in store.sessions.iter_mut().enumerate() {
        let back = Duration::from_secs([95, 312, 48, 730][i % 4]);
        if let Some(t) = now.checked_sub(back) {
            s.started = t;
        }
        for (j, a) in s.subagents.iter_mut().enumerate() {
            if let Some(t) = now.checked_sub(Duration::from_secs([41, 17][j % 2])) {
                a.started = t;
            }
        }
    }
    for s in &mut store.sessions {
        s.sample = true;
    }
    store
}

/// Sample sessions that are waiting on a question and on a plan, to look at those two cards.
pub fn demo_store_asks(now: Instant) -> Store {
    use serde_json::json;
    let settings = Settings::default();
    let mut store = Store::default();
    let mut ctx = BridgeContext { tty: "/dev/ttys005".into(), ppid: 4343, ..Default::default() };
    ctx.env.insert("TERM_PROGRAM".into(), "ghostty".into());
    let mut send = |event: &str, payload: Value, wait: bool, conn: u64| {
        let env = Envelope { v: 1, source: "claude".into(), event: event.into(), payload, ctx: ctx.clone(), wait };
        store.apply(&env, conn, &settings, now);
    };
    send("UserPromptSubmit", json!({"session_id":"q1","cwd":"/Users/sam/work/storefront","prompt":"Store the shopping cart between visits"}), false, 0);
    send(
        "PermissionRequest",
        json!({"session_id":"q1","cwd":"/Users/sam/work/storefront","tool_name":"AskUserQuestion","tool_input":{"questions":[
            {"question":"Where should the cart be kept?","header":"Storage","multiSelect":false,"options":[
                {"label":"In the browser","description":"Fast and simple; lost when the browser data is cleared"},
                {"label":"On the server","description":"Follows the shopper across devices; needs a sign-in"}]},
            {"question":"Which pages should show the cart count?","header":"Pages","multiSelect":true,"options":[{"label":"Home"},{"label":"Product"}]}]}}),
        true,
        11,
    );
    send("UserPromptSubmit", json!({"session_id":"p1","cwd":"/Users/sam/work/api-server","prompt":"Plan the move to the new payments provider"}), false, 0);
    send(
        "PermissionRequest",
        json!({"session_id":"p1","cwd":"/Users/sam/work/api-server","tool_name":"ExitPlanMode","tool_input":{"plan":"# Move payments\n\n1. Add the new provider behind a switch\n2. Send test payments through both and compare\n3. Move one in ten shoppers over, watch for a day\n4. Move everyone, then remove the old code"}}),
        true,
        12,
    );
    for s in &mut store.sessions {
        s.sample = true;
    }
    store
}

/// Ten made-up sessions at once: two waiting, one failed, one that went quiet, the rest at work.
pub fn demo_store_busy(now: Instant) -> Store {
    use serde_json::json;
    let settings = Settings::default();
    let mut store = Store::default();
    let mut ctx = BridgeContext { tty: "/dev/ttys007".into(), ppid: 5555, ..Default::default() };
    ctx.env.insert("TERM_PROGRAM".into(), "iTerm.app".into());
    let jobs = [
        ("storefront", "Add a coupon field to checkout"),
        ("api-server", "Fix the flaky report test"),
        ("docs-site", "Rewrite the install guide"),
        ("billing", "Export invoices as CSV"),
        ("search", "Speed up the product index"),
        ("mobile-app", "Move the cart to the new API"),
        ("admin", "Add a filter for refunded orders"),
        ("emails", "Fix the broken receipt template"),
        ("importer", "Read the new supplier feed"),
        ("website", "Make the pricing page faster"),
    ];
    for (i, (project, prompt)) in jobs.iter().enumerate() {
        let id = format!("b{i}");
        let mut send = |event: &str, payload: Value, wait: bool| {
            let env = Envelope { v: 1, source: if i % 3 == 1 { "codex" } else { "claude" }.into(), event: event.into(), payload, ctx: ctx.clone(), wait };
            store.apply(&env, 100 + i as u64, &settings, now);
        };
        send("UserPromptSubmit", json!({"session_id":id,"cwd":format!("/Users/sam/work/{project}"),"prompt":prompt}), false);
        match i {
            1 => send("PreToolUse", json!({"session_id":id,"tool_name":"Bash","tool_input":{"command":"npm test -- reports"}}), false),
            2 => send("PermissionRequest", json!({"session_id":id,"tool_name":"Bash","tool_input":{"command":"rm -rf dist && npm run build"}}), true),
            6 => send("StopFailure", json!({"session_id":id,"error":"The connection was lost"}), false),
            4 => send("PermissionRequest", json!({"session_id":id,"tool_name":"Bash","tool_input":{"command":"git push origin faster-index"}}), true),
            _ => send("PreToolUse", json!({"session_id":id,"tool_name":"Read","tool_input":{"file_path":format!("/Users/sam/work/{project}/src/main.ts")}}), false),
        }
    }
    for s in &mut store.sessions {
        s.sample = true;
        // The test run has said nothing for seven minutes.
        if let (true, Some(t)) = (s.key.ends_with(":b1"), now.checked_sub(Duration::from_secs(7 * 60))) {
            s.updated = t;
        }
    }
    store
}

/// A sample session with nobody asking: it waits for its background subagents.
pub fn demo_store_calm(now: Instant) -> Store {
    use serde_json::json;
    let settings = Settings::default();
    let mut store = demo_store(now);
    let mut ctx = BridgeContext { tty: "/dev/ttys006".into(), ppid: 4444, ..Default::default() };
    ctx.env.insert("TERM_PROGRAM".into(), "iTerm.app".into());
    store.sessions.remove(0);
    for s in &mut store.sessions {
        s.sample = false;
    }
    let mut send = |event: &str, payload: Value| {
        let env = Envelope { v: 1, source: "claude".into(), event: event.into(), payload, ctx: ctx.clone(), wait: false };
        store.apply(&env, 0, &settings, now);
    };
    send("UserPromptSubmit", json!({"session_id":"w1","cwd":"/Users/sam/work/storefront","prompt":"Add a coupon field to checkout"}));
    send("UserPromptSubmit", json!({"session_id":"w1","prompt":"Check the tests too, and look for other places coupons are used"}));
    for (id, kind) in [("h1", "Explore"), ("h2", "general-purpose")] {
        send("SubagentStart", json!({"session_id":"w1","agent_id":id,"agent_type":kind}));
    }
    send("PreToolUse", json!({"session_id":"w1","agent_id":"h1","tool_name":"Grep","tool_input":{"pattern":"applyCoupon"}}));
    send(
        "Stop",
        json!({"session_id":"w1","background_tasks":[
            {"id":"h1","type":"subagent","status":"running","description":"Find where coupons are applied","agent_type":"Explore"},
            {"id":"h2","type":"subagent","status":"running","description":"Check the checkout tests","agent_type":"general-purpose"},
            {"id":"h3","type":"subagent","status":"running","description":"Compare how the old and the new checkout pages round discounted prices","agent_type":"temper:security-reviewer"},
            {"id":"h4","type":"subagent","status":"running","description":"","agent_type":"Plan"},
            {"id":"h5","type":"subagent","status":"running","description":"Read the docs","agent_type":"Explore"}],
            "last_assistant_message":"Five subagents are looking into it. I will sum up what they find."}),
    );
    send("PreToolUse", json!({"session_id":"w1","agent_id":"h3","tool_name":"Bash","tool_input":{"command":"grep -rn round_price src/checkout src/legacy"}}));
    // A second one whose subagents are done, in a worktree.
    send("UserPromptSubmit", json!({"session_id":"w2","cwd":"/Users/sam/work/api-server","prompt":"Why do the nightly reports time out?"}));
    for (id, task) in [("k1", "Read the slow query log"), ("k2", "Check the table indexes")] {
        send("SubagentStart", json!({"session_id":"w2","agent_id":id,"agent_type":"Explore","description":task}));
        send("SubagentStop", json!({"session_id":"w2","agent_id":id}));
    }
    send("Stop", json!({"session_id":"w2","last_assistant_message":"The report reads **every order** twice. See [the notes](https://example.com)."}));
    let mut done = store.sessions.pop().expect("just added");
    done.worktree = "slow-reports".into();
    let waiting = store.sessions.pop().expect("just added");
    store.sessions.insert(0, waiting);
    store.sessions.insert(1, done);
    for s in &mut store.sessions {
        s.sample = true;
        s.unread = s.key == "claude:w2";
    }
    // The last one has been quiet for hours.
    if let (Some(s), Some(t)) = (store.sessions.last_mut(), now.checked_sub(Duration::from_secs(5 * 3600))) {
        s.updated = t;
    }
    store
}

/// The key of the setup tour's sample session (Panel PN14.7). No other sample uses it.
pub const TOUR_KEY: &str = "claude:setup-tour";
/// Its name in the list.
pub const TOUR_NAME: &str = "Sample task";

/// The setup tour's session as it starts: a sample at work, named `Sample task`.
pub fn tour_session(now: Instant) -> Session {
    let mut store = tour_events(&[], now);
    let mut s = store.sessions.pop().expect("the prompt adds the session");
    s.title = TOUR_NAME.to_string();
    s.sample = true;
    s
}

/// The request the setup tour puts on its session's card: an approval for `npm test`, labelled
/// with `conn`. A label only: a sample holds no connection, and nothing is sent for it.
pub fn tour_request(conn: u64, now: Instant) -> Pending {
    use serde_json::json;
    let ask = json!({"session_id":"setup-tour","tool_name":"Bash","tool_input":{"command":"npm test","description":"Run the tests"},
        "permission_suggestions":[{"type":"addRules","rules":[{"toolName":"Bash","ruleContent":"npm test"}],"behavior":"allow","destination":"localSettings"}]});
    let mut store = tour_events(&[("PermissionRequest", ask, conn)], now);
    store.sessions.pop().and_then(|s| s.pending).expect("the request is on the card")
}

/// A store with the tour's session, built from the events an agent would send, then `more`.
fn tour_events(more: &[(&str, Value, u64)], now: Instant) -> Store {
    use serde_json::json;
    let settings = Settings::default();
    let mut store = Store::default();
    let mut send = |event: &str, payload: Value, conn: u64| {
        let env = Envelope { v: 1, source: "claude".into(), event: event.into(), payload, ctx: BridgeContext::default(), wait: event == "PermissionRequest" };
        store.apply(&env, conn, &settings, now);
    };
    send("UserPromptSubmit", json!({"session_id":"setup-tour","prompt":TOUR_NAME}), 0);
    for (event, payload, conn) in more {
        send(event, payload.clone(), *conn);
    }
    store
}

#[cfg(test)]
mod tour_tests {
    use super::*;

    fn tour_store(now: Instant) -> Store {
        Store { sessions: vec![tour_session(now)], ..Default::default() }
    }

    fn tour_ref() -> SessionRef {
        SessionRef { key: TOUR_KEY.into(), sample: true }
    }

    #[test]
    fn the_tour_session_is_a_sample_at_work_named_sample_task() {
        let now = Instant::now();
        let s = tour_session(now);
        assert!(s.sample);
        assert_eq!((s.key.as_str(), s.display_title().as_str(), s.phase), (TOUR_KEY, TOUR_NAME, Phase::Thinking));
        assert!(s.pending.is_none());
    }

    #[test]
    fn the_tour_request_is_an_approval_for_npm_test_that_can_be_allowed_always() {
        let now = Instant::now();
        let p = tour_request(7, now);
        assert_eq!((p.conn, p.ask, p.tool.as_str()), (7, Ask::Approval, "Bash"));
        assert!(p.detail.contains("npm test"), "{}", p.detail);
        assert!(p.can_always && p.suggestions.iter().any(|s| s.ticked));
    }

    #[test]
    fn driving_the_tour_session_sets_its_state_and_answering_it_sends_nothing() {
        let now = Instant::now();
        for decision in [Decision::Allow, Decision::Deny(String::new()), Decision::AllowAlways, Decision::PassThrough] {
            let mut st = tour_store(now);
            assert!(st.drive_sample(&tour_ref(), Phase::NeedsApproval, Some(tour_request(3, now)), now));
            let s = st.find(&tour_ref()).unwrap();
            assert_eq!((s.phase, s.pending.as_ref().map(|p| p.conn)), (Phase::NeedsApproval, Some(3)));
            let target = RequestRef { session: tour_ref(), conn: 3 };
            assert!(st.decide(&target, decision.clone(), now).is_none(), "{decision:?} sends nothing");
            assert!(st.find(&tour_ref()).unwrap().pending.is_none());
        }
        let mut st = tour_store(now);
        st.drive_sample(&tour_ref(), Phase::NeedsApproval, Some(tour_request(3, now)), now);
        assert!(st.remove(&tour_ref()).is_empty(), "removing it releases nothing");
    }

    #[test]
    fn done_marks_it_unread_and_taking_the_request_off_clears_the_card() {
        let now = Instant::now();
        let mut st = tour_store(now);
        st.drive_sample(&tour_ref(), Phase::NeedsApproval, Some(tour_request(3, now)), now);
        let later = now + Duration::from_secs(5);
        assert!(st.drive_sample(&tour_ref(), Phase::Done, None, later));
        let s = st.find(&tour_ref()).unwrap();
        assert!(s.pending.is_none() && s.phase == Phase::Done && s.unread);
        assert_eq!(s.phase_since, later);
        assert!(st.left.iter().any(|(r, _)| r.session == tour_ref() && r.conn == 3), "its card is known to have left");
    }

    #[test]
    fn a_real_session_is_never_driven() {
        let now = Instant::now();
        let mut st = Store::default();
        let env = Envelope { v: 1, source: "claude".into(), event: "UserPromptSubmit".into(), payload: serde_json::json!({"session_id":"setup-tour","prompt":"real"}), ctx: BridgeContext::default(), wait: false };
        st.apply(&env, 0, &Settings::default(), now);
        let real = SessionRef { key: TOUR_KEY.into(), sample: false };
        assert!(!st.drive_sample(&real, Phase::Done, Some(tour_request(3, now)), now));
        let s = st.find(&real).unwrap();
        assert!(s.phase == Phase::Thinking && s.pending.is_none());
        // Nor is a missing sample.
        assert!(!st.drive_sample(&tour_ref(), Phase::Done, None, now));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_request_the_agents_own_reviewer_decides_asks_nobody() {
        let (mut st, s, now) = (Store::default(), Settings::default(), Instant::now());
        st.apply(&env("codex", "UserPromptSubmit", json!({"session_id":"s","prompt":"go"}), false), 0, &s, now);
        let phase = st.sessions[0].phase;
        let mut reviewed = env("codex", "PermissionRequest", json!({"session_id":"s","tool_name":"Bash","tool_input":{"command":"ls"}}), false);
        reviewed.ctx.auto_review = true;
        let fx = st.apply(&reviewed, 1, &s, now + Duration::from_secs(1));
        assert!(fx.is_empty(), "{fx:?}");
        assert!(st.sessions[0].pending.is_none());
        assert_eq!(st.sessions[0].phase, phase);
        assert_eq!(st.sessions[0].updated, now + Duration::from_secs(1));
        // The next one, which the person decides, is asked as ever.
        let mine = env("codex", "PermissionRequest", json!({"session_id":"s","tool_name":"Bash","tool_input":{"command":"ls"}}), true);
        assert!(!st.apply(&mine, 2, &s, now).is_empty());
        assert_eq!(st.sessions[0].phase, Phase::NeedsApproval);
    }

    fn env(source: &str, event: &str, payload: Value, wait: bool) -> Envelope {
        Envelope { v: 1, source: source.into(), event: event.into(), payload, ctx: BridgeContext::default(), wait }
    }

    /// The identity of a real session's request.
    fn real(key: &str, conn: u64) -> RequestRef {
        RequestRef { session: SessionRef { key: key.into(), sample: false }, conn }
    }

    #[test]
    fn a_turn_from_prompt_to_done() {
        let mut st = Store::default();
        let s = Settings::default();
        let now = Instant::now();
        st.apply(&env("claude", "SessionStart", json!({"session_id":"s","cwd":"/w/shop"}), false), 0, &s, now);
        assert_eq!(st.sessions[0].phase, Phase::Ready);
        assert_eq!(st.sessions[0].project, "shop");
        st.apply(&env("claude", "UserPromptSubmit", json!({"session_id":"s","prompt":"fix the cart"}), false), 0, &s, now);
        assert_eq!(st.sessions[0].phase, Phase::Thinking);
        assert_eq!(st.sessions[0].title, "fix the cart");
        st.apply(&env("claude", "PreToolUse", json!({"session_id":"s","tool_name":"Bash","tool_input":{"command":"npm test"}}), false), 0, &s, now);
        assert_eq!(st.sessions[0].status_text(), "Running npm test");
        st.apply(&env("claude", "PostToolUse", json!({"session_id":"s"}), false), 0, &s, now);
        let fx = st.apply(&env("claude", "Stop", json!({"session_id":"s","last_assistant_message":"All green."}), false), 0, &s, now);
        assert_eq!(st.sessions[0].phase, Phase::Done);
        assert_eq!(st.sessions[0].message, "All green.");
        assert!(fx.contains(&Effect::Sound("finished")));
        assert!(fx.contains(&Effect::RevealForDone("claude:s".into())));
        st.apply(&env("claude", "SessionEnd", json!({"session_id":"s"}), false), 0, &s, now);
        assert!(st.sessions.is_empty());
    }

    #[test]
    fn approval_is_held_then_answered() {
        let mut st = Store::default();
        let s = Settings::default();
        let now = Instant::now();
        let fx = st.apply(
            &env("claude", "PermissionRequest", json!({"session_id":"s","tool_name":"Bash","tool_input":{"command":"rm -rf dist"}}), true),
            7,
            &s,
            now,
        );
        assert_eq!(st.sessions[0].phase, Phase::NeedsApproval);
        assert!(fx.contains(&Effect::RevealForAttention("claude:s".into())));
        assert_eq!(st.waiting_count(), 1);
        let (conn, reply) = st.decide(&real("claude:s", 7), Decision::Deny("keep dist".into()), now).unwrap();
        assert_eq!(conn, 7);
        assert!(reply.stdout.contains("\"deny\""));
        assert_eq!(st.sessions[0].phase, Phase::Thinking);
        assert!(st.decide(&real("claude:s", 7), Decision::Allow, now).is_none());
    }

    #[test]
    fn answering_in_the_terminal_clears_the_card() {
        let mut st = Store::default();
        let s = Settings::default();
        let now = Instant::now();
        st.apply(&env("claude", "PermissionRequest", json!({"session_id":"s","tool_name":"Bash","tool_input":{}}), true), 3, &s, now);
        st.connection_closed(3, now);
        assert!(st.sessions[0].pending.is_none());
        assert_eq!(st.sessions[0].phase, Phase::Thinking);
    }

    #[test]
    fn native_approvals_pass_straight_through() {
        let mut st = Store::default();
        let s = Settings { native_approvals: true, ..Default::default() };
        let fx = st.apply(&env("claude", "PermissionRequest", json!({"session_id":"s","tool_name":"Bash","tool_input":{}}), true), 9, &s, Instant::now());
        assert!(fx.iter().any(|e| matches!(e, Effect::Reply(9, r) if r.stdout.is_empty())));
        assert_eq!(st.sessions[0].phase, Phase::Attention);
        assert!(st.sessions[0].pending.is_none());
    }

    #[test]
    fn cursor_is_released_at_once_unless_answers_are_switched_on() {
        let mut st = Store::default();
        let payload = json!({"conversation_id":"c","command":"ls"});
        let fx = st.apply(&env("cursor", "beforeShellExecution", payload.clone(), true), 4, &Settings::default(), Instant::now());
        assert!(fx.iter().any(|e| matches!(e, Effect::Reply(4, r) if r.stdout.is_empty())));
        assert_eq!(st.sessions[0].phase, Phase::Tool);
        assert!(st.sessions[0].pending.is_none());

        let on = Settings { cursor_answers: true, ..Default::default() };
        let fx = st.apply(&env("cursor", "beforeShellExecution", payload, true), 5, &on, Instant::now());
        assert!(!fx.iter().any(|e| matches!(e, Effect::Reply(..))));
        assert_eq!(st.sessions[0].phase, Phase::NeedsApproval);
        st.sessions[0].pending.as_mut().unwrap().read = true;
        let (conn, reply) = st.decide(&real("cursor:c", 5), Decision::Allow, Instant::now()).unwrap();
        assert_eq!(conn, 5);
        assert!(reply.stdout.contains("\"permission\":\"allow\""));
    }

    #[test]
    fn subagents_are_listed_with_what_they_are_doing() {
        let mut st = Store::default();
        let s = Settings::default();
        let now = Instant::now();
        st.apply(&env("claude", "UserPromptSubmit", json!({"session_id":"s","prompt":"tidy up"}), false), 0, &s, now);
        st.apply(&env("claude", "PreToolUse", json!({"session_id":"s","tool_name":"Agent","tool_input":{"description":"Map the routes","subagent_type":"Explore"}}), false), 0, &s, now);
        st.apply(&env("claude", "PreToolUse", json!({"session_id":"s","tool_name":"Agent","tool_input":{"description":"Write the tests"}}), false), 0, &s, now);
        st.apply(&env("claude", "SubagentStart", json!({"session_id":"s","agent_id":"a","agent_type":"general-purpose"}), false), 0, &s, now);
        st.apply(&env("claude", "SubagentStart", json!({"session_id":"s","agent_id":"b","agent_type":"Explore"}), false), 0, &s, now);
        let names: Vec<String> = st.sessions[0].subagents.iter().map(|a| a.name()).collect();
        assert_eq!(names, vec!["general-purpose (Write the tests)", "Explore (Map the routes)"]);
        assert_eq!(st.sessions[0].status_text(), "Delegating Write the tests");

        // Work inside a subagent shows on its own line and leaves the session's line alone.
        st.apply(&env("claude", "PreToolUse", json!({"session_id":"s","agent_id":"b","tool_name":"Read","tool_input":{"file_path":"/w/src/routes.ts"}}), false), 0, &s, now);
        assert_eq!(st.sessions[0].subagents[1].activity(false), "Reading routes.ts");
        assert_eq!(st.sessions[0].status_text(), "Delegating Write the tests");
        st.apply(&env("claude", "PostToolUse", json!({"session_id":"s","agent_id":"b","tool_name":"Read"}), false), 0, &s, now);
        assert_eq!(st.sessions[0].subagents[1].activity(false), "Thinking…");

        st.apply(&env("claude", "SubagentStop", json!({"session_id":"s","agent_id":"a","agent_type":"general-purpose"}), false), 0, &s, now);
        assert_eq!(st.sessions[0].subagents.len(), 1);
        assert_eq!(st.sessions[0].subagents[0].id, "b");
        // The finished one stays listed until the person's next prompt, and can be picked up again.
        assert_eq!(st.sessions[0].finished[0].id, "a");
        assert!(st.sessions[0].finished[0].ended.is_some());
        st.apply(&env("claude", "PreToolUse", json!({"session_id":"s","agent_id":"a","tool_name":"Bash","tool_input":{"command":"ls"}}), false), 0, &s, now);
        assert!(st.sessions[0].finished.is_empty());
        assert_eq!(st.sessions[0].subagents[1].name(), "general-purpose (Write the tests)");
        assert_eq!(st.sessions[0].subagents[1].activity(false), "$ ls");
        st.apply(&env("claude", "SubagentStop", json!({"session_id":"s","agent_id":"a"}), false), 0, &s, now);
        st.apply(&env("claude", "UserPromptSubmit", json!({"session_id":"s","prompt":"next"}), false), 0, &s, now);
        assert!(st.sessions[0].finished.is_empty());
        // A subagent that goes silent is dropped in the end.
        assert!(st.sweep(&Settings { idle_cleanup_minutes: 0, ..Default::default() }, now + Duration::from_secs(31 * 60)));
        assert!(st.sessions[0].subagents.is_empty());
    }

    /// `Stop` as Claude Code sends it while `ids` are still running in the background.
    fn stop_with(ids: &[&str]) -> Envelope {
        let tasks: Vec<Value> = ids
            .iter()
            .map(|id| json!({"id":id,"type":"subagent","status":"running","description":format!("Task {id}"),"agent_type":"Explore"}))
            .collect();
        env("claude", "Stop", json!({"session_id":"s","last_assistant_message":"Waiting on them.","background_tasks":tasks}), false)
    }

    #[test]
    fn a_turn_that_ends_with_subagents_still_running_is_not_finished() {
        let mut st = Store::default();
        let s = Settings::default();
        let now = Instant::now();
        let note = env("claude", "UserPromptSubmit", json!({"session_id":"s","prompt":"<task-notification>\n<task-id>a</task-id>"}), false);
        st.apply(&env("claude", "UserPromptSubmit", json!({"session_id":"s","prompt":"check both"}), false), 0, &s, now);
        st.apply(&env("claude", "SubagentStart", json!({"session_id":"s","agent_id":"a","agent_type":"Explore"}), false), 0, &s, now);
        // "b" was never announced (the app started later); the list in the stop event names it.
        let fx = st.apply(&stop_with(&["a", "b"]), 0, &s, now);
        assert!(fx.is_empty(), "{fx:?}");
        assert!(st.sessions[0].phase.working());
        assert_eq!(st.sessions[0].status_text(), "Waiting for 2 subagents");
        assert_eq!(st.sessions[0].subagents[1].name(), "Explore (Task b)");

        // One reports back. That message is the agent's own, not something the person typed.
        st.apply(&env("claude", "SubagentStop", json!({"session_id":"s","agent_id":"a"}), false), 0, &s, now);
        assert_eq!(st.sessions[0].status_text(), "Waiting for 1 subagent");
        let fx = st.apply(&note, 0, &s, now);
        assert!(fx.is_empty(), "{fx:?}");
        assert_eq!(st.sessions[0].title, "check both");
        assert_eq!(st.sessions[0].last_prompt, "check both");
        st.apply(&stop_with(&["b"]), 0, &s, now);
        assert_eq!(st.sessions[0].status_text(), "Waiting for 1 subagent");

        // The last one reports back, and only then is the session finished.
        st.apply(&env("claude", "SubagentStop", json!({"session_id":"s","agent_id":"b"}), false), 0, &s, now);
        st.apply(&note, 0, &s, now);
        let fx = st.apply(&stop_with(&[]), 0, &s, now);
        assert_eq!(st.sessions[0].phase, Phase::Done);
        assert!(fx.contains(&Effect::Sound("finished")));
        assert!(fx.contains(&Effect::RevealForDone("claude:s".into())));
    }

    #[test]
    fn a_turn_that_ends_with_a_named_subagent_running_is_not_finished() {
        let s = Settings::default();
        let now = Instant::now();
        let stop = |id: &str| {
            let tasks = json!([{"id":id,"type":"teammate","status":"running","description":"Spec review"}, {"id":"sh1","type":"shell","status":"running","command":"tail -f log"}]);
            env("claude", "Stop", json!({"session_id":"s","last_assistant_message":"Recorded.","background_tasks":tasks}), false)
        };
        // Claude Code lists a subagent started with a name as a teammate. Under its own id or
        // another, it is the one already on the list, and the session waits for it.
        for listed_as in ["a", "specreview@team"] {
            let mut st = Store::default();
            st.apply(&env("claude", "UserPromptSubmit", json!({"session_id":"s","prompt":"yes to all"}), false), 0, &s, now);
            st.apply(&env("claude", "SubagentStart", json!({"session_id":"s","agent_id":"a","agent_type":"specreview"}), false), 0, &s, now);
            let fx = st.apply(&stop(listed_as), 0, &s, now);
            assert!(fx.is_empty(), "{fx:?}");
            assert_eq!(st.sessions[0].status_text(), "Waiting for 1 subagent", "listed as {listed_as}");
            assert_eq!(st.sessions[0].subagents[0].id, "a");
            assert_eq!(st.sessions[0].subagents[0].name(), "specreview (Spec review)");
            st.apply(&env("claude", "SubagentStop", json!({"session_id":"s","agent_id":"a"}), false), 0, &s, now);
            assert_eq!(st.sessions[0].phase, Phase::Done);
        }

        // One the app never heard start is added from the list.
        let mut st = Store::default();
        st.apply(&stop("t1"), 0, &s, now);
        assert_eq!(st.sessions[0].status_text(), "Waiting for 1 subagent");
        assert_eq!(st.sessions[0].subagents[0].name(), "Spec review");

        // A shell in the background alone keeps no session waiting.
        let mut st = Store::default();
        let shell = json!([{"id":"sh1","type":"shell","status":"running","command":"tail -f log"}]);
        st.apply(&env("claude", "Stop", json!({"session_id":"s","background_tasks":shell}), false), 0, &s, now);
        assert_eq!(st.sessions[0].phase, Phase::Done);
    }

    #[test]
    fn a_session_with_a_subagent_at_work_is_never_finished() {
        let s = Settings::default();
        let now = Instant::now();
        let ev = |event: &str, payload: Value| env("claude", event, payload, false);
        let finished = |st: &mut Store| {
            st.apply(&ev("UserPromptSubmit", json!({"session_id":"s","prompt":"go"})), 0, &s, now);
            let fx = st.apply(&ev("Stop", json!({"session_id":"s","background_tasks":[]})), 0, &s, now);
            assert!(fx.contains(&Effect::Sound("finished")));
            assert_eq!(st.sessions[0].phase, Phase::Done);
        };

        // A subagent that starts after the turn ended: the session waits for it, then is finished
        // again, without a second sound.
        let mut st = Store::default();
        finished(&mut st);
        let fx = st.apply(&ev("SubagentStart", json!({"session_id":"s","agent_id":"a","agent_type":"Explore"})), 0, &s, now);
        assert!(fx.is_empty(), "{fx:?}");
        assert_eq!(st.sessions[0].status_text(), "Waiting for 1 subagent");
        let fx = st.apply(&ev("SubagentStop", json!({"session_id":"s","agent_id":"a"})), 0, &s, now);
        assert!(fx.is_empty(), "{fx:?}");
        assert_eq!(st.sessions[0].phase, Phase::Done);

        // The same when the first word of it is a tool it starts. A tool end alone wakes nothing.
        let mut st = Store::default();
        finished(&mut st);
        st.apply(&ev("PostToolUse", json!({"session_id":"s","agent_id":"late","tool_name":"Read"})), 0, &s, now);
        assert_eq!(st.sessions[0].phase, Phase::Done);
        st.apply(&ev("PreToolUse", json!({"session_id":"s","agent_id":"b","tool_name":"Read","tool_input":{"file_path":"a.rs"}})), 0, &s, now);
        assert_eq!(st.sessions[0].status_text(), "Waiting for 2 subagents");

        // What such a subagent asks stays on the card through the person's next prompt, and the
        // session goes back to waiting for it once that is answered elsewhere.
        let mut st = Store::default();
        finished(&mut st);
        let ask = json!({"session_id":"s","agent_id":"c","tool_name":"Bash","tool_input":{"command":"ls"}});
        st.apply(&env("claude", "PermissionRequest", ask, true), 1, &s, now);
        assert_eq!(st.sessions[0].phase, Phase::NeedsApproval);
        let fx = st.apply(&ev("UserPromptSubmit", json!({"session_id":"s","prompt":"and this"})), 0, &s, now);
        assert!(!fx.iter().any(|e| matches!(e, Effect::Reply(..))), "{fx:?}");
        st.apply(&ev("Stop", json!({"session_id":"s","background_tasks":[{"id":"c","type":"subagent","status":"running"}]})), 0, &s, now);
        st.apply(&ev("PostToolUse", json!({"session_id":"s","agent_id":"c","tool_name":"Bash"})), 0, &s, now);
        assert_eq!(st.sessions[0].status_text(), "Waiting for 1 subagent");

        // An agent that lists nothing when its turn ends: a subagent still running is waited for.
        let mut st = Store::default();
        st.apply(&env("codex", "SubagentStart", json!({"session_id":"s"}), false), 0, &s, now);
        let fx = st.apply(&env("codex", "Stop", json!({"session_id":"s"}), false), 0, &s, now);
        assert!(fx.is_empty(), "{fx:?}");
        assert_eq!(st.sessions[0].status_text(), "Waiting for 1 subagent");
        st.apply(&env("codex", "SubagentStop", json!({"session_id":"s"}), false), 0, &s, now);
        assert_eq!(st.sessions[0].phase, Phase::Done);

        // A list that does not name a running subagent says it has stopped, whatever else is on it.
        let mut st = Store::default();
        st.apply(&ev("SubagentStart", json!({"session_id":"s","agent_id":"gone"})), 0, &s, now);
        let shell = json!([{"id":"sh1","type":"shell","status":"running","command":"npm run dev"}]);
        st.apply(&ev("Stop", json!({"session_id":"s","background_tasks":shell})), 0, &s, now);
        assert_eq!(st.sessions[0].phase, Phase::Done);
        assert!(st.sessions[0].subagents.is_empty() && st.sessions[0].finished.len() == 1);
    }

    #[test]
    fn a_long_task_finishes_with_its_own_sound() {
        let s = Settings::default();
        let t0 = Instant::now();
        let at = |secs| t0 + Duration::from_secs(secs);
        let prompt = || env("claude", "UserPromptSubmit", json!({"session_id":"s","prompt":"build it"}), false);
        let ask = || env("claude", "PermissionRequest", json!({"session_id":"s","tool_name":"Bash","tool_input":{"command":"make"}}), false);
        let tool = || env("claude", "PostToolUse", json!({"session_id":"s","tool_name":"Bash"}), false);
        let short = Effect::Sound("finished");
        let long = Effect::Sound("finished_long");

        let mut st = Store::default();
        st.apply(&prompt(), 0, &s, at(0));
        assert!(st.apply(&stop_with(&[]), 0, &s, at(100)).contains(&short));
        // Each prompt starts its own count.
        st.apply(&prompt(), 0, &s, at(1000));
        assert!(st.apply(&stop_with(&[]), 0, &s, at(1060)).contains(&short));
        st.apply(&prompt(), 0, &s, at(2000));
        let fx = st.apply(&stop_with(&[]), 0, &s, at(2130));
        assert!(fx.contains(&long) && !fx.contains(&short), "{fx:?}");

        // The agent says "finished" again for the same turn: the mark of a long one stays.
        assert!(st.sessions[0].long_finish);
        let again = st.apply(&stop_with(&[]), 0, &s, at(2131));
        assert!(!again.contains(&long) && !again.contains(&short), "{again:?}");
        assert!(st.sessions[0].long_finish);

        // How long counts as long is the person's choice.
        let patient = Settings { long_task_minutes: 10, ..Default::default() };
        st.apply(&prompt(), 0, &patient, at(2200));
        assert!(st.apply(&stop_with(&[]), 0, &patient, at(2400)).contains(&short));
        st.apply(&prompt(), 0, &patient, at(2410));
        st.apply(&stop_with(&[]), 0, &patient, at(2420));

        // Time spent waiting for the person is not work.
        st.apply(&prompt(), 0, &s, at(3000));
        st.apply(&ask(), 0, &s, at(3010));
        st.apply(&tool(), 0, &s, at(3600));
        assert!(st.apply(&stop_with(&[]), 0, &s, at(3620)).contains(&short));

        // Subagents in the background belong to the prompt that started them.
        st.apply(&prompt(), 0, &s, at(4000));
        st.apply(&stop_with(&["a"]), 0, &s, at(4050));
        st.apply(&env("claude", "SubagentStop", json!({"session_id":"s","agent_id":"a"}), false), 0, &s, at(4190));
        st.apply(&env("claude", "UserPromptSubmit", json!({"session_id":"s","prompt":"<task-notification>"}), false), 0, &s, at(4190));
        assert!(st.apply(&stop_with(&[]), 0, &s, at(4200)).contains(&long));
    }

    #[test]
    fn reports_the_agent_gets_are_told_from_what_the_person_types() {
        let hand_back = "Another Claude session sent a message:\n<agent-message from=\"a1\">\nDone.\n</agent-message>";
        assert!(is_task_report("<task-notification>\n<task-id>a</task-id>"));
        assert!(is_task_report(hand_back));
        assert!(is_task_report(&format!("<system-reminder>\nnote\n</system-reminder>\n{hand_back}")));
        assert!(!is_task_report("why does it say <task-notification> here?"));
        assert!(!is_task_report("<system-reminder>note</system-reminder> fix the cart"));

        // A report leaves the person's prompt and the finished subagents on the list.
        let mut st = Store::default();
        let s = Settings::default();
        let now = Instant::now();
        st.apply(&env("claude", "UserPromptSubmit", json!({"session_id":"s","prompt":"check both"}), false), 0, &s, now);
        st.apply(&env("claude", "SubagentStart", json!({"session_id":"s","agent_id":"a"}), false), 0, &s, now);
        st.apply(&env("claude", "SubagentStop", json!({"session_id":"s","agent_id":"a"}), false), 0, &s, now);
        let fx = st.apply(&env("claude", "UserPromptSubmit", json!({"session_id":"s","prompt":hand_back}), false), 0, &s, now);
        assert!(fx.is_empty(), "{fx:?}");
        assert_eq!(st.sessions[0].last_prompt, "check both");
        assert_eq!(st.sessions[0].finished.len(), 1);
    }

    #[test]
    fn a_stop_with_nothing_in_the_background_clears_leftover_subagents() {
        let mut st = Store::default();
        let s = Settings::default();
        let now = Instant::now();
        st.apply(&env("claude", "SubagentStart", json!({"session_id":"s","agent_id":"a"}), false), 0, &s, now);
        st.apply(&stop_with(&[]), 0, &s, now);
        assert!(st.sessions[0].subagents.is_empty());
        assert_eq!(st.sessions[0].phase, Phase::Done);
    }

    #[test]
    fn a_background_subagents_request_outlives_the_sessions_turn() {
        let mut st = Store::default();
        let s = Settings::default();
        let now = Instant::now();
        let ask = json!({"session_id":"s","agent_id":"a","tool_name":"Bash","tool_input":{"command":"ls"}});
        st.apply(&env("claude", "SubagentStart", json!({"session_id":"s","agent_id":"a"}), false), 0, &s, now);
        st.apply(&env("claude", "PermissionRequest", ask.clone(), true), 1, &s, now);
        let kept = |fx: &[Effect]| !fx.iter().any(|e| matches!(e, Effect::Reply(..)));
        assert!(kept(&st.apply(&stop_with(&["a"]), 0, &s, now)));
        assert!(kept(&st.apply(&env("claude", "UserPromptSubmit", json!({"session_id":"s","prompt":"and another thing"}), false), 0, &s, now)));
        assert_eq!(st.sessions[0].phase, Phase::NeedsApproval);

        // Answered in the terminal after the session's turn is over: back to waiting for the subagent.
        st.apply(&stop_with(&["a"]), 0, &s, now);
        st.apply(&env("claude", "PostToolUse", json!({"session_id":"s","agent_id":"a","tool_name":"Bash"}), false), 0, &s, now);
        assert!(st.sessions[0].pending.is_none());
        assert_eq!(st.sessions[0].status_text(), "Waiting for 1 subagent");

        // Once that subagent is gone, the end of the turn lets go of what it asked.
        st.apply(&env("claude", "PermissionRequest", ask, true), 2, &s, now);
        assert!(!kept(&st.apply(&stop_with(&[]), 0, &s, now)));
        assert_eq!(st.sessions[0].phase, Phase::Done);
    }

    #[test]
    fn a_prompt_pointed_at_only_clears_for_the_subagent_that_asked() {
        let mut st = Store::default();
        let s = Settings { native_approvals: true, ..Default::default() };
        let now = Instant::now();
        st.apply(&stop_with(&["a", "b"]), 0, &s, now);
        st.apply(&env("claude", "PermissionRequest", json!({"session_id":"s","agent_id":"a","tool_name":"Bash","tool_input":{}}), true), 1, &s, now);
        st.apply(&env("claude", "PostToolUse", json!({"session_id":"s","agent_id":"b","tool_name":"Read"}), false), 0, &s, now);
        assert_eq!(st.sessions[0].phase, Phase::Attention);
        st.apply(&env("claude", "PostToolUse", json!({"session_id":"s","agent_id":"a","tool_name":"Bash"}), false), 0, &s, now);
        assert_eq!(st.sessions[0].status_text(), "Waiting for 2 subagents");
    }

    #[test]
    fn a_subagents_folder_and_model_are_not_the_sessions() {
        let mut st = Store::default();
        let s = Settings::default();
        let now = Instant::now();
        st.apply(&env("claude", "PostToolUse", json!({"session_id":"s","cwd":"/w/shop","model":"big"}), false), 0, &s, now);
        st.apply(&env("claude", "PostToolUse", json!({"session_id":"s","agent_id":"a","cwd":"/w/copy","model":"small"}), false), 0, &s, now);
        assert_eq!((st.sessions[0].project.as_str(), st.sessions[0].model.as_str()), ("shop", "big"));
    }

    #[test]
    fn the_title_claude_gave_the_session_replaces_the_first_prompt() {
        let file = std::env::temp_dir().join(format!("code-alert-title-{}.jsonl", std::process::id()));
        let write = |lines: &[&str]| std::fs::write(&file, lines.join("\n")).unwrap();
        let mut st = Store::default();
        let s = Settings::default();
        let now = Instant::now();
        let mut send = |event: &str| {
            st.apply(&env("claude", event, json!({"session_id":"s","prompt":"please fix the auth bug in middleware","transcript_path":file}), false), 0, &s, now);
            st.sessions[0].title.clone()
        };
        write(&[]);
        assert_eq!(send("UserPromptSubmit"), "please fix the auth bug in middleware");
        // The name Claude gives when it had nothing to go on is no name.
        write(&[r#"{"type":"ai-title","aiTitle":"Empty session"}"#]);
        assert_eq!(send("PostToolUse"), "please fix the auth bug in middleware");
        let ai = r#"{"type":"ai-title","aiTitle":"Fix auth bug"}"#;
        write(&[ai, r#"{"type":"user","text":"\"ai-title\""}"#]);
        assert_eq!(send("PostToolUse"), "Fix auth bug");
        // A name the person chose wins, and stays.
        write(&[r#"{"type":"custom-title","customTitle":"Auth"}"#, ai]);
        assert_eq!(send("Stop"), "Auth");
        write(&[ai]);
        assert_eq!(send("Stop"), "Auth");
        let _ = std::fs::remove_file(&file);
    }

    #[test]
    fn a_name_given_in_the_middle_of_a_turn_shows_before_the_turn_ends() {
        let file = std::env::temp_dir().join(format!("code-alert-rename-{}.jsonl", std::process::id()));
        let write = |lines: &[&str]| std::fs::write(&file, lines.join("\n")).unwrap();
        let mut st = Store::default();
        let s = Settings::default();
        let t0 = Instant::now();
        let mut send = |event: &str, at: Instant| {
            st.apply(&env("claude", event, json!({"session_id":"s","prompt":"fix the cart","transcript_path":file}), false), 0, &s, at);
            st.sessions[0].title.clone()
        };
        write(&[r#"{"type":"ai-title","aiTitle":"Fix cart"}"#]);
        assert_eq!(send("UserPromptSubmit", t0), "Fix cart");
        write(&[r#"{"type":"ai-title","aiTitle":"Fix cart"}"#, r#"{"type":"custom-title","customTitle":"Cart"}"#]);
        // Not on every tool call: the file is read again only now and then.
        assert_eq!(send("PostToolUse", t0 + Duration::from_secs(3)), "Fix cart");
        assert_eq!(send("PostToolUse", t0 + Duration::from_secs(11)), "Cart");
        let _ = std::fs::remove_file(&file);
    }

    #[test]
    fn the_project_is_the_repository_and_a_worktree_is_named() {
        let root = std::env::temp_dir().join(format!("code-alert-project-{}", std::process::id()));
        let main = root.join("shop");
        let tree = root.join("trees/new-cart");
        std::fs::create_dir_all(main.join(".git/worktrees/new-cart")).unwrap();
        std::fs::create_dir_all(main.join("app/src")).unwrap();
        std::fs::create_dir_all(tree.join("app")).unwrap();
        std::fs::write(tree.join(".git"), format!("gitdir: {}/.git/worktrees/new-cart\n", main.display())).unwrap();
        let of = |p: std::path::PathBuf| project_and_worktree(&p.to_string_lossy());
        assert_eq!(of(main.join("app/src")), ("shop".into(), "".into()));
        assert_eq!(of(tree.join("app")), ("shop".into(), "new-cart".into()));
        assert_eq!(project_and_worktree("/nowhere/notes/"), ("notes".into(), "".into()));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_finished_session_nobody_looked_at_is_listed_above_working_ones() {
        let mut st = Store::default();
        let s = Settings::default();
        let now = Instant::now();
        st.apply(&env("claude", "Stop", json!({"session_id":"done"}), false), 0, &s, now);
        st.apply(&env("claude", "PostToolUse", json!({"session_id":"busy"}), false), 0, &s, now + Duration::from_secs(5));
        assert_eq!(st.headline().unwrap().key, "claude:done");
        st.sessions[0].unread = false;
        assert_eq!(st.headline().unwrap().key, "claude:busy");
    }

    #[test]
    fn subagents_without_ids_are_counted_in_and_out() {
        let mut st = Store::default();
        let s = Settings::default();
        let now = Instant::now();
        st.apply(&env("codex", "SubagentStart", json!({"session_id":"s"}), false), 0, &s, now);
        st.apply(&env("codex", "SubagentStart", json!({"session_id":"s"}), false), 0, &s, now);
        assert_eq!(st.sessions[0].subagents.len(), 2);
        assert_eq!(st.sessions[0].subagents[0].name(), "Subagent");
        st.apply(&env("codex", "SubagentStop", json!({"session_id":"s"}), false), 0, &s, now);
        st.apply(&env("codex", "SubagentStop", json!({"session_id":"s"}), false), 0, &s, now);
        st.apply(&env("codex", "SubagentStop", json!({"session_id":"s"}), false), 0, &s, now);
        assert!(st.sessions[0].subagents.is_empty());
    }

    #[test]
    fn a_request_survives_other_subagents_and_a_second_one_waits_its_turn() {
        let mut st = Store::default();
        let s = Settings::default();
        let now = Instant::now();
        let ask = |agent: &str, cmd: &str| json!({"session_id":"s","agent_id":agent,"tool_name":"Bash","tool_input":{"command":cmd}});
        st.apply(&env("claude", "SubagentStart", json!({"session_id":"s","agent_id":"a","agent_type":"Explore"}), false), 0, &s, now);
        st.apply(&env("claude", "PermissionRequest", ask("a", "ls"), true), 1, &s, now);
        assert!(st.sessions[0].subagent_waiting("a"));
        assert_eq!(st.sessions[0].pending.as_ref().unwrap().from, "Explore");

        // Another subagent carries on: the card stays and nobody is released.
        let fx = st.apply(&env("claude", "PreToolUse", json!({"session_id":"s","agent_id":"b","tool_name":"Grep","tool_input":{"pattern":"x"}}), false), 0, &s, now);
        assert!(!fx.iter().any(|e| matches!(e, Effect::Reply(..))));
        assert_eq!(st.sessions[0].phase, Phase::NeedsApproval);

        // That one asks too: it waits behind the first card and its bridge is held.
        let fx = st.apply(&env("claude", "PermissionRequest", ask("b", "pwd"), true), 2, &s, now);
        assert!(!fx.iter().any(|e| matches!(e, Effect::Reply(..))));
        assert_eq!(st.sessions[0].queued(), 1);
        assert_eq!(st.sessions[0].pending.as_ref().unwrap().conn, 1);

        st.sessions[0].pending.as_mut().unwrap().read = true;
        let (conn, _) = st.decide(&real("claude:s", 1), Decision::Allow, now).unwrap();
        assert_eq!(conn, 1);
        assert_eq!(st.sessions[0].phase, Phase::NeedsApproval);
        assert_eq!(st.sessions[0].pending.as_ref().unwrap().conn, 2);
        assert!(!st.sessions[0].subagent_waiting("a"));

        // The second one is answered in the terminal: its own next event clears the card.
        let fx = st.apply(&env("claude", "PostToolUse", json!({"session_id":"s","agent_id":"b","tool_name":"Bash"}), false), 0, &s, now);
        assert!(fx.iter().any(|e| matches!(e, Effect::Reply(2, r) if r.stdout.is_empty())));
        assert!(st.sessions[0].pending.is_none());

        // Removing a session lets go of everything it holds.
        st.apply(&env("claude", "PermissionRequest", ask("a", "ls"), true), 3, &s, now);
        st.apply(&env("claude", "PermissionRequest", ask("b", "pwd"), true), 4, &s, now);
        let released: Vec<u64> = st.remove(&SessionRef { key: "claude:s".into(), sample: false }).into_iter().map(|(c, _)| c).collect();
        assert_eq!(released, vec![3, 4]);
        assert!(st.sessions.is_empty());
    }

    #[test]
    fn questions_are_read_from_the_tool_input() {
        let mut st = Store::default();
        let payload = json!({"session_id":"s","tool_name":"AskUserQuestion","tool_input":{"questions":[{"question":"Which one?","header":"Pick","multiSelect":true,"options":[{"label":"A","description":"first"},{"label":"B","description":"second"}]}]}});
        st.apply(&env("claude", "PermissionRequest", payload, true), 1, &Settings::default(), Instant::now());
        let p = st.sessions[0].pending.as_ref().unwrap();
        assert_eq!(st.sessions[0].phase, Phase::Question);
        assert_eq!(p.questions.len(), 1);
        assert!(p.questions[0].multi);
        assert_eq!(p.questions[0].choices[1].label, "B");
    }

    #[test]
    fn waiting_sessions_sort_first_and_old_ones_are_swept() {
        let mut st = demo_store(Instant::now());
        let order = st.ordered();
        assert_eq!(st.sessions[order[0]].phase, Phase::NeedsApproval);
        assert_eq!(st.sessions.len(), 4);
        let later = Instant::now() + Duration::from_secs(3 * 3600);
        // Samples are there to be looked at: they stay however long they have been quiet.
        let mut samples = demo_store(Instant::now());
        samples.sweep(&Settings::default(), later);
        assert_eq!(samples.sessions.len(), 4);
        st.sessions.iter_mut().for_each(|s| s.sample = false);
        assert!(st.sweep(&Settings::default(), later));
        // the one still waiting for an answer is kept
        assert_eq!(st.sessions.len(), 1);
    }

    #[test]
    fn a_failure_inside_a_subagent_ends_the_subagent_and_not_the_session() {
        let s = Settings::default();
        let now = Instant::now();
        let mut st = Store::default();
        st.apply(&env("claude", "UserPromptSubmit", json!({"session_id":"s","prompt":"go"}), false), 0, &s, now);
        st.apply(&env("claude", "SubagentStart", json!({"session_id":"s","agent_id":"h1","agent_type":"Explore"}), false), 0, &s, now);
        st.apply(&ask_env("s", "make"), 5, &s, now);
        let fx = st.apply(&env("claude", "StopFailure", json!({"session_id":"s","agent_id":"h1","error":"rate limited"}), false), 0, &s, now);
        let ses = &st.sessions[0];
        assert_ne!(ses.phase, Phase::Failed);
        assert!(!fx.contains(&Effect::Sound("error")), "{fx:?}");
        assert!(ses.subagents.is_empty() && ses.finished.len() == 1);
        assert_eq!(ses.pending.as_ref().map(|p| p.conn), Some(5), "the session's own request is still waiting");
        // The session's own failure still fails it.
        let fx = st.apply(&env("claude", "StopFailure", json!({"session_id":"s","error":"rate limited"}), false), 0, &s, now);
        assert_eq!(st.sessions[0].phase, Phase::Failed);
        assert!(fx.contains(&Effect::Sound("error")));
    }

    #[test]
    fn a_subagent_event_that_names_nobody_settles_nothing_the_session_asked() {
        let s = Settings::default();
        let now = Instant::now();
        for event in ["SubagentStart", "SubagentStop"] {
            let mut st = Store::default();
            st.apply(&env("claude", "UserPromptSubmit", json!({"session_id":"s","prompt":"go"}), false), 0, &s, now);
            st.apply(&env("claude", "SubagentStart", json!({"session_id":"s","agent_type":"Explore"}), false), 0, &s, now);
            st.apply(&ask_env("s", "make"), 5, &s, now);
            let fx = st.apply(&env("claude", event, json!({"session_id":"s","agent_type":"Explore"}), false), 0, &s, now);
            assert!(!fx.iter().any(|e| matches!(e, Effect::Reply(..))), "{event}: {fx:?}");
            assert_eq!(st.sessions[0].pending.as_ref().map(|p| p.conn), Some(5), "{event}");
        }
    }

    #[test]
    fn a_request_the_bridge_had_to_cut_cannot_be_allowed() {
        let s = Settings::default();
        let mut st = Store::default();
        let mut e = ask_env("s", "make");
        e.ctx.cut = 3_000_000;
        st.apply(&e, 5, &s, Instant::now());
        let p = st.sessions[0].pending.as_ref().unwrap();
        assert!(p.too_large && p.cut);
        assert_eq!(p.not_shown, 3_000_000);

        // Whatever it asks: a plan or a question that was cut cannot be approved or answered either.
        let plan = json!({"session_id":"p","tool_name":"ExitPlanMode","tool_input":{"plan":"1. do it"}});
        let question = json!({"session_id":"q","tool_name":"AskUserQuestion","tool_input":{"questions":[{"question":"Which?","options":[{"label":"A"},{"label":"B"}]}]}});
        for (key, payload, go) in [("claude:p", plan, Decision::Allow), ("claude:q", question, Decision::Answer(vec![("Which?".into(), "A".into())]))] {
            for cut in [0, 10] {
                let mut st = Store::default();
                let mut e = env("claude", "PermissionRequest", payload.clone(), true);
                e.ctx.cut = cut;
                st.apply(&e, 7, &s, Instant::now());
                st.sessions[0].pending.as_mut().unwrap().read = true;
                let target = real(key, 7);
                let went = !matches!(st.settle(&target, go.clone(), Instant::now()), Settled::Refused);
                assert_eq!(went, cut == 0, "{key} cut {cut}");
                if cut > 0 {
                    assert!(matches!(st.settle(&target, Decision::Deny("no".into()), Instant::now()), Settled::Send(7, _)), "{key}");
                }
            }
        }
    }

    fn ask_env(session: &str, cmd: &str) -> Envelope {
        env("claude", "PermissionRequest", json!({"session_id":session,"tool_name":"Bash","tool_input":{"command":cmd}}), true)
    }

    /// A sample session waiting on connection `conn`, built the way the sample builders do.
    fn sample_waiting(conn: u64) -> Store {
        let mut st = Store::default();
        st.apply(&ask_env("sample", "ls"), conn, &Settings::default(), Instant::now());
        for s in &mut st.sessions {
            s.sample = true;
        }
        st
    }

    #[test]
    fn answering_or_removing_a_sample_sends_nothing_and_leaves_a_real_request_alone() {
        let now = Instant::now();
        let mut st = sample_waiting(5);
        st.apply(&ask_env("real", "pwd"), 5, &Settings::default(), now);
        assert!(st.decide(&RequestRef { session: SessionRef { key: "claude:sample".into(), sample: true }, conn: 5 }, Decision::Allow, now).is_none());
        assert!(st.sessions.iter().find(|s| s.sample).unwrap().pending.is_none());
        let real = st.sessions.iter().find(|s| !s.sample).unwrap();
        assert_eq!(real.pending.as_ref().unwrap().conn, 5);

        let mut st = sample_waiting(5);
        st.apply(&ask_env("real", "pwd"), 5, &Settings::default(), now);
        assert!(st.remove(&SessionRef { key: "claude:sample".into(), sample: true }).is_empty());
        assert_eq!(st.sessions.len(), 1);
        assert_eq!(st.sessions[0].pending.as_ref().unwrap().conn, 5);
    }

    #[test]
    fn a_real_connection_closing_leaves_a_sample_card() {
        let now = Instant::now();
        let mut st = sample_waiting(5);
        st.connection_closed(5, now);
        assert!(st.sessions[0].pending.is_some());
        assert_eq!(st.sessions[0].phase, Phase::NeedsApproval);
    }

    #[test]
    fn real_events_with_a_sample_key_never_touch_the_sample() {
        let now = Instant::now();
        let mut st = sample_waiting(5);
        // The real turn moves on: nothing is released for the sample, and the sample stays as it was.
        let fx = st.apply(&env("claude", "UserPromptSubmit", json!({"session_id":"sample","prompt":"hi"}), false), 0, &Settings::default(), now);
        assert!(!fx.iter().any(|e| matches!(e, Effect::Reply(5, _))));
        assert_eq!(st.sessions.len(), 2);
        let sample = st.sessions.iter().find(|s| s.sample).unwrap();
        assert!(sample.pending.is_some());
        assert!(sample.title.is_empty());
        let real = st.sessions.iter().find(|s| !s.sample).unwrap();
        assert_eq!(real.key, "claude:sample");
        assert_eq!(real.title, "hi");
        // A real session ending does not remove the sample.
        st.apply(&env("claude", "SessionEnd", json!({"session_id":"sample"}), false), 0, &Settings::default(), now);
        assert_eq!(st.sessions.len(), 1);
        assert!(st.sessions[0].sample);
    }

    #[test]
    fn every_sample_builder_marks_its_sessions() {
        for st in [demo_store(Instant::now()), demo_store_asks(Instant::now()), demo_store_calm(Instant::now()), demo_store_busy(Instant::now())] {
            assert!(!st.sessions.is_empty());
            assert!(st.sessions.iter().all(|s| s.sample));
        }
        assert!(!Store::default().sessions.iter().any(|s| s.sample));
    }

    #[test]
    fn showing_and_clearing_samples_keeps_real_sessions() {
        let now = Instant::now();
        let mut st = Store::default();
        st.apply(&env("claude", "UserPromptSubmit", json!({"session_id":"a1","prompt":"real work"}), false), 0, &Settings::default(), now);
        st.show_samples(demo_store(now));
        let count = st.sessions.len();
        assert!(st.sessions.iter().any(|s| !s.sample && s.title == "real work"));
        // Showing again refreshes instead of doubling.
        st.show_samples(demo_store(now));
        assert_eq!(st.sessions.len(), count);
        st.clear_samples();
        assert_eq!(st.sessions.len(), 1);
        assert!(!st.sessions[0].sample);
        assert_eq!(st.sessions[0].title, "real work");
    }

    #[test]
    fn a_sample_row_says_sample() {
        let st = demo_store(Instant::now());
        assert!(st.sessions.iter().all(|s| s.status_text().contains("Sample")));
        let mut real = Store::default();
        real.apply(&env("claude", "SessionStart", json!({"session_id":"s"}), false), 0, &Settings::default(), Instant::now());
        assert!(!real.sessions[0].status_text().contains("Sample"));
    }
}

#[cfg(test)]
mod action_text_tests {
    use super::*;
    use serde_json::json;

    fn env(payload: Value, ctx_cwd: &str) -> Envelope {
        let ctx = BridgeContext { cwd: ctx_cwd.into(), ..Default::default() };
        Envelope { v: 1, source: "claude".into(), event: "PermissionRequest".into(), payload, ctx, wait: true }
    }

    /// The identity of a real session's request.
    fn real(key: &str, conn: u64) -> RequestRef {
        RequestRef { session: SessionRef { key: key.into(), sample: false }, conn }
    }

    /// The card text for one request, made the way a real request is.
    fn card(tool: &str, input: Value) -> String {
        let mut st = Store::default();
        let payload = json!({"session_id":"s","tool_name":tool,"tool_input":input});
        st.apply(&env(payload, ""), 1, &Settings::default(), Instant::now());
        st.sessions[0].pending.as_ref().expect("a card").detail.clone()
    }

    fn lines(n: usize, tag: &str) -> String {
        (0..n).map(|i| format!("{tag} line {i}")).collect::<Vec<_>>().join("\n")
    }

    #[test]
    fn an_edit_holds_every_old_and_new_line() {
        let text = card("Edit", json!({"file_path":"/w/a.rs","old_string":lines(40,"old"),"new_string":lines(40,"new")}));
        assert_eq!(text.lines().filter(|l| l.starts_with("- ")).count(), 40);
        assert_eq!(text.lines().filter(|l| l.starts_with("+ ")).count(), 40);
        assert!(text.contains("- old line 39") && text.contains("+ new line 39"));
        assert_eq!(text.lines().next(), Some("/w/a.rs"));
    }

    #[test]
    fn a_multiedit_holds_every_entry_in_order() {
        let edits: Vec<Value> = (1..=3).map(|k| json!({"old_string":lines(9,&format!("o{k}")),"new_string":lines(9,&format!("n{k}"))})).collect();
        let text = card("MultiEdit", json!({"file_path":"/w/a.rs","edits":edits}));
        let at = |needle: &str| text.find(needle).unwrap_or_else(|| panic!("missing {needle}"));
        assert!(at("edit 1 of 3") < at("- o1 line 8"));
        assert!(at("+ n1 line 8") < at("edit 2 of 3"));
        assert!(at("+ n2 line 8") < at("edit 3 of 3"));
        assert!(at("edit 3 of 3") < at("+ n3 line 8"));
    }

    fn fresh_dir(tag: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("code-alert-ap1-{tag}-{}-{:?}", std::process::id(), std::thread::current().id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn write_card(path: &str, ctx_cwd: &str, payload_cwd: Option<&str>) -> Pending {
        let mut payload = json!({"session_id":"s","tool_name":"Write","tool_input":{"file_path":path,"content":"one\ntwo\nthree"}});
        if let Some(c) = payload_cwd {
            payload["cwd"] = json!(c);
        }
        let mut st = Store::default();
        st.apply(&env(payload, ctx_cwd), 1, &Settings::default(), Instant::now());
        st.sessions[0].pending.clone().unwrap()
    }

    #[test]
    fn a_notebook_edit_holds_path_mode_and_source() {
        let text = card("NotebookEdit", json!({"notebook_path":"/w/n.ipynb","cell_id":"c1","cell_type":"code","edit_mode":"insert","new_source":"a = 1\nb = 2"}));
        assert_eq!(text.lines().next(), Some("/w/n.ipynb"));
        for want in ["c1", "code", "insert", "+ a = 1", "+ b = 2"] {
            assert!(text.contains(want), "{want} in {text}");
        }
    }

    #[test]
    fn a_write_says_whether_it_replaces_a_file() {
        let dir = fresh_dir("write");
        std::fs::write(dir.join("here.txt"), "x").unwrap();
        let here = dir.join("here.txt").display().to_string();
        let new = dir.join("new.txt").display().to_string();
        let nowhere = dir.join("no-folder/new.txt").display().to_string();
        let p = write_card(&here, "", None);
        assert!(p.detail.contains("replaces an existing file"));
        assert!(p.detail.contains("+ one\n+ two\n+ three"));
        let p = write_card(&new, "", None);
        assert!(p.detail.contains("new file") && !p.detail.contains("replaces"));
        assert!(p.detail.contains("+ three"));
        let p = write_card(&nowhere, "", None);
        assert!(p.detail.contains("can't tell whether this file exists"));
        assert!(p.detail.contains("+ three"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_relative_write_path_uses_the_request_folder_then_the_bridge_folder() {
        let dir = fresh_dir("rel");
        std::fs::write(dir.join("here.txt"), "x").unwrap();
        let d = dir.display().to_string();
        assert!(write_card("here.txt", "", Some(&d)).detail.contains("replaces an existing file"));
        assert!(write_card("here.txt", &d, None).detail.contains("replaces an existing file"));
        assert!(write_card("fresh.txt", &d, None).detail.contains("new file"));
        assert!(write_card("here.txt", "", None).detail.contains("can't tell whether this file exists"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_write_through_a_link_shows_where_it_leads_or_cannot_tell() {
        let dir = fresh_dir("link");
        std::fs::write(dir.join("real.txt"), "x").unwrap();
        std::os::unix::fs::symlink(dir.join("real.txt"), dir.join("good")).unwrap();
        std::os::unix::fs::symlink(dir.join("missing.txt"), dir.join("dangling")).unwrap();
        let good = write_card(&dir.join("good").display().to_string(), "", None);
        assert!(good.detail.contains("replaces an existing file"));
        let real = std::fs::canonicalize(dir.join("real.txt")).unwrap().display().to_string();
        assert!(good.detail.contains(&real), "{}", good.detail);
        let bad = write_card(&dir.join("dangling").display().to_string(), "", None);
        assert!(bad.detail.contains("can't tell whether this file exists"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_check_that_is_too_slow_cannot_tell() {
        let started = Instant::now();
        let got = within(Duration::from_millis(50), || {
            std::thread::sleep(Duration::from_millis(600));
            WriteStatus::New
        });
        assert_eq!(got, WriteStatus::Unknown);
        assert!(started.elapsed() < Duration::from_millis(400));
    }

    #[test]
    fn only_a_few_write_checks_are_unanswered_at_once() {
        let gate: &'static CheckGate = Box::leak(Box::new(CheckGate::new(2)));
        // Two checks that hang until released.
        let mut release = vec![];
        for _ in 0..2 {
            let (tx, rx) = std::sync::mpsc::channel::<()>();
            release.push(tx);
            let got = within_gate(gate, Duration::from_millis(20), move || {
                let _ = rx.recv();
                WriteStatus::New
            });
            assert_eq!(got, WriteStatus::Unknown);
        }
        assert_eq!(gate.busy(), 2);
        // A third gets "can't tell" at once, and its check never runs.
        let ran = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = ran.clone();
        let started = Instant::now();
        let got = within_gate(gate, Duration::from_secs(5), move || {
            flag.store(true, std::sync::atomic::Ordering::SeqCst);
            WriteStatus::New
        });
        assert_eq!(got, WriteStatus::Unknown);
        assert!(started.elapsed() < Duration::from_secs(1));
        std::thread::sleep(Duration::from_millis(50));
        assert!(!ran.load(std::sync::atomic::Ordering::SeqCst));
        assert_eq!(gate.busy(), 2);
        // Once the hung checks answer, their places are free again.
        drop(release);
        let deadline = Instant::now() + Duration::from_secs(5);
        while gate.busy() > 0 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(gate.busy(), 0);
        assert_eq!(within_gate(gate, Duration::from_secs(5), || WriteStatus::New), WriteStatus::New);
        assert_eq!(gate.busy(), 0);
    }

    #[test]
    fn a_bash_request_outside_the_sandbox_says_so_even_when_shown_whole() {
        for input in [
            json!({"command":"make","description":5,"dangerouslyDisableSandbox":true}),
            json!({"command":["make"],"dangerouslyDisableSandbox":true}),
        ] {
            let text = card("Bash", input.clone());
            assert!(text.lines().next().unwrap().contains("outside the sandbox"), "{text}");
            assert!(text.contains(&serde_json::to_string_pretty(&input).unwrap()), "{text}");
        }
        assert!(!card("Bash", json!({"command":7,"dangerouslyDisableSandbox":false})).contains("outside the sandbox"));
        assert!(!card("Bash", json!({"command":7,"dangerouslyDisableSandbox":"yes"})).contains("outside the sandbox"));
        assert!(!card("Glob", json!({"pattern":"*","dangerouslyDisableSandbox":true})).contains("outside the sandbox"));
    }

    #[test]
    fn a_bash_request_outside_the_sandbox_says_so_and_lists_what_the_layout_leaves_out() {
        let text = card("Bash", json!({"command":"make","description":"build","dangerouslyDisableSandbox":true,"timeout":120000}));
        let all: Vec<&str> = text.lines().collect();
        assert!(all[0].contains("outside the sandbox"));
        assert_eq!(&all[1..3], ["make", "# build"]);
        let at = all.iter().position(|l| *l == "other input:").expect("other input");
        assert_eq!(all[at + 1], "timeout: 120000");
        assert!(!text.contains("dangerouslyDisableSandbox"));
        let plain = card("Bash", json!({"command":"make","dangerouslyDisableSandbox":false}));
        assert!(!plain.contains("outside the sandbox"));
        assert!(plain.contains("dangerouslyDisableSandbox: false"));
    }

    #[test]
    fn input_that_does_not_fit_the_layout_is_shown_whole() {
        let edit = card("Edit", json!({"file_path":"/w/a","old_string":5,"new_string":"x"}));
        assert_eq!(edit, serde_json::to_string_pretty(&json!({"file_path":"/w/a","old_string":5,"new_string":"x"})).unwrap());
        let multi = card("MultiEdit", json!({"file_path":"/w/a","edits":"nope"}));
        assert!(multi.contains("\"edits\": \"nope\"") && multi.starts_with('{'));
        let other = card("Glob", json!({"pattern":"*.rs"}));
        assert_eq!(other, "{\n  \"pattern\": \"*.rs\"\n}");
    }

    #[test]
    fn hidden_characters_are_made_visible_and_flagged() {
        let text = card("Bash", json!({"command":"ls \u{202E}txt\u{200B}\r"}));
        assert!(text.contains("ls <U+202E>txt<U+200B><U+000D>"), "{text}");
        assert!(text.contains("hidden characters"));
        let path = card("Read", json!({"file_path":"/a\nb"}));
        assert!(path.contains("/a<U+000A>b") && path.contains("hidden characters"));
        let clean = card("Bash", json!({"command":"echo\tok"}));
        assert!(!clean.contains("hidden characters") && clean.contains('\t'));
    }

    #[test]
    fn replace_all_is_stated_and_other_edit_fields_are_listed() {
        let text = card("Edit", json!({"file_path":"/a","old_string":"x","new_string":"y","replace_all":true}));
        assert!(text.contains("every occurrence is replaced"));
        assert!(!text.contains("other input:"));
    }

    fn big_card(len: usize) -> Pending {
        let mut st = Store::default();
        let payload = json!({"session_id":"s","tool_name":"Bash","tool_input":{"command":"a".repeat(len)}});
        st.apply(&env(payload, ""), 1, &Settings::default(), Instant::now());
        st.sessions[0].pending.clone().unwrap()
    }

    #[test]
    fn a_huge_action_is_cut_and_cannot_be_allowed() {
        let p = big_card(250_000);
        assert!(p.too_large);
        assert_eq!(p.not_shown, 50_000);
        assert_eq!(p.detail.chars().count(), 200_000);
        let exact = big_card(200_000);
        assert!(!exact.too_large && exact.not_shown == 0);

        let mut st = Store::default();
        let payload = json!({"session_id":"s","tool_name":"Bash","tool_input":{"command":"é".repeat(250_000)},"permission_suggestions":[{"type":"addRules"}]});
        st.apply(&env(payload, ""), 4, &Settings::default(), Instant::now());
        let now = Instant::now();
        st.sessions[0].pending.as_mut().unwrap().read = true;
        assert!(st.decide(&real("claude:s", 4), Decision::Allow, now).is_none());
        assert!(st.decide(&real("claude:s", 4), Decision::AllowAlways, now).is_none());
        assert!(st.sessions[0].pending.is_some());
        assert!(st.decide(&real("claude:s", 4), Decision::PassThrough, now).is_some());
        let payload = json!({"session_id":"s","tool_name":"Bash","tool_input":{"command":"a".repeat(250_000)}});
        st.apply(&env(payload, ""), 5, &Settings::default(), now);
        assert!(st.decide(&real("claude:s", 5), Decision::Deny(String::new()), now).is_some());
    }

    #[test]
    fn an_allow_waits_until_the_text_was_read() {
        let mut st = Store::default();
        let now = Instant::now();
        st.apply(&env(json!({"session_id":"s","tool_name":"Bash","tool_input":{"command":"ls"}}), ""), 3, &Settings::default(), now);
        assert!(st.decide(&real("claude:s", 3), Decision::Allow, now).is_none());
        assert_eq!(st.sessions[0].phase, Phase::NeedsApproval);
        assert!(st.sessions[0].pending.is_some());
        st.sessions[0].pending.as_mut().unwrap().read = true;
        let (conn, reply) = st.decide(&real("claude:s", 3), Decision::Allow, now).unwrap();
        assert_eq!(conn, 3);
        assert!(reply.stdout.contains("allow"));

        st.apply(&env(json!({"session_id":"s","tool_name":"Bash","tool_input":{"command":"ls"}}), ""), 4, &Settings::default(), now);
        assert!(st.decide(&real("claude:s", 4), Decision::Deny(String::new()), now).is_some());
    }
}

#[cfg(test)]
mod answer_tests {
    use super::*;
    use serde_json::json;

    fn real(key: &str, conn: u64) -> RequestRef {
        RequestRef { session: SessionRef { key: key.into(), sample: false }, conn }
    }

    fn ask(st: &mut Store, session: &str, cmd: &str, conn: u64, now: Instant) {
        let payload = json!({"session_id":session,"tool_name":"Bash","tool_input":{"command":cmd}});
        let env = Envelope { v: 1, source: "claude".into(), event: "PermissionRequest".into(), payload, ctx: BridgeContext::default(), wait: true };
        st.apply(&env, conn, &Settings::default(), now);
    }

    fn mark_read(st: &mut Store) {
        for s in &mut st.sessions {
            if let Some(p) = s.pending.as_mut() {
                p.read = true;
            }
        }
    }

    #[test]
    fn an_answer_for_a_settled_request_sends_nothing_and_leaves_the_next_waiting() {
        let now = Instant::now();
        let mut st = Store::default();
        ask(&mut st, "s", "ls", 1, now);
        ask(&mut st, "s", "rm -rf /", 2, now);
        mark_read(&mut st);
        // The first request is settled, then a second answer drawn for it arrives.
        assert_eq!(st.decide(&real("claude:s", 1), Decision::Allow, now).map(|r| r.0), Some(1));
        mark_read(&mut st);
        assert!(st.decide(&real("claude:s", 1), Decision::Allow, now).is_none());
        let s = &st.sessions[0];
        assert_eq!(s.pending.as_ref().map(|p| p.conn), Some(2));
        assert_eq!(s.phase, Phase::NeedsApproval);
    }

    fn request(st: &mut Store, session: &str, tool: &str, input: Value, conn: u64, now: Instant) {
        let payload = json!({"session_id":session,"tool_name":tool,"tool_input":input,"permission_suggestions":[{"type":"addRules","rules":[{"toolName":"Bash","ruleContent":"git status:*"}],"behavior":"allow","destination":"session"}]});
        let env = Envelope { v: 1, source: "claude".into(), event: "PermissionRequest".into(), payload, ctx: BridgeContext::default(), wait: true };
        st.apply(&env, conn, &Settings::default(), now);
    }

    fn every_answer() -> Vec<Decision> {
        vec![
            Decision::Allow,
            Decision::AllowAlways,
            Decision::Deny(String::new()),
            Decision::Deny("Please revise the plan.".into()),
            Decision::Answer(vec![("Which?".into(), "A".into())]),
            Decision::PassThrough,
        ]
    }

    #[test]
    fn every_kind_of_answer_with_a_stale_connection_is_refused() {
        let now = Instant::now();
        let question = json!({"questions":[{"question":"Which?","options":[{"label":"A"}]}]});
        for (tool, input) in [("Bash", json!({"command":"ls"})), ("ExitPlanMode", json!({"plan":"do it"})), ("AskUserQuestion", question)] {
            for d in every_answer() {
                let mut st = Store::default();
                request(&mut st, "s", tool, input.clone(), 1, now);
                request(&mut st, "s", tool, input.clone(), 2, now);
                mark_read(&mut st);
                // On screen long enough, so only the identity can stop it.
                let mut watch = OnScreen::default();
                watch.report(vec![(real("claude:s", 1), st.sessions[0].pending.as_ref().unwrap().ask)], now);
                let later = now + STEADY;
                assert!(st.decide(&real("claude:s", 2), d.clone(), later).is_none(), "{tool} {d:?}");
                assert_eq!(st.press(&watch, Press::Click(real("claude:s", 2), d.clone()), true, later), Outcome::Nothing, "{tool} {d:?}");
                assert_eq!(st.press(&watch, Press::Click(real("claude:s", 7), d.clone()), true, later), Outcome::Nothing, "{tool} {d:?}");
                assert_eq!(st.sessions[0].pending.as_ref().unwrap().conn, 1, "{tool} {d:?}");
                assert_eq!(st.sessions[0].queued(), 1);
                // The current one still takes the same answer, except that an answer to questions is
                // only taken by a card that asked some.
                let taken = matches!(st.press(&watch, Press::Click(real("claude:s", 1), d.clone()), true, later), Outcome::Send(1, _));
                assert_eq!(taken, !matches!(d, Decision::Answer(_)) || tool == "AskUserQuestion", "{tool} {d:?}");
            }
        }
    }

    #[test]
    fn a_sample_and_a_real_session_with_the_same_key_are_told_apart() {
        let now = Instant::now();
        let mut st = Store::default();
        ask(&mut st, "x", "pwd", 5, now);
        let mut samples = Store::default();
        ask(&mut samples, "x", "ls", 5, now);
        st.show_samples(samples);
        mark_read(&mut st);
        assert!(!st.sessions[0].sample && st.sessions[1].sample);
        let sample = RequestRef { session: SessionRef { key: "claude:x".into(), sample: true }, conn: 5 };
        assert!(st.decide(&sample, Decision::Allow, now).is_none());
        assert!(st.sessions[1].pending.is_none());
        assert_eq!(st.sessions[0].pending.as_ref().unwrap().conn, 5);
        assert_eq!(st.decide(&real("claude:x", 5), Decision::Allow, now).map(|r| r.0), Some(5));

        let mut st = Store::default();
        ask(&mut st, "x", "pwd", 5, now);
        let mut samples = Store::default();
        ask(&mut samples, "x", "ls", 5, now);
        st.show_samples(samples);
        assert!(st.remove(&sample.session).is_empty());
        assert_eq!(st.sessions.len(), 1);
        assert!(!st.sessions[0].sample);
        assert!(st.find(&sample.session).is_none());
        assert!(st.find(&real("claude:x", 5).session).is_some());
    }

    /// One read approval in session `s` on connection 1.
    fn one_waiting(now: Instant) -> Store {
        let mut st = Store::default();
        ask(&mut st, "s", "ls", 1, now);
        mark_read(&mut st);
        st
    }

    fn sec(ms: u64) -> Duration {
        Duration::from_millis(ms)
    }

    #[test]
    fn an_allow_needs_its_card_on_screen_for_a_second() {
        let t0 = Instant::now();
        let r = real("claude:s", 1);
        let allow = || Press::Click(real("claude:s", 1), Decision::Allow);
        for press in [allow(), Press::AllowKey] {
            let mut st = one_waiting(t0);
            let mut watch = OnScreen::default();
            // Nothing on screen.
            assert_eq!(st.press(&watch, press.clone(), true, t0 + sec(5000)), Outcome::Nothing);
            // On screen for under a second: refused, and the card flashes.
            watch.report(vec![(r.clone(), Ask::Approval)], t0);
            watch.report(vec![(r.clone(), Ask::Approval)], t0 + sec(500));
            assert_eq!(st.press(&watch, press.clone(), true, t0 + sec(999)), Outcome::Flash(r.clone()));
            // It left the screen and came back: the count starts again.
            watch.report(vec![], t0 + sec(1000));
            watch.report(vec![(r.clone(), Ask::Approval)], t0 + sec(1100));
            assert_eq!(st.press(&watch, press.clone(), true, t0 + sec(2000)), Outcome::Flash(r.clone()));
            assert!(st.sessions[0].pending.is_some());
            // One full second on screen: accepted.
            assert!(matches!(st.press(&watch, press.clone(), true, t0 + sec(2100)), Outcome::Send(1, _)));
        }
    }

    #[test]
    fn a_different_request_taking_the_place_starts_the_count_again() {
        let t0 = Instant::now();
        let mut st = one_waiting(t0);
        ask(&mut st, "s", "pwd", 2, t0);
        let mut watch = OnScreen::default();
        watch.report(vec![(real("claude:s", 1), Ask::Approval)], t0);
        // The first is settled elsewhere; the second takes its place on the same card.
        st.connection_closed(1, t0 + sec(800));
        mark_read(&mut st);
        watch.report(vec![(real("claude:s", 2), Ask::Approval)], t0 + sec(816));
        assert_eq!(st.press(&watch, Press::AllowKey, true, t0 + sec(1200)), Outcome::Flash(real("claude:s", 2)));
        assert_eq!(st.press(&watch, Press::Click(real("claude:s", 2), Decision::Allow), true, t0 + sec(1200)), Outcome::Flash(real("claude:s", 2)));
        assert!(matches!(st.press(&watch, Press::AllowKey, true, t0 + sec(1816)), Outcome::Send(2, _)));
    }

    #[test]
    fn a_second_allow_within_a_second_leaves_the_next_request_waiting() {
        let t0 = Instant::now();
        let mut st = one_waiting(t0);
        ask(&mut st, "s", "pwd", 2, t0);
        let mut watch = OnScreen::default();
        watch.report(vec![(real("claude:s", 1), Ask::Approval)], t0);
        assert!(matches!(st.press(&watch, Press::AllowKey, true, t0 + sec(1000)), Outcome::Send(1, _)));
        // The next frame shows the second request on the card.
        mark_read(&mut st);
        watch.report(vec![(real("claude:s", 2), Ask::Approval)], t0 + sec(1016));
        assert_eq!(st.press(&watch, Press::AllowKey, true, t0 + sec(1300)), Outcome::Flash(real("claude:s", 2)));
        assert_eq!(st.press(&watch, Press::Click(real("claude:s", 2), Decision::AllowAlways), true, t0 + sec(1300)), Outcome::Flash(real("claude:s", 2)));
        assert_eq!(st.sessions[0].pending.as_ref().unwrap().conn, 2);
        assert_eq!(st.sessions[0].phase, Phase::NeedsApproval);
    }

    /// Sessions `a` (above) and `b`, each with a read request, both on screen since `t0`.
    fn two_steady(t0: Instant) -> (Store, OnScreen) {
        let mut st = Store::default();
        ask(&mut st, "a", "ls", 1, t0);
        ask(&mut st, "b", "pwd", 2, t0);
        mark_read(&mut st);
        let mut watch = OnScreen::default();
        watch.report(vec![(real("claude:a", 1), Ask::Approval), (real("claude:b", 2), Ask::Approval)], t0);
        (st, watch)
    }

    #[test]
    fn a_card_that_slides_up_after_another_leaves_waits_a_second_again() {
        let t0 = Instant::now();
        let (a, b) = (real("claude:a", 1), real("claude:b", 2));
        let allow_b = || Press::Click(real("claude:b", 2), Decision::Allow);

        // A double click: the second click lands on b before the next frame is drawn.
        let (mut st, watch) = two_steady(t0);
        assert!(matches!(st.press(&watch, Press::Click(a.clone(), Decision::Allow), true, t0 + sec(2000)), Outcome::Send(1, _)));
        assert_eq!(st.press(&watch, allow_b(), true, t0 + sec(2050)), Outcome::Flash(b.clone()));
        assert!(matches!(st.press(&watch, allow_b(), true, t0 + sec(3000)), Outcome::Send(2, _)));

        // The Allow shortcut pressed twice: b becomes the shortcut target and must wait.
        let (mut st, mut watch) = two_steady(t0);
        assert!(matches!(st.press(&watch, Press::AllowKey, true, t0 + sec(2000)), Outcome::Send(1, _)));
        watch.report(vec![(b.clone(), Ask::Approval)], t0 + sec(2016));
        assert_eq!(st.press(&watch, Press::AllowKey, true, t0 + sec(2100)), Outcome::Flash(b.clone()));
        assert!(st.sessions.iter().any(|s| s.pending.as_ref().map(|p| p.conn) == Some(2)));
        assert!(matches!(st.press(&watch, Press::AllowKey, true, t0 + sec(3016)), Outcome::Send(2, _)));

        // a leaves because its connection closed, the person removed it, its session ended,
        // or the agent went on without it: b's count starts again each time.
        type Leave = fn(&mut Store, Instant);
        let leaves: [Leave; 4] = [
            |st, now| st.connection_closed(1, now),
            |st, now| drop(st.remove_at(&SessionRef { key: "claude:a".into(), sample: false }, now)),
            |st, now| {
                let env = Envelope { v: 1, source: "claude".into(), event: "SessionEnd".into(), payload: json!({"session_id":"a"}), ctx: BridgeContext::default(), wait: false };
                st.apply(&env, 0, &Settings::default(), now);
            },
            |st, now| {
                let env = Envelope { v: 1, source: "claude".into(), event: "UserPromptSubmit".into(), payload: json!({"session_id":"a","prompt":"go"}), ctx: BridgeContext::default(), wait: false };
                st.apply(&env, 0, &Settings::default(), now);
            },
        ];
        for (i, leave) in leaves.into_iter().enumerate() {
            let (mut st, watch) = two_steady(t0);
            leave(&mut st, t0 + sec(2000));
            assert!(st.find(&a.session).and_then(|s| s.pending.as_ref()).is_none(), "{i}");
            assert_eq!(st.press(&watch, allow_b(), true, t0 + sec(2010)), Outcome::Flash(b.clone()), "{i}");
            assert!(matches!(st.press(&watch, allow_b(), true, t0 + sec(3000)), Outcome::Send(2, _)), "{i}");
        }
    }

    #[test]
    fn a_request_leaving_off_screen_or_below_does_not_hold_back_a_steady_card() {
        let t0 = Instant::now();
        let (a, b) = (real("claude:a", 1), real("claude:b", 2));
        // A session that is not on screen loses its request.
        let (mut st, watch) = two_steady(t0);
        ask(&mut st, "c", "cat", 3, t0);
        st.connection_closed(3, t0 + sec(2000));
        assert!(matches!(st.press(&watch, Press::Click(b.clone(), Decision::Allow), true, t0 + sec(2010)), Outcome::Send(2, _)));
        // A card below the target leaves: the target did not move.
        let (mut st, watch) = two_steady(t0);
        st.connection_closed(2, t0 + sec(2000));
        assert!(matches!(st.press(&watch, Press::Click(a.clone(), Decision::Allow), true, t0 + sec(2010)), Outcome::Send(1, _)));
        let (mut st, watch) = two_steady(t0);
        st.connection_closed(2, t0 + sec(2000));
        assert!(matches!(st.press(&watch, Press::AllowKey, true, t0 + sec(2010)), Outcome::Send(1, _)));
    }

    #[test]
    fn a_new_shortcut_target_after_the_old_one_left_waits_a_second() {
        let t0 = Instant::now();
        let (a, b) = (real("claude:a", 1), real("claude:b", 2));
        let (mut st, mut watch) = two_steady(t0);
        st.connection_closed(1, t0 + sec(2000));
        // Not fed since: nothing is approved.
        assert!(!matches!(st.press(&watch, Press::AllowKey, true, t0 + sec(2010)), Outcome::Send(..)));
        // Fed with b now the target, even at an unchanged place: still held.
        watch.report_placed(vec![(a.clone(), Ask::Approval, [0.0, 0.0]), (b.clone(), Ask::Approval, [0.0, 100.0])], t0);
        watch.report_placed(vec![(b.clone(), Ask::Approval, [0.0, 100.0])], t0 + sec(2016));
        assert_eq!(st.press(&watch, Press::AllowKey, true, t0 + sec(2100)), Outcome::Flash(b.clone()));
        assert!(matches!(st.press(&watch, Press::AllowKey, true, t0 + sec(3100)), Outcome::Send(2, _)));
    }

    #[test]
    fn a_card_that_moves_on_screen_starts_its_count_again() {
        let t0 = Instant::now();
        let (a, b) = (real("claude:a", 1), real("claude:b", 2));
        let allow_b = || Press::Click(real("claude:b", 2), Decision::Allow);
        let (mut st, mut watch) = two_steady(t0);
        // a is scrolled out of view, still waiting; b moves up into its place.
        watch.report(vec![(b.clone(), Ask::Approval)], t0 + sec(1500));
        assert_eq!(st.press(&watch, allow_b(), true, t0 + sec(1600)), Outcome::Flash(b.clone()));
        assert!(matches!(st.press(&watch, allow_b(), true, t0 + sec(2500)), Outcome::Send(2, _)));

        // Placed by the drawing code: a card that stays put keeps its count, one that moves does not.
        let (mut st, _) = two_steady(t0);
        let mut watch = OnScreen::default();
        watch.report_placed(vec![(a.clone(), Ask::Approval, [0.0, 10.0]), (b.clone(), Ask::Approval, [0.0, 200.0])], t0);
        watch.report_placed(vec![(a.clone(), Ask::Approval, [0.0, 10.0]), (b.clone(), Ask::Approval, [0.0, 230.0])], t0 + sec(1500));
        assert!(watch.steady(&a, t0 + sec(1500)));
        assert!(!watch.steady(&b, t0 + sec(2000)));
        assert_eq!(st.press(&watch, allow_b(), true, t0 + sec(2000)), Outcome::Flash(b.clone()));
        assert!(matches!(st.press(&watch, allow_b(), true, t0 + sec(2500)), Outcome::Send(2, _)));
    }

    #[test]
    fn a_deny_button_is_never_held_back_but_the_deny_shortcut_is() {
        let t0 = Instant::now();
        let r = real("claude:s", 1);
        let mut st = one_waiting(t0);
        let watch = OnScreen::default();
        assert!(matches!(st.press(&watch, Press::Click(r.clone(), Decision::Deny(String::new())), true, t0), Outcome::Send(1, _)));

        let mut st = one_waiting(t0);
        let mut watch = OnScreen::default();
        watch.report(vec![(r.clone(), Ask::Approval)], t0);
        assert_eq!(st.press(&watch, Press::DenyKey, true, t0 + sec(400)), Outcome::Flash(r.clone()));
        assert!(st.sessions[0].pending.is_some());
        match st.press(&watch, Press::DenyKey, true, t0 + sec(1000)) {
            Outcome::Send(1, reply) => assert!(reply.stdout.contains("deny")),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn the_allow_shortcut_is_refused_for_an_unread_or_too_large_target_and_never_remembers() {
        let t0 = Instant::now();
        let r = real("claude:s", 1);
        let mut watch = OnScreen::default();
        watch.report(vec![(r.clone(), Ask::Approval)], t0);
        let later = t0 + sec(1000);

        let mut st = Store::default();
        request(&mut st, "s", "Bash", json!({"command":"ls"}), 1, t0);
        assert_eq!(st.press(&watch, Press::AllowKey, true, later), Outcome::Flash(r.clone()));
        assert!(st.sessions[0].pending.is_some());
        mark_read(&mut st);
        // The request offered rules; the shortcut still sends a plain allow.
        match st.press(&watch, Press::AllowKey, true, later) {
            Outcome::Send(1, reply) => assert!(reply.stdout.contains("allow") && !reply.stdout.contains("updatedPermissions"), "{}", reply.stdout),
            other => panic!("{other:?}"),
        }

        let mut st = Store::default();
        request(&mut st, "s", "Bash", json!({"command":"a".repeat(ACTION_LIMIT + 10)}), 1, t0);
        mark_read(&mut st);
        assert_eq!(st.press(&watch, Press::AllowKey, true, later), Outcome::Flash(r.clone()));
        assert!(st.sessions[0].pending.is_some());
    }

    #[test]
    fn an_ignored_shortcut_opens_a_closed_panel() {
        let t0 = Instant::now();
        let mut st = one_waiting(t0);
        let watch = OnScreen::default();
        assert_eq!(st.press(&watch, Press::AllowKey, false, t0), Outcome::OpenPanel);
        assert_eq!(st.press(&watch, Press::DenyKey, false, t0), Outcome::OpenPanel);
        // Open, but the card is not on screen: nothing to flash.
        assert_eq!(st.press(&watch, Press::AllowKey, true, t0), Outcome::Nothing);
        assert!(st.sessions[0].pending.is_some());
    }

    #[test]
    fn the_shortcut_target_is_the_topmost_approval_or_plan_on_screen() {
        let t0 = Instant::now();
        let mut watch = OnScreen::default();
        assert!(watch.shortcut_target().is_none());
        let (q, a, p) = (real("claude:q", 1), real("claude:a", 2), real("claude:p", 3));
        watch.report(vec![(q.clone(), Ask::Question), (a.clone(), Ask::Approval), (p.clone(), Ask::Plan)], t0);
        assert_eq!(watch.shortcut_target(), Some(&a));
        watch.report(vec![(q.clone(), Ask::Question), (p.clone(), Ask::Plan)], t0);
        assert_eq!(watch.shortcut_target(), Some(&p));
        assert!(watch.on_screen(&q) && !watch.on_screen(&a));
    }

    #[test]
    fn approving_a_plan_waits_a_second_but_asking_for_changes_does_not() {
        let t0 = Instant::now();
        let r = real("claude:s", 1);
        let mut st = Store::default();
        request(&mut st, "s", "ExitPlanMode", json!({"plan":"do it"}), 1, t0);
        let mut watch = OnScreen::default();
        watch.report(vec![(r.clone(), Ask::Plan)], t0);
        assert_eq!(st.press(&watch, Press::Click(r.clone(), Decision::Allow), true, t0 + sec(10)), Outcome::Flash(r.clone()));
        assert!(matches!(st.press(&watch, Press::Click(r.clone(), Decision::Deny("change it".into())), true, t0 + sec(10)), Outcome::Send(1, _)));
    }

    #[test]
    fn waiting_sessions_are_listed_by_when_their_request_arrived() {
        let t0 = Instant::now();
        let mut st = Store::default();
        let s = Settings::default();
        let prompt = |id: &str| Envelope {
            v: 1,
            source: "claude".into(),
            event: "UserPromptSubmit".into(),
            payload: json!({"session_id":id,"prompt":"go"}),
            ctx: BridgeContext::default(),
            wait: false,
        };
        st.apply(&prompt("busy"), 0, &s, t0 + sec(900));
        ask(&mut st, "first", "ls", 1, t0 + sec(100));
        ask(&mut st, "second", "ls", 2, t0 + sec(200));
        let keys = |st: &Store| st.ordered().into_iter().map(|i| st.sessions[i].key.clone()).collect::<Vec<_>>();
        assert_eq!(keys(&st), ["claude:first", "claude:second", "claude:busy"]);
        // Later activity in the second session does not move it above the first.
        st.apply(&prompt("busy"), 0, &s, t0 + sec(950));
        ask(&mut st, "second", "pwd", 3, t0 + sec(300));
        assert_eq!(keys(&st), ["claude:first", "claude:second", "claude:busy"]);

        // A queued request keeps its own arrival time when it moves onto the card.
        let mut st = Store::default();
        ask(&mut st, "a", "ls", 1, t0);
        ask(&mut st, "a", "pwd", 2, t0 + sec(100));
        ask(&mut st, "b", "ls", 3, t0 + sec(200));
        mark_read(&mut st);
        st.decide(&real("claude:a", 1), Decision::Allow, t0 + sec(5000)).unwrap();
        let a = st.find(&real("claude:a", 2).session).unwrap();
        assert_eq!(a.pending.as_ref().unwrap().arrived, t0 + sec(100));
        assert_eq!(keys(&st), ["claude:a", "claude:b"]);
        st.connection_closed(2, t0 + sec(6000));
        ask(&mut st, "a", "cat", 4, t0 + sec(7000));
        assert_eq!(keys(&st), ["claude:b", "claude:a"]);
    }
}

#[cfg(test)]
mod remember_tests {
    use super::*;
    use serde_json::json;

    fn real(key: &str, conn: u64) -> RequestRef {
        RequestRef { session: SessionRef { key: key.into(), sample: false }, conn }
    }

    fn sec(ms: u64) -> Duration {
        Duration::from_millis(ms)
    }

    fn narrow() -> Value {
        json!({"type":"addRules","rules":[{"toolName":"Bash","ruleContent":"git status:*"}],"behavior":"allow","destination":"localSettings"})
    }
    fn broad() -> Value {
        json!({"destination":"userSettings","behavior":"allow","rules":[{"ruleContent":"sudo:*","toolName":"Bash"}],"type":"addRules"})
    }
    fn unknown() -> Value {
        json!({"type":"somethingNew","destination":"session"})
    }

    fn add_rules(tool: &str, content: Option<&str>) -> Value {
        let mut rule = json!({"toolName": tool});
        if let Some(c) = content {
            rule["ruleContent"] = json!(c);
        }
        json!({"type":"addRules","rules":[rule],"behavior":"allow","destination":"session"})
    }

    fn request(st: &mut Store, source: &str, event: &str, suggestions: Vec<Value>, conn: u64, now: Instant) {
        let payload = json!({"session_id":"s","tool_name":"Bash","tool_input":{"command":"npm test"},"permission_suggestions":suggestions});
        let env = Envelope { v: 1, source: source.into(), event: event.into(), payload, ctx: BridgeContext::default(), wait: true };
        st.apply(&env, conn, &Settings::default(), now);
    }

    /// A store holding one claude request with the three kinds of suggestion, read and steady on screen.
    fn ready(suggestions: Vec<Value>, t0: Instant) -> (Store, OnScreen) {
        let mut st = Store::default();
        request(&mut st, "claude", "PermissionRequest", suggestions, 1, t0);
        st.sessions[0].pending.as_mut().unwrap().read = true;
        let mut watch = OnScreen::default();
        watch.report(vec![(real("claude:s", 1), Ask::Approval)], t0);
        (st, watch)
    }

    fn remember(st: &mut Store, watch: &OnScreen, t: Instant) -> Outcome {
        st.press(watch, Press::Click(real("claude:s", 1), Decision::AllowAlways), true, t)
    }

    fn sent(o: Outcome) -> Value {
        match o {
            Outcome::Send(1, reply) => serde_json::from_str(&reply.stdout).unwrap(),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn classification_of_rules() {
        use SuggestionKind::*;
        assert_eq!(classify_suggestion(&add_rules("Bash", Some("npm test"))), Narrow);
        assert_eq!(classify_suggestion(&add_rules("Bash", None)), Broad);
        for content in ["/**", "*:*", "~/**", "*", ".", ""] {
            assert_eq!(classify_suggestion(&add_rules("Read", Some(content))), Broad, "{content}");
        }
        for content in ["sudo:*", "python3 -c:*", "bash -c foo", "env FOO=1 ls", "osascript:*", "xargs rm"] {
            assert_eq!(classify_suggestion(&add_rules("Bash", Some(content))), Broad, "{content}");
        }
        // The first-word list is for Bash only.
        assert_eq!(classify_suggestion(&add_rules("Read", Some("sudo.txt"))), Narrow);
        assert_eq!(classify_suggestion(&add_rules("Bash", Some("sudoku"))), Narrow);
        assert_eq!(classify_suggestion(&add_rules("Bash", Some("npm run build"))), Narrow);
    }

    #[test]
    fn classification_of_entries() {
        use SuggestionKind::*;
        assert_eq!(classify_suggestion(&json!({"type":"setMode","mode":"acceptEdits","destination":"session"})), Broad);
        assert_eq!(classify_suggestion(&json!({"type":"addDirectories","directories":["/a"],"destination":"localSettings"})), Broad);
        assert_eq!(classify_suggestion(&json!({"type":"setMode","mode":"acceptEdits"})), NotSendable);
        assert_eq!(classify_suggestion(&json!({"type":"setMode","mode":"x","destination":"cloud"})), NotSendable);
        let mut e = narrow();
        e["type"] = json!("replaceRules");
        assert_eq!(classify_suggestion(&e), NotSendable);
        let mut e = narrow();
        e["behavior"] = json!("deny");
        assert_eq!(classify_suggestion(&e), NotSendable);
        let mut e = narrow();
        e["destination"] = json!("elsewhere");
        assert_eq!(classify_suggestion(&e), NotSendable);
        e.as_object_mut().unwrap().remove("destination");
        assert_eq!(classify_suggestion(&e), NotSendable);
        assert_eq!(classify_suggestion(&unknown()), NotSendable);
        assert_eq!(classify_suggestion(&json!("text")), NotSendable);
        // A rule that names no tool, or no rules at all, is not sendable.
        let mut e = narrow();
        e["rules"] = json!([{"ruleContent":"x"}]);
        assert_eq!(classify_suggestion(&e), NotSendable);
        e["rules"] = json!([]);
        assert_eq!(classify_suggestion(&e), NotSendable);
        // One broad rule among narrow ones makes the entry broad.
        let mut e = narrow();
        e["rules"] = json!([{"toolName":"Bash","ruleContent":"npm test:*"},{"toolName":"Bash","ruleContent":"sudo:*"}]);
        assert_eq!(classify_suggestion(&e), Broad);
    }

    #[test]
    fn destinations_are_said_in_plain_words() {
        assert_eq!(save_words("session"), Some("until this session ends"));
        assert_eq!(save_words("localSettings"), Some("this project, on this Mac only"));
        assert_eq!(save_words("projectSettings"), Some("this project, for everyone who uses it"));
        assert_eq!(save_words("userSettings"), Some("all your projects"));
        assert_eq!(save_words("other"), None);
    }

    #[test]
    fn initial_ticks_follow_the_kind() {
        let (st, _) = ready(vec![narrow(), broad(), unknown()], Instant::now());
        let p = st.sessions[0].pending.as_ref().unwrap();
        assert_eq!(p.suggestions.len(), 3);
        assert_eq!(p.suggestions.iter().map(|s| s.ticked).collect::<Vec<_>>(), vec![true, false, false]);
        assert_eq!(p.suggestions[2].kind, SuggestionKind::NotSendable);
        assert!(p.can_always);
    }

    #[test]
    fn remembering_sends_only_the_ticked_entries_unchanged_and_in_order() {
        let t0 = Instant::now();
        let (mut st, watch) = ready(vec![narrow(), broad(), unknown()], t0);
        let reply = sent(remember(&mut st, &watch, t0 + sec(1000)));
        let d = &reply["hookSpecificOutput"]["decision"];
        assert_eq!(d["behavior"], "allow");
        assert_eq!(d["updatedPermissions"], json!([narrow()]));
        assert_eq!(serde_json::to_string(&d["updatedPermissions"][0]).unwrap(), serde_json::to_string(&narrow()).unwrap());

        // Ticking the broad one as well sends both, in the agent's order; an unknown one can never be ticked.
        let (mut st, watch) = ready(vec![narrow(), broad(), unknown()], t0);
        let p = st.sessions[0].pending.as_mut().unwrap();
        p.suggestions[1].ticked = true;
        p.suggestions[2].ticked = true;
        let reply = sent(remember(&mut st, &watch, t0 + sec(1000)));
        assert_eq!(serde_json::to_string(&reply["hookSpecificOutput"]["decision"]["updatedPermissions"]).unwrap(), serde_json::to_string(&json!([narrow(), broad()])).unwrap());
    }

    #[test]
    fn remembering_with_nothing_ticked_is_refused_and_the_request_waits() {
        let t0 = Instant::now();
        let (mut st, watch) = ready(vec![narrow(), broad(), unknown()], t0);
        st.sessions[0].pending.as_mut().unwrap().suggestions[0].ticked = false;
        assert_eq!(remember(&mut st, &watch, t0 + sec(1000)), Outcome::Flash(real("claude:s", 1)));
        assert_eq!(st.sessions[0].pending.as_ref().unwrap().conn, 1);
    }

    #[test]
    fn allow_once_and_the_shortcut_send_no_rules_even_with_rows_ticked() {
        let t0 = Instant::now();
        let (mut st, watch) = ready(vec![narrow(), broad()], t0);
        let reply = sent(st.press(&watch, Press::AllowKey, true, t0 + sec(1000)));
        assert!(reply["hookSpecificOutput"]["decision"].get("updatedPermissions").is_none());
        let (mut st, watch) = ready(vec![narrow(), broad()], t0);
        let reply = sent(st.press(&watch, Press::Click(real("claude:s", 1), Decision::Allow), true, t0 + sec(1000)));
        assert!(reply["hookSpecificOutput"]["decision"].get("updatedPermissions").is_none());
    }

    #[test]
    fn it_is_offered_only_when_something_can_be_sent() {
        let t0 = Instant::now();
        let offered = |source: &str, event: &str, list: Vec<Value>| {
            let mut st = Store::default();
            request(&mut st, source, event, list, 1, t0);
            st.sessions[0].pending.as_ref().unwrap().can_always
        };
        assert!(offered("claude", "PermissionRequest", vec![narrow()]));
        assert!(offered("claude", "PermissionRequest", vec![unknown(), broad()]));
        assert!(offered("codex", "PermissionRequest", vec![narrow()]));
        assert!(!offered("cursor", "PermissionRequest", vec![narrow()]));
        assert!(!offered("claude", "PermissionRequest", vec![unknown()]));
        assert!(!offered("claude", "PermissionRequest", vec![]));
        // Only a PermissionRequest reply can carry rules.
        assert!(read_suggestions("claude", "PreToolUse", &json!({"permission_suggestions":[narrow()]})).is_empty());
    }

    #[test]
    fn remembering_is_held_to_the_same_guards_as_allow_once() {
        let t0 = Instant::now();
        let later = t0 + sec(1000);
        // Unread.
        let (mut st, watch) = ready(vec![narrow()], t0);
        st.sessions[0].pending.as_mut().unwrap().read = false;
        assert_eq!(remember(&mut st, &watch, later), Outcome::Flash(real("claude:s", 1)));
        // Under a second on screen.
        let (mut st, watch) = ready(vec![narrow()], t0);
        assert_eq!(remember(&mut st, &watch, t0 + sec(400)), Outcome::Flash(real("claude:s", 1)));
        // A stale connection number.
        let (mut st, watch) = ready(vec![narrow()], t0);
        let stale = st.press(&watch, Press::Click(real("claude:s", 9), Decision::AllowAlways), true, later);
        assert_eq!(stale, Outcome::Nothing);
        // Too large.
        let mut st = Store::default();
        let payload = json!({"session_id":"s","tool_name":"Bash","tool_input":{"command":"a".repeat(ACTION_LIMIT + 5)},"permission_suggestions":[narrow()]});
        let env = Envelope { v: 1, source: "claude".into(), event: "PermissionRequest".into(), payload, ctx: BridgeContext::default(), wait: true };
        st.apply(&env, 1, &Settings::default(), t0);
        st.sessions[0].pending.as_mut().unwrap().read = true;
        let mut watch = OnScreen::default();
        watch.report(vec![(real("claude:s", 1), Ask::Approval)], t0);
        assert_eq!(remember(&mut st, &watch, later), Outcome::Flash(real("claude:s", 1)));
        assert!(st.sessions[0].pending.is_some());
    }

    #[test]
    fn a_remember_passed_in_directly_is_held_like_allow() {
        let t0 = Instant::now();
        let later = t0 + sec(1000);
        let r = real("claude:s", 1);
        let rem = || Press::Click(real("claude:s", 1), Decision::Remember(vec![narrow()]));
        // Under a second on screen.
        let (mut st, watch) = ready(vec![narrow()], t0);
        assert_eq!(st.press(&watch, rem(), true, t0 + sec(400)), Outcome::Flash(r.clone()));
        assert!(st.sessions[0].pending.is_some());
        // Not on screen at all.
        let (mut st, _) = ready(vec![narrow()], t0);
        assert_eq!(st.press(&OnScreen::default(), rem(), true, later), Outcome::Nothing);
        // Unread.
        let (mut st, watch) = ready(vec![narrow()], t0);
        st.sessions[0].pending.as_mut().unwrap().read = false;
        assert_eq!(st.press(&watch, rem(), true, later), Outcome::Flash(r.clone()));
        assert!(st.decide(&r, Decision::Remember(vec![narrow()]), later).is_none());
        // Too large.
        let (mut st, watch) = ready(vec![narrow()], t0);
        st.sessions[0].pending.as_mut().unwrap().too_large = true;
        assert_eq!(st.press(&watch, rem(), true, later), Outcome::Flash(r.clone()));
        assert!(st.sessions[0].pending.is_some());
        // Read, steady and in size: it goes.
        let (mut st, watch) = ready(vec![narrow()], t0);
        assert!(matches!(st.press(&watch, rem(), true, later), Outcome::Send(1, _)));
    }

    #[test]
    fn suggestion_rows_show_hidden_characters_but_send_the_original() {
        let sneaky = json!({"type":"addRules","rules":[{"toolName":"Re\u{200B}ad","ruleContent":"/w/a\u{202E}txt\nb"}],"behavior":"allow","destination":"session"});
        let words = suggestion_words(&sneaky);
        assert!(words.contains("Re<U+200B>ad") && words.contains("/w/a<U+202E>txt<U+000A>b"), "{words}");
        assert!(!words.contains(['\n', '\u{202E}', '\u{200B}']), "{words}");
        let mode = suggestion_words(&json!({"type":"setMode","mode":"plan\u{0007}","destination":"session"}));
        assert!(mode.contains("plan<U+0007>"), "{mode}");
        let dirs = suggestion_words(&json!({"type":"addDirectories","directories":["/a\nb","/c\u{2066}"],"destination":"session"}));
        assert!(dirs.contains("/a<U+000A>b") && dirs.contains("/c<U+2066>"), "{dirs}");
        let other = suggestion_words(&json!({"type":"x\u{FEFF}y"}));
        assert!(other.contains("x<U+FEFF>y"), "{other}");
        // Plain text is left as it is.
        assert_eq!(suggestion_words(&add_rules("Bash", Some("npm test:*"))), "Allow Bash “npm test:*”");

        // What is sent back is the agent's entry, unchanged.
        let t0 = Instant::now();
        let (mut st, watch) = ready(vec![sneaky.clone()], t0);
        // A tool name with a hidden character in it is no tool this code knows, so its row starts
        // unticked; the person ticks it to send it.
        assert!(!st.sessions[0].pending.as_ref().unwrap().suggestions[0].ticked);
        st.sessions[0].pending.as_mut().unwrap().suggestions[0].ticked = true;
        let reply = sent(remember(&mut st, &watch, t0 + sec(1000)));
        let back = &reply["hookSpecificOutput"]["decision"]["updatedPermissions"];
        assert_eq!(serde_json::to_string(back).unwrap(), serde_json::to_string(&json!([sneaky])).unwrap());
    }

    #[test]
    fn ticks_do_not_pass_to_the_next_request() {
        let t0 = Instant::now();
        let (mut st, watch) = ready(vec![narrow(), broad()], t0);
        st.sessions[0].pending.as_mut().unwrap().suggestions[1].ticked = true;
        request(&mut st, "claude", "PermissionRequest", vec![narrow(), broad()], 2, t0);
        sent(st.press(&watch, Press::AllowKey, true, t0 + sec(1000)));
        let p = st.sessions[0].pending.as_ref().unwrap();
        assert_eq!(p.conn, 2);
        assert_eq!(p.suggestions.iter().map(|s| s.ticked).collect::<Vec<_>>(), vec![true, false]);
        assert!(!p.remember_open);
    }

    #[test]
    fn a_bare_runner_with_a_wildcard_is_broad_and_a_named_part_of_it_is_not() {
        let rule = |content: &str| json!({"toolName":"Bash","ruleContent":content});
        for broad in ["npm:*", "npm *", "npm", "npx:*", "  yarn:*", "make:*", "cargo *", "docker:*", "sudo:*", "bash -c:*"] {
            assert!(rule_is_broad(&rule(broad), "Bash"), "{broad}");
        }
        for narrow in ["npm test", "npm test -- checkout", "npm run lint", "cargo test", "make build", "npmx", "git status"] {
            assert!(!rule_is_broad(&rule(narrow), "Bash"), "{narrow}");
        }
        // Only Bash rules name a command.
        assert!(!rule_is_broad(&json!({"toolName":"Read","ruleContent":"sudo.md"}), "Read"));
    }

    #[test]
    fn a_command_that_can_run_another_is_broad_however_it_is_written() {
        let rule = |content: &str| json!({"toolName":"Bash","ruleContent":content});
        let broad = [
            // The folder in front of a name and its capitals do not change what it runs.
            "/bin/bash -c:*", "/usr/bin/env node:*", "SUDO:*", "Python3:*", "python3.12:*", "/opt/homebrew/bin/npm:*",
            // Commands that run whatever they are handed.
            "find:*", "find . -name x:*", "awk:*", "nohup:*", "time:*", "nice:*", "timeout 5:*", "command:*", "watch:*", "ssh:*", "git:*", "git -c core.pager=x log:*",
            // Parts of a runner that run a program of the caller's choosing.
            "npm exec:*", "npm run:*", "npm x:*", "pnpm dlx:*", "pnpm dlx cowsay:*", "yarn dlx:*", "npx cowsay:*", "bunx cowsay:*", "uvx ruff:*", "docker run:*", "docker run alpine:*", "docker exec:*", "go run:*", "uv run:*", "deno run:*",
            // A setting in front of the command, and more than one command.
            "FOO=1 make build", "npm test; rm -rf x", "npm test && curl x", "ls | sh", "echo `id`", "echo $(id)",
        ];
        for b in broad {
            assert!(rule_is_broad(&rule(b), "Bash"), "{b}");
        }
        for narrow in ["git status", "git diff", "npm test", "npm run lint", "cargo test", "cargo run", "ls:*", "finder", "docker ps", "./scripts/check.sh"] {
            assert!(!rule_is_broad(&rule(narrow), "Bash"), "{narrow}");
        }
    }

    #[test]
    fn a_command_whose_name_cannot_be_read_plainly_is_broad() {
        let rule = |content: &str| json!({"toolName":"Bash","ruleContent":content});
        let broad = [
            // A wildcard anywhere but the end can stand for any command or any part of one.
            "*e*", "b*sh -c:*", "sh*", "*sh -c:*", "python*", "node*", "git * status", "git s*", "npm e*", "docker r*", "ls ?", "ls [ab]",
            // Quotes, backslashes and variables hide the name from a plain reading.
            "\"bash\" -c:*", "'sudo' rm:*", "\\bash -c:*", "ba\\sh -c:*", "b\"\"ash -c:*", "$SHELL -c:*", "${SHELL} -c:*",
            // Redirection, negation, subshells and braces.
            "bash<<<x", "bash</tmp/x:*", "sudo>/dev/null rm:*", "</dev/null bash -c:*", ">/tmp/x sudo:*", "! sudo rm:*", "(sudo rm -rf x)", "{bash,-c,x}", "cat <(id)",
            // More commands that run or fetch whatever they are handed, or reach widely.
            "source x.sh", ". ./x", "xcrun swift:*", "arch -x86_64 bash:*", "tmux new:*", "launchctl load:*", "swift run:*", "java -jar:*", "vim:*", "rm -rf:*", "curl:*", "wget:*", "chmod:*",
            // Parts of a runner that are not on the short list of everyday ones.
            "deno eval:*", "yarn node:*", "pnpm node:*", "npm init:*", "npm create:*", "npm install:*", "uv tool:*", "pip install:*", "cargo install:*", "brew install:*", "go tool:*", "go generate:*",
            "docker compose:*", "kubectl run:*", "gh api:*", "gh extension:*", "git config:*", "git submodule:*", "git bisect:*", "git rebase:*", "git grep:*", "git difftool:*", "git clone:*",
            // make and just take settings that run anything, so a wildcard after a target is broad.
            "make build:*", "just deploy *",
        ];
        for b in broad {
            assert!(rule_is_broad(&rule(b), "Bash"), "{b}");
        }
        for narrow in ["npm test", "git status:*", "git status *", "git log --oneline", "git commit:*", "make build", "just test", "go test ./...", "cargo clippy", "docker logs:*", "gh pr view:*", "kubectl get pods"] {
            assert!(!rule_is_broad(&rule(narrow), "Bash"), "{narrow}");
        }
    }

    #[test]
    fn a_wildcard_is_narrow_only_where_no_option_could_run_or_write_something() {
        let rule = |content: &str| json!({"toolName":"Bash","ruleContent":content});
        let broad = [
            // An option after these runs a program or writes a file.
            "npm test:*", "npm test *", "npm run lint:*", "cargo test:*", "cargo run:*", "go test:*", "go build:*", "go vet:*", "git fetch:*", "git pull:*", "git push:*", "git diff:*", "git log:*",
            "git show:*", "git log --oneline:*", "deno test:*",
            // A part that is everyday under one runner and wide under another.
            "npm add:*", "npm add", "yarn add left-pad", "pnpm add:*", "bun add:*", "uv add:*", "docker push:*", "docker build:*", "docker build .", "brew test:*", "gh repo:*", "gh release:*",
            "gh pr:*", "gh pr merge:*", "gh pr checkout 5", "gh repo delete x",
            // A flag standing where the script's name should be.
            "npm run --prefix:*", "npm run --prefix /x build", "yarn run --cwd /x build", "pnpm run -C /x build", "npm run -s",
            // A command nobody listed, with a wildcard: what it takes cannot be known.
            "pytest:*", "finder:*", "./scripts/check.sh:*", "/tmp/x/ls:*", "tee:*", "cp:*", "sed -i:*",
            // An option names a settings file that runs a program, writes a log anywhere, or the
            // command reads any file there is.
            "kubectl get:*", "kubectl describe:*", "kubectl logs:*", "git stash:*", "pip list:*", "pip3 show:*", "uv version:*", "brew info:*", "cat:*", "head:*", "tail:*", "grep:*", "grep -n x:*",
            "file:*",
            // More commands that run another, and words that are no command at all.
            "gxargs:*", "gtimeout 5 x", "poetry run x", "bundle exec x", "nix-shell", "sqlite3 x.db", "nodejs x.js", "zsh-5.9 -c x", "-", "--", "..",
        ];
        for b in broad {
            assert!(rule_is_broad(&rule(b), "Bash"), "{b}");
        }
        let narrow = [
            "git status:*", "git add:*", "git commit:*", "git checkout:*", "git branch:*", "git fetch", "git push origin main", "git diff HEAD~1", "docker ps:*", "docker logs:*",
            "kubectl get pods", "kubectl describe pod x", "gh pr view:*", "gh pr list", "gh issue view 4", "pip list", "brew info x", "git stash", "npm test", "npm run lint", "cargo test",
            "go test ./...", "ls:*", "wc -l:*", "cat README.md", "grep -n x src/a.ts", "pytest", "pytest tests/unit", "./scripts/check.sh",
        ];
        for n in narrow {
            assert!(!rule_is_broad(&rule(n), "Bash"), "{n}");
        }
        // A file rule with nothing but a kind of file reaches every folder, hidden ones too; one
        // with space around it may be read as another path.
        let path = |content: &str| rule_is_broad(&json!({"toolName":"Edit","ruleContent":content}), "Edit");
        for b in ["*.json", "*.yml", " ~/x.plist", " //etc/x.conf", "src/a.ts "] {
            assert!(path(b), "{b}");
        }
        assert!(!path("docs/*.md") && !path("src/a.ts"));
    }

    #[test]
    fn an_answer_to_questions_is_only_taken_for_a_question() {
        let now = Instant::now();
        let request = |st: &mut Store, session: &str, tool: &str, input: Value, conn: u64, now: Instant| {
            let payload = json!({"session_id":session,"tool_name":tool,"tool_input":input});
            let env = Envelope { v: 1, source: "claude".into(), event: "PermissionRequest".into(), payload, ctx: BridgeContext::default(), wait: true };
            st.apply(&env, conn, &Settings::default(), now);
        };
        let real = |key: &str, conn: u64| RequestRef { session: SessionRef { key: key.into(), sample: false }, conn };
        for (tool, input) in [("Bash", json!({"command":"ls"})), ("ExitPlanMode", json!({"plan":"do it"}))] {
            for answers in [vec![], vec![("Which?".to_string(), "A".to_string())]] {
                let mut st = Store::default();
                request(&mut st, "s", tool, input.clone(), 1, now);
                st.sessions[0].pending.as_mut().unwrap().read = true;
                let later = now + Duration::from_secs(1000);
                assert!(matches!(st.settle(&real("claude:s", 1), Decision::Answer(answers), later), Settled::Refused), "{tool}");
                assert!(st.sessions[0].pending.is_some(), "{tool} is still waiting");
            }
        }
        // A question with no questions in it has nothing to answer.
        let mut st = Store::default();
        request(&mut st, "s", "AskUserQuestion", json!({"questions":[]}), 1, now);
        assert!(matches!(st.settle(&real("claude:s", 1), Decision::Answer(vec![]), now + Duration::from_secs(1000)), Settled::Refused));
        // A real question is answered as before.
        let mut st = Store::default();
        request(&mut st, "s", "AskUserQuestion", json!({"questions":[{"question":"Which?","options":[{"label":"A"}]}]}), 1, now);
        assert!(matches!(st.settle(&real("claude:s", 1), Decision::Answer(vec![("Which?".into(), "A".into())]), now + Duration::from_secs(1000)), Settled::Send(1, _)));
    }

    #[cfg(unix)]
    #[test]
    fn a_transcript_that_is_not_a_plain_file_is_not_read() {
        let dir = std::env::temp_dir().join(format!("code-alert-fifo-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let fifo = dir.join("pipe");
        let made = std::process::Command::new("mkfifo").arg(&fifo).status().map(|s| s.success()).unwrap_or(false);
        assert!(made, "mkfifo");
        // Opening a pipe nobody writes to would wait for ever; it must come straight back.
        assert_eq!(transcript_tail(fifo.to_str().unwrap()), None);
        assert_eq!(transcript_tail(dir.to_str().unwrap()), None);
        let plain = dir.join("t.jsonl");
        std::fs::write(&plain, "hello").unwrap();
        assert_eq!(transcript_tail(plain.to_str().unwrap()).as_deref(), Some("hello"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn more_invisible_characters_are_marked() {
        for c in ['\u{E0041}', '\u{FE0F}', '\u{E0100}', '\u{034F}', '\u{115F}', '\u{1160}', '\u{3164}', '\u{FFA0}', '\u{2800}'] {
            assert!(is_hidden_char(c), "U+{:04X}", c as u32);
        }
        assert!(!is_hidden_char('a') && !is_hidden_char('é') && !is_hidden_char('漢'));
    }

    #[test]
    fn a_file_rule_is_broad_by_what_it_reaches() {
        let rule = |tool: &str, content: &str| rule_is_broad(&json!({"toolName":tool,"ruleContent":content}), tool);
        for tool in ["Edit", "Write", "MultiEdit", "NotebookEdit", "Read", "Glob", "Grep", "LS"] {
            for b in [
                "/Users/sam/**", "src/**", "**/*.ts", "~/work/", "//Users/sam/work/*", "~/.zshrc", ".env", "src/.secrets/key", "../other/file.txt", "/Users/sam/.ssh/config",
                // A wildcard in a name, and the ways to reach a hidden file without writing its dot.
                "*e*", "src/*e*", "~/*shrc", "~/\\.ssh/config", "~/[.]zshrc", "~/?zshrc", "src/{a,b}.ts", "src/*/x.ts",
                // A folder named without its slash, and anywhere in the home folder or by full address.
                "src", "~/Documents", "//Users", "~/notes/todo.md", "//Users/sam/Library/LaunchAgents/x.plist",
            ] {
                assert!(rule(tool, b), "{tool} {b}");
            }
            for n in ["src/payments.ts", "/Users/sam/work/docs/install.md", "docs/*.md", "src/app/*.ts"] {
                assert!(!rule(tool, n), "{tool} {n}");
            }
        }
    }

    #[test]
    fn a_web_rule_with_a_wildcard_and_a_tool_nobody_knows_are_broad() {
        let rule = |tool: &str, content: &str| rule_is_broad(&json!({"toolName":tool,"ruleContent":content}), tool);
        assert!(rule("WebFetch", "domain:*.example.com"));
        assert!(rule("WebFetch", "domain:*"));
        assert!(!rule("WebFetch", "domain:docs.example.com"));
        assert!(!rule("WebSearch", "rust remap path prefix"));
        // What a rule for an unknown tool reaches cannot be judged, so it is not waved through.
        assert!(rule("mcp__files__write", "notes.txt"));
        assert!(rule("SomethingNew", "x"));
        assert!(rule("bash", "ls"));
    }
}
