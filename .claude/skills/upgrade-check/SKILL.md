---
name: upgrade-check
description: Audit whether users can upgrade cleanly between two app versions. Diffs the persistence + upgrade-mechanics surface (DB schema versions, .taigi backup format, settings keys, AndroidManifest permissions, removed assets, version monotonicity) and classifies every finding BLOCKING / BEHAVIOR-CHANGE / SAFE. Read-only — never builds, edits, or commits. Args: <base-ref> [<target-ref>] (target defaults to HEAD).
disable-model-invocation: false
context: fork
model: sonnet
---

# Upgrade Compatibility Check

Answer one question: **can a user on `<base-ref>` upgrade to `<target-ref>` without a crash, a forced data wipe, or a store-rejected install?**

Run from `main`. User supplies `<base-ref> [<target-ref>]`.
Example: `/upgrade-check mobile-3.7.0 mobile-3.8.0` · `/upgrade-check desktop-3.8.0` (target = HEAD).

It only reads two refs, so it is safe on a dirty tree.

## What this checks (and what it does NOT)

This is a **persistence + upgrade-mechanics** audit. In scope: anything that travels across an app update on the user's device — SQLite user-data, `.taigi` backups, settings storage, manifest permissions, bundled-asset references, store version gates.

**Out of scope** (use dogfood / tests / `/code-review` instead): functional regressions, input-correctness, ranking quality, UI glitches. A clean upgrade-check means only that the old user's data and install survive the jump.

## Classification

| Tier | Meaning | Examples |
|---|---|---|
| **BLOCKING** | Upgrade crashes, wipes user data, or the store/OS refuses the install | settings key removed but still read; schema bumped with no forward migration; `.taigi` accept-floor raised so old backups reject; versionCode not monotonic; new **dangerous** permission silently breaking a flow |
| **BEHAVIOR-CHANGE** | Upgrade succeeds, but a user sees something different — must be in the changelog | settings default flipped (default-reliant users change); a bundled item removed from recents; intentional UX default change |
| **SAFE** | No user-visible upgrade effect | new key with default; new normal permission auto-granted; schema unchanged (no migration runs); bundled artifact rebuilt with identical content |

A BLOCKING finding fails the check. BEHAVIOR-CHANGE findings must each map to a changelog line. SAFE findings are listed for the receipt.

## Procedure

Read each file at both refs with `git show <ref>:<path>`; for code that may move, `git diff <base>..<target> -- <path>`.

### 1. SQLite user-data schema versions

These four DBs persist on-device and migrate forward via `PRAGMA user_version`. The engine owns them on every platform (`docs/architecture/user-data-engine-roadmap.md`), so one constant per store serves both trains:

| DB | Constant (engine) |
|---|---|
| 自訂詞 custom dict | `engine/userdata/src/custom_dictionary.rs` `SCHEMA_VERSION` (+ `HIGHEST_KNOWN_VERSION`) |
| 詞關聯 association | `engine/userdata/src/association.rs` `SCHEMA_VERSION` |
| 詞頻 frequency | `engine/userdata/src/frequency.rs` `SCHEMA_VERSION` |
| 自造詞 learned phrases | `engine/userdata/src/learned_phrases.rs` `SCHEMA_VERSION` |

For each: compare the constant at `<base>` vs `<target>`. The engine takes over a file a platform's older build wrote and never lowers that platform's stamp (U7 / U8); `engine/userdata/tests/takeover.rs` holds a fixture for every released shape on every platform.

- **Unchanged** → no migration runs on upgrade. SAFE.
- **Bumped** → a migration must exist and be:
  - **forward-only + idempotent** — the engine's shape-detecting migrators (`engine/userdata`) run inside one transaction, so a half-migrated DB re-runs clean.
  - **non-destructive** — verify it does not `DROP`/recreate a table that holds user rows without backfill (a full-rebuild branch is acceptable only for pre-feature shapes that had no user data of that shape — confirm against the migration body).
  - **every released shape still taken over** — `takeover.rs` green; a shape the bump cannot read is a data loss.
  - Bumped with no migration body, or a destructive one → **BLOCKING**.

