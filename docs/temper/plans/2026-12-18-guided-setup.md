# Plan: Guided setup in the panel

## Task 1: Setup runs, moves between steps and finishes

- **Goal:** The engine runs a five-step setup in place of the old offer to connect: it starts on a first launch by a person, moves with next, back and skip, can be asked for again, and only finishing or skipping sets `onboarded`.
- **Spec:** [panel#PN14] (PN14.1 to PN14.4, PN14.9, PN14.10), [panel#PN1], [panel#PN2], [panel#PN3] (PN3.2, PN3.10), [panel#PN11], [settings#ST2], [agents#AG11], [shell#MA1] (the action names the engine accepts), [sessions#SE5]; finish line in [panel#PN14].
- **Files:** `app/src/engine.rs`, `app/src/settings.rs`
- **Tests:** A live engine started with `greet` and `onboarded` false has `setup` in its snapshot at `welcome`, number 1 of 5, with no agent found and with two found. The same without `greet` (a recording) has no `setup`. With `onboarded` true there is no `setup`. `setup_next` four times reaches `tour`; a fifth sets `onboarded`, saves, and removes `setup`. `setup_back` on `welcome` does nothing; on `connect` returns to `welcome`. `setup_skip` from each step sets `onboarded` and ends setup. Each of the three is ignored when setup is not running. `setup_again` with `onboarded` true starts at `welcome`, opens the panel and leaves `onboarded` true; finishing then leaves it true. `setup_again` in a demo engine and in a live one without `greet` does nothing. `connect {id}` and `connect_all` during setup leave `onboarded` false and setup running; a connect when setup is not running sets `onboarded` as before. While setup runs: `has_content` is true with no session; the pill is never hidden with `hide_when_idle` on; with no session the pill says `Code Alert` and `Set up` at full width; with a session listed the pill is the session's. With setup not running and no session the snapshot has `empty` with `connect` false and the resting pill. The actions `set_up_agents` and `skip_set_up` are no longer accepted. A new engine after a quit with `onboarded` false starts at `welcome` again.
- **Acceptance:**
  ```
  cd app && cargo test
  ```
- **Tier:** complex: it replaces the first-run path every later task builds on, and a mistake shows setup to people already set up.
- **Depends:** none

## Task 2: The connect, sounds and behaviour steps carry their data

- **Goal:** Each of the three middle steps carries what it needs to be drawn: the agents with status and note, the four moments with their sounds and meanings, and the two opening switches.
- **Spec:** [panel#PN14] (PN14.5, PN14.6), [settings#ST3] (ST3.1, ST3.7); finish line in [panel#PN14].
- **Files:** `app/src/engine.rs`, `app/src/settings.rs`, `app/src/sound.rs`
- **Tests:** At `connect` with two agents found and unconnected, the step lists both in Settings order with status `missing` and no note; after `connect {id}` for one, that row is `installed` with the note `Connected. Restart sessions that are already running so they pick it up.` and the other is unchanged. A connect that fails (a settings file that cannot be parsed) leaves the row `broken` with its note; a connect whose status does not change still shows its note. With no agent found the list is empty and the step carries the names of every supported agent. `setup_next` works with nothing connected. At `sounds` the step lists `needs_you`, `finished`, `finished_long`, `error` in that order, each with its label, the sound set for it, and the meaning from ST3.7 when the sound is one of the app's own: exactly the four sentences of ST3.7 for the default sounds. A moment set to a macOS sound or to `Off` has no meaning. The step carries `sounds_on` and `volume`, and both change through `set_settings`. `test_sound` from the step asks for the sound with sounds switched off. At `behaviour` the step carries `expand_for_attention` and `expand_when_done`, and each changes through `set_settings`.
- **Acceptance:**
  ```
  cd app && cargo test
  ```
- **Tier:** standard: step data built from parts that already exist, with a clear test path.
- **Depends:** 1

## Task 3: The tour drives a sample session and steps aside for real requests

- **Goal:** The tour step adds one sample session and moves it through working, asking, done and end with captions and sounds; setup steps aside while a real request waits.
- **Spec:** [panel#PN14] (PN14.7, PN14.8), [panel#PN10], [settings#ST5], [approvals#AP3]; finish line in [panel#PN14].
- **Files:** `app/src/engine.rs`, `app/src/model.rs`
- **Tests:** Entering `tour` adds one sample session named `Sample task`, removes any other samples, and the step's part is `working` with its caption. With the panel open, after 4 seconds the part is `asks`, the session has an approval for `npm test` on its card, and the `needs_you` sound is asked for once. Allow, deny, allow always and pass through on that card each move the part to `done` at once with the `finished` sound, and no reply is produced for any connection. With no answer, after 20 seconds of open time the request is off the card and the part is `done`. After 4 more seconds the part is `end` and the session is still listed as finished. With sounds switched off or in quiet hours neither sound is asked for. With the panel closed during `working` for 30 seconds the part is still `working` when it opens; closed during `asks` for 60 seconds it is still `asks`. `next_wake_ms` is no later than the end of the current timed part while the panel is open. With `reminder_minutes` 1 and the tour at `asks` for more than a minute no `reminder` sound is asked for, while a real request still gets one. A real request arriving at any step makes `aside` true and the step unchanged; when it is answered `aside` is false. A real request arriving while the tour is at `asks` takes the tour's request off its card with no sound and puts the part back at the start of `working`; only the real request is then the target of the allow and deny shortcuts; when aside ends, `working` runs 4 seconds and `asks` follows. No time passes for the tour while aside. "Show samples", "Clear samples" and removing the tour's row each leave the tour at `end` with no session. `setup_back` from `tour`, `setup_skip` and finishing each remove the tour's session. No real session's state changes at any point of the tour.
- **Acceptance:**
  ```
  cd app && cargo test
  ```
- **Tier:** complex: a scripted session inside the approval path, where a mistake answers or hides a real request.
- **Depends:** 2

## Task 4: The panel is kept open for setup

- **Goal:** A panel opened on purpose for setup stays open until the person closes it; one opened by hover or by itself closes the ordinary way; the tour's own session can be clicked without closing the panel.
- **Spec:** [panel#PN14] (PN14.11), [panel#PN3] (PN3.1, PN3.6, PN3.8, PN3.12), [panel#PN9], [jump#JP3]; finish line in [panel#PN14].
- **Files:** `app/src/engine.rs`
- **Tests:** Launch with setup running: with the pointer away for 60 seconds the panel is still open (no 4 second hold applies). A click on the pill closes it; the step is kept; the pill says `Set up`; opening it by a click shows the same step and it is kept open again. Escape and the toggle shortcut close a kept panel. `setup_again` opens a kept panel. A panel opened by hover while setup runs closes 350 milliseconds after the pointer leaves, as without setup; pressing `setup_next` or `setup_back` in it makes it kept. A panel opened for a finished task while setup runs closes after its hold. A kept panel when a real request arrives with `expand_for_attention` on stays open while the request waits, and stays open after it is answered with the pointer away. A kept panel while aside with `expand_for_attention` off follows the rules of a panel opened by hand. Going to a real session, or to a sample that is not the tour's, closes a kept panel. Going to the tour's session by a click on its row, by the jump shortcut and by passing its card to the terminal each mark it seen and leave the panel open, kept or not. Finishing or skipping setup closes the panel at once. Launch with `onboarded` true: the panel is held 4 seconds and closes as before.
- **Acceptance:**
  ```
  cd app && cargo test
  ```
- **Tier:** complex: it changes when the panel closes, the rule every other part of the app leans on.
- **Depends:** 3

## Task 5: Pictures of each step

- **Goal:** A demo engine can show setup at each step, so every step can be pictured without touching the desktop or any file.
- **Spec:** [panel#PN14] (PN14.12), [panel#PN13]; finish line in [panel#PN14].
- **Files:** `app/src/engine.rs`
- **Tests:** A demo engine started with each of `setup-welcome`, `setup-connect`, `setup-sounds`, `setup-behaviour`, `setup-tour` has `setup` in its snapshot at that step and the panel open. `setup-connect` lists two agents as found and not connected. `setup-tour` has the tour's session and no other, at `asks` with the request on its card. No file is read or written and no sound is asked for. The older demo names (`asks`, `calm`, `busy`, `solo`, `empty`, and any other name) give what they gave before.
- **Acceptance:**
  ```
  cd app && cargo test
  ```
- **Tier:** standard: fixed made-up states behind names, with a clear test path.
- **Depends:** 4

## Task 6: Draw the steps in the panel and add "Show Setup Again"

- **Goal:** The Swift app draws each step from the snapshot, sends the setup actions, shows the one line when setup is aside, and offers "Show Setup Again" in Settings; the old offer card is gone.
- **Spec:** [shell#MA17], [shell#MA1], [shell#MA3], [shell#MA6], [shell#MA12], [settings#ST7]; finish line in [panel#PN14].
- **Files:** `mac/Sources/CodeAlert/Models.swift`, `mac/Sources/CodeAlert/IslandView.swift`, `mac/Sources/CodeAlert/SettingsView.swift`, `mac/Sources/CodeAlert/main.swift`, `mac/Sources/CodeAlert/AppModel.swift`, `mac/Sources/CodeAlert/Setup.swift`
- **Tests:** Each of the five `--demo setup-…` pictures is written and shows that step: its title, the five dots with the current one marked, `Skip setup`, `Back` on steps 2 to 5 only, and the forward button reading `Get started`, `Next` or `Done`. The connect picture shows two agent rows with `Connect` buttons and `Connect all`. The sounds picture shows four rows with play buttons and the meaning under each, the sounds switch and the volume. The behaviour picture shows two switches labelled as in Settings. The tour picture shows the caption above the tour's session with its approval card. With the panel's height limit at its smallest, the title and the bottom row are still in view and the content scrolls. `--screenshot` with `--demo empty` shows "nothing running" with no connect buttons. `--settings-shot --tab about` shows `Show Setup Again`. No step adds a text box; no code path makes Code Alert the active app; no view decides anything about an answer. The decoding of `setup` in the snapshot tolerates its absence.
- **Acceptance:**
  ```
  cd app && cargo test
  sh mac/scripts/build.sh --no-app
  sh -c 'for s in welcome connect sounds behaviour tour; do mac/.build/release/code-alert --screenshot "${TMPDIR:-/tmp}/setup-$s.png" --demo setup-$s && test -s "${TMPDIR:-/tmp}/setup-$s.png" || exit 1; done'
  sh -c 'mac/.build/release/code-alert --settings-shot "${TMPDIR:-/tmp}/setup-about.png" --tab about && test -s "${TMPDIR:-/tmp}/setup-about.png"'
  ```
- **Tier:** complex: new views in a panel that must never take the keyboard or become the active app.
- **Depends:** 5

## Decisions made while planning

- One PR: the six tasks share `engine.rs` and each builds on the one before.
- The engine comes first and the drawing last, so every rule about setup is decided and tested in Rust before any view exists; the Swift side only draws the snapshot.
- Between tasks 1 and 6 the Swift app still has the old offer card, whose buttons the engine no longer accepts. Nothing ships from that state; task 6 removes the card.
- The pictures of task 6 are checked for being written; what they show is looked at by the task's reviewer and by me, since no test can read a picture.
- The acceptance commands open a local socket (the bridge tests) and build outside the sandbox's write area, so they run with that restriction lifted for the one command.
- `sessions#SE5` and the index changed only in form (one rule now points to the panel's); task 1 carries it with no code.
