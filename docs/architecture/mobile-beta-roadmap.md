# Mobile beta builds — Roadmap

> **Type**: Planning (forward-looking)
> **Keywords**: `mobile`, `fastlane`, `testflight`, `google play`, `internal testing`, `beta`
> **Status**: Accepted 2026-12-04 (maintainer). Phase 0 (this doc) done; Phase 1 next.
> **Siblings**: `manual-release-notes.md` (the fixed store sentence), `release-automation-roadmap.md` (the desktop train), `build-artifacts.md` (why a release rebuilds first).

---

## Summary

- **Goal**: one manually triggered command builds the mobile apps from `main` and uploads them to Google Play's internal testing track and TestFlight internal testing, with a fixed What's New sentence.
- **Neither destination is reviewed**: TestFlight internal testing skips Beta App Review (only external testing's first build of a version is reviewed); Play internal-track updates are not reviewed (only an app's very first release on that track is). The fixed sentence therefore cannot fail review.
- **Order**: Android, then iOS, run on the maintainer's Mac first; once both work locally, the same lanes move to GitHub Actions.
- **Not in scope**: store production submissions (stay manual), `make release-mobile` (tag + GitHub release with the self-signed APK), external TestFlight, scheduled builds.

## Current state (grounded in code, 2026-12-04)

- `make release-mobile` (`tools/release/release-mobile.sh`) rebuilds, tags `mobile-<version>`, and publishes the GitHub release with an APK signed by the project's own key (since 2026-12-24); it uploads nothing to a store. The store What's New is `STORE_WHATS_NEW="Bug fixes and improvements."` (`tools/release/release-mobile.sh:18`).
- Android: `versionCode` is a literal that `make version-mobile` stamps with epoch minutes (since 2026-12-24), so the Phase 1 lane must stamp a new one before each upload. The `release` build type (`android/app/build.gradle.kts`) has no `signingConfig`: the release bundle is signed by hand in Android Studio today. `tools/release/android-apk.sh` expects an unsigned release APK, so the Phase 1 `signingConfig` (the Play upload key) must not apply to it.
- iOS: every target carries `CURRENT_PROJECT_VERSION = 1` and `CODE_SIGN_STYLE = Automatic` (`ios/TaigiKeyboard.xcodeproj/project.pbxproj`). TestFlight rejects a repeated build number within one version. `ios/Sources/TaigiKeyboard-Info.plist` has no `ITSAppUsesNonExemptEncryption`, so each upload waits on a manual export-compliance answer.
- Secrets for signing live in the GitHub environment `release`, which requires the maintainer's approval per job.

## Phases

One PR per phase.

| Phase | Change | Status |
|---|---|---|
| 0 | This roadmap + project memory (admin) | Done |
| 1 | Android, local: release `signingConfig` read from Gradle properties (`~/.gradle/gradle.properties` locally, `ORG_GRADLE_PROJECT_*` on CI — one code path); Ruby pinned in `mise.toml`, `Gemfile`, fastlane with an Android `beta` lane (`make build`'s Android libs, `bundleRelease`, `upload_to_play_store` to `internal` with the fixed changelog); `make beta-android` | Pending |
| 2 | iOS, local: `ITSAppUsesNonExemptEncryption = false` in the app Info.plist; iOS `beta` lane (`build_app` with automatic signing, `CURRENT_PROJECT_VERSION` overridden on the command line — the project file is not edited; `upload_to_testflight` internal only, fixed changelog, App Store Connect API key); `make beta-ios` | Pending |
| 3 | Android, cloud: `workflow_dispatch` workflow on `ubuntu-24.04` calling the Phase 1 lane; keystore + Play service account as secrets in env `release` | Pending |
| 4 | iOS, cloud: same workflow, `macos-26` job; signing without a logged-in Xcode (API-key cloud signing first, `match` if that fails) | Pending |

Lanes read every credential path from environment variables, so Phases 3–4 add CI setup only, not a second code path.

## Decisions (maintainer)

1. Trigger: manual only, no schedule (2026-12-04).
2. Local first, cloud after both platforms work locally (2026-12-04).
3. Android and iOS done separately, simpler one first — Android (2026-12-04).
4. What's New: the fixed sentence already used by `make release-mobile` (2026-11-29, `manual-release-notes.md`).

## Best practices alignment

| Mainstream practice | Source | This plan |
|---|---|---|
| fastlane `supply` / `pilot` for store uploads | fastlane docs (`upload_to_play_store`, `upload_to_testflight`) | Phases 1–2 |
| Signing config from Gradle properties, never committed | Android Gradle plugin signing docs | Phase 1 |

`docs/references/mainstream-ime-comparison.md` covers IME design, not release tooling; no IME reference applies here.

**Deliberately not adopted**: fastlane `match` up front (Xcode automatic signing works locally; revisit in Phase 4); version bumps from fastlane (`make version-mobile` owns versions); a scheduled build (Decision 1).

## Unverified

- Whether the existing notarization API key (`APPLE_API_KEY_P8`) has a role that can upload to TestFlight and do cloud signing; Phase 2 may need a new App Store Connect key.
- Play service account access to the internal track: created by the maintainer before Phase 1's first real run.
