# Approvals

**Owns:** how a held request is shown, answered and tied to the agent that asked; sample sessions; remembered rules. **Paths:** `app/src/respond.rs`, `mac/Sources/CodeAlert/Cards.swift`. The guards on an answer are in engine.rs and model.rs, files that Panel and Sessions own; a change to either is checked against this spec too.

## AP0. As built

<!-- as-built -->
Descriptive only: what the code did before this spec, for context.

An agent's hook runs the bridge helper, which connects to the app over a local socket and waits. The server numbers each connection, starting at 1. The app keeps one waiting request per session on a card (approval, question or plan) and queues later ones behind it. A decision from a card button, or from the Allow and Deny shortcuts, is turned into the reply text the agent expects and sent back on the request's connection. "Always allow" hands back every rule the agent suggested. "Show samples" in Settings adds made-up sessions to the list.
<!-- /as-built -->

## AP1. Showing the action

- **AP1.1 Complete text.** The approval card's text holds the whole action, with no line limit:
  - Bash: the command, then the agent's description on its own line starting `# `.
  - Edit: the file path, then every line of `old_string` as a removed line (`- `) and every line of `new_string` as an added line (`+ `). When `replace_all` is true, a line says every occurrence is replaced.
  - MultiEdit: the file path, then each entry of `edits` in order under a line `edit K of N`, in the same form as Edit.
  - Write: the file path, the status line of AP1.2, then every line of `content` as an added line (`+ `).
  - NotebookEdit: `notebook_path`, then the cell id, cell type and edit mode (replace, insert or delete) when given, then every line of `new_source` as an added line (`+ `).
  - Read, WebFetch and WebSearch: the path, address or query.
  - Any other tool: the whole tool input as indented JSON.
- **AP1.2 Nothing left out.** For the tools with a layout in AP1.1, every input field the layout does not show is listed after it under a line `other input:`, one `name: value` line each, the value as JSON. A Bash request with `dangerouslyDisableSandbox` set to true also gets a first line saying it runs outside the sandbox. When a field the layout needs is missing or has the wrong type, the layout is not used and the whole tool input is shown as indented JSON.
- **AP1.3 Hidden characters.** In the card text, every control character other than a line break or a tab, every zero-width or blank-looking character (including variation selectors, tag characters and the Hangul and Braille blanks) and every text-direction control character is replaced by a visible marker of the form `<U+202E>`. In a file path, notebook path, address or query a line break is replaced the same way. When any marker was added, a line says the action contains hidden characters.
- **AP1.4 Write status.** A Write card states exactly one of: `replaces an existing file`, `new file`, or `can't tell whether this file exists`. The check is made once, when the request arrives. A relative path is resolved against the request's working folder: the folder named in the request, or else the folder the bridge was started in. "Replaces" means the path leads to something that exists on this Mac; when the path is a link, a further line gives the real location. "New file" means the path was found not to exist and its parent folder does exist. Every other case is "can't tell": a relative path with no working folder, a link that leads nowhere, any error other than not found, and a check that has not answered within 200 milliseconds. The check never holds up the panel for longer than that. At most 4 checks are unanswered at once; while 4 are, a new Write gets "can't tell" without waiting.
- **AP1.5 Size limit.** Action text longer than 200,000 characters (counted as Unicode scalar values) is cut to its first 200,000, and the request is marked too large. A request whose hook message the bridge helper had to cut (see Agents and hooks AG4.4) is marked too large as well, whatever the length of what is left. A too-large card states how many characters are not shown, counting those the helper cut. A request the helper cut can only be denied or handed back, whatever it asks: a plan cannot be approved and a question cannot be answered from the app either, because the answer would be built from text that is not whole. A plan or question card for such a request says `Part of this was too large to reach Code Alert, so it can't be approved or answered from here.` A plan card then offers "Keep planning" and "Decide in the terminal" and no "Approve plan"; a question card offers only "Answer in the terminal". It offers Deny and "Decide in the terminal", which hands the request back so the agent shows its own prompt. It cannot be allowed from the app, by button or by shortcut.
- **AP1.6 Scrolling box.** The card shows the action text in a box that scrolls. No line is dropped and long lines wrap instead of being cut off. The box is never taller than 140 points, so a card's box and buttons together fit in the list when the panel is at its smallest height.
- **AP1.7 Read before allowing.** When the text does not fit in the box without scrolling, "Allow once", "Always allow" and the Allow shortcut do nothing until the box has been scrolled to its end once, and the card says to scroll to the end to allow. Text that fits counts as read once the box has been on screen (AP2.2). Deny is never held back.

