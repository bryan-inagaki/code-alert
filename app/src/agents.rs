//! The coding agents Code Alert knows, and for each one: where its settings
//! live, which hook events to register and how an entry is written.
//!
//! This is one table on purpose. To add an agent that uses one of the existing
//! file layouts, add a row; nothing else in the app needs to change.

/// How an agent stores its hooks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// `{"hooks": {"Event": [{"matcher": "...", "hooks": [{"type": "command", "command": "..."}]}]}}`
    Nested,
    /// `{"version": 1, "hooks": {"event": [{"command": "..."}]}}`
    Flat,
    /// Like `Flat`, but each entry also carries `"show_output": false`.
    FlatQuiet,
    /// A file of our own: `{"version": 1, "hooks": {"event": [{"type": "command", "bash": "...", "timeoutSec": 5}]}}`
    OwnFileBash,
    /// A file of our own in the `Nested` layout.
    OwnFileNested,
    /// Hooks live inside each agent profile: `{"hooks": {"event": [{"command": "..."}]}}` in every `*.json` of a folder.
    ProfileFolder,
    /// A managed block of `[[hooks]]` tables between two marker lines in a TOML file.
    TomlBlock,
    /// A small plugin file of our own that forwards the agent's events.
    PluginFile,
}

/// How the command line of a hook entry is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommandStyle {
    /// `/bin/sh -c '…guard…; exit 0'` so a missing helper can never fail the agent.
    Guarded,
    /// The helper's full path in single quotes, then the arguments.
    Quoted,
    /// The helper's full path as is, then the arguments.
    Plain,
}

#[derive(Clone, Copy, Debug)]
pub struct EventSpec {
    pub name: &'static str,
    pub matcher: Option<&'static str>,
    /// Seconds the agent may wait for the hook. `None` leaves the agent's default.
    pub timeout: Option<u32>,
}

const fn ev(name: &'static str) -> EventSpec {
    EventSpec { name, matcher: None, timeout: None }
}
const fn evm(name: &'static str, matcher: &'static str) -> EventSpec {
    EventSpec { name, matcher: Some(matcher), timeout: None }
}
const fn evt(name: &'static str, timeout: u32) -> EventSpec {
    EventSpec { name, matcher: None, timeout: Some(timeout) }
}
const fn evmt(name: &'static str, matcher: &'static str, timeout: u32) -> EventSpec {
    EventSpec { name, matcher: Some(matcher), timeout: Some(timeout) }
}

/// What the panel can do for an agent beyond showing its status.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answers {
    /// Approvals, questions and plans can be answered from the panel.
    Full,
    /// Allow / deny from the panel is possible but off unless switched on.
    AllowDeny,
    /// Status only; approvals are answered in the agent itself.
    WatchOnly,
}

#[derive(Clone, Copy, Debug)]
pub struct AgentSpec {
    /// Short id, also the value of `--source`.
    pub id: &'static str,
    pub name: &'static str,
    /// Two letters shown in the agent's badge.
    pub badge: &'static str,
    /// Badge colour, as RGB.
    pub color: [u8; 3],
    /// Folder (relative to home) whose presence means the agent is installed.
    pub detect_dir: &'static str,
    /// File or folder (relative to home) that holds the hooks.
    pub target: &'static str,
    pub format: Format,
    pub style: CommandStyle,
    /// Add `--event <name>` to the command (for agents whose payload does not name the event).
    pub pass_event: bool,
    pub events: &'static [EventSpec],
    pub answers: Answers,
    /// True when the entries were checked against a real install of that agent.
    pub checked: bool,
}

/// Tools that Claude Code announces before running them. Naming them keeps
/// the hook from firing for tools the panel has nothing to say about.
pub const CLAUDE_TOOL_MATCHER: &str = "Agent|Task|Bash|Read|Edit|MultiEdit|Write|NotebookEdit|Glob|Grep|WebFetch|WebSearch|Skill|AskUserQuestion|EnterPlanMode|ExitPlanMode";

