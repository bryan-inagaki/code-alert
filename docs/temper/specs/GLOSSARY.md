# Glossary

Each project term, defined once. A rule that needs more detail gives it where the term is used.

## Agents and the bridge

- **Agent:** a coding tool that can run a command of the app's at set moments, such as Claude Code or Codex.
- **Source:** the id of the agent an event came from.
- **Hook:** a command an agent runs at a set moment, such as before a tool call.
- **Hook entry:** one item in an agent's settings that tells it to run a hook. It is the app's own when its command contains `.code-alert/bin/code-alert-bridge`.
- **Detected:** an agent whose detection folder exists in the home folder.
- **Target:** the file or folder that holds an agent's hooks.
- **Connect, disconnect:** add the app's hook entries to an agent's target; take them out again.
- **Status:** where an agent's hook entries stand: missing, installed, partial or broken.
- **Managed agent:** an agent connected through the app and not since disconnected. Only these are put back automatically.
- **Checked:** an agent whose hook entries were tried against a real install of it.
- **Support folder:** `~/.code-alert`, where the app keeps its launcher, socket, backups and settings.
- **Launcher:** the shell script at `~/.code-alert/bin/code-alert-bridge` that every hook entry runs. It exits 0 at once when the app's socket is absent.
- **Bridge helper:** the program `code-alert-bridge` that the launcher starts. It sends the agent's hook message to the app and, for some events, waits for the answer.
- **Envelope:** the one line of JSON the bridge helper sends the app for one agent event: source, event name, payload, context and whether it waits for an answer.
- **Reply:** the one line of JSON the app sends back to a waiting bridge helper: text to print and an exit code.
- **Connection number:** the number the app gives each bridge connection; it identifies one request.
- **Pass-through answer:** an empty answer to a waiting bridge helper; the agent then shows its own prompt.

## Sessions

- **Session:** one run of an agent that the app lists.
- **Session key:** the source, a colon and the session id; what makes two events belong to the same session.
- **Kind:** the common meaning the app gives an agent's event, such as Prompt, Tool start, Permission or Done.
- **Phase:** the one state a session is in: Ready, Thinking, Tool, Subagents, NeedsApproval, Question, PlanReview, Attention, Compacting, Done or Failed.
- **Working:** in the phase Thinking, Tool, Subagents or Compacting.
- **Needs the person:** in the phase NeedsApproval, Question, PlanReview or Attention.
- **Attention:** the phase of a session that waits for the person where only the agent's own window can answer.
- **Resting phase:** what a session returns to when nobody is asked anything: Subagents when its turn ended with subagents running, otherwise Thinking.
- **Turn:** the work from one prompt sent by the person to the Done or Failed event that ends it.
- **Worked time:** the length of a turn less the time it spent waiting for the person.
- **Long task:** a turn whose worked time is more than the setting `long_task_minutes`.
- **First finish:** a Done event that arrives while the session was neither Done nor Ready, or that added the session.
- **Unread:** the mark on a session that finished or failed and has not been looked at.
- **Seen:** no longer unread.
- **Stalled:** working, with no request on the card, and not heard from for the setting `stall_minutes`.
- **Title:** the name a session shows: its first prompt, or the name read from the agent's transcript.
- **Worktree:** the git worktree a session works in, when that is not the project's main folder.
- **Tool line:** the verb and detail that say which tool a session or subagent is running.
- **Subagent:** a helper agent that a session starts; it is listed under that session.
- **Background subagent:** a subagent the agent lists as still running when the session's own turn ends.
- **Launch:** a remembered "start a subagent" tool call, used to name the subagent that starts next.
- **Report:** a prompt the agent gets that the person did not type: a subagent's result or a message from another session.
- **Sample session:** a made-up session with no agent behind it, added by "Show samples" in Settings or by the `--samples` launch option.

## Requests

- **Request:** a thing an agent is held on until the person answers: an approval, a question or a plan.
- **Queue:** the requests of a session that wait behind the one on its card.
- **Card:** the part of a session's row that shows its current request and the buttons that answer it.
- **Answering part:** the part of a card whose place the app reports to the engine: the text box down to the buttons, or the whole card for a question.
- **On screen:** a card whose text box and buttons the person can see in full, with the panel fully open.
- **Fully open:** the panel from 0.33 seconds after it opened until it starts to close.
- **Shortcut target:** the one card the Allow and Deny shortcuts may act on.
- **Working folder:** the folder a request names as its own, or else the folder its bridge helper was started in.
- **Suggestion:** a permission change an agent offers to have remembered, sent along with its request.

