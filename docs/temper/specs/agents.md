# Agents and hooks

**Owns:** which coding agents the app knows, the files it keeps in the home folder, the launcher and the bridge helper that an agent's hooks run, the socket messages between the helper and the app, and how hook entries are added to, checked in and removed from each agent's settings. **Paths:** `app/src/agents.rs`, `app/src/installer.rs`, `app/src/bin/bridge.rs`, `app/src/shared_server.rs`, `app/src/codex_review.rs`, `app/src/proto.rs`, `app/src/server.rs`, `app/src/paths.rs`, `app/tests/bridge.rs`

How a message becomes a session is owned by the Sessions spec. How a held request is answered, and the reply text each agent gets, is owned by the Approvals spec.

## AG1. Supported agents

- **AG1.1 The table.** An agent is a coding tool that can run a command of the app's at set moments (a hook). The app knows 17 agents. Each has an id, a name, a detection folder, a target (the file or folder that holds its hooks) and a format. All paths are relative to the home folder.

  | Id | Name | Detection folder | Target | Format | What the panel can do |
  |---|---|---|---|---|---|
  | `claude` | Claude Code | `.claude` | `.claude/settings.json` | nested | answer |
  | `codex` | Codex | `.codex` | `.codex/hooks.json` | nested | answer |
  | `cursor` | Cursor | `.cursor` | `.cursor/hooks.json` | flat | allow or deny, when switched on |
  | `gemini` | Gemini CLI | `.gemini` | `.gemini/settings.json` | nested | observe only |
  | `copilot` | Copilot CLI | `.copilot` | `.copilot/hooks/code-alert.json` | own file, bash entries | observe only |
  | `droid` | Droid | `.factory` | `.factory/settings.json` | nested | observe only |
  | `qwen` | Qwen Code | `.qwen` | `.qwen/settings.json` | nested | observe only |
  | `codebuddy` | CodeBuddy | `.codebuddy` | `.codebuddy/settings.json` | nested | observe only |
  | `qoder` | Qoder | `.qoder` | `.qoder/settings.json` | nested | observe only |
  | `qodercn` | Qoder CN | `.qoder-cn` | `.qoder-cn/settings.json` | nested | observe only |
  | `workbuddy` | WorkBuddy | `.workbuddy` | `.workbuddy/settings.json` | nested | observe only |
  | `trae` | Trae | `.trae` | `.trae/hooks.json` | nested | observe only |
  | `grok` | Grok Build | `.grok` | `.grok/hooks/code-alert.json` | own file, nested entries | observe only |
  | `windsurf` | Windsurf / Devin | `.codeium/windsurf` | `.codeium/windsurf/hooks.json` | flat, quiet | observe only |
  | `kiro` | Kiro | `.kiro` | `.kiro/agents` (a folder) | profile folder | observe only |
  | `kimi` | Kimi | `.kimi` | `.kimi/config.toml` | TOML block | observe only |
  | `opencode` | OpenCode | `.config/opencode` | `.config/opencode/plugins/code-alert.js` | plugin file | observe only |

- **AG1.2 Detected.** An agent is detected when its detection folder exists in the home folder and is a folder. Nothing else is looked at: not the agent's program, not whether it is running.
- **AG1.3 What the panel can do.** Settings shows one of three texts per agent. "Answer" is `status, approvals, questions and plans`. "Allow or deny, when switched on" is `status; allow / deny when switched on below`. "Observe only" is `status and alerts`: the app shows what the agent is doing, and its approvals are answered in the agent itself.
- **AG1.4 Checked.** An agent is checked when its hook entries were tried against a real install of that agent. Only `claude`, `codex` and `cursor` are checked. Settings adds `layout not yet checked on a real install` to the row of every other agent.
- **AG1.5 Not set up yet.** Settings lists these names as not in this version, and the app writes nothing for them: Amp, Pi, Hermes, OpenClaw, Kimi Code, Mistral Vibe, DeepSeek, Antigravity, Devin CLI, ZCode, MimoCode.
- **AG1.6 Any other source.** A message whose source is not an id in the table is still accepted. Its name is the source text itself, its badge is the first two letters or digits of the source in capitals (`??` when it has none), and its colour is RGB 148, 163, 184. Settings tells the person that any tool can report in by piping a JSON message to `~/.code-alert/bin/code-alert-bridge --source <name> --event <EventName>`.

