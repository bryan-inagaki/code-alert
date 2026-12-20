# code-alert

A panel at the top of the screen that shows what your coding agents are doing.

## Layout

- `app/` is the Rust core, a library with no drawing in it: the sessions, the
  socket the agents report to, the hook installer, and `engine.rs`, which
  decides what the panel shows and applies every guard on an answer. `ffi.rs`
  offers the engine as a few C calls that take and return JSON. The
  `code-alert-bridge` helper that agents' hooks run is built here too.
  `update.rs` holds the look for a newer version and the fixed addresses for
  an install.
- `mac/` is the app: a Swift package (AppKit panel, SwiftUI views) that links
  the Rust library and Sparkle. It draws what the engine's snapshot says and
  sends back what was clicked; it makes no decisions about answers.
  `Updater.swift` drives Sparkle on the engine's word and decides nothing.
- `docs/temper/specs/` says what the app must do, one file per area, with
  numbered rules. Change the spec with the code.

## Build, run, test

- Native app: `sh mac/scripts/build.sh` builds `mac/dist/Code Alert.app`
  (`--no-app` stops at `mac/.build/release/code-alert`).
- Rust tests: `cd app && cargo test`. The bridge tests open a socket, which a
  sandboxed shell refuses.
- Pictures without touching the desktop or real files:
  `mac/.build/release/code-alert --screenshot FILE [--demo asks|cut|calm|busy|solo|empty|sound-choose|news-own_sounds] [--closed]`
  and `--settings-shot FILE [--tab agents|panel|sounds|shortcuts|about]`.
- A recording of the real panel, for the README's film (test builds only):
  `sh docs/video/record/run.sh`, then `sh docs/video/record/encode.sh`. It runs
  the real engine and views in a throwaway home folder and saves frames; see
  `mac/Sources/CodeAlert/Film.swift`. The film itself is the HyperFrames project
  in `docs/video/`.
- A live run that touches nothing real: set `HOME` to a throwaway folder.
  `CODE_ALERT_DEBUG=1` logs what the panel does; `CODE_ALERT_EXIT_AFTER=N`
  quits after N seconds.
- The build script also builds the `code-alert-bridge` helper and puts it in
  the app beside the main program; the app installs it for the agents' hooks.
- The build fetches the Sparkle package (one exact version, in `Package.swift`
  and `Package.resolved`) and copies `Sparkle.framework` into the app.
  `sh mac/scripts/release.sh` turns the notarised zip into the signed
  `appcast.xml`; it publishes nothing. It signs with the update key in the
  releaser's Keychain; the public half is `mac/scripts/update-key.pub`.
- Checks on GitHub: `.github/workflows/ci.yml` runs the Rust tests on Linux and
  the tests and a full build on a Mac, for every pull request and for `main`.
  `main` takes changes only through a pull request whose `CI passed` check is
  green. The workflows hold no secret and publish nothing; keep it that way.
- Before a release: `sh mac/scripts/preflight.sh` says whether `main` is ready
  (on `main`, nothing uncommitted, level with GitHub, no tag yet, `CI passed`
  green, the version's milestone empty, nothing released today). It changes
  nothing. `--urgent` is for a fix that cannot wait for tomorrow.
- A merge is not a release. Changes merge to `main` as they are finished, and
  a release is whatever `main` holds when it is made: at most one a day, on no
  fixed day (Shell MA15.10). Put every pull request in the GitHub milestone
  `Next release`, and label it `feature` or `bug` so the release's notes can
  be drafted from it (`.github/release.yml`). A new issue goes in the
  milestone `Backlog`; it moves to `Next release` when work on it starts, so
  `Next release` holds only what will ship. Do not raise
  the version in `app/Cargo.toml` in a pull request that does anything else:
  it is raised once, in its own pull request, when a release is made, and
  `Next release` is renamed to that version then.
- `sh mac/scripts/ship.sh VERSION` runs the release from the build to a draft on GitHub, asking
  before each step that cannot be taken back, and never publishes. Agents do not run it; it
  refuses to run outside a terminal or inside an agent.
- The release build is `sh mac/scripts/release-build.sh`, with the releaser's own values in
  `mac/release.local` (ignored by git; never commit it or copy its values into the repo).
- The steps of a release, in order, are in `docs/releasing.md`. The maintainer
  makes every release; an agent may prepare one (the version pull request, the
  drafted notes) but does not publish it.
- A pull request that must not ship in the next release is opened as a draft,
  and stays one until it may.
- The maintainer approves every merge. An agent opens the pull request and
  gets its checks green, then stops: it does not merge, and does not turn on
  auto-merge, unless the maintainer has said to for that pull request.
- `swift build` by itself only links after the Rust library has been built
  (the script does both), and it needs to write outside what a sandboxed
  shell allows.

## Conventions

- Every decision about an answer lives in Rust (`engine.rs`, `model.rs`,
  `respond.rs`). The Swift side reports where cards are on screen and what
  was clicked, and draws the snapshot it gets back. Do not move a guard into
  Swift, and do not let Swift send an answer the engine has not checked.
- The panel must never make Code Alert the active app or keep the keyboard.
  It is a non-activating panel; only a text box takes the keyboard, and it is
  handed back when the panel closes.
- Use what macOS offers in public (panel levels, tracking areas,
  notifications) before polling or private calls. The panel's level is set
  after `isFloatingPanel`, which would otherwise reset it to below the menu bar.
- Hooks for testing (self-clicks, self-pressed shortcuts) go inside
  `#if DEBUG`, never behind an environment variable alone: one that can
  answer an approval must not exist in a release build.
- Values a session reports (pane ids, server addresses) are checked before
  they are passed to another program, and the program to run is never taken
  from them. See `jump.rs`.
- The app's look is its own. Do not copy another app's icons or layout.
- The app asks the network for two things (`update.rs`; Settings spec ST8). The
  look for a newer version: a fixed address, nothing sent with it, and nothing
  from the answer used but a version number. And, only after a click on
  Install, the feed (`appcast.xml`) and the archive, from this project's GitHub
  releases. Nothing about the person, their sessions or their Mac is sent with
  either. Do not add another request.
- The engine gives every go-ahead for an install (`update_install`,
  `fetch_update`, `download_update`, `relaunch_update`, `cancel_update`).
  `Updater.swift` does what the snapshot says and reports back; it never looks
  for a version by itself, shows no window, and does not start in a picture, a
  recording or a demo. The update key's private half is never in the repo.
- A new feature worth showing gets a page in "What's new", in the change that adds it: its name at
  the front of `FEATURES` (`whats_new.rs`), its words and its example in `WhatsNew.swift` (Panel
  PN16). A fix does not.

## Setup notes

- When scaffolding a framework into this repo (e.g. `create-next-app`),
  scaffold into a temporary folder and copy the files in. **Merge** the
  framework's `.gitignore` into the existing one instead of replacing it, and
  keep this file: fold any agent guidance the framework generates into it.