## AP2. Tying an answer to its request

- **AP2.1 Identity.** Every answer carries the session key and the connection number of the request it was made for. This covers allow, always allow, deny, answers to questions, approving a plan, asking for plan changes and "Decide in the terminal". The answer is applied only when that session's current request has that connection number. Otherwise nothing is sent and nothing changes.
- **AP2.2 On screen.** A card is on screen when the panel is fully open, not partway through opening or closing, and the card's text box and buttons lie wholly inside the visible part of the list. A card that is laid out but scrolled out of view or clipped is not on screen. The rest of the session's row does not count.
- **AP2.3 One second.** An answer that lets the agent go ahead takes effect only when its request has been on screen, without a break, for at least 1 second. This covers "Allow once", "Allow and remember", "Approve plan" and the Allow shortcut. The count starts again when the card stops being on screen or a different request takes its place. Deny from a button is not held back, save for the second of Panel PN15.12.
- **AP2.8 Answers only to questions.** An answer to questions is taken only for a card that asked at least one. Sent for an approval or a plan it is refused, whatever it holds: it would let the agent go ahead without the guards of AP1.5, AP1.7 and AP2.3.
- **AP2.4 Shortcut target.** The Allow and Deny shortcuts act only on the shortcut target: the topmost approval or plan card that is on screen. Both shortcuts are held to the 1 second of AP2.3. The Allow shortcut is also held back by AP1.5 and AP1.7, and always means "Allow once": it sends no rules, whatever is ticked in an open list (AP4.2).
- **AP2.5 Ignored press.** A shortcut press or allow click that does not take effect sends nothing to any agent. When the card is on screen it flashes briefly. When the panel is closed, a shortcut press opens the panel.
- **AP2.6 Stable order.** Sessions with a waiting request are listed above all others, ordered by when each session's current request arrived at the app, earliest first. A request that arrives later never moves above one that was already on a card.
- **AP2.7 After a request leaves.** When a request leaves a card for any reason, every card that was drawn below it starts its 1 second again, and so does any card that changes position. A card that neither moved nor sat below the one that left keeps its count.

## AP3. Sample sessions

- **AP3.1 Marked.** Every sample session is marked as a sample however it was added, from Settings or from the `--samples` launch option, and its row shows the word "Sample". The mark, not the key, is what makes a session a sample.
- **AP3.2 Never sent.** Nothing is ever sent to an agent on behalf of a sample session, whether it is answered, removed, or released because its turn moved on. Answering a sample card clears the card.
- **AP3.3 Kept apart.** An event from a real connection never matches or changes a sample session, even when the connection numbers or the keys are equal. A real session is never treated as a sample.
- **AP3.4 Show and clear.** "Show samples" adds or refreshes the sample sessions and removes no real session. "Clear samples" removes the sample sessions and nothing else. The session of the setup tour (Panel PN14.7) is a sample session under every rule of this section; when it is removed by either, the tour shows its last part.

## AP4. Always allow