const CLAUDE_EVENTS: &[EventSpec] = &[
    evm("SessionStart", "startup|resume|clear"),
    ev("SessionEnd"),
    ev("UserPromptSubmit"),
    evm("PreToolUse", CLAUDE_TOOL_MATCHER),
    evm("PostToolUse", "*"),
    evm("PostToolUseFailure", "*"),
    evmt("PermissionRequest", "*", 86400),
    evm("Notification", "*"),
    ev("Stop"),
    ev("StopFailure"),
    ev("SubagentStart"),
    ev("SubagentStop"),
    evm("PreCompact", "manual|auto"),
    evm("PostCompact", "manual|auto"),
    ev("TeammateIdle"),
];

const CODEX_EVENTS: &[EventSpec] = &[
    evmt("SessionStart", "startup|resume|clear", 5),
    evt("SessionEnd", 3),
    evt("UserPromptSubmit", 5),
    evmt("PostToolUse", "", 5),
    evt("PermissionRequest", 7200),
    evt("Stop", 5),
    evt("SubagentStart", 5),
    evt("SubagentStop", 5),
    evmt("PreCompact", "manual|auto", 5),
    evmt("PostCompact", "manual|auto", 5),
];

const CURSOR_EVENTS: &[EventSpec] = &[
    ev("beforeSubmitPrompt"),
    ev("beforeShellExecution"),
    ev("afterShellExecution"),
    ev("beforeMCPExecution"),
    ev("afterMCPExecution"),
    ev("beforeReadFile"),
    ev("afterFileEdit"),
    ev("afterAgentThought"),
    ev("afterAgentResponse"),
    ev("subagentStart"),
    ev("subagentStop"),
    ev("stop"),
];

const GEMINI_EVENTS: &[EventSpec] = &[
    ev("SessionStart"),
    ev("SessionEnd"),
    ev("BeforeAgent"),
    ev("AfterAgent"),
    evm("BeforeTool", "*"),
    evm("AfterTool", "*"),
    ev("Notification"),
];

/// The common set for agents that follow Claude Code's hook layout.
const CLAUDE_LIKE_EVENTS: &[EventSpec] = &[
    ev("SessionStart"),
    ev("SessionEnd"),
    ev("UserPromptSubmit"),
    evm("PreToolUse", "*"),
    evm("PostToolUse", "*"),
    ev("Notification"),
    ev("Stop"),
    ev("SubagentStop"),
    ev("PreCompact"),
];

const SHORT_CLAUDE_LIKE_EVENTS: &[EventSpec] = &[
    ev("SessionStart"),
    ev("SessionEnd"),
    evm("PreToolUse", "*"),
    evm("PostToolUse", "*"),
    ev("Stop"),
    ev("Notification"),
];

const COPILOT_EVENTS: &[EventSpec] = &[
    evt("sessionStart", 5),
    evt("sessionEnd", 5),
    evt("userPromptSubmitted", 5),
    evt("preToolUse", 5),
    evt("postToolUse", 5),
    evt("errorOccurred", 5),
    evt("agentStop", 5),
    evt("subagentStop", 5),
];

const WINDSURF_EVENTS: &[EventSpec] = &[
    ev("pre_user_prompt"),
    ev("pre_read_code"),
    ev("post_read_code"),
    ev("pre_write_code"),
    ev("post_write_code"),
    ev("pre_run_command"),
    ev("post_run_command"),
    ev("pre_mcp_tool_use"),
    ev("post_mcp_tool_use"),
    ev("post_cascade_response"),
];

const KIRO_EVENTS: &[EventSpec] = &[
    ev("agentSpawn"),
    ev("userPromptSubmit"),
    ev("preToolUse"),
    ev("postToolUse"),
    ev("stop"),
];

const KIMI_EVENTS: &[EventSpec] = &[
    evt("SessionStart", 5),
    evt("SessionEnd", 5),
    evt("UserPromptSubmit", 5),
    evt("PreToolUse", 5),
    evt("PostToolUse", 5),
    evt("Stop", 5),
    evt("Notification", 5),
];

/// The events the bundled OpenCode plugin forwards. Listed here so the
/// settings window can show them; the plugin file itself is in `installer`.
const OPENCODE_EVENTS: &[EventSpec] = &[
    ev("session.created"),
    ev("session.status"),
    ev("session.idle"),
    ev("session.error"),
    ev("session.deleted"),
    ev("tool.execute.before"),
    ev("tool.execute.after"),
    ev("permission.asked"),
];

