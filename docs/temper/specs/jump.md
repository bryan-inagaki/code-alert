# Going to a session

**Owns:** how the place a session runs is named, the steps that bring that place to the front, and the checks on what a session reported before it is passed to another program. **Paths:** `app/src/jump.rs`

## JP1. The place a session runs

- **JP1.1 What is known.** The place a session runs is worked out from what its bridge reported with the session's events: the folder the hook was started in, the terminal device (for example `/dev/ttys004`), and a fixed set of environment variables. Which variables are passed along belongs to "Agents and hooks". A variable that is missing counts as empty.
- **JP1.2 T3 Code.** A session runs in T3 Code when `T3CODE_THREAD_ID` is not empty or `__CFBundleIdentifier` starts with `com.t3tools.t3code`. This is decided first, before anything else in this spec, so a T3 Code that was itself started from a terminal or a Rex pane still counts as T3 Code.
- **JP1.3 Rex pane.** Otherwise, a session runs in a Rex pane when `REX_BLOCK` is not empty. Rex calls a pane a block.
- **JP1.4 Bundle id.** The bundle id is the name macOS knows an app by. A session's bundle id is the first of these that applies:
  - In T3 Code: `__CFBundleIdentifier` when it starts with `com.t3tools.t3code` and holds only ASCII letters, digits, `.` and `-`; otherwise `com.t3tools.t3code`.
  - `__CFBundleIdentifier`, when not empty.
  - By `TERM_PROGRAM`: `rex` is `com.superlogical.rex`, `Apple_Terminal` is `com.apple.Terminal`, `iTerm.app` is `com.googlecode.iterm2`, `ghostty` is `com.mitchellh.ghostty`, `WarpTerminal` is `dev.warp.Warp-Stable`, `vscode` is `com.microsoft.VSCode`, `WezTerm` is `com.github.wez.wezterm`, `kitty` is `net.kovidgoyal.kitty`, `zed` is `dev.zed.Zed`.
  - Otherwise the session has no bundle id.

## JP2. The tag

- **JP2.1 Name.** The tag is the short name of the place, shown on the session's row. It is the first of these that applies:
  - `T3 Code`, for a session in T3 Code (JP1.2).
  - `Rex`, for a session in a Rex pane (JP1.3).
  - By `__CFBundleIdentifier`: `com.apple.Terminal` is `Terminal`, `com.googlecode.iterm2` is `iTerm`, `com.mitchellh.ghostty` is `Ghostty`, `com.cmuxterm.app` is `cmux` (it reports `TERM_PROGRAM` as `ghostty`), `dev.warp.Warp-Stable` is `Warp`, `net.kovidgoyal.kitty` is `kitty`, `com.github.wez.wezterm` is `WezTerm`, `org.alacritty` is `Alacritty`, `com.microsoft.VSCode` is `VS Code`, `dev.zed.Zed` is `Zed`, `co.zeit.hyper` is `Hyper`, `com.openai.codex` is `ChatGPT`, any id starting with `com.todesktop.` is `Cursor`, any id starting with `com.jetbrains.` is `JetBrains`.
  - By `TERM_PROGRAM`: `Apple_Terminal` is `Terminal`, `iTerm.app` is `iTerm`, `ghostty` is `Ghostty`, `WarpTerminal` is `Warp`, `vscode` is `VS Code`, `WezTerm` is `WezTerm`, `kitty` is `kitty`, `tmux` is `tmux`, `zed` is `Zed`.
  - Any other `TERM_PROGRAM` that is not empty: its value with `.app` removed from the end.
  - Otherwise there is no tag.
- **JP2.2 Not said twice.** The tag is left off the row when it is empty or equal to the agent's own name.

## JP3. Starting a jump

- **JP3.1 What a jump is.** A jump brings the place a session runs to the front. It is started by:
  - a click on the top part of a session's row, when the `click_to_jump` setting is on (see "Settings and sounds");
  - "Go to this session" in the row's menu, and the "Go to it" button on a row that needs the person but has no card; both work whatever `click_to_jump` says;
  - the Jump shortcut, which goes to the first session in the list and does nothing when the list is empty;
  - "Decide in the terminal" on a card (see "Approvals"), after the request has been handed back.