## The panel

- **Engine:** the Rust library in `app/` that holds the sessions and decides what the panel shows and whether an answer takes effect.
- **Snapshot:** the engine's full description of what should be on screen, returned by every update.
- **Action:** one thing the person did (a click, a shortcut, a changed setting), sent to the engine.
- **Live:** the engine running for real, as opposed to a demo, which reads, writes and plays nothing.
- **Panel:** Code Alert's one floating window at the top of the screen; closed it is the pill, open it is the list of sessions.
- **Pill:** the closed panel: a strip level with the menu bar, with a fixed side on each side of its middle.
- **Top row:** the open panel's first line: the summary and the sound, settings and quit buttons.
- **List:** the scrolling part of the open panel that holds the session rows.
- **Row:** one session's entry in the list, either a full card or one line.
- **Full card:** a row that shows its prompt, the line under its title and its subagent list.
- **Wants a look:** needs the person, or failed, or done and unread, or stalled.
- **Wave:** the small animated mark that shows a session's state.
- **Mark:** one wave on the right of the pill, standing for one session or for several that share it.
- **Shared mark:** the grey wave with a number that stands for every session without a mark of its own.
- **Tint:** the one of eight colours a session's wave is drawn in while it works; its subagents are drawn in it too.
- **Badge:** the small rounded square that names an agent, by its mark or by two letters.
- **Hold:** a time during which the open panel is not closed by the pointer leaving.
- **Looked at:** an open panel the person opened by hover or by hand, or that has had the pointer in it.
- **Ears:** the two curves that join the panel's shape to the top edge of the screen.
- **Picture run:** a launch with `--screenshot` or `--settings-shot`: a demo engine, one PNG, nothing on the desktop.

## Going to a session

- **Place:** where a session runs (a terminal tab, a multiplexer pane, an editor window or T3 Code), worked out from what its bridge helper reported.
- **Tag:** a short label on a session's row, such as the agent's name or the name of its place.
- **Jump:** bringing the place a session runs to the front.
- **Bundle id:** the name macOS knows an app by, such as `com.apple.Terminal`.
- **Editor:** VS Code, Zed, Cursor or a JetBrains app, which a jump opens on the session's folder.
- **Rex pane:** a pane in Rex, which Rex calls a block; a Rex tab is what Rex calls a window.
- **Rex id:** a kind (`block`, `session`, `window`, `client`), a colon, then 1 to 64 hexadecimal digits or `-`.

## Settings and sounds

- **Moment:** a named occasion a sound can be chosen for, such as `needs_you` or `finished`.
- **Quiet hours:** a daily range of local time in which no moment plays a sound.
- **Reminder:** the one extra sound for a request that has sat on its card for the setting `reminder_minutes`.
- **Global shortcut:** a key combination that works from any app.

## Setup

- **Setup:** the five steps the panel walks a person through on a first launch, or when they ask for it again (Panel PN14).
- **Step:** one of setup's five screens in the open panel: welcome, connect, sounds, behaviour, tour.
- **Tour:** the last step, in which the engine moves one sample session through working, asking and done.
- **Aside:** setup shown as one line above the list while a real request waits on a card.
- **Kept:** an open panel that setup holds open because it was opened on purpose (Panel PN14.11).

## Updates

- **Look:** one request for the number of the latest released version (Settings ST8).
- **News:** a newer version that is known, until an answer says otherwise.
- **Update notice:** the box at the bottom of the open panel that names a newer version, with `Later` and `Install` or `Get it`, and while a version is being installed its progress. It is not a card.
- **Updater:** the Sparkle framework inside the app, used only to fetch, check and put in place a version the person asked to install (Settings ST8.9).
- **Feed:** `appcast.xml`, the file attached to a release that names its version and its archive's address, length and signature, and is itself signed with the update key (Settings ST8.15).
- **Update key:** the key pair that signs archives and the feed; its public half is built into the app, its private half stays with the person who releases.
