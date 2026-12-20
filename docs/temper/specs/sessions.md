# Sessions

**Owns:** how an agent's events become sessions: the event envelope, the common event kinds, session keys, phases, titles, project and worktree names, messages, subagents, unread, stalled, long tasks, forgetting quiet sessions, and the effects the model emits. **Paths:** `app/src/model.rs`, `app/src/normalize.rs`

## SE1. The envelope

- **SE1.1 One line.** The bridge helper sends the app one envelope per connection: a single line of JSON with the fields `v` (the number 1), `source` (the agent's id, as given to the bridge by `--source`), `event` (the event name in the agent's own spelling), `payload` (the agent's hook data, unchanged), `ctx` and `wait`. `ctx` and `wait` may be left out; `wait` then counts as false.
- **SE1.2 Context.** `ctx` holds `cwd` (the folder the bridge was started in), `tty` (the agent's terminal device, for example `/dev/ttys004`), `ppid` (the process id of the bridge's parent) and `env`. `env` holds those of the following environment variables that are set and not empty: `TERM_PROGRAM`, `TERM_SESSION_ID`, `ITERM_SESSION_ID`, `__CFBundleIdentifier`, `TMUX`, `TMUX_PANE`, `KITTY_WINDOW_ID`, `KITTY_LISTEN_ON`, `WEZTERM_PANE`, `GHOSTTY_RESOURCES_DIR`, `WARP_IS_LOCAL_SHELL_SESSION`, `VSCODE_INJECTION`, `CURSOR_TRACE_ID`, `ZED_TERM`, `REX_BLOCK`, `REX_SERVER`, `T3CODE_THREAD_ID`, `SSH_CONNECTION`.
- **SE1.3 Waiting.** `wait` is true when the bridge keeps its connection open for an answer. The bridge sets it for the event `PermissionRequest` from any agent, and for `beforeShellExecution` and `beforeMCPExecution` when the source is `cursor`, except for a request that Codex's own reviewer decides (Agents AG4.13). For every other event it is false and the bridge exits after sending.
- **SE1.4 The answer.** The answer to a waiting bridge is one line of JSON with `stdout` (text the bridge prints for the agent) and `exit_code`. A pass-through answer has empty `stdout` and exit code 0: the agent carries on and shows its own prompt, as if the app were not there.

## SE2. Event kinds

- **SE2.1 Kinds by name.** Each event is given one common kind from its name alone, whatever the source:
  - Session start: `SessionStart`, `sessionStart`, `session_start`, `session.created`, `agentSpawn`.
  - Session end: `SessionEnd`, `sessionEnd`, `session_end`, `session.deleted`.
  - Prompt (the person sent a prompt): `UserPromptSubmit`, `userPromptSubmit`, `userPromptSubmitted`, `beforeSubmitPrompt`, `BeforeAgent`, `pre_user_prompt`, `message_submit`.
  - Tool start: `PreToolUse`, `preToolUse`, `BeforeTool`, `beforeShellExecution`, `beforeMCPExecution`, `beforeReadFile`, `pre_run_command`, `pre_read_code`, `pre_write_code`, `pre_mcp_tool_use`, `tool.execute.before`, `tool_call_before`.
  - Tool end: `PostToolUse`, `postToolUse`, `AfterTool`, `afterShellExecution`, `afterMCPExecution`, `afterFileEdit`, `post_run_command`, `post_read_code`, `post_write_code`, `post_mcp_tool_use`, `tool.execute.after`, `tool_call_after`.
  - Tool failed: `PostToolUseFailure`, `postToolUseFailure`.
  - Permission (the agent wants an answer before it goes on): `PermissionRequest`, `permissionRequest`, `permission.asked`, `permission.updated`.
  - Notice (the agent says it needs attention; text only): `Notification`, `notification`, `TeammateIdle`.
  - Done (the agent finished its turn): `Stop`, `stop`, `agentStop`, `AfterAgent`, `afterAgentResponse`, `post_cascade_response`, `session.idle`, `turn_end`.
  - Failed (the turn ended with an error): `StopFailure`, `errorOccurred`, `session.error`, `on_error`.
  - Subagent start: `SubagentStart`, `subagentStart`, `subagent_start`.
  - Subagent stop: `SubagentStop`, `subagentStop`, `subagent_stop`.
  - Compact start: `PreCompact`, `preCompact`, `pre_compact`.
  - Compact end: `PostCompact`, `post_compact`.
- **SE2.2 Everything else.** The event `session.status` from the source `opencode` is Done when the payload's `status` is `idle`, and Activity otherwise. Every other event name is Activity: it proves the session is alive and changes nothing but what SE3 sets on every event.
- **SE2.3 Reading a text field.** A payload field counts only when it is text and not empty. Where a rule lists several field names, the first one that counts is used. A name with a dot, such as `tool_info.tool_name`, means a field inside an object.
- **SE2.4 Tool.** The tool's name is read from `tool_name`, `toolName`, `tool`, `tool_info.tool_name`. Its input is the first present of `tool_input`, `toolArgs`, `tool_args`, `tool_info`; an input that is text holding JSON is replaced by that JSON. When no tool name is given, the event name gives one: `beforeShellExecution`, `afterShellExecution`, `pre_run_command`, `post_run_command` are `Bash`; `beforeReadFile`, `pre_read_code`, `post_read_code` are `Read`; `afterFileEdit`, `pre_write_code`, `post_write_code` are `Edit`; `beforeMCPExecution`, `afterMCPExecution`, `pre_mcp_tool_use`, `post_mcp_tool_use` are `MCP`. In that case, when there is no input either, the input is built from `command` (or `tool_info.command_line`) and `file_path` (or `tool_info.file_path`).
- **SE2.5 Other fields.** The folder is read from `cwd`, `working_directory`, `workspaceDir`, `directory`, then the first entry of `workspace_roots`, then the envelope's `ctx.cwd`. The prompt, on a Prompt event only, is read from `prompt`, `user_prompt`, `userPrompt`, `tool_info.user_prompt`, `message`. The message is read from `last_assistant_message`, `message`, `text`, `response`, `prompt_response`, `reason`, `error`, `error.message`, `detail`, `title`. The transcript path is read from `transcript_path`, `transcriptPath`. The model is read from `model`, `model.id`, `model.display_name`.
- **SE2.6 Subagent fields.** A subagent is a helper agent that a session starts. The subagent's id is read from `agent_id`, `agentId`, `subagent_id`, `subagentId`; its kind (the agent's name for it, such as "Explore") from `agent_type`, `agentType`, `subagent_type`, `subagentType`. On a subagent start or stop event its task is read from `description`, `task`, `agent_description`. An event that carries a subagent id came from inside that subagent.
- **SE2.7 Kind of request.** A Permission event for the tool `AskUserQuestion` is a question, for `ExitPlanMode` a plan, and for any other tool an approval.
- **SE2.8 Changed kinds.** Two kinds are changed after SE2.1. A Done or Failed event that carries a subagent id is treated as a subagent stop: it ends the subagent, not the session's turn, and the session does not fail. A tool start from the source `cursor` whose envelope has `wait` true is treated as a Permission event when the setting `cursor_answers` is on; when it is off it stays a tool start and its bridge gets a pass-through answer at once (SE8.4).