- **JP3.2 Marks the session as seen.** A jump marks the session as seen, so a finished turn no longer counts as unread. This happens even when nothing is known about where the session runs.
- **JP3.3 Closes the panel.** A jump closes the panel and counts as the person having dismissed it. The one exception is a jump to the setup tour's session, which leaves the panel open (Panel PN14.11).
- **JP3.4 Nothing known.** When JP4 to JP6 give no steps, the jump runs nothing. A session with no bundle id, no multiplexer pane and no T3 Code mark has no steps. JP3.2 and JP3.3 still apply.
- **JP3.5 Only for a real session in a running app.** Nothing is run when the app was started to make a picture. Nothing is run for a sample session (see "Approvals") either: the place it carries is made up. A jump to one still does everything in JP3.2.
- **JP3.6 Does not hold up the panel.** Every step runs as a separate program with no input, and its output is thrown away. A step that fails, or whose program is not installed, is skipped without a message and the remaining steps still run. Steps other than Rex's (JP5) are started in the order given without waiting for the one before to end. The one exception is JP5.6: whether Rex's `session.select` worked, or was refused because Rex's Remote Control is off, is told to the engine, which may show a note about it (Panel PN17). Nothing a step prints is ever shown or saved.

## JP4. Steps for each place

A session not in T3 Code gets every step below that applies, in this order.

- **JP4.1 Rex pane.** When `REX_BLOCK` passes the check of JP7.2, the steps of JP5 run first, and the steps below start only after they have ended.
- **JP4.2 tmux.** When `TMUX` is not empty and `TMUX_PANE` passes JP7.9: `tmux select-window -t PANE`, then `tmux select-pane -t PANE`, where PANE is the value of `TMUX_PANE`.
- **JP4.3 kitty.** When `KITTY_WINDOW_ID` and `KITTY_LISTEN_ON` both pass JP7.9: `kitty @ --to LISTEN focus-window --match id:WINDOW`.
- **JP4.4 WezTerm.** When `WEZTERM_PANE` passes JP7.9: `wezterm cli activate-pane --pane-id PANE`.
- **JP4.5 iTerm.** When the bundle id is `com.googlecode.iterm2`: the session id is the part of `ITERM_SESSION_ID` after its last colon (the whole value when it has no colon). When that passes JP7.9, an AppleScript run with `osascript -e` tells iTerm2 to select the window, tab and session whose unique id equals it, then to activate.
- **JP4.6 Terminal.** When the bundle id is `com.apple.Terminal` and the terminal device passes JP7.9: an AppleScript run with `osascript -e` tells Terminal to select the tab whose tty equals the device and to move its window to the front, then to activate.
- **JP4.7 Editors.** An editor is a bundle id equal to `com.microsoft.VSCode` or `dev.zed.Zed`, or starting with `com.todesktop.` or `com.jetbrains.`. For an editor whose folder passes JP7.9 the last step is `open -b BUNDLE FOLDER`, which opens or returns to the window of that folder.
- **JP4.8 Any other app.** For every other bundle id, and for an editor whose folder is not known or fails JP7.9, the last step is `open -b BUNDLE`, which brings the app forward.
- **JP4.9 App last.** The `open` step is always the last one, so a pane or tab is chosen before its app comes forward. A session with no bundle id, or one that fails JP7.9, gets no `open` step from it; the bundle id is then worked out from `TERM_PROGRAM` as in JP1.
- **JP4.10 The ChatGPT app.** When the bundle id is `com.openai.codex` and `CODEX_THREAD_ID` (Agents AG4.14) passes JP7.9, the last step is `open -b com.openai.codex codex://threads/ID`, the app's own link to one chat. Otherwise JP4.8 applies.

## JP5. Rex

- **JP5.1 The rex command.** The steps use the `rex` command. It is looked for in each folder of the app's own `PATH`, then at `~/Library/Application Support/com.superlogical.rex/RexServer/Versions/Current/Rex Server.app/Contents/MacOS/rex`. The first that is a file is used. When there is none, the Rex steps are skipped and the rest of JP4 still runs.
- **JP5.2 Focus the pane.** `rex focus BLOCK` makes the pane the focused one in its tab.
- **JP5.3 Find its session and tab.** `rex block inspect BLOCK --json` is read for `session_id` and `block.window_id`. Rex calls a tab a window. Both must pass the check of JP7.2, as a `session` id and a `window` id. When the command fails, its output is not JSON, or either id is missing or fails the check, JP5.4 is skipped.
- **JP5.4 Ask each Rex app on this Mac.** `rex client ls --json` lists what is connected to the Rex server. For every entry of `clients` whose `info.kind` is `app`, whose `info.platform` is `macos`, whose `principal.transport` is `unix` and whose `client_id` passes the check of JP7.2 as a `client` id, this runs: `rex -C CLIENT do session.select session_id=SESSION window_id=WINDOW`. Other entries, such as the command line tool or an app on another device, are not asked. A Rex app takes `session.select` only when its own setting Remote Control (Settings, General) is on; with it off the command fails, and by JP3.6 the jump goes on without a message, so the pane is focused in its tab and Rex is brought forward but its window does not change to the pane's session and tab. The README tells Rex users to turn it on.
- **JP5.5 Then bring Rex forward.** The Rex steps run one after another, each waiting for the one before, away from the panel's own work. When they have ended the remaining steps of JP4 run, ending with `open -b` (`com.superlogical.rex` when the pane reported `TERM_PROGRAM` as `rex` and no other bundle id).
- **JP5.6 What the engine is told.** A Rex app takes `session.select` only when its own setting Remote Control (Settings, General) is on; with it off the command fails and prints a message that names Remote Control. So for each `session.select` of JP5.4 the jump keeps whether it ended with status 0, and reads at most the first 4096 bytes of what it printed as an error. When the Rex steps have ended, the engine is told one of:
  - `worked`, when at least one `session.select` ended with status 0;
  - `refused`, when none did and at least one printed an error containing the text `Remote Control`.
  Otherwise it is told nothing: no `session.select` ran (no Rex app was found, or JP5.3 failed), or each failed for another reason, such as the time limit (JP7.7). The error text is used for nothing but this test. It is not shown, logged or saved, and nothing else in it is read. The engine acts on what it is told as Panel PN17 says, whenever it arrives, even after the panel has closed.