- **AP4.1 When offered.** "Always allow" is offered only when the reply can carry remembered rules, which is a `PermissionRequest` event from any agent other than Cursor, and at least one suggestion is narrow or broad as defined in AP4.3.
- **AP4.2 List first.** Clicking "Always allow" answers nothing. It opens a list on the card with one row per suggestion from the agent. Each row says in plain words what would be permitted and where it would be saved: `session` is "until this session ends", `localSettings` is "this project, on this Mac only", `projectSettings` is "this project, for everyone who uses it", `userSettings` is "all your projects".
- **AP4.3 Kinds of suggestion.**
  - Broad: an `addRules` entry with behaviour `allow` in which some rule is broad; a `setMode` entry; an `addDirectories` entry; each with a known destination. A broad row carries a warning and starts unticked. A rule is broad when it has no content, when its content is made only of `*`, `:`, `/`, `~` and `.`, or when it reaches more than one named thing:
    - A Bash rule is broad when it holds anything a shell reads as more than the letters written: `;`, `|`, `&`, a backtick, `$`, either kind of quote, a backslash, `<`, `>`, a round, curly or square bracket, `!`, `?` or a line break. So is one with a `*` anywhere but as a single wildcard at the end, written `:*` or ` *`.
    - Otherwise a Bash rule is judged by its first word, taken without the folder in front of it and without regard to capitals. It is broad when that word is not made only of letters, digits, `_`, `.`, `/`, `+` and `-` (which covers a variable set in front of the command), when it is no command at all (it starts with a dash or is only dots), or when it is on the fixed list of commands that run whatever they are handed or reach widely by their nature: shells and interpreters (also with a version on the end, such as `python3.12` or `zsh-5.9`), commands that start another program (`sudo`, `env`, `xargs`, `find`, `timeout`, `ssh`, `tmux`, `poetry` and the like), runners that fetch a package and run it (`npx`, `bunx`, `pnpx`, `uvx`, `pipx`), and commands that delete, copy over, fetch or change who may do what (`rm`, `cp`, `tee`, `curl`, `chmod` and the like). The list is `WIDE_COMMANDS` in `model.rs`.
    - A Bash rule for a command on none of the lists is narrow when it is written out as the whole command. Ending in a wildcard it is narrow only for a command that just looks, and not inside files (`ls`, `wc`, `pwd`, `echo`, `which`, `stat`, `du`, `df`, `date`, `whoami`, `uname`, `basename`, `dirname`, `realpath`, `true`), named without a folder in front. `cat`, `head`, `tail` and `grep` are not among them: with a wildcard they read any file there is.
    - A Bash rule for a runner (`npm`, `yarn`, `pnpm`, `bun`, `deno`, `make`, `just`, `cargo`, `go`, `docker`, `podman`, `pip`, `pip3`, `uv`, `brew`, `git`, `gh`, `kubectl`) is narrow only when it names an everyday part of that runner; the parts are listed for each runner in `runner_parts` in `model.rs`. Written out as a whole command these are looking, checking, building and the ordinary work of git (`npm test`, `cargo build`, `go test ./...`, `git push origin main`), `run` with a script named under `npm`, `yarn`, `pnpm` or `bun`, a plain target of `make` or `just`, and `gh pr`, `issue`, `repo`, `release` or `run` followed by `view`, `list`, `status`, `diff` or `checks`. Ending in a wildcard far fewer stay narrow, because the wildcard also stands for options and many parts take one that runs a program or writes a file: under `git` only `status`, `branch`, `add`, `commit`, `checkout`, `switch`, `tag`, `blame`, `restore`, `rev-parse` and `ls-files`; `ps`, `images`, `logs`, `version` and `info` under `docker` and `podman`; and the `gh` forms above. No part of `kubectl`, `pip`, `uv` or `brew` is narrow with a wildcard: each takes an option that names a settings file which can run a program, or a file to write to. Nothing named after the runner, a part that starts with a dash, and any other part (`exec`, `install`, `add` outside git, `config`, `docker run`) are broad.
    - A rule for `Edit`, `Write`, `MultiEdit`, `NotebookEdit`, `Read`, `Glob`, `Grep` or `LS` is broad when its path has space at either end, starts with `~` or `//`, contains `**`, a backslash, `?`, or a square or curly bracket, ends in `/`, climbs with `..`, has a part that starts with a dot, has a `*` in any part but the last, or has a last part that does not name a file with an ending. The one wildcard that stays narrow is every file of one kind in a named folder, such as `docs/*.md`; `*.md` with no folder is broad, since it reaches every folder.
    - A `WebFetch` rule is broad when it contains `*`. A `WebSearch` rule is not broad.
    - A rule for any other tool is broad: what it reaches cannot be judged.
  - Narrow: an `addRules` entry with behaviour `allow`, a known destination, and rules that each name a tool and are not broad. Its row starts ticked.
  - Anything else, including an unknown type, another behaviour or an unknown destination, is shown as not sendable from the app, has no tick box and is never sent.
- **AP4.4 Send only what is ticked.** "Allow and remember" sends an allow together with exactly the ticked entries, unchanged and in their original order. It is unavailable while nothing is ticked. "Back" returns to the card without answering. "Allow once" stays available and sends no rules.
- **AP4.5 Same guards.** AP1.5, AP1.7, AP2.1 and AP2.3 apply to "Allow and remember" as they do to "Allow once".

## AP5. Finish line

**Must do:**