## AG2. Files the app keeps

- **AG2.1 Home folder.** The home folder is the value of `HOME`, when that is a path given in full. There is no fallback. With `HOME` not set, empty or not given in full, the app does not start (it says it needs a home folder), and the bridge helper sends nothing and exits 0. Everything the app keeps is in the support folder, `~/.code-alert`.
- **AG2.2 What is there.**
  - `~/.code-alert/bin/code-alert-bridge`: the launcher (AG3).
  - `~/.code-alert/run/code-alert.sock`: the socket the app listens on (AG5).
  - `~/.code-alert/backups/<agent id>/`: copies of agent settings files made before a change (AG7.6).
  - `~/.code-alert/settings.json`: the app's preferences.
- **AG2.3 Permissions.** Each time the launcher is written, the support folder is set to mode `0700` and the launcher to `0755`. The socket is set to mode `0600` when the app starts listening. The app sets no mode on `bin`, `run`, `backups` or `settings.json`.
- **AG2.4 Socket override.** A build made for testing (one with debug assertions) listens on, and its bridge helper connects to, the path in the environment variable `CODE_ALERT_SOCKET` when it is set. The app people run ignores the variable, and so does its helper: nothing that can set a variable for an agent's hooks can send approvals to another socket. The launcher never reads it.
- **AG2.5 Preferences file.** Preferences are written to `settings.json.tmp` beside the file and then renamed over it.
- **AG2.6 Demo runs.** A run started in demo mode reads and writes none of these files, opens no socket and changes no agent's settings.

## AG3. The launcher

- **AG3.1 What it is.** The launcher is a shell script at `~/.code-alert/bin/code-alert-bridge`. Every hook entry runs the launcher, never the bridge helper directly. Its text is exactly these lines, with the two paths in single quotes:

  ```sh
  #!/bin/sh
  # Code Alert launcher. Rewritten every time the app starts; do not edit.
  BIN='<path of the bridge helper>'
  SOCK='<home>/.code-alert/run/code-alert.sock'
  [ -x "$BIN" ] || exit 0
  [ -S "$SOCK" ] || exit 0
  exec "$BIN" "$@"
  ```

- **AG3.2 Exits at once without the app.** When the bridge helper is missing or not executable, or no socket exists at the socket path, the launcher exits with code 0 and prints nothing. The bridge helper is not started.
- **AG3.3 Where the helper is.** `BIN` is the file named `code-alert-bridge` in the same folder as the running app program. The build script puts the helper there, at `Code Alert.app/Contents/MacOS/code-alert-bridge`.
- **AG3.4 Written at start.** Every start of the app, other than a demo run, creates `~/.code-alert/bin` and `~/.code-alert/run` when missing and writes the launcher. The file is replaced only when its text would differ. When the launcher cannot be written the app logs it and carries on.

## AG4. The bridge helper

