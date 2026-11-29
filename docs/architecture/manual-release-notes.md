# Manual Release Notes

## Goal

Release notes are a formality few users read (maintainer, 2026-11-29), so no one writes them by hand on either train. Each train's GitHub release carries GitHub's generated notes — the pull requests merged since the train's previous tag — and the mobile stores get one fixed sentence. No store API credentials or store automation are involved.

## Two release trains

Two version numbers, moving independently:

| Train | Platforms | Version files | Detailed record | Announces itself through |
| --- | --- | --- | --- | --- |
| **mobile** | iOS + Android | Android `versionName`, iOS shipping targets' `MARKETING_VERSION` | none — GitHub's generated notes (pull requests merged since the previous `mobile-*` tag) are the body of the GitHub release `mobile-release.yml` publishes on the tag; `changelog/mobile-v*.md` and `changelog/store/` stop at v3.10.0 | App Store / Google Play What's New: the fixed sentence in [§ Mobile release](#mobile-release) |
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

One train per invocation. Neither build number is a maintainer's problem: the iOS `CURRENT_PROJECT_VERSION` is pinned to 1 because App Store Connect numbers a marketing version's uploads itself, Android's `versionCode` is epoch minutes, and the macOS `CFBundleVersion` derives from the desktop version. That formula caps MINOR and PATCH at 99 each (`MAX_MACOS_VERSION_COMPONENT`, `tools/release_notes.py`); beyond that two versions would collide. The desktop number is CalVer `YYYY.M.P` (`desktop-release.md` § Version numbers), so MINOR is the month and the cap only binds the monthly patch counter.

## Mobile release

After the `make version-mobile X.Y.Z` bump is on `main`:

```bash
make release-mobile
```

`tools/release/release-mobile.sh` checks that `main` is clean and that iOS and Android carry one version, asks one y/N question, then rebuilds (`make i18n` + `make build`, plus `make dict` when a dictionary input or `taigi-converter` moved since the previous `mobile-*` tag), commits and pushes to `main` whatever that changed, tags the commit `mobile-<version>` and pushes the tag. No upgrade check runs: the user-data migrations are held by the `takeover.rs` tests, and `/upgrade-check mobile-<previous> HEAD` stays available by hand (maintainer, 2026-11-29: fewer LLM steps in a release). The pushed tag fires `.github/workflows/mobile-release.yml`, which publishes the GitHub release with generated notes (re-run or backfill: dispatch it with the tag).

The store What's New is the same every release — paste it into App Store Connect's English **What's New in This Version** field and the English release-notes field of the Google Play release:

```text
Bug fixes and improvements.
```

`make release-mobile` prints it at the end (`STORE_WHATS_NEW`).

## Manual release boundary

The tooling does not authenticate with either store, upload binaries, select builds, promote tracks, submit review, or release production. Those actions remain entirely manual. The one git-side step it takes is `make release-mobile`'s: it tags the release commit `mobile-<version>` and pushes the tag.