## SE3. Identity and what every event sets

- **SE3.1 Session id.** The session id is read from the payload: `session_id`, `sessionId`, `conversation_id`, `trajectory_id`, `thread_id`, `tool_info.trajectory_id`. On a subagent start or stop event (by SE2.1) a parent id is looked for first: `parent_session_id`, `parentSessionId`, `parent_conversation_id`, `parentConversationId`. When the payload gives none, the id is `pid-` followed by `ctx.ppid`.
- **SE3.2 Key.** A session's key is the source, a colon and the session id, for example `claude:a1`. Events with the same key belong to the same session.
- **SE3.3 New session.** An event of any kind other than session end, with a key no real session has, adds a session in the Ready phase. Events never match a sample session (see Approvals AP3.3).
- **SE3.4 Session end.** A session end event removes the session with that key and gives a pass-through answer to every request it held, on the card or in the queue. It makes no sound. For a key no session has, it does nothing.
- **SE3.5 Last heard from.** Every event sets the session's "last heard from" time. So does an answer to its request (see Approvals AP2). A bridge connection closing does not.
- **SE3.6 Context kept.** The session keeps the `ctx` of an event when that `ctx` has a `tty` or any `env` entry, or when the session has no `ppid` yet. Otherwise it keeps the one it had.
- **SE3.7 Folder and model.** The session's folder and model are taken from the session's own events, not from events inside a subagent. One exception: while the session has no folder, a subagent's event may give it one.

