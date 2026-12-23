# Releasing Code Alert

The steps of a release, in order. A release is whatever `main` holds when it is made, and there is
at most one a day (Shell spec MA15.9, MA15.10). Everything here is done by the maintainer, on the
Mac that holds the Developer ID certificate and the update key. The checks on GitHub build and
test; they never sign or publish.

`VERSION` below stands for the new version, such as `0.3.1`.

Steps 4 to 8, up to the draft, are one command:

```sh
sh mac/scripts/ship.sh VERSION
```

It builds, opens the app for you to try, makes the feed and uploads a draft release, asking you
before the try and before the upload. It never publishes. Run it again after any stop and it
carries on where it stopped. The steps below are what it does, and what is left after it.

## 1. Decide the version

Look at what merged since the last release: the milestone `Next release`, or
`git log v<last>..main`. If any of it is labelled `feature`, raise the middle number (0.3.1 to
0.4.0). Otherwise raise the last (0.3.1 to 0.3.2).

## 2. Close the list

On GitHub, rename the milestone `Next release` to `VERSION`. Make a new milestone `Next release`.
Move any issue still open into `Backlog`, and any pull request still open into the new
`Next release`, so the `VERSION` milestone has nothing open.

Write the notes now, from what is in the milestone, and agree them before building: what is new,
what is fixed, in plain words, for the people who use the app. Keep them in
`mac/dist/release-notes-VERSION.md`, which git ignores.

## 3. Raise the version, in its own pull request

Change `version` in `app/Cargo.toml`, then run `cd app && cargo build` so `app/Cargo.lock` follows
(the checks run with `--locked` and fail if it does not). The pull request changes those two files
and nothing else. Its title is `Code Alert VERSION`. Label it `skip-notes`, so it is left out of
the release's notes. Merge it when `CI passed` is green.

## 4. Ask whether main is ready

```sh
git switch main && git pull
sh mac/scripts/preflight.sh
```

Every answer must be yes. The checks on `main` take about five minutes after the merge; until
they finish, that answer is no. `--urgent` is only for a fix that cannot wait for tomorrow.

## 5. Build the release

```sh
sh mac/scripts/release-build.sh
```

It asks the questions of step 4 again and stops at any no. Pass `--urgent` here too if step 4
needed it.

The first time on a Mac, make `mac/release.local`, which git ignores, with two lines:

```
identity=Developer ID Application: NAME (TEAMID)
profile=profile-name
```

- `identity` is the text in quotes that starts with `Developer ID Application:` in the answer to
  `security find-identity -v -p codesigning`.
- `profile` is the name that was given to `xcrun notarytool store-credentials` when the Apple login
  was saved in the Keychain. If it is lost, run `store-credentials` again with a new name.

This signs the app, has Apple notarise it, and leaves `mac/dist/Code Alert.app` and
`mac/dist/Code-Alert-VERSION.zip`.

## 6. Try it

Open `mac/dist/Code Alert.app` and try each thing that changed since the last release, by hand.
The checks build the app on another Mac with another compiler and never open it; this is the
first time this exact build runs.

## 7. Make the feed

```sh
sh mac/scripts/release.sh
```

It checks the zip against the app, signs it with the update key from the login Keychain, and
writes `mac/dist/appcast.xml`. It uploads nothing.

## 8. Draft the release, publish

```sh
gh release create vVERSION --draft --target "$(git rev-parse HEAD)" \
  --title "Code Alert VERSION" --notes-file mac/dist/release-notes-VERSION.md \
  "mac/dist/Code-Alert-VERSION.zip" mac/dist/appcast.xml
```

Run it in the checkout the build was made from, with nothing pulled or switched since: `--target`
names that commit, so the tag lands on what was built even if something has merged to `main` in the
meantime. Check first that `gh` is signed in to the account that owns this repository. Read the
draft once on GitHub, then publish it. Publishing makes the tag `vVERSION`.

Both files must be attached before publishing: copies of the app look for `appcast.xml` on the
latest release, and a release without it cannot be installed from the panel.

## 9. Update from the last release

Download the previous release from its release page, open it, and install the new version from
the panel: the notice appears, **Install** downloads and checks it, and the app restarts on
`VERSION`. This is the only test of the path every existing copy will take, and it can only be
made after publishing. If it fails, people can still download by hand; fix it with an urgent
release.

## 10. Close up

Close the `VERSION` milestone.