- **AG4.1 What it is.** The bridge helper is the program `code-alert-bridge`. It reads the agent's hook message from standard input, adds where it is running, sends one message to the app over the socket, and for some events waits for an answer and prints it.
- **AG4.2 Never in the agent's way.** Every failure ends with exit code 0 and nothing printed. This covers: no `--source` argument, input that is not valid JSON, no event name, no socket or an app that is not listening, a failed write, a connection that closes before an answer, and an answer that is not a valid reply. An agent treats that as no opinion and carries on as if the app were not installed.
- **AG4.3 Arguments.** `--source <id>` is required. `--event <name>` is optional. `--version` prints `code-alert-bridge <version>` and exits 0.
- **AG4.4 Input.** Empty or blank input counts as an empty JSON object. Anything else must be valid JSON. A message of up to 2 MiB (2 × 1024 × 1024 bytes) is sent whole. A longer one, up to 64 MiB, is sent with its longest texts cut: every text longer than 262,144 characters is cut to that length, then the limit is divided by 4 and applied again, until the message takes at most 2 MiB as JSON or the limit is below 16. Names, numbers and shorter texts are kept, so the message still says which session, event and tool it is about. The context says how many characters were cut (AG5), and a request that was cut cannot be allowed from the app (see Approvals AP1.5). A message that still takes more than 2 MiB after that, because its size is not in long texts, is not sent, and neither is one past 64 MiB; the agent then asks by itself (AG4.2).
- **AG4.5 Event name.** The event is the value of `--event` when given. Otherwise it is the first of these fields of the input that holds non-empty text: `hook_event_name`, `hookEventName`, `event`, `agent_action_name`, `type`.
- **AG4.6 Context.** The helper adds four facts:
  - `cwd`: the folder the helper was started in, or empty text when it cannot be read.
  - `tty`: the terminal device name of the first of standard error, standard input and standard output that is a terminal, or empty text when none is.
  - `ppid`: the process id of the helper's parent.
  - `env`: the environment variables of AG4.7.
- **AG4.7 Environment variables.** Only these variables are passed along, each only when set and not empty: `TERM_PROGRAM`, `TERM_SESSION_ID`, `ITERM_SESSION_ID`, `__CFBundleIdentifier`, `TMUX`, `TMUX_PANE`, `KITTY_WINDOW_ID`, `KITTY_LISTEN_ON`, `WEZTERM_PANE`, `GHOSTTY_RESOURCES_DIR`, `WARP_IS_LOCAL_SHELL_SESSION`, `VSCODE_INJECTION`, `CURSOR_TRACE_ID`, `ZED_TERM`, `REX_BLOCK`, `REX_SERVER`, `T3CODE_THREAD_ID`, `SSH_CONNECTION`. They say which terminal, editor, pane or thread the agent runs in, so the app can bring the right one forward. No other variable leaves the agent's process. For a Codex session they can come from the session's window instead (AG4.12).
- **AG4.8 Waiting.** The helper waits for an answer when the event is `PermissionRequest`, from any source, and when the event is `beforeShellExecution` or `beforeMCPExecution` and the source is `cursor`. It does not wait for a request that Codex's own reviewer decides (AG4.13). For every other event it exits with code 0 as soon as the message is written.
- **AG4.9 Timeouts.** Writing the message is given 2 seconds. Waiting for an answer has no limit in the helper: the agent's own hook timeout is the limit, and when the agent stops the helper the app sees the connection close (AG5.6).
- **AG4.10 Printing the answer.** When a reply arrives, its `stdout` text is printed followed by a line break, unless it is empty, and the helper exits with the reply's `exit_code`.
- **AG4.11 Released when not held.** A waiting helper whose message the app does not turn into a request is answered at once, so the agent is not held until its hook timeout. The Sessions and Approvals specs say when that happens and what is sent.
- **AG4.12 Codex's shared server.** Codex can run the sessions of all its windows, and their hooks, in one background server. What such a hook finds in its environment says where that server was first started, not where the session is. So for the source `codex`, when one of the bridge's parents, up to eight steps up, is a program with the arguments `app-server` and `--listen` (with a value that does not start with `stdio`, which names only the program that started it), the bridge drops its own `tty` and `env` and reports those of the session's window instead.
  - A window is a Codex program of the same person that has a terminal device and was not started with a command that shows no window (`app-server`, `exec`, `e`, `exec-server`, `mcp`, `mcp-server`, `remote-control`, `review`).
  - The session's window is the one started with the session's id among its arguments. Failing that, it is the one whose folder is the session's, leaving out any started with another session's id. When several are in that folder, it is the one that started at most 15 seconds before the session was made, which the session's id tells.
  - When no window fits, or more than one does, `tty` and `env` are empty. The session then keeps the terminal an earlier event gave it (Sessions SE3.6), or has no tag and no jump.
  - Of the window's variables only those of AG4.7 are kept. Nothing is read about a program of another person, and nothing is started to find any of this out.
