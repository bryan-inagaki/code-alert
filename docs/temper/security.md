# Security

Read from the base branch, so a change cannot relax its own rules. Edit or accept this seed.

## Sensitive paths

A change touching these triggers the security pass and is flagged on the PR.

- `**/auth/**`, `**/session*/**`
- `**/api/**`, `**/routes/**`, `**/handlers/**`
- `**/templates/**`, `**/*.html`, `**/logging/**`
- `**/secrets/**`, `**/crypto/**`, `.env.example`
- `**/payments/**`, `**/billing/**`
- `.github/**`, `.gitlab-ci.yml`, `AGENTS.md`, `CLAUDE.md`, `.codex/**`
- `app/Cargo.toml`, `app/Cargo.lock`
- `app/src/installer.rs` (writes hook entries into the agents' own settings files)
- `app/src/server.rs`, `app/src/proto.rs`, `app/src/bin/bridge.rs` (the local socket and what crosses it)
- `app/src/respond.rs` (the allow/deny answer sent back to an agent)
- `app/src/engine.rs`, `app/src/ffi.rs` (the guards on an answer, and the calls the native app reaches them through)
- `app/src/jump.rs` (runs other programs with values a session reported)
- `mac/Sources/CodeAlert/AppModel.swift` (what the native app reports about cards on screen)
- `mac/scripts/**`, `mac/Package.swift` (build and sign the native app)
- `app/scripts/**` (builds and signs the app bundle)
- `package.json`, `package-lock.json`, `pyproject.toml`, `requirements*.txt`, `Cargo.toml`, `go.mod`

## Approval classes

Kinds of change flagged at the PR. Never a stop.

- migrations
- CI files
- new dependencies
- permission or auth rules

## Precedents

Confirmed security fixes and "intended" notes for false alarms.

- **Sample sessions shared connection numbers with real ones** (fixed, run 20261217-approval-gaps-e102). Answering a sample card could reply to a real agent. Samples are now marked and nothing is ever sent for them.
- **An answer followed the card, not the request** (fixed, same run). The Allow shortcut, or a double click, could approve a request that had just taken another's place, in the same session or as another session's card slid up. Every answer now names its request, and a go-ahead needs that card on screen and still for 1 second.
- **The approval card hid part of the action** (fixed, same run). Edits were cut to six lines and Write showed no content. The card now shows the whole action, marks hidden characters, and holds Allow until long text is scrolled to the end.
- **"Always allow" sent every rule the agent suggested, unseen** (fixed, same run). It now lists them and sends only the ticked entries; broad ones start unticked.
- **Intended:** after a request leaves a card, cards below it wait 1 second again before an allow works. This is the guard above, not a bug.
- **A test hook could click the panel in a release build** (fixed before merge, native app). An environment variable made the app click its own panel, which could have pressed Allow with nobody there. Test hooks that can answer are now compiled only into test builds.
- **Intended:** jumping to a session runs `rex`, `tmux`, `kitty`, `wezterm`, `osascript` or `open` with ids the session reported. Rex ids are checked for their shape, the `rex` program is never taken from the report, and only a server on this Mac's socket is named to it.
- **A setup step took a card's place under the pointer** (fixed, run 20261218-guided-setup-9222). After a real request was answered, the connect step came back where the card had been, and a second or late click could land on Connect and write hook entries. For 1 second after setup returns from aside the engine now ignores the step's connect and move actions (Panel PN14.13). The step's own switches are not held: they change only the app's settings.