## JP6. T3 Code

- **JP6.1 Its window only.** A session in T3 Code gets exactly one step: `open -b BUNDLE`, with the bundle id of JP1.4. This brings T3 Code's window forward. T3 Code offers no way to show one thread from outside, so the jump goes no further.
- **JP6.2 Not the terminal it was started from.** No step of JP4 or JP5 runs for a session in T3 Code, whatever else it reported: no Rex, tmux, kitty, WezTerm, iTerm or Terminal step.
- **JP6.3 Other builds.** A T3 Code build that reports its own bundle id, such as `com.t3tools.t3code.dev`, is opened by that id, under the limits of JP1.4.

## JP7. Safety

- **JP7.1 The program is never reported.** The program a step runs is always one of `open`, `osascript`, `tmux`, `kitty`, `wezterm` and `rex`, named in the app. No program name or path is taken from what a session reported. A reported value is only ever one whole argument of a step, or text inside an AppleScript string (JP7.5). No shell is used.
- **JP7.2 Rex ids.** A Rex id is accepted only in this exact shape: the kind (`block`, `session`, `window` or `client`), a colon, then 1 to 64 characters that are each an ASCII hexadecimal digit or `-`. Examples that fail: an empty value, `block:`, `block`, `-S evil`, `block:01a2 -S evil`, `block:--help`, `block:01a2;rm`, and a `window:` id where a `block:` id is needed. A value that fails is never passed to `rex`.
- **JP7.3 A bad block id.** When `REX_BLOCK` fails JP7.2, no Rex step runs. The session is still tagged `Rex` (JP2.1) and the rest of JP4 still runs.
- **JP7.4 Only a local server.** `rex` is told which server to use only when the session's `REX_SERVER` starts with `unix://`, which names a socket on this Mac. Any other value is dropped and `rex` uses its default.
- **JP7.5 AppleScript strings.** The iTerm session id and the terminal device are put into their scripts as quoted strings, with every backslash and every double quote escaped, so the value cannot end the string.
- **JP7.6 Not the app's own pane.** Every `rex` run has `REX_BLOCK`, `REX_SESSION`, `REX_CLIENT` and `REX_SERVER` removed from its environment, so it never acts on a pane the app itself happened to be started in. `REX_SERVER` is then set only as JP7.4 allows.
- **JP7.7 Time limit and no start-up.** Every `rex` run starts with `--timeout 3s --autostart=false`: it gives up after 3 seconds and never starts a Rex server that is not running. A run that fails counts as having given no output.
- **JP7.8 T3 Code's bundle id.** The limits of JP1.4 on a reported T3 Code bundle id (the fixed start, and the shape of JP7.9) are applied before it is passed to `open`.
- **JP7.9 Every other reported value.** A value a session reported is used in a step only when it has the shape that kind of value has. One that does not is left out, and the step that needed it is not run. The shapes:
  - a bundle id: 1 to 128 characters, each an ASCII letter, a digit, `.`, `-` or `_`, and not starting with `-`;
  - `TMUX_PANE`: `%` and then 1 to 12 digits;
  - `KITTY_WINDOW_ID` and `WEZTERM_PANE`: 1 to 12 digits;
  - `KITTY_LISTEN_ON`: at most 256 characters, `unix:` and then a path starting with `/` or a name starting with `@`, with no control character;
  - the iTerm session id: 1 to 64 characters, each an ASCII letter, a digit or `-`;
  - the Codex thread id: a UUID, 36 characters of hexadecimal digits with `-` after the 8th, 12th, 16th and 20th digit;
  - the terminal device: at most 64 characters, `/dev/` and then ASCII letters and digits;
  - the folder: starts with `/` and has no control character, so it is never read as an option.