- An Edit of 40 old and 40 new lines produces card text holding all 80 lines.
- A MultiEdit with three entries produces card text holding every line of all three, in order.
- A NotebookEdit card text holds the notebook path, the edit mode and all of `new_source`.
- A Write to a path that exists says `replaces an existing file`; to a missing path in an existing folder, `new file`; to a path in a missing folder, `can't tell whether this file exists`. All three hold the full content.
- A 250,000-character action is marked too large, reports 50,000 characters not shown, and an allow for it is refused.
- An allow for a request whose text has not been read to the end is refused; after it is marked read, the same allow goes through.
- With two requests queued in one session, an answer made for the first, arriving after the first was settled, sends nothing and leaves the second waiting.
- An allow, by button or shortcut, is refused when its request is not on screen, when it has been on screen for under 1 second, and when a different request has taken its place; it is accepted after 1 second on screen. A button Deny is accepted at once.
- With two requests queued in one session, a second allow made within 1 second of the first leaves the second request waiting.
- A request arriving in a second session does not move above a request already on a card in a first session.
- A Bash request with `dangerouslyDisableSandbox` true says it runs outside the sandbox, and a `timeout` field appears under `other input:`.
- An Edit whose `old_string` is not text is shown as the whole raw input.
- A command holding U+202E shows `<U+202E>` in its place and the line about hidden characters.
- A Write to a link that leads nowhere says `can't tell whether this file exists`.
- Answering or removing a sample session whose connection number equals a real waiting connection's sends nothing, and the real request is still waiting afterwards.
- A real connection closing does not clear a sample card with the same number.
- Sample sessions built for the `--samples` launch option are marked as samples.
- "Show samples" with a real session present leaves that session in the list; "Clear samples" removes only samples.
- Rules with content `git status:*` are narrow; rules with no content, with `/**`, with `*:*` and Bash `sudo:*` are broad.
- Bash `/bin/bash -c:*`, `SUDO:*`, `find:*`, `git:*`, `npm exec:*`, `npm run:*`, `npx cowsay:*`, `docker run alpine:*`, `FOO=1 make build`, `npm test; rm -rf x`, `*e*`, `b*sh -c:*`, `git * status`, `"bash" -c:*`, `$SHELL -c:*`, `bash</tmp/x:*`, `! sudo rm:*`, `git config:*`, `pip install:*`, `make build:*`, `rm -rf:*`, `npm test:*`, `cargo test:*`, `git fetch:*`, `git diff:*`, `go test:*`, `npm add:*`, `gh repo:*`, `gh pr checkout 5`, `npm run --prefix /x build`, `pytest:*`, `/tmp/x/ls:*`, `gtimeout 5 x`, `kubectl get:*`, `git stash:*`, `pip list:*`, `cat:*` and `grep:*` are broad; `git status:*`, `git commit:*`, `git fetch`, `npm test`, `npm run lint`, `cargo run`, `make build`, `gh pr view:*`, `docker logs:*`, `ls:*`, `pytest` and `./scripts/check.sh` are narrow.
- `Edit` with `src/**`, `~/work/`, `~/.zshrc`, `../other/file.txt`, `*e*`, `~/*shrc`, `src`, `~/notes/todo.md`, `//Users/sam/Library/LaunchAgents/x.plist`, `*.json` or a path with a space in front is broad, with `src/payments.ts` or `docs/*.md` narrow; `WebFetch` `domain:*.example.com` is broad and `domain:docs.example.com` narrow; a rule for a tool that is not known is broad.
- An answer to questions sent for an approval or a plan card, with or without answers in it, is refused and the request still waits; the same answer to a question card is sent.
- Given one narrow, one broad and one unknown suggestion: the narrow starts ticked, the broad unticked, the unknown has no tick box; confirming sends only the narrow one; ticking the broad one sends both; with nothing ticked the confirm is unavailable.
- A Cursor request, and a Claude request whose only suggestion is not sendable, do not offer "Always allow".
- The full test suite passes.

**May miss:**

- What happens on screen (the scrolling box, wrapped lines, the flash, the "Sample" word, whether a card counts as on screen, the real global shortcut's timing) is checked by hand, not by automated tests.
- Agent-supplied text can still imitate a layout line such as `edit 2 of 3`; the real lines keep their fixed places.
- The lists are fixed and will not catch every risky command. A command nobody listed is narrow when written out whole, as is a runner command with options written out (`git fetch --upload-pack=x`): the row shows exactly what would run, and nothing more is covered. A project script that itself runs anything is narrow under its name. A file rule is judged without knowing the project folder, so a single file named by a path starting with `/` is narrow wherever it is. A narrow git rule with a wildcard can still throw work away (`git checkout:*` covers `git checkout -- .`, `git branch:*` covers `-D`); it cannot run a program or write outside the repository. How the agent then matches a remembered rule is the agent's own. The rule is always shown in full before it is sent.
- Tools other than Bash, Edit, MultiEdit, Write and NotebookEdit get no special layout: their full raw input is shown.
- Plan and question cards keep their current display, with no size limit and no read-to-the-end rule, except that one the helper cut cannot be approved or answered (AP1.5). AP2 still applies to them.
- The Write status is true when the request arrives. The file can change before the answer.
- An action over the size limit cannot be allowed from the app at all.