## SE4. Project, worktree and title

- **SE4.1 Project.** When the session's folder changes, the app looks from that folder upwards for the nearest folder holding `.git`. When `.git` is a folder, the project is that folder's name and there is no worktree. When no folder holds `.git`, the project is the name of the session's folder.
- **SE4.2 Worktree.** When the nearest `.git` is a file whose text starts with `gitdir: ` and names a path containing `/.git/worktrees/`, the project is the name of the folder in front of `/.git/worktrees/` and the worktree is the name of the folder holding the file. A `.git` file of any other form gives that folder's name as the project and no worktree.
- **SE4.3 Title from the prompt.** While a session has no title, the text of a prompt the person sent (SE5.3) becomes its title.
- **SE4.4 Title from the transcript.** For the source `claude`, the title is also read from the transcript file the event names, when that is a plain file; a folder, a pipe or anything else is not opened. Only the last 256 KiB of the file are read, one JSON object per line, from the end backwards. A line of type `custom-title` with a non-blank `customTitle` is a name the person chose. A line of type `ai-title` with a non-blank `aiTitle` is a name the agent made up. The latest name the person chose is used; when there is none, the latest name the agent made up.
- **SE4.5 "Empty session".** An agent-made name that reads `Empty session` (whatever its capitals, ignoring spaces around it) is skipped, and the next earlier agent-made name is used instead.
- **SE4.6 Precedence.** A title has one of three origins, lowest first: prompt, agent, person. A title read from the transcript replaces the current one when its origin is the same or higher. A name the person chose is therefore never replaced by an agent-made one, and it stays when it is no longer found in the file.
- **SE4.7 When the transcript is read.** The transcript is read for a title on the session's own Prompt and Done events, and on its own tool start and tool end events when the title still comes from the prompt or when at least 10 seconds have passed since the last read. Events inside a subagent never cause a read.
- **SE4.8 Shown title.** The title a row shows is the title on one line (SE5.9), at most 70 characters. Without a title it is the project name; without that, the agent's display name, or the source id for an agent the app does not know.

## SE5. Phases

