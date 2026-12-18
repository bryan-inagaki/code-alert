# Plan: Close four gaps in the approval flow

## Task 1: Keep sample sessions apart from real ones

- **Goal:** Sample sessions are marked, never cause anything to be sent to an agent, and are never touched by real connection events.
- **Spec:** [approvals#AP3]; finish line in [approvals#AP5].
- **Files:** `app/src/model.rs`, `app/src/app.rs`, `app/src/island.rs`
- **Tests:** Reproduce the bug first: a sample session and a real session whose waiting requests share a connection number; answering the sample yields no reply for any connection and the real request is still waiting. Removing a sample yields no reply. A sample request released because its turn moved on yields no reply effect. A real connection closing with the sample's number leaves the sample card in place. An incoming real event whose key equals a sample's key creates or updates a real session and leaves the sample unchanged. Every session built by the sample builders (the one used by Settings and by `--samples`, and the questions variant) carries the mark. Adding samples to a store holding a real session keeps that session; clearing samples removes only marked sessions. The row text for a sample includes "Sample".
- **Acceptance:**
  ```
  cd app && cargo test
  ```
- **Tier:** standard: a contained change with a clear test path.
- **Depends:** none

## Task 2: Show the whole action on the approval card

- **Goal:** The approval card's text holds the complete action, flags what it cannot show, and allowing waits until the text has been read.
- **Spec:** [approvals#AP1]; finish line in [approvals#AP5].
- **Files:** `app/src/model.rs`, `app/src/island.rs`, `app/src/app.rs`
- **Tests:** Reproduce the bug first: an Edit with 40 old and 40 new lines yields text holding all 80. A MultiEdit with three entries holds every line of each under `edit 1 of 3` to `edit 3 of 3`, in order. NotebookEdit text holds the notebook path, the edit mode and all of `new_source`. Write to an existing path says `replaces an existing file`; to a missing path in an existing folder, `new file`; to a path in a missing folder, `can't tell whether this file exists`; a relative path with no working folder, and a link that leads nowhere, say "can't tell"; a link to an existing file adds its real location; all hold the full content as `+ ` lines. Bash with `dangerouslyDisableSandbox` true starts with the outside-the-sandbox line and lists `timeout` under `other input:`. An Edit whose `old_string` is a number, and a MultiEdit whose `edits` is not a list, show the whole raw input. A command holding U+202E, a zero-width space and a carriage return shows a `<U+XXXX>` marker for each and the hidden-characters line; a file path holding a line break shows a marker. A 250,000-character action is cut to 200,000 scalar values, is marked too large, reports 50,000 not shown, and an allow, always allow or allow-and-remember decision for it is refused while Deny and "Decide in the terminal" go through. An allow for a request not yet marked read is refused and leaves it waiting; after it is marked read the same allow goes through; Deny goes through either way.
- **Acceptance:**
  ```
  cd app && cargo test
  ```
- **Tier:** standard: several layouts and one gate, all with pure-function tests.
- **Depends:** 1

## Task 3: Tie every answer to the request it was made for

- **Goal:** An answer reaches only the request it was drawn for, go-ahead answers and both shortcuts need the card on screen for one second, and waiting requests keep a stable order.
- **Spec:** [approvals#AP2]; finish line in [approvals#AP5].
- **Files:** `app/src/model.rs`, `app/src/app.rs`, `app/src/island.rs`
- **Tests:** Reproduce the bug first: two requests queued in one session; an answer carrying the first request's connection number, applied after the first was settled, returns nothing and the second is still waiting. Every answer kind (allow, always allow, deny, question answers, plan approve, plan changes, decide in the terminal) with a stale connection number is refused. The on-screen tracker, as a plain value driven by explicit times: an allow is refused when no card is on screen, when the card has been on screen under 1 second, when the on-screen request changed (count restarts), and when the card left the screen and came back (count restarts); it is accepted at 1 second. A second allow within 1 second of the first, with two requests queued, leaves the second waiting. A button Deny is accepted at once; a shortcut Deny follows the 1-second rule. The Allow shortcut on a target that is too large or unread is refused. An ignored shortcut press with the panel closed asks for the panel to open; with the card on screen it asks for a flash. Order: sessions with a waiting request sort above all others by the arrival time of their current request, earliest first; a request arriving in a second session sorts below one already on a card; a queued request keeps its own arrival time when it moves onto the card.
- **Acceptance:**
  ```
  cd app && cargo test
  ```
- **Tier:** complex: the guard spans the draw path, the shortcut path and the store, and a mistake approves the wrong request.
- **Depends:** 2

## Task 4: Show and choose what "Always allow" remembers

- **Goal:** "Always allow" lists what would be remembered, sends only the ticked entries, and is offered only when something can be sent.
- **Spec:** [approvals#AP4]; finish line in [approvals#AP5].
- **Files:** `app/src/respond.rs`, `app/src/model.rs`, `app/src/island.rs`, `app/src/app.rs`
- **Tests:** Reproduce the bug first: a request with one narrow, one broad and one unknown suggestion; the old "always allow" reply would carry all three, the new one carries only chosen entries. Classification: `addRules` allow with content `npm test:*` is narrow; a rule with no content, with `/**`, with `*:*`, with `~/**`, and Bash `sudo:*` and `python3 -c:*` are broad; `setMode` and `addDirectories` with a known destination are broad; `replaceRules`, behaviour `deny`, an unknown type, a missing or unknown destination are not sendable; an entry with one narrow and one broad rule is broad. Initial ticks: narrow ticked, broad unticked, not sendable has none. The reply carries exactly the ticked entries, byte-for-byte equal to the originals and in original order; ticking the broad one sends both; with nothing ticked the confirm is refused and the request still waits. Each destination maps to its plain-words text. "Always allow" is not offered for a Cursor request, for an event other than `PermissionRequest`, or when every suggestion is not sendable. "Allow once" sends no rules, and so does the Allow shortcut while the list is open with rows ticked. "Allow and remember" is refused for a too-large request, an unread request, a stale connection number, and a card on screen under 1 second.
- **Acceptance:**
  ```
  cd app && cargo test
  ```
- **Tier:** standard: classification and reply building are pure functions with a clear test path.
- **Depends:** 3

## Decisions made while planning

- One PR for all four gaps: they share three files, and the later tasks rely on the gates the earlier ones add.
- Tasks run in the order samples, display, identity, always-allow. Samples go first because that gap can send an answer to a real agent today.
- On-screen behaviour (the scrolling box, the flash, the "Sample" word, whether a card is on screen, the real shortcut) is wired in each task but checked by hand; the logic behind it is a plain value with unit tests, as the spec's May miss allows.
- The acceptance command is the full suite for every task. Its socket tests in `app/tests/bridge.rs` need to open a local socket, which the Claude Code sandbox blocks, so acceptance runs with that restriction lifted for the one command.
- No new dependencies.