pub const AGENTS: &[AgentSpec] = &[
    AgentSpec {
        id: "claude",
        name: "Claude Code",
        badge: "CC",
        color: [217, 119, 87],
        detect_dir: ".claude",
        target: ".claude/settings.json",
        format: Format::Nested,
        style: CommandStyle::Guarded,
        pass_event: false,
        events: CLAUDE_EVENTS,
        answers: Answers::Full,
        checked: true,
    },
    AgentSpec {
        id: "codex",
        name: "Codex",
        badge: "CX",
        color: [120, 170, 255],
        detect_dir: ".codex",
        target: ".codex/hooks.json",
        format: Format::Nested,
        style: CommandStyle::Quoted,
        pass_event: false,
        events: CODEX_EVENTS,
        answers: Answers::Full,
        checked: true,
    },
    AgentSpec {
        id: "cursor",
        name: "Cursor",
        badge: "CU",
        color: [200, 200, 210],
        detect_dir: ".cursor",
        target: ".cursor/hooks.json",
        format: Format::Flat,
        style: CommandStyle::Plain,
        pass_event: false,
        events: CURSOR_EVENTS,
        answers: Answers::AllowDeny,
        checked: true,
    },
    AgentSpec {
        id: "gemini",
        name: "Gemini CLI",
        badge: "GM",
        color: [96, 165, 250],
        detect_dir: ".gemini",
        target: ".gemini/settings.json",
        format: Format::Nested,
        style: CommandStyle::Guarded,
        pass_event: false,
        events: GEMINI_EVENTS,
        answers: Answers::WatchOnly,
        checked: false,
    },
    AgentSpec {
        id: "copilot",
        name: "Copilot CLI",
        badge: "CP",
        color: [163, 113, 247],
        detect_dir: ".copilot",
        target: ".copilot/hooks/code-alert.json",
        format: Format::OwnFileBash,
        style: CommandStyle::Quoted,
        pass_event: true,
        events: COPILOT_EVENTS,
        answers: Answers::WatchOnly,
        checked: false,
    },
    AgentSpec {
        id: "droid",
        name: "Droid",
        badge: "DR",
        color: [255, 138, 76],
        detect_dir: ".factory",
        target: ".factory/settings.json",
        format: Format::Nested,
        style: CommandStyle::Guarded,
        pass_event: false,
        events: CLAUDE_LIKE_EVENTS,
        answers: Answers::WatchOnly,
        checked: false,
    },
    AgentSpec {
        id: "qwen",
        name: "Qwen Code",
        badge: "QW",
        color: [139, 124, 246],
        detect_dir: ".qwen",
        target: ".qwen/settings.json",
        format: Format::Nested,
        style: CommandStyle::Guarded,
        pass_event: false,
        events: CLAUDE_LIKE_EVENTS,
        answers: Answers::WatchOnly,
        checked: false,
    },
    AgentSpec {
        id: "codebuddy",
        name: "CodeBuddy",
        badge: "CB",
        color: [80, 200, 160],
        detect_dir: ".codebuddy",
        target: ".codebuddy/settings.json",
        format: Format::Nested,
        style: CommandStyle::Guarded,
        pass_event: false,
        events: CLAUDE_LIKE_EVENTS,
        answers: Answers::WatchOnly,
        checked: false,
    },
    AgentSpec {
        id: "qoder",
        name: "Qoder",
        badge: "QD",
        color: [64, 196, 255],
        detect_dir: ".qoder",
        target: ".qoder/settings.json",
        format: Format::Nested,
        style: CommandStyle::Guarded,
        pass_event: false,
        events: CLAUDE_LIKE_EVENTS,
        answers: Answers::WatchOnly,
        checked: false,
    },
    AgentSpec {
        id: "qodercn",
        name: "Qoder CN",
        badge: "QC",
        color: [64, 196, 255],
        detect_dir: ".qoder-cn",
        target: ".qoder-cn/settings.json",
        format: Format::Nested,
        style: CommandStyle::Guarded,
        pass_event: false,
        events: CLAUDE_LIKE_EVENTS,
        answers: Answers::WatchOnly,
        checked: false,
    },
    AgentSpec {
        id: "workbuddy",
        name: "WorkBuddy",
        badge: "WB",
        color: [86, 204, 242],
        detect_dir: ".workbuddy",
        target: ".workbuddy/settings.json",
        format: Format::Nested,
        style: CommandStyle::Guarded,
        pass_event: false,
        events: CLAUDE_LIKE_EVENTS,
        answers: Answers::WatchOnly,
        checked: false,
    },
    AgentSpec {
        id: "trae",
        name: "Trae",
        badge: "TR",
        color: [52, 211, 153],
        detect_dir: ".trae",
        target: ".trae/hooks.json",
        format: Format::Nested,
        style: CommandStyle::Quoted,
        pass_event: false,
        events: SHORT_CLAUDE_LIKE_EVENTS,
        answers: Answers::WatchOnly,
        checked: false,
    },
    AgentSpec {
        id: "grok",
        name: "Grok Build",
        badge: "GK",
        color: [226, 232, 240],
        detect_dir: ".grok",
        target: ".grok/hooks/code-alert.json",
        format: Format::OwnFileNested,
        style: CommandStyle::Quoted,
        pass_event: false,
        events: SHORT_CLAUDE_LIKE_EVENTS,
        answers: Answers::WatchOnly,
        checked: false,
    },
    AgentSpec {
        id: "windsurf",
        name: "Windsurf / Devin",
        badge: "WS",
        color: [45, 212, 191],
        detect_dir: ".codeium/windsurf",
        target: ".codeium/windsurf/hooks.json",
        format: Format::FlatQuiet,
        style: CommandStyle::Quoted,
        pass_event: true,
        events: WINDSURF_EVENTS,
        answers: Answers::WatchOnly,
        checked: false,
    },
    AgentSpec {
        id: "kiro",
        name: "Kiro",
        badge: "KR",
        color: [167, 139, 250],
        detect_dir: ".kiro",
        target: ".kiro/agents",
        format: Format::ProfileFolder,
        style: CommandStyle::Quoted,
        pass_event: true,
        events: KIRO_EVENTS,
        answers: Answers::WatchOnly,
        checked: false,
    },
    AgentSpec {
        id: "kimi",
        name: "Kimi",
        badge: "KM",
        color: [125, 211, 252],
        detect_dir: ".kimi",
        target: ".kimi/config.toml",
        format: Format::TomlBlock,
        style: CommandStyle::Quoted,
        pass_event: false,
        events: KIMI_EVENTS,
        answers: Answers::WatchOnly,
        checked: false,
    },
    AgentSpec {
        id: "opencode",
        name: "OpenCode",
        badge: "OC",
        color: [250, 204, 21],
        detect_dir: ".config/opencode",
        target: ".config/opencode/plugins/code-alert.js",
        format: Format::PluginFile,
        style: CommandStyle::Plain,
        pass_event: true,
        events: OPENCODE_EVENTS,
        answers: Answers::WatchOnly,
        checked: false,
    },
];

/// Agents this version does not set up yet. Each needs a plugin written against that agent's own plugin interface.
pub const NOT_YET: &[&str] = &[
    "Amp",
    "Pi",
    "Hermes",
    "OpenClaw",
    "Kimi Code",
    "Mistral Vibe",
    "DeepSeek",
    "Antigravity",
    "Devin CLI",
    "ZCode",
    "MimoCode",
];

pub fn find(id: &str) -> Option<&'static AgentSpec> {
    AGENTS.iter().find(|a| a.id == id)
}

/// Name, badge letters and colour for any source, including ones that are not
/// in the table (a custom agent that calls the bridge with its own name).
pub fn display(id: &str) -> (String, String, [u8; 3]) {
    if let Some(a) = find(id) {
        return (a.name.to_string(), a.badge.to_string(), a.color);
    }
    let mut letters: String = id.chars().filter(|c| c.is_alphanumeric()).take(2).collect();
    letters = letters.to_uppercase();
    if letters.is_empty() {
        letters = "??".into();
    }
    (id.to_string(), letters, [148, 163, 184])
}
