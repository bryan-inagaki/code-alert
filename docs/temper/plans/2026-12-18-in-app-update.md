# Plan: Install updates from the app

## Task 1: The engine runs an install from click to relaunch

- **Goal:** The engine holds the state of an install and gives every go-ahead: it accepts a click on Install only where this copy can install, tells the front end to fetch, checks what the feed offers, lets the download go on, waits for a calm moment to relaunch, and turns every failure, cancel and timeout into a known state.
- **Spec:** [settings#ST8] (ST8.5, ST8.7, ST8.8 to ST8.14), [settings#ST7] (ST7.7), [panel#PN1] (PN1.4, PN1.5), [panel#PN13] (PN13.2), [shell#MA1] (MA1.5, the action and report names the engine accepts); finish line in [settings#ST8].
- **Files:** `app/src/engine.rs`, `app/src/update.rs`
- **Tests:** `update.install` is false before any `updater` report, false after `updater` with `able` false, true after `able` true in a live copy started with `greet`, and false in a copy without `greet` and in a demo whatever is reported. `update_install` with the known newer version, `install` true and `state` `idle` sets `state` `downloading` and puts `fetch_update` in the next snapshot once, with `update::FEED` (`https://github.com/bryan-inagaki/code-alert/releases/latest/download/appcast.xml`) and `id` 1; a second install in the same run has `id` 2. `update_install` does nothing with another version, with `install` false, and while `downloading`, `ready` or `failed`. It works with `check_for_updates` off and with the version in `update_skipped`. `update_found` with the clicked version and a `url` under `https://github.com/bryan-inagaki/code-alert/releases/download/` puts `download_update` in the next snapshot once. It fails the install for: another version; a `url` on another host, with `http:`, with a host that only starts with `github.com` (`github.com.evil.example`), with another repo, with `@`, `..`, `%`, a backslash, a space, a control character, or longer than 300 characters. A report with another `id`, or while `idle` or `failed`, changes nothing. `update_progress` `downloading` with `part` 40 shows in the snapshot; `part` above 100 or absent shows no `part`. `update_progress` `ready` sets `ready`; `relaunch_update` appears once, 5 seconds after the last moment a request (real or sample) was waiting, and at once after 5 calm seconds when none was; it is not held by setup; a request that arrives at 4 seconds starts the 5 seconds again. `next_wake_ms` covers the 5 seconds and both 60-second waits. `update_cancel` while `downloading` or `ready` puts `cancel_update` once and sets `idle`, after which `update_install` works again; while `idle` or `failed` it does nothing. `update_progress` `failed`, 60 seconds of `downloading` with no report of the current install, and 60 seconds after `relaunch_update` each set `failed`, send `cancel_update` once, and leave `install` false for the rest of the run, also after a new `updater` report. While `downloading` or `ready`: no `check_update` is asked (the day's turn and `check_update_now` alike), a `latest_release` answer that is newer, older, the same or empty changes neither `update` nor `update_check`, `update_later` does nothing, and `card` is true with `check_for_updates` off and with the version skipped, but false while a request waits and while setup is running. The demos `update`, `update-installing` (`downloading`, `part` 40) and `update-failed` (`install` false, `failed`) give those snapshots and never `fetch_update` or `check_update`.
- **Acceptance:**
  ```
  cd app && cargo test
  ```
- **Tier:** complex: it is the guard on the app replacing its own code, and a mistake installs the wrong thing or relaunches over a waiting approval.
- **Depends:** none

## Task 2: The app carries the updater, and a release can be signed

- **Goal:** The build adds Sparkle at one exact version, puts the framework in the app, signs every part of it, writes the update settings into `Info.plist`, and a new script makes the signed feed for a release.
- **Spec:** [shell#MA15] (MA15.2, MA15.4, MA15.6, MA15.7), [settings#ST8] (ST8.15); finish line in [settings#ST8].
- **Files:** `mac/Package.swift`, `mac/Package.resolved`, `mac/scripts/build.sh`, `mac/scripts/release.sh`, `.gitignore`
- **Tests:** `Package.swift` names Sparkle with `exact: "2.11.0"` and `Package.resolved` is committed with that version. After `sh mac/scripts/build.sh` with no signing identity and no `mac/scripts/update-key.pub`: `mac/dist/Code Alert.app/Contents/Frameworks/Sparkle.framework` exists with its symbolic links intact (`Versions/Current` is a link), holds `Autoupdate` and `Updater.app`, and has no `XPCServices` folder; the program starts (`--version` prints the version, so the framework is found by its run path); `Info.plist` has `SUEnableAutomaticChecks`, `SUAllowsAutomaticUpdates`, `SUAutomaticallyUpdate` and `SUEnableSystemProfiling` false and `SUVerifyUpdateBeforeExtraction` true, and has neither `SUFeedURL` nor `SUPublicEDKey`; the build says that this copy cannot install updates. With a key file holding a test public key, `Info.plist` has `SUPublicEDKey` equal to the file's text and `SUFeedURL` equal to the address in `app/src/update.rs`. With `CODE_ALERT_NOTARY_PROFILE` set and no key file the build fails before signing, with a message naming the file. The signing branch signs `Autoupdate`, `Updater.app`, the framework, the helper and the app in that order, each with the hardened runtime and a timestamp, and never passes `--deep`. `release.sh` exits non-zero and writes no `appcast.xml` when the zip is missing, when the app's `Info.plist` lacks either key, and when the app is not notarised; it contains no upload and no network call. The private key is never read from a file in the repo or from the environment.
- **Acceptance:**
  ```
  cd app && cargo test
  sh mac/scripts/build.sh
  test -L "mac/dist/Code Alert.app/Contents/Frameworks/Sparkle.framework/Versions/Current"
  test ! -e "mac/dist/Code Alert.app/Contents/Frameworks/Sparkle.framework/Versions/Current/XPCServices"
  "mac/dist/Code Alert.app/Contents/MacOS/code-alert" --version
  grep -q 'exact: "2.11.0"' mac/Package.swift
  sh -c '! sh mac/scripts/release.sh'
  ```
- **Tier:** complex: the build signs code that replaces the app, and a wrong signing order or a missing key ships a release that cannot update or cannot open.
- **Depends:** 1

## Task 3: The updater runs on the engine's word, and the notice and About show it

- **Goal:** The Swift side starts one Sparkle updater with a user driver of its own that draws nothing, does what the snapshot's four words say and reports back, and the update notice and the About tab show Install, progress, Cancel and failure.
- **Spec:** [shell#MA19], [shell#MA18] (MA18.2 to MA18.4), [shell#MA1] (MA1.5, MA1.9), [shell#MA12] (MA12.2), [settings#ST8] (ST8.7, ST8.9, ST8.11 to ST8.13), [settings#ST7] (ST7.7); finish line in [settings#ST8].
- **Files:** `mac/Sources/CodeAlert/Updater.swift`, `mac/Sources/CodeAlert/AppModel.swift`, `mac/Sources/CodeAlert/Models.swift`, `mac/Sources/CodeAlert/IslandView.swift`, `mac/Sources/CodeAlert/SettingsView.swift`, `mac/Sources/CodeAlert/PanelController.swift`, `mac/Sources/CodeAlert/main.swift`
- **Tests:** No updater is made in a picture, a recording or a demo, or when the engine was started without `greet`. `updater` is sent once after the first snapshot; `able` is false when the program is not inside an app bundle, when `Info.plist` lacks `SUFeedURL` or `SUPublicEDKey`, when the running program is signed ad hoc or not at all, when the bundle is on a read-only volume or translocated, when the bundle or its folder is not writable, and when the updater fails to start. The updater's user agent is `Code-Alert`, it is given the feed address from `fetch_update`, it downloads no release notes, and it is never asked to check on a schedule. Every method of the user driver either reports to the engine or answers so that nothing is installed; none shows a window, an alert or a notification, and none makes the app active. `update_found` is sent only from the updater's own question, with the item's version and archive address, and the question is held until `download_update` or `cancel_update`. `cancel_update` and any quit other than by `relaunch_update` end the session so that nothing is installed at quit. The write check is made again before `ready` is reported. `Check Now` in About is dimmed while the snapshot's `update.state` is `downloading` or `ready`, as while `checking`. Pictures: `--demo update` shows `Install`; `--demo update-installing` shows `Installing 99.0.0`, `Downloading… 40%`, a bar and `Cancel`; `--demo update-failed` shows `Couldn't install 99.0.0`, `Get it from the download page.`, `Later` and `Get it`; `--settings-shot --tab about` still draws. The release program does not contain `CODE_ALERT_TEST_HOTKEYS` or `CODE_ALERT_TEST_CLICK`.
- **Acceptance:**
  ```
  cd app && cargo test
  sh mac/scripts/build.sh
  mac/.build/release/code-alert --screenshot mac/.build/shot-update.png --demo update
  mac/.build/release/code-alert --screenshot mac/.build/shot-update-installing.png --demo update-installing
  mac/.build/release/code-alert --screenshot mac/.build/shot-update-failed.png --demo update-failed
  mac/.build/release/code-alert --settings-shot mac/.build/shot-about.png --tab about
  sh -c '! grep -rn "NSAlert\|makeKeyAndOrderFront\|activate(" mac/Sources/CodeAlert/Updater.swift'
  ```
- **Tier:** complex: a third-party updater driven by hand, where a missed driver method shows a window or installs without the engine's word.
- **Depends:** 1, 2

## Task 4: The project says what the app now asks of the network

- **Goal:** `AGENTS.md` and the README say the same as the spec about the network and about updating, and the layout notes name the updater.
- **Spec:** [settings#ST8] (ST8.16); finish line in [settings#ST8].
- **Files:** `AGENTS.md`, `README.md`
- **Tests:** `AGENTS.md` no longer says the look is the app's one request; it names the look, and the feed and archive fetched only after a click on Install, from this project's GitHub releases, with nothing about the person, their sessions or their Mac sent, and still says to add no other request. It names `Updater.swift` and the rule that the engine gives every go-ahead for an install. The README's table of what the app touches says the same in plain words, and its install section says that from this version on a newer version can be installed from the panel, and that older copies need one more download by hand. Neither file names the private key's whereabouts beyond "the releaser's Keychain".
- **Acceptance:**
  ```
  cd app && cargo test
  grep -q "appcast" AGENTS.md
  sh -c '! grep -q "one request to the network" AGENTS.md'
  grep -qi "install" README.md
  ```
- **Tier:** standard: wording that follows the approved spec.
- **Depends:** 3

## Decisions made while planning

- The engine task comes first and alone, so the guards exist and are tested before any code can download anything.
- The build task follows the engine task, because the build reads the feed's address from `update::FEED`, which the engine task adds; the Swift task needs both.
- `mac/scripts/update-key.pub` is not made by any task: it holds the public half of a key the user makes with Sparkle's `generate_keys`, which exists only after Task 2's build has fetched the package. It is added as its own commit once the user has made the key, before the first release. Until then every build is one that "cannot install updates", which the spec allows for builds that are not notarised.
- The version number is not changed here. It is raised when the release is made, as with 0.2.0.
- The whole path from click to relaunch cannot be covered by an automated test (finish line, May miss). Acceptance covers the engine's rules, the bundle's contents and the pictures; the rest is checked by hand with a copy built to call itself older, after the release.
- Whether Sparkle compares the Developer ID of an update is not relied on (ST8.11); the worker of Task 3 notes what it finds in Sparkle's headers, for the PR.
- Everything in `mac/scripts/build.sh` and `mac/Package.swift` belongs to Task 2, the run path by which the program finds the framework included; Task 3 changes neither.
- No Homebrew cask, no release notes in the panel, no delta updates.