- **AG4.13 Codex's automatic reviewer.** Codex can leave its requests to a reviewer of its own ("Approve for me"). It runs the hook before that reviewer, does not tell the hook about it, and starts it only when the hook has ended. So for a `PermissionRequest` from the source `codex` the helper finds out who decides from the session's file, named by `transcript_path`. When the reviewer does, the helper sets `auto_review` in the context, does not wait, and prints nothing.
  - The file is read from its end backwards to the `turn_context` line whose `turn_id` is the request's. The reviewer decides when that line has `approvals_reviewer` `auto_review` or `guardian_subagent` and an `approval_policy` of `on-request` or `granular`, and no later `thread_settings_applied` line says otherwise.
  - Any doubt means the person is asked as usual: no path or turn, a file that is not a plain file named `rollout-….jsonl`, no such line, or none found within 256 MiB or half a second.
  - Nothing read from the file is sent on. Codex does not say what the reviewer decided. In the rare case where the reviewer hands a request back to the person, Codex shows its own prompt and the panel does not know of it.
- **AG4.14 Codex in the ChatGPT app.** The ChatGPT app runs Codex itself and does not tell it, or its hooks, which app that is. So for the source `codex`, when one of the bridge's parents, up to eight steps up and before any shared server (AG4.12), is the program of `ChatGPT.app` or `Codex.app` (its older name), the bridge drops its own `tty` and `env` and reports two values: `__CFBundleIdentifier` as `com.openai.codex`, and `CODEX_THREAD_ID` as the payload's `session_id`, when that is a UUID.

## AG5. The socket protocol

- **AG5.1 One message per connection.** The socket is a Unix socket. A connection carries one line of JSON from the helper, the envelope, and, only when the helper waits, one line of JSON back, the reply.
- **AG5.2 Envelope.** The envelope has these fields:
  - `v`: the protocol version, the number 1.
  - `source`: the agent id given by `--source`.
  - `event`: the event name in the agent's own spelling.
  - `payload`: the hook message as the agent sent it, with its longest texts cut when it was over 2 MiB (AG4.4).
  - `ctx`: the context of AG4.6, with fields `cwd`, `tty`, `ppid`, `env`, `cut`, the number of characters cut from the payload, and `auto_review`, true when the agent's own reviewer decides the request (AG4.13). Each is optional and defaults to empty, 0 or false.
  - `wait`: true when the helper keeps the connection open for an answer. Optional; defaults to false.
- **AG5.3 Reply.** The reply has `stdout`, the text the helper prints, and `exit_code`, the code the helper exits with. Both are optional and default to empty text and 0.
- **AG5.4 Connection numbers.** The app numbers every connection it accepts, starting at 1 and going up by 1 for each, whether or not a valid envelope arrives on it. The number identifies one request.
- **AG5.5 Size limit.** The app reads at most 4 MiB (4 × 1024 × 1024 bytes) of one line from a connection. A line that is not a valid envelope is dropped and the connection is closed without a reply.
- **AG5.6 A helper that goes away.** While a helper waits, the app watches its connection. When the helper closes it before an answer was sent, the app is told that the connection closed, once, with the connection number.
- **AG5.7 One answer.** A reply can be sent only to a connection that is still waiting. Sending it closes the connection. A second reply to the same connection number sends nothing.
- **AG5.8 One copy of the app.** At start, when something accepts a connection on the socket path, the app does not start and reports `Code Alert is already running.` A socket file that nothing answers on is deleted and replaced. The app deletes its socket file when it stops listening.
- **AG5.9 No listener.** When the app cannot start listening it logs the reason and runs without a socket. Hooks then behave as in AG3.2 or AG4.2.

## AG6. Hook entries

