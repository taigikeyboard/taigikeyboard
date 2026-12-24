# Code signing policy

Who may release a signed TaigiKeyboard binary, what gets signed, and what a
user can verify for themselves.

## Current signing status

| Platform | Artifact | Status |
| --- | --- | --- |
| Windows | `TaigiKeyboard-<version>.exe` (Inno Setup installer), `TaigiKeyboard.dll`, `TaigiKeyboard32.dll`, `TaigiKeyboardArm64.dll`, `TaigiKeyboard64X.dll` (Arm64X forwarder), `TaigiKeyboardSettings.exe` (x64 and Arm64 builds) | Signed with a Certum Open Source Code Signing certificate from 2026.12.1 on, the uninstaller included. 2026.12.0 and earlier are unsigned. |
| Linux | `taigikeyboard_<version>_amd64.deb`, `taigikeyboard_<version>_arm64.deb`, `taigikeyboard-<version>-1.x86_64.rpm`, `taigikeyboard-<version>-1.aarch64.rpm`, `taigikeyboard-<version>-1-x86_64.pkg.tar.zst` | **Unsigned.** Integrity rests on the `.sha256` attached beside each package on the release (`docs/architecture/linux-release.md`). |
| macOS | `TaigiKeyboard-<version>.pkg` | Signed and notarized with an Apple Developer ID. |
| iOS / Android | App Store / Google Play builds | Signed by the respective store pipeline. |
| Android | `TaigiKeyboard-<version>.apk` on the GitHub release, from 3.11.0 on | Signed with the project's own key, not Google Play's. The certificate's SHA-256 is [`release-certificate.sha256`](https://github.com/taigikeyboard/taigikeyboard/blob/main/android/release-certificate.sha256). |