- **SE5.1 The phases.** A session is in exactly one phase: Ready (started, nothing asked yet), Thinking, Tool (running a tool), Subagents (its own turn is over and subagents it started still run), NeedsApproval, Question, PlanReview, Attention (waiting for the person, and only the agent's own window can answer), Compacting, Done, Failed. "Needs the person" means NeedsApproval, Question, PlanReview or Attention. "Working" means Thinking, Tool, Subagents or Compacting.
- **SE5.2 Session start.** A session start event sets Ready. It plays the sound `session_start` only when it added the session.
- **SE5.3 Prompt.** A Prompt event sets Thinking, clears the unread mark, the message and the tool line. When the prompt was sent by the person, it also becomes the session's last prompt, the list of finished subagents is emptied, the turn's clock starts again (SE10.1) and the sound `prompt_sent` plays.
- **SE5.4 Reports are not prompts.** A prompt is a report, not sent by the person, when its text starts with `<task-notification>`, `<agent-message` or `Another Claude session sent a message:`, after any leading spaces and any number of leading `<system-reminder>…</system-reminder>` blocks. A report sets Thinking and clears the unread mark, the message and the tool line, and nothing else: the last prompt, the finished subagents and the turn's clock stay, no sound plays, and it does not count as a turn change in SE8.3.
- **SE5.5 Tool events.** The session's own tool start sets Tool, sets the tool line (SE6.1) and clears the unread mark. Its own tool end or tool failure clears the tool line and sets Thinking.
- **SE5.6 Done.** A Done event sets Done and clears the tool line, unless SE7.7 leaves a subagent running. It is a "first finish" when the session was in a phase other than Done and Ready just before it, or when the event added the session. A first finish sets the unread mark, plays `finished` or `finished_long` (SE10.3) and emits the reveal-for-done effect (SE12.2). A Done event that is not a first finish does none of the three, so an agent that sends the event again for each part of its reply sounds once.
- **SE5.7 Failed.** A Failed event sets Failed, sets the status detail to the event's message, sets the unread mark, plays `error` and emits the reveal-for-done effect.
- **SE5.8 Notice.** A Notice event asks for permission when the payload's `notification_type` is `permission_prompt` or its message contains "permission" or "approval" in any capitals. When it does, the session has no request on its card and is not already in a phase that needs the person, the session moves to Attention with the message as its status detail, the sound `needs_you` plays and the reveal-for-attention effect is emitted. Otherwise, when `notification_type` is `idle_prompt` or the message contains "waiting for your input", the sound `reminder` plays and nothing else changes. Any other notice changes nothing.
- **SE5.9 One line.** Putting text "on one line, at most N characters" means: every run of spaces, tabs and line breaks becomes one space, and text longer than N characters is cut to its first N − 1 followed by `…`.
- **SE5.10 Compacting.** A compact start event remembers the phase the session was in (unless it is already Compacting) and sets Compacting. It plays the sound `compacting` only when the payload's `trigger` is `auto`. A compact end event sets the remembered phase again, except that a remembered working phase becomes the resting phase of SE8.5.
- **SE5.11 A request wins.** After every event, a session with a request on its card is in the phase of that request: NeedsApproval for an approval, Question for a question, PlanReview for a plan.
- **SE5.12 Status line.** The status text of each phase is: Ready `Ready`; Thinking `Thinking`; Tool the tool line; Subagents `Waiting for 1 subagent` or `Waiting for N subagents`; NeedsApproval `Needs your approval`; Question `Has a question for you`; PlanReview `Has a plan to review`; Attention the status detail on one line, at most 90 characters, or `Waiting for you` when there is none; Compacting `Tidying its memory`; Done `Finished`; Failed `Error: ` and the status detail on one line, at most 80 characters, or `Stopped with an error` when there is none. A sample session's status starts with `Sample · ` (see Approvals AP3.1).
- **SE5.13 List order.** The order in which sessions are listed is Panel PN4.1.

## SE6. Tool line and message

- **SE6.1 Tool line.** A tool start gives a verb and a detail from the tool's name and input. The tool line is the verb, a space and the detail on one line, at most 90 characters; with no detail it is the verb alone. A tool start that names no tool counts as the tool `tool`.
  - `Bash`, `shell`, `run_shell_command`, `local_shell`, `exec_command`: `Running` and the input's `command`, `cmd` or `command_line`.
  - `Read`, `read_file`, `NotebookRead`: `Reading` and the file name (the part after the last `/`) of `file_path`, `path` or `absolute_path`.
  - `Edit`, `MultiEdit`, `NotebookEdit`, `replace`, `apply_patch`: `Editing` and the file name of `file_path`, `path` or `notebook_path`.
  - `Write`, `write_file`: `Writing` and the file name of `file_path` or `path`.
  - `Glob`, `glob`, `LS`, `list_directory`: `Finding` and `pattern` or `path`.
  - `Grep`, `grep`, `search_file_content`: `Searching` and `pattern` or `query`.
  - `WebFetch`, `web_fetch`: `Fetching` and `url`.
  - `WebSearch`, `google_web_search`, `web_search`: `Searching the web` and `query`.
  - `Task`, `Agent`, `spawn_agent`: `Delegating` and `description`, `subagent_type` or `task`.
  - `Skill`: `Using skill` and `skill` or `name`.
  - `AskUserQuestion`: `Asking`. `ExitPlanMode` and `EnterPlanMode`: `Planning`. Neither has a detail.
  - Any other tool: `Using` and the tool's name. A name that starts with `mcp__` loses that start, and each further `__` becomes ` · `.
- **SE6.2 Message.** The message is the agent's last reply. A Done event sets it to the event's message (SE2.5). When the event has none, it is read from the transcript file the event names: in the last 256 KiB, the latest line of type `assistant` whose `message.content` is text, or a list whose `text` parts, joined by line breaks, are not blank. When neither gives a reply, the message the session had stays.
- **SE6.3 Message cleared.** A Prompt event, report or not, clears the message.

## SE7. Subagents

- **SE7.1 Two lists.** A session keeps its running subagents, oldest first, and the subagents that finished since the person's last prompt, oldest first. The finished list holds at most 50; the oldest goes when a 51st arrives.
- **SE7.2 Start.** A subagent start event adds a running subagent with the event's id, kind and task. With no id in the event the id is `auto-1`, `auto-2` and so on, counted per session. A session in Done moves to Subagents instead (SE7.12). Otherwise, when the session is neither working nor in need of the person, it moves to Thinking.
- **SE7.3 First heard of.** A tool event or a Permission event that carries a subagent id no running subagent has also adds that subagent, whether or not the request can be answered in the app (SE8.1, SE8.2). When a finished subagent has the id, that one moves back to the running list as the same subagent, with its start time set to now.
- **SE7.4 Named by the launch.** Each tool start for `Task`, `Agent` or `spawn_agent` is remembered as a launch: the input's `subagent_type`, and its `description` or else its `task`. At most 16 launches are kept; a prompt sent by the person clears them. A new subagent takes one launch off the list: the oldest whose kind equals its own (capitals ignored); failing that, the oldest launch with no kind, or the oldest launch of all when the subagent has no kind. When the subagent's own event gave no task, the launch's task becomes its task.
- **SE7.5 Activity.** A tool start inside a subagent sets that subagent's verb and detail (SE6.1) and clears the session's unread mark. A tool end or failure inside it clears the subagent's verb and detail. Neither changes the session's phase or tool line, except that on such a tool start a session in Ready moves to Thinking and a session in Done moves to Subagents (SE7.12). A subagent's activity text is: `Needs your approval` while it is waiting (SE7.10); `Thinking…` with no verb; `$ ` and the detail for the verb `Running` with a detail; otherwise the verb, a space and the detail. The detail is put on one line, at most 90 characters.
- **SE7.6 Stop.** A subagent stop event ends one running subagent: the one with the event's id; failing that, the oldest of the event's kind (capitals ignored); failing that, and only when the event has no id, the oldest. The subagent moves to the finished list with its end time. When none matches, nothing happens.
- **SE7.7 A turn that ends with subagents running.** A Done event settles which of the session's subagents go on after its turn. When its payload has a list `background_tasks`, each entry with `type` `subagent` or `teammate` (a subagent started with a name), `status` `running` and an id is a background subagent: it is added to the running list when not there, marked as running in the background, and its `description`, when not empty, becomes its task. A `teammate` entry whose id no running subagent has is not added when a running subagent is left that the list has not named: it stands for the oldest of those instead. Every running subagent the list does not name, by its id or this way, then moves to the finished list: the agent's list is the whole of what still runs, whatever else is on it. When the payload has no such list, every running subagent is taken to go on and is marked as running in the background. When at least one subagent is left running, the turn is not finished: the session moves to Subagents, its message becomes the event's message (empty when the event has none), its tool line is cleared, and no sound, unread mark or reveal follows.
- **SE7.8 The last one leaves.** When a session in Subagents has no running subagent left, by a stop event or by SE7.11, it moves to Done. No sound plays, the unread mark is not set and no reveal is emitted.
- **SE7.9 Name.** A subagent's name is its kind followed by its task in brackets, the task on one line, at most 60 characters; the task alone when it has no kind; the kind alone when it has no task; `Subagent` when it has neither.
- **SE7.10 Waiting.** A subagent is waiting while a request it sent is on the session's card or in its queue.
- **SE7.11 Silent subagents.** A running subagent that has not been heard from for 30 minutes is dropped from the running list without being added to the finished list. One that is waiting is never dropped. A subagent is heard from when it starts, on each of its tool and Permission events, and when a Done event lists it as running in the background. The check runs once a second.
- **SE7.12 At work after the turn.** A session whose turn is over is never Done while a subagent of its own is known to be at work. A subagent start, or a tool start or a Permission event from inside a subagent, that reaches a session in Done moves it to Subagents, as a turn that ended with subagents running; a Permission event then sets the phase as SE8 says. No sound plays. From then until the session's own next turn, each subagent such an event comes from is marked as running in the background, so that what it asks outlives the session's turns (SE8.3). A tool end from inside a subagent moves no session out of Done.

## SE8. Requests

How a request is shown and answered is in Approvals. This section covers only when a request is taken on and when events let it go.

- **SE8.1 Held.** A Permission event whose envelope has `wait` true, with the setting `native_approvals` off, becomes a request. It goes on the session's card when the card is free and otherwise to the end of the session's queue. Either way the sound `needs_you` plays and the reveal-for-attention effect is emitted. A request from inside a subagent carries that subagent's id and, for the card, its task on one line of at most 60 characters, or its name (SE7.9) when it has no task. From here see Approvals AP1, AP2 and AP4.
- **SE8.2 Pointed at.** A Permission event with `wait` false, or with `native_approvals` on, cannot be answered in the app. The session moves to Attention with the status detail `Waiting for approval: ` followed by the verb in small letters and the detail (SE6.1), the sound `needs_you` plays and the reveal-for-attention effect is emitted. The session remembers which subagent asked, if one did.
- **SE8.3 Settled elsewhere.** An event of any kind other than Permission, Notice and Activity lets go of the session's requests, on the card and in the queue, that it settles. It settles a request when it comes from whoever sent the request: the same subagent, or the session itself for a request the session sent. A subagent start or stop that carries no subagent id names nobody and settles nothing this way. It also settles a request when it is a turn change, unless the request came from a subagent running in the background. A turn change is a session start, a Prompt that is not a report, a Done or a Failed that is not a subagent stop by SE2.8. Each request let go gets a pass-through answer.
- **SE8.4 Never left hanging.** After any event whose envelope has `wait` true, when its connection is not held as a request on the session's card or in its queue, the bridge gets a pass-through answer at once.
- **SE8.5 After a request leaves.** When the request on the card leaves, by an answer, by SE8.3 or because its bridge connection closed, the next request in the queue goes on the card. With none queued, the tool line is cleared and the session moves to its resting phase: Subagents when its turn has ended with subagents still running (SE7.7), otherwise Thinking. The event that caused the change is then applied as usual. A closed connection also takes its request out of a queue.
- **SE8.6 Leaving Attention.** A session that SE8.2 moved to Attention for a subagent goes to its resting phase on the next event from that subagent, other than a Permission, Notice or Activity event. A session in Attention on its own account leaves it by the ordinary rules of SE5.
- **SE8.7 Reviewed by the agent.** A Permission event whose context has `auto_review` true is decided by the agent's own reviewer, not by the person. It makes no request, moves the session to no other phase, plays no sound and opens nothing. It counts as word from the session, and from the subagent it carries. SE8.1 and SE8.2 do not apply to it.

## SE9. Unread

- **SE9.1 Set.** The unread mark means a session finished or failed and has not been looked at. The model sets it on a first finish (SE5.6) and on every Failed event.
- **SE9.2 Cleared.** The model clears it on a Prompt event, report or not, on the session's own tool start and on a tool start inside one of its subagents. The panel clears it when the person looks at the session; that is not part of this spec.

## SE10. Long tasks

- **SE10.1 The turn's clock.** A turn's clock starts at the first event after which the session is working, when it is not already running. A prompt sent by the person starts it again. A Done event that finishes the turn (not SE7.7) and a Failed event stop it. A report, and a session moving to Done by SE7.8, leave it running.
- **SE10.2 Worked time.** The worked time of a turn is the time on its clock less the time the session spent, during that turn, in a phase that needs the person.
- **SE10.3 Long.** A turn is long when its worked time is more than the setting `long_task_minutes` in minutes. The setting's default is 2, and a value of 0 counts as 1. A first finish of a long turn plays `finished_long` in place of `finished`, and sets the session's long mark to whether that turn was long. A Done event that is not a first finish leaves the mark as it is.

## SE11. Stalled, and forgetting

- **SE11.1 Stalled.** A session is stalled when it is working, has no request on its card, and has not been heard from (SE3.5) for at least the setting `stall_minutes` in minutes. The default is 5; 0 means never. Stalled is worked out when asked for and is not a phase: the next event ends it.
- **SE11.2 Forgetting.** Once a second, every session with no request on its card that has not been heard from for at least the setting `idle_cleanup_minutes` in minutes is removed from the list. The default is 120; 0 means never. A session with a request on its card is never removed this way, and neither is a sample session.

## SE12. Effects

- **SE12.1 Sounds.** The model asks for a sound by name and decides nothing about how it is played. The names and when each is asked for: `session_start` (SE5.2), `prompt_sent` (SE5.3), `needs_you` (SE5.8, SE8.1, SE8.2), `reminder` (SE5.8), `finished` and `finished_long` (SE5.6, SE10.3), `error` (SE5.7), `compacting` (SE5.10).
- **SE12.2 Reveal.** The model emits two reveal effects, each carrying the session's key: reveal-for-attention, which asks the panel to open because the person is needed (SE5.8, SE8.1, SE8.2), and reveal-for-done, which asks it to open briefly because a turn ended (SE5.6, SE5.7).
- **SE12.3 Replies.** The third effect is an answer to a waiting bridge. The model emits it only as the pass-through answers of SE3.4, SE8.3 and SE8.4.

## SE13. Sample sessions

- **SE13.1 Built from events.** Sample sessions are made by applying made-up envelopes through the same rules as real events, with the default settings, and then marking every resulting session as a sample. Everything else about them is in Approvals AP3.

## SE14. Finish line

**Must do:**

- A prompt, a tool start, a tool end and a Done move one session through Thinking, Tool, Thinking and Done, and the Done sets the unread mark once.
- A Cursor `beforeShellExecution` with `cursor_answers` off gets a pass-through answer at once and leaves no request.
- A Permission event with `native_approvals` on gets a pass-through answer and puts the session in Attention.
- Subagents are listed with their kind, their task from the launch and what they are doing; subagents without ids are counted in and out.
- A Done whose `background_tasks` lists a running subagent leaves the session in Subagents with no sound; the last subagent stopping moves it to Done.
- A Done whose `background_tasks` lists a running `teammate` leaves the session in Subagents, under the id of the running subagent it stands for; a list with only a shell does not.
- A Done whose `background_tasks` does not name a running subagent, empty or holding only a shell, moves that subagent to the finished list.
- A Done with no `background_tasks` while a subagent runs leaves the session in Subagents; that subagent stopping moves it to Done.
- A subagent start, or a tool start inside a subagent, moves a session in Done to Subagents with no sound; a tool end does not. A request from such a subagent stays on the card through the person's next prompt.
- A request from a background subagent stays on the card through the session's own Done.
- A request stays on the card through events from other subagents, and a second request waits behind it.
- A session pointed at for one subagent's request stays in Attention through a tool end from another subagent, and goes to its resting phase on a tool end from the one that asked.
- A turn of 100 seconds plays `finished`; one of 130 seconds plays `finished_long`; with `long_task_minutes` 10 a turn of 200 seconds plays `finished`; time spent waiting for the person is not counted.
- A prompt that starts with `<task-notification>`, alone or after a `<system-reminder>` block, plays no sound and keeps the last prompt and the finished subagents.
- A subagent's folder and model do not replace the session's.
- An agent-made title replaces the first prompt; `Empty session` does not; a title the person chose replaces both and stays.
- A named session's transcript is not read again on a tool event 3 seconds after the last read, and is read on one 11 seconds after.
- In a repository the project is the repository's folder; in a worktree the worktree is named as well.
- A Done session with the unread mark is listed above a working one.
- A quiet session is removed after `idle_cleanup_minutes`, and a session with a request on its card is not.
- The full test suite passes.

**May miss:**

- Titles are read from the transcript only for the source `claude`. Other agents keep their first prompt as the title.
- A title or reply that lies more than 256 KiB before the end of the transcript is not found.
- A long command and a hung one look the same: both are stalled once the session has been quiet for the set time.
- A subagent dropped for silence does not appear in the finished list.
- The envelope's `v` is carried but not checked.