- **AG6.1 The app's own entries.** A hook entry is the app's own when its `command` or `bash` text contains `.code-alert/bin/code-alert-bridge`. In the nested format a group is the app's own when its `hooks` list is not empty and every hook in it is the app's own. No other entry is ever changed or removed.
- **AG6.2 Arguments.** Every command passes `--source <agent id>`. For `copilot`, `windsurf`, `kiro` and `opencode` it also passes `--event <event name>`, because those agents' messages do not name the event.
- **AG6.3 Command styles.**
  - Guarded, used by `claude`, `gemini`, `droid`, `qwen`, `codebuddy`, `qoder`, `qodercn` and `workbuddy`: `/bin/sh -c 'b="$HOME/.code-alert/bin/code-alert-bridge"; [ -x "$b" ] && "$b" --source <id>; exit 0'`. The command exits 0 even when the launcher is missing.
  - Quoted, used by `codex`, `copilot`, `trae`, `grok`, `windsurf`, `kiro` and `kimi`: the launcher's full path in single quotes, then the arguments.
  - Plain, used by `cursor`: the launcher's full path as it is, then the arguments. The path is put in single quotes when it holds a space, a single quote or a double quote.
- **AG6.4 Nested format.** The file is a JSON object. `hooks` maps each event name to a list of groups. The app's group is `{"matcher": "<matcher>", "hooks": [{"type": "command", "command": "<command>", "timeout": <seconds>}]}`. `matcher` is left out when the event has none, and `timeout` is left out when the event has none.
- **AG6.5 Flat format.** The file is a JSON object. `hooks` maps each event name to a list of entries. The app's entry is `{"command": "<command>"}`. In the flat, quiet format the entry is `{"command": "<command>", "show_output": false}`. Flat entries carry no matcher and no timeout.
- **AG6.6 Events, matchers and timeouts.** One entry is written for each event listed. A matcher is given in brackets and a timeout in seconds after it.
  - `claude`: `SessionStart` [`startup|resume|clear`], `SessionEnd`, `UserPromptSubmit`, `PreToolUse` [`Agent|Task|Bash|Read|Edit|MultiEdit|Write|NotebookEdit|Glob|Grep|WebFetch|WebSearch|Skill|AskUserQuestion|EnterPlanMode|ExitPlanMode`], `PostToolUse` [`*`], `PostToolUseFailure` [`*`], `PermissionRequest` [`*`] 86400, `Notification` [`*`], `Stop`, `StopFailure`, `SubagentStart`, `SubagentStop`, `PreCompact` [`manual|auto`], `PostCompact` [`manual|auto`], `TeammateIdle`.
  - `codex`: `SessionStart` [`startup|resume|clear`] 5, `SessionEnd` 3, `UserPromptSubmit` 5, `PostToolUse` [empty text] 5, `PermissionRequest` 7200, `Stop` 5, `SubagentStart` 5, `SubagentStop` 5, `PreCompact` [`manual|auto`] 5, `PostCompact` [`manual|auto`] 5.
  - `cursor`: `beforeSubmitPrompt`, `beforeShellExecution`, `afterShellExecution`, `beforeMCPExecution`, `afterMCPExecution`, `beforeReadFile`, `afterFileEdit`, `afterAgentThought`, `afterAgentResponse`, `subagentStart`, `subagentStop`, `stop`.
  - `gemini`: `SessionStart`, `SessionEnd`, `BeforeAgent`, `AfterAgent`, `BeforeTool` [`*`], `AfterTool` [`*`], `Notification`.
  - `droid`, `qwen`, `codebuddy`, `qoder`, `qodercn`, `workbuddy`: `SessionStart`, `SessionEnd`, `UserPromptSubmit`, `PreToolUse` [`*`], `PostToolUse` [`*`], `Notification`, `Stop`, `SubagentStop`, `PreCompact`.
  - `trae`, `grok`: `SessionStart`, `SessionEnd`, `PreToolUse` [`*`], `PostToolUse` [`*`], `Stop`, `Notification`.
  - `copilot`: `sessionStart`, `sessionEnd`, `userPromptSubmitted`, `preToolUse`, `postToolUse`, `errorOccurred`, `agentStop`, `subagentStop`, each 5.
  - `windsurf`: `pre_user_prompt`, `pre_read_code`, `post_read_code`, `pre_write_code`, `post_write_code`, `pre_run_command`, `post_run_command`, `pre_mcp_tool_use`, `post_mcp_tool_use`, `post_cascade_response`.
  - `kiro`: `agentSpawn`, `userPromptSubmit`, `preToolUse`, `postToolUse`, `stop`.
  - `kimi`: `SessionStart`, `SessionEnd`, `UserPromptSubmit`, `PreToolUse`, `PostToolUse`, `Stop`, `Notification`, each 5.
  - `opencode`: see AG8.5.