### 2. `.taigi` backup format

Engine `engine/userdata/src/backup.rs` — `BACKUP_VERSION` (write version) + the `version < 1` refusal (accept floor); every platform exports and restores through it.

- Write version bumped but accept-floor unchanged → new app still reads old backups. SAFE for the upgrade path (the cross-device concern — old app reading a *new* backup — is a separate downgrade case; note it but it is not an upgrade blocker).
- **Accept-floor raised** (the `version < 1` refusal moved up) → a user's existing/exported backup at an older version now **rejects on import** → BLOCKING for restore.
- New fields added to the JSON on `#[serde(default)]` structs → SAFE.

### 3. Settings keys (storage)

iOS `Settings/SharedSettings.swift` (`SettingsKey` definitions + `resetToDefaults()`); Android `ime/settings/PreferenceKeys.kt` (key names) + `ime/settings/PrefHelper.kt` (`preference(...)` delegates and defaults); desktop: macOS `macos/Sources/TaigiInputMethodCore/Settings/SettingsStore.swift` (+ `RetiredSettingsCleanup.swift`), Windows + Linux `desktop/crates/taigi-desktop-core/src/settings/keys.rs` / `document.rs` (`settings.json` via `desktop/crates/taigi-desktop-storage/src/settings_file.rs`); web page, ChromeOS and browser extension: the same desktop-core keys in one `taigi.settings` document (`web/src/settings.js` `STORAGE_KEY` â `localStorage` on the page, `chrome.storage.sync` in the extension and ChromeOS). `git diff` each.

- **Key removed** while a reader still references it → BLOCKING (crash / lost setting). Grep the codebase for the removed key name at `<target>` to confirm no live reader.
- **Default value flipped** on an existing key → BEHAVIOR-CHANGE. Only default-reliant users (never wrote the key) are affected; users who explicitly set it keep their stored value (the default applies only when the key is absent). The `resetToDefaults()` change does not run on upgrade — it fires only on an explicit user reset. Must be in the changelog.
- **Semantics changed** (same key, new meaning / new encoding) → BEHAVIOR-CHANGE, possibly BLOCKING if the stored value is now misread.
- **New key + default** → SAFE.

### 4. AndroidManifest

`android/app/src/main/AndroidManifest.xml` — `git diff`.

