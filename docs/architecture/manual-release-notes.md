# Manual Release Notes

## Goal

Release notes are a formality few users read (maintainer, 2026-11-29), so no one writes them by hand on either train. Each train's GitHub release carries GitHub's generated notes — the pull requests merged since the train's previous tag — and the mobile stores get one fixed sentence. No store API credentials or store automation are involved.

## Two release trains

Two version numbers, moving independently:

| Train | Platforms | Version files | Detailed record | Announces itself through |
| --- | --- | --- | --- | --- |
| **mobile** | iOS + Android | Android `versionName`, iOS shipping targets' `MARKETING_VERSION` | none — GitHub's generated notes (pull requests merged since the previous `mobile-*` tag) are the body of the GitHub release `make release-mobile` publishes, with the Android APK attached; `changelog/mobile-v*.md` and `changelog/store/` stop at v3.10.0 | App Store / Google Play What's New: the fixed sentence in [§ Mobile release](#mobile-release) |
| **desktop** | macOS + Windows + Linux + ChromeOS + browser extension | both macOS plist keys, the `[workspace.package] version` of `windows/Cargo.toml`, `desktop/Cargo.toml`, `linux/Cargo.toml` and `macos/Cargo.toml`, and the `version` of `web/chromeos/manifest.json` and `web/extension/manifest.json` | none — GitHub's generated notes (pull requests merged since the previous desktop release) are the body; `changelog/desktop-v*.md` stops at v3.9.0 | one GitHub release in this repository, tagged `desktop-YYYY.M.P`, holding every platform's installer — staged as a draft, published after the maintainer's approval, announced automatically ([`desktop-release.md` § The flow](desktop-release.md#the-flow)) |

Within a train the platforms cannot drift apart — `set-versions` writes every version file of the train or none, and `check-versions` holds them all to one number. Across trains nothing is compared: a mobile 3.6.7 and a desktop 3.7.0 were two unrelated facts, and the same number appearing in both was a coincidence, not a link (the desktop train has been CalVer `YYYY.M.P` since 3.9.0, so the two no longer look alike). A train never skips a number because the other train used it: after desktop 3.6.7 the next mobile release is still whatever follows the last *mobile* number. The mobile train's git tags are `mobile-MAJOR.MINOR.PATCH` (bare `vMAJOR.MINOR.PATCH` up to `v3.6.5`; `dictionary/build/version_snapshot.py` reads both); the desktop train's are `desktop-YYYY.M.P` (`desktop-MAJOR.MINOR.PATCH` up to `desktop-3.9.0`), created by publishing the release (desktop releases cut before 2026-09-09 are tagged `macos-v…` / `windows-v…` on the website repository).

Both trains' generated notes list every pull request in their range, desktop-only and mobile-only work alike: no label decides which train a pull request belongs to. The mobile release is never marked Latest, so the repository's Latest stays the newest desktop release.

`check-versions --train desktop` holds `macos/App/Info.plist` to the desktop version — `CFBundleShortVersionString` equals it, and `CFBundleVersion` equals `MAJOR*10000 + MINOR*100 + PATCH`, the same derivation `macos/scripts/release-app.sh` enforces at package time — and `windows/Cargo.toml`, `desktop/Cargo.toml`, `linux/Cargo.toml`, `macos/Cargo.toml`, `web/chromeos/manifest.json` and `web/extension/manifest.json` to the same number. That build number is what Installer compares between packages, so the desktop train only ever moves upward; the per-train downgrade guard in `set-versions` is what enforces it.

## Set the version

One command per train writes that train's version into all of its project files, or into none:

```bash
make version-mobile MAJOR.MINOR.PATCH    # iOS + Android
make version-desktop YYYY.M.P            # macOS + Windows + Linux + ChromeOS + browser extension
```

The desktop train takes only CalVer — year 2026 or later, month 1–12, no leading zeros (`2026.12.0`, `2026.12.1`); the mobile train stays `MAJOR.MINOR.PATCH`.

One train per invocation. Neither build number is a maintainer's problem: the iOS `CURRENT_PROJECT_VERSION` is pinned to 1 because App Store Connect numbers a marketing version's uploads itself, Android's `versionCode` is the epoch minute at which `make version-mobile` or `make release-mobile` last stamped it, and the macOS `CFBundleVersion` derives from the desktop version. That formula caps MINOR and PATCH at 99 each (`MAX_MACOS_VERSION_COMPONENT`, `tools/release_notes.py`); beyond that two versions would collide. The desktop number is CalVer `YYYY.M.P` (`desktop-release.md` § Version numbers), so MINOR is the month and the cap only binds the monthly patch counter.

## Mobile release

After the `make version-mobile X.Y.Z` bump is on `main`:

```bash
make release-mobile
```

`tools/release/release-mobile.sh`:

1. Checks that `main` is clean, that iOS and Android carry one version and that `gh` can publish, asks for the APK keystore's password and checks the key, then asks one y/N question.
2. Rebuilds (`make i18n` + `make build`, plus `make dict` when a dictionary input or `taigi-converter` moved since the previous `mobile-*` tag), stamps a new `versionCode` and commits.
3. Builds and signs the Android APK from that commit (`tools/release/android-apk.sh`).
4. Tags the commit `mobile-<version>`, pushes `main` and the tag together, and publishes the GitHub release with generated notes, `TaigiKeyboard-<version>.apk` and its `.sha256`.

A failure before the push publishes nothing. Run the command again once the tree is clean; if `origin/main` moved in the meantime, run `git rebase origin/main` first, because the release commit is still local. A release is immutable once published, so the APK cannot be added later; when only the publish fails, run the command the script printed before it.

No upgrade check runs: the user-data migrations are held by the `takeover.rs` tests, and `/upgrade-check mobile-<previous> HEAD` stays available by hand (maintainer, 2026-11-29: fewer LLM steps in a release).

Build the Google Play bundle in Android Studio, and the iOS archive in Xcode, from the tagged commit. The bundle then has the APK's `versionCode`. Google Play refuses a code it has seen, so every further upload of one version, a test upload before the release included, first needs `make version-mobile <the same version>`. A bundle uploaded that way after the tag no longer has the APK's code.

The store What's New is the same every release — paste it into App Store Connect's English **What's New in This Version** field and the English release-notes field of the Google Play release:

```text
Bug fixes and improvements.
```

`make release-mobile` prints it at the end (`STORE_WHATS_NEW`).

## One-time: the APK signing key

The GitHub APK is signed with the project's own key. Google generated the Google Play key and never hands it out, so the two builds cannot update each other ([`INSTALL.md`](../INSTALL.md) § Android).

1. Create the key; `keytool` asks for a new password:

   ```bash
   mkdir -p ~/.taigikeyboard && keytool -genkeypair -storetype PKCS12 -keystore ~/.taigikeyboard/android-release.p12 -alias taigikeyboard -keyalg RSA -keysize 4096 -validity 36500 -dname "CN=TaigiKeyboard"
   ```

2. Record its certificate, then commit the file:

   ```bash
   tools/release/android-apk.sh certificate > android/release-certificate.sha256
   ```

3. Back up the keystore and its password off this machine. Without them no installed GitHub APK can ever be updated.

`TAIGI_APK_KEYSTORE` names a keystore kept elsewhere. The key is never the Google Play upload key, and neither the key nor its password goes into the repository.

## Manual release boundary

The tooling does not authenticate with either store, upload binaries to one, select builds, promote tracks, submit review, or release production. Those actions remain entirely manual. What it does publish is `make release-mobile`'s GitHub release: the tag, the generated notes and the Android APK.