## AG7. Connecting an agent

Connecting an agent means adding the app's hook entries to that agent's target. This section covers the agents whose target is a JSON settings file shared with the person: the nested, flat and flat, quiet formats. AG8 covers the rest.

- **AG7.1 Detected only.** An agent that is not detected is not connected. The result is the error `<name> was not found on this Mac`.
- **AG7.2 What is added.** For each event of AG6.6 the event's list ends up holding exactly one entry of the app's own, in its current form, after everything that was already in the list. `hooks` and the event's list are created when missing. For `cursor`, `"version": 1` is added at the top level when the file has no `version`.
- **AG7.3 Stale entries.** When an event's list holds one entry of the app's own that equals the current form, the list is left as it is. Otherwise every entry of the app's own is removed from that list, the app's own hooks are taken out of any group that also holds someone else's hooks, and the current entry is added at the end.
- **AG7.4 Everything else is kept.** Every other key of the file, every hook that is not the app's own and the order of the keys are kept. The file is written as JSON indented by 2 spaces. It ends with a line break when the original did, or when there was no original.
- **AG7.5 Repeatable.** Connecting an agent that is already connected and current writes nothing and makes no backup.
- **AG7.6 Backup first.** Before an existing file is changed or deleted, it is copied to `~/.code-alert/backups/<agent id>/<file name>.<milliseconds since 1970>.bak`. When the copy cannot be made, the file is not changed or deleted, and the error is `could not back up <path> first, so it was left as it is: <reason>`. After each copy, files are deleted from that folder, first in name order, until 10 are left.
- **AG7.7 Replaced in one step.** A changed file is written to a temporary file beside it, named with `.code-alert-tmp` added to the file's name, and then renamed over the original. When the target is a link, the file it points to is replaced and the link stays. The file keeps the mode it had; the temporary file is readable only by its owner until it has been given that mode.
- **AG7.8 A file that cannot be understood.** A file that is not valid JSON, or whose top level is not a JSON object, is never written to. Connecting fails with `<path> is not valid JSON (<reason>)` or `<path> is not a settings object`. A file that cannot be read fails with `could not read <path>: <reason>`. An empty or blank file counts as an empty object. A file that does not exist is created.
- **AG7.9 Unexpected shapes.** When `hooks` is not an object, connecting fails with `the "hooks" section has an unexpected shape`. When an event's value is not a list, it fails with `the "<event>" hook list has an unexpected shape`. In both cases nothing is written.

## AG8. Agents with a file of their own