- **New normal permission** (e.g. `VIBRATE`, `INTERNET`) → auto-granted at install, silent on upgrade. SAFE (but list it — INTERNET specifically warrants a privacy/security glance given this keyboard's no-network posture).
- **New dangerous permission** (`READ_CONTACTS`, `RECORD_AUDIO`, …) → upgrade shows a prompt / the feature is dead until granted → BLOCKING or BEHAVIOR-CHANGE depending on whether a core flow depends on it.
- **`android:exported` flipped to true**, or an exported component losing its `android:permission` (`BIND_INPUT_METHOD`) → security regression → BLOCKING. Cross-check `docs/contributing/security-rules.md` § Exported Components.
- **`allowBackup`** flipped → backup-posture change (`INVARIANT_USER_DATA_EXCLUDED_FROM_OS_BACKUP` §29) → BEHAVIOR-CHANGE.

### 5. Removed / renamed bundled assets

`git diff <base>..<target> --diff-filter=D --name-only -- 'android/app/src/main/assets/**' 'ios/Sources/**/Assets.xcassets/**' 'ios/Resources/**' 'macos/App/**' 'windows/resources/**' 'assets/dictionaries/**' 'assets/fonts/**' 'assets/symbols/**'`.

For each deleted asset, ask: **does any persisted user state reference it by an unstable handle?**

- Recents / favorites stored by **stable value** (emoji codepoint string, canonical TL) → a removed item just stops appearing; no crash. SAFE / minor BEHAVIOR-CHANGE.
- Persisted state stored by **index / row-id / resource-name into the old asset set** → removing an item shifts indices → wrong data or crash → BLOCKING. (Emoji recents on both platforms key by emoji string → SAFE. Verify before clearing.)
- A drawable referenced via `getIdentifier()` and stripped by resource-shrink → check `android/app/src/main/res/raw/com_siansiansu_taigikeyboard_keep.xml` (resolver `ui/components/DrawableResourceResolver.kt`).

### 6. Bundled binary format versions

`dictionary.bin` header version, `syllables.fst` / `dictionary.fst` layout, `association.bin` layout. These ship inside the APK/IPA — replaced wholesale on install, so the on-device pairing is always (new engine + new bin). 

- A format-version constant bump where the **shipped reader** parses the new format → SAFE (they travel together).
- The only risk is a reader that also opens a **user-writable** copy of one of these (e.g. a migrated-into-place DB) at an old format → trace that path if a format constant changed.

### 7. Version monotonicity (store gate)

- **Android** `android/app/build.gradle.kts` `versionCode` — must strictly increase or the store / installer refuses the update. This repo computes `versionCode = (System.currentTimeMillis()/60_000)` → monotonic by construction; just confirm the expression is unchanged. A hardcoded or decreased versionCode → BLOCKING.
- **iOS** `MARKETING_VERSION` in `project.pbxproj` — must increase for App Store; `make version-mobile x.y.z` writes it on iOS + Android together (the mobile train). macOS + Windows + Linux + ChromeOS + the browser extension are the separately numbered **desktop train** (`make version-desktop YYYY.M.P`; `CFBundleVersion` = `MAJOR*10000 + MINOR*100 + PATCH` must increase per shipped pkg). A desktop audit takes `desktop-<version>` (the tag a desktop release creates in this repo since 2026-09-09) or, for anything older, a main-repo commit — the earlier `macos-v*` / `windows-v*` tags live on the website repo and are not in this history. `CURRENT_PROJECT_VERSION` stays 1 by design — App Store Connect numbers a marketing version's uploads itself — so a build number that did not move is not a finding. **pbxproj is user-owned** (`AGENTS.md` Core Principle #1) — never edit it; read both targets (app + keyboard-extension), and when a bump is needed name the `make version-mobile` / `make version-desktop` command as a user action item.

## Output

Emit a markdown report:

```
# Upgrade check: <base> → <target>

**Verdict: <CLEAN | CLEAN WITH BEHAVIOR CHANGES | BLOCKED>**

## Findings
| # | Area | Tier | Evidence (file:line, old→new) | Action |
|---|------|------|-------------------------------|--------|
...

## Behavior changes — confirm each is in changelog/mobile-v<version>.md (mobile; desktop notes are GitHub-generated)
- ...

## Blocking — must fix before release
- ...   (omit section if none)
```

Rules:
- Every row cites `file:line` + the old→new value. No claim without evidence.
- A SAFE result for a whole area still gets one row ("schema: all unchanged → no migration runs").
- Mobile: BEHAVIOR-CHANGE findings are cross-checked against `changelog/mobile-v<version>.md`; flag any that are missing. Desktop: the release body is GitHub's generated notes (PR titles), so there is no file to check — report the findings only.
- Never assign release scope (in/out of vX) — that is the maintainer's call. Report compat facts only.
- This skill does not fix anything. If a BLOCKING finding needs a code change, that is a separate user-gated bugfix round (Core Principle #4).

## Notes

- Refs can be tags (`mobile-<version>`, `desktop-<version>`; mobile releases before 3.6.8 are `v<version>`), branches, or SHAs.
- If `<base-ref>` is not an ancestor of `<target-ref>`, say so — a non-linear comparison may miss reverts.
- A path above missing at `<target>` → locate the moved file by its constant name and report the stale path as a finding.
