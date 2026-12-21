# specs: index

What Code Alert must do, one file per area. Each rule has a number (`AP2.3`, `PN2.6`); cite it in code reviews and commit messages. Change the spec in the same change as the code.

| Spec (prefix) | Owns (rules) | Owns (paths) |
|---|---|---|
| [agents](agents.md) (AG) | Which coding agents are supported; the files the app keeps; the launcher and bridge helper; the socket protocol; adding, checking and removing hook entries | `app/src/agents.rs`, `app/src/installer.rs`, `app/src/bin/bridge.rs`, `app/src/shared_server.rs`, `app/src/codex_review.rs`, `app/src/proto.rs`, `app/src/server.rs`, `app/src/paths.rs`, `app/tests/bridge.rs` |
| [sessions](sessions.md) (SE) | How an agent's events become sessions: event kinds, session keys, phases, titles, subagents, unread, stalled, long tasks, forgetting, effects | `app/src/model.rs`, `app/src/normalize.rs` |
| [approvals](approvals.md) (AP) | How a held request is shown, answered and tied to the agent that asked; sample sessions; remembered rules | `app/src/respond.rs`, `mac/Sources/CodeAlert/Cards.swift` |
| [panel](panel.md) (PN) | What the engine decides the panel shows: the snapshot, the closed pill, opening and closing, the list and its rows, colours, the wave, the subagent list, when finished work counts as seen | `app/src/engine.rs`, `app/src/present.rs`, `app/src/wave.rs`, `app/src/palette.rs` |
| [jump](jump.md) (JP) | Naming the place a session runs and bringing it to the front | `app/src/jump.rs` |
| [settings](settings.md) (ST) | The settings file and every setting; sounds, moments and reminders; global shortcuts; the Settings window; looking for a newer version | `app/src/settings.rs`, `app/src/update.rs`, `app/src/sound.rs`, `app/scripts/make-sounds.py`, `app/assets/sounds/`, `mac/Sources/CodeAlert/SettingsView.swift`, `mac/Sources/CodeAlert/Hotkeys.swift` |
| [shell](shell.md) (MA) | The Mac app: its boundary with the engine, the panel window, the keyboard, what it draws, launch options, test hooks, the build | `mac/Sources/CodeAlert/`, `!mac/Sources/CodeAlert/Cards.swift`, `!mac/Sources/CodeAlert/SettingsView.swift`, `!mac/Sources/CodeAlert/Hotkeys.swift`, `mac/Sources/CCodeAlert/`, `mac/Package.swift`, `mac/scripts/build.sh`, `app/src/ffi.rs` |

Read in this order to follow an event through the app: agents, sessions, approvals, panel, shell.

Terms: [GLOSSARY](GLOSSARY.md).