- **AG8.1 Copilot CLI.** The target `.copilot/hooks/code-alert.json` belongs to the app. Its content is `{"version": 1, "hooks": {...}}`, where each event maps to a list of one entry `{"type": "command", "bash": "<command>", "timeoutSec": 5}`.
- **AG8.2 Grok Build.** The target `.grok/hooks/code-alert.json` belongs to the app. Its content is `{"version": 1, "hooks": {...}}`, where each event maps to a list of one group in the nested format of AG6.4.
- **AG8.3 Writing an own file.** For `copilot` and `grok`, connecting writes the whole file with mode `0644`, creating the folder when missing. When the file already holds exactly that text nothing is written. A file that is already there is the app's own when its text contains `.code-alert/bin/code-alert-bridge`; it is backed up (AG7.6) and replaced. Any other file there is someone else's: nothing is written and the error is `<path> already exists and was not written by Code Alert`.
- **AG8.4 Kiro.** Kiro keeps hooks inside each agent profile. The target is the folder `.kiro/agents`, and every file in it whose name ends in `.json` is a profile. Connecting applies AG7.2 to AG7.9 to each profile, in name order, with entries in the flat format. When the folder holds no profile, nothing is written and the note is `No agent profiles in ~/.kiro/agents yet; create one in Kiro and set up again`. A profile that cannot be understood stops the run with its error; profiles before it in name order have already been changed.
- **AG8.5 OpenCode plugin.** The target `.config/opencode/plugins/code-alert.js` is a plugin file that belongs to the app. Its first line is `// code-alert plugin v1 (managed by Code Alert; edits are replaced on update)`.
  - The plugin forwards these events of the agent: `session.created`, `session.status`, `session.idle`, `session.error`, `session.deleted`, `permission.asked`, `permission.updated`, `tool.execute.before` and `tool.execute.after`.
  - For each one it starts the launcher with `--source opencode --event <event name>` and writes one JSON object to its standard input. The launcher is started detached, with its output thrown away, and the plugin does not wait for it.
  - For a session or permission event the object holds `session_id`, `cwd`, `title`, `status`, `error` and `detail`. For `tool.execute.before` it holds `session_id`, `cwd`, `tool_name` and `tool_input`. For `tool.execute.after` it holds `session_id`, `cwd` and `tool_name`.
  - When the launcher file does not exist the plugin does nothing. Every error is swallowed, so the plugin never disturbs the agent.
- **AG8.6 Writing the plugin.** Connecting `opencode` writes the plugin file with mode `0644`, as in AG8.3. When a file is already there and does not start with the first line of AG8.5, nothing is written and the error is `<path> already exists and was not written by Code Alert`.
- **AG8.7 Kimi.** Kimi's target `.kimi/config.toml` is a TOML file shared with the person. The app's entries are one block of text that starts with the line `# >>> code-alert hooks (managed; delete this block to turn them off)` and ends with the line `# <<< code-alert hooks`. Between them, each event has a `[[hooks]]` table with `event`, `command`, then `matcher` and `timeout` when the event has them, and a blank line after it.
- **AG8.8 Writing the block.** Connecting `kimi` replaces an existing block where it stands. When there is none, the block is added at the end of the file, after one blank line. All other text is kept as it is. An unchanged file is not written; a changed one is backed up first (AG7.6) and replaced in one step (AG7.7). A file that does not exist is created.
- **AG8.9 A one-line hooks setting.** When any line outside the block starts with `hooks` followed by `=`, nothing is written and the error is `<path> already sets "hooks" on one line; add the entries by hand or remove that line`.

## AG9. Status

- **AG9.1 Values.** Each agent has one status. An agent that is not detected is "not detected" and has no row in Settings; its name is listed under "Also supported when installed". A detected agent is one of:
  - `missing`: none of the app's entries are there. Shown as "Not connected".
  - `installed`: every entry is in place and current. Shown as "Connected".
  - `partial`: some entries are missing or out of date. Shown as "Needs repair", with the line `Missing or out of date: <list>`.
  - `broken`: the target cannot be understood. Shown as "Can't read settings", with the reason.
- **AG9.2 JSON settings files.** For the nested, flat and flat, quiet formats:
  - No file: `missing`.
  - A file AG7.8 cannot understand: `broken`, with that error.
  - Every event of AG6.6 has an entry equal to the current form: `installed`.
  - No event has one, and no entry of the app's own is anywhere under `hooks`: `missing`.
  - Anything else: `partial`. The list names the events without a current entry.