What a Windows signature changes for a user (SmartScreen, Smart App Control), and
what the published SHA-256 does and does not prove:
[`docs/architecture/windows-release.md` § Signing status](architecture/windows-release.md#signing-status).

## Roles

Releasing a binary splits into three roles: the **Author** who writes the code
and requests a release, the **Reviewer** who reviews what goes into the source
tree and the artifact built from it, and the **Approver** who approves the
release itself.

TaigiKeyboard has two maintainers, who share the first two roles. The Approver
role stays with one of them:

| Role | Who |
| --- | --- |
| Author — commits source and build scripts, requests a release | Soo Bîn-hiân 蘇民弦 — <https://github.com/siansiansu>; madmaxieee — <https://github.com/madmaxieee> |
| Reviewer — reviews changes into `main` and the release artifact's provenance | Soo Bîn-hiân 蘇民弦; madmaxieee |
| Approver — approves each release | Soo Bîn-hiân 蘇民弦 |

Every maintainer of a source file or a build script in this repository is
listed above. There are no other committers, and no other contributor's change
reaches a signed binary without a maintainer's review.

These roles are not strictly separated, and this policy does not claim
otherwise: both maintainers also author changes, and each can merge them without
a second review. What stands in for that separation is that every
step is recorded where a third party can read it, that review stays with the
maintainers, and that release tags and release secrets stay behind the Approver:

- Changes land on `main` through a pull request from a branch. GitHub enforces
  the pull request and its required checks, but not an approval: only the
  maintainers have permission to merge, so they review every other
  contributor's change before merging it, and either may merge their own. The
  repository admin may also commit directly; that exception is used for docs,
  version bumps, release prep, and small data or string changes, and the
  release App commits the release version. Either way, the diff that entered a
  release is public and dated.
- Only the repository admin can create, move or delete a release tag, and the
  release secrets open only after the Approver approves the run.
- Releases published from 2026-11-04 on are immutable on GitHub: their tag and
  assets cannot be changed afterwards.
- The release scripts refuse a dirty working tree. The dictionary artifacts are
  committed to the repository; the engine binaries are not (they are generated
  and gitignored), so every release rebuilds them from the released commit.
- Each macOS and Windows release's artifact digest is published in the update manifest and read
  back from the served file, so it attests what the download URL actually
  serves rather than what was built locally.

Stated plainly because it bears on provenance: Windows installers are built
from the public source repository on a GitHub-hosted runner
(`.github/workflows/windows-build.yml`), not on a maintainer's machine;
`docs/architecture/windows-release.md` § Building on a GitHub-hosted runner
owns that procedure. The Android APK is the opposite case: it is built and signed
on the Approver's machine, from the tagged commit.

This table changes whenever a maintainer joins or leaves.

## Approval

Every release is approved by hand by the Approver above. No publish is
triggered automatically — not by a push, not by a tag, not by a
scheduled job, and not by a successful build. A build that completes produces
an unsigned artifact and waits for the Approver before it is signed. The Android
APK is approved before it is built: the Approver enters the key's password and
confirms, and the same run then builds, signs and publishes it.

Nightly test builds are the one scheduled upload, and they are not releases:
`.github/workflows/desktop-nightly.yml` builds `main` with no signing step and
no access to any signing credential, and uploads the unsigned installers to a
separate download host (`nightly.taigikeyboard.tw`). Nothing installed is ever
offered a nightly build as an update.

Multi-factor authentication is required on the GitHub account and on every
account that can publish a release.

## What is signed

Only first-party binaries produced by this project's own release scripts:

- `windows/scripts/release-app.sh` — builds the DLL, the settings executable,
  and stages the installer payload, on a machine with no signing credential
- `windows/scripts/package-installer.sh` — signs them and the installer, on a
  GitHub-hosted machine that compiled nothing
- `windows/scripts/publish-release.sh` — publishes the installer and records
  its digest
- `tools/release/android-apk.sh` — builds and signs the Android APK, and refuses
  a key whose certificate is not the published one

One exception, never published: `.github/workflows/windows-sign-test.yml` signs a
throwaway executable it generates itself, to prove the signing path works.

Third-party Rust dependencies are statically linked into those binaries and are
not separately signed. The installer also carries Microsoft's Windows App Runtime
and WebView2 projection beside the settings executable; they are Microsoft's own
binaries, and this project does not sign them (`THIRD_PARTY_LICENSES.md`).
Bundled data files — fonts, the compiled dictionary — are not executable and are
not signed.

Nothing built from another project's source is ever signed with this project's
certificate.

## What the software does

TaigiKeyboard is an input method. It converts what the user types into
Taiwanese text, entirely on-device.

- No keystroke, and no text, leaves the device.
- No analytics, no telemetry, no advertising identifier, no crash reporter.
- No account, and no network permission on the mobile builds.
- The desktop builds make one kind of network request: fetching a static JSON
  update manifest from `taigikeyboard.tw`, and, only when the user asks,
  downloading the package it names. Neither request carries an identifier, a
  cookie, or any content derived from what the user typed. Both are ordinary
  HTTPS requests, so the server necessarily sees the client's IP address and
  user agent, as it would for any web page; nothing in the application adds to
  that or correlates it across requests.
- Learned data — word frequency, word association, learned phrases, custom
  dictionary — stays in app-private storage and is excluded from OS automatic
  backup.

It contains no vulnerability scanning, no exploitation capability, and no
remote administration feature.

What the Windows installer changes on the system, all of it required for an
input method to work or to be updated, and all of it reversed on uninstall:

| Change | Why |
| --- | --- |
| Registers `TaigiKeyboard32.dll` and the machine's native 64-bit service (`TaigiKeyboard.dll` on x64; `TaigiKeyboardArm64.dll` on Arm64, which names the `TaigiKeyboard64X.dll` forwarder) as a TSF text service (`regsvr32`, per architecture) | This is what makes the keyboard selectable at all. |
| Creates the scheduled task `TaigiKeyboard Update Check` | Fetches the update manifest so the user is told a new version exists. Deleted by the uninstaller. |
| Writes a Start-menu shortcut and the usual uninstall registry entry | Standard for an installed application. |

The installer requires administrator rights because `regsvr32` writes to
`HKLM`, and because the text service must load into every user's process. It
installs no driver, no service, and no browser extension, and changes no
system-wide setting outside its own registration.

`SECURITY.md` carries the full privacy statement and the vulnerability
reporting address.

## Verifying a release yourself

Every Windows release publishes its SHA-256 in the update manifest at
<https://taigikeyboard.tw/appcast/windows.json>, alongside the download URL.
The digest is read back from the *published* asset, not merely computed
locally, so it attests the file that URL actually serves.

```powershell
Get-FileHash .\TaigiKeyboard-<version>.exe -Algorithm SHA256
Get-AuthenticodeSignature .\TaigiKeyboard-<version>.exe | Format-List Status, SignerCertificate
```

Every Android APK on a GitHub release has a `.sha256` beside it. The signer's
certificate must be the published one:

```sh
apksigner verify --print-certs TaigiKeyboard-<version>.apk
```

## Licence

Source code: Apache License, Version 2.0 — see `LICENSE`.
Third-party components: `THIRD_PARTY_LICENSES.md`.
Dictionary data: `dictionary/LICENSE` — **not** Apache-2.0, and several sources
carry non-commercial terms.
