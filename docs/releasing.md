# Releasing Code Alert

The steps of a release, in order. A release is whatever `main` holds when it is made, and there is
at most one a day (Shell spec MA15.9, MA15.10). Everything here is done by the maintainer, on the
Mac that holds the Developer ID certificate and the update key. The checks on GitHub build and
test; they never sign or publish.

`VERSION` below stands for the new version, such as `0.3.1`.

## 1. Decide the version

Look at what merged since the last release: the milestone `Next release`, or
`git log v<last>..main`. If any of it is labelled `feature`, raise the middle number (0.3.1 to
0.4.0). Otherwise raise the last (0.3.1 to 0.3.2).

## 2. Close the list

On GitHub, rename the milestone `Next release` to `VERSION`. Make a new milestone `Next release`
and move anything still open into it, so the `VERSION` milestone has nothing open.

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
CODE_ALERT_SIGN_IDENTITY="Developer ID Application: NAME (TEAMID)" \
CODE_ALERT_NOTARY_PROFILE=profile-name sh mac/scripts/build.sh
```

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

## 8. Draft the release, edit the notes, publish

```sh
gh release create vVERSION --draft --target main --generate-notes \
  --title "Code Alert VERSION" \
  "mac/dist/Code-Alert-VERSION.zip" mac/dist/appcast.xml
```

Check first that `gh` is signed in to the account that owns this repository. The draft's notes are
sorted by label (`.github/release.yml`); rewrite them for the people who use the app: what is new,
what is fixed, in plain words. Then publish the draft. Publishing makes the tag `vVERSION`.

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