- **AG9.3 Own files.** For `copilot` and `grok`: no readable file is `missing`; a file holding exactly the current text is `installed`; other text that contains `.code-alert/bin/code-alert-bridge` is `partial` with the list `out of date`; any other content is `broken` with `<path> was not written by Code Alert`.
- **AG9.4 Plugin file.** For `opencode`: no readable file is `missing`; exactly the current text is `installed`; other text that starts with the first line of AG8.5 is `partial` with the list `out of date`; any other content is `broken` with `<path> was not written by Code Alert`.
- **AG9.5 TOML block.** For `kimi`: no readable file, or a file with no block, is `missing`; a block equal to the current one is `installed`; any other block is `partial` with the list `out of date`.
- **AG9.6 Profile folder.** For `kiro`: no profile is `missing`; a profile that cannot be understood is `broken`; every profile holding every current entry is `installed`; no profile holding any entry of the app's own is `missing`; anything else is `partial`, and the list names the profile files that lack an entry.

## AG10. Disconnecting

Disconnecting an agent means taking the app's hook entries out of its target.

- **AG10.1 JSON settings files and profiles.** Every entry of the app's own is removed from every list under `hooks`, and the app's own hooks are taken out of groups that also hold someone else's. A group whose `hooks` list was emptied by this is removed; a group whose list was already empty is the person's and is kept. An event left with an empty list is removed. `hooks` itself is removed when nothing is left in it. Everything else is kept, including `version`. The file is backed up first and replaced in one step. A file with no entry of the app's own is not written. For `kiro` this is done to every profile.
- **AG10.2 A file that cannot be understood.** Disconnecting fails with the error of AG7.8 and writes nothing. A file that does not exist is not an error.
- **AG10.3 Own files.** For `copilot` and `grok` the file is backed up and deleted, only when its text contains `.code-alert/bin/code-alert-bridge`.
- **AG10.4 Plugin file.** For `opencode` the file is backed up and deleted, only when it starts with the first line of AG8.5.
- **AG10.5 TOML block.** For `kimi` the block is removed, together with any blank lines just before it, and the rest of the file is kept. The file is backed up first. A file with no block is not written.
- **AG10.6 Remove everything.** "Remove Everything Code Alert Added…" in Settings, after the person confirms, disconnects every detected agent. The note is `Removed from every agent. Code Alert's own settings and backups are still in ~/.code-alert; delete that folder too if you are removing the app.` or, when any failed, `Some could not be removed: <name>: <error>; …`. The launcher, the backups and the rest of `~/.code-alert` are left in place.

## AG11. When hooks are written

- **AG11.1 Never by itself at first.** Starting the app writes the launcher (AG3.4) and reads each agent's status. It adds no hook entry to any agent. Entries are first added only when the person asks.
- **AG11.2 In setup.** The guided setup (Panel PN14) has a step that lists every detected agent with its status and connects one or all of them at the person's word, as Settings does (AG11.3). Connecting an agent, there or from Settings, does not end setup.
- **AG11.3 From Settings.** A row's button depends on its status: `missing` has "Connect"; `installed` has "Disconnect"; `partial` has "Repair" and "Disconnect"; `broken` has "Try Again". "Connect", "Repair" and "Try Again" all connect that agent. "Connect All" connects every detected agent.
- **AG11.4 Notes.** After a connect the row says `Connected. Restart sessions that are already running so they pick it up.` when something was written, `Already connected.` when nothing was, or the error. After a disconnect it says `Disconnected.` or the error.
- **AG11.5 Managed agents.** An agent is managed from the time a connect of it succeeds until a disconnect of it succeeds or everything is removed. A disconnect that fails leaves it managed. The list of managed agents is kept in the preferences.
- **AG11.6 When status is read.** Statuses are read at start, when Settings opens, after every connect, disconnect and removal, and every 20 seconds while the app runs.
- **AG11.7 Putting hooks back.** At each 20-second check, when "Put hooks back when another tool removes them" is on (the default), every managed agent whose status is `partial` or `missing` is connected again, and its row says `Hooks were changed by another tool and have been put back.` An agent whose status is `broken` is not touched.
- **AG11.8 Giving up.** Putting an agent back is tried at most 3 times in any 600 seconds, whether or not the tries succeed. After that the app leaves it alone until an earlier attempt is more than 600 seconds old, and the row says `Another tool keeps removing these entries, so Code Alert stopped putting them back. Use Repair to try again.`
